#![no_std]
#![no_main]
// msgd (950-COM-0017; issues/950-our-own-micro-messenger.md §4): MIND Core's native micro-messenger server over mmp/2
// E2EE and TLS 1.3. Mirrors `httpd` (110-NET-0070):
// - TLS 1.3 server handshakes run in `tls` + `keystore` (`SLOT_TLS`, tls.wit 2.0 `listen`/`accept`/`served`), so the
//   device private key never enters `msgd` (MC-11.4);
// - untrusted HTTP heads and JSON bodies run through `parse` (`SLOT_PARSE`, parse.wit 5.1, MC-11.11);
// - conversations (`MMP2`/`IDX2`) and encrypted small-file blobs (<= 256 KiB plaintext) live in `SLOT_OWN`, storing
//   only opaque ciphertexts that `msgd` cannot decrypt (950 §4, MC-12.3), and refusing superseded `mmp/1` / `MMP1` by
//   name (MC-12.4);
// - one non-blocking event loop drives every connection (TLS handshakes, HTTP heads/bodies, SSE streams and long-polls)
//   so a slow or silent peer holds up no other connection;
// - audit lines in `dmesg` record sessions, invitations, limits and refusals — never message text, filenames or tokens
//   (MC-10.2, MC-10.3).
// Plain TCP is refused unless `--test-plain-tcp <port>` is explicitly passed for isolated test harnesses (MC-11.6).
extern crate alloc;

pub mod engine;

use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;
use engine::{
    dispatch_request, find_head_end, format_http_response, parse_cli_args, parse_http_head, split_args, Config,
    DispatchOutcome, FsBackend, NativeStore, ParsedHead, ServerCommand, HEAD_MAX, JSON_BODY_MAX, USAGE,
};
use mind::abi::{
    BootInfo, CAP_KIND_ENDPOINT, SLOT_CONSOLE, SLOT_FILE, SLOT_NETWORK, SLOT_OWN, SLOT_PARSE, SLOT_TLS, SLOT_VFS,
};
use mind::idl::{parse, socket, tls, vfs};
use mind::ipc::Endpoint;
use mmp::json::{self, Flat, FlatKind, Value};
use mmp::wire::{encode_sse_event, ErrorResponse};
use mmp::Error as MmpError;

mind::request!(REQUEST_CONSOLE | REQUEST_NETWORK | REQUEST_PARSE | REQUEST_TLS | REQUEST_OWN | REQUEST_FILES);

const STACK: Endpoint = Endpoint(SLOT_NETWORK);
const TLS: Endpoint = Endpoint(SLOT_TLS);
const SHARED_PARSE: Endpoint = Endpoint(SLOT_PARSE);
const OWN: Endpoint = Endpoint(SLOT_OWN);

const BACKLOG: u8 = 8;
const CONNECTIONS: usize = 7; // beside the listener: one client's 8 sessions of tls and 8 sockets of netstack
const PER_ADDRESS: usize = 6;
const PER_MINUTE: u32 = 600;
const HEAD_MS: u64 = 10_000;
const BODY_MS: u64 = 20_000;
const IDLE_MS: u64 = 15_000;
const SSE_BEAT_MS: u64 = 10_000;
const RETENTION_SWEEP_MS: u64 = 60_000;
const REQUESTS_PER_CONN: u32 = 200;
const CHUNK: usize = 4096;
const AGAIN_MS: usize = 10_000;

const EXIT_USAGE: u32 = 2;
const EXIT_STATE: u32 = 3;
const EXIT_DENIED: u32 = 4;

fn now_ms() -> u64 {
    mind::time::uptime_ms() as u64
}

/// Monotonic wall-clock epoch seconds when RTC is set, else monotonic uptime seconds offset above a fixed epoch base
/// so rate windows and session lifetimes always advance monotonically even before NTP sets the RTC.
fn clock_now_s() -> u64 {
    mind::rtc::unix_time().unwrap_or_else(|| 1_700_000_000 + now_ms() / 1000)
}

fn dotted(address: u32) -> String {
    let [a, b, c, d] = address.to_be_bytes();
    format!("{a}.{b}.{c}.{d}")
}

fn fill_entropy(out: &mut [u8]) -> bool {
    mind::random::fill(out)
}

// ============================================================================
// Isolated `SLOT_PARSE` JSON Helper (`MC-11.11`)
// ============================================================================

struct IsolatedParser {
    session: mind::parse::Session,
}

enum JsonParseErr {
    Ipc,
    Refused,
    Tree(json::Error),
}

impl IsolatedParser {
    fn new() -> Self {
        Self {
            session: mind::parse::Session::start(Endpoint::LOADER, SHARED_PARSE),
        }
    }

    fn restart_if_own(&mut self) {
        if self.session.pid().is_some() {
            self.session = mind::parse::Session::start(Endpoint::LOADER, SHARED_PARSE);
        }
    }

    #[inline(never)]
    fn parse_json(&mut self, body: &[u8]) -> Result<Value, MmpError> {
        if body.len() > JSON_BODY_MAX {
            return Err(MmpError::InvalidField("json_body_too_large"));
        }
        for attempt in 0..2 {
            match parse_json_with(self.session.endpoint(), body) {
                Ok(v) => return Ok(v),
                Err(JsonParseErr::Ipc) if attempt == 0 => {
                    self.restart_if_own();
                    continue;
                }
                Err(JsonParseErr::Ipc | JsonParseErr::Refused) => {
                    return Err(MmpError::Json(json::Error::Syntax(0)));
                }
                Err(JsonParseErr::Tree(e)) => return Err(MmpError::Json(e)),
            }
        }
        Err(MmpError::Json(json::Error::Syntax(0)))
    }
}

#[inline(never)]
fn parse_json_with(ep: Endpoint, body: &[u8]) -> Result<Value, JsonParseErr> {
    let mut owned: Vec<(FlatKind, Option<u16>, String, String)> = Vec::new();
    let mut start = 0u32;
    loop {
        let (total, got) = json_page(ep, body, start, &mut owned)?;
        start += got;
        if start >= total || got == 0 {
            break;
        }
    }
    let flat: Vec<Flat> = owned
        .iter()
        .map(|(kind, parent, key, text)| Flat {
            kind: *kind,
            parent: *parent,
            key,
            text,
        })
        .collect();
    json::tree(&flat).map_err(JsonParseErr::Tree)
}

