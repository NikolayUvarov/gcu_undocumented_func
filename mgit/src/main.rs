#![no_std]
#![no_main]
// mgit (650-DEV-0001, 650-DEV-0008): stage 1 of issue 650, a read-only Smart HTTPS and Smart SSH git client
// (`clone`, `fetch`, `verify`, `ls-remote`, `ssh-key`). HTTPS goes through the launcher's TLS client
// (BADGE_TLS_NO_DEVICE) over the program's flow grant; plain HTTP requires --insecure-http. SSH goes through the SSH
// service (`mind:ssh@1.1.0`, SLOT_SSH) over the same flow grant with `term = ""` (no PTY) running `git-upload-pack`,
// pinned to the server's ssh-ed25519 host-key SHA-256 (`--ssh-pin`, MC-11.6) and authenticated by keystore's
// `ssh-login` signature without exposing the private key (MC-11.9). Before any network traffic or pack parsing begins,
// `mgit` narrows its VFS authority to a directory-scoped handle on the target directory and drops its broader VFS
// endpoints (MC-3.1, MC-3.4). Git SHA-1DC object IDs detect cryptanalytic SHA-1 collisions and verify what bytes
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
use args::{Command, Options, RemoteSpec, SshRemote};
use checkout::{CheckoutFs, CheckoutReport};
use mind::abi::{
    BootInfo, CAP_KIND_ENDPOINT, SLOT_FILE, SLOT_LIFECYCLE, SLOT_NETWORK, SLOT_PARSE, SLOT_SSH, SLOT_STOREFS, SLOT_TLS,
    SLOT_VFS,
};
use mind::fs::{Dir, File};
use mind::http::{self, Connection, Method, Transport, Url};
use mind::idl::{socket, ssh};
pub(crate) use mind::inflate;
use mind::ipc::Endpoint;
use mind::tls;
use pack::Limits;
use protocol::{Advertisement, FetchRequest, UploadPackResult, MAX_PACK_BYTES};

mind::request!(
    REQUEST_CONSOLE | REQUEST_NETWORK | REQUEST_PARSE | REQUEST_TLS | REQUEST_SSH | REQUEST_FILES,
    memory: 96
);

const STACK: Endpoint = Endpoint(SLOT_NETWORK);
const TLS: Endpoint = Endpoint(SLOT_TLS);
const SSH: Endpoint = Endpoint(SLOT_SSH);
// Unused fixed slot in `mgit` (we do not request REQUEST_LIFECYCLE) where `Dir::scope` places the confined directory cap.
const SLOT_SCOPED_DIR: usize = SLOT_LIFECYCLE;
const IDLE_MS: usize = 30_000;
const ANSWER_MS: usize = 90_000;
const ANSWER_POLL_MS: usize = 250;
const SSH_SEND_MAX: usize = 4096;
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

fn ask_host_grant(host: &str, port: u16, deadline: usize, redirected: bool, quiet: bool) -> Result<u32, Fail> {
    let why = if redirected {
        "a redirect from the Git repository URL"
    } else {
        "the Git repository URL on its command line"
    };
    let id = match socket::ask(STACK, host, port, why) {
        Ok(Ok(id)) => id,
        Ok(Err(error)) => {
            return Err(Fail(
                args::NO_CONNECTION,
                format!("{}:{}: NOT IN ITS GRANT, AND NOT ASKED ({:?})", host, port, error),
            ))
        }
        Err(_) => return Err(Fail(args::NO_CONNECTION, format!("{}: NO NETWORK GRANT", host))),
    };
    if !quiet {
        mind::println!("MGIT: {}:{} IS NOT IN ITS GRANT: THE USER IS ASKED", host, port);
    }
    let asked = now();
    loop {
        let ruling = match socket::asked(STACK, id) {
            Ok(Ok(ruling)) => ruling,
            _ => return Err(Fail(args::NO_CONNECTION, format!("{}:{}: ITS QUESTION WAS LOST", host, port))),
        };
        match ruling.state {
            socket::QuestionState::Allowed => return Ok(ruling.address),
            socket::QuestionState::Refused => {
                return Err(Fail(args::NO_CONNECTION, format!("{}:{}: REFUSED BY THE USER", host, port)))
            }
            socket::QuestionState::Pending if now() >= deadline => {
                return Err(Fail(args::TIMEOUT, String::from("THE TIME IS UP (--max-time)")))
            }
            socket::QuestionState::Pending if now() - asked >= ANSWER_MS => {
                return Err(Fail(args::NO_CONNECTION, format!("{}:{}: NO ANSWER TO ITS QUESTION", host, port)))
            }
            socket::QuestionState::Pending => {
                mind::time::sleep(ANSWER_POLL_MS);
            }
        }
    }
}

