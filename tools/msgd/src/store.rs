//! Crash-safe append-only store and per-conversation binary index for `tools/msgd` (950-COM-0002).
//!
//! Layout under `<DATA_DIR>/`:
//! - `meta.log`: framed append-only records for invitations, accounts, contacts, rooms and watermarks.
//! - `conversations/<stem>.log`: framed append-only message records per conversation, ordered by server `seq`.
//! - `conversations/<stem>.idx`: 24-byte fixed binary index entries (`IDX2`, `seq`, `offset`, `frame_len`) into `.log`.
//!
//! Each framed `.log` record is `[b"MMP2" (4)][len: u32 LE (4)][sha256_prefix (8)][utf8_json (len)][b'\n' (1)]`.
//! Superseded `MMP1` files are refused explicitly by name (`MC-12.4`). `conversations/<stem>.log` holds only opaque
//! `mmp::e2ee::CipherEnvelope` records that `msgd` cannot decrypt (`950` §4).

use crate::config::{Config, NO_EXPIRY_S};
use mmp::e2ee::{PublicBundle, AEAD_TAG_LEN};
use mmp::json::{self, Value, Writer};
use mmp::sign::{check_public_key, verify_challenge};
use mmp::wire::*;
use mmp::{
    conversation_id, hex, parse_hex32, validate_account_name, validate_client_id, validate_conversation_id,
    validate_invite_token, validate_room_name, Target, CONTACTS_MAX, EVENTS_BATCH_MAX, HISTORY_PAGE_MAX,
    MAX_FILE_CIPHER_BYTES, MAX_FILE_PLAIN_BYTES, MIN_FILE_CIPHER_BYTES, ROOM_MEMBERS_MAX,
};
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet, HashMap, VecDeque};
use std::fs::{self, File, OpenOptions};
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};

const FRAME_MAGIC: &[u8; 4] = b"MMP2";
const LEGACY_FRAME_MAGIC: &[u8; 4] = b"MMP1";
const FRAME_OVERHEAD: usize = 17; // 4 magic + 4 len + 8 sha256 tag + 1 trailing '\n'
const FRAME_MAX_PAYLOAD: usize = 32 * 1024;
const IDX_MAGIC: &[u8; 4] = b"IDX2";
const IDX_ENTRY_LEN: usize = 24; // 4 magic + 8 seq + 8 offset + 4 frame_len

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Refusal {
    pub status: u16,
    pub code: &'static str,
    pub detail: String,
    pub retry_after_s: Option<u64>,
}

impl Refusal {
    pub fn bad(detail: impl Into<String>) -> Self {
        Self { status: 400, code: "bad_request", detail: detail.into(), retry_after_s: None }
    }
    pub fn unauthorized(detail: impl Into<String>) -> Self {
        Self { status: 401, code: "unauthorized", detail: detail.into(), retry_after_s: None }
    }
    pub fn forbidden(code: &'static str, detail: impl Into<String>) -> Self {
        Self { status: 403, code, detail: detail.into(), retry_after_s: None }
    }
    pub fn not_found(detail: impl Into<String>) -> Self {
        Self { status: 404, code: "not_found", detail: detail.into(), retry_after_s: None }
    }
    pub fn conflict(detail: impl Into<String>) -> Self {
        Self { status: 409, code: "conflict", detail: detail.into(), retry_after_s: None }
    }
    pub fn limit(code: &'static str, detail: impl Into<String>, retry_after_s: u64) -> Self {
        Self { status: 429, code, detail: detail.into(), retry_after_s: Some(retry_after_s.max(1)) }
    }

    pub fn to_wire(&self) -> ErrorResponse {
        ErrorResponse {
            error: self.code.into(),
            detail: self.detail.clone(),
            retry_after_s: self.retry_after_s,
        }
    }
}

#[derive(Clone, Debug)]
pub struct InviteRecord {
    pub token: String,
    pub max_uses: u64,
    pub used: u64,
    pub expires_s: u64,
    pub created_s: u64,
}

#[derive(Clone, Debug)]
pub struct AccountRecord {
    pub bundle: PublicBundle,
    pub created_s: u64,
    pub contacts: BTreeSet<String>,
}

#[derive(Clone, Debug)]
struct WatermarkState {
    delivered_seq: u64,
    read_seq: u64,
    delivered_at_s: u64,
}

#[derive(Clone, Debug)]
struct ConversationState {
    next_seq: u64,
    messages: Vec<StoredMessage>,
    by_client_id: HashMap<(String, String), usize>, // (sender, client_id) -> index in `messages`
    marks: BTreeMap<String, WatermarkState>,
}

impl Default for ConversationState {
    fn default() -> Self {
        Self {
            next_seq: 1,
            messages: Vec::new(),
            by_client_id: HashMap::new(),
            marks: BTreeMap::new(),
        }
    }
}

#[derive(Clone, Debug)]
struct PendingChallenge {
    account: String,
    challenge: [u8; 32],
    expires_s: u64,
}

#[derive(Clone, Debug)]
struct ActiveSession {
    account: String,
    expires_s: u64,
}

#[derive(Clone, Debug)]
struct BlobRecord {
    uploader: String,
    size: u64,
    created_s: u64,
}

#[derive(Default)]
struct AccountUsage {
    msg_times_s: VecDeque<u64>,
    byte_entries: VecDeque<(u64, u64)>, // (timestamp_s, bytes)
}

pub struct Store {
    root: PathBuf,
    conv_dir: PathBuf,
    blobs_dir: PathBuf,
    meta_path: PathBuf,
    pub config: Config,
    invites: HashMap<String, InviteRecord>,
    accounts: BTreeMap<String, AccountRecord>,
    rooms: BTreeMap<String, RoomInfo>,
    conversations: BTreeMap<String, ConversationState>,
    blobs: BTreeMap<[u8; 32], BlobRecord>,
    events: Vec<EventItem>,
    next_event_id: u64,
    challenges: HashMap<[u8; 16], PendingChallenge>,
    sessions: HashMap<[u8; 32], ActiveSession>,
    usage: HashMap<String, AccountUsage>,
    pub recovered_cuts: usize,
}

pub fn frame_record(payload: &str) -> Vec<u8> {
    let bytes = payload.as_bytes();
    let len = bytes.len() as u32;
    let digest = Sha256::digest(bytes);
    let mut out = Vec::with_capacity(FRAME_OVERHEAD + bytes.len());
    out.extend_from_slice(FRAME_MAGIC);
    out.extend_from_slice(&len.to_le_bytes());
    out.extend_from_slice(&digest[..8]);
    out.extend_from_slice(bytes);
    out.push(b'\n');
    out
}

pub fn encode_idx_entry(seq: u64, offset: u64, frame_len: u32) -> [u8; IDX_ENTRY_LEN] {
    let mut out = [0u8; IDX_ENTRY_LEN];
    out[..4].copy_from_slice(IDX_MAGIC);
    out[4..12].copy_from_slice(&seq.to_le_bytes());
    out[12..20].copy_from_slice(&offset.to_le_bytes());
    out[20..24].copy_from_slice(&frame_len.to_le_bytes());
    out
}

fn decode_idx_entry(raw: &[u8]) -> Option<(u64, u64, u32)> {
    if raw.len() != IDX_ENTRY_LEN || &raw[..4] != IDX_MAGIC {
        return None;
    }
    let seq = u64::from_le_bytes(raw[4..12].try_into().ok()?);
    let offset = u64::from_le_bytes(raw[12..20].try_into().ok()?);
    let len = u32::from_le_bytes(raw[20..24].try_into().ok()?);
    Some((seq, offset, len))
}

