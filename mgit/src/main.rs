#![no_std]
#![no_main]
// mgit (650-DEV-0001): stage 1 of issue 650, a read-only Smart HTTPS git client (`clone`, `fetch`, `verify`,
// `ls-remote`). HTTPS goes through the launcher's TLS client (BADGE_TLS_NO_DEVICE) over the program's flow grant
// (asking the user on its console when a host is outside the static policy); plain HTTP requires --insecure-http.
// Before any network traffic or pack parsing begins, `mgit` narrows its VFS authority to a directory-scoped handle on
// the target directory and drops its broader VFS endpoints (MC-3.1, MC-3.4). Git SHA-1 object IDs verify what bytes
// arrived, not who wrote them (provenance needs a signed manifest, issue 350; MC-9.2, MC-12.3).
extern crate alloc;

mod args;
mod checkout;
mod object;
mod pack;
mod pkt;
mod protocol;
mod sha1;

use alloc::boxed::Box;
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;
use args::{Command, Options};
use checkout::{CheckoutFs, CheckoutReport};
use mind::abi::{
    BootInfo, CAP_KIND_ENDPOINT, SLOT_FILE, SLOT_LIFECYCLE, SLOT_NETWORK, SLOT_PARSE, SLOT_STOREFS, SLOT_TLS, SLOT_VFS,
};
use mind::fs::{Dir, File};
use mind::http::{self, Connection, Method, Transport, Url};
use mind::idl::socket;
pub(crate) use mind::inflate;
use mind::ipc::Endpoint;
use mind::tls;
use pack::Limits;
use protocol::{Advertisement, FetchRequest, MAX_PACK_BYTES};

mind::request!(REQUEST_CONSOLE | REQUEST_NETWORK | REQUEST_PARSE | REQUEST_TLS | REQUEST_FILES, memory: 96);

const STACK: Endpoint = Endpoint(SLOT_NETWORK);
const TLS: Endpoint = Endpoint(SLOT_TLS);
// Unused fixed slot in `mgit` (we do not request REQUEST_LIFECYCLE) where `Dir::scope` places the confined directory cap.
const SLOT_SCOPED_DIR: usize = SLOT_LIFECYCLE;
const IDLE_MS: usize = 30_000;
const ANSWER_MS: usize = 90_000;
const ANSWER_POLL_MS: usize = 250;
const RESPONSE_MAX: u64 = (MAX_PACK_BYTES as u64) + (2 << 20);

struct Fail(i32, String);

fn now() -> usize {
    mind::time::uptime_ms()
}

enum Link {
    Tcp(u32),
    Tls(u32),
}

struct Timed {
    link: Link,
    deadline: usize,
}

impl Timed {
    fn until(&self, ms: usize) -> usize {
        now().saturating_add(ms).min(self.deadline)
    }
}

impl Transport for Timed {
    fn send(&mut self, data: &[u8]) -> Result<(), http::Error> {
        let (mut sent, until) = (0, self.until(IDLE_MS));
        while sent < data.len() {
            let end = data.len().min(sent + 4096);
            let n = match self.link {
                Link::Tcp(s) => match socket::tcp_send(STACK, s, &data[sent..end]) {
                    Ok(Ok(n)) => n as usize,
                    _ => return Err(http::Error::Transport),
                },
                Link::Tls(s) => match tls::send(TLS, s, &data[sent..end]) {
                    Ok(Ok(n)) => n as usize,
                    Ok(Err(tls::Error::Again)) => 0,
                    _ => return Err(http::Error::Transport),
                },
            };
            if n == 0 {
                if now() >= until {
                    return Err(http::Error::Transport);
                }
                mind::time::sleep(5);
            }
            sent += n;
        }
        Ok(())
    }

