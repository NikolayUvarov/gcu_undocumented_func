//! Stage 2 Telegram User API client over binary MTProto 2.0 TCP (`253-COM-0015`;
//! `issues/253-telegram-and-whatsapp-text-client.md` §§2–3).
//!
//! Uses raw TCP flow grants (`SLOT_NETWORK`, `MC-11.6`), `mtproto` (`0xeeeeeeee` intermediate / `0xdddddddd`
//! padded-intermediate framing, 2048-bit DH handshake with all mandatory prime/generator/range checks, `AES-256-IGE` +
//! `SHA-256` KDF, `bad_server_salt` / `bad_msg_notification` automatic retransmission, 2FA SRP-6a cloud password, and
//! `FILE_MIGRATE_X` DC routing), per-account `keystore` secrets (`SLOT_SECRETS`, `MC-10.3`, `MC-11.9`), and isolated
//! per-account files under `accounts/<name>/` in `SLOT_OWN`.

use crate::cli::{
    self, AccountKind, DcEndpointRecord, KnownChat, PeerAccessRecord, ServerEndpoint, StoredMedia, StoredTgMsg,
    UserCommand, UserConfig, EXIT_CERT, EXIT_DENIED, EXIT_NET, EXIT_SERVER, EXIT_STATE, EXIT_TIMEOUT, EXIT_USAGE,
};
use crate::{
    ensure_own, load_chat_history, load_known_chats, now_ms, read_stdin_text, read_text_file, register_account_profile,
    resolve_active_account, resolve_host, save_chat_history, save_known_chats, unix_now_utc, wipe_bytes, wipe_string,
    Fail, CONNECT_MS, MAX_DOWNLOAD_BYTES, SECRETS, STACK,
};
use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec::Vec;
use mind::abi::{CAP_KIND_ENDPOINT, SLOT_FILE};
use mind::fs::File;
use mind::idl::{keystore, socket};
use mind::ipc::Endpoint;
use mind::telegram;
use mtproto::bignum::compute_srp_password_check;
use mtproto::handshake::{
    unwrap_unencrypted_message, wrap_unencrypted_message, AuthorizedKey, DhHandshake, RsaPublicKey,
};
use mtproto::session::{
    classify_rpc_error, format_qr_login_url, EncryptedSession, RpcMigration, SessionEvent,
};
use mtproto::tl_generated::*;
use mtproto::transport::{FrameDecoder, TransportEvent, TransportMode};

const MT_IDLE_MS: usize = 20_000;
const UPLOAD_PART_SIZE: usize = 32 * 1024;
const DOWNLOAD_PART_SIZE: i32 = 32 * 1024;
const SRP_ITERATIONS: u32 = 100_000;

fn mt_secret_name(account: &str) -> String {
    format!("mt.{account}")
}

fn mt_dc_secret_name(account: &str, dc_id: i32) -> String {
    let tag = format!("md{dc_id}.{account}");
    if tag.len() <= 32 {
        tag
    } else {
        String::from(&tag[..32])
    }
}

fn account_rel_path(account: &str, leaf: &str) -> String {
    format!("accounts/{account}/{leaf}")
}

pub fn load_user_config(account: &str) -> Result<UserConfig, Fail> {
    ensure_own()?;
    let path = account_rel_path(account, "user.conf");
    let mut buf = [0u8; 2048];
    let n = mind::fs::own::read(&path, &mut buf).map_err(|_| {
        Fail(
            EXIT_STATE,
            format!("MTProto user profile '{account}' is not configured: run 'tgtxt --account {account} user login ...'"),
        )
    })?;
    let text = core::str::from_utf8(&buf[..n]).map_err(|_| Fail(EXIT_STATE, format!("{path} is not UTF-8")))?;
    cli::decode_user_config(text).map_err(|e| Fail(EXIT_STATE, e))
}

pub fn save_user_config(cfg: &UserConfig) -> Result<(), Fail> {
    crate::ensure_account_dir(&cfg.account)?;
    let path = account_rel_path(&cfg.account, "user.conf");
    mind::fs::own::write(&path, cli::encode_user_config(cfg).as_bytes())
        .map_err(|e| Fail(EXIT_STATE, format!("{path}: {e:?}")))?;
    let disp = if cfg.username.is_empty() {
        format!("uid:{} (dc{} {}:{})", cfg.user_id, cfg.dc_id, cfg.host, cfg.port)
    } else {
        format!("@{} (dc{} {}:{})", cfg.username, cfg.dc_id, cfg.host, cfg.port)
    };
    register_account_profile(&cfg.account, AccountKind::User, &disp)
}

fn save_user_secret(account: &str, auth_key: &[u8; 256], api_hash: &str) -> Result<(), Fail> {
    let hb = api_hash.as_bytes();
    let mut blob = Vec::with_capacity(256 + hb.len());
    blob.extend_from_slice(auth_key);
    blob.extend_from_slice(hb);
    let slot = mt_secret_name(account);
    let res = keystore::secret_put(SECRETS, &slot, &blob);
    wipe_bytes(&mut blob);
    match res {
        Ok(Ok(())) => Ok(()),
        other => Err(Fail(
            EXIT_STATE,
            format!("keystore refused MTProto auth_key store ({:?})", other.map_err(|_| ())),
        )),
    }
}

fn load_user_secret(account: &str) -> Result<([u8; 256], String), Fail> {
    let slot = mt_secret_name(account);
    let mut raw = [0u8; 512];
    let n = match keystore::secret_get(SECRETS, &slot, &mut raw) {
        Ok(Ok(n)) if n >= 256 => n,
        Ok(Err(keystore::Error::Missing)) => {
            return Err(Fail(
                EXIT_STATE,
                format!("no MTProto auth_key for '{account}' in keystore: run 'tgtxt user login' first"),
            ))
        }
        other => {
            wipe_bytes(&mut raw);
            return Err(Fail(
                EXIT_STATE,
                format!("keystore refused MTProto auth_key read ({:?})", other.map_err(|_| ())),
            ));
        }
    };
    let mut key = [0u8; 256];
    key.copy_from_slice(&raw[..256]);
    let hash_str = core::str::from_utf8(&raw[256..n])
        .map(String::from)
        .unwrap_or_default();
    wipe_bytes(&mut raw);
    Ok((key, hash_str))
}

fn save_peer_access_list(account: &str, peers: &[PeerAccessRecord]) {
    let _ = crate::ensure_account_dir(account);
    let path = account_rel_path(account, "peers.tsv");
    let _ = mind::fs::own::write(&path, cli::encode_peer_access(peers).as_bytes());
}

fn load_peer_access_list(account: &str) -> Vec<PeerAccessRecord> {
    let path = account_rel_path(account, "peers.tsv");
    let mut buf = alloc::vec![0u8; 16_384];
    match mind::fs::own::read(&path, &mut buf) {
        Ok(n) => core::str::from_utf8(&buf[..n])
            .map(cli::decode_peer_access)
            .unwrap_or_default(),
        Err(_) => Vec::new(),
    }
}

fn save_dc_table(account: &str, dcs: &[DcEndpointRecord]) {
    let _ = crate::ensure_account_dir(account);
    let path = account_rel_path(account, "dcs.tsv");
    let _ = mind::fs::own::write(&path, cli::encode_dc_endpoints(dcs).as_bytes());
}

fn load_dc_table(account: &str) -> Vec<DcEndpointRecord> {
    let path = account_rel_path(account, "dcs.tsv");
    let mut buf = [0u8; 2048];
    match mind::fs::own::read(&path, &mut buf) {
        Ok(n) => core::str::from_utf8(&buf[..n])
            .map(cli::decode_dc_endpoints)
            .unwrap_or_default(),
        Err(_) => Vec::new(),
    }
}

fn save_rsa_key_cache(account: &str, raw_text: &str) {
    let _ = crate::ensure_account_dir(account);
    let path = account_rel_path(account, "rsa.pub");
    let _ = mind::fs::own::write(&path, raw_text.as_bytes());
}

fn load_rsa_key_cache(account: &str) -> Option<RsaPublicKey> {
    let path = account_rel_path(account, "rsa.pub");
    let mut buf = [0u8; 2048];
    let n = mind::fs::own::read(&path, &mut buf).ok()?;
    let text = core::str::from_utf8(&buf[..n]).ok()?;
    let (n_be, e) = cli::decode_rsa_public_key_file(text).ok()?;
    Some(RsaPublicKey { n_be, e })
}