/// Scans `path` frame by frame; if an incomplete or damaged tail write is found at `pos < file_len`, truncates the file
/// to `pos` and syncs it, returning `(valid_frames, was_cut)` where each frame is `(offset, frame_len, payload)`.
fn recover_framed_file(path: &Path) -> Result<(Vec<(u64, u32, String)>, bool), String> {
    if !path.exists() {
        return Ok((Vec::new(), false));
    }
    let bytes = fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?;
    if bytes.len() >= 4 && &bytes[..4] == LEGACY_FRAME_MAGIC {
        return Err(format!(
            "{}: MMP1 store format is superseded by MMP2 (MC-12.4)",
            path.display()
        ));
    }
    let mut pos = 0usize;
    let mut out = Vec::new();
    let mut cut = false;
    while pos < bytes.len() {
        if pos + FRAME_OVERHEAD > bytes.len() || &bytes[pos..pos + 4] != FRAME_MAGIC {
            cut = true;
            break;
        }
        let len = u32::from_le_bytes(bytes[pos + 4..pos + 8].try_into().unwrap()) as usize;
        if len > FRAME_MAX_PAYLOAD || pos + FRAME_OVERHEAD + len > bytes.len() {
            cut = true;
            break;
        }
        let tag = &bytes[pos + 8..pos + 16];
        let payload_bytes = &bytes[pos + 16..pos + 16 + len];
        let trailer = bytes[pos + 16 + len];
        let digest = Sha256::digest(payload_bytes);
        let Ok(payload) = std::str::from_utf8(payload_bytes) else {
            cut = true;
            break;
        };
        if trailer != b'\n' || &digest[..8] != tag || json::parse(payload).is_err() {
            cut = true;
            break;
        }
        let frame_len = (FRAME_OVERHEAD + len) as u32;
        out.push((pos as u64, frame_len, payload.to_string()));
        pos += FRAME_OVERHEAD + len;
    }
    if cut {
        let f = OpenOptions::new()
            .write(true)
            .open(path)
            .map_err(|e| format!("{}: {e}", path.display()))?;
        f.set_len(pos as u64).map_err(|e| format!("{}: truncate: {e}", path.display()))?;
        f.sync_all().map_err(|e| format!("{}: sync: {e}", path.display()))?;
    }
    Ok((out, cut))
}

fn append_frame(path: &Path, payload: &str) -> Result<(u64, u32), String> {
    let frame = frame_record(payload);
    let mut f = OpenOptions::new()
        .create(true)
        .read(true)
        .append(true)
        .open(path)
        .map_err(|e| format!("{}: {e}", path.display()))?;
    let offset = f.seek(SeekFrom::End(0)).map_err(|e| format!("{}: seek: {e}", path.display()))?;
    f.write_all(&frame).map_err(|e| format!("{}: write: {e}", path.display()))?;
    f.sync_all().map_err(|e| format!("{}: sync: {e}", path.display()))?;
    Ok((offset, frame.len() as u32))
}

/// Bijective file stem for a validated conversation ID (`"dm:a:b"` -> `"dm.a.b"`, `"#ops"` -> `"room.ops"`).
/// Account and room names contain only `[a-z0-9_-]`, never `.`, so stems never collide.
pub fn conversation_stem(conv: &str) -> Result<String, String> {
    validate_conversation_id(conv).map_err(|e| e.to_string())?;
    if let Some(room) = conv.strip_prefix('#') {
        Ok(format!("room.{room}"))
    } else if let Some(rest) = conv.strip_prefix("dm:") {
        let (a, b) = rest.split_once(':').ok_or_else(|| String::from("invalid dm conversation"))?;
        Ok(format!("dm.{a}.{b}"))
    } else {
        Err(String::from("invalid conversation"))
    }
}

fn fill_random(out: &mut [u8]) -> Result<(), String> {
    File::open("/dev/urandom")
        .and_then(|mut f| f.read_exact(out))
        .map_err(|e| format!("/dev/urandom: {e}"))
}

impl Store {
    pub fn open(root: &Path, config: Config) -> Result<Self, String> {
        let conv_dir = root.join("conversations");
        let blobs_dir = root.join("blobs");
        fs::create_dir_all(&conv_dir).map_err(|e| format!("{}: {e}", conv_dir.display()))?;
        fs::create_dir_all(&blobs_dir).map_err(|e| format!("{}: {e}", blobs_dir.display()))?;
        let meta_path = root.join("meta.log");

        let mut store = Self {
            root: root.to_path_buf(),
            conv_dir,
            blobs_dir,
            meta_path,
            config,
            invites: HashMap::new(),
            accounts: BTreeMap::new(),
            rooms: BTreeMap::new(),
            conversations: BTreeMap::new(),
            blobs: BTreeMap::new(),
            events: Vec::new(),
            next_event_id: 1,
            challenges: HashMap::new(),
            sessions: HashMap::new(),
            usage: HashMap::new(),
            recovered_cuts: 0,
        };
        store.replay()?;
        Ok(store)
    }

    fn blob_path(&self, sha256: &[u8; 32]) -> PathBuf {
        self.blobs_dir.join(format!("{}.blob", hex(sha256)))
    }