    fn receive(&mut self, buffer: &mut [u8]) -> Result<usize, http::Error> {
        let (until, length) = (self.until(IDLE_MS), buffer.len().min(4096));
        loop {
            let got = match self.link {
                Link::Tcp(s) => match socket::tcp_receive(STACK, s, length as u32, &mut buffer[..length]) {
                    Ok(Ok(n)) => n as usize,
                    Ok(Err(socket::Error::Closed)) => return Ok(0),
                    Ok(Err(socket::Error::Again)) => 0,
                    _ => return Err(http::Error::Transport),
                },
                Link::Tls(s) => match tls::receive(TLS, s, length as u32, &mut buffer[..length]) {
                    Ok(Ok(n)) => n as usize,
                    Ok(Err(tls::Error::Closed)) => return Ok(0),
                    Ok(Err(tls::Error::Again)) => 0,
                    _ => return Err(http::Error::Transport),
                },
            };
            if got > 0 {
                return Ok(got);
            }
            if now() >= until {
                return Err(http::Error::Transport);
            }
            mind::time::sleep(5);
        }
    }
}

impl Drop for Timed {
    fn drop(&mut self) {
        let _ = match self.link {
            Link::Tcp(s) => socket::close(STACK, s).map(drop),
            Link::Tls(s) => tls::close(TLS, s).map(drop),
        };
    }
}

fn ipv4(text: &str) -> Option<u32> {
    let mut address = [0u8; 4];
    let mut parts = text.split('.');
    for byte in address.iter_mut() {
        *byte = parts.next()?.parse().ok()?;
    }
    parts.next().is_none().then_some(u32::from_be_bytes(address))
}

enum Refused {
    Grant,
    Fail(Fail),
}

impl From<Fail> for Refused {
    fn from(f: Fail) -> Self {
        Self::Fail(f)
    }
}

fn resolve(host: &str) -> Result<u32, Refused> {
    if let Some(address) = ipv4(host) {
        return Ok(address);
    }
    match socket::resolve(STACK, host, 0, 0, 5000) {
        Ok(Ok(address)) => Ok(address),
        Ok(Err(socket::Error::Denied)) => Err(Refused::Grant),
        Ok(Err(error)) => Err(Fail(args::NO_HOST, format!("{}: NOT RESOLVED ({:?})", host, error)).into()),
        Err(_) => Err(Fail(args::NO_HOST, format!("{}: NO NETWORK GRANT", host)).into()),
    }
}

fn ask_user(url: &Url, deadline: usize, redirected: bool, quiet: bool) -> Result<u32, Fail> {
    let why = if redirected { "a redirect from the Git repository URL" } else { "the Git repository URL on its command line" };
    let id = match socket::ask(STACK, url.host, url.port, why) {
        Ok(Ok(id)) => id,
        Ok(Err(error)) => {
            return Err(Fail(
                args::NO_CONNECTION,
                format!("{}:{}: NOT IN ITS GRANT, AND NOT ASKED ({:?})", url.host, url.port, error),
            ))
        }
        Err(_) => return Err(Fail(args::NO_CONNECTION, format!("{}: NO NETWORK GRANT", url.host))),
    };
    if !quiet {
        mind::println!("MGIT: {}:{} IS NOT IN ITS GRANT: THE USER IS ASKED", url.host, url.port);
    }
    let asked = now();
    loop {
        let ruling = match socket::asked(STACK, id) {
            Ok(Ok(ruling)) => ruling,
            _ => return Err(Fail(args::NO_CONNECTION, format!("{}:{}: ITS QUESTION WAS LOST", url.host, url.port))),
        };
        match ruling.state {
            socket::QuestionState::Allowed => return Ok(ruling.address),
            socket::QuestionState::Refused => {
                return Err(Fail(args::NO_CONNECTION, format!("{}:{}: REFUSED BY THE USER", url.host, url.port)))
            }
            socket::QuestionState::Pending if now() >= deadline => {
                return Err(Fail(args::TIMEOUT, String::from("THE TIME IS UP (--max-time)")))
            }
            socket::QuestionState::Pending if now() - asked >= ANSWER_MS => {
                return Err(Fail(args::NO_CONNECTION, format!("{}:{}: NO ANSWER TO ITS QUESTION", url.host, url.port)))
            }
            socket::QuestionState::Pending => {
                mind::time::sleep(ANSWER_POLL_MS);
            }
        }
    }
}