#[inline(never)]
fn json_page(
    ep: Endpoint,
    body: &[u8],
    start: u32,
    owned: &mut Vec<(FlatKind, Option<u16>, String, String)>,
) -> Result<(u32, u32), JsonParseErr> {
    let page = match parse::json(ep, body, start) {
        Ok(Ok(p)) => p,
        Ok(Err(_)) => return Err(JsonParseErr::Refused),
        Err(_) => return Err(JsonParseErr::Ipc),
    };
    for (i, v) in page.page.as_slice().iter().enumerate() {
        let kind = match v.kind {
            parse::JsonKind::Object => FlatKind::Object,
            parse::JsonKind::Array => FlatKind::Array,
            parse::JsonKind::String => FlatKind::String,
            parse::JsonKind::Number => FlatKind::Number,
            parse::JsonKind::True => FlatKind::True,
            parse::JsonKind::False => FlatKind::False,
            parse::JsonKind::Null => FlatKind::Null,
        };
        let text = if kind == FlatKind::String && v.text.as_str().len() > 508 {
            json_whole_string(ep, body, start + i as u32, v.text.as_str())?
        } else {
            String::from(v.text.as_str())
        };
        owned.push((
            kind,
            (v.parent != u16::MAX).then_some(v.parent),
            String::from(v.key.as_str()),
            text,
        ));
    }
    Ok((page.values, page.page.as_slice().len() as u32))
}

#[inline(never)]
fn json_whole_string(ep: Endpoint, body: &[u8], index: u32, first: &str) -> Result<String, JsonParseErr> {
    let mut text = String::from(first);
    loop {
        let piece = match parse::json_text(ep, body, index, text.len() as u32) {
            Ok(Ok(p)) => p,
            Ok(Err(_)) => return Err(JsonParseErr::Refused),
            Err(_) => return Err(JsonParseErr::Ipc),
        };
        if piece.piece.as_str().is_empty() || text.len() as u32 >= piece.length {
            return Ok(text);
        }
        text.push_str(piece.piece.as_str());
        if text.len() as u32 >= piece.length {
            return Ok(text);
        }
    }
}

// ============================================================================
// Crash-Safe VFS Backend over `SLOT_OWN`
// ============================================================================

struct VfsStoreBackend;

static LIVE_OWN_LOGGED: core::sync::atomic::AtomicBool = core::sync::atomic::AtomicBool::new(false);

impl VfsStoreBackend {
    fn open_root() -> Result<u32, String> {
        if !mind::fs::own::given() {
            return Err(String::from("SLOT_OWN not granted to msgd"));
        }
        match vfs::root(OWN, "") {
            Ok(Ok(h)) => Ok(h),
            Ok(Err(vfs::Error::Denied)) => match vfs::root(OWN, "ram") {
                Ok(Ok(h)) => {
                    if !LIVE_OWN_LOGGED.swap(true, core::sync::atomic::Ordering::Relaxed) {
                        mind::println!(
                            "[MSGD] PRIVATE VOLATILE STATE IN ram:system/own/msgd (GONE AT NEXT BOOT, MC-12.3)"
                        );
                    }
                    Ok(h)
                }
                Ok(Err(e)) => Err(format!("SLOT_OWN root (ram): {e:?}")),
                Err(_) => Err(String::from("SLOT_OWN root (ram) IPC failed")),
            },
            Ok(Err(e)) => Err(format!("SLOT_OWN root: {e:?}")),
            Err(_) => Err(String::from("SLOT_OWN root IPC failed")),
        }
    }

    fn resolve_parent<'a>(root: u32, rel_path: &'a str, create_dir: bool) -> Result<(u32, bool, &'a str), String> {
        match rel_path.split_once('/') {
            None => Ok((root, false, rel_path)),
            Some((dir, leaf)) => {
                if dir.is_empty() || leaf.is_empty() || leaf.contains('/') {
                    return Err(format!("invalid store path '{rel_path}'"));
                }
                let dh = vfs::open_dir(OWN, root, dir, create_dir)
                    .map_err(|_| format!("SLOT_OWN open_dir {dir} IPC failed"))?
                    .map_err(|e| format!("SLOT_OWN open_dir {dir}: {e:?}"))?;
                Ok((dh, true, leaf))
            }
        }
    }
}

impl FsBackend for VfsStoreBackend {
    fn ensure_dirs(&mut self) -> Result<(), String> {
        let root = Self::open_root()?;
        let res = (|| -> Result<(), String> {
            for dir in ["conversations", "blobs"] {
                let dh = vfs::open_dir(OWN, root, dir, true)
                    .map_err(|_| format!("SLOT_OWN mkdir {dir} IPC failed"))?
                    .map_err(|e| format!("SLOT_OWN mkdir {dir}: {e:?}"))?;
                let _ = vfs::close(OWN, dh);
            }
            Ok(())
        })();
        let _ = vfs::close(OWN, root);
        res
    }

    fn read_file(&mut self, rel_path: &str) -> Result<Option<Vec<u8>>, String> {
        let root = Self::open_root()?;
        let res = (|| -> Result<Option<Vec<u8>>, String> {
            let (dh, close_dh, leaf) = match Self::resolve_parent(root, rel_path, false) {
                Ok(t) => t,
                Err(_) => return Ok(None),
            };
            let fh = match vfs::open(OWN, dh, leaf, 0) {
                Ok(Ok(h)) => h,
                Ok(Err(vfs::Error::NotFound)) => {
                    if close_dh {
                        let _ = vfs::close(OWN, dh);
                    }
                    return Ok(None);
                }
                other => {
                    if close_dh {
                        let _ = vfs::close(OWN, dh);
                    }
                    return Err(format!("read open {rel_path}: {other:?}"));
                }
            };
            let read_res = (|| -> Result<Vec<u8>, String> {
                let st = vfs::stat(OWN, fh)
                    .map_err(|_| format!("stat {rel_path} IPC failed"))?
                    .map_err(|e| format!("stat {rel_path}: {e:?}"))?;
                let total = st.size as usize;
                let mut out = alloc::vec![0u8; total];
                let mut done = 0usize;
                while done < total {
                    let want = (total - done).min(mind::fs::CHUNK);
                    let got = vfs::read(OWN, fh, done as u32, want as u32, &mut out[done..done + want])
                        .map_err(|_| format!("read {rel_path} IPC failed"))?
                        .map_err(|e| format!("read {rel_path}: {e:?}"))?;
                    done += got;
                    if got < want {
                        break;
                    }
                }
                out.truncate(done);
                Ok(out)
            })();
            let _ = vfs::close(OWN, fh);
            if close_dh {
                let _ = vfs::close(OWN, dh);
            }
            read_res.map(Some)
        })();
        let _ = vfs::close(OWN, root);
        res
    }