    fn replay(&mut self) -> Result<(), String> {
        let (meta_frames, meta_cut) = recover_framed_file(&self.meta_path)?;
        if meta_cut {
            self.recovered_cuts += 1;
        }
        let mut all_events: Vec<EventItem> = Vec::new();
        let mut max_event_id = 0u64;

        // Seed operator-configured invites before replaying meta.log so `register` records count uses across restarts.
        for seed in &self.config.seed_invites {
            self.invites.insert(
                seed.token.clone(),
                InviteRecord {
                    token: seed.token.clone(),
                    max_uses: seed.max_uses,
                    used: 0,
                    expires_s: seed.expires_s,
                    created_s: 0,
                },
            );
        }

        for (_, _, payload) in meta_frames {
            let v = json::parse(&payload).map_err(|e| format!("meta.log JSON: {e:?}"))?;
            let op = v.get("op").and_then(Value::as_str).ok_or("meta.log missing op")?;
            match op {
                "invite_add" => {
                    let token = v.get("token").and_then(Value::as_str).ok_or("meta invite token")?.to_string();
                    let max_uses = v.get("max_uses").and_then(Value::as_u64).ok_or("meta invite max_uses")?;
                    let expires_s = v.get("expires_s").and_then(Value::as_u64).ok_or("meta invite expires_s")?;
                    let created_s = v.get("created_s").and_then(Value::as_u64).unwrap_or(0);
                    self.invites.insert(
                        token.clone(),
                        InviteRecord { token, max_uses, used: 0, expires_s, created_s },
                    );
                }
                "register" => {
                    let bundle = decode_public_bundle_fields(&v)
                        .map_err(|e| format!("meta register bundle: {e}"))?;
                    let invite = v.get("invite").and_then(Value::as_str).unwrap_or("");
                    let created_s = v.get("created_s").and_then(Value::as_u64).unwrap_or(0);
                    if let Some(inv) = self.invites.get_mut(invite) {
                        inv.used = inv.used.saturating_add(1);
                    }
                    self.accounts.insert(
                        bundle.account.clone(),
                        AccountRecord {
                            bundle,
                            created_s,
                            contacts: BTreeSet::new(),
                        },
                    );
                }
                "contact_add" => {
                    let account = v.get("account").and_then(Value::as_str).ok_or("meta contact account")?;
                    let contact = v.get("contact").and_then(Value::as_str).ok_or("meta contact")?.to_string();
                    if let Some(acc) = self.accounts.get_mut(account) {
                        acc.contacts.insert(contact);
                    }
                }
                "room_create" | "room_update" => {
                    let mut info = RoomInfo::from_item_value(&v).map_err(|e| format!("meta room: {e}"))?;
                    info.member_bundles = info
                        .members
                        .iter()
                        .filter_map(|m| self.accounts.get(m).map(|a| a.bundle.clone()))
                        .collect();
                    self.rooms.insert(info.room.clone(), info);
                }
                "mark" => {
                    let mark = MarkUpdate::from_value(&v).map_err(|e| format!("meta mark: {e}"))?;
                    max_event_id = max_event_id.max(mark.event_id);
                    let conv = self.conversations.entry(mark.conversation.clone()).or_default();
                    let wm = conv.marks.entry(mark.by.clone()).or_insert(WatermarkState {
                        delivered_seq: 0,
                        read_seq: 0,
                        delivered_at_s: 0,
                    });
                    if mark.up_to_seq > wm.delivered_seq {
                        wm.delivered_seq = mark.up_to_seq;
                        wm.delivered_at_s = mark.timestamp_s;
                    }
                    if mark.kind == MarkKind::Read && mark.up_to_seq > wm.read_seq {
                        wm.read_seq = mark.up_to_seq;
                    }
                    all_events.push(EventItem::Mark(mark));
                }
                "blob_put" => {
                    let sha_s = v.get("sha256").and_then(Value::as_str).ok_or("meta blob sha256")?;
                    let sha = parse_hex32(sha_s).ok_or("meta blob invalid sha256")?;
                    let size = v.get("size").and_then(Value::as_u64).ok_or("meta blob size")?;
                    let uploader = v
                        .get("uploader")
                        .and_then(Value::as_str)
                        .unwrap_or("")
                        .to_string();
                    let created_s = v.get("created_s").and_then(Value::as_u64).unwrap_or(0);
                    self.blobs.insert(
                        sha,
                        BlobRecord {
                            uploader,
                            size,
                            created_s,
                        },
                    );
                }
                other => return Err(format!("meta.log unknown op '{other}'")),
            }
        }

        // Recover per-conversation logs and reconcile their binary .idx files.
        let mut entries: Vec<PathBuf> = fs::read_dir(&self.conv_dir)
            .map_err(|e| format!("{}: {e}", self.conv_dir.display()))?
            .filter_map(|e| e.ok().map(|d| d.path()))
            .collect();
        entries.sort();

        for path in &entries {
            if path.extension().and_then(|s| s.to_str()) == Some("tmp") {
                let _ = fs::remove_file(path);
            }
        }

        for path in entries {
            if path.extension().and_then(|s| s.to_str()) != Some("log") {
                continue;
            }
            let (frames, was_cut) = recover_framed_file(&path)?;
            if was_cut {
                self.recovered_cuts += 1;
            }
            let idx_path = path.with_extension("idx");
            let mut expected_idx = Vec::with_capacity(frames.len() * IDX_ENTRY_LEN);
            let mut prev_seq = 0u64;
            let mut conv_name: Option<String> = None;

            for (offset, frame_len, payload) in frames {
                let v = json::parse(&payload).map_err(|e| format!("{}: {e:?}", path.display()))?;
                let msg = StoredMessage::from_value(&v).map_err(|e| format!("{}: {e}", path.display()))?;
                if let Some(existing) = &conv_name {
                    if existing != &msg.conversation {
                        return Err(format!("{}: mixed conversations in log", path.display()));
                    }
                } else {
                    conv_name = Some(msg.conversation.clone());
                }
                if msg.seq <= prev_seq {
                    return Err(format!("{}: non-monotonic seq {} after {}", path.display(), msg.seq, prev_seq));
                }
                prev_seq = msg.seq;
                max_event_id = max_event_id.max(msg.event_id);
                expected_idx.extend_from_slice(&encode_idx_entry(msg.seq, offset, frame_len));

                let conv = self.conversations.entry(msg.conversation.clone()).or_default();
                let slot = conv.messages.len();
                conv.by_client_id.insert((msg.from.clone(), msg.client_id.clone()), slot);
                conv.next_seq = msg.seq + 1;
                conv.messages.push(msg.clone());
                all_events.push(EventItem::Message(msg));
            }

            let current_idx = fs::read(&idx_path).unwrap_or_default();
            if current_idx != expected_idx {
                if current_idx.len() != expected_idx.len() && idx_path.exists() {
                    self.recovered_cuts += 1;
                }
                Self::write_atomic(&idx_path, &expected_idx)?;
            }
        }

        all_events.sort_by_key(|e| e.event_id());
        self.events = all_events;
        self.next_event_id = max_event_id + 1;

        // Recover `blobs/`: purge interrupted `*.tmp` writes and verify every `*.blob` matches its SHA-256 & bounds.
        let mut blob_entries: Vec<PathBuf> = fs::read_dir(&self.blobs_dir)
            .map_err(|e| format!("{}: {e}", self.blobs_dir.display()))?
            .filter_map(|e| e.ok().map(|d| d.path()))
            .collect();
        blob_entries.sort();
        for bpath in blob_entries {
            let ext = bpath.extension().and_then(|s| s.to_str());
            if ext == Some("tmp") {
                let _ = fs::remove_file(&bpath);
                self.recovered_cuts += 1;
                continue;
            }
            if ext != Some("blob") {
                continue;
            }
            let stem_ok = bpath
                .file_stem()
                .and_then(|s| s.to_str())
                .and_then(parse_hex32);
            let Some(expected_sha) = stem_ok else {
                let _ = fs::remove_file(&bpath);
                self.recovered_cuts += 1;
                continue;
            };
            let bytes = fs::read(&bpath).unwrap_or_default();
            let actual_sha: [u8; 32] = Sha256::digest(&bytes).into();
            if !(MIN_FILE_CIPHER_BYTES..=MAX_FILE_CIPHER_BYTES).contains(&bytes.len())
                || actual_sha != expected_sha
            {
                let _ = fs::remove_file(&bpath);
                self.blobs.remove(&expected_sha);
                self.recovered_cuts += 1;
                continue;
            }
            self.blobs.entry(expected_sha).or_insert(BlobRecord {
                uploader: String::new(),
                size: bytes.len() as u64,
                created_s: 0,
            });
        }
        let existing_paths: Vec<[u8; 32]> = self
            .blobs
            .keys()
            .copied()
            .filter(|sha| !self.blob_path(sha).exists())
            .collect();
        for missing in existing_paths {
            self.blobs.remove(&missing);
        }

        Ok(())
    }

    fn write_atomic(path: &Path, bytes: &[u8]) -> Result<(), String> {
        let tmp = path.with_extension("tmp");
        {
            let mut f = File::create(&tmp).map_err(|e| format!("{}: {e}", tmp.display()))?;
            f.write_all(bytes).map_err(|e| format!("{}: {e}", tmp.display()))?;
            f.sync_all().map_err(|e| format!("{}: {e}", tmp.display()))?;
        }
        fs::rename(&tmp, path).map_err(|e| format!("rename {} -> {}: {e}", tmp.display(), path.display()))
    }