fn open_link(url: &Url, address: u32, deadline: usize) -> Result<Link, Refused> {
    let wait = deadline.saturating_sub(now()).clamp(1, 15_000) as u32;
    if url.https {
        let session = match tls::attach(TLS, SLOT_NETWORK) {
            Ok(Ok(session)) => session,
            Ok(Err(error)) => return Err(Fail(args::TLS_ERROR, format!("TLS: {:?}", error)).into()),
            Err(_) => return Err(Fail(args::TLS_ERROR, String::from("NO TLS CLIENT (THE LAUNCHER LENT NONE)")).into()),
        };
        let failed = match tls::connect(TLS, session, url.host, address, url.port, false, wait) {
            Ok(Ok(_)) => None,
            Ok(Err(tls::Error::Certificate)) => Some(Fail(args::CERTIFICATE, format!("{}: CERTIFICATE REFUSED", url.host)).into()),
            Ok(Err(tls::Error::Timeout)) => Some(Fail(args::TIMEOUT, format!("{}: NO ANSWER", url.host)).into()),
            Ok(Err(tls::Error::Denied)) => Some(Refused::Grant),
            Ok(Err(error @ (tls::Error::Refused | tls::Error::NoNetwork))) => {
                Some(Fail(args::NO_CONNECTION, format!("{}:{}: {:?}", url.host, url.port, error)).into())
            }
            Ok(Err(error)) => Some(Fail(args::TLS_ERROR, format!("{}: TLS {:?}", url.host, error)).into()),
            Err(error) => Some(Fail(args::TLS_ERROR, format!("{}: TLS {:?}", url.host, error)).into()),
        };
        if let Some(refused) = failed {
            let _ = tls::close(TLS, session);
            return Err(refused);
        }
        Ok(Link::Tls(session))
    } else {
        match socket::tcp_connect(STACK, address, url.port, wait) {
            Ok(Ok(sock)) => Ok(Link::Tcp(sock)),
            Ok(Err(socket::Error::Timeout)) => Err(Fail(args::TIMEOUT, format!("{}: NO ANSWER", url.host)).into()),
            Ok(Err(socket::Error::Denied)) => Err(Refused::Grant),
            Ok(Err(error)) => Err(Fail(args::NO_CONNECTION, format!("{}:{}: {:?}", url.host, url.port, error)).into()),
            Err(_) => Err(Fail(args::NO_CONNECTION, format!("{}: NO NETWORK GRANT", url.host)).into()),
        }
    }
}

fn connect(url: &Url, deadline: usize, redirected: bool, quiet: bool) -> Result<Box<Connection<Timed>>, Fail> {
    let link = match resolve(url.host).and_then(|addr| open_link(url, addr, deadline)) {
        Ok(link) => link,
        Err(Refused::Fail(f)) => return Err(f),
        Err(Refused::Grant) => match open_link(url, ask_user(url, deadline, redirected, quiet)?, deadline) {
            Ok(link) => link,
            Err(Refused::Fail(f)) => return Err(f),
            Err(Refused::Grant) => {
                return Err(Fail(args::NO_CONNECTION, format!("{}:{}: DENIED, THOUGH ALLOWED", url.host, url.port)))
            }
        },
    };
    Ok(Box::new(Connection::new(Timed { link, deadline })))
}