    fn write_atomic(&mut self, rel_path: &str, data: &[u8]) -> Result<(), String> {
        let root = Self::open_root()?;
        let res = (|| -> Result<(), String> {
            let (dh, close_dh, leaf) = Self::resolve_parent(root, rel_path, true)?;
            let tmp_leaf = format!("{leaf}.tmp");
            let step = (|| -> Result<(), String> {
                let fh = vfs::open(
                    OWN,
                    dh,
                    &tmp_leaf,
                    mind::fs::MODE_WRITE | mind::fs::MODE_CREATE | mind::fs::MODE_TRUNCATE,
                )
                .map_err(|_| format!("create {tmp_leaf} IPC failed"))?
                .map_err(|e| format!("create {tmp_leaf}: {e:?}"))?;
                let wres = (|| -> Result<(), String> {
                    let mut done = 0usize;
                    while done < data.len() {
                        let n = (data.len() - done).min(mind::fs::CHUNK);
                        let wrote = vfs::write(OWN, fh, done as u32, &data[done..done + n])
                            .map_err(|_| format!("write {tmp_leaf} IPC failed"))?
                            .map_err(|e| format!("write {tmp_leaf}: {e:?}"))? as usize;
                        if wrote == 0 {
                            return Err(String::from("SLOT_OWN out of space"));
                        }
                        done += wrote;
                    }
                    vfs::flush(OWN, fh)
                        .map_err(|_| format!("flush {tmp_leaf} IPC failed"))?
                        .map_err(|e| format!("flush {tmp_leaf}: {e:?}"))
                })();
                let _ = vfs::close(OWN, fh);
                wres?;
                let _ = vfs::remove(OWN, dh, leaf);
                vfs::rename(OWN, dh, &tmp_leaf, dh, leaf)
                    .map_err(|_| format!("rename {tmp_leaf}->{leaf} IPC failed"))?
                    .map_err(|e| format!("rename {tmp_leaf}->{leaf}: {e:?}"))
            })();
            if close_dh {
                let _ = vfs::close(OWN, dh);
            }
            step
        })();
        let _ = vfs::close(OWN, root);
        res
    }

    fn append_bytes(&mut self, rel_path: &str, data: &[u8]) -> Result<u64, String> {
        let root = Self::open_root()?;
        let res = (|| -> Result<u64, String> {
            let (dh, close_dh, leaf) = Self::resolve_parent(root, rel_path, true)?;
            let step = (|| -> Result<u64, String> {
                let fh = vfs::open(OWN, dh, leaf, mind::fs::MODE_WRITE | mind::fs::MODE_CREATE)
                    .map_err(|_| format!("append open {rel_path} IPC failed"))?
                    .map_err(|e| format!("append open {rel_path}: {e:?}"))?;
                let ares = (|| -> Result<u64, String> {
                    let st = vfs::stat(OWN, fh)
                        .map_err(|_| format!("stat {rel_path} IPC failed"))?
                        .map_err(|e| format!("stat {rel_path}: {e:?}"))?;
                    let base = st.size as usize;
                    let mut done = 0usize;
                    while done < data.len() {
                        let n = (data.len() - done).min(mind::fs::CHUNK);
                        let wrote = vfs::write(OWN, fh, (base + done) as u32, &data[done..done + n])
                            .map_err(|_| format!("append write {rel_path} IPC failed"))?
                            .map_err(|e| format!("append write {rel_path}: {e:?}"))? as usize;
                        if wrote == 0 {
                            return Err(String::from("SLOT_OWN out of space"));
                        }
                        done += wrote;
                    }
                    vfs::flush(OWN, fh)
                        .map_err(|_| format!("flush {rel_path} IPC failed"))?
                        .map_err(|e| format!("flush {rel_path}: {e:?}"))?;
                    Ok(base as u64)
                })();
                let _ = vfs::close(OWN, fh);
                ares
            })();
            if close_dh {
                let _ = vfs::close(OWN, dh);
            }
            step
        })();
        let _ = vfs::close(OWN, root);
        res
    }

    fn truncate_file(&mut self, rel_path: &str, new_len: u64) -> Result<(), String> {
        let root = Self::open_root()?;
        let res = (|| -> Result<(), String> {
            let (dh, close_dh, leaf) = Self::resolve_parent(root, rel_path, false)?;
            let step = (|| -> Result<(), String> {
                let fh = vfs::open(OWN, dh, leaf, mind::fs::MODE_WRITE)
                    .map_err(|_| format!("truncate open {rel_path} IPC failed"))?
                    .map_err(|e| format!("truncate open {rel_path}: {e:?}"))?;
                let tres = (|| -> Result<(), String> {
                    vfs::truncate(OWN, fh, new_len as u32)
                        .map_err(|_| format!("truncate {rel_path} IPC failed"))?
                        .map_err(|e| format!("truncate {rel_path}: {e:?}"))?;
                    vfs::flush(OWN, fh)
                        .map_err(|_| format!("flush {rel_path} IPC failed"))?
                        .map_err(|e| format!("flush {rel_path}: {e:?}"))
                })();
                let _ = vfs::close(OWN, fh);
                tres
            })();
            if close_dh {
                let _ = vfs::close(OWN, dh);
            }
            step
        })();
        let _ = vfs::close(OWN, root);
        res
    }

    fn remove_file(&mut self, rel_path: &str) -> Result<(), String> {
        let root = Self::open_root()?;
        let res = (|| -> Result<(), String> {
            let (dh, close_dh, leaf) = Self::resolve_parent(root, rel_path, false)?;
            let r = vfs::remove(OWN, dh, leaf);
            if close_dh {
                let _ = vfs::close(OWN, dh);
            }
            match r {
                Ok(Ok(())) | Ok(Err(vfs::Error::NotFound)) => Ok(()),
                other => Err(format!("remove {rel_path}: {other:?}")),
            }
        })();
        let _ = vfs::close(OWN, root);
        res
    }