    pub fn account_count(&self) -> usize { self.accounts.len() }
    pub fn conversation_count(&self) -> usize { self.conversations.len() }
    pub fn blob_count(&self) -> usize { self.blobs.len() }
    pub fn last_event_id(&self) -> u64 { self.next_event_id.saturating_sub(1) }
    pub fn root(&self) -> &Path { &self.root }

    /// Stores an opaque E2EE ciphertext blob (`17..=262_160` B, <= 256 KiB plaintext) atomically after verifying
    /// `Sha256(ciphertext) == expected_sha256`, deduplicating identical repeats (`MC-6.6`) and enforcing quotas.
    pub fn put_blob(
        &mut self,
        now_s: u64,
        uploader: &str,
        expected_sha256: &[u8; 32],
        ciphertext: &[u8],
    ) -> Result<BlobPutResponse, Refusal> {
        validate_account_name(uploader).map_err(|e| Refusal::bad(e.to_string()))?;
        if !self.accounts.contains_key(uploader) {
            return Err(Refusal::unauthorized("unknown account"));
        }
        if ciphertext.len() < MIN_FILE_CIPHER_BYTES {
            return Err(Refusal::bad("encrypted blob is empty or shorter than AEAD tag"));
        }
        if ciphertext.len() > MAX_FILE_CIPHER_BYTES {
            let plain_len = ciphertext.len() - AEAD_TAG_LEN;
            return Err(Refusal {
                status: 413,
                code: "too_large",
                detail: format!(
                    "file is {plain_len} bytes, over the {MAX_FILE_PLAIN_BYTES}-byte (256 KiB) limit"
                ),
                retry_after_s: None,
            });
        }
        let actual: [u8; 32] = Sha256::digest(ciphertext).into();
        if &actual != expected_sha256 {
            return Err(Refusal::bad(
                "encrypted blob SHA-256 does not match URL digest",
            ));
        }

        let bpath = self.blob_path(expected_sha256);
        if let Some(existing) = self.blobs.get(expected_sha256) {
            if bpath.exists() {
                return Ok(BlobPutResponse {
                    blob_sha256: *expected_sha256,
                    size: existing.size,
                    duplicate: true,
                });
            }
        }

        let plain_equiv = (ciphertext.len() - AEAD_TAG_LEN) as u64;
        self.check_and_charge_rate(now_s, uploader, plain_equiv)?;

        Self::write_atomic(&bpath, ciphertext).map_err(Refusal::bad)?;
        let mut w = Writer::new();
        w.begin_object()
            .field_str("op", "blob_put")
            .field_str("sha256", &hex(expected_sha256))
            .field_u64("size", ciphertext.len() as u64)
            .field_str("uploader", uploader)
            .field_u64("created_s", now_s)
            .end_object();
        append_frame(&self.meta_path, &w.finish()).map_err(Refusal::bad)?;
        self.blobs.insert(
            *expected_sha256,
            BlobRecord {
                uploader: uploader.to_string(),
                size: ciphertext.len() as u64,
                created_s: now_s,
            },
        );
        Ok(BlobPutResponse {
            blob_sha256: *expected_sha256,
            size: ciphertext.len() as u64,
            duplicate: false,
        })
    }

    /// Reads and verifies an opaque E2EE ciphertext blob by its 32-byte SHA-256 digest (`GET /mmp/2/blobs/<sha256>`).
    pub fn get_blob(&self, sha256: &[u8; 32]) -> Result<Vec<u8>, Refusal> {
        let bpath = self.blob_path(sha256);
        if !bpath.exists() {
            return Err(Refusal::not_found("encrypted blob not found"));
        }
        let bytes = fs::read(&bpath).map_err(|e| Refusal::bad(format!("blob read failed: {e}")))?;
        let actual: [u8; 32] = Sha256::digest(&bytes).into();
        if !(MIN_FILE_CIPHER_BYTES..=MAX_FILE_CIPHER_BYTES).contains(&bytes.len()) || &actual != sha256 {
            return Err(Refusal::not_found("encrypted blob failed integrity check"));
        }
        Ok(bytes)
    }

    /// Creates and persists a new invitation token, subject to `invites_max_active`.
    pub fn create_invite(&mut self, now_s: u64, max_uses: u64, ttl_s: Option<u64>) -> Result<InviteRecord, Refusal> {
        let active = self
            .invites
            .values()
            .filter(|i| i.used < i.max_uses && now_s < i.expires_s)
            .count();
        if active >= self.config.invites_max_active {
            return Err(Refusal::limit(
                "invite_limit",
                format!("active invitation limit of {} reached", self.config.invites_max_active),
                60,
            ));
        }
        let mut raw = [0u8; 24];
        fill_random(&mut raw).map_err(Refusal::bad)?;
        let token = format!("inv_{}", hex(&raw));
        let max_uses = max_uses.max(1);
        let expires_s = ttl_s.map_or(NO_EXPIRY_S, |t| now_s.saturating_add(t).min(NO_EXPIRY_S));
        self.add_invite_token(now_s, &token, max_uses, expires_s)
    }

    pub fn add_invite_token(
        &mut self,
        now_s: u64,
        token: &str,
        max_uses: u64,
        expires_s: u64,
    ) -> Result<InviteRecord, Refusal> {
        let expires_s = expires_s.min(NO_EXPIRY_S);
        validate_invite_token(token).map_err(|e| Refusal::bad(e.to_string()))?;
        if self.invites.contains_key(token) {
            return Err(Refusal::conflict("invitation token already exists"));
        }
        let active = self
            .invites
            .values()
            .filter(|i| i.used < i.max_uses && now_s < i.expires_s)
            .count();
        if active >= self.config.invites_max_active {
            return Err(Refusal::limit(
                "invite_limit",
                format!("active invitation limit of {} reached", self.config.invites_max_active),
                60,
            ));
        }
        let mut w = Writer::new();
        w.begin_object()
            .field_str("op", "invite_add")
            .field_str("token", token)
            .field_u64("max_uses", max_uses)
            .field_u64("expires_s", expires_s)
            .field_u64("created_s", now_s)
            .end_object();
        append_frame(&self.meta_path, &w.finish()).map_err(Refusal::bad)?;
        let rec = InviteRecord {
            token: token.into(),
            max_uses,
            used: 0,
            expires_s,
            created_s: now_s,
        };
        self.invites.insert(rec.token.clone(), rec.clone());
        Ok(rec)
    }

    /// Registers a new account using an invitation token (or returns 200 idempotently if the same key bundle already registered it).
    pub fn register(&mut self, now_s: u64, req: &RegisterRequest) -> Result<(RegisterResponse, bool), Refusal> {
        req.validate().map_err(|e| Refusal::bad(e.to_string()))?;
        let acct_name = &req.bundle.account;
        if let Some(existing) = self.accounts.get(acct_name) {
            if existing.bundle == req.bundle {
                return Ok((
                    RegisterResponse {
                        bundle: existing.bundle.clone(),
                    },
                    false,
                ));
            }
            return Err(Refusal::conflict(format!(
                "account '{}' is already registered",
                acct_name
            )));
        }
        let Some(inv) = self.invites.get(&req.invite) else {
            return Err(Refusal::forbidden("invite_limit", "unknown invitation token"));
        };
        if now_s >= inv.expires_s {
            return Err(Refusal::forbidden("invite_limit", "invitation token has expired"));
        }
        if inv.used >= inv.max_uses {
            return Err(Refusal::forbidden(
                "invite_limit",
                format!("invitation token use limit ({}) reached", inv.max_uses),
            ));
        }
        let mut w = Writer::new();
        w.begin_object().field_str("op", "register");
        write_public_bundle_fields(&mut w, &req.bundle);
        w.field_str("invite", &req.invite)
            .field_u64("created_s", now_s)
            .end_object();
        append_frame(&self.meta_path, &w.finish()).map_err(Refusal::bad)?;
        if let Some(inv_mut) = self.invites.get_mut(&req.invite) {
            inv_mut.used += 1;
        }
        self.accounts.insert(
            acct_name.clone(),
            AccountRecord {
                bundle: req.bundle.clone(),
                created_s: now_s,
                contacts: BTreeSet::new(),
            },
        );
        Ok((
            RegisterResponse {
                bundle: req.bundle.clone(),
            },
            true,
        ))
    }