fn http_call(
    method: Method,
    full_url: &str,
    headers: &[(&str, &str)],
    payload: Option<&[u8]>,
    insecure_http: bool,
    quiet: bool,
    deadline: usize,
) -> Result<Vec<u8>, Fail> {
    let mut parser = mind::parse::Service(Endpoint(SLOT_PARSE));
    let mut current = String::from(full_url);
    let mut method_now = method;
    let mut with_body = payload.is_some();
    let mut followed = 0u32;

    loop {
        let url = Url::parse(&current).map_err(|_| Fail(args::BAD_URL, format!("{}: NOT AN http:// OR https:// URL", current)))?;
        if !url.https && !insecure_http {
            return Err(Fail(
                args::UNSUPPORTED_SCHEME,
                format!("{}: PLAIN HTTP, NOT ENCRYPTED: ADD --insecure-http", current),
            ));
        }
        if !url.https && !quiet && followed == 0 {
            mind::println!("MGIT: PLAIN HTTP TO {}, NOT ENCRYPTED", url.authority);
        }

        let mut conn = connect(&url, deadline, followed > 0, quiet)?;
        let mut slice_src: &[u8] = payload.unwrap_or(&[]);
        let body_arg = if with_body {
            Some((slice_src.len() as u64, &mut slice_src as &mut dyn http::Source))
        } else {
            None
        };
        let fail_http = |e: http::Error| -> Fail {
            match e {
                _ if now() >= deadline => Fail(args::TIMEOUT, String::from("THE TIME IS UP (--max-time)")),
                http::Error::Redirect => {
                    Fail(args::TOO_MANY_REDIRECTS, String::from("A REDIRECT NOT FOLLOWED (NO LOCATION, OR HTTPS TO HTTP)"))
                }
                http::Error::TooLarge => Fail(args::PROTOCOL_ERROR, String::from("REMOTE RESPONSE EXCEEDS PACK BOUND")),
                other => Fail(args::PROTOCOL_ERROR, format!("HTTP TRANSPORT/FRAMING: {:?}", other)),
            }
        };

        let mut response = conn.request(method_now, &url, headers, body_arg, &mut parser, true).map_err(fail_http)?;
        let head = response.head;
        if matches!(head.status, 301 | 302 | 303 | 307 | 308) {
            let mut next = [0u8; 2048];
            if let Some(r) = http::redirect(&url, method_now, &head, followed, &mut next).map_err(fail_http)? {
                current = String::from(core::str::from_utf8(&next[..r.length]).unwrap_or(""));
                method_now = r.method;
                with_body = with_body && r.keep_body;
                followed += 1;
                continue;
            }
        }
        if head.status != 200 {
            return Err(Fail(args::HTTP_ERROR, format!("HTTP {} FROM {}", head.status, current)));
        }
        let mut out = Vec::new();
        mind::http_coding::decode(&mut response, RESPONSE_MAX, &mut |piece| {
            out.extend_from_slice(piece);
            true
        })
        .map_err(fail_http)?;
        return Ok(out);
    }
}

/// Directory-confined VFS backend for `checkout::CheckoutFs`.
struct VfsScopedFs {
    base: String,
}

impl VfsScopedFs {
    /// Creates or opens `target_dir`, mints a directory-confined VFS scope into `SLOT_SCOPED_DIR`, activates
    /// `mind::fs::use_scope`, opens the scoped root immediately so `vfs_server` binds it to this task, and drops all
    /// broader VFS capabilities (`SLOT_FILE`, `SLOT_VFS`, `SLOT_STOREFS`) before any network data is read (MC-3.1, MC-3.4).
    fn confine(target_dir: &str, create: bool) -> Result<Self, Fail> {
        if mind::dev::cap_info(SLOT_FILE).0 == CAP_KIND_ENDPOINT {
            mind::fs::use_endpoint(Endpoint(SLOT_FILE));
        }
        let clean = target_dir.trim_end_matches('/');
        if clean.is_empty() {
            return Err(Fail(args::USAGE, String::from("TARGET DIRECTORY MUST NAME A SUBDIRECTORY OR VOLUME PATH")));
        }
        let dir = if create {
            Dir::create(clean).map_err(|e| Fail(args::WRITE_ERROR, format!("{}: {:?}", clean, e)))?
        } else {
            Dir::open(clean).map_err(|e| Fail(args::WRITE_ERROR, format!("{}: {:?}", clean, e)))?
        };
        dir.scope(create, SLOT_SCOPED_DIR)
            .map_err(|e| Fail(args::WRITE_ERROR, format!("{}: CANNOT CONFINE VFS SCOPE ({:?})", clean, e)))?;
        drop(dir);

        mind::fs::use_scope(Endpoint(SLOT_SCOPED_DIR), clean);
        // Open the scoped root at once so `vfs_server` records `scope.user = Some(pid)` before dropping wider caps.
        let _claimed = Dir::open(clean).map_err(|e| Fail(args::WRITE_ERROR, format!("{}: SCOPE OPEN FAILED ({:?})", clean, e)))?;
        for slot in [SLOT_FILE, SLOT_VFS, SLOT_STOREFS] {
            if mind::dev::cap_info(slot).0 != 0 {
                let _ = mind::ipc::drop_cap(slot);
            }
        }
        Ok(Self { base: String::from(clean) })
    }

    fn full_path(&self, rel: &str) -> String {
        if rel.is_empty() {
            return self.base.clone();
        }
        if self.base.ends_with(':') {
            format!("{}{}", self.base, rel)
        } else {
            format!("{}/{}", self.base, rel)
        }
    }
}