fn resolve_or_ask(host: &str, port: u16, deadline: usize, quiet: bool) -> Result<u32, Fail> {
    match resolve(host) {
        Ok(addr) => Ok(addr),
        Err(Refused::Fail(f)) => Err(f),
        Err(Refused::Grant) => ask_host_grant(host, port, deadline, false, quiet),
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
        Err(Refused::Grant) => match open_link(url, ask_host_grant(url.host, url.port, deadline, redirected, quiet)?, deadline) {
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

/// Unified Smart-Git transport over stateless HTTP(S) or stateful SSH (`mind:ssh@1.1.0`).
trait GitTransport {
    fn discover_refs(&mut self) -> Result<(Advertisement, Vec<protocol::Ref>, Option<String>), Fail>;
    fn upload_pack(&mut self, adv: &Advertisement, req: &FetchRequest<'_>) -> Result<UploadPackResult, Fail>;
    fn close_idle(&mut self) {}
}

struct HttpGitTransport {
    repo_url: String,
    want_v2: bool,
    insecure_http: bool,
    quiet: bool,
    deadline: usize,
}

impl GitTransport for HttpGitTransport {
    fn discover_refs(&mut self) -> Result<(Advertisement, Vec<protocol::Ref>, Option<String>), Fail> {
        let info_url = format!("{}/info/refs?service=git-upload-pack", self.repo_url);
        let headers: &[(&str, &str)] = if self.want_v2 { &[("Git-Protocol", "version=2")] } else { &[] };
        let body = http_call(Method::Get, &info_url, headers, None, self.insecure_http, self.quiet, self.deadline)?;
        let adv = protocol::parse_advertisement(&body).map_err(map_protocol_err)?;
        match &adv {
            Advertisement::V1 { refs, capabilities } => Ok((adv.clone(), refs.clone(), capabilities.symref_head.clone())),
            Advertisement::V2 { has_ls_refs, .. } => {
                if !has_ls_refs {
                    return Err(Fail(args::PROTOCOL_ERROR, String::from("GIT PROTOCOL V2 SERVER LACKS ls-refs")));
                }
                let ls_body = protocol::build_v2_ls_refs().map_err(map_protocol_err)?;
                let post_url = format!("{}/git-upload-pack", self.repo_url);
                let ls_headers = [
                    ("Content-Type", "application/x-git-upload-pack-request"),
                    ("Accept", "application/x-git-upload-pack-result"),
                    ("Git-Protocol", "version=2"),
                ];
                let resp = http_call(
                    Method::Post,
                    &post_url,
                    &ls_headers,
                    Some(&ls_body),
                    self.insecure_http,
                    self.quiet,
                    self.deadline,
                )?;
                let (refs, symref) = protocol::parse_v2_ls_refs(&resp).map_err(map_protocol_err)?;
                Ok((adv, refs, symref))
            }
        }
    }

    fn upload_pack(&mut self, adv: &Advertisement, req: &FetchRequest<'_>) -> Result<UploadPackResult, Fail> {
        let post_url = format!("{}/git-upload-pack", self.repo_url);
        match adv {
            Advertisement::V1 { capabilities, .. } => {
                let req_bytes = protocol::build_v1_upload_request(capabilities, req).map_err(map_protocol_err)?;
                let headers = [
                    ("Content-Type", "application/x-git-upload-pack-request"),
                    ("Accept", "application/x-git-upload-pack-result"),
                ];
                let resp = http_call(
                    Method::Post,
                    &post_url,
                    &headers,
                    Some(&req_bytes),
                    self.insecure_http,
                    self.quiet,
                    self.deadline,
                )?;
                protocol::parse_v1_upload_response(&resp, capabilities.sideband).map_err(map_protocol_err)
            }
            Advertisement::V2 { capabilities, has_fetch, .. } => {
                if !has_fetch {
                    return Err(Fail(args::PROTOCOL_ERROR, String::from("GIT PROTOCOL V2 SERVER LACKS fetch")));
                }
                let req_bytes = protocol::build_v2_fetch_request(capabilities, req).map_err(map_protocol_err)?;
                let headers = [
                    ("Content-Type", "application/x-git-upload-pack-request"),
                    ("Accept", "application/x-git-upload-pack-result"),
                    ("Git-Protocol", "version=2"),
                ];
                let resp = http_call(
                    Method::Post,
                    &post_url,
                    &headers,
                    Some(&req_bytes),
                    self.insecure_http,
                    self.quiet,
                    self.deadline,
                )?;
                protocol::parse_v2_fetch_response(&resp).map_err(map_protocol_err)
            }
        }
    }
}

fn map_ssh_err(host: &str, port: u16, err: ssh::Error) -> Fail {
    match err {
        ssh::Error::HostKey => Fail(
            args::CERTIFICATE,
            format!("{}:{}: SSH HOST KEY DOES NOT MATCH --ssh-pin (REFUSED; MC-11.6)", host, port),
        ),
        ssh::Error::Timeout => Fail(args::TIMEOUT, format!("{}:{}: SSH TIMEOUT", host, port)),
        ssh::Error::NoNetwork | ssh::Error::Refused => {
            Fail(args::NO_CONNECTION, format!("{}:{}: SSH {:?}", host, port, err))
        }
        ssh::Error::Denied => Fail(args::NO_CONNECTION, format!("{}:{}: DENIED BY NETWORK POLICY", host, port)),
        ssh::Error::NoKey => Fail(
            args::SSH_ERROR,
            String::from("SSH: NO SIGNATURE FROM KEYSTORE (NO DEVICE KEY OR LOGIN BUDGET USED)"),
        ),
        other => Fail(args::SSH_ERROR, format!("{}:{}: SSH {:?}", host, port, other)),
    }
}

fn ensure_ssh_service() -> Result<(), Fail> {
    if mind::dev::cap_info(SLOT_SSH).0 != CAP_KIND_ENDPOINT || mind::dev::cap_info(SLOT_NETWORK).0 != CAP_KIND_ENDPOINT {
        return Err(Fail(
            args::SSH_ERROR,
            String::from("NO SSH CLIENT OR NETWORK GRANT WAS LENT (START mgit FROM THE SHELL WITH ssh ALLOWED)"),
        ));
    }
    Ok(())
}

struct SshChunkMeta {
    got: usize,
    closed: bool,
    ended: bool,
    exit_status: u32,
}

/// Zero-copy `mind:ssh@1.1.0` `receive` (method 11) directly into `dst`, avoiding the 64 KiB stack footprint of
/// materializing `ssh::Output` (`List<u8, 16384>`) by value on the user stack.
fn ssh_receive_into(
    session: u32,
    wait_ms: u32,
    dst: &mut Vec<u8>,
    max_total: usize,
) -> mind::sys::Result<core::result::Result<Option<SshChunkMeta>, ssh::Error>> {
    use mind::idl::codec::{self, Reader, Wire, Writer};
    use mind::idl::wire;
    use mind::mem::Pages;
    use mind::sys::Error as SysError;

    let mut buffer = wire::Wiped(Pages::new(20480).ok_or(SysError::NoMemory)?);
    let length = {
        let mut w = Writer::new(buffer.as_mut_slice());
        session.encode(&mut w).ok_or(SysError::Invalid)?;
        wait_ms.encode(&mut w).ok_or(SysError::Invalid)?;
        w.len()
    };
    let reply = wire::call_buffer(SSH, 11 | (ssh::VERSION.0 as usize) << 8, &buffer, length)?;
    if let Some(code) = wire::enum_error(&reply)? {
        return Ok(Err(ssh::Error::from_code(code).ok_or(SysError::Invalid)?));
    }
    let length = wire::buffer_reply(&reply, 16392, false, false)?.ok_or(SysError::Invalid)?;
    let mut r = Reader::new(&buffer.as_slice()[..length]);
    let slice = codec::decode_bytes::<16384>(&mut r).ok_or(SysError::Invalid)?;
    let closed = <bool as Wire>::decode(&mut r).ok_or(SysError::Invalid)?;
    let ended = <bool as Wire>::decode(&mut r).ok_or(SysError::Invalid)?;
    let exit_status = <u32 as Wire>::decode(&mut r).ok_or(SysError::Invalid)?;
    if !r.done() {
        return Err(SysError::Invalid);
    }
    if dst.len().saturating_add(slice.len()) > max_total {
        return Ok(Ok(None));
    }
    dst.extend_from_slice(slice);
    Ok(Ok(Some(SshChunkMeta {
        got: slice.len(),
        closed,
        ended,
        exit_status,
    })))
}

struct SshGitTransport {
    remote: SshRemote,
    session: u32,
    rx_buf: Vec<u8>,
    closed: bool,
    exit_status: Option<u32>,
    deadline: usize,
}

impl SshGitTransport {
    fn open(remote: SshRemote, pin: [u8; 32], quiet: bool, deadline: usize) -> Result<Self, Fail> {
        ensure_ssh_service()?;
        let cmd = remote.upload_pack_command().map_err(|e| Fail(args::BAD_URL, e))?;
        let mut address = resolve_or_ask(&remote.host, remote.port, deadline, quiet)?;
        let session = match ssh::attach(SSH, SLOT_NETWORK) {
            Ok(Ok(s)) => s,
            Ok(Err(e)) => return Err(map_ssh_err(&remote.host, remote.port, e)),
            Err(_) => return Err(Fail(args::SSH_ERROR, String::from("SSH SERVICE UNREACHABLE"))),
        };
        let wait_ms = deadline.saturating_sub(now()).clamp(100, 15_000) as u32;
        // `term = ""` requests a clean non-PTY binary command channel running `git-upload-pack '<path>'`.
        let first = ssh::terminal(
            SSH,
            session,
            address,
            remote.port,
            &remote.user,
            &pin,
            "",
            80,
            24,
            &cmd,
            wait_ms,
        );
        let res = match first {
            Ok(Err(ssh::Error::Denied)) => {
                address = ask_host_grant(&remote.host, remote.port, deadline, false, quiet)?;
                let wait_retry = deadline.saturating_sub(now()).clamp(100, 15_000) as u32;
                ssh::terminal(
                    SSH,
                    session,
                    address,
                    remote.port,
                    &remote.user,
                    &pin,
                    "",
                    80,
                    24,
                    &cmd,
                    wait_retry,
                )
            }
            other => other,
        };
        if let Err(fail) = match res {
            Ok(Ok(())) => Ok(()),
            Ok(Err(e)) => Err(map_ssh_err(&remote.host, remote.port, e)),
            Err(_) => Err(Fail(args::SSH_ERROR, String::from("SSH SERVICE CALL FAILED"))),
        } {
            let _ = ssh::close(SSH, session);
            return Err(fail);
        }
        Ok(Self {
            remote,
            session,
            rx_buf: Vec::new(),
            closed: false,
            exit_status: None,
            deadline,
        })
    }

    fn pull_once(&mut self, wait_ms: u32) -> Result<usize, Fail> {
        if self.closed {
            return Ok(0);
        }
        if now() >= self.deadline {
            return Err(Fail(args::TIMEOUT, String::from("THE TIME IS UP (--max-time)")));
        }
        let w = wait_ms.min(self.deadline.saturating_sub(now()).min(1000) as u32);
        let meta = match ssh_receive_into(self.session, w, &mut self.rx_buf, RESPONSE_MAX as usize) {
            Ok(Ok(Some(m))) => m,
            Ok(Ok(None)) => {
                return Err(Fail(args::PROTOCOL_ERROR, String::from("REMOTE SSH STREAM EXCEEDS PACK BOUND")));
            }
            Ok(Err(ssh::Error::Closed)) => {
                self.closed = true;
                return Ok(0);
            }
            Ok(Err(e)) => return Err(map_ssh_err(&self.remote.host, self.remote.port, e)),
            Err(_) => return Err(Fail(args::SSH_ERROR, String::from("SSH RECEIVE IPC FAILED"))),
        };
        if meta.ended {
            self.exit_status = Some(meta.exit_status);
        }
        if meta.closed {
            self.closed = true;
        }
        Ok(meta.got)
    }

    fn send_all(&mut self, data: &[u8]) -> Result<(), Fail> {
        let mut sent = 0usize;
        let until = now().saturating_add(IDLE_MS).min(self.deadline);
        while sent < data.len() {
            if now() >= until {
                return Err(Fail(args::TIMEOUT, String::from("SSH SEND TIMED OUT")));
            }
            let end = data.len().min(sent + SSH_SEND_MAX);
            match ssh::send(SSH, self.session, &data[sent..end]) {
                Ok(Ok(0)) => {
                    // Remote window full: drain any pending incoming bytes and retry.
                    let _ = self.pull_once(50)?;
                }
                Ok(Ok(n)) => {
                    sent += (n as usize).min(end - sent);
                }
                Ok(Err(e)) => return Err(map_ssh_err(&self.remote.host, self.remote.port, e)),
                Err(_) => return Err(Fail(args::SSH_ERROR, String::from("SSH SEND IPC FAILED"))),
            }
        }
        Ok(())
    }

    fn read_pkt_section(&mut self) -> Result<Vec<u8>, Fail> {
        let mut idle_until = now().saturating_add(IDLE_MS).min(self.deadline);
        loop {
            if let Some(end) = protocol::pkt_section_end(&self.rx_buf).map_err(map_protocol_err)? {
                let frame: Vec<u8> = self.rx_buf.drain(..end).collect();
                return Ok(frame);
            }
            if self.closed {
                return Err(Fail(
                    args::PROTOCOL_ERROR,
                    format!(
                        "SSH git-upload-pack CLOSED BEFORE TERMINATING FLUSH (EXIT {:?})",
                        self.exit_status
                    ),
                ));
            }
            if now() >= idle_until {
                return Err(Fail(args::TIMEOUT, String::from("SSH git-upload-pack TIMED OUT")));
            }
            let got = self.pull_once(250)?;
            if got > 0 {
                idle_until = now().saturating_add(IDLE_MS).min(self.deadline);
            }
        }
    }

    fn read_until_closed(&mut self) -> Result<Vec<u8>, Fail> {
        let mut idle_until = now().saturating_add(IDLE_MS).min(self.deadline);
        while !self.closed {
            if now() >= idle_until {
                return Err(Fail(args::TIMEOUT, String::from("SSH PACK STREAM TIMED OUT")));
            }
            let got = self.pull_once(250)?;
            if got > 0 {
                idle_until = now().saturating_add(IDLE_MS).min(self.deadline);
            }
        }
        Ok(core::mem::take(&mut self.rx_buf))
    }
}

impl Drop for SshGitTransport {
    fn drop(&mut self) {
        let _ = ssh::close(SSH, self.session);
    }
}

impl GitTransport for SshGitTransport {
    fn discover_refs(&mut self) -> Result<(Advertisement, Vec<protocol::Ref>, Option<String>), Fail> {
        let adv_bytes = self.read_pkt_section()?;
        let adv = protocol::parse_advertisement(&adv_bytes).map_err(map_protocol_err)?;
        match &adv {
            Advertisement::V1 { refs, capabilities } => Ok((adv.clone(), refs.clone(), capabilities.symref_head.clone())),
            Advertisement::V2 { has_ls_refs, .. } => {
                if !has_ls_refs {
                    return Err(Fail(args::PROTOCOL_ERROR, String::from("GIT PROTOCOL V2 SERVER LACKS ls-refs")));
                }
                let ls_req = protocol::build_v2_ls_refs().map_err(map_protocol_err)?;
                self.send_all(&ls_req)?;
                let ls_resp = self.read_pkt_section()?;
                let (refs, symref) = protocol::parse_v2_ls_refs(&ls_resp).map_err(map_protocol_err)?;
                Ok((adv, refs, symref))
            }
        }
    }

    fn upload_pack(&mut self, adv: &Advertisement, req: &FetchRequest<'_>) -> Result<UploadPackResult, Fail> {
        // Suppress raw stderr progress chatter over SSH channels whenever the server offers `no-progress`.
        let ssh_req = FetchRequest {
            want: req.want,
            depth: req.depth,
            existing_shallows: req.existing_shallows,
            haves: req.haves,
            quiet: true,
        };
        match adv {
            Advertisement::V1 { capabilities, .. } => {
                let req_bytes = protocol::build_v1_upload_request(capabilities, &ssh_req).map_err(map_protocol_err)?;
                self.send_all(&req_bytes)?;
                let resp = self.read_until_closed()?;
                protocol::parse_v1_upload_response(&resp, capabilities.sideband).map_err(map_protocol_err)
            }
            Advertisement::V2 { capabilities, has_fetch, .. } => {
                if !has_fetch {
                    return Err(Fail(args::PROTOCOL_ERROR, String::from("GIT PROTOCOL V2 SERVER LACKS fetch")));
                }
                let req_bytes = protocol::build_v2_fetch_request(capabilities, &ssh_req).map_err(map_protocol_err)?;
                self.send_all(&req_bytes)?;
                let mut flush = Vec::new();
                pkt::encode_flush(&mut flush);
                let _ = self.send_all(&flush);
                let resp = self.read_until_closed()?;
                protocol::parse_v2_fetch_response(&resp).map_err(map_protocol_err)
            }
        }
    }

    fn close_idle(&mut self) {
        let mut flush = Vec::new();
        pkt::encode_flush(&mut flush);
        let _ = self.send_all(&flush);
    }
}

fn open_git_transport(
    repo_url: &str,
    effective_pin: Option<[u8; 32]>,
    o: &Options,
    deadline: usize,
) -> Result<(Box<dyn GitTransport>, Option<[u8; 32]>), Fail> {
    match args::parse_remote(repo_url).map_err(|e| Fail(args::BAD_URL, e))? {
        RemoteSpec::Http(http_url) => Ok((
            Box::new(HttpGitTransport {
                repo_url: http_url,
                want_v2: o.protocol_v2,
                insecure_http: o.insecure_http,
                quiet: o.quiet,
                deadline,
            }),
            None,
        )),
        RemoteSpec::Ssh(ssh_remote) => {
            let pin = args::require_ssh_pin(&ssh_remote, effective_pin).map_err(|e| Fail(args::CERTIFICATE, e))?;
            let t = SshGitTransport::open(ssh_remote, pin, o.quiet, deadline)?;
            Ok((Box::new(t), Some(pin)))
        }
    }
}

fn format_hex_32(bytes: &[u8; 32]) -> String {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut out = [0u8; 64];
    for (i, &b) in bytes.iter().enumerate() {
        out[i * 2] = HEX[(b >> 4) as usize];
        out[i * 2 + 1] = HEX[(b & 0x0F) as usize];
    }
    String::from(core::str::from_utf8(&out).unwrap_or(""))
}

fn format_openssh_sha256(bytes: &[u8; 32]) -> String {
    const B64: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut s = String::from("SHA256:");
    let mut i = 0;
    while i + 3 <= 32 {
        let v = ((bytes[i] as u32) << 16) | ((bytes[i + 1] as u32) << 8) | (bytes[i + 2] as u32);
        s.push(B64[((v >> 18) & 0x3F) as usize] as char);
        s.push(B64[((v >> 12) & 0x3F) as usize] as char);
        s.push(B64[((v >> 6) & 0x3F) as usize] as char);
        s.push(B64[(v & 0x3F) as usize] as char);
        i += 3;
    }
    // Remaining 2 bytes (30, 31) -> 3 base64 characters without `=` padding, matching OpenSSH fingerprints.
    let v = ((bytes[30] as u32) << 16) | ((bytes[31] as u32) << 8);
    s.push(B64[((v >> 18) & 0x3F) as usize] as char);
    s.push(B64[((v >> 12) & 0x3F) as usize] as char);
    s.push(B64[((v >> 6) & 0x3F) as usize] as char);
    s
}

fn run_ssh_key(host: &str, port: u16, quiet: bool, deadline: usize) -> Result<(), Fail> {
    ensure_ssh_service()?;
    let mut address = resolve_or_ask(host, port, deadline, quiet)?;
    let session = match ssh::attach(SSH, SLOT_NETWORK) {
        Ok(Ok(s)) => s,
        Ok(Err(e)) => return Err(map_ssh_err(host, port, e)),
        Err(_) => return Err(Fail(args::SSH_ERROR, String::from("SSH SERVICE UNREACHABLE"))),
    };
    let wait_ms = deadline.saturating_sub(now()).clamp(100, 15_000) as u32;
    let mut key = [0u8; 32];
    let first = ssh::host_key(SSH, session, address, port, wait_ms, &mut key);
    let res = match first {
        Ok(Err(ssh::Error::Denied)) => {
            address = ask_host_grant(host, port, deadline, false, quiet)?;
            let retry_ms = deadline.saturating_sub(now()).clamp(100, 15_000) as u32;
            ssh::host_key(SSH, session, address, port, retry_ms, &mut key)
        }
        other => other,
    };
    let _ = ssh::close(SSH, session);
    match res {
        Ok(Ok(32)) => {
            mind::println!(
                "MGIT: SSH HOST KEY {}:{} ED25519 {} --ssh-pin {}",
                host,
                port,
                format_openssh_sha256(&key),
                format_hex_32(&key)
            );
            Ok(())
        }
        Ok(Ok(_)) => Err(Fail(args::SSH_ERROR, String::from("SSH SERVICE RETURNED SHORT HOST KEY"))),
        Ok(Err(e)) => Err(map_ssh_err(host, port, e)),
        Err(_) => Err(Fail(args::SSH_ERROR, String::from("SSH SERVICE CALL FAILED"))),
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
    match e {
        pack::Error::Sha1Collision(info) => Fail(args::INTEGRITY_ERROR, format!("PACKFILE REFUSED: SHA1DC COLLISION ({})", info)),
        other => Fail(args::INTEGRITY_ERROR, format!("PACKFILE REFUSED: {:?}", other)),
    }
}

fn map_checkout_err(e: checkout::Error<mind::fs::Error>) -> Fail {
    match e {
        checkout::Error::Fs(fe) => Fail(args::WRITE_ERROR, format!("VFS: {:?}", fe)),
        checkout::Error::Sha1Collision(info) => Fail(args::INTEGRITY_ERROR, format!("CHECKOUT REFUSED: SHA1DC COLLISION ({})", info)),
        checkout::Error::UnsupportedMode { path, mode, kind } => Fail(
            args::INTEGRITY_ERROR,
            format!("REFUSED MODE {:06o} ({}, NOT REPRESENTABLE ON FAT): {}", mode, kind, path),
        ),
        other => Fail(args::INTEGRITY_ERROR, format!("CHECKOUT REFUSED: {:?}", other)),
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
    let effective_pin = o.ssh_pin.or_else(|| existing.and_then(|s| s.ssh_pin));
    let (mut transport, used_ssh_pin) = open_git_transport(repo_url, effective_pin, o, deadline)?;
    let (adv, refs, symref) = transport.discover_refs()?;
    let (want_oid, resolved_ref) = protocol::select_ref(&refs, symref.as_deref(), requested_ref).map_err(map_protocol_err)?;

    let existing_shallows = existing.map_or(&[][..], |s| s.shallows.as_slice());
    let mut haves = Vec::new();
    if let Some(prev_head) = existing.and_then(|s| s.head) {
        if prev_head == want_oid {
            transport.close_idle();
            drop(transport);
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

    let upload_result = transport.upload_pack(&adv, &fetch_req)?;
    drop(transport);

    let existing_index = existing.map(|s| s.index.clone()).unwrap_or_default();
    let store = {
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

    if let Some(pin) = used_ssh_pin {
        checkout::save_ssh_pin(fs, repo_url, &resolved_ref, pin).map_err(map_checkout_err)?;
    }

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
            // Pre-check URL syntax & SSH host-key pin requirement (MC-11.6) before creating the target directory.
            if let RemoteSpec::Ssh(ref ssh_remote) = args::parse_remote(url).map_err(|e| Fail(args::BAD_URL, e))? {
                let _ = args::require_ssh_pin(ssh_remote, o.ssh_pin).map_err(|e| Fail(args::CERTIFICATE, e))?;
            }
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
            let (mut transport, _) = open_git_transport(url, o.ssh_pin, o, deadline)?;
            let (_, refs, _) = transport.discover_refs()?;
            transport.close_idle();
            for r in &refs {
                mind::println!("{}\t{}", r.oid, r.name);
            }
            Ok(())
        }
        Command::SshKey { host, port } => run_ssh_key(host, *port, o.quiet, deadline),
    }
}

mind::entry!(main);
fn main(_info: &'static BootInfo) {
    mind::about!("mgit — read-only Git Smart HTTPS & Smart SSH client for fetching and verifying source trees (650-DEV-0001, 650-DEV-0008).\nUsage:\n  mgit clone [--depth N] [-b REF] [--v2] [--ssh-pin HEX64] [--skip-unsupported] [-s] [-m S] URL DIR\n  mgit fetch [--depth N] [-b REF] [--v2] [--ssh-pin HEX64] [--skip-unsupported] [-s] [-m S] DIR [REF]\n  mgit verify [-s] DIR\n  mgit ls-remote [--v2] [--ssh-pin HEX64] [-s] [-m S] URL\n  mgit ssh-key [-m S] HOST[:PORT]\nOptions:\n  --depth N           shallow clone/fetch of N commits (depth 1 first)\n  -b, --branch REF    branch, tag or 40-hex commit OID (default: HEAD)\n  --ssh-pin HEX64     pin the SSH server's ssh-ed25519 host-key SHA-256 (required for ssh:// and [user@]host:path; MC-11.6)\n  --v2                request Git Smart HTTP protocol version 2\n  --skip-unsupported  skip and report symlinks (120000) and submodules (160000) instead of refusing\n  --insecure-http     allow unencrypted http:// (refused by default)\n  -s, --quiet         suppress notices   -m, --max-time S  overall timeout in seconds\nNotice (MC-12.3): Git SHA-1DC object IDs detect cryptanalytic SHA-1 collisions and verify what bytes were fetched,\nnot who wrote them; authenticity comes from a signed manifest (issue 350). FAT keeps no executable bits or symlinks.");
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