    fn list_dir(&mut self, rel_dir: &str) -> Result<Vec<String>, String> {
        let root = Self::open_root()?;
        let res = (|| -> Result<Vec<String>, String> {
            let (dh, close_dh) = if rel_dir.is_empty() {
                (root, false)
            } else {
                match vfs::open_dir(OWN, root, rel_dir, false) {
                    Ok(Ok(h)) => (h, true),
                    Ok(Err(vfs::Error::NotFound)) => return Ok(Vec::new()),
                    other => return Err(format!("list_dir {rel_dir}: {other:?}")),
                }
            };
            let mut names = Vec::new();
            let mut start = 0u32;
            loop {
                let entries = match vfs::list(OWN, dh, start) {
                    Ok(Ok(e)) => e,
                    other => {
                        if close_dh {
                            let _ = vfs::close(OWN, dh);
                        }
                        return Err(format!("list {rel_dir}: {other:?}"));
                    }
                };
                if entries.is_empty() {
                    break;
                }
                for e in entries.as_slice() {
                    if !e.directory {
                        names.push(String::from(e.name.as_str()));
                    }
                }
                start += entries.len() as u32;
            }
            if close_dh {
                let _ = vfs::close(OWN, dh);
            }
            Ok(names)
        })();
        let _ = vfs::close(OWN, root);
        res
    }
}

fn load_config(config_path: &str, parser: &mut IsolatedParser, boot_service: bool) -> Result<Config, String> {
    if mind::dev::cap_info(SLOT_VFS).0 != CAP_KIND_ENDPOINT {
        return Ok(Config::default());
    }
    if boot_service && config_path == engine::DEFAULT_CONFIG_PATH {
        mind::fs::use_scope(Endpoint(SLOT_VFS), "data/msgd");
    }
    let opened = match mind::fs::File::open(config_path) {
        Ok(f) => {
            if boot_service && config_path == engine::DEFAULT_CONFIG_PATH {
                mind::println!("[MSGD] data/msgd/config.json READ THROUGH THE SCOPE OF data/msgd/");
            }
            Some(f)
        }
        Err(_) if !boot_service && config_path == engine::DEFAULT_CONFIG_PATH => {
            // If `init` lent a read-only `Dir::scope` of `data/msgd/` in `SLOT_VFS`, open relative to that scope.
            mind::fs::use_scope(Endpoint(SLOT_VFS), "data/msgd");
            mind::fs::File::open(config_path).ok().inspect(|_| {
                mind::println!("[MSGD] data/msgd/config.json READ THROUGH THE SCOPE OF data/msgd/");
            })
        }
        Err(e) if boot_service => return Err(format!("{config_path}: {e:?}")),
        Err(e) => return Err(format!("{config_path}: {e:?}")),
    };
    let Some(file) = opened else {
        return Ok(Config::default());
    };
    if file.size() > JSON_BODY_MAX {
        return Err(format!("{config_path}: exceeds {JSON_BODY_MAX}-byte config limit"));
    }
    let mut buf = alloc::vec![0u8; file.size()];
    let n = file
        .read_at(0, &mut buf)
        .map_err(|e| format!("{config_path}: read {e:?}"))?;
    let text = core::str::from_utf8(&buf[..n]).map_err(|_| format!("{config_path}: not UTF-8"))?;
    if text.trim_start().starts_with('{') {
        let val = parser
            .parse_json(text.as_bytes())
            .map_err(|e| format!("{config_path}: JSON parse refused ({e})"))?;
        Config::from_json_value(&val)
    } else {
        Config::parse_conf_text(text)
    }
}

// ============================================================================
// Non-Blocking Transport Abstraction (`SLOT_TLS` Server Role vs `--test-plain-tcp`)
// ============================================================================

#[derive(Clone, Copy)]
enum Listener {
    Tls(u32),
    PlainTcp(u32),
}

impl Listener {
    fn is_tls(self) -> bool {
        matches!(self, Self::Tls(_))
    }

    fn accept(self) -> Result<Option<(u32, u32)>, &'static str> {
        match self {
            Self::Tls(l) => match tls::accept(TLS, l) {
                Ok(Ok(acc)) => Ok(Some((acc.session, acc.address))),
                Ok(Err(tls::Error::Again | tls::Error::Limit)) => Ok(None),
                _ => Err("TLS accept failed"),
            },
            Self::PlainTcp(l) => match socket::tcp_accept(STACK, l) {
                Ok(Ok(acc)) => Ok(Some((acc.socket, acc.address))),
                Ok(Err(socket::Error::Again | socket::Error::Limit)) => Ok(None),
                _ => Err("TCP accept failed"),
            },
        }
    }

    fn recv(self, handle: u32, out: &mut [u8]) -> IoStep {
        match self {
            Self::Tls(_) => match tls::receive(TLS, handle, out.len() as u32, out) {
                Ok(Ok(n)) if n > 0 => IoStep::Bytes(n),
                Ok(Ok(_)) | Ok(Err(tls::Error::Again)) => IoStep::Again,
                _ => IoStep::Closed,
            },
            Self::PlainTcp(_) => match socket::tcp_receive(STACK, handle, out.len() as u32, out) {
                Ok(Ok(n)) if n > 0 => IoStep::Bytes(n),
                Ok(Ok(_)) | Ok(Err(socket::Error::Again)) => IoStep::Again,
                _ => IoStep::Closed,
            },
        }
    }

    fn send(self, handle: u32, data: &[u8]) -> IoStep {
        match self {
            Self::Tls(_) => match tls::send(TLS, handle, data) {
                Ok(Ok(n)) if n > 0 => IoStep::Bytes(n as usize),
                Ok(Ok(_)) | Ok(Err(tls::Error::Again)) => IoStep::Again,
                _ => IoStep::Closed,
            },
            Self::PlainTcp(_) => match socket::tcp_send(STACK, handle, data) {
                Ok(Ok(n)) if n > 0 => IoStep::Bytes(n as usize),
                Ok(Ok(_)) | Ok(Err(socket::Error::Again)) => IoStep::Again,
                _ => IoStep::Closed,
            },
        }
    }

    fn close_conn(self, handle: u32) {
        match self {
            Self::Tls(_) => {
                let _ = tls::close(TLS, handle);
            }
            Self::PlainTcp(_) => {
                let _ = socket::close(STACK, handle);
            }
        }
    }
}