// ============================================================================
// Raw TCP MTProto 2.0 Stream (`MC-11.6`)
// ============================================================================

struct MtTcpConn {
    sock: u32,
    mode: TransportMode,
    decoder: FrameDecoder,
}

impl MtTcpConn {
    fn connect(host: &str, address: Option<u32>, port: u16, padded: bool) -> Result<Self, Fail> {
        let ip = resolve_host(host, address, port)?;
        let sock = match socket::tcp_connect(STACK, ip, port, CONNECT_MS) {
            Ok(Ok(s)) => s,
            Ok(Err(socket::Error::Denied)) => {
                return Err(Fail(
                    EXIT_DENIED,
                    format!("{host}:{port}: refused by the network policy (no TCP flow grant for tgtxt, MC-11.6)"),
                ))
            }
            Ok(Err(socket::Error::Timeout)) => {
                return Err(Fail(EXIT_TIMEOUT, format!("{host}:{port}: TCP connect timed out")))
            }
            Ok(Err(e)) => return Err(Fail(EXIT_NET, format!("{host}:{port}: TCP connect failed ({e:?})"))),
            Err(e) => return Err(Fail(EXIT_NET, format!("{host}:{port}: socket IPC failed ({e:?})"))),
        };
        let mode = if padded {
            TransportMode::PaddedIntermediate
        } else {
            TransportMode::Intermediate
        };
        let mut conn = Self {
            sock,
            mode,
            decoder: FrameDecoder::new(mode),
        };
        conn.send_raw(&mode.init_header())?;
        Ok(conn)
    }

    fn send_raw(&mut self, bytes: &[u8]) -> Result<(), Fail> {
        let (mut sent, until) = (0usize, now_ms() + MT_IDLE_MS);
        while sent < bytes.len() {
            let end = bytes.len().min(sent + 4096);
            let n = match socket::tcp_send(STACK, self.sock, &bytes[sent..end]) {
                Ok(Ok(n)) => n as usize,
                Ok(Err(socket::Error::Again)) => 0,
                Ok(Err(e)) => return Err(Fail(EXIT_NET, format!("MTProto TCP send failed ({e:?})"))),
                Err(e) => return Err(Fail(EXIT_NET, format!("MTProto TCP send IPC failed ({e:?})"))),
            };
            if n == 0 {
                if now_ms() >= until {
                    return Err(Fail(EXIT_TIMEOUT, String::from("MTProto TCP send timed out")));
                }
                mind::time::sleep(5);
            }
            sent += n;
        }
        Ok(())
    }

    fn send_frame(&mut self, payload: &[u8]) -> Result<(), Fail> {
        let mut pad = [0u8; 16];
        let _ = mind::random::fill(&mut pad);
        let pad_len = (pad[0] as usize) % 16;
        let frame = self.mode.encode_frame(payload, &pad[..pad_len]);
        self.send_raw(&frame)
    }

    fn recv_packet(&mut self, idle_ms: usize) -> Result<Vec<u8>, Fail> {
        let until = now_ms() + idle_ms;
        let mut chunk = [0u8; 4096];
        loop {
            if let Some(ev) = self.feed_and_pop(&[])? {
                return Ok(ev);
            }
            match socket::tcp_receive(STACK, self.sock, 4096, &mut chunk) {
                Ok(Ok(n)) if n > 0 => {
                    if let Some(ev) = self.feed_and_pop(&chunk[..n])? {
                        return Ok(ev);
                    }
                }
                Ok(Ok(_)) | Ok(Err(socket::Error::Again)) => {}
                Ok(Err(socket::Error::Closed)) => {
                    return Err(Fail(EXIT_NET, String::from("MTProto server closed TCP connection")))
                }
                Ok(Err(e)) => return Err(Fail(EXIT_NET, format!("MTProto TCP receive failed ({e:?})"))),
                Err(e) => return Err(Fail(EXIT_NET, format!("MTProto TCP receive IPC failed ({e:?})"))),
            }
            if now_ms() >= until {
                return Err(Fail(EXIT_TIMEOUT, String::from("MTProto TCP receive timed out")));
            }
            mind::time::sleep(5);
        }
    }

    fn feed_and_pop(&mut self, bytes: &[u8]) -> Result<Option<Vec<u8>>, Fail> {
        let mut evs = self
            .decoder
            .feed(bytes)
            .map_err(|e| Fail(EXIT_NET, format!("MTProto transport framing error ({e:?})")))?;
        if evs.is_empty() {
            return Ok(None);
        }
        match evs.remove(0) {
            TransportEvent::Payload(p) => Ok(Some(p)),
            TransportEvent::TransportError(code) => {
                Err(Fail(EXIT_SERVER, format!("MTProto transport error {code}")))
            }
        }
    }
}

impl Drop for MtTcpConn {
    fn drop(&mut self) {
        let _ = socket::close(STACK, self.sock);
    }
}

fn perform_dh_handshake(conn: &mut MtTcpConn, dc_id: i32, rsa_keys: &[RsaPublicKey]) -> Result<AuthorizedKey, Fail> {
    let mut nonce = [0u8; 16];
    let mut new_nonce = [0u8; 32];
    let mut pad256 = [0u8; 256];
    let mut b_sec = [0u8; 256];
    let mut pad16 = [0u8; 16];
    if !mind::random::fill(&mut nonce)
        || !mind::random::fill(&mut new_nonce)
        || !mind::random::fill(&mut pad256)
        || !mind::random::fill(&mut b_sec)
        || !mind::random::fill(&mut pad16)
    {
        return Err(Fail(EXIT_STATE, String::from("no hardware entropy for MTProto DH handshake")));
    }

    let now_s = unix_now_utc().unwrap_or(0);
    let base_msg_id = (((now_s.max(1_700_000_000)) as i64) << 32) & !3i64;
    let mut hs = DhHandshake::new(nonce, new_nonce, dc_id);

    let res = (|| -> Result<AuthorizedKey, Fail> {
        // 1. req_pq_multi -> resPQ
        let req_pq = hs.build_req_pq_multi();
        conn.send_frame(&wrap_unencrypted_message(base_msg_id, &req_pq))?;
        let pkt1 = conn.recv_packet(MT_IDLE_MS)?;
        let (_, res_pq_tl) = unwrap_unencrypted_message(&pkt1)
            .map_err(|e| Fail(EXIT_NET, format!("resPQ framing refused ({e:?})")))?;

        // 2. req_DH_params -> server_DH_Params_ok
        let req_dh = hs
            .on_res_pq(res_pq_tl, rsa_keys, &pad256)
            .map_err(|e| Fail(EXIT_CERT, format!("req_DH_params refused ({e:?})")))?;
        conn.send_frame(&wrap_unencrypted_message(base_msg_id + 4, &req_dh))?;
        let pkt2 = conn.recv_packet(MT_IDLE_MS)?;
        let (_, srv_dh_tl) = unwrap_unencrypted_message(&pkt2)
            .map_err(|e| Fail(EXIT_NET, format!("server_DH_Params framing refused ({e:?})")))?;

        // 3. Mandatory client DH prime/generator/range checks + set_client_DH_params -> dh_gen_ok
        let set_dh = hs
            .on_server_dh_params(srv_dh_tl, unix_now_utc().unwrap_or(0), &b_sec, &pad16)
            .map_err(|e| Fail(EXIT_CERT, format!("server DH parameters failed mandatory checks ({e:?})")))?;
        conn.send_frame(&wrap_unencrypted_message(base_msg_id + 8, &set_dh))?;
        let pkt3 = conn.recv_packet(MT_IDLE_MS)?;
        let (_, dh_ans_tl) = unwrap_unencrypted_message(&pkt3)
            .map_err(|e| Fail(EXIT_NET, format!("dh_gen answer framing refused ({e:?})")))?;

        hs.on_dh_gen_answer(dh_ans_tl)
            .map_err(|e| Fail(EXIT_CERT, format!("DH key confirmation refused ({e:?})")))
    })();

    wipe_bytes(&mut new_nonce);
    wipe_bytes(&mut b_sec);
    wipe_bytes(&mut pad256);
    res
}

// ============================================================================
// Encrypted MTProto 2.0 Session Driver
// ============================================================================