    /// Returns the signed `PublicBundle` of `target_account` (`GET /mmp/2/keys?account=<name>`).
    pub fn lookup_key(&self, target_account: &str) -> Result<KeyBundleResponse, Refusal> {
        validate_account_name(target_account).map_err(|e| Refusal::bad(e.to_string()))?;
        let acc = self
            .accounts
            .get(target_account)
            .ok_or_else(|| Refusal::not_found(format!("account '{target_account}' does not exist")))?;
        Ok(KeyBundleResponse {
            bundle: acc.bundle.clone(),
        })
    }

    fn prune_auth(&mut self, now_s: u64) {
        self.challenges.retain(|_, c| now_s < c.expires_s);
        self.sessions.retain(|_, s| now_s < s.expires_s);
    }

    /// Starts an Ed25519 challenge-response login for `req.account`.
    pub fn start_session(&mut self, now_s: u64, req: &SessionStartRequest) -> Result<SessionChallenge, Refusal> {
        req.validate().map_err(|e| Refusal::bad(e.to_string()))?;
        self.prune_auth(now_s);
        if !self.accounts.contains_key(&req.account) {
            return Err(Refusal::not_found(format!("unknown account '{}'", req.account)));
        }
        let active_sessions = self.sessions.values().filter(|s| s.account == req.account).count();
        if active_sessions >= self.config.sessions_per_account {
            let earliest_exp = self
                .sessions
                .values()
                .filter(|s| s.account == req.account)
                .map(|s| s.expires_s)
                .min()
                .unwrap_or(now_s + 60);
            return Err(Refusal::limit(
                "session_limit",
                format!(
                    "per-account limit of {} active sessions reached",
                    self.config.sessions_per_account
                ),
                earliest_exp.saturating_sub(now_s).max(1),
            ));
        }
        let pending = self.challenges.values().filter(|c| c.account == req.account).count();
        if pending >= self.config.sessions_per_account * 2 {
            return Err(Refusal::limit(
                "session_limit",
                format!("too many unanswered session challenges for '{}'", req.account),
                self.config.challenge_lifetime_s,
            ));
        }
        let mut challenge_id = [0u8; 16];
        let mut challenge = [0u8; 32];
        fill_random(&mut challenge_id).map_err(Refusal::bad)?;
        fill_random(&mut challenge).map_err(Refusal::bad)?;
        let expires_in_s = self.config.challenge_lifetime_s;
        self.challenges.insert(
            challenge_id,
            PendingChallenge {
                account: req.account.clone(),
                challenge,
                expires_s: now_s.saturating_add(expires_in_s),
            },
        );
        Ok(SessionChallenge { challenge_id, challenge, expires_in_s })
    }

    /// Verifies the account's Ed25519 signature over the challenge and issues a session token with stated lifetime.
    pub fn answer_session(&mut self, now_s: u64, req: &SessionAnswerRequest) -> Result<SessionToken, Refusal> {
        req.validate().map_err(|e| Refusal::bad(e.to_string()))?;
        self.prune_auth(now_s);
        let Some(ch) = self.challenges.remove(&req.challenge_id) else {
            return Err(Refusal::unauthorized("unknown or expired session challenge"));
        };
        if ch.account != req.account || now_s >= ch.expires_s {
            return Err(Refusal::unauthorized("session challenge does not match account or expired"));
        }
        let Some(acc) = self.accounts.get(&req.account) else {
            return Err(Refusal::unauthorized("unknown account"));
        };
        verify_challenge(&acc.bundle.public_key, &req.account, &ch.challenge, &req.signature)
            .map_err(|_| Refusal::unauthorized("Ed25519 challenge signature refused"))?;

        let active_sessions = self.sessions.values().filter(|s| s.account == req.account).count();
        if active_sessions >= self.config.sessions_per_account {
            return Err(Refusal::limit(
                "session_limit",
                format!(
                    "per-account limit of {} active sessions reached",
                    self.config.sessions_per_account
                ),
                60,
            ));
        }
        let mut token = [0u8; 32];
        fill_random(&mut token).map_err(Refusal::bad)?;
        let lifetime_s = self.config.session_lifetime_s;
        self.sessions.insert(
            token,
            ActiveSession {
                account: req.account.clone(),
                expires_s: now_s.saturating_add(lifetime_s),
            },
        );
        Ok(SessionToken { account: req.account.clone(), token, lifetime_s })
    }

    /// Authenticates a bearer session token, returning the account name.
    pub fn authenticate(&mut self, now_s: u64, bearer_hex: Option<&str>) -> Result<String, Refusal> {
        self.prune_auth(now_s);
        let Some(hex_str) = bearer_hex else {
            return Err(Refusal::unauthorized("missing Authorization: Bearer <token>"));
        };
        let Some(token) = parse_hex32(hex_str) else {
            return Err(Refusal::unauthorized("session token must be 64 lower-case hex digits"));
        };
        let Some(sess) = self.sessions.get(&token) else {
            return Err(Refusal::unauthorized("unknown or expired session token"));
        };
        Ok(sess.account.clone())
    }

    pub fn close_session(&mut self, now_s: u64, bearer_hex: Option<&str>) -> Result<String, Refusal> {
        self.prune_auth(now_s);
        let Some(hex_str) = bearer_hex else {
            return Err(Refusal::unauthorized("missing Authorization: Bearer <token>"));
        };
        let Some(token) = parse_hex32(hex_str) else {
            return Err(Refusal::unauthorized("session token must be 64 lower-case hex digits"));
        };
        let Some(sess) = self.sessions.remove(&token) else {
            return Err(Refusal::unauthorized("unknown or expired session token"));
        };
        Ok(sess.account)
    }

    fn conversation_members(&self, conv: &str) -> Result<Vec<String>, Refusal> {
        if let Some(room_name) = conv.strip_prefix('#') {
            let room = self
                .rooms
                .get(room_name)
                .ok_or_else(|| Refusal::not_found(format!("room '#{room_name}' does not exist")))?;
            Ok(room.members.clone())
        } else if let Some(rest) = conv.strip_prefix("dm:") {
            let (a, b) = rest.split_once(':').ok_or_else(|| Refusal::bad("invalid conversation"))?;
            if !self.accounts.contains_key(a) {
                return Err(Refusal::not_found(format!("account '{a}' does not exist")));
            }
            if !self.accounts.contains_key(b) {
                return Err(Refusal::not_found(format!("account '{b}' does not exist")));
            }
            if a == b {
                Ok(vec![a.to_string()])
            } else {
                Ok(vec![a.to_string(), b.to_string()])
            }
        } else {
            Err(Refusal::bad("invalid conversation"))
        }
    }