enum IoStep {
    Bytes(usize),
    Again,
    Closed,
}

enum Phase {
    Handshake,
    Head,
    Body {
        head: ParsedHead,
    },
    LongPoll {
        account: String,
        after: u64,
        limit: usize,
        deadline_ms: u64,
        close: bool,
    },
    Sse {
        account: String,
        after: u64,
        sent_events: usize,
        max_events: Option<usize>,
        deadline_ms: Option<u64>,
        last_beat_ms: u64,
    },
    Send,
    Done,
}

struct ClientRate {
    address: u32,
    minute_ms: u64,
    requests: u32,
}

fn over_ip_rate(clients: &mut Vec<ClientRate>, address: u32) -> Option<u64> {
    let at = now_ms();
    clients.retain(|c| at.saturating_sub(c.minute_ms) < 60_000);
    let entry = match clients.iter().position(|c| c.address == address) {
        Some(i) => &mut clients[i],
        None => {
            clients.push(ClientRate {
                address,
                minute_ms: at,
                requests: 0,
            });
            clients.last_mut()?
        }
    };
    entry.requests += 1;
    (entry.requests > PER_MINUTE).then(|| (60 - at.saturating_sub(entry.minute_ms) / 1000).max(1))
}

struct Conn {
    handle: u32,
    address: u32,
    phase: Phase,
    input: Vec<u8>,
    output: Vec<u8>,
    sent: usize,
    since_ms: u64,
    moved_ms: u64,
    keep: bool,
    requests: u32,
}

impl Conn {
    fn new(handle: u32, address: u32, tls_mode: bool) -> Self {
        let t = now_ms();
        Self {
            handle,
            address,
            phase: if tls_mode { Phase::Handshake } else { Phase::Head },
            input: Vec::new(),
            output: Vec::new(),
            sent: 0,
            since_ms: t,
            moved_ms: t,
            keep: false,
            requests: 0,
        }
    }

    fn queue_json_error(&mut self, status: u16, code: &str, detail: &str, retry_after_s: Option<u64>) {
        let ip_s = dotted(self.address);
        mind::println!("[MSGD] REFUSED_HTTP {ip_s} status={status} ({detail})");
        let err = ErrorResponse {
            error: String::from(code),
            detail: String::from(detail),
            retry_after_s,
        };
        self.output = format_http_response(status, "application/json", retry_after_s, true, err.encode().as_bytes());
        self.sent = 0;
        self.keep = false;
        self.phase = Phase::Send;
    }

    fn step(
        &mut self,
        listener: Listener,
        store: &mut NativeStore<VfsStoreBackend>,
        parser: &mut IsolatedParser,
        rates: &mut Vec<ClientRate>,
    ) -> bool {
        match &self.phase {
            Phase::Handshake => match tls::served(TLS, self.handle) {
                Ok(Ok(_)) => {
                    let t = now_ms();
                    self.since_ms = t;
                    self.moved_ms = t;
                    self.phase = Phase::Head;
                    true
                }
                Ok(Err(tls::Error::Again)) => false,
                other => {
                    let why = if matches!(other, Ok(Err(tls::Error::Timeout))) {
                        "TLS handshake timed out after 10 s"
                    } else {
                        "TLS handshake failed"
                    };
                    mind::println!("[MSGD] TLS_REFUSED {} ({why})", dotted(self.address));
                    self.phase = Phase::Done;
                    true
                }
            },
            Phase::Head => self.step_head(listener, store, parser, rates),
            Phase::Body { .. } => self.step_body(listener, store, parser),
            Phase::LongPoll { .. } => self.step_long_poll(store),
            Phase::Sse { .. } => self.step_sse(listener, store),
            Phase::Send => self.step_send(listener),
            Phase::Done => false,
        }
    }

    fn pull_input(&mut self, listener: Listener, max_chunk: usize) -> (bool, bool) {
        let mut buf = [0u8; CHUNK];
        let cap = max_chunk.min(CHUNK);
        match listener.recv(self.handle, &mut buf[..cap]) {
            IoStep::Bytes(n) => {
                if self.input.is_empty() {
                    self.since_ms = now_ms();
                }
                self.input.extend_from_slice(&buf[..n]);
                self.moved_ms = now_ms();
                (true, false)
            }
            IoStep::Again => (false, false),
            IoStep::Closed => (false, true),
        }
    }

    fn step_head(
        &mut self,
        listener: Listener,
        store: &mut NativeStore<VfsStoreBackend>,
        parser: &mut IsolatedParser,
        rates: &mut Vec<ClientRate>,
    ) -> bool {
        let (moved, closed) = self.pull_input(listener, CHUNK);
        if self.input.is_empty() {
            if closed || now_ms().saturating_sub(self.moved_ms) > IDLE_MS {
                self.phase = Phase::Done;
                return true;
            }
            return moved;
        }
        let Some((head_end, drain_end)) = find_head_end(&self.input) else {
            if self.input.len() > HEAD_MAX {
                self.queue_json_error(431, "bad_request", "request header exceeds 8192 bytes", None);
                return true;
            }
            if closed {
                self.queue_json_error(400, "bad_request", "connection closed mid-header", None);
                return true;
            }
            if now_ms().saturating_sub(self.since_ms) > HEAD_MS {
                self.queue_json_error(408, "bad_request", "request header timed out after 10 s", None);
                return true;
            }
            return moved;
        };

        // For GET requests, also cross-check untrusted HTTP request head syntax via `SLOT_PARSE` (`MC-11.11`).
        if self.input.starts_with(b"GET ") && head_end <= HEAD_MAX {
            match parse::http_request(SHARED_PARSE, &self.input[..head_end]) {
                Ok(Ok(typed)) if typed.refusal == parse::HttpRefusal::None => {}
                _ => {
                    self.input.clear();
                    self.queue_json_error(400, "bad_request", "parse service refused HTTP request head", None);
                    return true;
                }
            }
        }

        let parsed = match parse_http_head(&self.input[..head_end]) {
            Ok(h) => h,
            Err((status, why)) => {
                self.input.clear();
                let code = if status == 413 { "too_large" } else { "bad_request" };
                self.queue_json_error(status, code, why, None);
                return true;
            }
        };
        self.input.drain(..drain_end);
        self.requests += 1;

        if let Some(wait_s) = over_ip_rate(rates, self.address) {
            self.queue_json_error(
                429,
                "rate_limit",
                "more than 600 requests per minute from this IP address",
                Some(wait_s),
            );
            return true;
        }

        self.since_ms = now_ms();
        self.phase = Phase::Body { head: parsed };
        self.step_body(listener, store, parser)
    }

