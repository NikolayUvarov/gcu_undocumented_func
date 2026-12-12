//! MTProto 2.0 encrypted session engine (`253-COM-0015`):
//! - Monotonic 4-byte-aligned `msg_id` generation and server `msg_id` parity verification (`% 4 in {1, 3}`);
//! - Content-related vs service `seq_no` numbering;
//! - MTProto 2.0 `SHA-256` `msg_key` + `AES-256-IGE` packet sealing/opening (`12..=1024` bytes random padding);
//! - `msg_container#73f1f8dc` unpacking, `rpc_result#f35c6d01` & `rpc_error#2144ca19` decoding (`FILE_MIGRATE_X`,
//!   `PHONE_MIGRATE_X`, `FLOOD_WAIT_X` structured helpers);
//! - Automatic `msgs_ack#62d6b459` tracking and automatic RPC re-queueing on `bad_server_salt#edab447b` and
//!   `bad_msg_notification#a7eff811`.

use super::crypto::{
    aes256_ige_decrypt, aes256_ige_encrypt, auth_key_fingerprint, compute_msg_key, derive_aes_key_iv, Direction,
};
use super::tl_generated::*;
use alloc::string::String;
use alloc::vec::Vec;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SessionError {
    PacketTooShort,
    WrongAuthKeyId { expected: i64, found: i64 },
    IgeDecryptFailed,
    MsgKeyMismatch,
    WrongSessionId { expected: i64, found: i64 },
    InvalidServerMsgIdParity(i64),
    InvalidInnerLength { inner_len: usize, total_len: usize },
    InvalidPaddingLength(usize),
    DuplicateServerMsgId(i64),
    Tl(TlError),
}