    fn ensure_member(&self, account: &str, conv: &str) -> Result<Vec<String>, Refusal> {
        let members = self.conversation_members(conv)?;
        if !members.iter().any(|m| m == account) {
            return Err(Refusal::forbidden("forbidden", format!("'{}' is not a member of '{}'", account, conv)));
        }
        Ok(members)
    }

    fn check_and_charge_rate(&mut self, now_s: u64, account: &str, bytes: u64) -> Result<(), Refusal> {
        let u = self.usage.entry(account.to_string()).or_default();
        while let Some(&front) = u.msg_times_s.front() {
            if now_s.saturating_sub(front) >= 60 {
                u.msg_times_s.pop_front();
            } else {
                break;
            }
        }
        while let Some(&(front_s, _)) = u.byte_entries.front() {
            if now_s.saturating_sub(front_s) >= 86_400 {
                u.byte_entries.pop_front();
            } else {
                break;
            }
        }
        if u.msg_times_s.len() as u32 >= self.config.messages_per_minute {
            let oldest = u.msg_times_s.front().copied().unwrap_or(now_s);
            let retry = 60u64.saturating_sub(now_s.saturating_sub(oldest)).max(1);
            return Err(Refusal::limit(
                "rate_limit",
                format!(
                    "per-account limit of {} messages per minute reached",
                    self.config.messages_per_minute
                ),
                retry,
            ));
        }
        let used_bytes: u64 = u.byte_entries.iter().map(|(_, b)| *b).sum();
        if used_bytes.saturating_add(bytes) > self.config.bytes_per_day {
            let oldest = u.byte_entries.front().map(|(t, _)| *t).unwrap_or(now_s);
            let retry = 86_400u64.saturating_sub(now_s.saturating_sub(oldest)).max(1);
            return Err(Refusal::limit(
                "byte_limit",
                format!("per-account limit of {} bytes per day reached", self.config.bytes_per_day),
                retry,
            ));
        }
        u.msg_times_s.push_back(now_s);
        u.byte_entries.push_back((now_s, bytes));
        Ok(())
    }

    /// Appends an opaque E2EE envelope to its conversation store and index, or deduplicates `(sender, client_id)` (`MC-6.6`).
    pub fn send_message(
        &mut self,
        now_s: u64,
        sender: &str,
        req: &SendMessageRequest,
    ) -> Result<SendMessageResponse, Refusal> {
        validate_account_name(sender).map_err(|e| Refusal::bad(e.to_string()))?;
        validate_client_id(&req.client_id).map_err(|e| Refusal::bad(e.to_string()))?;
        req.envelope
            .validate_for_target(&req.to)
            .map_err(|e| Refusal::bad(e.to_string()))?;
        let conv_id = conversation_id(sender, &req.to).map_err(|e| Refusal::bad(e.to_string()))?;
        self.ensure_member(sender, &conv_id)?;

        // Idempotency check BEFORE rate charging so a client retry after a lost ACK does not burn quota or store twice (MC-6.6).
        if let Some(conv) = self.conversations.get(&conv_id) {
            if let Some(&slot) = conv.by_client_id.get(&(sender.to_string(), req.client_id.clone())) {
                let existing = &conv.messages[slot];
                if existing.envelope == req.envelope && existing.to == req.to {
                    return Ok(SendMessageResponse {
                        conversation: conv_id,
                        seq: existing.seq,
                        event_id: existing.event_id,
                        timestamp_s: existing.timestamp_s,
                        duplicate: true,
                    });
                }
                return Err(Refusal::conflict(
                    "client_id already used by this sender for a different message",
                ));
            }
        }

        self.check_and_charge_rate(now_s, sender, req.envelope.quota_bytes())?;

        let seq = self.conversations.get(&conv_id).map_or(1, |c| c.next_seq);
        let event_id = self.next_event_id;
        let stored = StoredMessage {
            event_id,
            conversation: conv_id.clone(),
            seq,
            from: sender.to_string(),
            to: req.to.clone(),
            client_id: req.client_id.clone(),
            envelope: req.envelope.clone(),
            timestamp_s: now_s,
        };

        let mut w = Writer::new();
        w.begin_object();
        stored.write_fields(&mut w);
        w.end_object();
        let stem = conversation_stem(&conv_id).map_err(Refusal::bad)?;
        let log_path = self.conv_dir.join(format!("{stem}.log"));
        let idx_path = self.conv_dir.join(format!("{stem}.idx"));
        let (offset, frame_len) = append_frame(&log_path, &w.finish()).map_err(Refusal::bad)?;
        {
            let mut idx_file = OpenOptions::new()
                .create(true)
                .append(true)
                .open(&idx_path)
                .map_err(|e| Refusal::bad(format!("{}: {e}", idx_path.display())))?;
            idx_file
                .write_all(&encode_idx_entry(seq, offset, frame_len))
                .map_err(|e| Refusal::bad(format!("{}: {e}", idx_path.display())))?;
            idx_file
                .sync_all()
                .map_err(|e| Refusal::bad(format!("{}: {e}", idx_path.display())))?;
        }

        self.next_event_id += 1;
        let conv = self.conversations.entry(conv_id.clone()).or_default();
        // The sender already has the message they sent.
        let sender_wm = conv.marks.entry(sender.to_string()).or_insert(WatermarkState {
            delivered_seq: 0,
            read_seq: 0,
            delivered_at_s: 0,
        });
        if seq > sender_wm.delivered_seq {
            sender_wm.delivered_seq = seq;
            sender_wm.delivered_at_s = now_s;
        }
        if seq > sender_wm.read_seq {
            sender_wm.read_seq = seq;
        }
        let slot = conv.messages.len();
        conv.by_client_id.insert((sender.to_string(), req.client_id.clone()), slot);
        conv.next_seq = seq + 1;
        conv.messages.push(stored.clone());
        self.events.push(EventItem::Message(stored));

        Ok(SendMessageResponse {
            conversation: conv_id,
            seq,
            event_id,
            timestamp_s: now_s,
            duplicate: false,
        })
    }

    /// Records a `delivered` or `read` watermark up to `req.up_to_seq`.
    pub fn record_mark(&mut self, now_s: u64, account: &str, req: &MarkRequest) -> Result<MarkResponse, Refusal> {
        req.validate().map_err(|e| Refusal::bad(e.to_string()))?;
        let conv_id = conversation_id(account, &req.peer).map_err(|e| Refusal::bad(e.to_string()))?;
        self.ensure_member(account, &conv_id)?;
        let max_seq = self
            .conversations
            .get(&conv_id)
            .map_or(0, |c| c.next_seq.saturating_sub(1));
        if req.up_to_seq > max_seq {
            return Err(Refusal::bad(format!(
                "up_to_seq {} exceeds conversation sequence {}",
                req.up_to_seq, max_seq
            )));
        }

        let conv = self.conversations.entry(conv_id.clone()).or_default();
        let current = conv.marks.get(account).cloned().unwrap_or(WatermarkState {
            delivered_seq: 0,
            read_seq: 0,
            delivered_at_s: 0,
        });
        let changed = match req.kind {
            MarkKind::Delivered => req.up_to_seq > current.delivered_seq,
            MarkKind::Read => req.up_to_seq > current.read_seq || req.up_to_seq > current.delivered_seq,
        };
        if !changed {
            return Ok(MarkResponse {
                conversation: conv_id,
                kind: req.kind,
                up_to_seq: req.up_to_seq,
                event_id: self.last_event_id(),
            });
        }

        let event_id = self.next_event_id;
        let mark = MarkUpdate {
            event_id,
            conversation: conv_id.clone(),
            by: account.to_string(),
            kind: req.kind,
            up_to_seq: req.up_to_seq,
            timestamp_s: now_s,
        };
        let mut w = Writer::new();
        w.begin_object().field_str("op", "mark");
        mark.write_fields(&mut w);
        w.end_object();
        append_frame(&self.meta_path, &w.finish()).map_err(Refusal::bad)?;

        self.next_event_id += 1;
        let conv = self.conversations.entry(conv_id.clone()).or_default();
        let wm = conv.marks.entry(account.to_string()).or_insert(WatermarkState {
            delivered_seq: 0,
            read_seq: 0,
            delivered_at_s: 0,
        });
        if req.up_to_seq > wm.delivered_seq {
            wm.delivered_seq = req.up_to_seq;
            wm.delivered_at_s = now_s;
        }
        if req.kind == MarkKind::Read && req.up_to_seq > wm.read_seq {
            wm.read_seq = req.up_to_seq;
        }
        self.events.push(EventItem::Mark(mark));

        Ok(MarkResponse {
            conversation: conv_id,
            kind: req.kind,
            up_to_seq: req.up_to_seq,
            event_id,
        })
    }