    fn step_body(
        &mut self,
        listener: Listener,
        store: &mut NativeStore<VfsStoreBackend>,
        parser: &mut IsolatedParser,
    ) -> bool {
        let want_len = match &self.phase {
            Phase::Body { head } => head.content_length,
            _ => return false,
        };
        let mut moved = false;
        if self.input.len() < want_len {
            let need = want_len - self.input.len();
            let (m, closed) = self.pull_input(listener, need);
            moved = m;
            if self.input.len() < want_len {
                if closed {
                    self.queue_json_error(400, "bad_request", "connection closed mid-body", None);
                    return true;
                }
                if now_ms().saturating_sub(self.since_ms) > BODY_MS {
                    self.queue_json_error(408, "bad_request", "request body timed out after 20 s", None);
                    return true;
                }
                return moved;
            }
        }

        let Phase::Body { head } = core::mem::replace(&mut self.phase, Phase::Send) else {
            unreachable!();
        };
        let body: Vec<u8> = self.input.drain(..want_len).collect();
        let ip_s = dotted(self.address);
        let outcome = dispatch_request(
            store,
            clock_now_s(),
            &ip_s,
            &head,
            &body,
            &mut |json_bytes| parser.parse_json(json_bytes),
            &mut fill_entropy,
        );

        let keep = !head.close && self.requests < REQUESTS_PER_CONN;
        match outcome {
            DispatchOutcome::Immediate {
                status,
                content_type,
                retry_after_s,
                body: resp_body,
                audit_tag,
                audit_detail,
            } => {
                if !audit_tag.is_empty() {
                    mind::println!("[MSGD] {audit_tag}: {audit_detail}");
                }
                self.keep = keep;
                self.output = format_http_response(status, content_type, retry_after_s, !keep, &resp_body);
                self.sent = 0;
                self.moved_ms = now_ms();
                self.phase = Phase::Send;
                true
            }
            DispatchOutcome::LongPoll {
                account,
                after,
                wait_ms,
                limit,
            } => {
                self.phase = Phase::LongPoll {
                    account,
                    after,
                    limit,
                    deadline_ms: now_ms().saturating_add(wait_ms),
                    close: !keep,
                };
                self.step_long_poll(store) || moved
            }
            DispatchOutcome::Sse {
                account,
                after,
                max_events,
                wait_ms,
            } => {
                let t = now_ms();
                self.keep = false;
                self.output =
                    Vec::from(&b"HTTP/1.1 200 OK\r\nServer: mind-msgd\r\nContent-Type: text/event-stream\r\nCache-Control: no-store\r\nConnection: close\r\n\r\n: mmp/2 stream\n\n"[..]);
                self.sent = 0;
                self.moved_ms = t;
                self.phase = Phase::Sse {
                    account,
                    after,
                    sent_events: 0,
                    max_events,
                    deadline_ms: wait_ms.map(|w| t.saturating_add(w)),
                    last_beat_ms: t,
                };
                let _ = self.step_sse(listener, store);
                true
            }
        }
    }

    fn step_long_poll(&mut self, store: &NativeStore<VfsStoreBackend>) -> bool {
        let (batch, close) = match &self.phase {
            Phase::LongPoll {
                account,
                after,
                limit,
                deadline_ms,
                close,
            } => {
                let b = store.events_after(account, *after, *limit);
                if b.events.is_empty() && now_ms() < *deadline_ms {
                    return false;
                }
                (b, *close)
            }
            _ => return false,
        };
        let encoded = batch.encode();
        self.keep = !close;
        self.output = format_http_response(200, "application/json", None, close, encoded.as_bytes());
        self.sent = 0;
        self.moved_ms = now_ms();
        self.phase = Phase::Send;
        true
    }

    fn step_sse(&mut self, listener: Listener, store: &NativeStore<VfsStoreBackend>) -> bool {
        let mut moved = false;

        // 1. Drain any pending SSE bytes first.
        while self.sent < self.output.len() {
            let end = (self.sent + CHUNK).min(self.output.len());
            match listener.send(self.handle, &self.output[self.sent..end]) {
                IoStep::Bytes(n) => {
                    self.sent += n;
                    self.moved_ms = now_ms();
                    moved = true;
                }
                IoStep::Again => {
                    if now_ms().saturating_sub(self.moved_ms) > IDLE_MS {
                        self.phase = Phase::Done;
                        return true;
                    }
                    return moved;
                }
                IoStep::Closed => {
                    self.phase = Phase::Done;
                    return true;
                }
            }
        }
        self.output.clear();
        self.sent = 0;

        // 2. Check if client disconnected while idle.
        let mut probe = [0u8; 64];
        if matches!(listener.recv(self.handle, &mut probe), IoStep::Closed) {
            self.phase = Phase::Done;
            return true;
        }

        // 3. Queue new events or periodic heartbeat, or finish on `max_events` / `deadline_ms`.
        let t = now_ms();
        let Phase::Sse {
            account,
            after,
            sent_events,
            max_events,
            deadline_ms,
            last_beat_ms,
        } = &mut self.phase
        else {
            return moved;
        };

        if let Some(max_ev) = *max_events {
            if *sent_events >= max_ev {
                self.phase = Phase::Done;
                return true;
            }
        }

        let cap = max_events
            .map(|m| m.saturating_sub(*sent_events).clamp(1, 16))
            .unwrap_or(16);
        let batch = store.events_after(account, *after, cap);
        if !batch.events.is_empty() {
            for ev in &batch.events {
                let frame = encode_sse_event(ev);
                self.output.extend_from_slice(frame.as_bytes());
                *sent_events += 1;
                *after = ev.event_id();
            }
            *last_beat_ms = t;
            moved = true;
        } else if deadline_ms.is_some_and(|dl| t >= dl) {
            self.phase = Phase::Done;
            return true;
        } else if t.saturating_sub(*last_beat_ms) >= SSE_BEAT_MS {
            self.output.extend_from_slice(b": keepalive\n\n");
            *last_beat_ms = t;
            moved = true;
        }

        if !self.output.is_empty() {
            while self.sent < self.output.len() {
                let end = (self.sent + CHUNK).min(self.output.len());
                match listener.send(self.handle, &self.output[self.sent..end]) {
                    IoStep::Bytes(n) => {
                        self.sent += n;
                        self.moved_ms = now_ms();
                        moved = true;
                    }
                    IoStep::Again => break,
                    IoStep::Closed => {
                        self.phase = Phase::Done;
                        return true;
                    }
                }
            }
            if self.sent == self.output.len() {
                self.output.clear();
                self.sent = 0;
                if let Phase::Sse {
                    sent_events,
                    max_events: Some(max_ev),
                    ..
                } = &self.phase
                {
                    if *sent_events >= *max_ev {
                        self.phase = Phase::Done;
                        return true;
                    }
                }
            }
        }
        moved
    }