impl From<TlError> for SessionError {
    fn from(e: TlError) -> Self {
        Self::Tl(e)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RpcMigration {
    FileMigrate(u32),
    PhoneMigrate(u32),
    UserMigrate(u32),
    NetworkMigrate(u32),
    FloodWaitSeconds(u32),
    SessionPasswordNeeded,
}

/// Parses standard Telegram `rpc_error` messages (`FILE_MIGRATE_2`, `FLOOD_WAIT_15`, `SESSION_PASSWORD_NEEDED`, etc.).
pub fn classify_rpc_error(err: &TlRpcError) -> Option<RpcMigration> {
    let msg = err.error_message.as_str();
    if msg == "SESSION_PASSWORD_NEEDED" {
        return Some(RpcMigration::SessionPasswordNeeded);
    }
    if let Some(n) = msg.strip_prefix("FILE_MIGRATE_").and_then(|s| s.parse::<u32>().ok()) {
        return Some(RpcMigration::FileMigrate(n));
    }
    if let Some(n) = msg.strip_prefix("PHONE_MIGRATE_").and_then(|s| s.parse::<u32>().ok()) {
        return Some(RpcMigration::PhoneMigrate(n));
    }
    if let Some(n) = msg.strip_prefix("USER_MIGRATE_").and_then(|s| s.parse::<u32>().ok()) {
        return Some(RpcMigration::UserMigrate(n));
    }
    if let Some(n) = msg.strip_prefix("NETWORK_MIGRATE_").and_then(|s| s.parse::<u32>().ok()) {
        return Some(RpcMigration::NetworkMigrate(n));
    }
    if let Some(n) = msg.strip_prefix("FLOOD_WAIT_").and_then(|s| s.parse::<u32>().ok()) {
        return Some(RpcMigration::FloodWaitSeconds(n));
    }
    None
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SessionEvent {
    RpcOk { req_msg_id: i64, body: Vec<u8> },
    RpcErr { req_msg_id: i64, error: TlRpcError },
    Pong(TlPong),
    PushUpdate(Vec<u8>),
    SaltUpdated { new_salt: i64, requeued_msg_id: Option<i64> },
    TimeResynced { error_code: i32, requeued_msg_id: Option<i64> },
}

#[derive(Clone)]
struct InFlightRpc {
    current_msg_id: i64,
    original_msg_id: i64,
    payload: Vec<u8>,
}

pub struct EncryptedSession {
    auth_key: [u8; 256],
    auth_key_id: i64,
    pub server_salt: i64,
    pub session_id: i64,
    pub time_offset_s: i64,
    last_client_msg_id: i64,
    content_count: i32,
    pending_acks: Vec<i64>,
    seen_server_ids: Vec<i64>,
    in_flight: Vec<InFlightRpc>,
    retransmit_queue: Vec<i64>, // `original_msg_id`s waiting to be resent after `bad_server_salt` / `bad_msg_notification`
}

impl EncryptedSession {
    pub fn new(
        auth_key: [u8; 256],
        server_salt: i64,
        session_id: i64,
        time_offset_s: i64,
    ) -> Self {
        let (auth_key_id, _) = auth_key_fingerprint(&auth_key);
        Self {
            auth_key,
            auth_key_id,
            server_salt,
            session_id,
            time_offset_s,
            last_client_msg_id: 0,
            content_count: 0,
            pending_acks: Vec::new(),
            seen_server_ids: Vec::new(),
            in_flight: Vec::new(),
            retransmit_queue: Vec::new(),
        }
    }

    pub fn auth_key_id(&self) -> i64 {
        self.auth_key_id
    }

    pub fn pending_acks(&self) -> &[i64] {
        &self.pending_acks
    }

    pub fn has_pending_retransmits(&self) -> bool {
        !self.retransmit_queue.is_empty()
    }

    /// Monotonic client `msg_id` strictly divisible by 4 (`msg_id % 4 == 0`, MTProto 2.0 client rule).
    pub fn next_msg_id(&mut self, client_unix_time_s: u64) -> i64 {
        let adj_sec = ((client_unix_time_s as i64).saturating_add(self.time_offset_s)).max(1);
        let mut candidate = (adj_sec << 32) & !3i64;
        if candidate <= self.last_client_msg_id {
            candidate = self.last_client_msg_id + 4;
        }
        self.last_client_msg_id = candidate;
        candidate
    }

    fn next_seq_no(&mut self, content_related: bool) -> i32 {
        let base = self.content_count * 2;
        if content_related {
            self.content_count += 1;
            base + 1
        } else {
            base
        }
    }

    /// Seals one inner message with MTProto 2.0 `SHA-256` `msg_key` and `AES-256-IGE` (`12..=1024` bytes padding).
    pub fn seal_raw_packet(
        &self,
        msg_id: i64,
        seq_no: i32,
        payload: &[u8],
        random_pad_32: &[u8; 32],
    ) -> Vec<u8> {
        // Inner header is 32 bytes: `salt (8) || session_id (8) || msg_id (8) || seq_no (4) || msg_len (4)`.
        let base_len = 32 + payload.len();
        // MTProto 2.0 mandates 12..=1024 bytes of padding such that total length is divisible by 16!
        let mut pad_len = 12usize;
        let rem = (base_len + pad_len) % 16;
        if rem != 0 {
            pad_len += 16 - rem;
        }
        debug_assert!((12..=27).contains(&pad_len) && (base_len + pad_len) % 16 == 0);

        let mut plain = Vec::with_capacity(base_len + pad_len);
        plain.extend_from_slice(&self.server_salt.to_le_bytes());
        plain.extend_from_slice(&self.session_id.to_le_bytes());
        plain.extend_from_slice(&msg_id.to_le_bytes());
        plain.extend_from_slice(&seq_no.to_le_bytes());
        plain.extend_from_slice(&(payload.len() as u32).to_le_bytes());
        plain.extend_from_slice(payload);
        plain.extend_from_slice(&random_pad_32[..pad_len]);

        let msg_key = compute_msg_key(&self.auth_key, Direction::ClientToServer, &plain);
        let (aes_key, aes_iv) = derive_aes_key_iv(&self.auth_key, &msg_key, Direction::ClientToServer);
        let ciphertext = aes256_ige_encrypt(&aes_key, &aes_iv, &plain).expect("16-byte aligned");

        let mut packet = Vec::with_capacity(8 + 16 + ciphertext.len());
        packet.extend_from_slice(&self.auth_key_id.to_le_bytes());
        packet.extend_from_slice(&msg_key);
        packet.extend_from_slice(&ciphertext);
        packet
    }

    /// Prepares an encrypted content-related RPC packet, tracking it in `in_flight` so `bad_server_salt` or
    /// `bad_msg_notification` can re-send it automatically under its original request handle (`req_handle`).
    pub fn seal_rpc(
        &mut self,
        client_unix_time_s: u64,
        tl_request: &[u8],
        random_pad_32: &[u8; 32],
    ) -> (i64, Vec<u8>) {
        let msg_id = self.next_msg_id(client_unix_time_s);
        let seq_no = self.next_seq_no(true);
        self.in_flight.push(InFlightRpc {
            current_msg_id: msg_id,
            original_msg_id: msg_id,
            payload: tl_request.to_vec(),
        });
        let pkt = self.seal_raw_packet(msg_id, seq_no, tl_request, random_pad_32);
        (msg_id, pkt)
    }

    /// Seals any pending `msgs_ack` service packet (`content_related = false`), returning `None` if no acks are queued.
    pub fn flush_acks(&mut self, client_unix_time_s: u64, random_pad_32: &[u8; 32]) -> Option<Vec<u8>> {
        if self.pending_acks.is_empty() {
            return None;
        }
        let ids = core::mem::take(&mut self.pending_acks);
        let body = TlMsgsAck { msg_ids: ids }.to_bytes();
        let msg_id = self.next_msg_id(client_unix_time_s);
        let seq_no = self.next_seq_no(false);
        Some(self.seal_raw_packet(msg_id, seq_no, &body, random_pad_32))
    }

    /// Drains and re-seals all RPC calls queued for retransmission after `bad_server_salt` or `bad_msg_notification`.
    pub fn drain_retransmits(
        &mut self,
        client_unix_time_s: u64,
        random_pad_32: &[u8; 32],
    ) -> Vec<Vec<u8>> {
        let queued = core::mem::take(&mut self.retransmit_queue);
        let mut packets = Vec::with_capacity(queued.len());
        for orig_id in queued {
            let new_msg_id = self.next_msg_id(client_unix_time_s);
            let new_seq_no = self.next_seq_no(true);
            if let Some(entry) = self.in_flight.iter_mut().find(|e| e.original_msg_id == orig_id) {
                entry.current_msg_id = new_msg_id;
                let payload = entry.payload.clone();
                packets.push(self.seal_raw_packet(new_msg_id, new_seq_no, &payload, random_pad_32));
            }
        }
        packets
    }

    /// Opens and authenticates an incoming server MTProto 2.0 packet, updating salt/acks/retransmits and returning events.
    pub fn open_server_packet(&mut self, packet: &[u8], client_unix_time_s: u64) -> Result<Vec<SessionEvent>, SessionError> {
        if packet.len() < 8 + 16 + 32 || (packet.len() - 24) % 16 != 0 {
            return Err(SessionError::PacketTooShort);
        }
        let found_key_id = i64::from_le_bytes([
            packet[0], packet[1], packet[2], packet[3], packet[4], packet[5], packet[6], packet[7],
        ]);
        if found_key_id != self.auth_key_id {
            return Err(SessionError::WrongAuthKeyId {
                expected: self.auth_key_id,
                found: found_key_id,
            });
        }
        let mut msg_key = [0u8; 16];
        msg_key.copy_from_slice(&packet[8..24]);
        let ciphertext = &packet[24..];

        let (aes_key, aes_iv) = derive_aes_key_iv(&self.auth_key, &msg_key, Direction::ServerToClient);
        let plain = aes256_ige_decrypt(&aes_key, &aes_iv, ciphertext).ok_or(SessionError::IgeDecryptFailed)?;

        let expected_msg_key = compute_msg_key(&self.auth_key, Direction::ServerToClient, &plain);
        if expected_msg_key != msg_key {
            return Err(SessionError::MsgKeyMismatch);
        }

        let _salt = i64::from_le_bytes([
            plain[0], plain[1], plain[2], plain[3], plain[4], plain[5], plain[6], plain[7],
        ]);
        let found_sess = i64::from_le_bytes([
            plain[8], plain[9], plain[10], plain[11], plain[12], plain[13], plain[14], plain[15],
        ]);
        if found_sess != self.session_id {
            return Err(SessionError::WrongSessionId {
                expected: self.session_id,
                found: found_sess,
            });
        }
        let server_msg_id = i64::from_le_bytes([
            plain[16], plain[17], plain[18], plain[19], plain[20], plain[21], plain[22], plain[23],
        ]);
        let seq_no = i32::from_le_bytes([plain[24], plain[25], plain[26], plain[27]]);
        let inner_len = u32::from_le_bytes([plain[28], plain[29], plain[30], plain[31]]) as usize;

        if !matches!(server_msg_id.rem_euclid(4), 1 | 3) {
            return Err(SessionError::InvalidServerMsgIdParity(server_msg_id));
        }
        if inner_len == 0 || inner_len % 4 != 0 || 32 + inner_len > plain.len() {
            return Err(SessionError::InvalidInnerLength {
                inner_len,
                total_len: plain.len(),
            });
        }
        let pad_len = plain.len() - (32 + inner_len);
        if !(12..=1024).contains(&pad_len) {
            return Err(SessionError::InvalidPaddingLength(pad_len));
        }
        if self.seen_server_ids.contains(&server_msg_id) {
            return Err(SessionError::DuplicateServerMsgId(server_msg_id));
        }
        if self.seen_server_ids.len() >= 256 {
            self.seen_server_ids.remove(0);
        }
        self.seen_server_ids.push(server_msg_id);

        let mut events = Vec::new();
        self.process_inner_message(
            server_msg_id,
            seq_no,
            &plain[32..32 + inner_len],
            client_unix_time_s,
            &mut events,
        )?;
        Ok(events)
    }

    fn note_ack(&mut self, msg_id: i64, seq_no: i32) {
        if (seq_no & 1) == 1 && !self.pending_acks.contains(&msg_id) {
            self.pending_acks.push(msg_id);
        }
    }

    fn resolve_original_id(&mut self, current_id: i64, remove: bool) -> i64 {
        if let Some(pos) = self.in_flight.iter().position(|e| e.current_msg_id == current_id) {
            let orig = self.in_flight[pos].original_msg_id;
            if remove {
                self.in_flight.remove(pos);
            }
            orig
        } else {
            current_id
        }
    }

    fn schedule_retransmit(&mut self, bad_msg_id: i64) -> Option<i64> {
        let orig = self
            .in_flight
            .iter()
            .find(|e| e.current_msg_id == bad_msg_id)
            .map(|e| e.original_msg_id)?;
        if !self.retransmit_queue.contains(&orig) {
            self.retransmit_queue.push(orig);
        }
        Some(orig)
    }

    fn process_inner_message(
        &mut self,
        msg_id: i64,
        seq_no: i32,
        body: &[u8],
        client_unix_time_s: u64,
        events: &mut Vec<SessionEvent>,
    ) -> Result<(), SessionError> {
        self.note_ack(msg_id, seq_no);
        let mut r = TlReader::new(body);
        let ctor = r.peek_u32()?;

        match ctor {
            MSG_CONTAINER_ID => {
                let _ = r.read_u32()?;
                let count = r.read_u32()? as usize;
                if count > 256 {
                    return Err(SessionError::Tl(TlError::VectorTooLong(count)));
                }
                for _ in 0..count {
                    let item_id = r.read_i64()?;
                    if !matches!(item_id.rem_euclid(4), 1 | 3) {
                        return Err(SessionError::InvalidServerMsgIdParity(item_id));
                    }
                    let item_seq = r.read_i32()?;
                    let item_bytes = r.read_u32()? as usize;
                    if item_bytes == 0 || item_bytes % 4 != 0 {
                        return Err(SessionError::InvalidInnerLength {
                            inner_len: item_bytes,
                            total_len: body.len(),
                        });
                    }
                    let sub = r.take(item_bytes)?;
                    self.process_inner_message(item_id, item_seq, sub, client_unix_time_s, events)?;
                }
                r.finish()?;
            }
            RPC_RESULT_ID => {
                let _ = r.read_u32()?;
                let req_current_id = r.read_i64()?;
                let orig_id = self.resolve_original_id(req_current_id, true);
                let rem = r.remaining();
                if rem.len() >= 4 {
                    let inner_ctor = u32::from_le_bytes([rem[0], rem[1], rem[2], rem[3]]);
                    if inner_ctor == TlRpcError::CONSTRUCTOR_ID {
                        let err = TlRpcError::from_bytes(rem)?;
                        events.push(SessionEvent::RpcErr {
                            req_msg_id: orig_id,
                            error: err,
                        });
                        return Ok(());
                    }
                }
                events.push(SessionEvent::RpcOk {
                    req_msg_id: orig_id,
                    body: rem.to_vec(),
                });
            }
            TlBadServerSalt::CONSTRUCTOR_ID => {
                let bad = TlBadServerSalt::from_bytes(body)?;
                self.server_salt = bad.new_server_salt;
                let requeued = self.schedule_retransmit(bad.bad_msg_id);
                events.push(SessionEvent::SaltUpdated {
                    new_salt: bad.new_server_salt,
                    requeued_msg_id: requeued,
                });
            }
            TlBadMsgNotification::CONSTRUCTOR_ID => {
                let bad = TlBadMsgNotification::from_bytes(body)?;
                // Error codes 16 / 17 mean client `msg_id` clock is too low / too high -> resync from server `msg_id`!
                if matches!(bad.error_code, 16 | 17) && client_unix_time_s > 0 {
                    let srv_sec = msg_id >> 32;
                    self.time_offset_s = srv_sec - (client_unix_time_s as i64);
                }
                if matches!(bad.error_code, 32 | 33) {
                    // Sequence number out of sync -> reset content sequence on a fresh session ID if needed.
                    self.content_count = self.content_count.max(1);
                }
                let requeued = self.schedule_retransmit(bad.bad_msg_id);
                events.push(SessionEvent::TimeResynced {
                    error_code: bad.error_code,
                    requeued_msg_id: requeued,
                });
            }
            TlPong::CONSTRUCTOR_ID => {
                events.push(SessionEvent::Pong(TlPong::from_bytes(body)?));
            }
            TlMsgsAck::CONSTRUCTOR_ID => {
                let _ = TlMsgsAck::from_bytes(body)?;
            }
            _ => {
                events.push(SessionEvent::PushUpdate(body.to_vec()));
            }
        }
        Ok(())
    }
}

/// Encodes an MTProto QR login URL (`tg://login?token=<base64url_no_pad>`).
pub fn format_qr_login_url(token: &[u8]) -> String {
    const B64URL: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";
    let mut s = String::from("tg://login?token=");
    let mut i = 0;
    while i + 3 <= token.len() {
        let n = ((token[i] as u32) << 16) | ((token[i + 1] as u32) << 8) | (token[i + 2] as u32);
        s.push(B64URL[((n >> 18) & 63) as usize] as char);
        s.push(B64URL[((n >> 12) & 63) as usize] as char);
        s.push(B64URL[((n >> 6) & 63) as usize] as char);
        s.push(B64URL[(n & 63) as usize] as char);
        i += 3;
    }
    let rem = token.len() - i;
    if rem == 1 {
        let n = (token[i] as u32) << 16;
        s.push(B64URL[((n >> 18) & 63) as usize] as char);
        s.push(B64URL[((n >> 12) & 63) as usize] as char);
    } else if rem == 2 {
        let n = ((token[i] as u32) << 16) | ((token[i + 1] as u32) << 8);
        s.push(B64URL[((n >> 18) & 63) as usize] as char);
        s.push(B64URL[((n >> 12) & 63) as usize] as char);
        s.push(B64URL[((n >> 6) & 63) as usize] as char);
    }
    s
}