pub struct MtSessionConn {
    conn: MtTcpConn,
    pub session: EncryptedSession,
    pub push_updates: Vec<Vec<u8>>,
}

impl MtSessionConn {
    pub fn open_for_account(cfg: &UserConfig) -> Result<Self, Fail> {
        let (mut auth_key, api_hash) = load_user_secret(&cfg.account)?;
        wipe_string(api_hash);
        let conn = MtTcpConn::connect(&cfg.host, cfg.address, cfg.port, cfg.padded)?;
        let mut sid_bytes = [0u8; 8];
        if !mind::random::fill(&mut sid_bytes) {
            wipe_bytes(&mut auth_key);
            return Err(Fail(EXIT_STATE, String::from("no hardware entropy for session_id")));
        }
        let mut session_id = i64::from_le_bytes(sid_bytes);
        if session_id == 0 {
            session_id = 1;
        }
        let session = EncryptedSession::new(auth_key, cfg.server_salt, session_id, cfg.time_offset_s);
        wipe_bytes(&mut auth_key);
        Ok(Self {
            conn,
            session,
            push_updates: Vec::new(),
        })
    }

    pub fn rpc_raw(&mut self, tl_request: &[u8]) -> Result<Result<Vec<u8>, TlRpcError>, Fail> {
        for flood_attempt in 0..2 {
            let mut pad = [0u8; 32];
            let _ = mind::random::fill(&mut pad);
            let now_s = unix_now_utc().unwrap_or(1_700_000_000);
            let (orig_id, pkt) = self.session.seal_rpc(now_s, tl_request, &pad);
            self.conn.send_frame(&pkt)?;

            let mut salt_retries = 0usize;
            loop {
                let srv_pkt = self.conn.recv_packet(MT_IDLE_MS)?;
                let cur_s = unix_now_utc().unwrap_or(1_700_000_000);
                let evs = self
                    .session
                    .open_server_packet(&srv_pkt, cur_s)
                    .map_err(|e| Fail(EXIT_NET, format!("MTProto encrypted packet rejected ({e:?})")))?;

                let mut pad_ack = [0u8; 32];
                let _ = mind::random::fill(&mut pad_ack);
                if let Some(ack_pkt) = self.session.flush_acks(cur_s, &pad_ack) {
                    let _ = self.conn.send_frame(&ack_pkt);
                }

                if self.session.has_pending_retransmits() {
                    salt_retries += 1;
                    if salt_retries > 3 {
                        return Err(Fail(
                            EXIT_SERVER,
                            String::from("MTProto bad_server_salt / bad_msg_notification persisted after 3 retries"),
                        ));
                    }
                    let mut pad_re = [0u8; 32];
                    let _ = mind::random::fill(&mut pad_re);
                    for rpkt in self.session.drain_retransmits(cur_s, &pad_re) {
                        self.conn.send_frame(&rpkt)?;
                    }
                }

                let mut matched: Option<Result<Vec<u8>, TlRpcError>> = None;
                for ev in evs {
                    match ev {
                        SessionEvent::RpcOk { req_msg_id, body } if req_msg_id == orig_id => {
                            matched = Some(Ok(body));
                        }
                        SessionEvent::RpcErr { req_msg_id, error } if req_msg_id == orig_id => {
                            matched = Some(Err(error));
                        }
                        SessionEvent::PushUpdate(u) => self.push_updates.push(u),
                        _ => {}
                    }
                }

                if let Some(outcome) = matched {
                    if let Err(ref rpc_err) = outcome {
                        if flood_attempt == 0 {
                            if let Some(RpcMigration::FloodWaitSeconds(sec)) = classify_rpc_error(rpc_err) {
                                let wait_s = sec.clamp(1, 30);
                                mind::println!("tgtxt: FLOOD_WAIT_{sec}, sleeping {wait_s} s before retry");
                                mind::time::sleep((wait_s as usize) * 1000);
                                break; // outer loop retries once
                            }
                        }
                    }
                    return Ok(outcome);
                }
            }
        }
        Err(Fail(EXIT_SERVER, String::from("MTProto RPC rate-limited after retry")))
    }

    pub fn rpc_expect(&mut self, method_name: &str, tl_request: &[u8]) -> Result<Vec<u8>, Fail> {
        match self.rpc_raw(tl_request)? {
            Ok(bytes) => Ok(bytes),
            Err(err) => Err(Fail(
                EXIT_SERVER,
                format!(
                    "MTProto {method_name} refused ({}): {}",
                    err.error_code,
                    telegram::sanitize_inline_field(&err.error_message, false)
                ),
            )),
        }
    }

    pub fn sync_cfg_session(&self, cfg: &mut UserConfig) {
        cfg.server_salt = self.session.server_salt;
        cfg.time_offset_s = self.session.time_offset_s;
    }
}

// ============================================================================
// Entity Mapping & Peer Resolution Helpers
// ============================================================================

fn peer_id_and_kind(peer: &Peer) -> (i64, &'static str) {
    match peer {
        Peer::User(u) => (u.user_id, "user"),
        Peer::Chat(c) => (-c.chat_id, "chat"),
        Peer::Channel(ch) => (-1_000_000_000_000 - ch.channel_id, "channel"),
    }
}

fn absorb_users_and_chats(
    account: &str,
    users: &[User],
    chats: &[Chat],
    known: &mut Vec<KnownChat>,
    peers: &mut Vec<PeerAccessRecord>,
) {
    for u in users {
        let User::User(tu) = u;
        let label = if let Some(ref uname) = tu.username {
            format!("@{}", telegram::sanitize_inline_field(uname, true))
        } else {
            let mut full = tu.first_name.clone().unwrap_or_default();
            if let Some(ref ln) = tu.last_name {
                if !full.is_empty() {
                    full.push(' ');
                }
                full.push_str(ln);
            }
            if full.is_empty() {
                tu.id.to_string()
            } else {
                telegram::sanitize_inline_field(&full, true)
            }
        };
        cli::upsert_peer_access(peers, tu.id, "user", tu.access_hash.unwrap_or(0), &label);
        cli::upsert_known_chat(known, tu.id, "private", &label);
    }
    for c in chats {
        match c {
            Chat::Chat(tc) => {
                let pid = -tc.id;
                let title = telegram::sanitize_inline_field(&tc.title, true);
                cli::upsert_peer_access(peers, pid, "chat", 0, &title);
                cli::upsert_known_chat(known, pid, "group", &title);
            }
            Chat::Channel(tch) => {
                let pid = -1_000_000_000_000 - tch.id;
                let title = telegram::sanitize_inline_field(&tch.title, true);
                let kind = if tch.megagroup { "supergroup" } else { "channel" };
                cli::upsert_peer_access(peers, pid, "channel", tch.access_hash.unwrap_or(0), &title);
                cli::upsert_known_chat(known, pid, kind, &title);
            }
        }
    }
    save_peer_access_list(account, peers);
    save_known_chats(account, known);
}

fn input_peer_for(account: &str, peer_id: i64) -> InputPeer {
    let peers = load_peer_access_list(account);
    if let Some(rec) = peers.iter().find(|p| p.peer_id == peer_id) {
        match rec.kind.as_str() {
            "chat" => return InputPeer::Chat(TlInputPeerChat { chat_id: -peer_id }),
            "channel" => {
                return InputPeer::Channel(TlInputPeerChannel {
                    channel_id: -(peer_id + 1_000_000_000_000),
                    access_hash: rec.access_hash,
                })
            }
            _ => {
                return InputPeer::User(TlInputPeerUser {
                    user_id: peer_id,
                    access_hash: rec.access_hash,
                })
            }
        }
    }
    if peer_id <= -1_000_000_000_000 {
        InputPeer::Channel(TlInputPeerChannel {
            channel_id: -(peer_id + 1_000_000_000_000),
            access_hash: 0,
        })
    } else if peer_id < 0 {
        InputPeer::Chat(TlInputPeerChat { chat_id: -peer_id })
    } else {
        InputPeer::User(TlInputPeerUser {
            user_id: peer_id,
            access_hash: 0,
        })
    }
}

fn sender_name_for(msg: &TlMessage, self_label: &str, peers: &[PeerAccessRecord]) -> String {
    if msg.out {
        return String::from(self_label);
    }
    let lookup_id = msg
        .from_id
        .as_ref()
        .map(|p| peer_id_and_kind(p).0)
        .unwrap_or_else(|| peer_id_and_kind(&msg.peer_id).0);
    peers
        .iter()
        .find(|p| p.peer_id == lookup_id)
        .map(|p| p.title.clone())
        .unwrap_or_else(|| lookup_id.to_string())
}