    fn step_send(&mut self, listener: Listener) -> bool {
        let mut moved = false;
        while self.sent < self.output.len() {
            let end = (self.sent + CHUNK).min(self.output.len());
            match listener.send(self.handle, &self.output[self.sent..end]) {
                IoStep::Bytes(n) => {
                    self.sent += n;
                    self.moved_ms = now_ms();
                    moved = true;
                }
                IoStep::Again => {
                    if now_ms().saturating_sub(self.moved_ms) > IDLE_MS {
                        self.phase = Phase::Done;
                        return true;
                    }
                    return moved;
                }
                IoStep::Closed => {
                    self.phase = Phase::Done;
                    return true;
                }
            }
        }
        self.output.clear();
        self.sent = 0;
        if self.keep {
            let t = now_ms();
            self.since_ms = t;
            self.moved_ms = t;
            self.phase = Phase::Head;
        } else {
            self.phase = Phase::Done;
        }
        true
    }
}

fn open_listener(port: u16, test_plain_tcp: bool, interactive: bool) -> Result<Listener, u32> {
    loop {
        if test_plain_tcp {
            match socket::tcp_listen(STACK, port, BACKLOG) {
                Ok(Ok(sock)) => {
                    mind::println!(
                        "[MSGD] SERVING mmp/2 E2EE IN TEST-PLAIN-TCP MODE ON TCP {port}, AT MOST {CONNECTIONS} CONNECTIONS"
                    );
                    return Ok(Listener::PlainTcp(sock));
                }
                Ok(Err(socket::Error::Denied)) if interactive => {
                    mind::println!(
                        "[MSGD] TCP {port} NOT LISTENED ON: Denied (no netpolicy listen grant for msgd on TCP {port}, MC-11.6)"
                    );
                    return Err(EXIT_DENIED);
                }
                other => {
                    mind::println!("[MSGD] TCP {port} NOT LISTENED ON: {other:?}; AGAIN IN 10 S");
                    if interactive {
                        return Err(EXIT_DENIED);
                    }
                    mind::time::sleep(AGAIN_MS);
                }
            }
        } else {
            let result = match tls::attach(TLS, SLOT_NETWORK) {
                Ok(Ok(s)) => match tls::listen(TLS, s, port, BACKLOG) {
                    Ok(Ok(())) => {
                        mind::println!(
                            "[MSGD] SERVING mmp/2 E2EE OVER HTTPS (TLS 1.3) ON TCP {port}, AT MOST {CONNECTIONS} CONNECTIONS"
                        );
                        return Ok(Listener::Tls(s));
                    }
                    other => {
                        let _ = tls::close(TLS, s);
                        other.map_err(|_| ())
                    }
                },
                other => other.map(|r| r.map(drop)).map_err(|_| ()),
            };
            if interactive {
                mind::println!(
                    "[MSGD] TCP {port} TLS LISTEN REFUSED: {:?} (requires init server-role TLS client + netpolicy listen grant; plain TCP refused without --test-plain-tcp, MC-11.6)",
                    result
                );
                return Err(EXIT_DENIED);
            }
            mind::println!(
                "[MSGD] TCP {port} NOT LISTENED ON: {:?}; AGAIN IN 10 S",
                result
            );
            mind::time::sleep(AGAIN_MS);
        }
    }
}

