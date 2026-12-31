#![no_std]
#![no_main]
// msg (950-COM-0003, 950-COM-0009, 950-COM-0014; issues/950-our-own-micro-messenger.md): MIND Core's micro-messenger
// console and full-screen TUI client over mmp/2 end-to-end encryption (X25519 + HKDF-SHA256 + ChaCha20-Poly1305) and
// TLS 1.3, with mind::checkpoint format 4 inbox & peer-key digest persistence (issues/313-persistent-actors.md).
//
// Authority (MC-3.1, MC-6.10, MC-6.11, MC-6.12, MC-11.6, MC-11.9, MC-11.11):
// - a flow grant for its server's host and port alone (SLOT_NETWORK; ungranted hosts are refused naming MC-11.6);
// - the launcher's TLS 1.3 client badged BADGE_TLS_NO_DEVICE (SLOT_TLS), verified against tlsroots.pem or a pinned SPKI;
// - its own secrets in keystore (SLOT_SECRETS, 000-NET-0045) for its 64-byte Ed25519+X25519 private keys, session token,
//   and room-key ring;
// - the block store (SLOT_BLOCKSTORE, 313) for format 4 checkpoints of inbox (`last_event_id`) and verified peer-key
//   state digest with epoch fencing (MC-6.12) and need rebinding (MC-6.11), falling back to SLOT_OWN when absent;
// - its own directory (SLOT_OWN, 000-KRN-0170) for non-secret settings, TOFU/verified peer public bundles and cache;
// - an isolated per-session `parse` helper (SLOT_PARSE / Endpoint::LOADER, 109-NET-0010) for all HTTP heads, JSON bodies
//   and SSE payloads from the server (MC-11.11). No user-file write capability is requested.
extern crate alloc;

mod cli;
#[allow(dead_code)]
mod gui;
#[allow(dead_code)]
#[path = "tui.rs"]
mod ui;

pub use mind::{abi, font16, keys, tui};

use alloc::boxed::Box;
use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec::Vec;
use cli::{
    AccountConfig, Command, InboundRoomKey, OutboundRoomKey, PeerKeyState, PeerTrustEntry, RoomKeyRing,
    ServerEndpoint, EXIT_CERT, EXIT_DENIED, EXIT_NET, EXIT_SERVER, EXIT_STATE, EXIT_TIMEOUT, EXIT_USAGE, OK, USAGE,
};
use mind::abi::{
    BootInfo, CAP_KIND_ENDPOINT, SLOT_BLOCKSTORE, SLOT_FILE, SLOT_NETWORK, SLOT_OWN, SLOT_PARSE, SLOT_SECRETS,
    SLOT_TLS, SLOT_VFS, SLOT_WINDOW, SYSCALL_EXIT,
};
use mind::checkpoint::{
    self, rebind, restore, save, Error as CkpError, Label, Manifest, Mode, Names, Need, Offer, Restored, FORMAT,
    MAX as CKP_MAX,
};
use mind::cid::Cid;
use mind::http::{self, Connection, Method, Transport, Url};
use mind::idl::blockstore::{self, Update};
use mind::idl::codec::{List, Text};
use mind::idl::{keystore, parse, socket, vfs};
use mind::ipc::Endpoint;
use mind::sse;
use mind::tls;
use mmp::e2ee::{
    normalize_safety_number, open_blob, open_direct_content, open_room_content, open_room_key, roster_hash,
    safety_number, seal_blob, seal_direct_content, seal_room_content, seal_room_key, AccountSecrets, CipherEnvelope,
    FileAttachment, MessageContent, PublicBundle, AEAD_TAG_LEN,
};
use mmp::json::{self, Flat, FlatKind, Value};
use mmp::sign::sign_challenge;
use mmp::wire::*;
use mmp::{
    conversation_id, format_byte_size, guess_mime_type, hex, sanitize_filename, Target, E2EE_STATEMENT,
    MAX_FILE_CIPHER_BYTES, MAX_FILE_PLAIN_BYTES, SSE_EVENT_MAX, TEXT_MAX,
};

mind::request!(
    REQUEST_CONSOLE
        | REQUEST_NETWORK
        | REQUEST_PARSE
        | REQUEST_TLS
        | REQUEST_SECRETS
        | REQUEST_OWN
        | REQUEST_BLOCKSTORE
        | REQUEST_FILES
        | REQUEST_WINDOW
);

const STACK: Endpoint = Endpoint(SLOT_NETWORK);
const TLS: Endpoint = Endpoint(SLOT_TLS);
const SHARED_PARSE: Endpoint = Endpoint(SLOT_PARSE);
const SECRETS: Endpoint = Endpoint(SLOT_SECRETS);
const STORE: Endpoint = Endpoint(SLOT_BLOCKSTORE);

const CKP_CONTRACT: &str = "msg";
const CKP_VERSION: u16 = 1;
const CKP_SCHEMA: u16 = 1;
const CKP_STATE_MAX: usize = 256;

const CONNECT_MS: u32 = 10_000;
const CALL_IDLE_MS: usize = 15_000;
const SSE_IDLE_MS: usize = 25_000; // msgd sends SSE `: keepalive` every 10 s
const PARSED_MAX: usize = 16_384; // parse.wit `json` input bound
const HIST_CACHE_MAX: usize = 16_384;
const PEERS_FILE_MAX: usize = 32_768;
const KEYSTORE_RING_MAX: usize = 16_384;

struct Fail(i32, String);

fn now_ms() -> usize {
    mind::time::uptime_ms()
}

fn wipe_bytes(buf: &mut [u8]) {
    for b in buf.iter_mut() {
        unsafe { core::ptr::write_volatile(b, 0) };
    }
}

// ============================================================================
// `mind::checkpoint` Format 4 Persistence (`313` / `950-COM-0014`)
// ============================================================================

const MSG_NEEDS: [(&str, &str, u8, &str, Mode); 6] = [
    ("store", "mind:blockstore", mind::idl::blockstore::VERSION.0, "checkpoint", Mode::Refuse),
    ("network", "mind:socket", mind::idl::socket::VERSION.0, "mmp", Mode::Degrade),
    ("tls", "mind:tls", mind::idl::tls::VERSION.0, "tlsroots", Mode::Degrade),
    ("parse", "mind:parse", mind::idl::parse::VERSION.0, "json", Mode::Degrade),
    ("secrets", "mind:keystore", mind::idl::keystore::VERSION.0, "msg", Mode::Degrade),
    ("own", "mind:vfs", mind::idl::vfs::VERSION.0, "own", Mode::Degrade),
];

fn holds_binding(binding: &str) -> bool {
    let slot = match binding {
        "store" => SLOT_BLOCKSTORE,
        "network" => SLOT_NETWORK,
        "tls" => SLOT_TLS,
        "parse" => SLOT_PARSE,
        "secrets" => SLOT_SECRETS,
        "own" => SLOT_OWN,
        _ => return false,
    };
    mind::dev::cap_info(slot).0 == CAP_KIND_ENDPOINT
}

fn msg_offer(need: &Need) -> Offer {
    let Some(&(binding, interface, major, _, _)) =
        MSG_NEEDS.iter().find(|n| n.0 == need.binding.as_str())
    else {
        return Offer::Missing;
    };
    if !holds_binding(binding) || need.interface.as_str() != interface {
        return Offer::Missing;
    }
    if need.major != major {
        return Offer::Version(major);
    }
    Offer::Held
}

struct BlockStoreClient;

impl checkpoint::Store for BlockStoreClient {
    fn put(&mut self, data: &[u8]) -> Result<Cid, CkpError> {
        let mut out = [0u8; 36];
        match blockstore::put(STORE, blockstore::Codec::Raw, data, &mut out) {
            Ok(Ok(n)) => Cid::from_bytes(&out[..n]).map_err(|_| CkpError::Store),
            _ => Err(CkpError::Store),
        }
    }

    fn get(&mut self, cid: &Cid, out: &mut [u8]) -> Result<usize, CkpError> {
        match blockstore::get(STORE, &cid.to_bytes(), out) {
            Ok(Ok(n)) => Ok(n),
            _ => Err(CkpError::Store),
        }
    }

    fn snapshot(&mut self, names: [&str; 2]) -> Result<[(u64, Option<Cid>); 2], CkpError> {
        let texts = names.map(|n| Text::new(n).unwrap_or_default());
        let Ok(Ok(heads)) = blockstore::snapshot(STORE, &texts) else {
            return Err(CkpError::Store);
        };
        let mut out = [(0, None); 2];
        for (o, h) in out.iter_mut().zip(heads.as_slice()) {
            *o = (h.version, Cid::from_bytes(h.root.as_slice()).ok());
        }
        Ok(out)
    }

    fn commit(&mut self, names: [&str; 2], expected: u64, roots: [Cid; 2]) -> Result<u64, CkpError> {
        let updates = [0, 1].map(|k| Update {
            name: Text::new(names[k]).unwrap_or_default(),
            expected,
            root: List::from_slice(&roots[k].to_bytes()).unwrap_or_default(),
        });
        match blockstore::commit(STORE, &updates) {
            Ok(Ok(done)) => done.versions.as_slice().first().copied().ok_or(CkpError::Store),
            Ok(Err(blockstore::Error::Conflict)) => Err(CkpError::Fenced),
            _ => Err(CkpError::Store),
        }
    }
}

fn checkpoint_component(account: &str) -> String {
    if account.len() <= 28 {
        format!("msg.{account}")
    } else {
        let h = mind::sha256::digest(account.as_bytes());
        format!("msg.{}", &hex(&h)[..28])
    }
}

fn read_own_seen(account: &str) -> u64 {
    let file = format!("{account}.seen");
    let mut buf = [0u8; 32];
    mind::fs::own::read(&file, &mut buf)
        .ok()
        .and_then(|n| core::str::from_utf8(&buf[..n]).ok()?.trim().parse().ok())
        .unwrap_or(0)
}

fn write_own_seen(account: &str, after: u64) {
    let file = format!("{account}.seen");
    let _ = mind::fs::own::write(&file, format!("{after}\n").as_bytes());
}

enum AccountCheckpoint {
    Blockstore {
        account: String,
        component: String,
        names: Names,
        from_epoch: u64,
        manifest: Box<Manifest>,
        state_digest: [u8; 32],
    },
    OwnFallback {
        account: String,
        inbox: u64,
        state_digest: [u8; 32],
    },
}

impl AccountCheckpoint {
    #[inline(never)]
    fn open(account: &str, initial_peers_digest: [u8; 32]) -> Result<Self, Fail> {
        if !holds_binding("store") {
            return Ok(Self::OwnFallback {
                account: String::from(account),
                inbox: read_own_seen(account),
                state_digest: initial_peers_digest,
            });
        }
        let component = checkpoint_component(account);
        let names = Names::of(&component)
            .ok_or_else(|| Fail(EXIT_STATE, format!("invalid checkpoint component '{component}'")))?;
        let mut buf = alloc::vec![0u8; CKP_MAX];
        let restored = match restore(&mut BlockStoreClient, &names, CKP_CONTRACT, CKP_VERSION, CKP_SCHEMA, &mut buf) {
            Ok(r) => r,
            Err(CkpError::Version(found)) => {
                return Err(Fail(
                    EXIT_STATE,
                    format!("checkpoint format {found} refused; msg speaks format {FORMAT} (MC-12.4)"),
                ))
            }
            Err(CkpError::Contract(found)) => {
                return Err(Fail(
                    EXIT_STATE,
                    format!("checkpoint contract version {found} refused; msg speaks version {CKP_VERSION}"),
                ))
            }
            Err(CkpError::Schema(found)) => {
                return Err(Fail(
                    EXIT_STATE,
                    format!("checkpoint state schema {found} refused; msg speaks schema {CKP_SCHEMA}"),
                ))
            }
            Err(CkpError::Released(ep)) => {
                return Err(Fail(
                    EXIT_STATE,
                    format!("RELEASED: {component} was moved out of this store at epoch {ep} (MC-6.12)"),
                ))
            }
            Err(CkpError::Fenced) => {
                return Err(Fail(
                    EXIT_STATE,
                    format!("FENCED: {component} was superseded by another instance (MC-6.12)"),
                ))
            }
            Err(e) => {
                return Err(Fail(
                    EXIT_STATE,
                    format!("checkpoint restore of {component} failed ({e:?})"),
                ))
            }
        };

        match restored {
            Restored::Fresh { epoch } => {
                let contract_lbl = Label::new(CKP_CONTRACT).unwrap();
                let mut m = Manifest::new(contract_lbl, CKP_VERSION, CKP_SCHEMA, Cid::raw(b""));
                m.inbox = read_own_seen(account);
                let _ = m.add_resource("blockstore");
                for (binding, interface, major, resource, mode) in MSG_NEEDS {
                    m.add_need(binding, interface, major, resource, mode)
                        .map_err(|e| Fail(EXIT_STATE, format!("checkpoint add_need: {e:?}")))?;
                }
                Ok(Self::Blockstore {
                    account: String::from(account),
                    component,
                    names,
                    from_epoch: epoch,
                    manifest: Box::new(m),
                    state_digest: initial_peers_digest,
                })
            }
            Restored::Found(m) => {
                let bound = rebind(&m, msg_offer);
                if let Some(b) = bound.refused() {
                    return Err(Fail(
                        EXIT_STATE,
                        format!("{component} NOT RESUMED: need {} is not met (MC-6.11)", b.need.binding),
                    ));
                }
                let mut state_buf = [0u8; CKP_STATE_MAX];
                let n = checkpoint::Store::get(&mut BlockStoreClient, &m.state, &mut state_buf)
                    .map_err(|e| Fail(EXIT_STATE, format!("checkpoint state read failed ({e:?})")))?;
                let Some((saved_acc, saved_digest)) = cli::decode_checkpoint_state(&state_buf[..n]) else {
                    return Err(Fail(EXIT_STATE, String::from("checkpoint state block corrupt")));
                };
                if saved_acc != account {
                    return Err(Fail(
                        EXIT_STATE,
                        format!("checkpoint account mismatch ('{saved_acc}' != '{account}')"),
                    ));
                }
                Ok(Self::Blockstore {
                    account: String::from(account),
                    component,
                    names,
                    from_epoch: m.epoch,
                    manifest: Box::new(m),
                    state_digest: saved_digest,
                })
            }
        }
    }

    fn inbox(&self) -> u64 {
        match self {
            Self::Blockstore { manifest, .. } => manifest.inbox,
            Self::OwnFallback { inbox, .. } => *inbox,
        }
    }

    #[inline(never)]
    fn save_if_changed(&mut self, new_inbox: u64, peers_digest: &[u8; 32], force: bool) -> Result<(), Fail> {
        match self {
            Self::OwnFallback {
                account,
                inbox,
                state_digest,
            } => {
                if new_inbox > *inbox || force {
                    *inbox = (*inbox).max(new_inbox);
                    write_own_seen(account, *inbox);
                }
                *state_digest = *peers_digest;
                Ok(())
            }
            Self::Blockstore {
                account,
                component,
                names,
                from_epoch,
                manifest,
                state_digest,
            } => {
                let target_inbox = manifest.inbox.max(new_inbox);
                if !force && *from_epoch > 0 && target_inbox == manifest.inbox && state_digest == peers_digest {
                    return Ok(());
                }
                let encoded_state = cli::encode_checkpoint_state(account, peers_digest);
                let state_cid = checkpoint::Store::put(&mut BlockStoreClient, encoded_state.as_bytes())
                    .map_err(|e| Fail(EXIT_STATE, format!("{component}: checkpoint state put failed ({e:?})")))?;
                manifest.inbox = target_inbox;
                manifest.state = state_cid;
                manifest.sequence += 1;
                let mut buf = alloc::vec![0u8; CKP_MAX];
                match save(&mut BlockStoreClient, names, manifest.as_mut(), *from_epoch, &mut buf) {
                    Ok(new_ep) => {
                        *from_epoch = new_ep;
                        *state_digest = *peers_digest;
                        write_own_seen(account, target_inbox);
                        Ok(())
                    }
                    Err(CkpError::Fenced) => Err(Fail(
                        EXIT_STATE,
                        format!(
                            "FENCED: {component} epoch {} is no longer current; another instance saved first (MC-6.12)",
                            *from_epoch
                        ),
                    )),
                    Err(e) => Err(Fail(
                        EXIT_STATE,
                        format!("{component}: checkpoint save failed ({e:?})"),
                    )),
                }
            }
        }
    }
}

// ============================================================================
// TLS 1.3 Transport & Isolated `parse` Helper (`MC-11.6`, `MC-11.11`)
// ============================================================================

struct Link {
    session: u32,
    idle_ms: usize,
    deadline_ms: Option<usize>,
    interruptible: bool,
    interrupted: bool,
    timed_out: bool,
}

impl Link {
    fn api(session: u32) -> Self {
        Self {
            session,
            idle_ms: CALL_IDLE_MS,
            deadline_ms: None,
            interruptible: false,
            interrupted: false,
            timed_out: false,
        }
    }

    fn stream(session: u32, deadline_ms: Option<usize>) -> Self {
        Self {
            session,
            idle_ms: SSE_IDLE_MS,
            deadline_ms,
            interruptible: true,
            interrupted: false,
            timed_out: false,
        }
    }
}