fn tl_msg_to_stored(msg: &TlMessage, self_label: &str, peers: &[PeerAccessRecord]) -> (i64, StoredTgMsg) {
    let (dialog_id, _) = peer_id_and_kind(&msg.peer_id);
    let reply_to = msg.reply_to.as_ref().and_then(|r| {
        let MessageReplyHeader::MessageReplyHeader(h) = r;
        h.reply_to_msg_id.map(|id| id as i64)
    });
    let mut media = Vec::new();
    if let Some(MessageMedia::Document(ref md)) = msg.media {
        if let Some(Document::Document(ref doc)) = md.document {
            let mut fname = format!("doc_{}.bin", doc.id);
            for attr in &doc.attributes {
                let DocumentAttribute::DocumentAttributeFilename(fa) = attr;
                let clean = telegram::sanitize_inline_field(&fa.file_name, false);
                if !clean.is_empty() {
                    fname = clean;
                }
            }
            let spec = format!("mtdoc:{}:{}:{}:{}", doc.id, doc.access_hash, doc.dc_id, fname);
            let tag = format!("[file {}, {} B, id={}]", fname, doc.size, spec);
            media.push(StoredMedia {
                file_id: spec,
                default_name: fname,
                tag,
            });
        }
    }
    let clean_text = telegram::sanitize_console_text(&msg.message, true);
    (
        dialog_id,
        StoredTgMsg {
            message_id: msg.id as i64,
            date: u64::try_from(msg.date.max(0)).unwrap_or(0),
            edited: msg.edit_date.is_some(),
            reply_to,
            sender: sender_name_for(msg, self_label, peers),
            text: clean_text,
            media,
            buttons: Vec::new(),
        },
    )
}

fn persist_tl_messages(account: &str, self_label: &str, messages: &[Message], peers: &[PeerAccessRecord]) -> Vec<(i64, StoredTgMsg)> {
    let mut stored_list = Vec::new();
    for m in messages {
        if let Message::Message(tm) = m {
            let (chat_id, st) = tl_msg_to_stored(tm, self_label, peers);
            let mut hist = load_chat_history(account, chat_id);
            cli::upsert_stored_msg(&mut hist, st.clone());
            save_chat_history(account, chat_id, &hist);
            stored_list.push((chat_id, st));
        }
    }
    stored_list
}

fn format_stored_line(chat_id: i64, m: &StoredTgMsg) -> String {
    let mut line = format!("[chat {} #{}] {}: {}", chat_id, m.message_id, m.sender, m.text);
    if m.edited {
        line.push_str(" (edited)");
    }
    for med in &m.media {
        line.push(' ');
        line.push_str(&med.tag);
    }
    line
}

fn read_small_vfs_file(path: &str) -> Result<String, Fail> {
    let f = File::open(path).map_err(|e| Fail(EXIT_STATE, format!("{path}: {e:?}")))?;
    if f.size() == 0 || f.size() > 8192 {
        return Err(Fail(EXIT_USAGE, format!("{path}: must be 1..=8192 bytes")));
    }
    let mut buf = alloc::vec![0u8; f.size()];
    let n = f
        .read_at(0, &mut buf)
        .map_err(|e| Fail(EXIT_STATE, format!("{path}: {e:?}")))?;
    let s = String::from_utf8(buf[..n].to_vec()).map_err(|_| Fail(EXIT_USAGE, format!("{path}: not valid UTF-8")))?;
    Ok(s)
}

fn record_config_dcs(account: &str, cfg_tl: &TlConfig) {
    let mut dcs = Vec::new();
    for opt in &cfg_tl.dc_options {
        let DcOption::DcOption(d) = opt;
        if !d.ipv6 && !d.cdn && d.port > 0 && !d.ip_address.is_empty() {
            if let Ok(port) = u16::try_from(d.port) {
                dcs.push(DcEndpointRecord {
                    dc_id: d.id,
                    host: d.ip_address.clone(),
                    port,
                });
            }
        }
    }
    if !dcs.is_empty() {
        save_dc_table(account, &dcs);
    }
}

// ============================================================================
// CLI & TUI MTProto Operations
// ============================================================================

#[allow(clippy::too_many_arguments)]
fn cmd_user_login(
    account_override: Option<&str>,
    dc: ServerEndpoint,
    dc_id: i32,
    padded: bool,
    rsa_key_file: &str,
    creds_file: &str,
    qr_mode: bool,
) -> Result<(), Fail> {
    ensure_own()?;
    let rsa_raw = read_small_vfs_file(rsa_key_file)?;
    let (n_be, e) = cli::decode_rsa_public_key_file(&rsa_raw).map_err(|err| Fail(EXIT_USAGE, err))?;
    let rsa_key = RsaPublicKey { n_be, e };

    let creds_raw = read_small_vfs_file(creds_file)?;
    let creds = match cli::decode_user_creds_file(&creds_raw) {
        Ok(c) => {
            wipe_string(creds_raw);
            c
        }
        Err(err) => {
            wipe_string(creds_raw);
            return Err(Fail(EXIT_USAGE, err));
        }
    };

    let mut tcp = MtTcpConn::connect(&dc.host, dc.address, dc.port, padded)?;
    let mut authorized = perform_dh_handshake(&mut tcp, dc_id, &[rsa_key])?;

    let mut sid_bytes = [0u8; 8];
    if !mind::random::fill(&mut sid_bytes) {
        wipe_bytes(&mut authorized.auth_key);
        return Err(Fail(EXIT_STATE, String::from("no hardware entropy for session_id")));
    }
    let session_id = i64::from_le_bytes(sid_bytes).max(1);
    let session = EncryptedSession::new(
        authorized.auth_key,
        authorized.initial_salt,
        session_id,
        authorized.time_offset_s,
    );
    let mut mt = MtSessionConn {
        conn: tcp,
        session,
        push_updates: Vec::new(),
    };

    // Fetch DC map via `help.getConfig`.
    let cfg_resp = mt.rpc_expect("help.getConfig", &FnHelpGetConfig.to_bytes())?;
    let Config::Config(dc_cfg) =
        FnHelpGetConfig::decode_response(&cfg_resp).map_err(|e| Fail(EXIT_NET, format!("help.getConfig TL ({e:?})")))?;

    if qr_mode {
        let req = FnAuthExportLoginToken {
            api_id: creds.api_id,
            api_hash: creds.api_hash.clone(),
            except_ids: Vec::new(),
        }
        .to_bytes();
        let qr_bytes = mt.rpc_expect("auth.exportLoginToken", &req)?;
        let tok_res = FnAuthExportLoginToken::decode_response(&qr_bytes)
            .map_err(|e| Fail(EXIT_NET, format!("auth.exportLoginToken TL ({e:?})")))?;
        match tok_res {
            AuthLoginToken::AuthLoginToken(lt) => {
                let url = format_qr_login_url(&lt.token);
                let acct = account_override.unwrap_or("tg_qr");
                cli::validate_account_label(acct).map_err(|e| Fail(EXIT_USAGE, e))?;
                save_user_secret(acct, &authorized.auth_key, &creds.api_hash)?;
                save_rsa_key_cache(acct, &rsa_raw);
                record_config_dcs(acct, &dc_cfg);
                wipe_bytes(&mut authorized.auth_key);
                mind::println!("QR LOGIN URL (expires={}): {}", lt.expires, url);
                return Ok(());
            }
            AuthLoginToken::MigrateTo(mig) => {
                wipe_bytes(&mut authorized.auth_key);
                return Err(Fail(
                    EXIT_SERVER,
                    format!("QR login requested migration to DC {}", mig.dc_id),
                ));
            }
            AuthLoginToken::Success(succ) => {
                return finish_authorization(
                    account_override,
                    &dc,
                    dc_id,
                    padded,
                    &rsa_raw,
                    &dc_cfg,
                    &creds,
                    &mut authorized.auth_key,
                    &mut mt,
                    succ.authorization,
                );
            }
        }
    }

    let phone = creds
        .phone
        .clone()
        .ok_or_else(|| Fail(EXIT_USAGE, String::from("user login requires phone=<number> in --creds-file")))?;
    let code = creds
        .code
        .clone()
        .ok_or_else(|| Fail(EXIT_USAGE, String::from("user login requires code=<digits> in --creds-file")))?;

    let send_code_bytes = mt.rpc_expect(
        "auth.sendCode",
        &FnAuthSendCode {
            phone_number: phone.clone(),
            api_id: creds.api_id,
            api_hash: creds.api_hash.clone(),
            settings: CodeSettings::CodeSettings(TlCodeSettings {
                allow_flashcall: false,
                current_number: false,
                allow_app_hash: false,
            }),
        }
        .to_bytes(),
    )?;
    let AuthSentCode::AuthSentCode(sent) = FnAuthSendCode::decode_response(&send_code_bytes)
        .map_err(|e| Fail(EXIT_NET, format!("auth.sendCode TL ({e:?})")))?;

    let sign_in_req = FnAuthSignIn {
        phone_number: phone,
        phone_code_hash: sent.phone_code_hash,
        phone_code: Some(code),
    }
    .to_bytes();

    let auth_obj = match mt.rpc_raw(&sign_in_req)? {
        Ok(bytes) => {
            FnAuthSignIn::decode_response(&bytes).map_err(|e| Fail(EXIT_NET, format!("auth.signIn TL ({e:?})")))?
        }
        Err(err) if classify_rpc_error(&err) == Some(RpcMigration::SessionPasswordNeeded) => {
            let pw = creds.password.as_deref().ok_or_else(|| {
                Fail(
                    EXIT_USAGE,
                    String::from("2FA cloud password required (SESSION_PASSWORD_NEEDED): add password=... to --creds-file"),
                )
            })?;
            let pw_info_bytes = mt.rpc_expect("account.getPassword", &FnAccountGetPassword.to_bytes())?;
            let AccountPassword::AccountPassword(pw_info) = FnAccountGetPassword::decode_response(&pw_info_bytes)
                .map_err(|e| Fail(EXIT_NET, format!("account.getPassword TL ({e:?})")))?;
            let (
                Some(PasswordKdfAlgo::Sha256Sha256Pbkdf2Hmacsha512Iter100000Sha256ModPow(algo)),
                Some(srp_b),
                Some(srp_id),
            ) = (pw_info.current_algo, pw_info.srp_b, pw_info.srp_id)
            else {
                return Err(Fail(EXIT_SERVER, String::from("unsupported 2FA KDF algorithm from server")));
            };
            let mut a_rnd = [0u8; 256];
            if !mind::random::fill(&mut a_rnd) {
                return Err(Fail(EXIT_STATE, String::from("no hardware entropy for 2FA SRP")));
            }
            let srp_proof = compute_srp_password_check(
                srp_id,
                pw.as_bytes(),
                &algo.salt1,
                &algo.salt2,
                algo.g,
                &algo.p,
                &srp_b,
                &a_rnd,
                SRP_ITERATIONS,
            )
            .map_err(|e| Fail(EXIT_CERT, format!("2FA SRP parameter check refused ({e:?})")))?;
            wipe_bytes(&mut a_rnd);

            let chk_bytes = mt.rpc_expect(
                "auth.checkPassword",
                &FnAuthCheckPassword {
                    password: InputCheckPasswordSrp::InputCheckPasswordSrp(srp_proof),
                }
                .to_bytes(),
            )?;
            FnAuthCheckPassword::decode_response(&chk_bytes)
                .map_err(|e| Fail(EXIT_NET, format!("auth.checkPassword TL ({e:?})")))?
        }
        Err(err) => {
            wipe_bytes(&mut authorized.auth_key);
            return Err(Fail(
                EXIT_SERVER,
                format!("MTProto auth.signIn refused ({}): {}", err.error_code, err.error_message),
            ));
        }
    };

    finish_authorization(
        account_override,
        &dc,
        dc_id,
        padded,
        &rsa_raw,
        &dc_cfg,
        &creds,
        &mut authorized.auth_key,
        &mut mt,
        auth_obj,
    )
}