mind::entry!(main);
fn main(_info: &'static BootInfo) {
    mind::about!(
        "msgd — MIND Core native micro-messenger server over mmp/2 E2EE and TLS 1.3 (950-COM-0017).\n\
         Notice (MC-12.3, MC-12.4): serves /mmp/2/* only (superseded mmp/1 is refused by name); stores only opaque\n\
         X25519 + ChaCha20-Poly1305 E2EE envelopes and encrypted small-file blobs (<= 256 KiB / 262144 bytes plaintext)\n\
         in SLOT_OWN; TLS 1.3 server handshakes run in tls + keystore; untrusted HTTP/JSON inputs run in parse (MC-11.11).\n\
         Usage: msgd [--config <path>] [--port <tls-port>] | msgd [--config <path>] --test-plain-tcp <port> | msgd invite --out <file>\n\
         Exit statuses: 0 ok, 2 usage/config error, 3 store open failure, 4 listen policy denied or plain TCP refused (MC-11.6)."
    );

    let interactive = mind::dev::cap_info(SLOT_CONSOLE).0 == CAP_KIND_ENDPOINT
        || mind::dev::cap_info(SLOT_FILE).0 == CAP_KIND_ENDPOINT;
    let words = match split_args(mind::process::args_str()) {
        Ok(w) => w,
        Err(e) => {
            mind::println!("[MSGD] {e}");
            mind::process::exit_with(EXIT_USAGE);
        }
    };
    let cmd = match parse_cli_args(&words) {
        Ok(c) => c,
        Err(e) => {
            mind::println!("[MSGD] {e}");
            mind::process::exit_with(EXIT_USAGE);
        }
    };
    let (config_path, port_override, test_plain_tcp) = match cmd {
        ServerCommand::Help => {
            mind::println!("{USAGE}");
            return;
        }
        ServerCommand::Invite {
            config_path,
            out_path,
            uses,
            ttl_hours,
        } => {
            // `invite` never touches the network; drop network and TLS capabilities immediately (MC-3.1).
            let _ = mind::ipc::drop_cap(SLOT_NETWORK);
            let _ = mind::ipc::drop_cap(SLOT_TLS);
            let mut parser = IsolatedParser::new();
            let cfg = match load_config(&config_path, &mut parser, !interactive) {
                Ok(c) => c,
                Err(e) => {
                    mind::println!("[MSGD] CONFIG REFUSED ({config_path}): {e}");
                    mind::process::exit_with(EXIT_USAGE);
                }
            };
            let mut store = match NativeStore::open(VfsStoreBackend, cfg, mind::sha256::digest) {
                Ok(s) => s,
                Err(e) => {
                    mind::println!("[MSGD] STORE OPEN FAILED: {e}");
                    mind::process::exit_with(EXIT_STATE);
                }
            };
            let mut raw = [0u8; 16];
            if !fill_entropy(&mut raw) {
                mind::println!("[MSGD] INVITE FAILED: no hardware entropy");
                mind::process::exit_with(EXIT_STATE);
            }
            let token = format!("inv-{}", mmp::hex(&raw));
            let now = clock_now_s();
            let exp = now.saturating_add(ttl_hours.saturating_mul(3600));
            let rec = match store.add_invite_token(now, &token, uses, exp) {
                Ok(r) => r,
                Err(r) => {
                    mind::println!("[MSGD] INVITE REFUSED: {}", r.detail);
                    mind::process::exit_with(EXIT_STATE);
                }
            };
            let line = format!("{}\n", rec.token);
            if mind::dev::cap_info(SLOT_FILE).0 == CAP_KIND_ENDPOINT {
                mind::fs::use_endpoint(Endpoint(SLOT_FILE));
            }
            let mut out_file = match mind::fs::File::create(&out_path) {
                Ok(f) => f,
                Err(e) => {
                    mind::println!("[MSGD] INVITE WRITE FAILED ({out_path}): {e:?}");
                    mind::process::exit_with(EXIT_STATE);
                }
            };
            let wres = (|| -> Result<(), mind::fs::Error> {
                let bytes = line.as_bytes();
                let mut off = 0usize;
                while off < bytes.len() {
                    let n = out_file.write_at(off, &bytes[off..])?;
                    if n == 0 {
                        return Err(mind::fs::Error::NoSpace);
                    }
                    off += n;
                }
                out_file.flush()
            })();
            if let Err(e) = wres {
                mind::println!("[MSGD] INVITE WRITE FAILED ({out_path}): {e:?}");
                mind::process::exit_with(EXIT_STATE);
            }
            mind::println!(
                "[MSGD] INVITE CREATED: max_uses={} expires_s={} created_s={} -> {out_path}",
                rec.max_uses,
                rec.expires_s,
                rec.created_s
            );
            return;
        }
        ServerCommand::Serve {
            config_path,
            port_override,
            test_plain_tcp,
        } => (config_path, port_override, test_plain_tcp),
    };

    // Serving daemon reads config via `SLOT_VFS` and stores state in `SLOT_OWN`; drop `SLOT_FILE` immediately (MC-3.1).
    let _ = mind::ipc::drop_cap(SLOT_FILE);

    let mut parser = IsolatedParser::new();
    let cfg = match load_config(&config_path, &mut parser, !interactive) {
        Ok(c) => c,
        Err(e) => {
            mind::println!("[MSGD] CONFIG REFUSED ({config_path}): {e}");
            mind::process::exit_with(EXIT_USAGE);
        }
    };
    let (port, plain_mode) = match test_plain_tcp {
        Some(p) => (p, true),
        None => (port_override.unwrap_or(cfg.port), false),
    };

    let mut store = match NativeStore::open(VfsStoreBackend, cfg, mind::sha256::digest) {
        Ok(s) => s,
        Err(e) => {
            mind::println!("[MSGD] STORE OPEN FAILED: {e}");
            mind::process::exit_with(EXIT_STATE);
        }
    };
    mind::println!(
        "[MSGD] STORE READY: accounts={} conversations={} blobs={} recovered_cuts={}",
        store.account_count(),
        store.conversation_count(),
        store.blob_count(),
        store.recovered_cuts
    );

    let listener = match open_listener(port, plain_mode, interactive) {
        Ok(l) => l,
        Err(code) => mind::process::exit_with(code),
    };

    let mut conns: Vec<Conn> = Vec::new();
    let mut rates: Vec<ClientRate> = Vec::new();
    let mut last_sweep_ms = now_ms();

    loop {
        let mut busy = false;
        while conns.len() < CONNECTIONS {
            match listener.accept() {
                Ok(Some((handle, addr))) => {
                    busy = true;
                    let same_addr = conns.iter().filter(|c| c.address == addr).count();
                    if same_addr >= PER_ADDRESS {
                        mind::println!(
                            "[MSGD] LIMIT: {} exceeded {} concurrent connections",
                            dotted(addr),
                            PER_ADDRESS
                        );
                        listener.close_conn(handle);
                        continue;
                    }
                    conns.push(Conn::new(handle, addr, listener.is_tls()));
                }
                Ok(None) => break,
                Err(why) => {
                    mind::println!("[MSGD] ACCEPT ERROR: {why}");
                    break;
                }
            }
        }

        for conn in &mut conns {
            busy |= conn.step(listener, &mut store, &mut parser, &mut rates);
        }

        let mut i = 0;
        while i < conns.len() {
            if matches!(conns[i].phase, Phase::Done) {
                listener.close_conn(conns[i].handle);
                conns.swap_remove(i);
            } else {
                i += 1;
            }
        }

        let t = now_ms();
        if t.saturating_sub(last_sweep_ms) >= RETENTION_SWEEP_MS {
            last_sweep_ms = t;
            match store.sweep_retention(clock_now_s()) {
                Ok(n) if n > 0 => mind::println!("[MSGD] RETENTION: expired {n} delivered records/blobs"),
                Ok(_) => {}
                Err(e) => mind::println!("[MSGD] RETENTION_ERROR: {e}"),
            }
        }

        if !busy {
            mind::time::sleep(if conns.is_empty() { 10 } else { 2 });
        }
    }
}