    /// Returns events visible to `account` with `event_id > after`, up to `limit` (`1..=EVENTS_BATCH_MAX`).
    pub fn events_after(&self, account: &str, after: u64, limit: usize) -> EventsBatch {
        let cap = limit.clamp(1, EVENTS_BATCH_MAX);
        let mut out = Vec::new();
        let mut last = after;
        for ev in &self.events {
            if ev.event_id() <= after {
                continue;
            }
            let conv = match ev {
                EventItem::Message(m) => &m.conversation,
                EventItem::Mark(m) => &m.conversation,
            };
            let visible = self
                .conversation_members(conv)
                .map(|m| m.iter().any(|x| x == account))
                .unwrap_or(false);
            if !visible {
                continue;
            }
            last = ev.event_id();
            out.push(ev.clone());
            if out.len() >= cap {
                break;
            }
        }
        EventsBatch { events: out, last_event_id: last }
    }

    /// Returns a conversation's history page before `before_seq` (or latest when `None`), ordered strictly by server `seq`.
    pub fn history(
        &self,
        account: &str,
        peer: &Target,
        before_seq: Option<u64>,
        limit: usize,
    ) -> Result<HistoryResponse, Refusal> {
        let conv_id = conversation_id(account, peer).map_err(|e| Refusal::bad(e.to_string()))?;
        let members = self.ensure_member(account, &conv_id)?;
        let cap = limit.clamp(1, HISTORY_PAGE_MAX);
        let Some(conv) = self.conversations.get(&conv_id) else {
            let marks = members
                .into_iter()
                .map(|m| MemberWatermark { account: m, delivered_seq: 0, read_seq: 0 })
                .collect();
            return Ok(HistoryResponse {
                conversation: conv_id,
                messages: Vec::new(),
                marks,
                has_more: false,
            });
        };
        let end = match before_seq {
            None | Some(0) => conv.messages.len(),
            Some(b) => conv.messages.partition_point(|m| m.seq < b),
        };
        let start = end.saturating_sub(cap);
        let messages = conv.messages[start..end].to_vec();
        let has_more = start > 0;
        let marks = members
            .into_iter()
            .map(|m| {
                let (d, r) = conv
                    .marks
                    .get(&m)
                    .map_or((0, 0), |wm| (wm.delivered_seq, wm.read_seq));
                MemberWatermark { account: m, delivered_seq: d, read_seq: r }
            })
            .collect();
        Ok(HistoryResponse { conversation: conv_id, messages, marks, has_more })
    }

    /// Reads one message directly from disk through `<conv>.idx` -> `<conv>.log` by server `seq` (binary search on `.idx`).
    pub fn read_indexed_message(&self, conv_id: &str, seq: u64) -> Result<Option<StoredMessage>, String> {
        let stem = conversation_stem(conv_id)?;
        let idx_path = self.conv_dir.join(format!("{stem}.idx"));
        let log_path = self.conv_dir.join(format!("{stem}.log"));
        if !idx_path.exists() || !log_path.exists() {
            return Ok(None);
        }
        let idx_bytes = fs::read(&idx_path).map_err(|e| format!("{}: {e}", idx_path.display()))?;
        if idx_bytes.len() % IDX_ENTRY_LEN != 0 {
            return Err(format!("{}: unaligned index size", idx_path.display()));
        }
        let count = idx_bytes.len() / IDX_ENTRY_LEN;
        let (mut lo, mut hi) = (0usize, count);
        let mut found = None;
        while lo < hi {
            let mid = lo + (hi - lo) / 2;
            let raw = &idx_bytes[mid * IDX_ENTRY_LEN..(mid + 1) * IDX_ENTRY_LEN];
            let (entry_seq, offset, frame_len) =
                decode_idx_entry(raw).ok_or_else(|| format!("{}: bad index entry", idx_path.display()))?;
            if entry_seq == seq {
                found = Some((offset, frame_len));
                break;
            } else if entry_seq < seq {
                lo = mid + 1;
            } else {
                hi = mid;
            }
        }
        let Some((offset, frame_len)) = found else { return Ok(None) };
        let mut f = File::open(&log_path).map_err(|e| format!("{}: {e}", log_path.display()))?;
        f.seek(SeekFrom::Start(offset)).map_err(|e| format!("{}: {e}", log_path.display()))?;
        let mut frame = vec![0u8; frame_len as usize];
        f.read_exact(&mut frame).map_err(|e| format!("{}: {e}", log_path.display()))?;
        if frame.len() < FRAME_OVERHEAD || &frame[..4] != FRAME_MAGIC || frame[frame.len() - 1] != b'\n' {
            return Err(format!("{}: corrupt frame at offset {}", log_path.display(), offset));
        }
        let len = u32::from_le_bytes(frame[4..8].try_into().unwrap()) as usize;
        if FRAME_OVERHEAD + len != frame.len() {
            return Err(format!("{}: length mismatch", log_path.display()));
        }
        let payload = &frame[16..16 + len];
        let digest = Sha256::digest(payload);
        if &digest[..8] != &frame[8..16] {
            return Err(format!("{}: sha256 tag mismatch", log_path.display()));
        }
        let text = std::str::from_utf8(payload).map_err(|_| String::from("frame not utf8"))?;
        let v = json::parse(text).map_err(|e| format!("frame json: {e:?}"))?;
        StoredMessage::from_value(&v).map(Some).map_err(|e| e.to_string())
    }

    /// Adds an existing account to `account`'s contact list.
    pub fn add_contact(&mut self, account: &str, req: &ContactAddRequest) -> Result<ContactsResponse, Refusal> {
        req.validate().map_err(|e| Refusal::bad(e.to_string()))?;
        if !self.accounts.contains_key(&req.contact) {
            return Err(Refusal::not_found(format!("account '{}' does not exist", req.contact)));
        }
        let already = self
            .accounts
            .get(account)
            .ok_or_else(|| Refusal::unauthorized("unknown account"))?
            .contacts
            .clone();
        if !already.contains(&req.contact) {
            if already.len() >= CONTACTS_MAX {
                return Err(Refusal::bad(format!("contacts limit ({CONTACTS_MAX}) reached")));
            }
            let mut w = Writer::new();
            w.begin_object()
                .field_str("op", "contact_add")
                .field_str("account", account)
                .field_str("contact", &req.contact)
                .end_object();
            append_frame(&self.meta_path, &w.finish()).map_err(Refusal::bad)?;
            if let Some(acc) = self.accounts.get_mut(account) {
                acc.contacts.insert(req.contact.clone());
            }
        }
        self.list_contacts(account)
    }