#[allow(clippy::too_many_arguments)]
fn finish_authorization(
    account_override: Option<&str>,
    dc: &ServerEndpoint,
    dc_id: i32,
    padded: bool,
    rsa_raw: &str,
    dc_cfg: &TlConfig,
    creds: &cli::UserCredsInput,
    auth_key: &mut [u8; 256],
    mt: &mut MtSessionConn,
    auth_obj: AuthAuthorization,
) -> Result<(), Fail> {
    let AuthAuthorization::AuthAuthorization(auth) = auth_obj else {
        wipe_bytes(auth_key);
        return Err(Fail(EXIT_SERVER, String::from("account requires sign-up (not supported)")));
    };
    let User::User(me) = auth.user;
    let uname = me.username.clone().unwrap_or_default();
    let account = match account_override {
        Some(a) => {
            cli::validate_account_label(a).map_err(|e| Fail(EXIT_USAGE, e))?;
            String::from(a)
        }
        None => {
            let clean: String = uname
                .bytes()
                .filter(|b| b.is_ascii_alphanumeric() || *b == b'_' || *b == b'-')
                .take(20)
                .map(|b| b as char)
                .collect();
            if clean.is_empty() {
                format!("u{}", me.id)
            } else {
                clean
            }
        }
    };

    // Query initial update state (`pts`, `qts`, `date`).
    let (pts, qts, date) = match mt.rpc_raw(&FnUpdatesGetState.to_bytes()) {
        Ok(Ok(st_bytes)) => match FnUpdatesGetState::decode_response(&st_bytes) {
            Ok(UpdatesState::UpdatesState(s)) => (s.pts, s.qts, s.date),
            _ => (0, 0, dc_cfg.date),
        },
        _ => (0, 0, dc_cfg.date),
    };

    save_user_secret(&account, auth_key, &creds.api_hash)?;
    wipe_bytes(auth_key);
    save_rsa_key_cache(&account, rsa_raw);
    record_config_dcs(&account, dc_cfg);

    let ucfg = UserConfig {
        account: account.clone(),
        user_id: me.id,
        username: uname.clone(),
        phone: me.phone.unwrap_or_default(),
        api_id: creds.api_id,
        dc_id,
        host: dc.host.clone(),
        address: dc.address,
        port: dc.port,
        padded,
        server_salt: mt.session.server_salt,
        time_offset_s: mt.session.time_offset_s,
        pts,
        qts,
        date,
    };
    save_user_config(&ucfg)?;
    mind::println!(
        "tgtxt: logged in MTProto user @{} (id={}, profile '{}', layer {}, dc{} {}:{})",
        if uname.is_empty() { "user" } else { &uname },
        me.id,
        account,
        mtproto::LAYER,
        dc_id,
        dc.host,
        dc.port
    );
    mind::println!("tgtxt: {}", cli::STAGE1_DISCLAIMER);
    Ok(())
}

pub fn sync_user_dialogs(account: &str) -> Result<Vec<(KnownChat, i32)>, Fail> {
    let mut cfg = load_user_config(account)?;
    let mut mt = MtSessionConn::open_for_account(&cfg)?;
    let req = FnMessagesGetDialogs {
        exclude_pinned: false,
        offset_date: 0,
        offset_id: 0,
        offset_peer: InputPeer::Empty(TlInputPeerEmpty),
        limit: 40,
        hash: 0,
    }
    .to_bytes();
    let resp_bytes = mt.rpc_expect("messages.getDialogs", &req)?;
    mt.sync_cfg_session(&mut cfg);
    save_user_config(&cfg)?;

    let (dialogs, messages, chats, users) = match FnMessagesGetDialogs::decode_response(&resp_bytes)
        .map_err(|e| Fail(EXIT_NET, format!("messages.getDialogs TL ({e:?})")))?
    {
        MessagesDialogs::MessagesDialogs(d) => (d.dialogs, d.messages, d.chats, d.users),
        MessagesDialogs::Slice(d) => (d.dialogs, d.messages, d.chats, d.users),
    };

    let mut known = load_known_chats(account);
    let mut peers = load_peer_access_list(account);
    absorb_users_and_chats(account, &users, &chats, &mut known, &mut peers);
    let self_lbl = if cfg.username.is_empty() {
        String::from("me")
    } else {
        format!("@{}", cfg.username)
    };
    persist_tl_messages(account, &self_lbl, &messages, &peers);

    let mut out = Vec::new();
    for d in &dialogs {
        let Dialog::Dialog(td) = d;
        let (pid, kind) = peer_id_and_kind(&td.peer);
        let label = peers
            .iter()
            .find(|p| p.peer_id == pid)
            .map(|p| p.title.clone())
            .unwrap_or_else(|| pid.to_string());
        cli::upsert_known_chat(&mut known, pid, kind, &label);
        out.push((
            KnownChat {
                id: pid,
                kind: String::from(kind),
                label,
            },
            td.unread_count,
        ));
    }
    save_known_chats(account, &known);
    Ok(out)
}