impl Transport for Link {
    fn send(&mut self, data: &[u8]) -> Result<(), http::Error> {
        let (mut sent, until) = (0, now_ms() + self.idle_ms);
        while sent < data.len() {
            let end = data.len().min(sent + 4096);
            let n = match tls::send(TLS, self.session, &data[sent..end]) {
                Ok(Ok(n)) => n as usize,
                Ok(Err(tls::Error::Again)) => 0,
                _ => return Err(http::Error::Transport),
            };
            if n == 0 {
                if now_ms() >= until {
                    return Err(http::Error::Transport);
                }
                mind::time::sleep(5);
            }
            sent += n;
        }
        Ok(())
    }

    fn receive(&mut self, buffer: &mut [u8]) -> Result<usize, http::Error> {
        let (until, length) = (now_ms() + self.idle_ms, buffer.len().min(4096));
        loop {
            match tls::receive(TLS, self.session, length as u32, &mut buffer[..length]) {
                Ok(Ok(n)) if n > 0 => return Ok(n as usize),
                Ok(Ok(_)) | Ok(Err(tls::Error::Again)) => {}
                Ok(Err(tls::Error::Closed)) => return Ok(0),
                _ => return Err(http::Error::Transport),
            }
            if self.interruptible {
                if let Some(key) = mind::input::read_key() {
                    if mind::input::is_escape(key) {
                        self.interrupted = true;
                        return Ok(0);
                    }
                }
                if let Some(d) = self.deadline_ms {
                    if now_ms() >= d {
                        self.timed_out = true;
                        return Ok(0);
                    }
                }
            }
            if now_ms() >= until {
                return Err(http::Error::Transport);
            }
            mind::time::sleep(10);
        }
    }
}

impl Drop for Link {
    fn drop(&mut self) {
        let _ = tls::close(TLS, self.session);
    }
}

/// keystore secret names must fit `string<32>` (`keystore.wit` 1.4).
fn key_secret_name(account: &str) -> String {
    if account.len() <= 29 {
        format!("k2.{account}")
    } else {
        let h = mind::sha256::digest(account.as_bytes());
        format!("k2.{}", &hex(&h)[..28])
    }
}

fn token_secret_name(account: &str) -> String {
    if account.len() <= 30 {
        format!("t.{account}")
    } else {
        let h = mind::sha256::digest(account.as_bytes());
        format!("th.{}", &hex(&h)[..28])
    }
}

fn room_ring_secret_name(account: &str) -> String {
    if account.len() <= 29 {
        format!("rk.{account}")
    } else {
        let h = mind::sha256::digest(account.as_bytes());
        format!("rk.{}", &hex(&h)[..28])
    }
}

fn ensure_own() -> Result<(), Fail> {
    if mind::fs::own::given() {
        Ok(())
    } else {
        Err(Fail(
            EXIT_STATE,
            String::from("no own data directory: run msg by its program name"),
        ))
    }
}

/// Writes `data` into `SLOT_OWN` at `rel_path` (creating a single parent subdirectory such as `downloads/` if needed).
fn write_own_rel_file(rel_path: &str, data: &[u8]) -> Result<(), Fail> {
    ensure_own()?;
    let own = Endpoint(SLOT_OWN);
    let root = vfs::root(own, "")
        .map_err(|_| Fail(EXIT_STATE, String::from("SLOT_OWN root IPC failed")))?
        .map_err(|e| Fail(EXIT_STATE, format!("SLOT_OWN root: {e:?}")))?;
    let res = (|| -> Result<(), Fail> {
        let (dir_handle, close_dir, leaf) = match rel_path.split_once('/') {
            Some((dir, rest)) => {
                if dir.is_empty() || rest.is_empty() || rest.contains('/') {
                    return Err(Fail(EXIT_USAGE, format!("unsupported own path '{rel_path}'")));
                }
                let dh = vfs::open_dir(own, root, dir, true)
                    .map_err(|_| Fail(EXIT_STATE, format!("SLOT_OWN mkdir {dir} IPC failed")))?
                    .map_err(|e| Fail(EXIT_STATE, format!("SLOT_OWN mkdir {dir}: {e:?}")))?;
                (dh, true, rest)
            }
            None => (root, false, rel_path),
        };
        let fh_res = vfs::open(
            own,
            dir_handle,
            leaf,
            mind::fs::MODE_WRITE | mind::fs::MODE_CREATE | mind::fs::MODE_TRUNCATE,
        );
        let fh = match fh_res {
            Ok(Ok(h)) => h,
            other => {
                if close_dir {
                    let _ = vfs::close(own, dir_handle);
                }
                return Err(Fail(EXIT_STATE, format!("SLOT_OWN open {rel_path}: {other:?}")));
            }
        };
        let mut done = 0usize;
        let write_res = (|| -> Result<(), Fail> {
            while done < data.len() {
                let n = (data.len() - done).min(mind::fs::CHUNK);
                let wrote = vfs::write(own, fh, done as u32, &data[done..done + n])
                    .map_err(|_| Fail(EXIT_STATE, String::from("SLOT_OWN write IPC failed")))?
                    .map_err(|e| Fail(EXIT_STATE, format!("SLOT_OWN write: {e:?}")))? as usize;
                if wrote == 0 {
                    return Err(Fail(EXIT_STATE, String::from("SLOT_OWN out of disk space")));
                }
                done += wrote;
            }
            vfs::flush(own, fh)
                .map_err(|_| Fail(EXIT_STATE, String::from("SLOT_OWN flush IPC failed")))?
                .map_err(|e| Fail(EXIT_STATE, format!("SLOT_OWN flush: {e:?}")))
        })();
        let _ = vfs::close(own, fh);
        if close_dir {
            let _ = vfs::close(own, dir_handle);
        }
        write_res
    })();
    let _ = vfs::close(own, root);
    res
}

fn active_account(override_name: Option<&str>) -> Result<String, Fail> {
    ensure_own()?;
    if let Some(name) = override_name {
        mmp::validate_account_name(name).map_err(|e| Fail(EXIT_USAGE, e.to_string()))?;
        return Ok(String::from(name));
    }
    let mut buf = [0u8; 64];
    let n = mind::fs::own::read("active", &mut buf).map_err(|_| {
        Fail(
            EXIT_STATE,
            String::from("no registered account yet: msg register <server> <name> --invite-file <path>"),
        )
    })?;
    let name = core::str::from_utf8(&buf[..n])
        .map_err(|_| Fail(EXIT_STATE, String::from("corrupt active account file")))?
        .trim();
    mmp::validate_account_name(name).map_err(|e| Fail(EXIT_STATE, e.to_string()))?;
    Ok(String::from(name))
}

fn load_account_config(account: &str) -> Result<AccountConfig, Fail> {
    ensure_own()?;
    let file = format!("{account}.conf");
    let mut buf = [0u8; 1024];
    let n = mind::fs::own::read(&file, &mut buf).map_err(|_| {
        Fail(
            EXIT_STATE,
            format!("account '{account}' is not configured: msg register <server> {account} --invite-file <path>"),
        )
    })?;
    let text = core::str::from_utf8(&buf[..n]).map_err(|_| Fail(EXIT_STATE, format!("{file} is not UTF-8")))?;
    cli::decode_account_config(text).map_err(|e| Fail(EXIT_STATE, e))
}

fn save_account_config(cfg: &AccountConfig) -> Result<(), Fail> {
    ensure_own()?;
    let file = format!("{}.conf", cfg.account);
    mind::fs::own::write(&file, cli::encode_account_config(cfg).as_bytes())
        .map_err(|e| Fail(EXIT_STATE, format!("{file}: {e:?}")))?;
    mind::fs::own::write("active", cfg.account.as_bytes())
        .map_err(|e| Fail(EXIT_STATE, format!("active: {e:?}")))
}

fn load_peer_trust(account: &str) -> Vec<PeerTrustEntry> {
    let file = format!("{account}.peers");
    let mut buf = alloc::vec![0u8; PEERS_FILE_MAX];
    let Ok(n) = mind::fs::own::read(&file, &mut buf) else {
        return Vec::new();
    };
    let Ok(text) = core::str::from_utf8(&buf[..n]) else {
        return Vec::new();
    };
    cli::decode_peer_trust(text)
}

fn save_peer_trust(account: &str, entries: &[PeerTrustEntry]) -> Result<(), Fail> {
    let file = format!("{account}.peers");
    let encoded = cli::encode_peer_trust(entries);
    mind::fs::own::write(&file, encoded.as_bytes()).map_err(|e| Fail(EXIT_STATE, format!("{file}: {e:?}")))
}

fn peers_sha256(entries: &[PeerTrustEntry]) -> [u8; 32] {
    let canonical = cli::encode_peer_trust(entries);
    mind::sha256::digest(canonical.as_bytes())
}

fn append_history_cache(account: &str, lines: &[String]) {
    if lines.is_empty() {
        return;
    }
    let file = format!("{account}.hist");
    let mut buf = alloc::vec![0u8; HIST_CACHE_MAX];
    let existing = match mind::fs::own::read(&file, &mut buf) {
        Ok(n) => core::str::from_utf8(&buf[..n]).unwrap_or(""),
        Err(_) => "",
    };
    let mut combined = String::from(existing);
    for line in lines {
        combined.push_str(line);
        combined.push('\n');
    }
    if combined.len() > HIST_CACHE_MAX {
        let mut cut = combined.len() - HIST_CACHE_MAX;
        while !combined.is_char_boundary(cut) {
            cut += 1;
        }
        if let Some(nl) = combined[cut..].find('\n') {
            cut += nl + 1;
        }
        combined.drain(..cut);
    }
    let _ = mind::fs::own::write(&file, combined.as_bytes());
}

fn load_or_create_secrets(account: &str) -> Result<AccountSecrets, Fail> {
    let secret = key_secret_name(account);
    let mut raw = [0u8; 64];
    match keystore::secret_get(SECRETS, &secret, &mut raw) {
        Ok(Ok(64)) => {
            let res = AccountSecrets::from_keystore_bytes(account, &raw)
                .map_err(|e| Fail(EXIT_STATE, format!("invalid account secrets in keystore: {e}")));
            wipe_bytes(&mut raw);
            return res;
        }
        Ok(Ok(_)) => {
            wipe_bytes(&mut raw);
            return Err(Fail(EXIT_STATE, String::from("corrupt key length in keystore")));
        }
        Ok(Err(keystore::Error::Missing)) => {}
        Ok(Err(e)) => return Err(Fail(EXIT_STATE, format!("keystore refused key read: {e:?}"))),
        Err(_) => return Err(Fail(EXIT_STATE, String::from("no keystore secrets client (run msg by its name)"))),
    }
    if !mind::random::fill(&mut raw) {
        return Err(Fail(
            EXIT_STATE,
            String::from("no hardware entropy for Ed25519 + X25519 keys"),
        ));
    }
    let secrets = AccountSecrets::from_keystore_bytes(account, &raw)
        .map_err(|e| Fail(EXIT_STATE, format!("key generation failed: {e}")))?;
    let put_res = keystore::secret_put(SECRETS, &secret, &secrets.to_keystore_bytes());
    wipe_bytes(&mut raw);
    match put_res {
        Ok(Ok(())) => Ok(secrets),
        other => Err(Fail(
            EXIT_STATE,
            format!("keystore refused key store: {:?}", other.map_err(|_| ())),
        )),
    }
}

fn load_secrets(account: &str) -> Result<AccountSecrets, Fail> {
    let secret = key_secret_name(account);
    let mut raw = [0u8; 64];
    match keystore::secret_get(SECRETS, &secret, &mut raw) {
        Ok(Ok(64)) => {
            let res = AccountSecrets::from_keystore_bytes(account, &raw)
                .map_err(|e| Fail(EXIT_STATE, format!("invalid account secrets in keystore: {e}")));
            wipe_bytes(&mut raw);
            res
        }
        Ok(Err(keystore::Error::Missing)) => Err(Fail(
            EXIT_STATE,
            format!("no mmp/2 Ed25519+X25519 keys for '{account}' in keystore: msg register first"),
        )),
        Ok(Ok(_)) => {
            wipe_bytes(&mut raw);
            Err(Fail(EXIT_STATE, String::from("corrupt key length in keystore")))
        }
        Ok(Err(e)) => Err(Fail(EXIT_STATE, format!("keystore refused key read: {e:?}"))),
        Err(_) => Err(Fail(EXIT_STATE, String::from("no keystore secrets client"))),
    }
}

fn load_room_ring(account: &str) -> RoomKeyRing {
    let name = room_ring_secret_name(account);
    let mut raw = alloc::vec![0u8; KEYSTORE_RING_MAX];
    let ring = match keystore::secret_get(SECRETS, &name, &mut raw) {
        Ok(Ok(n)) => RoomKeyRing::decode_bytes(&raw[..n]).unwrap_or_default(),
        _ => RoomKeyRing::default(),
    };
    wipe_bytes(&mut raw);
    ring
}

fn save_room_ring(account: &str, ring: &RoomKeyRing) -> Result<(), Fail> {
    let name = room_ring_secret_name(account);
    let mut raw = ring.encode_bytes();
    let res = keystore::secret_put(SECRETS, &name, &raw);
    wipe_bytes(&mut raw);
    match res {
        Ok(Ok(())) => Ok(()),
        other => Err(Fail(
            EXIT_STATE,
            format!("keystore refused room-keyring store: {:?}", other.map_err(|_| ())),
        )),
    }
}

fn load_cached_token(account: &str) -> Option<[u8; 32]> {
    let secret = token_secret_name(account);
    let mut raw = [0u8; 32];
    match keystore::secret_get(SECRETS, &secret, &mut raw) {
        Ok(Ok(32)) => Some(raw),
        _ => None,
    }
}

fn save_cached_token(account: &str, token: &[u8; 32]) {
    let secret = token_secret_name(account);
    let _ = keystore::secret_put(SECRETS, &secret, token);
}

struct IsolatedParser {
    session: mind::parse::Session,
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
    fn parse_json(&mut self, body: &[u8]) -> Result<Value, Fail> {
        if body.len() > PARSED_MAX {
            return Err(Fail(
                EXIT_NET,
                format!("server JSON is {} bytes, over parse service's {PARSED_MAX}-byte bound", body.len()),
            ));
        }
        for attempt in 0..2 {
            match parse_json_with(self.session.endpoint(), body) {
                Ok(v) => return Ok(v),
                Err(JsonParseErr::Ipc) if attempt == 0 => {
                    self.restart_if_own();
                    continue;
                }
                Err(JsonParseErr::Ipc) => return Err(Fail(EXIT_NET, String::from("parse service unreachable"))),
                Err(JsonParseErr::Refused) => {
                    return Err(Fail(EXIT_NET, String::from("parse service refused malformed JSON")))
                }
                Err(JsonParseErr::Tree(e)) => return Err(Fail(EXIT_NET, format!("malformed JSON tree ({e:?})"))),
            }
        }
        Err(Fail(EXIT_NET, String::from("parse service unreachable")))
    }
}