impl CheckoutFs for VfsScopedFs {
    type Error = mind::fs::Error;

    fn mkdir(&mut self, rel_path: &str) -> Result<(), Self::Error> {
        let full = self.full_path(rel_path);
        Dir::create(&full).map(drop)
    }

    fn write_file(&mut self, rel_path: &str, data: &[u8]) -> Result<(), Self::Error> {
        let full = self.full_path(rel_path);
        let mut f = File::create(&full)?;
        f.write_at(0, data)?;
        if f.size() > data.len() {
            f.truncate(data.len())?;
        }
        Ok(())
    }

    fn read_file(&mut self, rel_path: &str) -> Result<Vec<u8>, Self::Error> {
        let full = self.full_path(rel_path);
        let f = File::open(&full)?;
        let mut buf = alloc::vec![0u8; f.size()];
        let n = f.read_at(0, &mut buf)?;
        buf.truncate(n);
        Ok(buf)
    }

    fn remove_file(&mut self, rel_path: &str) -> Result<(), Self::Error> {
        let full = self.full_path(rel_path);
        match mind::fs::remove(&full) {
            Ok(()) | Err(mind::fs::Error::NotFound) => Ok(()),
            Err(e) => Err(e),
        }
    }

    fn flush(&mut self) -> Result<(), Self::Error> {
        Dir::open(&self.base)?.flush()
    }
}

fn map_protocol_err(e: protocol::Error) -> Fail {
    Fail(args::PROTOCOL_ERROR, format!("GIT PROTOCOL: {:?}", e))
}

fn map_pack_err(e: pack::Error) -> Fail {
    Fail(args::INTEGRITY_ERROR, format!("PACKFILE REFUSED: {:?}", e))
}

fn map_checkout_err(e: checkout::Error<mind::fs::Error>) -> Fail {
    match e {
        checkout::Error::Fs(fe) => Fail(args::WRITE_ERROR, format!("VFS: {:?}", fe)),
        checkout::Error::UnsupportedMode { path, mode, kind } => Fail(
            args::INTEGRITY_ERROR,
            format!("REFUSED MODE {:06o} ({}, NOT REPRESENTABLE ON FAT): {}", mode, kind, path),
        ),
        other => Fail(args::INTEGRITY_ERROR, format!("CHECKOUT REFUSED: {:?}", other)),
    }
}

fn discover_refs(
    repo_url: &str,
    want_v2: bool,
    insecure_http: bool,
    quiet: bool,
    deadline: usize,
) -> Result<(Advertisement, Vec<protocol::Ref>, Option<String>), Fail> {
    let info_url = format!("{}/info/refs?service=git-upload-pack", repo_url);
    let headers: &[(&str, &str)] = if want_v2 { &[("Git-Protocol", "version=2")] } else { &[] };
    let body = http_call(Method::Get, &info_url, headers, None, insecure_http, quiet, deadline)?;
    let adv = protocol::parse_advertisement(&body).map_err(map_protocol_err)?;
    match &adv {
        Advertisement::V1 { refs, capabilities } => Ok((adv.clone(), refs.clone(), capabilities.symref_head.clone())),
        Advertisement::V2 { has_ls_refs, .. } => {
            if !has_ls_refs {
                return Err(Fail(args::PROTOCOL_ERROR, String::from("GIT PROTOCOL V2 SERVER LACKS ls-refs")));
            }
            let ls_body = protocol::build_v2_ls_refs().map_err(map_protocol_err)?;
            let post_url = format!("{}/git-upload-pack", repo_url);
            let ls_headers = [
                ("Content-Type", "application/x-git-upload-pack-request"),
                ("Accept", "application/x-git-upload-pack-result"),
                ("Git-Protocol", "version=2"),
            ];
            let resp = http_call(Method::Post, &post_url, &ls_headers, Some(&ls_body), insecure_http, quiet, deadline)?;
            let (refs, symref) = protocol::parse_v2_ls_refs(&resp).map_err(map_protocol_err)?;
            Ok((adv, refs, symref))
        }
    }
}