pub fn fetch_user_history(account: &str, peer_id: i64, limit: i32) -> Result<Vec<StoredTgMsg>, Fail> {
    let mut cfg = load_user_config(account)?;
    let mut mt = MtSessionConn::open_for_account(&cfg)?;
    let in_peer = input_peer_for(account, peer_id);
    let req = FnMessagesGetHistory {
        peer: in_peer.clone(),
        offset_id: 0,
        offset_date: 0,
        add_offset: 0,
        limit: limit.clamp(1, 100),
        max_id: 0,
        min_id: 0,
        hash: 0,
    }
    .to_bytes();
    let resp_bytes = mt.rpc_expect("messages.getHistory", &req)?;
    let (messages, chats, users) = match FnMessagesGetHistory::decode_response(&resp_bytes)
        .map_err(|e| Fail(EXIT_NET, format!("messages.getHistory TL ({e:?})")))?
    {
        MessagesMessages::MessagesMessages(m) => (m.messages, m.chats, m.users),
        MessagesMessages::Slice(m) => (m.messages, m.chats, m.users),
    };

    let mut known = load_known_chats(account);
    let mut peers = load_peer_access_list(account);
    absorb_users_and_chats(account, &users, &chats, &mut known, &mut peers);
    let self_lbl = if cfg.username.is_empty() {
        String::from("me")
    } else {
        format!("@{}", cfg.username)
    };
    let persisted = persist_tl_messages(account, &self_lbl, &messages, &peers);
    if let Some(max_id) = persisted
        .iter()
        .filter_map(|(_, m)| i32::try_from(m.message_id).ok())
        .max()
    {
        let _ = mt.rpc_raw(
            &FnMessagesReadHistory {
                peer: in_peer,
                max_id,
            }
            .to_bytes(),
        );
    }
    mt.sync_cfg_session(&mut cfg);
    save_user_config(&cfg)?;
    Ok(load_chat_history(account, peer_id))
}

pub fn user_send_text(
    account: &str,
    peer_id: i64,
    body_text: &str,
    reply_to: Option<i32>,
) -> Result<i64, Fail> {
    if body_text.is_empty() || body_text.len() > 4096 {
        return Err(Fail(EXIT_USAGE, String::from("message text must be 1..=4096 UTF-8 bytes")));
    }
    let mut cfg = load_user_config(account)?;
    let mut mt = MtSessionConn::open_for_account(&cfg)?;
    let in_peer = input_peer_for(account, peer_id);
    let mut rnd_bytes = [0u8; 8];
    if !mind::random::fill(&mut rnd_bytes) {
        return Err(Fail(EXIT_STATE, String::from("no hardware entropy for random_id")));
    }
    let random_id = i64::from_le_bytes(rnd_bytes);
    let req = FnMessagesSendMessage {
        no_webpage: true,
        silent: false,
        peer: in_peer,
        reply_to: reply_to.map(|id| {
            MessageReplyHeader::MessageReplyHeader(TlMessageReplyHeader {
                reply_to_msg_id: Some(id),
            })
        }),
        message: String::from(body_text),
        random_id,
    }
    .to_bytes();
    let resp_bytes = mt.rpc_expect("messages.sendMessage", &req)?;
    let upd = FnMessagesSendMessage::decode_response(&resp_bytes)
        .map_err(|e| Fail(EXIT_NET, format!("messages.sendMessage TL ({e:?})")))?;
    let msg_id = absorb_updates_into_account(account, &mut cfg, &upd, Some((peer_id, body_text, reply_to)));
    mt.sync_cfg_session(&mut cfg);
    save_user_config(&cfg)?;
    Ok(msg_id)
}

fn absorb_updates_into_account(
    account: &str,
    cfg: &mut UserConfig,
    upd: &Updates,
    sent_fallback: Option<(i64, &str, Option<i32>)>,
) -> i64 {
    let self_lbl = if cfg.username.is_empty() {
        String::from("me")
    } else {
        format!("@{}", cfg.username)
    };
    match upd {
        Updates::UpdateShortSentMessage(short) => {
            cfg.pts = cfg.pts.max(short.pts);
            cfg.date = cfg.date.max(short.date);
            if let Some((peer_id, text, rep)) = sent_fallback {
                let st = StoredTgMsg {
                    message_id: short.id as i64,
                    date: u64::try_from(short.date.max(0)).unwrap_or(0),
                    edited: false,
                    reply_to: rep.map(|r| r as i64),
                    sender: self_lbl,
                    text: telegram::sanitize_console_text(text, true),
                    media: Vec::new(),
                    buttons: Vec::new(),
                };
                let mut hist = load_chat_history(account, peer_id);
                cli::upsert_stored_msg(&mut hist, st);
                save_chat_history(account, peer_id, &hist);
            }
            short.id as i64
        }
        Updates::Updates(u) => {
            cfg.date = cfg.date.max(u.date);
            let mut known = load_known_chats(account);
            let mut peers = load_peer_access_list(account);
            absorb_users_and_chats(account, &u.users, &u.chats, &mut known, &mut peers);
            let mut last_id = 0i64;
            for item in &u.updates {
                match item {
                    Update::NewMessage(nm) => {
                        cfg.pts = cfg.pts.max(nm.pts);
                        let res = persist_tl_messages(account, &self_lbl, &[nm.message.clone()], &peers);
                        if let Some((_, st)) = res.last() {
                            last_id = st.message_id;
                        }
                    }
                    Update::EditMessage(em) => {
                        cfg.pts = cfg.pts.max(em.pts);
                        let res = persist_tl_messages(account, &self_lbl, &[em.message.clone()], &peers);
                        if let Some((_, st)) = res.last() {
                            last_id = st.message_id;
                        }
                    }
                    Update::MessageId(mid) => {
                        last_id = mid.id as i64;
                    }
                    Update::DeleteMessages(dm) => {
                        cfg.pts = cfg.pts.max(dm.pts);
                    }
                }
            }
            last_id
        }
    }
}

pub fn user_edit_text(account: &str, peer_id: i64, message_id: i32, text: &str) -> Result<(), Fail> {
    let mut cfg = load_user_config(account)?;
    let mut mt = MtSessionConn::open_for_account(&cfg)?;
    let req = FnMessagesEditMessage {
        no_webpage: true,
        peer: input_peer_for(account, peer_id),
        id: message_id,
        message: Some(String::from(text)),
    }
    .to_bytes();
    let resp_bytes = mt.rpc_expect("messages.editMessage", &req)?;
    let upd = FnMessagesEditMessage::decode_response(&resp_bytes)
        .map_err(|e| Fail(EXIT_NET, format!("messages.editMessage TL ({e:?})")))?;
    let _ = absorb_updates_into_account(account, &mut cfg, &upd, None);
    mt.sync_cfg_session(&mut cfg);
    save_user_config(&cfg)
}

pub fn user_delete_messages(account: &str, ids: Vec<i32>) -> Result<i32, Fail> {
    let mut cfg = load_user_config(account)?;
    let mut mt = MtSessionConn::open_for_account(&cfg)?;
    let count = ids.len() as i32;
    let req = FnMessagesDeleteMessages {
        revoke: true,
        id: ids,
    }
    .to_bytes();
    let resp_bytes = mt.rpc_expect("messages.deleteMessages", &req)?;
    let MessagesAffectedMessages::MessagesAffectedMessages(aff) = FnMessagesDeleteMessages::decode_response(&resp_bytes)
        .map_err(|e| Fail(EXIT_NET, format!("messages.deleteMessages TL ({e:?})")))?;
    cfg.pts = cfg.pts.max(aff.pts);
    mt.sync_cfg_session(&mut cfg);
    save_user_config(&cfg)?;
    Ok(count)
}