enum JsonParseErr {
    Ipc,
    Refused,
    Tree(json::Error),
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

fn resolve_server(host: &str, address: Option<u32>, port: u16) -> Result<u32, Fail> {
    if let Some(ip) = address {
        return Ok(ip);
    }
    match socket::resolve(STACK, host, 0, 0, 5000) {
        Ok(Ok(ip)) => Ok(ip),
        Ok(Err(socket::Error::Denied)) => Err(Fail(
            EXIT_DENIED,
            format!("{host}:{port}: refused by the network policy (no flow grant for msg, MC-11.6)"),
        )),
        Ok(Err(e)) => Err(Fail(EXIT_NET, format!("{host}: DNS resolution failed ({e:?})"))),
        Err(_) => Err(Fail(
            EXIT_DENIED,
            format!("{host}:{port}: no network capability granted (MC-11.6)"),
        )),
    }
}

fn open_tls_session(host: &str, address: u32, port: u16, pin: Option<&[u8; 32]>) -> Result<u32, Fail> {
    let session = match tls::attach(TLS, SLOT_NETWORK) {
        Ok(Ok(s)) => s,
        Ok(Err(tls::Error::Denied)) => {
            return Err(Fail(
                EXIT_DENIED,
                format!("{host}:{port}: refused by the network policy (MC-11.6)"),
            ))
        }
        Ok(Err(e)) => return Err(Fail(EXIT_NET, format!("TLS attach failed ({e:?})"))),
        Err(_) => return Err(Fail(EXIT_NET, String::from("no TLS client lent by launcher"))),
    };
    let outcome = match pin {
        Some(spki) => tls::connect_pinned(TLS, session, host, address, port, spki, CONNECT_MS),
        None => tls::connect(TLS, session, host, address, port, false, CONNECT_MS),
    };
    match outcome {
        Ok(Ok(_)) => Ok(session),
        other => {
            let _ = tls::close(TLS, session);
            match other {
                Ok(Err(tls::Error::Denied)) => Err(Fail(
                    EXIT_DENIED,
                    format!("{host}:{port}: refused by the network policy (no flow grant for msg, MC-11.6)"),
                )),
                Ok(Err(tls::Error::Certificate)) => Err(Fail(
                    EXIT_CERT,
                    format!("{host}:{port}: server TLS certificate or pin refused"),
                )),
                Ok(Err(tls::Error::Timeout)) => {
                    Err(Fail(EXIT_TIMEOUT, format!("{host}:{port}: TLS connect timed out")))
                }
                Ok(Err(e)) => Err(Fail(EXIT_NET, format!("{host}:{port}: TLS failed ({e:?})"))),
                Err(e) => Err(Fail(EXIT_NET, format!("{host}:{port}: TLS IPC failed ({e:?})"))),
                Ok(Ok(_)) => unreachable!(),
            }
        }
    }
}

// ============================================================================
// `mmp/2` E2EE Client + Checkpoint Coordinator
// ============================================================================

struct Client {
    cfg: AccountConfig,
    secrets: AccountSecrets,
    token: Option<[u8; 32]>,
    conn: Option<Box<Connection<Link>>>,
    parser: IsolatedParser,
    peers: Vec<PeerTrustEntry>,
    bundle_cache: Vec<PublicBundle>,
    room_ring: RoomKeyRing,
    checkpoint: AccountCheckpoint,
    warned_peers: Vec<String>,
}

fn derive_idempotent_material(
    secrets: &AccountSecrets,
    to_wire: &str,
    client_id: &str,
    body_bytes: &[u8],
) -> ([u8; 32], [u8; 32], [u8; 12]) {
    let mut secret_bytes = secrets.to_keystore_bytes();
    let mut preimage = Vec::with_capacity(32 + secret_bytes.len() + to_wire.len() + client_id.len() + body_bytes.len());
    preimage.extend_from_slice(b"mmp/2-idempotent-send\0");
    preimage.extend_from_slice(&secret_bytes);
    wipe_bytes(&mut secret_bytes);
    preimage.extend_from_slice(&(to_wire.len() as u32).to_le_bytes());
    preimage.extend_from_slice(to_wire.as_bytes());
    preimage.extend_from_slice(&(client_id.len() as u32).to_le_bytes());
    preimage.extend_from_slice(client_id.as_bytes());
    preimage.extend_from_slice(&(body_bytes.len() as u32).to_le_bytes());
    preimage.extend_from_slice(body_bytes);
    preimage.push(0x01);
    let tag_idx = preimage.len() - 1;

    let ephem_seed = mind::sha256::digest(&preimage);
    preimage[tag_idx] = 0x02;
    let content_key = mind::sha256::digest(&preimage);
    preimage[tag_idx] = 0x03;
    let mut nonce_full = mind::sha256::digest(&preimage);
    wipe_bytes(&mut preimage);

    let mut nonce = [0u8; 12];
    nonce.copy_from_slice(&nonce_full[..12]);
    wipe_bytes(&mut nonce_full);
    (ephem_seed, content_key, nonce)
}

impl Client {
    fn open(account: &str) -> Result<Self, Fail> {
        let cfg = load_account_config(account)?;
        let secrets = load_secrets(&cfg.account)?;
        let token = load_cached_token(&cfg.account);
        let peers = load_peer_trust(&cfg.account);
        let digest = peers_sha256(&peers);
        let checkpoint = AccountCheckpoint::open(&cfg.account, digest)?;
        let room_ring = load_room_ring(&cfg.account);
        Ok(Self {
            cfg,
            secrets,
            token,
            conn: None,
            parser: IsolatedParser::new(),
            peers,
            bundle_cache: Vec::new(),
            room_ring,
            checkpoint,
            warned_peers: Vec::new(),
        })
    }

    fn inbox(&self) -> u64 {
        self.checkpoint.inbox()
    }

    fn advance_inbox(&mut self, event_id: u64) -> Result<(), Fail> {
        let digest = peers_sha256(&self.peers);
        let target = self.checkpoint.inbox().max(event_id);
        self.checkpoint.save_if_changed(target, &digest, false)
    }

    fn commit_peer_trust(&mut self, force_ckp: bool) -> Result<(), Fail> {
        save_peer_trust(&self.cfg.account, &self.peers)?;
        let digest = peers_sha256(&self.peers);
        let inbox = self.checkpoint.inbox();
        self.checkpoint.save_if_changed(inbox, &digest, force_ckp)
    }

    fn note_peer_bundle(&mut self, bundle: &PublicBundle, warn_cli: bool) -> Result<PeerKeyState, Fail> {
        bundle
            .verify()
            .map_err(|e| Fail(EXIT_CERT, format!("peer '{}' prekey signature invalid: {e}", bundle.account)))?;
        if let Some(pos) = self.bundle_cache.iter().position(|b| b.account == bundle.account) {
            self.bundle_cache[pos] = bundle.clone();
        } else {
            self.bundle_cache.push(bundle.clone());
        }
        if bundle.account == self.cfg.account {
            if bundle.public_key != self.secrets.ed25519_public()
                || bundle.x25519_public != self.secrets.x25519_public()
            {
                return Err(Fail(
                    EXIT_CERT,
                    String::from("server returned substituted key bundle for our own account!"),
                ));
            }
            return Ok(PeerKeyState::Verified);
        }
        let (state, dirty) = cli::observe_peer_keys(
            &mut self.peers,
            &bundle.account,
            &bundle.public_key,
            &bundle.x25519_public,
            &bundle.x25519_sig,
        );
        if dirty {
            self.commit_peer_trust(false)?;
        }
        if state == PeerKeyState::KeyChanged
            && warn_cli
            && !self.warned_peers.iter().any(|p| p == &bundle.account)
        {
            self.warned_peers.push(bundle.account.clone());
            mind::println!(
                "msg: WARNING: key for '{}' changed! Run 'msg safety {}' and 'msg verify {} <number>'.",
                bundle.account,
                bundle.account,
                bundle.account
            );
        }
        Ok(state)
    }

    fn fetch_peer_bundle(&mut self, peer_account: &str, warn_cli: bool) -> Result<(PublicBundle, PeerKeyState), Fail> {
        if peer_account == self.cfg.account {
            return Ok((self.secrets.public_bundle(), PeerKeyState::Verified));
        }
        if let Some(cached) = self.bundle_cache.iter().find(|b| b.account == peer_account).cloned() {
            let state = self.note_peer_bundle(&cached, warn_cli)?;
            return Ok((cached, state));
        }
        let path = format!("/mmp/2/keys?account={}", cli::percent_encode_query(peer_account));
        let (_, val) = self.authed_call(Method::Get, &path, b"", &[200])?;
        let resp = KeyBundleResponse::decode_value(&val).map_err(|e| Fail(EXIT_CERT, e.to_string()))?;
        if resp.bundle.account != peer_account {
            return Err(Fail(
                EXIT_CERT,
                format!("server returned key bundle for '{}' instead of '{peer_account}'", resp.bundle.account),
            ));
        }
        let state = self.note_peer_bundle(&resp.bundle, warn_cli)?;
        Ok((resp.bundle, state))
    }

    #[inline(never)]
    fn ensure_conn(&mut self) -> Result<&mut Connection<Link>, Fail> {
        if self.conn.as_ref().is_none_or(|c| !c.open()) {
            let addr = resolve_server(&self.cfg.host, self.cfg.address, self.cfg.port)?;
            let session = open_tls_session(&self.cfg.host, addr, self.cfg.port, self.cfg.pin.as_ref())?;
            self.conn = Some(Box::new(Connection::new(Link::api(session))));
        }
        Ok(self.conn.as_deref_mut().unwrap())
    }

    #[inline(never)]
    fn raw_call(
        &mut self,
        method: Method,
        path_and_query: &str,
        bearer: Option<&[u8; 32]>,
        body: &[u8],
    ) -> Result<(u16, Value), Fail> {
        let url_text = format!("https://{}:{}{}", self.cfg.host, self.cfg.port, path_and_query);
        let url = Url::parse(&url_text).map_err(|_| Fail(EXIT_USAGE, format!("invalid path '{path_and_query}'")))?;
        let auth_header = bearer.map(|t| format!("Bearer {}", hex(t)));
        let result = (|| -> Result<(u16, Vec<u8>), Fail> {
            let addr = resolve_server(&self.cfg.host, self.cfg.address, self.cfg.port)?;
            if self.conn.as_ref().is_none_or(|c| !c.open()) {
                let session = open_tls_session(&self.cfg.host, addr, self.cfg.port, self.cfg.pin.as_ref())?;
                self.conn = Some(Box::new(Connection::new(Link::api(session))));
            }
            let conn = self.conn.as_deref_mut().unwrap();
            let mut headers: Vec<(&str, &str)> = Vec::with_capacity(3);
            if matches!(method, Method::Post) {
                headers.push(("Content-Type", "application/json"));
            }
            if matches!(method, Method::Get) {
                headers.push(("Accept", "application/json"));
            }
            if let Some(a) = auth_header.as_deref() {
                headers.push(("Authorization", a));
            }
            let mut src: &[u8] = body;
            let with_body =
                matches!(method, Method::Post).then(|| (body.len() as u64, &mut src as &mut dyn http::Source));
            let mut resp = conn
                .request(method, &url, &headers, with_body, &mut self.parser.session, false)
                .map_err(|e| Fail(EXIT_NET, format!("{path_and_query}: HTTP {e:?}")))?;
            let status = resp.status;
            let mut out = Vec::new();
            let mut chunk = [0u8; 2048];
            loop {
                match resp.read(&mut chunk) {
                    Ok(0) => break,
                    Ok(n) if out.len() + n <= PARSED_MAX => out.extend_from_slice(&chunk[..n]),
                    Ok(_) => {
                        return Err(Fail(
                            EXIT_NET,
                            format!("{path_and_query}: response exceeds {PARSED_MAX} bytes"),
                        ))
                    }
                    Err(e) => return Err(Fail(EXIT_NET, format!("{path_and_query}: read {e:?}"))),
                }
            }
            Ok((status, out))
        })();
        let (status, bytes) = match result {
            Ok(pair) => pair,
            Err(f) => {
                self.conn = None;
                return Err(f);
            }
        };
        let val = self.parser.parse_json(&bytes)?;
        Ok((status, val))
    }

    fn login(&mut self) -> Result<[u8; 32], Fail> {
        let start = SessionStartRequest {
            account: self.cfg.account.clone(),
        }
        .encode();
        let (st, ch_val) = self.raw_call(Method::Post, "/mmp/2/session", None, start.as_bytes())?;
        if st != 200 {
            return Err(server_refusal(st, &ch_val));
        }
        let ch = SessionChallenge::decode_value(&ch_val).map_err(|e| Fail(EXIT_SERVER, e.to_string()))?;
        let sig = sign_challenge(self.secrets.signing_key(), &self.cfg.account, &ch.challenge)
            .map_err(|e| Fail(EXIT_STATE, e.to_string()))?;
        let ans = SessionAnswerRequest {
            account: self.cfg.account.clone(),
            challenge_id: ch.challenge_id,
            signature: sig,
        }
        .encode();
        let (st2, tok_val) = self.raw_call(Method::Post, "/mmp/2/session/answer", None, ans.as_bytes())?;
        if st2 != 200 {
            return Err(server_refusal(st2, &tok_val));
        }
        let tok = SessionToken::decode_value(&tok_val).map_err(|e| Fail(EXIT_SERVER, e.to_string()))?;
        save_cached_token(&self.cfg.account, &tok.token);
        self.token = Some(tok.token);
        Ok(tok.token)
    }

    fn authed_call(&mut self, method: Method, path_and_query: &str, body: &[u8], ok: &[u16]) -> Result<(u16, Value), Fail> {
        let mut tok = match self.token {
            Some(t) => t,
            None => self.login()?,
        };
        for attempt in 0..2 {
            let res = self.raw_call(method, path_and_query, Some(&tok), body);
            match res {
                Ok((401, _)) if attempt == 0 => {
                    tok = self.login()?;
                    continue;
                }
                Err(Fail(EXIT_NET, _)) if attempt == 0 => {
                    self.conn = None;
                    continue;
                }
                Ok((status, val)) => {
                    if ok.contains(&status) {
                        return Ok((status, val));
                    }
                    return Err(server_refusal(status, &val));
                }
                Err(e) => return Err(e),
            }
        }
        unreachable!()
    }

    #[inline(never)]
    fn raw_binary_call(
        &mut self,
        method: Method,
        path_and_query: &str,
        bearer: &[u8; 32],
        content_type: Option<&str>,
        accept: &str,
        body: &[u8],
        max_resp: usize,
    ) -> Result<(u16, Vec<u8>), Fail> {
        let url_text = format!("https://{}:{}{}", self.cfg.host, self.cfg.port, path_and_query);
        let url = Url::parse(&url_text).map_err(|_| Fail(EXIT_USAGE, format!("invalid path '{path_and_query}'")))?;
        let auth_header = format!("Bearer {}", hex(bearer));
        let res = (|| -> Result<(u16, Vec<u8>), Fail> {
            let addr = resolve_server(&self.cfg.host, self.cfg.address, self.cfg.port)?;
            if self.conn.as_ref().is_none_or(|c| !c.open()) {
                let session = open_tls_session(&self.cfg.host, addr, self.cfg.port, self.cfg.pin.as_ref())?;
                self.conn = Some(Box::new(Connection::new(Link::api(session))));
            }
            let conn = self.conn.as_deref_mut().unwrap();
            let mut headers: Vec<(&str, &str)> = Vec::with_capacity(3);
            if let Some(ct) = content_type {
                headers.push(("Content-Type", ct));
            }
            headers.push(("Accept", accept));
            headers.push(("Authorization", &auth_header));
            let mut src: &[u8] = body;
            let with_body = matches!(method, Method::Post | Method::Put)
                .then(|| (body.len() as u64, &mut src as &mut dyn http::Source));
            let mut resp = conn
                .request(method, &url, &headers, with_body, &mut self.parser.session, false)
                .map_err(|e| Fail(EXIT_NET, format!("{path_and_query}: HTTP {e:?}")))?;
            let status = resp.status;
            let mut out = Vec::new();
            let mut chunk = [0u8; 4096];
            loop {
                match resp.read(&mut chunk) {
                    Ok(0) => break,
                    Ok(n) if out.len() + n <= max_resp => out.extend_from_slice(&chunk[..n]),
                    Ok(_) => {
                        return Err(Fail(
                            EXIT_NET,
                            format!("{path_and_query}: response exceeds {max_resp} bytes"),
                        ))
                    }
                    Err(e) => return Err(Fail(EXIT_NET, format!("{path_and_query}: read {e:?}"))),
                }
            }
            Ok((status, out))
        })();
        if res.is_err() {
            self.conn = None;
        }
        res
    }

    fn put_blob(&mut self, sha256: &[u8; 32], ciphertext: &[u8]) -> Result<BlobPutResponse, Fail> {
        let path = format!("/mmp/2/blobs/{}", hex(sha256));
        let mut tok = match self.token {
            Some(t) => t,
            None => self.login()?,
        };
        for attempt in 0..2 {
            match self.raw_binary_call(
                Method::Put,
                &path,
                &tok,
                Some("application/octet-stream"),
                "application/json",
                ciphertext,
                PARSED_MAX,
            ) {
                Ok((401, _)) if attempt == 0 => {
                    tok = self.login()?;
                    continue;
                }
                Err(Fail(EXIT_NET, _)) if attempt == 0 => {
                    self.conn = None;
                    continue;
                }
                Ok((status, bytes)) => {
                    let val = self.parser.parse_json(&bytes)?;
                    if matches!(status, 200 | 201) {
                        return BlobPutResponse::decode_value(&val).map_err(|e| Fail(EXIT_SERVER, e.to_string()));
                    }
                    return Err(server_refusal(status, &val));
                }
                Err(e) => return Err(e),
            }
        }
        unreachable!()
    }

    fn get_blob(&mut self, sha256: &[u8; 32]) -> Result<Vec<u8>, Fail> {
        let path = format!("/mmp/2/blobs/{}", hex(sha256));
        let mut tok = match self.token {
            Some(t) => t,
            None => self.login()?,
        };
        for attempt in 0..2 {
            match self.raw_binary_call(
                Method::Get,
                &path,
                &tok,
                None,
                "application/octet-stream",
                b"",
                MAX_FILE_CIPHER_BYTES,
            ) {
                Ok((401, _)) if attempt == 0 => {
                    tok = self.login()?;
                    continue;
                }
                Err(Fail(EXIT_NET, _)) if attempt == 0 => {
                    self.conn = None;
                    continue;
                }
                Ok((200, bytes)) => return Ok(bytes),
                Ok((status, bytes)) => {
                    let val = self.parser.parse_json(&bytes).unwrap_or(Value::Null);
                    return Err(server_refusal(status, &val));
                }
                Err(e) => return Err(e),
            }
        }
        unreachable!()
    }

    fn fetch_room_info(&mut self, room: &str, warn_cli: bool) -> Result<RoomInfo, Fail> {
        let (_, val) = self.authed_call(Method::Get, "/mmp/2/rooms", b"", &[200])?;
        let resp = RoomsResponse::decode_value(&val).map_err(|e| Fail(EXIT_SERVER, e.to_string()))?;
        let info = resp
            .rooms
            .into_iter()
            .find(|r| r.room == room)
            .ok_or_else(|| Fail(EXIT_SERVER, format!("not a member of room '#{room}' or room does not exist")))?;
        if info.member_bundles.len() != info.members.len() {
            return Err(Fail(
                EXIT_SERVER,
                format!("room '#{room}' missing signed member key bundles"),
            ));
        }
        for b in &info.member_bundles {
            self.note_peer_bundle(b, warn_cli)?;
        }
        Ok(info)
    }