fn fetch_and_checkout(
    fs: &mut VfsScopedFs,
    repo_url: &str,
    requested_ref: Option<&str>,
    depth: Option<u32>,
    existing: Option<&checkout::RepoState>,
    o: &Options,
    deadline: usize,
) -> Result<CheckoutReport, Fail> {
    if !o.quiet {
        mind::println!("MGIT: {}", sha1::PROVENANCE_NOTICE);
    }
    let (adv, refs, symref) = discover_refs(repo_url, o.protocol_v2, o.insecure_http, o.quiet, deadline)?;
    let (want_oid, resolved_ref) = protocol::select_ref(&refs, symref.as_deref(), requested_ref).map_err(map_protocol_err)?;

    let existing_shallows = existing.map_or(&[][..], |s| s.shallows.as_slice());
    let mut haves = Vec::new();
    if let Some(prev_head) = existing.and_then(|s| s.head) {
        if prev_head == want_oid {
            let count = existing.map_or(0, |s| s.index.len());
            if !o.quiet {
                mind::println!("MGIT: ALREADY AT {} ({}, {} FILES)", want_oid, resolved_ref, count);
            }
            let (_, verified) = checkout::verify_worktree(fs).map_err(map_checkout_err)?;
            return Ok(CheckoutReport {
                commit: prev_head,
                tree: sha1::ObjectId::ZERO,
                files_written: 0,
                files_verified: verified,
                files_removed: 0,
                executables: Vec::new(),
                skipped: Vec::new(),
            });
        }
        haves.push(prev_head);
    }

    let fetch_req = FetchRequest {
        want: want_oid,
        depth,
        existing_shallows,
        haves: &haves,
        quiet: o.quiet,
    };

    let post_url = format!("{}/git-upload-pack", repo_url);
    let upload_result = match &adv {
        Advertisement::V1 { capabilities, .. } => {
            let req_bytes = protocol::build_v1_upload_request(capabilities, &fetch_req).map_err(map_protocol_err)?;
            let headers = [
                ("Content-Type", "application/x-git-upload-pack-request"),
                ("Accept", "application/x-git-upload-pack-result"),
            ];
            let resp = http_call(Method::Post, &post_url, &headers, Some(&req_bytes), o.insecure_http, o.quiet, deadline)?;
            protocol::parse_v1_upload_response(&resp, capabilities.sideband).map_err(map_protocol_err)?
        }
        Advertisement::V2 { capabilities, has_fetch, .. } => {
            if !has_fetch {
                return Err(Fail(args::PROTOCOL_ERROR, String::from("GIT PROTOCOL V2 SERVER LACKS fetch")));
            }
            let req_bytes = protocol::build_v2_fetch_request(capabilities, &fetch_req).map_err(map_protocol_err)?;
            let headers = [
                ("Content-Type", "application/x-git-upload-pack-request"),
                ("Accept", "application/x-git-upload-pack-result"),
                ("Git-Protocol", "version=2"),
            ];
            let resp = http_call(Method::Post, &post_url, &headers, Some(&req_bytes), o.insecure_http, o.quiet, deadline)?;
            protocol::parse_v2_fetch_response(&resp).map_err(map_protocol_err)?
        }
    };

    let existing_index = existing.map(|s| s.index.clone()).unwrap_or_default();
    let store = {
        // Pre-borrow `fs` through a RefCell so external base lookup works cleanly if thin/incremental objects are needed.
        let fs_cell = core::cell::RefCell::new(&mut *fs);
        pack::unpack(&upload_result.packfile, &Limits::default(), &|oid| {
            let mut guard = fs_cell.borrow_mut();
            checkout::load_local_object(*guard, &existing_index, oid)
        })
        .map_err(map_pack_err)?
    };

    let report = checkout::checkout_commit(
        fs,
        &store,
        want_oid,
        repo_url,
        &resolved_ref,
        existing,
        &upload_result.shallows,
        &upload_result.unshallows,
        o.skip_unsupported,
    )
    .map_err(map_checkout_err)?;

    if !o.quiet {
        if !report.executables.is_empty() {
            mind::println!(
                "MGIT: NOTE: FAT KEEPS NO EXECUTABLE BIT (MODE 100755 ON {} FILE(S): {})",
                report.executables.len(),
                report.executables.join(", ")
            );
        }
        for s in &report.skipped {
            mind::println!("MGIT: NOTE: SKIPPED UNREPRESENTABLE MODE {:06o} ({}): {}", s.mode, s.kind, s.path);
        }
        mind::println!(
            "MGIT: CHECKED OUT {} (TREE {}, {} OBJECTS, {} WRITTEN, {} VERIFIED, {} REMOVED)",
            report.commit,
            report.tree,
            store.len(),
            report.files_written,
            report.files_verified,
            report.files_removed
        );
    }
    Ok(report)
}