pub fn user_upload_file(
    account: &str,
    peer_id: i64,
    file_path: &str,
    caption: Option<&str>,
) -> Result<(i64, String), Fail> {
    let file = File::open(file_path).map_err(|e| Fail(EXIT_STATE, format!("{file_path}: {e:?}")))?;
    let total_size = file.size();
    if total_size > 16 * 1024 * 1024 {
        return Err(Fail(EXIT_USAGE, String::from("upload file exceeds 16 MiB bound")));
    }
    let basename = file_path.rsplit(['/', ':']).next().unwrap_or(file_path);
    let mut cfg = load_user_config(account)?;
    let mut mt = MtSessionConn::open_for_account(&cfg)?;

    let mut fid_bytes = [0u8; 8];
    let mut rnd_bytes = [0u8; 8];
    if !mind::random::fill(&mut fid_bytes) || !mind::random::fill(&mut rnd_bytes) {
        return Err(Fail(EXIT_STATE, String::from("no hardware entropy for upload file_id")));
    }
    let file_id = i64::from_le_bytes(fid_bytes).abs().max(1);
    let random_id = i64::from_le_bytes(rnd_bytes);

    let total_parts = if total_size == 0 {
        1
    } else {
        (total_size + UPLOAD_PART_SIZE - 1) / UPLOAD_PART_SIZE
    };
    let mut part_buf = alloc::vec![0u8; UPLOAD_PART_SIZE.min(total_size.max(1))];
    for part_idx in 0..total_parts {
        let off = part_idx * UPLOAD_PART_SIZE;
        let want = (total_size.saturating_sub(off)).min(UPLOAD_PART_SIZE);
        let got = if want == 0 {
            0
        } else {
            file.read_at(off, &mut part_buf[..want])
                .map_err(|e| Fail(EXIT_STATE, format!("{file_path}: {e:?}")))?
        };
        let save_req = FnUploadSaveFilePart {
            file_id,
            file_part: part_idx as i32,
            bytes: part_buf[..got].to_vec(),
        }
        .to_bytes();
        let save_resp = mt.rpc_expect("upload.saveFilePart", &save_req)?;
        let ok = FnUploadSaveFilePart::decode_response(&save_resp)
            .map_err(|e| Fail(EXIT_NET, format!("upload.saveFilePart TL ({e:?})")))?;
        if !ok {
            return Err(Fail(EXIT_SERVER, String::from("upload.saveFilePart returned false")));
        }
    }

    let media_req = FnMessagesSendMedia {
        silent: false,
        peer: input_peer_for(account, peer_id),
        reply_to: None,
        media: InputMedia::InputMediaUploadedDocument(TlInputMediaUploadedDocument {
            file: InputFile::InputFile(TlInputFile {
                id: file_id,
                parts: total_parts as i32,
                name: String::from(basename),
                md5_checksum: String::new(),
            }),
            mime_type: String::from(crate::guess_media_type(basename)),
            attributes: alloc::vec![DocumentAttribute::DocumentAttributeFilename(TlDocumentAttributeFilename {
                file_name: String::from(basename),
            })],
        }),
        message: String::from(caption.unwrap_or("")),
        random_id,
    }
    .to_bytes();

    let resp_bytes = mt.rpc_expect("messages.sendMedia", &media_req)?;
    let upd = FnMessagesSendMedia::decode_response(&resp_bytes)
        .map_err(|e| Fail(EXIT_NET, format!("messages.sendMedia TL ({e:?})")))?;
    let msg_id = absorb_updates_into_account(account, &mut cfg, &upd, None);
    mt.sync_cfg_session(&mut cfg);
    save_user_config(&cfg)?;

    let hist = load_chat_history(account, peer_id);
    let doc_spec = hist
        .iter()
        .rev()
        .find(|m| m.message_id == msg_id)
        .and_then(|m| m.media.first())
        .map(|md| md.file_id.clone())
        .unwrap_or_else(|| format!("mtdoc:{file_id}:0:{}:{basename}", cfg.dc_id));
    Ok((msg_id, doc_spec))
}

fn parse_mtdoc_spec(spec: &str) -> Result<(i64, i64, Option<i32>), Fail> {
    let rest = spec.strip_prefix("mtdoc:").unwrap_or(spec);
    let parts: Vec<&str> = rest.split(':').collect();
    if parts.len() < 2 {
        return Err(Fail(
            EXIT_USAGE,
            format!("invalid MTProto document spec '{spec}': expected mtdoc:<id>:<access_hash>[:<dc_id>[:<name>]]"),
        ));
    }
    let doc_id = parts[0]
        .parse::<i64>()
        .map_err(|_| Fail(EXIT_USAGE, String::from("invalid document id")))?;
    let access_hash = parts[1]
        .parse::<i64>()
        .map_err(|_| Fail(EXIT_USAGE, String::from("invalid document access_hash")))?;
    let dc_opt = parts.get(2).and_then(|s| s.parse::<i32>().ok());
    Ok((doc_id, access_hash, dc_opt))
}

fn open_migrated_dc_session(cfg: &UserConfig, target_dc: i32) -> Result<MtSessionConn, Fail> {
    let dcs = load_dc_table(&cfg.account);
    let dc_ep = dcs
        .iter()
        .find(|d| d.dc_id == target_dc)
        .ok_or_else(|| Fail(EXIT_SERVER, format!("FILE_MIGRATE_{target_dc}: DC {target_dc} not in help.getConfig")))?;
    let addr = cli::parse_ipv4(&dc_ep.host);
    let slot = mt_dc_secret_name(&cfg.account, target_dc);
    let mut cached_key = [0u8; 256];
    let mut salt = 0i64;
    let mut toff = cfg.time_offset_s;

    let have_cached = matches!(keystore::secret_get(SECRETS, &slot, &mut cached_key), Ok(Ok(256)));
    let mut conn = MtTcpConn::connect(&dc_ep.host, addr, dc_ep.port, cfg.padded)?;
    if !have_cached {
        let rsa_key = load_rsa_key_cache(&cfg.account).ok_or_else(|| {
            Fail(
                EXIT_STATE,
                format!("FILE_MIGRATE_{target_dc}: no cached RSA public key for secondary DC handshake"),
            )
        })?;
        let auth = perform_dh_handshake(&mut conn, target_dc, &[rsa_key])?;
        cached_key = auth.auth_key;
        salt = auth.initial_salt;
        toff = auth.time_offset_s;
        let _ = keystore::secret_put(SECRETS, &slot, &cached_key);
    }
    let mut sid_bytes = [0u8; 8];
    let _ = mind::random::fill(&mut sid_bytes);
    let session = EncryptedSession::new(cached_key, salt, i64::from_le_bytes(sid_bytes).max(1), toff);
    wipe_bytes(&mut cached_key);
    Ok(MtSessionConn {
        conn,
        session,
        push_updates: Vec::new(),
    })
}