    /// Ensures we have an outbound symmetric sender key for `#room`'s current `roster_hash`, rotating and distributing
    /// a fresh `RoomKeyDistribution` wrapped individually to each current member whenever membership changed (`950` §4).
    fn ensure_outbound_room_key(&mut self, info: &RoomInfo) -> Result<([u8; 8], [u8; 32], bool), Fail> {
        let r_hash = roster_hash(&info.room, &info.members).map_err(|e| Fail(EXIT_USAGE, e.to_string()))?;
        if let Some(existing) = self.room_ring.get_outbound(&info.room, &r_hash) {
            return Ok((existing.key_id, existing.room_key, false));
        }
        let mut key_id = [0u8; 8];
        let mut room_key = [0u8; 32];
        let mut ephem_seed = [0u8; 32];
        let mut cid_rnd = [0u8; 12];
        if !mind::random::fill(&mut key_id)
            || !mind::random::fill(&mut room_key)
            || !mind::random::fill(&mut ephem_seed)
            || !mind::random::fill(&mut cid_rnd)
        {
            return Err(Fail(EXIT_STATE, String::from("no hardware entropy for room sender key")));
        }
        let rk_client_id = format!("rk.{}", hex(&cid_rnd));
        let dist = seal_room_key(
            &self.secrets,
            &info.room,
            &info.member_bundles,
            &rk_client_id,
            &key_id,
            &room_key,
            &ephem_seed,
        )
        .map_err(|e| Fail(EXIT_STATE, format!("seal_room_key failed: {e}")))?;
        wipe_bytes(&mut ephem_seed);

        let req = SendMessageRequest {
            to: Target::Room(info.room.clone()),
            client_id: rk_client_id,
            envelope: CipherEnvelope::RoomKey(dist),
        };
        let (_, val) = self.authed_call(Method::Post, "/mmp/2/messages", req.encode().as_bytes(), &[200, 201])?;
        let _ = SendMessageResponse::decode_value(&val).map_err(|e| Fail(EXIT_SERVER, e.to_string()))?;

        self.room_ring.set_outbound(OutboundRoomKey {
            room: info.room.clone(),
            key_id,
            roster_hash: r_hash,
            room_key,
        });
        self.room_ring.put_inbound(InboundRoomKey {
            room: info.room.clone(),
            sender: self.cfg.account.clone(),
            key_id,
            room_key,
        });
        save_room_ring(&self.cfg.account, &self.room_ring)?;
        Ok((key_id, room_key, true))
    }

    fn send_encrypted_content(
        &mut self,
        to: &Target,
        client_id: String,
        deterministic_idem: bool,
        content: &MessageContent,
        warn_cli: bool,
    ) -> Result<SendMessageResponse, Fail> {
        let to_wire = to.to_wire();
        let inner_bytes = content.encode_inner().map_err(|e| Fail(EXIT_USAGE, e.to_string()))?;
        let envelope = match to {
            Target::Account(peer) => {
                let (peer_bundle, _) = self.fetch_peer_bundle(peer, warn_cli)?;
                let (mut ephem_seed, mut content_key, nonce) = if deterministic_idem {
                    derive_idempotent_material(&self.secrets, &to_wire, &client_id, &inner_bytes)
                } else {
                    let mut es = [0u8; 32];
                    let mut ck = [0u8; 32];
                    let mut nn = [0u8; 12];
                    if !mind::random::fill(&mut es) || !mind::random::fill(&mut ck) || !mind::random::fill(&mut nn) {
                        return Err(Fail(EXIT_STATE, String::from("no hardware entropy for E2EE message")));
                    }
                    (es, ck, nn)
                };
                let dm_res = seal_direct_content(
                    &self.secrets,
                    &peer_bundle,
                    &client_id,
                    content,
                    &ephem_seed,
                    &content_key,
                    &nonce,
                );
                wipe_bytes(&mut ephem_seed);
                wipe_bytes(&mut content_key);
                CipherEnvelope::Direct(dm_res.map_err(|e| Fail(EXIT_CERT, e.to_string()))?)
            }
            Target::Room(room) => {
                let info = self.fetch_room_info(room, warn_cli)?;
                let (key_id, mut room_key, _) = self.ensure_outbound_room_key(&info)?;
                let nonce = if deterministic_idem {
                    let (mut es, mut ck, nn) =
                        derive_idempotent_material(&self.secrets, &to_wire, &client_id, &inner_bytes);
                    wipe_bytes(&mut es);
                    wipe_bytes(&mut ck);
                    nn
                } else {
                    let mut nn = [0u8; 12];
                    if !mind::random::fill(&mut nn) {
                        wipe_bytes(&mut room_key);
                        return Err(Fail(EXIT_STATE, String::from("no hardware entropy for room nonce")));
                    }
                    nn
                };
                let rm_res = seal_room_content(
                    room,
                    &self.cfg.account,
                    &client_id,
                    &key_id,
                    &room_key,
                    &nonce,
                    content,
                );
                wipe_bytes(&mut room_key);
                CipherEnvelope::RoomMsg(rm_res.map_err(|e| Fail(EXIT_CERT, e.to_string()))?)
            }
        };

        let req = SendMessageRequest {
            to: to.clone(),
            client_id,
            envelope,
        };
        let (_, val) = self.authed_call(Method::Post, "/mmp/2/messages", req.encode().as_bytes(), &[200, 201])?;
        SendMessageResponse::decode_value(&val).map_err(|e| Fail(EXIT_SERVER, e.to_string()))
    }

    fn send_encrypted(
        &mut self,
        to: &Target,
        client_id: String,
        deterministic_idem: bool,
        body_text: &str,
        warn_cli: bool,
    ) -> Result<SendMessageResponse, Fail> {
        self.send_encrypted_content(
            to,
            client_id,
            deterministic_idem,
            &MessageContent::Text(String::from(body_text)),
            warn_cli,
        )
    }

    fn send_file_attachment(
        &mut self,
        to: &Target,
        path: &str,
        caption_opt: Option<&str>,
        client_id_opt: Option<String>,
        warn_cli: bool,
    ) -> Result<(SendMessageResponse, FileAttachment, bool), Fail> {
        let file = mind::fs::File::open(path).map_err(|e| Fail(EXIT_STATE, format!("{path}: {e:?}")))?;
        let fsize = file.size();
        if fsize == 0 {
            return Err(Fail(EXIT_USAGE, String::from("file attachment must not be empty")));
        }
        if fsize > MAX_FILE_PLAIN_BYTES {
            return Err(Fail(
                EXIT_USAGE,
                format!(
                    "file is {} bytes, over the {MAX_FILE_PLAIN_BYTES}-byte (256 KiB) limit",
                    fsize
                ),
            ));
        }
        let mut plain = alloc::vec![0u8; fsize];
        let n = file.read_at(0, &mut plain).map_err(|e| Fail(EXIT_STATE, format!("{path}: {e:?}")))?;
        plain.truncate(n);
        if plain.is_empty() {
            return Err(Fail(EXIT_USAGE, String::from("file attachment must not be empty")));
        }
        let caption = match caption_opt {
            Some(c) if !c.trim().is_empty() => {
                let norm = cli::normalize_input_text(c);
                mmp::validate_text(&norm).map_err(|e| Fail(EXIT_USAGE, e.to_string()))?;
                norm
            }
            _ => String::new(),
        };
        let (client_id, deterministic_idem) = match client_id_opt {
            Some(id) => {
                mmp::validate_client_id(&id).map_err(|e| Fail(EXIT_USAGE, e.to_string()))?;
                (id, true)
            }
            None => {
                let mut rnd = [0u8; 16];
                if !mind::random::fill(&mut rnd) {
                    return Err(Fail(EXIT_STATE, String::from("no random bytes for client_id")));
                }
                (hex(&rnd), false)
            }
        };

        let filename = sanitize_filename(path);
        let mime_type = String::from(guess_mime_type(&filename));
        let to_wire = to.to_wire();
        let (mut file_key, file_nonce) = if deterministic_idem {
            let (mut es, ck, nn) = derive_idempotent_material(&self.secrets, &to_wire, &client_id, &plain);
            wipe_bytes(&mut es);
            (ck, nn)
        } else {
            let mut fk = [0u8; 32];
            let mut fn_bytes = [0u8; 12];
            if !mind::random::fill(&mut fk) || !mind::random::fill(&mut fn_bytes) {
                return Err(Fail(EXIT_STATE, String::from("no hardware entropy for E2EE file key")));
            }
            (fk, fn_bytes)
        };

        let (ciphertext, blob_sha256) = seal_blob(&self.cfg.account, to, &plain, &file_key, &file_nonce)
            .map_err(|e| Fail(EXIT_USAGE, e.to_string()))?;
        wipe_bytes(&mut plain);

        let _ = self.ensure_conn()?;
        let put_resp = self.put_blob(&blob_sha256, &ciphertext)?;
        let desc = FileAttachment {
            filename,
            mime_type,
            plain_size: n,
            blob_sha256,
            file_key,
            file_nonce,
            caption,
        };
        wipe_bytes(&mut file_key);
        let msg_resp = self.send_encrypted_content(
            to,
            client_id,
            deterministic_idem,
            &MessageContent::File(desc.clone()),
            warn_cli,
        )?;
        Ok((msg_resp, desc, put_resp.duplicate))
    }

    fn fetch_and_decrypt_attachment(
        &mut self,
        peer: &Target,
        seq: u64,
        warn_cli: bool,
    ) -> Result<(FileAttachment, Vec<u8>), Fail> {
        let before = seq.saturating_add(1);
        let query = format!(
            "/mmp/2/history?peer={}&before={before}&limit=5",
            cli::percent_encode_query(&peer.to_wire())
        );
        let (_, val) = self.authed_call(Method::Get, &query, b"", &[200])?;
        let hist = HistoryResponse::decode_value(&val).map_err(|e| Fail(EXIT_SERVER, e.to_string()))?;
        let stored = hist
            .messages
            .iter()
            .find(|m| m.seq == seq)
            .ok_or_else(|| Fail(EXIT_SERVER, format!("message #{seq} not found in {}", peer.to_wire())))?;
        let content = self
            .decrypt_stored_content(stored, warn_cli)?
            .ok_or_else(|| Fail(EXIT_USAGE, format!("message #{seq} is a room-key rotation, not a file")))?;
        let MessageContent::File(mut fa) = content else {
            return Err(Fail(
                EXIT_USAGE,
                format!("message #{seq} in {} has no file attachment", peer.to_wire()),
            ));
        };
        let ct = self.get_blob(&fa.blob_sha256)?;
        if ct.len() != fa.plain_size + AEAD_TAG_LEN {
            wipe_bytes(&mut fa.file_key);
            return Err(Fail(
                EXIT_CERT,
                format!(
                    "encrypted blob size {} does not match E2EE descriptor ({})",
                    ct.len(),
                    fa.plain_size + AEAD_TAG_LEN
                ),
            ));
        }
        let plain = open_blob(&stored.from, &stored.conversation, &fa, &ct).map_err(|e| {
            Fail(
                EXIT_CERT,
                format!("E2EE file verification/decryption refused for #{seq}: {e}"),
            )
        })?;
        wipe_bytes(&mut fa.file_key);
        Ok((fa, plain))
    }

    fn sync_room_keys_from_history(&mut self, room: &str, warn_cli: bool) -> Result<(), Fail> {
        let query = format!(
            "/mmp/2/history?peer={}&limit=100",
            cli::percent_encode_query(&format!("#{room}"))
        );
        let (_, val) = self.authed_call(Method::Get, &query, b"", &[200])?;
        let hist = HistoryResponse::decode_value(&val).map_err(|e| Fail(EXIT_SERVER, e.to_string()))?;
        let mut dirty = false;
        for m in &hist.messages {
            if let CipherEnvelope::RoomKey(dist) = &m.envelope {
                let (sender_bundle, _) = self.fetch_peer_bundle(&m.from, warn_cli)?;
                if let Ok((kid, _rh, rkey)) = open_room_key(&self.secrets, &sender_bundle, room, &m.client_id, dist) {
                    if self.room_ring.put_inbound(InboundRoomKey {
                        room: String::from(room),
                        sender: m.from.clone(),
                        key_id: kid,
                        room_key: rkey,
                    }) {
                        dirty = true;
                    }
                }
            }
        }
        if dirty {
            save_room_ring(&self.cfg.account, &self.room_ring)?;
        }
        Ok(())
    }

    /// Authenticates and decrypts a `StoredMessage` into typed `MessageContent`. Returns `Ok(None)` for `RoomKey`
    /// distribution envelopes after unwrapping any room key addressed to us.
    fn decrypt_stored_content(&mut self, m: &StoredMessage, warn_cli: bool) -> Result<Option<MessageContent>, Fail> {
        match (&m.envelope, &m.to) {
            (CipherEnvelope::Direct(dm), Target::Account(rec_acc)) => {
                let (sender_bundle, _) = self.fetch_peer_bundle(&m.from, warn_cli)?;
                let content = open_direct_content(&self.secrets, &sender_bundle, rec_acc, &m.client_id, dm)
                    .map_err(|e| Fail(EXIT_CERT, format!("DM #{} from '{}' failed E2EE auth: {e}", m.seq, m.from)))?;
                Ok(Some(content))
            }
            (CipherEnvelope::RoomKey(dist), Target::Room(room)) => {
                let (sender_bundle, _) = self.fetch_peer_bundle(&m.from, warn_cli)?;
                if let Ok((kid, _rh, rkey)) = open_room_key(&self.secrets, &sender_bundle, room, &m.client_id, dist) {
                    if self.room_ring.put_inbound(InboundRoomKey {
                        room: room.clone(),
                        sender: m.from.clone(),
                        key_id: kid,
                        room_key: rkey,
                    }) {
                        save_room_ring(&self.cfg.account, &self.room_ring)?;
                    }
                }
                Ok(None)
            }
            (CipherEnvelope::RoomMsg(rm), Target::Room(room)) => {
                let _ = self.fetch_peer_bundle(&m.from, warn_cli)?;
                if self.room_ring.get_inbound(room, &m.from, &rm.key_id).is_none() {
                    let _ = self.sync_room_keys_from_history(room, warn_cli);
                }
                let Some(room_key) = self.room_ring.get_inbound(room, &m.from, &rm.key_id).copied() else {
                    return Err(Fail(
                        EXIT_CERT,
                        format!(
                            "no unwrapped room key {} for '#{room}' message #{} from '{}'",
                            hex(&rm.key_id),
                            m.seq,
                            m.from
                        ),
                    ));
                };
                let content = open_room_content(room, &m.from, &m.client_id, &room_key, rm)
                    .map_err(|e| Fail(EXIT_CERT, format!("room '#{room}' #{} failed E2EE auth: {e}", m.seq)))?;
                Ok(Some(content))
            }
            _ => Err(Fail(EXIT_SERVER, String::from("mismatched envelope kind and target"))),
        }
    }

    fn decrypt_stored(&mut self, m: &StoredMessage, warn_cli: bool) -> Result<Option<String>, Fail> {
        Ok(self.decrypt_stored_content(m, warn_cli)?.map(|c| match c {
            MessageContent::Text(t) => t,
            MessageContent::File(fa) => fa.summary_text(),
        }))
    }

    #[inline(never)]
    fn stream_events(
        &mut self,
        after: u64,
        timeout_s: Option<u64>,
        on_event: &mut dyn FnMut(&mut Self, EventItem) -> Result<bool, Fail>,
    ) -> Result<StreamEnd, Fail> {
        let deadline_ms = timeout_s.map(|s| now_ms() + (s as usize).saturating_mul(1000));
        let mut tok = match self.token {
            Some(t) => t,
            None => self.login()?,
        };

        for attempt in 0..2 {
            let addr = resolve_server(&self.cfg.host, self.cfg.address, self.cfg.port)?;
            let mut path = format!("/mmp/2/events?after={after}&mode=sse");
            if let Some(sec) = timeout_s {
                let wait_ms = sec.saturating_mul(1000).min(25_000);
                path.push_str(&format!("&wait_ms={wait_ms}"));
            }
            let url_text = format!("https://{}:{}{}", self.cfg.host, self.cfg.port, path);
            let url = Url::parse(&url_text).map_err(|_| Fail(EXIT_USAGE, String::from("invalid events URL")))?;
            let auth = format!("Bearer {}", hex(&tok));
            match self.read_open_sse(addr, &url, &auth, deadline_ms, on_event) {
                Err(Fail(EXIT_SERVER, msg)) if attempt == 0 && msg.contains("(401 ") => {
                    tok = self.login()?;
                    continue;
                }
                other => return other,
            }
        }
        unreachable!()
    }