fn run(o: &Options) -> Result<(), Fail> {
    let deadline = o.max_time.map_or(usize::MAX, |s| now().saturating_add(s as usize * 1000));
    match &o.command {
        Command::Clone { url, dir, branch, depth } => {
            let mut fs = VfsScopedFs::confine(dir, true)?;
            fetch_and_checkout(&mut fs, url, branch.as_deref(), *depth, None, o, deadline).map(drop)
        }
        Command::Fetch { dir, branch, depth } => {
            let mut fs = VfsScopedFs::confine(dir, true)?;
            let existing = checkout::read_repo_state(&mut fs).map_err(map_checkout_err)?;
            let url = existing
                .url
                .clone()
                .ok_or_else(|| Fail(args::INTEGRITY_ERROR, String::from(".mgit/config NAMES NO REMOTE URL")))?;
            let target_ref = branch.clone().or_else(|| existing.tracked_ref.clone());
            fetch_and_checkout(&mut fs, &url, target_ref.as_deref(), *depth, Some(&existing), o, deadline).map(drop)
        }
        Command::Verify { dir } => {
            let mut fs = VfsScopedFs::confine(dir, false)?;
            let (head, count) = checkout::verify_worktree(&mut fs).map_err(map_checkout_err)?;
            if !o.quiet {
                mind::println!("MGIT: {}", sha1::PROVENANCE_NOTICE);
                mind::println!("MGIT: VERIFIED {} ({} FILES MATCH THEIR GIT BLOB SHA-1)", head, count);
            }
            Ok(())
        }
        Command::LsRemote { url } => {
            if !o.quiet {
                mind::println!("MGIT: {}", sha1::PROVENANCE_NOTICE);
            }
            let (_, refs, _) = discover_refs(url, o.protocol_v2, o.insecure_http, o.quiet, deadline)?;
            for r in &refs {
                mind::println!("{}\t{}", r.oid, r.name);
            }
            Ok(())
        }
    }
}

mind::entry!(main);
fn main(_info: &'static BootInfo) {
    mind::about!("mgit — read-only Git Smart HTTPS client for fetching and verifying source trees (650-DEV-0001).\nUsage:\n  mgit clone [--depth N] [-b REF] [--v2] [--skip-unsupported] [-s] [-m S] URL DIR\n  mgit fetch [--depth N] [-b REF] [--v2] [--skip-unsupported] [-s] [-m S] DIR [REF]\n  mgit verify [-s] DIR\n  mgit ls-remote [--v2] [-s] [-m S] URL\nOptions:\n  --depth N           shallow clone/fetch of N commits (depth 1 first)\n  -b, --branch REF    branch, tag or 40-hex commit OID (default: HEAD)\n  --v2                request Git Smart HTTP protocol version 2\n  --skip-unsupported  skip and report symlinks (120000) and submodules (160000) instead of refusing\n  --insecure-http     allow unencrypted http:// (refused by default)\n  -s, --quiet         suppress notices   -m, --max-time S  overall timeout in seconds\nNotice (MC-12.3): Git SHA-1 object IDs verify what bytes were fetched, not who wrote them; authenticity comes from\na signed manifest (issue 350). FAT keeps no executable bits or symbolic links; unrepresentable modes are reported.");
    let code = match args::split(mind::process::args_str()).and_then(|words| args::parse(&words)) {
        Err(why) => {
            mind::println!("MGIT: {} (help mgit)", why);
            args::USAGE
        }
        Ok(options) => match run(&options) {
            Ok(()) => args::OK,
            Err(Fail(code, why)) => {
                if !options.quiet {
                    mind::println!("MGIT: {}", why);
                }
                code
            }
        },
    };
    mind::process::exit_with(code as u32)
}