pub fn user_download_file(account: &str, doc_spec: &str, dest_path: &str) -> Result<u64, Fail> {
    if mind::dev::cap_info(SLOT_FILE).0 != CAP_KIND_ENDPOINT {
        return Err(Fail(
            EXIT_STATE,
            String::from("no writable user file capability granted by launcher"),
        ));
    }
    let valid_dest = cli::validate_dest_path(dest_path).map_err(|e| Fail(EXIT_USAGE, e))?;
    let (doc_id, access_hash, _) = parse_mtdoc_spec(doc_spec)?;
    let mut cfg = load_user_config(account)?;
    let mut mt = MtSessionConn::open_for_account(&cfg)?;
    let mut migrated = false;

    let mut all_bytes = Vec::new();
    let mut offset = 0i64;
    loop {
        let req = FnUploadGetFile {
            precise: true,
            cdn_supported: false,
            location: InputFileLocation::InputDocumentFileLocation(TlInputDocumentFileLocation {
                id: doc_id,
                access_hash,
                file_reference: Vec::new(),
                thumb_size: String::new(),
            }),
            offset,
            limit: DOWNLOAD_PART_SIZE,
        }
        .to_bytes();

        match mt.rpc_raw(&req)? {
            Ok(resp_bytes) => {
                let UploadFile::UploadFile(chunk) = FnUploadGetFile::decode_response(&resp_bytes)
                    .map_err(|e| Fail(EXIT_NET, format!("upload.getFile TL ({e:?})")))?;
                let got = chunk.bytes.len();
                if all_bytes.len() + got > MAX_DOWNLOAD_BYTES as usize {
                    return Err(Fail(EXIT_NET, String::from("downloaded file exceeds 32 MiB limit")));
                }
                all_bytes.extend_from_slice(&chunk.bytes);
                offset += got as i64;
                if got < DOWNLOAD_PART_SIZE as usize {
                    break;
                }
            }
            Err(err) => {
                if !migrated {
                    if let Some(RpcMigration::FileMigrate(target_dc)) = classify_rpc_error(&err) {
                        mt = open_migrated_dc_session(&cfg, target_dc as i32)?;
                        migrated = true;
                        continue;
                    }
                }
                return Err(Fail(
                    EXIT_SERVER,
                    format!("MTProto upload.getFile refused ({}): {}", err.error_code, err.error_message),
                ));
            }
        }
    }

    if !migrated {
        mt.sync_cfg_session(&mut cfg);
        let _ = save_user_config(&cfg);
    }

    mind::fs::use_endpoint(Endpoint(SLOT_FILE));
    let write_res = (|| -> Result<(), Fail> {
        let mut out_file = File::create(&valid_dest).map_err(|e| Fail(EXIT_STATE, format!("{valid_dest}: {e:?}")))?;
        if !all_bytes.is_empty() {
            out_file
                .write_at(0, &all_bytes)
                .map_err(|e| Fail(EXIT_STATE, format!("{valid_dest}: {e:?}")))?;
        }
        let _ = out_file.flush();
        Ok(())
    })();
    mind::fs::use_endpoint(Endpoint(mind::abi::SLOT_VFS));
    write_res?;
    Ok(all_bytes.len() as u64)
}

/// Polls `updates.getDifference` once, persisting new `(pts, qts, date)`, discovered peers, and new/edited messages.
pub fn user_poll_difference(account: &str) -> Result<Vec<(i64, StoredTgMsg)>, Fail> {
    let mut cfg = load_user_config(account)?;
    let mut mt = MtSessionConn::open_for_account(&cfg)?;
    let req = FnUpdatesGetDifference {
        pts: cfg.pts.max(1),
        pts_limit: None,
        pts_total_limit: None,
        date: cfg.date.max(1),
        qts: cfg.qts,
        qts_limit: None,
    }
    .to_bytes();
    let resp_bytes = mt.rpc_expect("updates.getDifference", &req)?;
    let diff = FnUpdatesGetDifference::decode_response(&resp_bytes)
        .map_err(|e| Fail(EXIT_NET, format!("updates.getDifference TL ({e:?})")))?;

    let mut fresh = Vec::new();
    match diff {
        UpdatesDifference::Empty(emp) => {
            cfg.date = cfg.date.max(emp.date);
        }
        UpdatesDifference::UpdatesDifference(d) => {
            let mut known = load_known_chats(account);
            let mut peers = load_peer_access_list(account);
            absorb_users_and_chats(account, &d.users, &d.chats, &mut known, &mut peers);
            let self_lbl = if cfg.username.is_empty() {
                String::from("me")
            } else {
                format!("@{}", cfg.username)
            };
            fresh.extend(persist_tl_messages(account, &self_lbl, &d.new_messages, &peers));
            for u in &d.other_updates {
                match u {
                    Update::NewMessage(nm) => {
                        fresh.extend(persist_tl_messages(
                            account,
                            &self_lbl,
                            &[nm.message.clone()],
                            &peers,
                        ));
                    }
                    Update::EditMessage(em) => {
                        fresh.extend(persist_tl_messages(
                            account,
                            &self_lbl,
                            &[em.message.clone()],
                            &peers,
                        ));
                    }
                    _ => {}
                }
            }
            let UpdatesState::UpdatesState(st) = d.state;
            cfg.pts = st.pts;
            cfg.qts = st.qts;
            cfg.date = st.date;
        }
    }
    mt.sync_cfg_session(&mut cfg);
    save_user_config(&cfg)?;
    Ok(fresh)
}

pub fn dispatch_user(account_override: Option<&str>, cmd: UserCommand) -> Result<(), Fail> {
    match cmd {
        UserCommand::Login {
            dc,
            dc_id,
            padded,
            rsa_key_file,
            creds_file,
        } => cmd_user_login(
            account_override,
            dc,
            dc_id,
            padded,
            &rsa_key_file,
            &creds_file,
            false,
        ),
        UserCommand::Qr {
            dc,
            dc_id,
            padded,
            rsa_key_file,
            creds_file,
        } => cmd_user_login(
            account_override,
            dc,
            dc_id,
            padded,
            &rsa_key_file,
            &creds_file,
            true,
        ),
        UserCommand::Dialogs => {
            let account = resolve_active_account(account_override)?;
            let dialogs = sync_user_dialogs(&account)?;
            if dialogs.is_empty() {
                mind::println!("(no dialogs)");
            } else {
                for (c, unread) in dialogs {
                    mind::println!("{}\t{}\t{}\tunread={}", c.id, c.kind, c.label, unread);
                }
            }
            Ok(())
        }
        UserCommand::History { peer_id, limit } => {
            let account = resolve_active_account(account_override)?;
            let msgs = fetch_user_history(&account, peer_id, limit)?;
            if msgs.is_empty() {
                mind::println!("(no messages)");
            } else {
                for m in &msgs {
                    mind::println!("{}", format_stored_line(peer_id, m));
                }
            }
            Ok(())
        }
        UserCommand::Send {
            peer_id,
            text,
            text_file,
            reply_to,
        } => {
            let account = resolve_active_account(account_override)?;
            let body = match (text.as_deref(), text_file.as_deref()) {
                (Some("-"), None) => read_stdin_text()?,
                (Some(t), None) => String::from(t),
                (None, Some(path)) => read_text_file(path)?,
                _ => return Err(Fail(EXIT_USAGE, String::from("missing message text"))),
            };
            let mid = user_send_text(&account, peer_id, &body, reply_to)?;
            mind::println!("tgtxt: sent MTProto message #{mid} to peer {peer_id}");
            Ok(())
        }
        UserCommand::Edit {
            peer_id,
            message_id,
            text,
        } => {
            let account = resolve_active_account(account_override)?;
            user_edit_text(&account, peer_id, message_id, &text)?;
            mind::println!("tgtxt: edited MTProto message #{message_id} in peer {peer_id}");
            Ok(())
        }
        UserCommand::Delete { message_ids } => {
            let account = resolve_active_account(account_override)?;
            let count = user_delete_messages(&account, message_ids)?;
            mind::println!("tgtxt: deleted {count} MTProto message(s)");
            Ok(())
        }
        UserCommand::Upload {
            peer_id,
            file_path,
            caption,
        } => {
            let account = resolve_active_account(account_override)?;
            let (mid, doc_spec) = user_upload_file(&account, peer_id, &file_path, caption.as_deref())?;
            mind::println!("tgtxt: uploaded '{file_path}' as #{mid} to peer {peer_id} (doc={doc_spec})");
            Ok(())
        }
        UserCommand::Download { doc_spec, dest_path } => {
            let account = resolve_active_account(account_override)?;
            let written = user_download_file(&account, &doc_spec, &dest_path)?;
            mind::println!("tgtxt: downloaded {written} bytes via MTProto to {dest_path}");
            Ok(())
        }
        UserCommand::Read => {
            let account = resolve_active_account(account_override)?;
            let fresh = user_poll_difference(&account)?;
            if fresh.is_empty() {
                mind::println!("(no new MTProto updates)");
            } else {
                for (cid, m) in &fresh {
                    mind::println!("{}", format_stored_line(*cid, m));
                }
            }
            Ok(())
        }
        UserCommand::Wait {
            peer_filter,
            timeout_s,
        } => {
            let account = resolve_active_account(account_override)?;
            let deadline = now_ms() + (timeout_s as usize) * 1000;
            loop {
                let fresh = user_poll_difference(&account)?;
                for (cid, m) in fresh {
                    if peer_filter.is_some_and(|want| want != cid) {
                        continue;
                    }
                    mind::println!("{}", format_stored_line(cid, &m));
                    return Ok(());
                }
                if now_ms() >= deadline {
                    return Err(Fail(
                        EXIT_TIMEOUT,
                        format!("timed out after {timeout_s} s waiting for MTProto update"),
                    ));
                }
                mind::time::sleep(500);
            }
        }
    }
}