    #[inline(never)]
    fn read_open_sse(
        &mut self,
        addr: u32,
        url: &Url,
        auth: &str,
        deadline_ms: Option<usize>,
        on_event: &mut dyn FnMut(&mut Self, EventItem) -> Result<bool, Fail>,
    ) -> Result<StreamEnd, Fail> {
        let session = open_tls_session(&self.cfg.host, addr, self.cfg.port, self.cfg.pin.as_ref())?;
        let mut stream_conn = Box::new(Connection::new(Link::stream(session, deadline_ms)));
        let headers = [("Accept", "text/event-stream"), ("Authorization", auth)];
        let mut sse_stream = sse::Stream::new(SSE_EVENT_MAX);
        let mut chunk = [0u8; 1024];
        let mut pending_events: Vec<sse::Event> = Vec::new();

        let (interrupted, timed_out, stopped) = {
            let mut resp = stream_conn
                .request(Method::Get, url, &headers, None, &mut self.parser.session, true)
                .map_err(|e| Fail(EXIT_NET, format!("SSE request: {e:?}")))?;
            if resp.status != 200 {
                let mut err_bytes = Vec::new();
                while let Ok(n) = resp.read(&mut chunk) {
                    if n == 0 || err_bytes.len() + n > PARSED_MAX {
                        break;
                    }
                    err_bytes.extend_from_slice(&chunk[..n]);
                }
                let val = self.parser.parse_json(&err_bytes).unwrap_or(Value::Null);
                return Err(server_refusal(resp.status, &val));
            }
            let mut stop_now = false;
            loop {
                let n = match resp.read(&mut chunk) {
                    Ok(0) => break,
                    Ok(n) => n,
                    Err(e) => return Err(Fail(EXIT_NET, format!("SSE read: {e:?}"))),
                };
                sse_stream
                    .feed(&chunk[..n], &mut |ev| {
                        pending_events.push(ev);
                        true
                    })
                    .map_err(|_| Fail(EXIT_NET, String::from("SSE event exceeded size limit")))?;

                for raw_ev in pending_events.drain(..) {
                    let val = self.parser.parse_json(raw_ev.data.as_bytes())?;
                    let item = decode_sse_value(&raw_ev.kind, &raw_ev.id, &val)
                        .map_err(|e| Fail(EXIT_SERVER, e.to_string()))?;
                    if !on_event(self, item)? {
                        stop_now = true;
                        break;
                    }
                }
                if stop_now {
                    break;
                }
            }
            drop(resp);
            let link = stream_conn.transport();
            (link.interrupted, link.timed_out, stop_now)
        };

        if stopped {
            Ok(StreamEnd::Completed)
        } else if interrupted {
            Ok(StreamEnd::Interrupted)
        } else if timed_out || deadline_ms.is_some_and(|d| now_ms() >= d) {
            Ok(StreamEnd::TimedOut)
        } else {
            Ok(StreamEnd::Closed)
        }
    }
}

enum StreamEnd {
    Completed,
    Interrupted,
    TimedOut,
    Closed,
}

fn server_refusal(status: u16, v: &Value) -> Fail {
    if let Ok(err) = ErrorResponse::decode_value(v) {
        let mut msg = format!("refused ({status} {}): {}", err.error, cli::sanitize_display(&err.detail));
        if let Some(sec) = err.retry_after_s {
            msg.push_str(&format!(" (retry after {sec} s)"));
        }
        return Fail(EXIT_SERVER, msg);
    }
    Fail(EXIT_SERVER, format!("server refused request with HTTP {status}"))
}

fn read_invite_file(path: &str) -> Result<String, Fail> {
    let file = mind::fs::File::open(path).map_err(|e| Fail(EXIT_STATE, format!("{path}: {e:?}")))?;
    if file.size() == 0 || file.size() > 1024 {
        return Err(Fail(
            EXIT_USAGE,
            format!("{path}: invite file must be 1..=1024 bytes"),
        ));
    }
    let mut buf = alloc::vec![0u8; file.size()];
    let n = file.read_at(0, &mut buf).map_err(|e| Fail(EXIT_STATE, format!("{path}: {e:?}")))?;
    let text = core::str::from_utf8(&buf[..n])
        .map_err(|_| Fail(EXIT_USAGE, format!("{path}: invite file is not UTF-8")))?
        .trim();
    mmp::validate_invite_token(text).map_err(|e| Fail(EXIT_USAGE, format!("{path}: {e}")))?;
    Ok(String::from(text))
}

fn read_message_stdin() -> Result<String, Fail> {
    if mind::io::has_input() {
        let mut raw = Vec::new();
        mind::io::read_to_end(&mut raw).map_err(|e| Fail(EXIT_STATE, format!("stdin: {e:?}")))?;
        let text = core::str::from_utf8(&raw).map_err(|_| Fail(EXIT_USAGE, String::from("input is not valid UTF-8")))?;
        return Ok(cli::normalize_input_text(text));
    }
    let mut line = String::new();
    loop {
        let Some(key) = mind::input::wait_key(60_000) else {
            return Err(Fail(EXIT_TIMEOUT, String::from("timed out waiting for console text")));
        };
        if mind::input::is_escape(key) {
            return Err(Fail(EXIT_USAGE, String::from("cancelled at console")));
        }
        match key.code() {
            mind::keys::Code::Enter => {
                mind::println!("");
                return Ok(line);
            }
            mind::keys::Code::Backspace => {
                if line.pop().is_some() {
                    mind::print!("\u{8} \u{8}");
                }
            }
            _ => {
                if let Some(ch) = key.char() {
                    if (ch as u32) >= 0x20 || ch == '\t' {
                        line.push(ch);
                        mind::print!("{ch}");
                    }
                }
            }
        }
    }
}

fn do_register(
    server: ServerEndpoint,
    account: String,
    invite_file: String,
    pin: Option<[u8; 32]>,
) -> Result<(), Fail> {
    mmp::validate_account_name(&account).map_err(|e| Fail(EXIT_USAGE, e.to_string()))?;
    ensure_own()?;
    let invite = read_invite_file(&invite_file)?;
    let secrets = load_or_create_secrets(&account)?;
    let peers = load_peer_trust(&account);
    let digest = peers_sha256(&peers);
    let checkpoint = AccountCheckpoint::open(&account, digest)?;
    let cfg = AccountConfig {
        account: account.clone(),
        host: server.host,
        address: server.address,
        port: server.port,
        pin,
    };
    let mut client = Client {
        cfg: cfg.clone(),
        secrets,
        token: None,
        conn: None,
        parser: IsolatedParser::new(),
        peers,
        bundle_cache: Vec::new(),
        room_ring: load_room_ring(&account),
        checkpoint,
        warned_peers: Vec::new(),
    };
    let req = RegisterRequest {
        bundle: client.secrets.public_bundle(),
        invite,
    };
    let (status, val) = client.raw_call(Method::Post, "/mmp/2/register", None, req.encode().as_bytes())?;
    if !matches!(status, 200 | 201) {
        return Err(server_refusal(status, &val));
    }
    let resp = RegisterResponse::decode_value(&val).map_err(|e| Fail(EXIT_SERVER, e.to_string()))?;
    if resp.bundle != client.secrets.public_bundle() {
        return Err(Fail(
            EXIT_CERT,
            String::from("server returned substituted public key bundle on registration!"),
        ));
    }
    save_account_config(&cfg)?;
    let _ = client.login()?;
    let init_digest = peers_sha256(&client.peers);
    let inbox = client.inbox();
    client.checkpoint.save_if_changed(inbox, &init_digest, true)?;
    mind::println!(
        "registered {} on {}:{} (ed25519 {} x25519 {})\nNOTE: {}",
        resp.bundle.account,
        cfg.host,
        cfg.port,
        &hex(&resp.bundle.public_key)[..16],
        &hex(&resp.bundle.x25519_public)[..16],
        E2EE_STATEMENT
    );
    Ok(())
}

fn read_text_file(path: &str) -> Result<String, Fail> {
    let file = mind::fs::File::open(path).map_err(|e| Fail(EXIT_STATE, format!("{path}: {e:?}")))?;
    if file.size() > TEXT_MAX {
        return Err(Fail(
            EXIT_USAGE,
            format!("message is {} bytes, over the {TEXT_MAX}-byte limit", file.size()),
        ));
    }
    let mut buf = alloc::vec![0u8; file.size()];
    let n = file.read_at(0, &mut buf).map_err(|e| Fail(EXIT_STATE, format!("{path}: {e:?}")))?;
    let text =
        core::str::from_utf8(&buf[..n]).map_err(|_| Fail(EXIT_USAGE, format!("{path}: file is not valid UTF-8")))?;
    Ok(cli::normalize_input_text(text))
}

fn do_send(
    account: &str,
    to_raw: &str,
    text_opt: Option<&str>,
    text_file: Option<&str>,
    client_id_opt: Option<String>,
) -> Result<(), Fail> {
    let to = Target::parse(to_raw).map_err(|e| Fail(EXIT_USAGE, e.to_string()))?;
    let body_text = match (text_opt, text_file) {
        (_, Some(path)) => read_text_file(path)?,
        (Some("-"), None) => read_message_stdin()?,
        (Some(t), None) => cli::normalize_input_text(t),
        (None, None) => return Err(Fail(EXIT_USAGE, String::from("missing message text"))),
    };
    if body_text.is_empty() {
        return Err(Fail(EXIT_USAGE, String::from("message text must not be empty")));
    }
    if body_text.len() > TEXT_MAX {
        return Err(Fail(
            EXIT_USAGE,
            format!("message is {} bytes, over the {TEXT_MAX}-byte limit", body_text.len()),
        ));
    }
    mmp::validate_text(&body_text).map_err(|e| Fail(EXIT_USAGE, e.to_string()))?;

    let (client_id, deterministic_idem) = match client_id_opt {
        Some(id) => {
            mmp::validate_client_id(&id).map_err(|e| Fail(EXIT_USAGE, e.to_string()))?;
            (id, true)
        }
        None => {
            let mut rnd = [0u8; 16];
            if !mind::random::fill(&mut rnd) {
                return Err(Fail(EXIT_STATE, String::from("no random bytes for client_id")));
            }
            (hex(&rnd), false)
        }
    };

    let mut client = Client::open(account)?;
    let _ = client.ensure_conn()?;
    let resp = client.send_encrypted(&to, client_id, deterministic_idem, &body_text, true)?;
    let dup = if resp.duplicate { " (duplicate stored once, MC-6.6)" } else { "" };
    mind::println!("sent #{} to {}{}", resp.seq, to.to_wire(), dup);
    Ok(())
}

fn do_send_file(
    account: &str,
    to_raw: &str,
    path: &str,
    caption: Option<&str>,
    client_id: Option<String>,
) -> Result<(), Fail> {
    let to = Target::parse(to_raw).map_err(|e| Fail(EXIT_USAGE, e.to_string()))?;
    let mut client = Client::open(account)?;
    let (resp, desc, blob_dup) = client.send_file_attachment(&to, path, caption, client_id, true)?;
    let dup = if resp.duplicate {
        " (duplicate stored once, MC-6.6)"
    } else if blob_dup {
        " (blob already stored, MC-6.6)"
    } else {
        ""
    };
    mind::println!(
        "sent file #{} to {} ({}, {}, E2EE sha256={}){}",
        resp.seq,
        to.to_wire(),
        desc.filename,
        format_byte_size(desc.plain_size),
        &hex(&desc.blob_sha256)[..16],
        dup
    );
    Ok(())
}

fn do_save_file(account: &str, peer_raw: &str, seq: u64, dest_raw: &str) -> Result<(), Fail> {
    let peer = Target::parse(peer_raw).map_err(|e| Fail(EXIT_USAGE, e.to_string()))?;
    let dest = cli::validate_save_dest(dest_raw).map_err(|e| Fail(EXIT_USAGE, e))?;
    let mut client = Client::open(account)?;
    let (fa, mut plain) = client.fetch_and_decrypt_attachment(&peer, seq, true)?;

    // Verified `blob_sha256` and `ChaCha20-Poly1305` AEAD tag in memory BEFORE opening `<dest>`!
    let final_dest = if let Some(own_rel) = dest.strip_prefix("own:") {
        let rel = if own_rel.is_empty() || own_rel.ends_with('/') {
            format!("downloads/{seq}_{}", fa.filename)
        } else {
            String::from(own_rel)
        };
        write_own_rel_file(&rel, &plain)?;
        format!("own:{rel}")
    } else if dest.starts_with("downloads/") {
        let rel = if dest == "downloads/" {
            format!("downloads/{seq}_{}", fa.filename)
        } else {
            dest
        };
        write_own_rel_file(&rel, &plain)?;
        format!("own:{rel}")
    } else {
        if mind::dev::cap_info(SLOT_FILE).0 != CAP_KIND_ENDPOINT {
            wipe_bytes(&mut plain);
            return Err(Fail(
                EXIT_STATE,
                String::from("no writable user-file capability granted (use own:downloads/<name> or run from shell)"),
            ));
        }
        let target_path = if dest == "ram:" {
            format!("ram:{}", fa.filename)
        } else if dest.ends_with('/') {
            format!("{dest}{}", fa.filename)
        } else {
            dest
        };
        mind::fs::use_endpoint(Endpoint(SLOT_FILE));
        let write_res = (|| -> Result<(), Fail> {
            let mut out = mind::fs::File::create(&target_path)
                .map_err(|e| Fail(EXIT_STATE, format!("{target_path}: {e:?}")))?;
            out.write_at(0, &plain)
                .map_err(|e| Fail(EXIT_STATE, format!("{target_path}: {e:?}")))?;
            out.flush()
                .map_err(|e| Fail(EXIT_STATE, format!("{target_path}: {e:?}")))
        })();
        mind::fs::use_endpoint(Endpoint(SLOT_VFS));
        write_res?;
        target_path
    };
    let len = plain.len();
    wipe_bytes(&mut plain);
    mind::println!("saved #{} ({}, {} bytes, E2EE verified) to {}", seq, fa.filename, len, final_dest);
    Ok(())
}

#[allow(clippy::too_many_arguments)]
fn do_read(
    account: &str,
    peer_raw: Option<String>,
    follow: bool,
    before: Option<u64>,
    limit: Option<usize>,
    max_events: Option<usize>,
    timeout_s: Option<u64>,
    no_mark: bool,
) -> Result<(), Fail> {
    let target_filter = match peer_raw.as_deref() {
        Some(p) => Some(Target::parse(p).map_err(|e| Fail(EXIT_USAGE, e.to_string()))?),
        None => None,
    };
    let mut client = Client::open(account)?;

    if !follow {
        if let Some(peer) = &target_filter {
            let mut query = format!("/mmp/2/history?peer={}", cli::percent_encode_query(&peer.to_wire()));
            if let Some(b) = before {
                query.push_str(&format!("&before={b}"));
            }
            if let Some(l) = limit {
                query.push_str(&format!("&limit={l}"));
            }
            let (_, val) = client.authed_call(Method::Get, &query, b"", &[200])?;
            let hist = HistoryResponse::decode_value(&val).map_err(|e| Fail(EXIT_SERVER, e.to_string()))?;
            if hist.messages.is_empty() {
                mind::println!("(no messages)");
                return Ok(());
            }
            let mut cached_lines = Vec::with_capacity(hist.messages.len());
            let mut max_other_seq = 0u64;
            let mut max_event = client.inbox();
            let mut printed_any = false;
            for m in &hist.messages {
                max_event = max_event.max(m.event_id);
                if m.from != account {
                    max_other_seq = max_other_seq.max(m.seq);
                }
                let Some(plain) = client.decrypt_stored(m, true)? else {
                    continue;
                };
                let others: Vec<(u64, u64)> = hist
                    .marks
                    .iter()
                    .filter(|wm| wm.account != m.from)
                    .map(|wm| (wm.delivered_seq, wm.read_seq))
                    .collect();
                let line = cli::format_message_line(m.seq, &m.from, &plain, &others);
                mind::println!("{line}");
                cached_lines.push(line);
                printed_any = true;
            }
            if !printed_any {
                mind::println!("(no messages)");
            }
            append_history_cache(account, &cached_lines);
            client.advance_inbox(max_event)?;

            if !no_mark && max_other_seq > 0 {
                let my_read = hist
                    .marks
                    .iter()
                    .find(|wm| wm.account == account)
                    .map_or(0, |wm| wm.read_seq);
                if max_other_seq > my_read {
                    let mk = MarkRequest {
                        peer: peer.clone(),
                        kind: MarkKind::Read,
                        up_to_seq: max_other_seq,
                    };
                    let _ = client.authed_call(Method::Post, "/mmp/2/marks", mk.encode().as_bytes(), &[200]);
                }
            }
            return Ok(());
        } else {
            let after = client.inbox();
            let path = format!("/mmp/2/events?after={after}&mode=poll&wait_ms=0");
            let (_, val) = client.authed_call(Method::Get, &path, b"", &[200])?;
            let batch = EventsBatch::decode_value(&val).map_err(|e| Fail(EXIT_SERVER, e.to_string()))?;
            if batch.events.is_empty() {
                mind::println!("(no new events)");
                return Ok(());
            }
            let mut cached = Vec::new();
            let mut to_mark: Vec<(Target, u64)> = Vec::new();
            for ev in &batch.events {
                match ev {
                    EventItem::Message(m) => {
                        if let Some(plain) = client.decrypt_stored(m, true)? {
                            let line = cli::format_message_line(m.seq, &m.from, &plain, &[]);
                            mind::println!("{} {line}", m.conversation);
                            cached.push(format!("{} {line}", m.conversation));
                        }
                        if !no_mark && m.from != account {
                            let peer = peer_target_from_message(account, m);
                            if let Some((_, seq)) = to_mark.iter_mut().find(|(p, _)| *p == peer) {
                                *seq = (*seq).max(m.seq);
                            } else {
                                to_mark.push((peer, m.seq));
                            }
                        }
                    }
                    EventItem::Mark(mk) => {
                        mind::println!(
                            "[mark] {} {} up to #{} in {}",
                            mk.by,
                            mk.kind.as_str(),
                            mk.up_to_seq,
                            mk.conversation
                        );
                    }
                }
            }
            append_history_cache(account, &cached);
            client.advance_inbox(batch.last_event_id)?;
            for (peer, seq) in to_mark {
                let mk = MarkRequest {
                    peer,
                    kind: MarkKind::Read,
                    up_to_seq: seq,
                };
                let _ = client.authed_call(Method::Post, "/mmp/2/marks", mk.encode().as_bytes(), &[200]);
            }
            return Ok(());
        }
    }

    let filter_conv = match &target_filter {
        Some(t) => Some(conversation_id(account, t).map_err(|e| Fail(EXIT_USAGE, e.to_string()))?),
        None => None,
    };
    let after = client.inbox();
    let mut seen_count = 0usize;
    let _ = client.stream_events(after, timeout_s, &mut |cl, item| {
        let ev_id = item.event_id();
        cl.advance_inbox(ev_id)?;
        match item {
            EventItem::Message(m) => {
                if filter_conv.as_ref().is_none_or(|c| c == &m.conversation) {
                    let maybe_plain = cl.decrypt_stored(&m, true)?;
                    if !no_mark && m.from != account {
                        let peer = peer_target_from_message(account, &m);
                        let mk = MarkRequest {
                            peer,
                            kind: MarkKind::Read,
                            up_to_seq: m.seq,
                        };
                        let _ = cl.authed_call(Method::Post, "/mmp/2/marks", mk.encode().as_bytes(), &[200]);
                    }
                    if let Some(plain) = maybe_plain {
                        let line = cli::format_message_line(m.seq, &m.from, &plain, &[]);
                        mind::println!("{line}");
                        append_history_cache(account, &[line]);
                        seen_count += 1;
                    }
                }
            }
            EventItem::Mark(mk) => {
                if filter_conv.as_ref().is_none_or(|c| c == &mk.conversation) {
                    mind::println!("[mark] {} {} up to #{}", mk.by, mk.kind.as_str(), mk.up_to_seq);
                    seen_count += 1;
                }
            }
        }
        Ok(!max_events.is_some_and(|max| seen_count >= max))
    })?;
    Ok(())
}

fn peer_target_from_message(me: &str, m: &StoredMessage) -> Target {
    match &m.to {
        Target::Room(r) => Target::Room(r.clone()),
        Target::Account(a) => {
            if m.from != me {
                Target::Account(m.from.clone())
            } else {
                Target::Account(a.clone())
            }
        }
    }
}

fn do_wait(account: &str, peer_raw: Option<String>, timeout_s: Option<u64>) -> Result<(), Fail> {
    let mut client = Client::open(account)?;
    let filter_conv = match peer_raw.as_deref() {
        Some(p) => {
            let t = Target::parse(p).map_err(|e| Fail(EXIT_USAGE, e.to_string()))?;
            Some(conversation_id(account, &t).map_err(|e| Fail(EXIT_USAGE, e.to_string()))?)
        }
        None => None,
    };
    let after = client.inbox();
    let mut arrived: Option<(StoredMessage, String)> = None;

    let end = client.stream_events(after, timeout_s, &mut |cl, item| {
        cl.advance_inbox(item.event_id())?;
        if let EventItem::Message(m) = item {
            if m.from != account && filter_conv.as_ref().is_none_or(|c| c == &m.conversation) {
                if let Some(plain) = cl.decrypt_stored(&m, true)? {
                    arrived = Some((m, plain));
                    return Ok(false);
                }
            }
        }
        Ok(true)
    })?;

    if let Some((m, plain)) = arrived {
        let peer = peer_target_from_message(account, &m);
        let mk = MarkRequest {
            peer,
            kind: MarkKind::Delivered,
            up_to_seq: m.seq,
        };
        let _ = client.authed_call(Method::Post, "/mmp/2/marks", mk.encode().as_bytes(), &[200]);
        let line = cli::format_message_line(m.seq, &m.from, &plain, &[]);
        append_history_cache(account, &[line.clone()]);
        mind::println!("{line}");
        return Ok(());
    }

    match end {
        StreamEnd::TimedOut => Err(Fail(EXIT_TIMEOUT, String::from("timed out waiting for a message"))),
        StreamEnd::Interrupted => Err(Fail(EXIT_TIMEOUT, String::from("wait interrupted"))),
        _ => Err(Fail(EXIT_NET, String::from("event stream closed before a message arrived"))),
    }
}

fn do_safety(account: &str, peer: &str) -> Result<(), Fail> {
    mmp::validate_account_name(peer).map_err(|e| Fail(EXIT_USAGE, e.to_string()))?;
    let mut client = Client::open(account)?;
    let (peer_bundle, state) = client.fetch_peer_bundle(peer, false)?;
    let my_bundle = client.secrets.public_bundle();
    let sn = safety_number(&my_bundle, &peer_bundle).map_err(|e| Fail(EXIT_CERT, e.to_string()))?;
    mind::println!(
        "SAFETY {} <-> {}: {}\nSTATUS: {} (ed25519 {} x25519 {})",
        account,
        peer,
        sn,
        state.label(),
        &hex(&peer_bundle.public_key)[..16],
        &hex(&peer_bundle.x25519_public)[..16]
    );
    Ok(())
}

fn do_verify(account: &str, peer: &str, raw_number: &str) -> Result<(), Fail> {
    mmp::validate_account_name(peer).map_err(|e| Fail(EXIT_USAGE, e.to_string()))?;
    let want = normalize_safety_number(raw_number).ok_or_else(|| {
        Fail(
            EXIT_USAGE,
            String::from("safety number must contain exactly 60 decimal digits (12 groups of 5)"),
        )
    })?;
    let mut client = Client::open(account)?;
    let (peer_bundle, _) = client.fetch_peer_bundle(peer, false)?;
    let actual =
        safety_number(&client.secrets.public_bundle(), &peer_bundle).map_err(|e| Fail(EXIT_CERT, e.to_string()))?;
    if want != actual {
        return Err(Fail(
            EXIT_CERT,
            format!("safety number MISMATCH for '{peer}': expected {actual}, got {want}"),
        ));
    }
    let _ = cli::mark_peer_verified(&mut client.peers, peer);
    client.commit_peer_trust(true)?;
    mind::println!("VERIFIED {} <-> {}: {}", account, peer, actual);
    Ok(())
}

fn do_checkpoint(account: &str, hold_ms: Option<u64>) -> Result<(), Fail> {
    let peers = load_peer_trust(account);
    let digest = peers_sha256(&peers);
    let mut ckp = AccountCheckpoint::open(account, digest)?;
    if let Some(ms) = hold_ms {
        // Ensure at least epoch 1 exists before holding so concurrent instances observe a real committed generation.
        if let AccountCheckpoint::Blockstore { from_epoch: 0, .. } = &ckp {
            let inbox = ckp.inbox();
            ckp.save_if_changed(inbox, &digest, true)?;
        }
        let held_ep = match &ckp {
            AccountCheckpoint::Blockstore { from_epoch, .. } => *from_epoch,
            AccountCheckpoint::OwnFallback { .. } => 0,
        };
        mind::println!("HOLDING EPOCH {held_ep}");
        mind::time::sleep(ms as usize);
        let inbox = ckp.inbox();
        ckp.save_if_changed(inbox, &digest, true)?;
    }
    match &ckp {
        AccountCheckpoint::Blockstore {
            component,
            from_epoch,
            manifest,
            state_digest,
            ..
        } => {
            mind::println!(
                "CHECKPOINT {} MODE blockstore EPOCH {} SEQUENCE {} INBOX {} PEERS {}",
                component,
                from_epoch,
                manifest.sequence,
                manifest.inbox,
                &hex(state_digest)[..16]
            );
        }
        AccountCheckpoint::OwnFallback {
            account,
            inbox,
            state_digest,
        } => {
            mind::println!(
                "CHECKPOINT msg.{} MODE own-fallback EPOCH 0 SEQUENCE 0 INBOX {} PEERS {}",
                account,
                inbox,
                &hex(state_digest)[..16]
            );
        }
    }
    Ok(())
}

fn do_contacts(account: &str) -> Result<(), Fail> {
    let mut client = Client::open(account)?;
    let (_, val) = client.authed_call(Method::Get, "/mmp/2/contacts", b"", &[200])?;
    let resp = ContactsResponse::decode_value(&val).map_err(|e| Fail(EXIT_SERVER, e.to_string()))?;
    if resp.contacts.is_empty() {
        mind::println!("(no contacts)");
    }
    for c in &resp.contacts {
        let state = client.note_peer_bundle(&c.bundle, true)?;
        mind::println!(
            "{:<16} ed25519:{} x25519:{} [{}]",
            c.bundle.account,
            &hex(&c.bundle.public_key)[..16],
            &hex(&c.bundle.x25519_public)[..16],
            state.label()
        );
    }
    Ok(())
}

fn do_add_contact(account: &str, contact: &str) -> Result<(), Fail> {
    mmp::validate_account_name(contact).map_err(|e| Fail(EXIT_USAGE, e.to_string()))?;
    let mut client = Client::open(account)?;
    let req = ContactAddRequest {
        contact: String::from(contact),
    };
    let (_, val) = client.authed_call(Method::Post, "/mmp/2/contacts", req.encode().as_bytes(), &[200])?;
    let resp = ContactsResponse::decode_value(&val).map_err(|e| Fail(EXIT_SERVER, e.to_string()))?;
    for c in &resp.contacts {
        let _ = client.note_peer_bundle(&c.bundle, true)?;
    }
    mind::println!("added contact {contact}");
    Ok(())
}

fn do_rooms(account: &str) -> Result<(), Fail> {
    let mut client = Client::open(account)?;
    let (_, val) = client.authed_call(Method::Get, "/mmp/2/rooms", b"", &[200])?;
    let resp = RoomsResponse::decode_value(&val).map_err(|e| Fail(EXIT_SERVER, e.to_string()))?;
    if resp.rooms.is_empty() {
        mind::println!("(no rooms)");
    }
    for r in &resp.rooms {
        for b in &r.member_bundles {
            let _ = client.note_peer_bundle(b, true)?;
        }
        mind::println!(
            "#{:<15} ({} members: {})",
            r.room,
            r.members.len(),
            r.members.join(", ")
        );
    }
    Ok(())
}

fn do_room_create(account: &str, room: String, mut members: Vec<String>) -> Result<(), Fail> {
    mmp::validate_room_name(&room).map_err(|e| Fail(EXIT_USAGE, e.to_string()))?;
    if !members.iter().any(|m| m == account) {
        members.insert(0, String::from(account));
    }
    validate_members(&members).map_err(|e| Fail(EXIT_USAGE, e.to_string()))?;
    let mut client = Client::open(account)?;
    let req = RoomCreateRequest { room, members };
    let (status, val) = client.authed_call(Method::Post, "/mmp/2/rooms", req.encode().as_bytes(), &[200, 201])?;
    let info = RoomInfo::decode_value(&val).map_err(|e| Fail(EXIT_SERVER, e.to_string()))?;
    for b in &info.member_bundles {
        client.note_peer_bundle(b, true)?;
    }
    // Distribute or rotate our symmetric sender key for this room roster right away (`950` line 95).
    let (_, mut rk_bytes, rotated) = client.ensure_outbound_room_key(&info)?;
    wipe_bytes(&mut rk_bytes);
    let verb = if status == 201 { "created" } else { "updated" };
    let rot_note = if rotated { " [rotated E2EE room key]" } else { "" };
    mind::println!(
        "{} room #{} ({} members: {}){}",
        verb,
        info.room,
        info.members.len(),
        info.members.join(", "),
        rot_note
    );
    Ok(())
}

// ============================================================================
// Full-Screen `mind::tui` Mode (`950-COM-0009`, `950-COM-0014`)
// ============================================================================

fn tui_push_target(known: &mut Vec<String>, target_wire: &str) {
    if !target_wire.is_empty() && !known.iter().any(|k| k == target_wire) {
        known.push(String::from(target_wire));
    }
}

fn tui_unread_get(unread: &[(String, usize)], target: &str) -> usize {
    unread
        .iter()
        .find(|(t, _)| t == target)
        .map_or(0, |(_, n)| *n)
}

fn tui_unread_add(unread: &mut Vec<(String, usize)>, target: &str, delta: usize) {
    if let Some((_, n)) = unread.iter_mut().find(|(t, _)| t == target) {
        *n = n.saturating_add(delta);
    } else if delta > 0 {
        unread.push((String::from(target), delta));
    }
}

fn tui_unread_clear(unread: &mut Vec<(String, usize)>, target: &str) {
    unread.retain(|(t, _)| t != target);
}

fn tui_build_entries(known: &[String], unread: &[(String, usize)]) -> Vec<ui::ConvEntry> {
    known
        .iter()
        .map(|t| ui::ConvEntry {
            target: t.clone(),
            label: None,
            unread: tui_unread_get(unread, t),
        })
        .collect()
}

fn tui_refresh_badge(client: &Client, rooms: &[RoomInfo], active_target: Option<&str>) -> String {
    let room_members = active_target
        .and_then(|t| t.strip_prefix('#'))
        .and_then(|rname| rooms.iter().find(|r| r.room == rname))
        .map(|r| r.members.as_slice());
    cli::format_e2ee_badge(&client.peers, &client.cfg.account, active_target, room_members)
}

fn tui_peer_safety_number(client: &Client, active_target: Option<&str>) -> Option<String> {
    let peer = active_target.filter(|t| !t.is_empty() && !t.starts_with('#'))?;
    let entry = client.peers.iter().find(|e| e.account == peer)?;
    let peer_bundle = PublicBundle {
        account: entry.account.clone(),
        public_key: entry.public_key,
        x25519_public: entry.x25519_public,
        x25519_sig: entry.x25519_sig,
    };
    safety_number(&client.secrets.public_bundle(), &peer_bundle).ok()
}

fn tui_sync_directory(
    client: &mut Client,
    known: &mut Vec<String>,
    cached_rooms: &mut Vec<RoomInfo>,
) -> Result<(), Fail> {
    let (_, c_val) = client.authed_call(Method::Get, "/mmp/2/contacts", b"", &[200])?;
    let contacts = ContactsResponse::decode_value(&c_val).map_err(|e| Fail(EXIT_SERVER, e.to_string()))?;
    for c in &contacts.contacts {
        let _ = client.note_peer_bundle(&c.bundle, false)?;
        tui_push_target(known, &c.bundle.account);
    }
    let (_, r_val) = client.authed_call(Method::Get, "/mmp/2/rooms", b"", &[200])?;
    let rooms = RoomsResponse::decode_value(&r_val).map_err(|e| Fail(EXIT_SERVER, e.to_string()))?;
    cached_rooms.clear();
    for r in rooms.rooms {
        for b in &r.member_bundles {
            let _ = client.note_peer_bundle(b, false)?;
        }
        tui_push_target(known, &format!("#{}", r.room));
        cached_rooms.push(r);
    }
    Ok(())
}

fn tui_poll_events(
    client: &mut Client,
    account: &str,
    known: &mut Vec<String>,
    unread: &mut Vec<(String, usize)>,
    active_target: Option<&str>,
) -> Result<(bool, usize), Fail> {
    let after = client.inbox();
    let path = format!("/mmp/2/events?after={after}&mode=poll&wait_ms=0");
    let (_, val) = client.authed_call(Method::Get, &path, b"", &[200])?;
    let batch = EventsBatch::decode_value(&val).map_err(|e| Fail(EXIT_SERVER, e.to_string()))?;
    if batch.events.is_empty() {
        return Ok((false, 0));
    }
    let active_conv = active_target
        .and_then(|w| Target::parse(w).ok())
        .and_then(|t| conversation_id(account, &t).ok());
    let mut active_dirty = false;
    let mut to_deliver: Vec<(Target, u64)> = Vec::new();
    for ev in &batch.events {
        match ev {
            EventItem::Message(m) => {
                let is_user_msg = client.decrypt_stored(m, false)?.is_some();
                let peer = peer_target_from_message(account, m);
                let peer_wire = peer.to_wire();
                tui_push_target(known, &peer_wire);
                if active_conv.as_deref() == Some(m.conversation.as_str()) {
                    if is_user_msg {
                        active_dirty = true;
                    }
                } else if m.from != account {
                    if is_user_msg {
                        tui_unread_add(unread, &peer_wire, 1);
                    }
                    if let Some((_, seq)) = to_deliver.iter_mut().find(|(p, _)| *p == peer) {
                        *seq = (*seq).max(m.seq);
                    } else {
                        to_deliver.push((peer, m.seq));
                    }
                }
            }
            EventItem::Mark(mk) => {
                if active_conv.as_deref() == Some(mk.conversation.as_str()) {
                    active_dirty = true;
                }
            }
        }
    }
    client.advance_inbox(batch.last_event_id)?;
    for (peer, seq) in to_deliver {
        let mk = MarkRequest {
            peer,
            kind: MarkKind::Delivered,
            up_to_seq: seq,
        };
        let _ = client.authed_call(Method::Post, "/mmp/2/marks", mk.encode().as_bytes(), &[200]);
    }
    Ok((active_dirty, batch.events.len()))
}

fn tui_load_conversation(
    client: &mut Client,
    account: &str,
    target_wire: &str,
    unread: &mut Vec<(String, usize)>,
) -> Result<Vec<ui::ChatMessage>, Fail> {
    let peer = Target::parse(target_wire).map_err(|e| Fail(EXIT_USAGE, e.to_string()))?;
    if let Target::Account(ref peer_acc) = peer {
        let _ = client.fetch_peer_bundle(peer_acc, false);
    }
    let query = format!(
        "/mmp/2/history?peer={}&limit=100",
        cli::percent_encode_query(&peer.to_wire())
    );
    let (_, val) = client.authed_call(Method::Get, &query, b"", &[200])?;
    let hist = HistoryResponse::decode_value(&val).map_err(|e| Fail(EXIT_SERVER, e.to_string()))?;

    let mut max_other_seq = 0u64;
    let mut max_event = client.inbox();
    let mut rows = Vec::with_capacity(hist.messages.len());
    for m in &hist.messages {
        max_event = max_event.max(m.event_id);
        if m.from != account {
            max_other_seq = max_other_seq.max(m.seq);
        }
        let Some(content) = client.decrypt_stored_content(m, false)? else {
            continue;
        };
        let others: Vec<(u64, u64)> = hist
            .marks
            .iter()
            .filter(|wm| wm.account != m.from)
            .map(|wm| (wm.delivered_seq, wm.read_seq))
            .collect();
        let mark = if others.is_empty() {
            ui::DeliveryMark::None
        } else if others.iter().all(|&(_, r)| r >= m.seq) {
            ui::DeliveryMark::Read
        } else if others.iter().all(|&(d, _)| d >= m.seq) {
            ui::DeliveryMark::Delivered
        } else {
            ui::DeliveryMark::None
        };
        let chat_row = match content {
            MessageContent::Text(plain) => ui::ChatMessage::simple(
                m.seq,
                m.from.clone(),
                ui::format_utc_hm(m.timestamp_s),
                plain,
                mark,
            ),
            MessageContent::File(fa) => {
                let text = if fa.caption.is_empty() {
                    fa.summary_tag()
                } else {
                    format!("{} {}", fa.summary_tag(), fa.caption)
                };
                let mut msg_row = ui::ChatMessage::simple(
                    m.seq,
                    m.from.clone(),
                    ui::format_utc_hm(m.timestamp_s),
                    text,
                    mark,
                );
                msg_row.media.push(ui::ChatMedia {
                    file_id: m.seq.to_string(),
                    default_name: fa.filename,
                    tag: String::new(),
                });
                msg_row
            }
        };
        rows.push(chat_row);
    }
    client.advance_inbox(max_event)?;
    tui_unread_clear(unread, target_wire);

    if max_other_seq > 0 {
        let my_read = hist
            .marks
            .iter()
            .find(|wm| wm.account == account)
            .map_or(0, |wm| wm.read_seq);
        if max_other_seq > my_read {
            let mk = MarkRequest {
                peer,
                kind: MarkKind::Read,
                up_to_seq: max_other_seq,
            };
            let _ = client.authed_call(Method::Post, "/mmp/2/marks", mk.encode().as_bytes(), &[200]);
        }
    }
    Ok(rows)
}

fn do_tui(info: &'static BootInfo, account: &str) -> Result<(), Fail> {
    if !mind::windowed::requested() {
        let _ = mind::ipc::drop_cap(SLOT_WINDOW);
        return Err(Fail(
            EXIT_USAGE,
            String::from("msg (TUI) opens a window in wm: start wm, open the shell window (Ctrl+Alt+F5), and run msg there"),
        ));
    }
    let Some(mut term) = tui::Terminal::open(info, "msg") else {
        let _ = mind::ipc::drop_cap(SLOT_WINDOW);
        return Err(Fail(EXIT_STATE, String::from("window broker gave no window")));
    };
    if mind::windowed::surface().is_some_and(|s| s.state() == mind::window::STATE_HIDDEN) {
        mind::println!("msg: no window manager shows its window: start wm, then run msg in the shell's window there (Ctrl+Alt+F5)");
        mind::sys::call(SYSCALL_EXIT, 1, 0);
        unreachable!();
    }

    let mut client = Client::open(account)?;
    let label = format!("{}@{}:{}", client.cfg.account, client.cfg.host, client.cfg.port);
    let mut cached_rooms: Vec<RoomInfo> = Vec::new();
    let badge = tui_refresh_badge(&client, &cached_rooms, None);
    let mut screen = ui::ChatScreen::new(label, badge);

    let draw = |term: &mut tui::Terminal, screen: &mut ui::ChatScreen| {
        let cursor = {
            let mut grid = term.grid();
            screen.draw(&mut grid, &tui::DARK)
        };
        term.set_cursor(cursor);
        term.present();
    };

    screen.status = String::from("Connecting and syncing E2EE conversations…");
    draw(&mut term, &mut screen);

    let mut known_targets: Vec<String> = Vec::new();
    let mut unread: Vec<(String, usize)> = Vec::new();

    if let Err(Fail(_, why)) = tui_sync_directory(&mut client, &mut known_targets, &mut cached_rooms) {
        screen.status = why;
    }
    if let Err(Fail(_, why)) = tui_poll_events(&mut client, account, &mut known_targets, &mut unread, None) {
        screen.status = why;
    }
    screen.set_conversations(tui_build_entries(&known_targets, &unread), None);
    if let Some(active) = screen.active_target().map(String::from) {
        match tui_load_conversation(&mut client, account, &active, &mut unread) {
            Ok(msgs) => {
                screen.set_messages(msgs, true);
                screen.set_conversations(tui_build_entries(&known_targets, &unread), Some(&active));
                screen.security_badge = tui_refresh_badge(&client, &cached_rooms, Some(&active));
                screen.status = format!("Connected as {account} ({} chats)", screen.conversations.len());
            }
            Err(Fail(_, why)) => screen.status = why,
        }
    } else if screen.status.starts_with("Connecting") {
        screen.security_badge = tui_refresh_badge(&client, &cached_rooms, None);
        screen.status = format!("Connected as {account} (no chats yet — press 'o' to open peer or #room)");
    }
    draw(&mut term, &mut screen);

    let mut last_poll = now_ms();
    loop {
        if let Some(key) = mind::input::wait_key(250) {
            let action = screen.key(key);
            match action {
                ui::ChatAction::None => {}
                ui::ChatAction::Quit => return Ok(()),
                ui::ChatAction::SelectConversation(_) => {
                    if let Some(active) = screen.active_target().map(String::from) {
                        screen.status = format!("Loading {active}…");
                        draw(&mut term, &mut screen);
                        match tui_load_conversation(&mut client, account, &active, &mut unread) {
                            Ok(msgs) => {
                                screen.set_messages(msgs, true);
                                screen.set_conversations(tui_build_entries(&known_targets, &unread), Some(&active));
                                screen.security_badge = tui_refresh_badge(&client, &cached_rooms, Some(&active));
                                screen.status = if screen.security_badge.contains("KEY CHANGED") {
                                    format!("WARNING: key changed for {active}! Verify via msg safety / msg verify")
                                } else {
                                    format!("Viewing {active} ({} messages)", screen.messages.len())
                                };
                            }
                            Err(Fail(_, why)) => screen.status = why,
                        }
                    }
                }
                ui::ChatAction::OpenConversation(raw_target) => match Target::parse(&raw_target) {
                    Ok(t) => {
                        let wire = t.to_wire();
                        if let Target::Account(ref peer_acc) = t {
                            let req = ContactAddRequest {
                                contact: peer_acc.clone(),
                            };
                            let _ = client.authed_call(Method::Post, "/mmp/2/contacts", req.encode().as_bytes(), &[200]);
                        }
                        tui_push_target(&mut known_targets, &wire);
                        screen.set_conversations(tui_build_entries(&known_targets, &unread), Some(&wire));
                        match tui_load_conversation(&mut client, account, &wire, &mut unread) {
                            Ok(msgs) => {
                                screen.set_messages(msgs, true);
                                screen.set_conversations(tui_build_entries(&known_targets, &unread), Some(&wire));
                                screen.security_badge = tui_refresh_badge(&client, &cached_rooms, Some(&wire));
                                screen.focus = ui::ChatFocus::Compose;
                                screen.status = format!("Opened {wire}");
                            }
                            Err(Fail(_, why)) => screen.status = why,
                        }
                    }
                    Err(e) => {
                        screen.status = format!("Invalid target '{raw_target}': {e}");
                    }
                },
                ui::ChatAction::Send(body_text) => {
                    let Some(active) = screen.active_target().map(String::from) else {
                        screen.status = String::from("Open or select a conversation first ('o')");
                        draw(&mut term, &mut screen);
                        continue;
                    };
                    if let Err(e) = mmp::validate_text(&body_text) {
                        screen.status = format!("Invalid message: {e}");
                        draw(&mut term, &mut screen);
                        continue;
                    }
                    let Ok(to) = Target::parse(&active) else {
                        screen.status = format!("Invalid target '{active}'");
                        draw(&mut term, &mut screen);
                        continue;
                    };
                    let mut rnd = [0u8; 16];
                    if !mind::random::fill(&mut rnd) {
                        screen.status = String::from("No random bytes for client_id");
                        draw(&mut term, &mut screen);
                        continue;
                    }
                    screen.status = format!("Encrypting & sending to {active}…");
                    draw(&mut term, &mut screen);
                    match client.send_encrypted(&to, hex(&rnd), false, &body_text, false) {
                        Ok(resp) => {
                            if let Ok(msgs) = tui_load_conversation(&mut client, account, &active, &mut unread) {
                                screen.set_messages(msgs, true);
                            }
                            screen.security_badge = tui_refresh_badge(&client, &cached_rooms, Some(&active));
                            screen.status = format!("Sent #{} to {active}", resp.seq);
                        }
                        Err(Fail(_, why)) => screen.status = why,
                    }
                }
                ui::ChatAction::Refresh => {
                    screen.status = String::from("Refreshing…");
                    draw(&mut term, &mut screen);
                    let keep = screen.active_target().map(String::from);
                    let _ = tui_sync_directory(&mut client, &mut known_targets, &mut cached_rooms);
                    let _ = tui_poll_events(&mut client, account, &mut known_targets, &mut unread, keep.as_deref());
                    screen.set_conversations(tui_build_entries(&known_targets, &unread), keep.as_deref());
                    if let Some(active) = screen.active_target().map(String::from) {
                        if let Ok(msgs) = tui_load_conversation(&mut client, account, &active, &mut unread) {
                            screen.set_messages(msgs, false);
                            screen.set_conversations(tui_build_entries(&known_targets, &unread), Some(&active));
                        }
                        screen.security_badge = tui_refresh_badge(&client, &cached_rooms, Some(&active));
                    }
                    screen.status = String::from("Refreshed");
                }
                ui::ChatAction::SendDocument { path, caption } => {
                    let Some(active) = screen.active_target().map(String::from) else {
                        screen.status = String::from("Open or select a conversation first ('o')");
                        draw(&mut term, &mut screen);
                        continue;
                    };
                    let Ok(to) = Target::parse(&active) else {
                        screen.status = format!("Invalid target '{active}'");
                        draw(&mut term, &mut screen);
                        continue;
                    };
                    screen.status = format!("Encrypting & uploading {path} to {active}…");
                    draw(&mut term, &mut screen);
                    match client.send_file_attachment(&to, &path, caption.as_deref(), None, false) {
                        Ok((resp, desc, _)) => {
                            if let Ok(msgs) = tui_load_conversation(&mut client, account, &active, &mut unread) {
                                screen.set_messages(msgs, true);
                            }
                            screen.security_badge = tui_refresh_badge(&client, &cached_rooms, Some(&active));
                            screen.status = format!(
                                "Sent file #{} ({}, {}) to {active}",
                                resp.seq,
                                desc.filename,
                                format_byte_size(desc.plain_size)
                            );
                        }
                        Err(Fail(_, why)) => screen.status = why,
                    }
                }
                ui::ChatAction::DownloadFile { file_id, dest_path } => {
                    let Some(active) = screen.active_target().map(String::from) else {
                        screen.status = String::from("Select a conversation first");
                        draw(&mut term, &mut screen);
                        continue;
                    };
                    let Ok(peer) = Target::parse(&active) else {
                        screen.status = format!("Invalid target '{active}'");
                        draw(&mut term, &mut screen);
                        continue;
                    };
                    let Ok(seq) = file_id.strip_prefix("seq:").unwrap_or(&file_id).parse::<u64>() else {
                        screen.status = format!("Invalid attachment seq '{file_id}'");
                        draw(&mut term, &mut screen);
                        continue;
                    };
                    screen.status = format!("Downloading & verifying E2EE attachment #{seq}…");
                    draw(&mut term, &mut screen);
                    match client.fetch_and_decrypt_attachment(&peer, seq, false) {
                        Ok((fa, mut plain)) => {
                            let rel = if dest_path.starts_with("downloads/") {
                                dest_path
                            } else {
                                format!("downloads/{seq}_{}", fa.filename)
                            };
                            match write_own_rel_file(&rel, &plain) {
                                Ok(()) => {
                                    screen.status = format!(
                                        "Saved #{seq} to own:{rel} ({} bytes, E2EE verified)",
                                        plain.len()
                                    );
                                }
                                Err(Fail(_, why)) => screen.status = why,
                            }
                            wipe_bytes(&mut plain);
                        }
                        Err(Fail(_, why)) => screen.status = why,
                    }
                }
                ui::ChatAction::NextAccount | ui::ChatAction::ActivateButton { .. } => {}
            }
            last_poll = now_ms();
            draw(&mut term, &mut screen);
        } else {
            let mut need_draw = mind::windowed::resize_pending();
            if now_ms().saturating_sub(last_poll) >= 1500 {
                last_poll = now_ms();
                let keep = screen.active_target().map(String::from);
                if let Ok((active_dirty, count)) =
                    tui_poll_events(&mut client, account, &mut known_targets, &mut unread, keep.as_deref())
                {
                    if count > 0 {
                        screen.set_conversations(tui_build_entries(&known_targets, &unread), keep.as_deref());
                        if active_dirty {
                            if let Some(ref active) = keep {
                                let at_bottom = screen.scroll_from_bottom == 0;
                                if let Ok(msgs) = tui_load_conversation(&mut client, account, active, &mut unread) {
                                    screen.set_messages(msgs, at_bottom);
                                    screen.set_conversations(tui_build_entries(&known_targets, &unread), Some(active));
                                }
                                screen.security_badge = tui_refresh_badge(&client, &cached_rooms, Some(active));
                            }
                        }
                        need_draw = true;
                    }
                }
            }
            if need_draw {
                draw(&mut term, &mut screen);
            }
        }
    }
}

// ============================================================================
// Graphical Pixel-Window (`Kind::Pixels`) Mode in `wm` (`950-COM-0019`)
// ============================================================================

fn gui_present(
    screen: &mind::gfx::Screen,
    gui: &mut gui::MsgGui,
    frame: &mut Vec<u32>,
    prev: &mut Vec<u32>,
) {
    let (w, h) = (screen.width, screen.height);
    let total = w.saturating_mul(h);
    if frame.len() != total {
        frame.clear();
        frame.resize(total, gui::palette::BG_APP);
        prev.clear();
    }
    gui.render(frame, w, h);
    if prev.len() != total {
        prev.clear();
        prev.resize(total, u32::MAX);
    }
    for y in 0..h {
        let row_off = y * w;
        for x in 0..w {
            let idx = row_off + x;
            let px = frame[idx];
            if prev[idx] != px {
                prev[idx] = px;
                screen.pixel(x, y, px);
            }
        }
    }
    if let Some(surf) = mind::windowed::surface() {
        surf.set_wants_text(gui.wants_text());
    }
    mind::windowed::flush();
}

#[inline(never)]
fn gui_apply_action(
    action: ui::ChatAction,
    account: &str,
    client: &mut Client,
    gui: &mut gui::MsgGui,
    known_targets: &mut Vec<String>,
    unread: &mut Vec<(String, usize)>,
    cached_rooms: &mut Vec<RoomInfo>,
    screen: &mind::gfx::Screen,
    frame: &mut Vec<u32>,
    prev: &mut Vec<u32>,
) -> bool {
    match action {
        ui::ChatAction::None => false,
        ui::ChatAction::Quit => true,
        ui::ChatAction::SelectConversation(_) => {
            if let Some(active) = gui.active_target().map(String::from) {
                gui.status = format!("Loading {active}…");
                gui_present(screen, gui, frame, prev);
                match tui_load_conversation(client, account, &active, unread) {
                    Ok(msgs) => {
                        gui.set_messages(msgs, true);
                        gui.set_conversations(tui_build_entries(known_targets, unread), Some(&active));
                        let badge = tui_refresh_badge(client, cached_rooms, Some(&active));
                        let sn = tui_peer_safety_number(client, Some(&active));
                        gui.set_security(badge, sn);
                        gui.status = if gui.security_badge.contains("KEY CHANGED") {
                            format!("WARNING: key changed for {active}! Verify via msg safety / msg verify")
                        } else {
                            format!("Viewing {active} ({} messages)", gui.messages.len())
                        };
                    }
                    Err(Fail(_, why)) => gui.status = why,
                }
            }
            false
        }
        ui::ChatAction::OpenConversation(raw_target) => {
            match Target::parse(&raw_target) {
                Ok(t) => {
                    let wire = t.to_wire();
                    if let Target::Account(ref peer_acc) = t {
                        let req = ContactAddRequest {
                            contact: peer_acc.clone(),
                        };
                        let _ = client.authed_call(Method::Post, "/mmp/2/contacts", req.encode().as_bytes(), &[200]);
                    }
                    tui_push_target(known_targets, &wire);
                    gui.set_conversations(tui_build_entries(known_targets, unread), Some(&wire));
                    match tui_load_conversation(client, account, &wire, unread) {
                        Ok(msgs) => {
                            gui.set_messages(msgs, true);
                            gui.set_conversations(tui_build_entries(known_targets, unread), Some(&wire));
                            let badge = tui_refresh_badge(client, cached_rooms, Some(&wire));
                            let sn = tui_peer_safety_number(client, Some(&wire));
                            gui.set_security(badge, sn);
                            gui.focus = gui::GuiFocus::Compose;
                            gui.narrow_pane = gui::NarrowPane::Conversation;
                            gui.status = format!("Opened {wire}");
                        }
                        Err(Fail(_, why)) => gui.status = why,
                    }
                }
                Err(e) => {
                    gui.status = format!("Invalid target '{raw_target}': {e}");
                }
            }
            false
        }
        ui::ChatAction::Send(body_text) => {
            let Some(active) = gui.active_target().map(String::from) else {
                gui.status = String::from("Open or select a conversation first ('o' or '+')");
                return false;
            };
            if let Err(e) = mmp::validate_text(&body_text) {
                gui.status = format!("Invalid message: {e}");
                return false;
            }
            let Ok(to) = Target::parse(&active) else {
                gui.status = format!("Invalid target '{active}'");
                return false;
            };
            let mut rnd = [0u8; 16];
            if !mind::random::fill(&mut rnd) {
                gui.status = String::from("No random bytes for client_id");
                return false;
            }
            gui.status = format!("Encrypting & sending to {active}…");
            gui_present(screen, gui, frame, prev);
            match client.send_encrypted(&to, hex(&rnd), false, &body_text, false) {
                Ok(resp) => {
                    if let Ok(msgs) = tui_load_conversation(client, account, &active, unread) {
                        gui.set_messages(msgs, true);
                    }
                    let badge = tui_refresh_badge(client, cached_rooms, Some(&active));
                    let sn = tui_peer_safety_number(client, Some(&active));
                    gui.set_security(badge, sn);
                    gui.status = format!("Sent #{} to {active}", resp.seq);
                    mind::println!("[MSG-GUI] SENT SEQ={} TO {}", resp.seq, active);
                }
                Err(Fail(_, why)) => gui.status = why,
            }
            false
        }
        ui::ChatAction::Refresh => {
            gui.status = String::from("Refreshing…");
            gui_present(screen, gui, frame, prev);
            let keep = gui.active_target().map(String::from);
            let _ = tui_sync_directory(client, known_targets, cached_rooms);
            let _ = tui_poll_events(client, account, known_targets, unread, keep.as_deref());
            gui.set_conversations(tui_build_entries(known_targets, unread), keep.as_deref());
            if let Some(active) = gui.active_target().map(String::from) {
                if let Ok(msgs) = tui_load_conversation(client, account, &active, unread) {
                    gui.set_messages(msgs, false);
                    gui.set_conversations(tui_build_entries(known_targets, unread), Some(&active));
                }
                let badge = tui_refresh_badge(client, cached_rooms, Some(&active));
                let sn = tui_peer_safety_number(client, Some(&active));
                gui.set_security(badge, sn);
            }
            gui.status = String::from("Refreshed");
            false
        }
        ui::ChatAction::SendDocument { path, caption } => {
            let Some(active) = gui.active_target().map(String::from) else {
                gui.status = String::from("Open or select a conversation first ('o' or '+')");
                return false;
            };
            let Ok(to) = Target::parse(&active) else {
                gui.status = format!("Invalid target '{active}'");
                return false;
            };
            gui.status = format!("Encrypting & uploading {path} to {active}…");
            gui_present(screen, gui, frame, prev);
            match client.send_file_attachment(&to, &path, caption.as_deref(), None, false) {
                Ok((resp, desc, _)) => {
                    if let Ok(msgs) = tui_load_conversation(client, account, &active, unread) {
                        gui.set_messages(msgs, true);
                    }
                    let badge = tui_refresh_badge(client, cached_rooms, Some(&active));
                    let sn = tui_peer_safety_number(client, Some(&active));
                    gui.set_security(badge, sn);
                    gui.status = format!(
                        "Sent file #{} ({}, {}) to {active}",
                        resp.seq,
                        desc.filename,
                        format_byte_size(desc.plain_size)
                    );
                    mind::println!("[MSG-GUI] SENT FILE SEQ={} BYTES={} TO {}", resp.seq, desc.plain_size, active);
                }
                Err(Fail(_, why)) => gui.status = why,
            }
            false
        }
        ui::ChatAction::DownloadFile { file_id, dest_path } => {
            let Some(active) = gui.active_target().map(String::from) else {
                gui.status = String::from("Select a conversation first");
                return false;
            };
            let Ok(peer) = Target::parse(&active) else {
                gui.status = format!("Invalid target '{active}'");
                return false;
            };
            let Ok(seq) = file_id.strip_prefix("seq:").unwrap_or(&file_id).parse::<u64>() else {
                gui.status = format!("Invalid attachment seq '{file_id}'");
                return false;
            };
            gui.status = format!("Downloading & verifying E2EE attachment #{seq}…");
            gui_present(screen, gui, frame, prev);
            match client.fetch_and_decrypt_attachment(&peer, seq, false) {
                Ok((fa, mut plain)) => {
                    let rel = if dest_path.starts_with("downloads/") {
                        dest_path
                    } else {
                        format!("downloads/{seq}_{}", fa.filename)
                    };
                    match write_own_rel_file(&rel, &plain) {
                        Ok(()) => {
                            gui.status = format!(
                                "Saved #{seq} to own:{rel} ({} bytes, E2EE verified)",
                                plain.len()
                            );
                            mind::println!("[MSG-GUI] SAVED FILE SEQ={} BYTES={}", seq, plain.len());
                        }
                        Err(Fail(_, why)) => gui.status = why,
                    }
                    wipe_bytes(&mut plain);
                }
                Err(Fail(_, why)) => gui.status = why,
            }
            false
        }
        ui::ChatAction::NextAccount | ui::ChatAction::ActivateButton { .. } => false,
    }
}

#[inline(never)]
fn do_gui(info: &'static BootInfo, account: &str, size: Option<(usize, usize)>) -> Result<(), Fail> {
    if !mind::windowed::requested() {
        let _ = mind::ipc::drop_cap(SLOT_WINDOW);
        return Err(Fail(
            EXIT_USAGE,
            String::from(
                "msg (--gui) opens a pixel window in wm: start wm, open the shell window (Ctrl+Alt+F5), and run msg --gui there",
            ),
        ));
    }
    let (req_w, req_h) = size.unwrap_or(cli::GUI_DEFAULT_SIZE);
    let win_info = mind::windowed::pixels(info, req_w, req_h, "msg");
    if !mind::windowed::active()
        || mind::windowed::surface().is_some_and(|s| s.state() == mind::window::STATE_HIDDEN)
    {
        mind::println!(
            "msg: no window manager shows its window: start wm, then run msg --gui in the shell's window there (Ctrl+Alt+F5)"
        );
        mind::sys::call(SYSCALL_EXIT, 1, 0);
        unreachable!();
    }
    let Some(mut screen) = mind::gfx::Screen::new(win_info) else {
        return Err(Fail(EXIT_STATE, String::from("window broker gave no pixel surface")));
    };
    mind::input::pointer(true);
    mind::windowed::closes_itself();

    let mut client = Client::open(account)?;
    let label = format!("{}@{}:{}", client.cfg.account, client.cfg.host, client.cfg.port);
    let mut cached_rooms: Vec<RoomInfo> = Vec::new();
    let badge = tui_refresh_badge(&client, &cached_rooms, None);
    let mut gui = gui::MsgGui::new(client.cfg.account.clone(), label, badge);
    let mut frame: Vec<u32> = Vec::new();
    let mut prev: Vec<u32> = Vec::new();

    mind::println!(
        "[MSG-GUI] OPENED PIXEL WINDOW {}X{} ACCOUNT={}",
        screen.width,
        screen.height,
        account
    );
    gui.status = String::from("Connecting and syncing E2EE conversations…");
    gui_present(&screen, &mut gui, &mut frame, &mut prev);

    let mut known_targets: Vec<String> = Vec::new();
    let mut unread: Vec<(String, usize)> = Vec::new();

    if let Err(Fail(_, why)) = tui_sync_directory(&mut client, &mut known_targets, &mut cached_rooms) {
        gui.status = why;
    }
    if let Err(Fail(_, why)) = tui_poll_events(&mut client, account, &mut known_targets, &mut unread, None) {
        gui.status = why;
    }
    gui.set_conversations(tui_build_entries(&known_targets, &unread), None);
    if let Some(active) = gui.active_target().map(String::from) {
        match tui_load_conversation(&mut client, account, &active, &mut unread) {
            Ok(msgs) => {
                gui.set_messages(msgs, true);
                gui.set_conversations(tui_build_entries(&known_targets, &unread), Some(&active));
                let b = tui_refresh_badge(&client, &cached_rooms, Some(&active));
                let sn = tui_peer_safety_number(&client, Some(&active));
                gui.set_security(b, sn);
                gui.status = format!("Connected as {account} ({} chats)", gui.conversations.len());
            }
            Err(Fail(_, why)) => gui.status = why,
        }
    } else if gui.status.starts_with("Connecting") {
        let b = tui_refresh_badge(&client, &cached_rooms, None);
        gui.set_security(b, None);
        gui.status = format!("Connected as {account} (no chats yet — click + or press 'o')");
    }
    gui_present(&screen, &mut gui, &mut frame, &mut prev);

    let mut last_poll = now_ms();
    loop {
        if mind::windowed::closing() {
            mind::println!("[MSG-GUI] WINDOW CLOSED");
            return Ok(());
        }
        let mut need_draw = false;
        if let Some(resized) = mind::windowed::pixels_resized() {
            if let Some(new_screen) = mind::gfx::Screen::new(&resized) {
                screen = new_screen;
                prev.clear();
                need_draw = true;
                mind::println!("[MSG-GUI] RESIZED {}X{}", screen.width, screen.height);
            }
        }
        let mut had_input = false;
        while let Some(inp) = mind::input::read_input() {
            match inp {
                mind::input::Input::Key(kev) => {
                    if let Some(key) = keys::Key::from_event(kev.to_word()) {
                        had_input = true;
                        need_draw = true;
                        let act = gui.key(key);
                        if gui_apply_action(
                            act,
                            account,
                            &mut client,
                            &mut gui,
                            &mut known_targets,
                            &mut unread,
                            &mut cached_rooms,
                            &screen,
                            &mut frame,
                            &mut prev,
                        ) {
                            mind::println!("[MSG-GUI] ENDED");
                            return Ok(());
                        }
                    }
                }
                mind::input::Input::Pointer(p) => {
                    let (chg, act) = gui.pointer(p.buttons, p.x, p.y, p.wheel);
                    if chg || act != ui::ChatAction::None {
                        had_input = true;
                        need_draw = true;
                    }
                    if gui_apply_action(
                        act,
                        account,
                        &mut client,
                        &mut gui,
                        &mut known_targets,
                        &mut unread,
                        &mut cached_rooms,
                        &screen,
                        &mut frame,
                        &mut prev,
                    ) {
                        mind::println!("[MSG-GUI] ENDED");
                        return Ok(());
                    }
                }
            }
        }
        if had_input {
            last_poll = now_ms();
        } else if now_ms().saturating_sub(last_poll) >= 1500 {
            last_poll = now_ms();
            let keep = gui.active_target().map(String::from);
            if let Ok((active_dirty, count)) =
                tui_poll_events(&mut client, account, &mut known_targets, &mut unread, keep.as_deref())
            {
                if count > 0 {
                    gui.set_conversations(tui_build_entries(&known_targets, &unread), keep.as_deref());
                    if active_dirty {
                        if let Some(ref active) = keep {
                            let at_bottom = gui.scroll_from_bottom == 0;
                            if let Ok(msgs) = tui_load_conversation(&mut client, account, active, &mut unread) {
                                gui.set_messages(msgs, at_bottom);
                                gui.set_conversations(tui_build_entries(&known_targets, &unread), Some(active));
                            }
                            let b = tui_refresh_badge(&client, &cached_rooms, Some(active));
                            let sn = tui_peer_safety_number(&client, Some(active));
                            gui.set_security(b, sn);
                        }
                    }
                    need_draw = true;
                }
            }
        }
        if need_draw {
            gui_present(&screen, &mut gui, &mut frame, &mut prev);
        }
        mind::windowed::wait(100);
    }
}

fn execute(info: &'static BootInfo) -> Result<(), Fail> {
    let words = match cli::split(mind::process::args_str()) {
        Ok(w) => w,
        Err(e) => {
            let _ = mind::ipc::drop_cap(SLOT_WINDOW);
            return Err(Fail(EXIT_USAGE, String::from(e)));
        }
    };
    let (acc_override, cmd) = match cli::parse_args(&words) {
        Ok(parsed) => parsed,
        Err(e) => {
            let _ = mind::ipc::drop_cap(SLOT_WINDOW);
            return Err(Fail(EXIT_USAGE, e));
        }
    };
    if !matches!(cmd, Command::Tui | Command::Gui { .. }) {
        let _ = mind::ipc::drop_cap(SLOT_WINDOW);
    }
    if !matches!(cmd, Command::SaveFile { .. }) {
        let _ = mind::ipc::drop_cap(SLOT_FILE);
    }
    match cmd {
        Command::Help => {
            mind::println!("{USAGE}");
            Ok(())
        }
        Command::Tui => {
            let acc = match active_account(acc_override.as_deref()) {
                Ok(a) => a,
                Err(f) => {
                    let _ = mind::ipc::drop_cap(SLOT_WINDOW);
                    return Err(f);
                }
            };
            do_tui(info, &acc)
        }
        Command::Gui { size } => {
            let acc = match active_account(acc_override.as_deref()) {
                Ok(a) => a,
                Err(f) => {
                    let _ = mind::ipc::drop_cap(SLOT_WINDOW);
                    return Err(f);
                }
            };
            do_gui(info, &acc, size)
        }
        Command::Register {
            server,
            account,
            invite_file,
            pin,
        } => do_register(server, account, invite_file, pin),
        Command::Send {
            to,
            text,
            text_file,
            client_id,
        } => {
            let acc = active_account(acc_override.as_deref())?;
            do_send(&acc, &to, text.as_deref(), text_file.as_deref(), client_id)
        }
        Command::SendFile {
            to,
            path,
            caption,
            client_id,
        } => {
            let acc = active_account(acc_override.as_deref())?;
            do_send_file(&acc, &to, &path, caption.as_deref(), client_id)
        }
        Command::SaveFile { peer, seq, dest_path } => {
            let acc = active_account(acc_override.as_deref())?;
            do_save_file(&acc, &peer, seq, &dest_path)
        }
        Command::Read {
            peer,
            follow,
            before,
            limit,
            max_events,
            timeout_s,
            no_mark,
        } => {
            let acc = active_account(acc_override.as_deref())?;
            do_read(&acc, peer, follow, before, limit, max_events, timeout_s, no_mark)
        }
        Command::Safety { peer } => {
            let acc = active_account(acc_override.as_deref())?;
            do_safety(&acc, &peer)
        }
        Command::Verify { peer, safety_number } => {
            let acc = active_account(acc_override.as_deref())?;
            do_verify(&acc, &peer, &safety_number)
        }
        Command::Contacts => {
            let acc = active_account(acc_override.as_deref())?;
            do_contacts(&acc)
        }
        Command::Add { contact } => {
            let acc = active_account(acc_override.as_deref())?;
            do_add_contact(&acc, &contact)
        }
        Command::Rooms => {
            let acc = active_account(acc_override.as_deref())?;
            do_rooms(&acc)
        }
        Command::RoomCreate { room, members } => {
            let acc = active_account(acc_override.as_deref())?;
            do_room_create(&acc, room, members)
        }
        Command::Checkpoint { hold_ms } => {
            let acc = active_account(acc_override.as_deref())?;
            do_checkpoint(&acc, hold_ms)
        }
        Command::Wait { peer, timeout_s } => {
            let acc = active_account(acc_override.as_deref())?;
            do_wait(&acc, peer, timeout_s)
        }
    }
}

mind::entry!(main);
fn main(info: &'static BootInfo) {
    mind::about!("msg — MIND Core's micro-messenger client over mmp/2 E2EE and TLS 1.3 (950-COM-0003, 950-COM-0009, 950-COM-0014, 950-COM-0016, 950-COM-0019).\nNOTE: mmp/2 uses X25519 + ChaCha20-Poly1305 end-to-end encryption over TLS 1.3 (msgd stores only opaque ciphertext messages and E2EE file blobs <= 256 KiB / 262144 bytes; filenames, MIME types and file keys travel inside E2EE message ciphertexts; verify peer keys out-of-band via `msg safety` / `msg verify`; server sees routing metadata, MC-12.3). Superseded mmp/1 is refused by name (MC-12.4).\nUsage: msg [--account NAME] [--gui [--size WxH] | register | send | send-file | save-file | read [--follow] | safety | verify | contacts | add | rooms [create|update] | checkpoint | wait]\nExit statuses: 0 ok, 2 usage/bounds (>4096 B text or >262144 B / 256 KiB file), 3 local state/file/keystore/checkpoint fenced (MC-6.12), 4 network policy denied (MC-11.6), 5 certificate/pin/E2EE refused, 6 transport, 7 timeout, 8 server refusal.");
    let code = match execute(info) {
        Ok(()) => OK,
        Err(Fail(code, why)) => {
            mind::println!("msg: {why}");
            code
        }
    };
    mind::process::exit_with(code as u32);
}