    pub fn list_contacts(&self, account: &str) -> Result<ContactsResponse, Refusal> {
        let acc = self
            .accounts
            .get(account)
            .ok_or_else(|| Refusal::unauthorized("unknown account"))?;
        let mut contacts = Vec::with_capacity(acc.contacts.len());
        for name in &acc.contacts {
            if let Some(peer) = self.accounts.get(name) {
                contacts.push(ContactEntry {
                    bundle: peer.bundle.clone(),
                });
            }
        }
        Ok(ContactsResponse { contacts })
    }

    /// Creates a room (up to 32 members, creator included) or, if called by the existing room's creator, updates its
    /// membership roster (triggering client room-key rotation). Returns `(RoomInfo, created_new)`.
    pub fn create_or_update_room(
        &mut self,
        now_s: u64,
        caller: &str,
        req: &RoomCreateRequest,
    ) -> Result<(RoomInfo, bool), Refusal> {
        validate_room_name(&req.room).map_err(|e| Refusal::bad(e.to_string()))?;
        let is_update = if let Some(existing) = self.rooms.get(&req.room) {
            if existing.creator != caller {
                return Err(Refusal::forbidden(
                    "forbidden",
                    format!("only room creator '{}' may update '#{}'", existing.creator, req.room),
                ));
            }
            true
        } else {
            false
        };
        let mut members = Vec::new();
        members.push(caller.to_string());
        for m in &req.members {
            validate_account_name(m).map_err(|e| Refusal::bad(e.to_string()))?;
            if !members.iter().any(|x| x == m) {
                members.push(m.clone());
            }
        }
        if members.len() > ROOM_MEMBERS_MAX {
            return Err(Refusal::bad(format!(
                "room exceeds maximum of {ROOM_MEMBERS_MAX} members"
            )));
        }
        let mut member_bundles = Vec::with_capacity(members.len());
        for m in &members {
            let Some(acc) = self.accounts.get(m) else {
                return Err(Refusal::not_found(format!("member account '{m}' does not exist")));
            };
            member_bundles.push(acc.bundle.clone());
        }
        let info = RoomInfo {
            room: req.room.clone(),
            creator: caller.to_string(),
            members,
            member_bundles,
        };
        info.validate().map_err(|e| Refusal::bad(e.to_string()))?;
        let mut w = Writer::new();
        w.begin_object()
            .field_str("op", if is_update { "room_update" } else { "room_create" })
            .field_str("room", &info.room)
            .field_str("creator", &info.creator)
            .field_u64("created_s", now_s)
            .key("members")
            .begin_array();
        for m in &info.members {
            w.string(m);
        }
        w.end_array().end_object();
        append_frame(&self.meta_path, &w.finish()).map_err(Refusal::bad)?;
        self.rooms.insert(info.room.clone(), info.clone());
        Ok((info, !is_update))
    }

    pub fn list_rooms(&self, account: &str) -> RoomsResponse {
        let rooms = self
            .rooms
            .values()
            .filter(|r| r.members.iter().any(|m| m == account))
            .map(|r| {
                let mut copy = r.clone();
                copy.member_bundles = copy
                    .members
                    .iter()
                    .filter_map(|m| self.accounts.get(m).map(|a| a.bundle.clone()))
                    .collect();
                copy
            })
            .collect();
        RoomsResponse { rooms }
    }

    /// Expires messages ONLY after EVERY member of the conversation has acknowledged delivery (`delivered_seq >= seq`)
    /// AND `retention_s` (30 days default) has elapsed since that delivery completed.
    pub fn sweep_retention(&mut self, now_s: u64) -> Result<usize, String> {
        let retention_s = self.config.retention_s;
        let conv_ids: Vec<String> = self.conversations.keys().cloned().collect();
        let mut removed_total = 0usize;
        let mut removed_events = BTreeSet::new();

        for conv_id in conv_ids {
            let Ok(members) = self.conversation_members(&conv_id) else { continue };
            let Some(conv) = self.conversations.get_mut(&conv_id) else { continue };
            if conv.messages.is_empty() {
                continue;
            }
            let mut survivors = Vec::with_capacity(conv.messages.len());
            for msg in &conv.messages {
                let mut all_have = true;
                let mut completed_s = msg.timestamp_s;
                for member in &members {
                    if member == &msg.from {
                        continue;
                    }
                    match conv.marks.get(member) {
                        Some(wm) if wm.delivered_seq >= msg.seq => {
                            completed_s = completed_s.max(wm.delivered_at_s);
                        }
                        _ => {
                            all_have = false;
                            break;
                        }
                    }
                }
                if all_have && now_s >= completed_s.saturating_add(retention_s) {
                    removed_total += 1;
                    removed_events.insert(msg.event_id);
                } else {
                    survivors.push(msg.clone());
                }
            }
            if survivors.len() == conv.messages.len() {
                continue;
            }
            let stem = conversation_stem(&conv_id)?;
            let log_path = self.conv_dir.join(format!("{stem}.log"));
            let idx_path = self.conv_dir.join(format!("{stem}.idx"));
            let mut new_log = Vec::new();
            let mut new_idx = Vec::with_capacity(survivors.len() * IDX_ENTRY_LEN);
            for msg in &survivors {
                let mut w = Writer::new();
                w.begin_object();
                msg.write_fields(&mut w);
                w.end_object();
                let frame = frame_record(&w.finish());
                let offset = new_log.len() as u64;
                let frame_len = frame.len() as u32;
                new_log.extend_from_slice(&frame);
                new_idx.extend_from_slice(&encode_idx_entry(msg.seq, offset, frame_len));
            }
            Self::write_atomic(&log_path, &new_log)?;
            Self::write_atomic(&idx_path, &new_idx)?;
            conv.by_client_id.clear();
            for (slot, m) in survivors.iter().enumerate() {
                conv.by_client_id.insert((m.from.clone(), m.client_id.clone()), slot);
            }
            conv.messages = survivors;
        }
        if !removed_events.is_empty() {
            self.events.retain(|ev| !removed_events.contains(&ev.event_id()));
        }

        // Sweep E2EE blobs once `retention_s` has passed since upload AND no un-expired messages from the uploader
        // within the upload window (`<= created_s + 3600`) remain waiting for offline recipients.
        let blob_keys: Vec<[u8; 32]> = self.blobs.keys().copied().collect();
        for sha in blob_keys {
            let Some(rec) = self.blobs.get(&sha).cloned() else { continue };
            if now_s < rec.created_s.saturating_add(retention_s) {
                continue;
            }
            let still_referenced = !rec.uploader.is_empty()
                && self.conversations.values().any(|conv| {
                    conv.messages.iter().any(|m| {
                        m.from == rec.uploader
                            && m.timestamp_s <= rec.created_s.saturating_add(3600)
                    })
                });
            if !still_referenced {
                let _ = fs::remove_file(self.blob_path(&sha));
                self.blobs.remove(&sha);
                removed_total += 1;
            }
        }

        let _ = check_public_key; // keeps import warning-free
        Ok(removed_total)
    }
}
