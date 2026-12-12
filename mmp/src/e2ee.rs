//! `mmp/2` end-to-end encryption, signed X25519 prekeys, symmetric safety numbers, and up-to-32-member room sender keys
//! (`#![no_std]` + `alloc`, `#![forbid(unsafe_code)]`, 950-COM-0014; `issues/950-our-own-micro-messenger.md` §4).
//!
//! - **Identity & Signed Prekey:** Each account holds a 32-byte Ed25519 signing key and a 32-byte static X25519 secret
//!   in `keystore` (`000-NET-0045`). The X25519 public key is signed under `"mmp/2 x25519-prekey\n<account>\n<ed25519_pk><x25519_pk>"`
//!   so `msgd` cannot substitute an unverified encryption key.
//! - **Direct 2-Account E2EE (`DirectCiphertext`):** Per-message random 32-byte `content_key` seals the UTF-8 plaintext
//!   (`1..=4096` B) under `ChaCha20-Poly1305` with AAD `"mmp/2 dm\0<from>\0<to>\0<client_id>"`, wrapped to the recipient
//!   via `HKDF-SHA256(X25519(e_sk, peer_pk) || X25519(sender_sk, peer_pk))` (mutual static authentication + ephemeral
//!   per-message freshness) and to the sender via `HKDF-SHA256(X25519(e_sk, sender_pk))` so the sender can decrypt its
//!   own `/mmp/2/history` across restarts while `msgd` sees only opaque ciphertext.
//! - **Safety Numbers (`safety_number`):** Symmetric 60-digit (`12 x 5`) numeric fingerprint over both accounts'
//!   canonical `(account, ed25519_pk, x25519_pk)` tuples, identical on both sides (`safety_number(a, b) == safety_number(b, a)`).
//! - **Room E2EE (`RoomKeyDistribution` & `RoomCiphertext`, up to 32 members):** Per-sender 32-byte symmetric room key
//!   (`key_id: [u8; 8]`) bound to `roster_hash(room, members)`, wrapped individually to each member's signed X25519 key
//!   and rotated automatically whenever room membership changes.

use crate::json::{self, Value, Writer};
use crate::sign::check_public_key;
use crate::wire::validate_members;
use crate::{
    conversation_id, format_byte_size, hex, parse_hex12, parse_hex32, validate_account_name, validate_client_id,
    validate_conversation_id, validate_mime_type, validate_room_name, validate_sanitized_filename, validate_text,
    Error, Target, CIPHERTEXT_MAX, CIPHERTEXT_MIN, MAX_FILE_CIPHER_BYTES, MAX_FILE_PLAIN_BYTES, MIN_FILE_CIPHER_BYTES,
    ROOM_MEMBERS_MAX, TEXT_MAX, VERSION,
};
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;
use chacha20poly1305::aead::{AeadInPlace, KeyInit};
use chacha20poly1305::{ChaCha20Poly1305, Nonce, Tag};
use ed25519_dalek::{Signature, Signer, SigningKey};
use hkdf::Hkdf;
use sha2::{Digest, Sha256};
use x25519_dalek::{PublicKey as X25519Public, StaticSecret as X25519Secret};

pub const AEAD_TAG_LEN: usize = 16;
pub const AEAD_NONCE_LEN: usize = 12;
pub const WRAPPED_KEY_LEN: usize = 32 + AEAD_TAG_LEN; // 48 bytes
pub const ROOM_WRAPPED_PAYLOAD_LEN: usize = 8 + 16 + 32; // key_id (8) + roster_hash (16) + room_key (32) = 56
pub const ROOM_WRAPPED_BOX_LEN: usize = ROOM_WRAPPED_PAYLOAD_LEN + AEAD_TAG_LEN; // 72 bytes

const PREKEY_DOMAIN: &[u8] = b"mmp/2 x25519-prekey\n";
const SAFETY_DOMAIN: &[u8] = b"mmp/2 safety-number\n";

/// Public cryptographic identity bundle of an `mmp/2` account.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PublicBundle {
    pub account: String,
    pub public_key: [u8; 32],
    pub x25519_public: [u8; 32],
    pub x25519_sig: [u8; 64],
}

pub fn prekey_transcript(account: &str, ed25519_pk: &[u8; 32], x25519_pk: &[u8; 32]) -> Result<Vec<u8>, Error> {
    validate_account_name(account)?;
    let mut out = Vec::with_capacity(PREKEY_DOMAIN.len() + account.len() + 1 + 64);
    out.extend_from_slice(PREKEY_DOMAIN);
    out.extend_from_slice(account.as_bytes());
    out.push(b'\n');
    out.extend_from_slice(ed25519_pk);
    out.extend_from_slice(x25519_pk);
    Ok(out)
}

impl PublicBundle {
    /// Verifies account syntax, non-weak Ed25519 key, non-zero X25519 key, and strict Ed25519 prekey signature.
    pub fn verify(&self) -> Result<(), Error> {
        validate_account_name(&self.account)?;
        let vk = check_public_key(&self.public_key)?;
        if self.x25519_public.iter().all(|&b| b == 0) {
            return Err(Error::InvalidField("x25519_public"));
        }
        let msg = prekey_transcript(&self.account, &self.public_key, &self.x25519_public)?;
        let sig = Signature::from_bytes(&self.x25519_sig);
        vk.verify_strict(&msg, &sig).map_err(|_| Error::InvalidPrekeySignature)
    }

    /// SHA-256 identity digest over `(account, public_key, x25519_public)` for TOFU / key-change detection.
    pub fn identity_digest(&self) -> [u8; 32] {
        let mut h = Sha256::new();
        h.update(b"mmp/2 identity\n");
        h.update(self.account.as_bytes());
        h.update(b"\n");
        h.update(self.public_key);
        h.update(self.x25519_public);
        h.finalize().into()
    }
}

/// Private key pair of a local `mmp/2` account (`64` bytes in `keystore`: `[ed25519_seed (32) || x25519_secret (32)]`).
pub struct AccountSecrets {
    account: String,
    signing: SigningKey,
    x25519_raw: [u8; 32],
    x25519_sec: X25519Secret,
    x25519_pub: [u8; 32],
}

impl AccountSecrets {
    pub fn from_seeds(account: &str, ed25519_seed: &[u8; 32], x25519_seed: &[u8; 32]) -> Result<Self, Error> {
        validate_account_name(account)?;
        let signing = SigningKey::from_bytes(ed25519_seed);
        let x25519_sec = X25519Secret::from(*x25519_seed);
        let x25519_pub = X25519Public::from(&x25519_sec).to_bytes();
        if x25519_pub.iter().all(|&b| b == 0) {
            return Err(Error::InvalidField("x25519_public"));
        }
        Ok(Self {
            account: String::from(account),
            signing,
            x25519_raw: *x25519_seed,
            x25519_sec,
            x25519_pub,
        })
    }

    pub fn from_keystore_bytes(account: &str, bytes: &[u8; 64]) -> Result<Self, Error> {
        let mut ed = [0u8; 32];
        let mut x = [0u8; 32];
        ed.copy_from_slice(&bytes[..32]);
        x.copy_from_slice(&bytes[32..]);
        Self::from_seeds(account, &ed, &x)
    }

    pub fn to_keystore_bytes(&self) -> [u8; 64] {
        let mut out = [0u8; 64];
        out[..32].copy_from_slice(&self.signing.to_bytes());
        out[32..].copy_from_slice(&self.x25519_raw);
        out
    }

    pub fn account(&self) -> &str {
        &self.account
    }

    pub fn signing_key(&self) -> &SigningKey {
        &self.signing
    }

    pub fn ed25519_public(&self) -> [u8; 32] {
        self.signing.verifying_key().to_bytes()
    }

    pub fn x25519_public(&self) -> [u8; 32] {
        self.x25519_pub
    }

    pub fn public_bundle(&self) -> PublicBundle {
        let ed_pk = self.ed25519_public();
        let msg = prekey_transcript(&self.account, &ed_pk, &self.x25519_pub).expect("validated account");
        let sig = self.signing.sign(&msg).to_bytes();
        PublicBundle {
            account: self.account.clone(),
            public_key: ed_pk,
            x25519_public: self.x25519_pub,
            x25519_sig: sig,
        }
    }
}

/// Computes a symmetric 60-digit (`12 x 5`, `"12345-67890-..."`) safety number over two verified `PublicBundle`s.
pub fn safety_number(a: &PublicBundle, b: &PublicBundle) -> Result<String, Error> {
    a.verify()?;
    b.verify()?;
    let (first, second) = if (&a.account, &a.public_key, &a.x25519_public)
        <= (&b.account, &b.public_key, &b.x25519_public)
    {
        (a, b)
    } else {
        (b, a)
    };

    let mut material = [0u8; 64];
    for (half_idx, tag) in [b"half0".as_slice(), b"half1".as_slice()].into_iter().enumerate() {
        let mut cur = {
            let mut h = Sha256::new();
            h.update(SAFETY_DOMAIN);
            h.update(tag);
            h.update(b"\n");
            h.update(first.account.as_bytes());
            h.update(b"\0");
            h.update(first.public_key);
            h.update(first.x25519_public);
            h.update(second.account.as_bytes());
            h.update(b"\0");
            h.update(second.public_key);
            h.update(second.x25519_public);
            <[u8; 32]>::from(h.finalize())
        };
        for _ in 0..256 {
            let mut h = Sha256::new();
            h.update(cur);
            h.update(first.public_key);
            h.update(second.public_key);
            cur = h.finalize().into();
        }
        material[half_idx * 32..(half_idx + 1) * 32].copy_from_slice(&cur);
    }

    let mut out = String::with_capacity(71);
    for group in 0..12 {
        if group > 0 {
            out.push('-');
        }
        let off = group * 5;
        let val = ((material[off] as u64) << 32)
            | ((material[off + 1] as u64) << 24)
            | ((material[off + 2] as u64) << 16)
            | ((material[off + 3] as u64) << 8)
            | (material[off + 4] as u64);
        let digits = val % 100_000;
        out.push_str(&format!("{digits:05}"));
    }
    Ok(out)
}

/// Normalizes a user-supplied safety number (ignoring spaces and `-`) into canonical `XXXXX-XXXXX-...` (60 digits).
pub fn normalize_safety_number(raw: &str) -> Option<String> {
    let digits: Vec<u8> = raw
        .bytes()
        .filter(|&b| b != b'-' && !b.is_ascii_whitespace())
        .collect();
    if digits.len() != 60 || !digits.iter().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let mut out = String::with_capacity(71);
    for (idx, chunk) in digits.chunks_exact(5).enumerate() {
        if idx > 0 {
            out.push('-');
        }
        for &d in chunk {
            out.push(d as char);
        }
    }
    Some(out)
}

// ============================================================================
// AEAD & X25519 Helpers
// ============================================================================

fn aead_seal_fixed<const N: usize, const OUT: usize>(
    key: &[u8; 32],
    nonce: &[u8; 12],
    aad: &[u8],
    plain: &[u8; N],
) -> [u8; OUT] {
    debug_assert_eq!(N + AEAD_TAG_LEN, OUT);
    let cipher = ChaCha20Poly1305::new(key.into());
    let mut buf = *plain;
    let tag = cipher
        .encrypt_in_place_detached(Nonce::from_slice(nonce), aad, &mut buf)
        .expect("ChaCha20-Poly1305 fixed seal");
    let mut out = [0u8; OUT];
    out[..N].copy_from_slice(&buf);
    out[N..].copy_from_slice(tag.as_slice());
    out
}

fn aead_open_fixed<const OUT: usize, const IN: usize>(
    key: &[u8; 32],
    nonce: &[u8; 12],
    aad: &[u8],
    boxed: &[u8; IN],
) -> Result<[u8; OUT], Error> {
    debug_assert_eq!(OUT + AEAD_TAG_LEN, IN);
    let cipher = ChaCha20Poly1305::new(key.into());
    let mut buf = [0u8; OUT];
    buf.copy_from_slice(&boxed[..OUT]);
    let tag = Tag::from_slice(&boxed[OUT..]);
    cipher
        .decrypt_in_place_detached(Nonce::from_slice(nonce), aad, &mut buf, tag)
        .map_err(|_| Error::DecryptionFailed)?;
    Ok(buf)
}

fn aead_seal_vec(key: &[u8; 32], nonce: &[u8; 12], aad: &[u8], plain: &[u8]) -> Vec<u8> {
    let cipher = ChaCha20Poly1305::new(key.into());
    let mut out = Vec::with_capacity(plain.len() + AEAD_TAG_LEN);
    out.extend_from_slice(plain);
    let tag = cipher
        .encrypt_in_place_detached(Nonce::from_slice(nonce), aad, &mut out)
        .expect("ChaCha20-Poly1305 vec seal");
    out.extend_from_slice(tag.as_slice());
    out
}

fn aead_open_vec_bounded(
    key: &[u8; 32],
    nonce: &[u8; 12],
    aad: &[u8],
    ct: &[u8],
    min_len: usize,
    max_len: usize,
) -> Result<Vec<u8>, Error> {
    if ct.len() < min_len || ct.len() > max_len {
        return Err(Error::DecryptionFailed);
    }
    let body_len = ct.len() - AEAD_TAG_LEN;
    let cipher = ChaCha20Poly1305::new(key.into());
    let mut buf = ct[..body_len].to_vec();
    let tag = Tag::from_slice(&ct[body_len..]);
    cipher
        .decrypt_in_place_detached(Nonce::from_slice(nonce), aad, &mut buf, tag)
        .map_err(|_| Error::DecryptionFailed)?;
    Ok(buf)
}

fn aead_open_vec(key: &[u8; 32], nonce: &[u8; 12], aad: &[u8], ct: &[u8]) -> Result<Vec<u8>, Error> {
    aead_open_vec_bounded(key, nonce, aad, ct, CIPHERTEXT_MIN, CIPHERTEXT_MAX)
}

fn x25519_dh(secret: &X25519Secret, peer_bytes: &[u8; 32]) -> Result<[u8; 32], Error> {
    let peer = X25519Public::from(*peer_bytes);
    let shared = secret.diffie_hellman(&peer);
    if !shared.was_contributory() {
        return Err(Error::DecryptionFailed);
    }
    Ok(shared.to_bytes())
}

fn derive_key_and_nonce(salt: &[u8], ikm: &[u8], info_parts: &[&[u8]]) -> ([u8; 32], [u8; 12]) {
    let hk = Hkdf::<Sha256>::new(Some(salt), ikm);
    let mut okm = [0u8; 44];
    hk.expand_multi_info(info_parts, &mut okm)
        .expect("44-byte HKDF-SHA256 output");
    let mut k = [0u8; 32];
    let mut n = [0u8; 12];
    k.copy_from_slice(&okm[..32]);
    n.copy_from_slice(&okm[32..44]);
    (k, n)
}

fn build_dm_aad(from: &str, to: &str, client_id: &str) -> Vec<u8> {
    let mut aad = Vec::with_capacity(12 + from.len() + to.len() + client_id.len());
    aad.extend_from_slice(b"mmp/2 dm\0");
    aad.extend_from_slice(from.as_bytes());
    aad.push(0);
    aad.extend_from_slice(to.as_bytes());
    aad.push(0);
    aad.extend_from_slice(client_id.as_bytes());
    aad
}

fn build_room_msg_aad(room: &str, from: &str, client_id: &str, key_id: &[u8; 8]) -> Vec<u8> {
    let mut aad = Vec::with_capacity(28 + room.len() + from.len() + client_id.len());
    aad.extend_from_slice(b"mmp/2 room-msg\0#");
    aad.extend_from_slice(room.as_bytes());
    aad.push(0);
    aad.extend_from_slice(from.as_bytes());
    aad.push(0);
    aad.extend_from_slice(client_id.as_bytes());
    aad.push(0);
    aad.extend_from_slice(key_id);
    aad
}

fn build_blob_aad(sender: &str, conv_id: &str) -> Vec<u8> {
    let mut aad = Vec::with_capacity(14 + sender.len() + conv_id.len());
    aad.extend_from_slice(b"mmp/2-blob\0");
    aad.extend_from_slice(sender.as_bytes());
    aad.push(0);
    aad.extend_from_slice(conv_id.as_bytes());
    aad
}

const FILE_INNER_MAGIC: &[u8; 10] = b"\x00MMP2FILE\n";

/// End-to-end encrypted small-file descriptor carried INSIDE `DirectCiphertext` / `RoomCiphertext` (`950-COM-0016`).
/// Neither the filename, MIME type, file key, nor caption is ever sent in cleartext to `msgd`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FileAttachment {
    pub filename: String,
    pub mime_type: String,
    pub plain_size: usize,
    pub blob_sha256: [u8; 32],
    pub file_key: [u8; 32],
    pub file_nonce: [u8; 12],
    pub caption: String,
}

impl FileAttachment {
    pub fn validate(&self) -> Result<(), Error> {
        validate_sanitized_filename(&self.filename)?;
        validate_mime_type(&self.mime_type)?;
        if self.plain_size == 0 {
            return Err(Error::EmptyFile);
        }
        if self.plain_size > MAX_FILE_PLAIN_BYTES {
            return Err(Error::FileTooLarge(self.plain_size));
        }
        if !self.caption.is_empty() {
            validate_text(&self.caption)?;
        }
        Ok(())
    }

    pub fn summary_tag(&self) -> String {
        format!(
            "[file {}, {}, E2EE]",
            self.filename,
            format_byte_size(self.plain_size)
        )
    }

    pub fn summary_text(&self) -> String {
        if self.caption.is_empty() {
            self.summary_tag()
        } else {
            format!("{}\n{}", self.summary_tag(), self.caption)
        }
    }
}

/// Decrypted `mmp/2` message payload: UTF-8 text (`1..=4096` B) or an E2EE small-file attachment descriptor (`<=256 KiB`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum MessageContent {
    Text(String),
    File(FileAttachment),
}

impl MessageContent {
    pub fn encode_inner(&self) -> Result<Vec<u8>, Error> {
        match self {
            Self::Text(text) => {
                validate_text(text)?;
                Ok(text.as_bytes().to_vec())
            }
            Self::File(fa) => {
                fa.validate()?;
                let mut w = Writer::new();
                w.begin_object()
                    .field_str("version", VERSION)
                    .field_str("name", &fa.filename)
                    .field_str("mime", &fa.mime_type)
                    .field_u64("size", fa.plain_size as u64)
                    .field_str("sha256", &hex(&fa.blob_sha256))
                    .field_str("key", &hex(&fa.file_key))
                    .field_str("nonce", &hex(&fa.file_nonce));
                if !fa.caption.is_empty() {
                    w.field_str("caption", &fa.caption);
                }
                w.end_object();
                let json_str = w.finish();
                let total = FILE_INNER_MAGIC.len() + json_str.len();
                if total > TEXT_MAX {
                    return Err(Error::TextTooLong(total));
                }
                let mut out = Vec::with_capacity(total);
                out.extend_from_slice(FILE_INNER_MAGIC);
                out.extend_from_slice(json_str.as_bytes());
                Ok(out)
            }
        }
    }

    pub fn decode_inner(bytes: &[u8]) -> Result<Self, Error> {
        if let Some(json_bytes) = bytes.strip_prefix(FILE_INNER_MAGIC) {
            if bytes.len() > TEXT_MAX {
                return Err(Error::TextTooLong(bytes.len()));
            }
            let text = core::str::from_utf8(json_bytes).map_err(|_| Error::DecryptionFailed)?;
            let val = json::parse(text)?;
            let ver = val.get("version").and_then(Value::as_str).ok_or(Error::MissingField("version"))?;
            crate::check_version(ver)?;
            let filename = String::from(val.get("name").and_then(Value::as_str).ok_or(Error::MissingField("name"))?);
            let mime_type = String::from(val.get("mime").and_then(Value::as_str).ok_or(Error::MissingField("mime"))?);
            let size_u64 = val.get("size").and_then(Value::as_u64).ok_or(Error::MissingField("size"))?;
            let plain_size = usize::try_from(size_u64).map_err(|_| Error::InvalidField("size"))?;
            let sha_str = val.get("sha256").and_then(Value::as_str).ok_or(Error::MissingField("sha256"))?;
            let key_str = val.get("key").and_then(Value::as_str).ok_or(Error::MissingField("key"))?;
            let nonce_str = val.get("nonce").and_then(Value::as_str).ok_or(Error::MissingField("nonce"))?;
            let caption = match val.get("caption") {
                None | Some(Value::Null) => String::new(),
                Some(v) => String::from(v.as_str().ok_or(Error::InvalidField("caption"))?),
            };
            let fa = FileAttachment {
                filename,
                mime_type,
                plain_size,
                blob_sha256: parse_hex32(sha_str).ok_or(Error::InvalidHex("sha256"))?,
                file_key: parse_hex32(key_str).ok_or(Error::InvalidHex("key"))?,
                file_nonce: parse_hex12(nonce_str).ok_or(Error::InvalidHex("nonce"))?,
                caption,
            };
            fa.validate()?;
            Ok(Self::File(fa))
        } else {
            let plain = core::str::from_utf8(bytes).map_err(|_| Error::DecryptionFailed)?;
            validate_text(plain)?;
            Ok(Self::Text(String::from(plain)))
        }
    }
}

/// Encrypts a small file (`1..=262_144` bytes = 256 KiB) with `ChaCha20-Poly1305` binding `("mmp/2-blob", sender, conv_id)`
/// in AAD, returning `(ciphertext, blob_sha256)` (`950-COM-0016`).
pub fn seal_blob(
    sender: &str,
    target: &Target,
    plain: &[u8],
    file_key: &[u8; 32],
    file_nonce: &[u8; 12],
) -> Result<(Vec<u8>, [u8; 32]), Error> {
    validate_account_name(sender)?;
    let conv_id = conversation_id(sender, target)?;
    if plain.is_empty() {
        return Err(Error::EmptyFile);
    }
    if plain.len() > MAX_FILE_PLAIN_BYTES {
        return Err(Error::FileTooLarge(plain.len()));
    }
    let aad = build_blob_aad(sender, &conv_id);
    let ciphertext = aead_seal_vec(file_key, file_nonce, &aad, plain);
    let blob_sha256: [u8; 32] = Sha256::digest(&ciphertext).into();
    Ok((ciphertext, blob_sha256))
}

/// Verifies `Sha256(ciphertext) == desc.blob_sha256` AND `ChaCha20-Poly1305` AEAD tag over `("mmp/2-blob", sender, conv_id)`
/// before returning the decrypted file bytes (`1..=262_144` bytes). Tampered ciphertext returns `Err` with zero output.
pub fn open_blob(
    sender: &str,
    conv_id: &str,
    desc: &FileAttachment,
    ciphertext: &[u8],
) -> Result<Vec<u8>, Error> {
    validate_account_name(sender)?;
    validate_conversation_id(conv_id)?;
    desc.validate()?;
    if ciphertext.len() < MIN_FILE_CIPHER_BYTES || ciphertext.len() > MAX_FILE_CIPHER_BYTES {
        return Err(Error::FileTooLarge(ciphertext.len().saturating_sub(AEAD_TAG_LEN)));
    }
    if ciphertext.len() != desc.plain_size + AEAD_TAG_LEN {
        return Err(Error::DecryptionFailed);
    }
    let actual_sha: [u8; 32] = Sha256::digest(ciphertext).into();
    if actual_sha != desc.blob_sha256 {
        return Err(Error::BlobHashMismatch);
    }
    let aad = build_blob_aad(sender, conv_id);
    let plain = aead_open_vec_bounded(
        &desc.file_key,
        &desc.file_nonce,
        &aad,
        ciphertext,
        MIN_FILE_CIPHER_BYTES,
        MAX_FILE_CIPHER_BYTES,
    )?;
    if plain.len() != desc.plain_size {
        return Err(Error::DecryptionFailed);
    }
    Ok(plain)
}

// ============================================================================
// Wire Ciphertext Envelopes (Opaque to `msgd`)
// ============================================================================

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DirectCiphertext {
    pub ephem_pk: [u8; 32],
    pub nonce: [u8; 12],
    pub recipient_wrap: [u8; WRAPPED_KEY_LEN],
    pub sender_wrap: [u8; WRAPPED_KEY_LEN],
    pub ciphertext: Vec<u8>,
}

impl DirectCiphertext {
    pub fn validate(&self) -> Result<(), Error> {
        if self.ephem_pk.iter().all(|&b| b == 0) {
            return Err(Error::InvalidField("ephem_pk"));
        }
        if self.ciphertext.len() < CIPHERTEXT_MIN {
            return Err(Error::EmptyText);
        }
        if self.ciphertext.len() > CIPHERTEXT_MAX {
            return Err(Error::TextTooLong(self.ciphertext.len() - AEAD_TAG_LEN));
        }
        Ok(())
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MemberKeyWrap {
    pub account: String,
    pub wrapped_key: [u8; ROOM_WRAPPED_BOX_LEN],
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RoomKeyDistribution {
    pub ephem_pk: [u8; 32],
    pub key_id: [u8; 8],
    pub roster_hash: [u8; 16],
    pub wraps: Vec<MemberKeyWrap>,
}

impl RoomKeyDistribution {
    pub fn validate(&self) -> Result<(), Error> {
        if self.ephem_pk.iter().all(|&b| b == 0) {
            return Err(Error::InvalidField("ephem_pk"));
        }
        if self.wraps.is_empty() {
            return Err(Error::EmptyRoomMembers);
        }
        if self.wraps.len() > ROOM_MEMBERS_MAX {
            return Err(Error::TooManyRoomMembers(self.wraps.len()));
        }
        for (i, w) in self.wraps.iter().enumerate() {
            validate_account_name(&w.account)?;
            if self.wraps[..i].iter().any(|prev| prev.account == w.account) {
                return Err(Error::DuplicateRoomMember);
            }
        }
        Ok(())
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RoomCiphertext {
    pub key_id: [u8; 8],
    pub nonce: [u8; 12],
    pub ciphertext: Vec<u8>,
}

impl RoomCiphertext {
    pub fn validate(&self) -> Result<(), Error> {
        if self.ciphertext.len() < CIPHERTEXT_MIN {
            return Err(Error::EmptyText);
        }
        if self.ciphertext.len() > CIPHERTEXT_MAX {
            return Err(Error::TextTooLong(self.ciphertext.len() - AEAD_TAG_LEN));
        }
        Ok(())
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CipherEnvelope {
    Direct(DirectCiphertext),
    RoomKey(RoomKeyDistribution),
    RoomMsg(RoomCiphertext),
}

impl CipherEnvelope {
    pub fn kind_str(&self) -> &'static str {
        match self {
            Self::Direct(_) => "dm",
            Self::RoomKey(_) => "room_key",
            Self::RoomMsg(_) => "room_msg",
        }
    }

    pub fn validate_for_target(&self, to: &crate::Target) -> Result<(), Error> {
        match (self, to) {
            (Self::Direct(d), crate::Target::Account(_)) => d.validate(),
            (Self::RoomKey(rk), crate::Target::Room(_)) => rk.validate(),
            (Self::RoomMsg(rm), crate::Target::Room(_)) => rm.validate(),
            _ => Err(Error::InvalidField("envelope")),
        }
    }

    /// Accounted payload bytes for server per-day quota enforcement without reading plaintext.
    pub fn quota_bytes(&self) -> u64 {
        match self {
            Self::Direct(d) => d.ciphertext.len().saturating_sub(AEAD_TAG_LEN) as u64,
            Self::RoomKey(rk) => (rk.wraps.len() * ROOM_WRAPPED_BOX_LEN) as u64,
            Self::RoomMsg(rm) => rm.ciphertext.len().saturating_sub(AEAD_TAG_LEN) as u64,
        }
    }
}

// ============================================================================
// Direct & Room Encryption / Decryption Operations
// ============================================================================

/// Encrypts `MessageContent` (text or E2EE small-file attachment descriptor) from `sender` to `recipient`.
pub fn seal_direct_content(
    sender: &AccountSecrets,
    recipient: &PublicBundle,
    client_id: &str,
    content: &MessageContent,
    ephem_seed: &[u8; 32],
    content_key: &[u8; 32],
    nonce: &[u8; 12],
) -> Result<DirectCiphertext, Error> {
    recipient.verify()?;
    validate_client_id(client_id)?;
    let inner_bytes = content.encode_inner()?;

    let ephem_sk = X25519Secret::from(*ephem_seed);
    let ephem_pk = X25519Public::from(&ephem_sk).to_bytes();
    if ephem_pk.iter().all(|&b| b == 0) {
        return Err(Error::InvalidField("ephem_pk"));
    }

    let aad = build_dm_aad(sender.account(), &recipient.account, client_id);

    // Recipient wrap: ephemeral-static || static-static X25519.
    let dh_ephem = x25519_dh(&ephem_sk, &recipient.x25519_public)?;
    let dh_static = x25519_dh(&sender.x25519_sec, &recipient.x25519_public)?;
    let mut rec_ikm = [0u8; 64];
    rec_ikm[..32].copy_from_slice(&dh_ephem);
    rec_ikm[32..].copy_from_slice(&dh_static);
    let (rec_k, rec_n) = derive_key_and_nonce(&ephem_pk, &rec_ikm, &[b"mmp/2 dm-recipient\0", &aad]);
    let recipient_wrap = aead_seal_fixed::<32, WRAPPED_KEY_LEN>(&rec_k, &rec_n, &aad, content_key);

    // Sender self-history wrap: ephemeral-static to sender's own X25519 public key.
    let dh_self = x25519_dh(&ephem_sk, &sender.x25519_pub)?;
    let (snd_k, snd_n) = derive_key_and_nonce(&ephem_pk, &dh_self, &[b"mmp/2 dm-sender\0", &aad]);
    let sender_wrap = aead_seal_fixed::<32, WRAPPED_KEY_LEN>(&snd_k, &snd_n, &aad, content_key);

    let ciphertext = aead_seal_vec(content_key, nonce, &aad, &inner_bytes);
    Ok(DirectCiphertext {
        ephem_pk,
        nonce: *nonce,
        recipient_wrap,
        sender_wrap,
        ciphertext,
    })
}

/// Encrypts `plaintext` (`1..=4096` UTF-8 bytes) from `sender` to `recipient` using ephemeral+static X25519,
/// HKDF-SHA256, and ChaCha20-Poly1305 (`950-COM-0014`).
pub fn seal_direct(
    sender: &AccountSecrets,
    recipient: &PublicBundle,
    client_id: &str,
    plaintext: &str,
    ephem_seed: &[u8; 32],
    content_key: &[u8; 32],
    nonce: &[u8; 12],
) -> Result<DirectCiphertext, Error> {
    seal_direct_content(
        sender,
        recipient,
        client_id,
        &MessageContent::Text(String::from(plaintext)),
        ephem_seed,
        content_key,
        nonce,
    )
}

/// Decrypts and authenticates a `DirectCiphertext` into typed `MessageContent` as either recipient or sender.
pub fn open_direct_content(
    viewer: &AccountSecrets,
    sender_bundle: &PublicBundle,
    recipient_account: &str,
    client_id: &str,
    env: &DirectCiphertext,
) -> Result<MessageContent, Error> {
    sender_bundle.verify()?;
    validate_account_name(recipient_account)?;
    validate_client_id(client_id)?;
    env.validate()?;

    let aad = build_dm_aad(&sender_bundle.account, recipient_account, client_id);
    let content_key: [u8; 32] = if viewer.account() == recipient_account {
        let dh_ephem = x25519_dh(&viewer.x25519_sec, &env.ephem_pk)?;
        let dh_static = x25519_dh(&viewer.x25519_sec, &sender_bundle.x25519_public)?;
        let mut rec_ikm = [0u8; 64];
        rec_ikm[..32].copy_from_slice(&dh_ephem);
        rec_ikm[32..].copy_from_slice(&dh_static);
        let (rec_k, rec_n) =
            derive_key_and_nonce(&env.ephem_pk, &rec_ikm, &[b"mmp/2 dm-recipient\0", &aad]);
        aead_open_fixed::<32, WRAPPED_KEY_LEN>(&rec_k, &rec_n, &aad, &env.recipient_wrap)?
    } else if viewer.account() == sender_bundle.account
        && viewer.x25519_public() == sender_bundle.x25519_public
    {
        let dh_self = x25519_dh(&viewer.x25519_sec, &env.ephem_pk)?;
        let (snd_k, snd_n) =
            derive_key_and_nonce(&env.ephem_pk, &dh_self, &[b"mmp/2 dm-sender\0", &aad]);
        aead_open_fixed::<32, WRAPPED_KEY_LEN>(&snd_k, &snd_n, &aad, &env.sender_wrap)?
    } else {
        return Err(Error::DecryptionFailed);
    };

    let plain_bytes = aead_open_vec(&content_key, &env.nonce, &aad, &env.ciphertext)?;
    MessageContent::decode_inner(&plain_bytes)
}

/// Decrypts and authenticates a `DirectCiphertext` as either the intended recipient or the original sender.
pub fn open_direct(
    viewer: &AccountSecrets,
    sender_bundle: &PublicBundle,
    recipient_account: &str,
    client_id: &str,
    env: &DirectCiphertext,
) -> Result<String, Error> {
    match open_direct_content(viewer, sender_bundle, recipient_account, client_id, env)? {
        MessageContent::Text(t) => Ok(t),
        MessageContent::File(fa) => Ok(fa.summary_text()),
    }
}

/// Computes the canonical 16-byte SHA-256 membership digest of `#room`'s member list (`1..=32` unique accounts).
pub fn roster_hash(room: &str, members: &[String]) -> Result<[u8; 16], Error> {
    validate_room_name(room)?;
    validate_members(members)?;
    let mut sorted = members.to_vec();
    sorted.sort();
    let mut h = Sha256::new();
    h.update(b"mmp/2 room-roster\n#");
    h.update(room.as_bytes());
    h.update(b"\n");
    for (i, m) in sorted.iter().enumerate() {
        if i > 0 {
            h.update(b",");
        }
        h.update(m.as_bytes());
    }
    let full: [u8; 32] = h.finalize().into();
    let mut out = [0u8; 16];
    out.copy_from_slice(&full[..16]);
    Ok(out)
}

/// Wraps a sender's symmetric `room_key` (`[u8; 32]`) and `key_id` (`[u8; 8]`) individually to every member of `#room`.
pub fn seal_room_key(
    sender: &AccountSecrets,
    room: &str,
    member_bundles: &[PublicBundle],
    client_id: &str,
    key_id: &[u8; 8],
    room_key: &[u8; 32],
    ephem_seed: &[u8; 32],
) -> Result<RoomKeyDistribution, Error> {
    validate_room_name(room)?;
    validate_client_id(client_id)?;
    let names: Vec<String> = member_bundles.iter().map(|b| b.account.clone()).collect();
    let r_hash = roster_hash(room, &names)?;
    if !names.iter().any(|n| n == sender.account()) {
        return Err(Error::InvalidField("members"));
    }

    let ephem_sk = X25519Secret::from(*ephem_seed);
    let ephem_pk = X25519Public::from(&ephem_sk).to_bytes();
    if ephem_pk.iter().all(|&b| b == 0) {
        return Err(Error::InvalidField("ephem_pk"));
    }

    let mut payload = [0u8; ROOM_WRAPPED_PAYLOAD_LEN];
    payload[..8].copy_from_slice(key_id);
    payload[8..24].copy_from_slice(&r_hash);
    payload[24..56].copy_from_slice(room_key);

    let mut wraps = Vec::with_capacity(member_bundles.len());
    for mb in member_bundles {
        mb.verify()?;
        let dh_e = x25519_dh(&ephem_sk, &mb.x25519_public)?;
        let dh_s = x25519_dh(&sender.x25519_sec, &mb.x25519_public)?;
        let mut ikm = [0u8; 64];
        ikm[..32].copy_from_slice(&dh_e);
        ikm[32..].copy_from_slice(&dh_s);

        let mut aad = Vec::with_capacity(32 + room.len() + sender.account().len() + mb.account.len() + client_id.len());
        aad.extend_from_slice(b"mmp/2 room-wrap\0#");
        aad.extend_from_slice(room.as_bytes());
        aad.push(0);
        aad.extend_from_slice(sender.account().as_bytes());
        aad.push(0);
        aad.extend_from_slice(mb.account.as_bytes());
        aad.push(0);
        aad.extend_from_slice(client_id.as_bytes());
        aad.extend_from_slice(key_id);
        aad.extend_from_slice(&r_hash);

        let (wk, wn) = derive_key_and_nonce(&ephem_pk, &ikm, &[b"mmp/2 room-wrap-kdf\0", &aad]);
        let wrapped_key =
            aead_seal_fixed::<ROOM_WRAPPED_PAYLOAD_LEN, ROOM_WRAPPED_BOX_LEN>(&wk, &wn, &aad, &payload);
        wraps.push(MemberKeyWrap {
            account: mb.account.clone(),
            wrapped_key,
        });
    }

    Ok(RoomKeyDistribution {
        ephem_pk,
        key_id: *key_id,
        roster_hash: r_hash,
        wraps,
    })
}

/// Unwraps a sender's `RoomKeyDistribution` for `member`, verifying the sender's static X25519 key and AAD.
/// Returns `(key_id, roster_hash, room_key)`.
pub fn open_room_key(
    member: &AccountSecrets,
    sender_bundle: &PublicBundle,
    room: &str,
    client_id: &str,
    dist: &RoomKeyDistribution,
) -> Result<([u8; 8], [u8; 16], [u8; 32]), Error> {
    sender_bundle.verify()?;
    validate_room_name(room)?;
    validate_client_id(client_id)?;
    dist.validate()?;

    let wrap = dist
        .wraps
        .iter()
        .find(|w| w.account == member.account())
        .ok_or(Error::DecryptionFailed)?;

    let dh_e = x25519_dh(&member.x25519_sec, &dist.ephem_pk)?;
    let dh_s = x25519_dh(&member.x25519_sec, &sender_bundle.x25519_public)?;
    let mut ikm = [0u8; 64];
    ikm[..32].copy_from_slice(&dh_e);
    ikm[32..].copy_from_slice(&dh_s);

    let mut aad = Vec::with_capacity(
        32 + room.len() + sender_bundle.account.len() + member.account().len() + client_id.len(),
    );
    aad.extend_from_slice(b"mmp/2 room-wrap\0#");
    aad.extend_from_slice(room.as_bytes());
    aad.push(0);
    aad.extend_from_slice(sender_bundle.account.as_bytes());
    aad.push(0);
    aad.extend_from_slice(member.account().as_bytes());
    aad.push(0);
    aad.extend_from_slice(client_id.as_bytes());
    aad.extend_from_slice(&dist.key_id);
    aad.extend_from_slice(&dist.roster_hash);

    let (wk, wn) = derive_key_and_nonce(&dist.ephem_pk, &ikm, &[b"mmp/2 room-wrap-kdf\0", &aad]);
    let payload = aead_open_fixed::<ROOM_WRAPPED_PAYLOAD_LEN, ROOM_WRAPPED_BOX_LEN>(
        &wk,
        &wn,
        &aad,
        &wrap.wrapped_key,
    )?;

    if &payload[..8] != &dist.key_id || &payload[8..24] != &dist.roster_hash {
        return Err(Error::DecryptionFailed);
    }
    let mut room_key = [0u8; 32];
    room_key.copy_from_slice(&payload[24..56]);
    Ok((dist.key_id, dist.roster_hash, room_key))
}

/// Encrypts `MessageContent` (text or E2EE small-file attachment descriptor) to `#room` under `room_key` (`key_id`).
pub fn seal_room_content(
    room: &str,
    sender_account: &str,
    client_id: &str,
    key_id: &[u8; 8],
    room_key: &[u8; 32],
    nonce: &[u8; 12],
    content: &MessageContent,
) -> Result<RoomCiphertext, Error> {
    validate_room_name(room)?;
    validate_account_name(sender_account)?;
    validate_client_id(client_id)?;
    let inner_bytes = content.encode_inner()?;
    let aad = build_room_msg_aad(room, sender_account, client_id, key_id);
    let ciphertext = aead_seal_vec(room_key, nonce, &aad, &inner_bytes);
    Ok(RoomCiphertext {
        key_id: *key_id,
        nonce: *nonce,
        ciphertext,
    })
}

/// Encrypts `plaintext` (`1..=4096` UTF-8 bytes) to `#room` under `sender`'s symmetric `room_key` (`key_id`).
pub fn seal_room_msg(
    room: &str,
    sender_account: &str,
    client_id: &str,
    key_id: &[u8; 8],
    room_key: &[u8; 32],
    nonce: &[u8; 12],
    plaintext: &str,
) -> Result<RoomCiphertext, Error> {
    seal_room_content(
        room,
        sender_account,
        client_id,
        key_id,
        room_key,
        nonce,
        &MessageContent::Text(String::from(plaintext)),
    )
}

/// Decrypts and authenticates a `RoomCiphertext` in `#room` from `sender_account` into typed `MessageContent`.
pub fn open_room_content(
    room: &str,
    sender_account: &str,
    client_id: &str,
    room_key: &[u8; 32],
    env: &RoomCiphertext,
) -> Result<MessageContent, Error> {
    validate_room_name(room)?;
    validate_account_name(sender_account)?;
    validate_client_id(client_id)?;
    env.validate()?;
    let aad = build_room_msg_aad(room, sender_account, client_id, &env.key_id);
    let plain_bytes = aead_open_vec(room_key, &env.nonce, &aad, &env.ciphertext)?;
    MessageContent::decode_inner(&plain_bytes)
}

/// Decrypts and authenticates a `RoomCiphertext` in `#room` from `sender_account` under `room_key` (`key_id`).
pub fn open_room_msg(
    room: &str,
    sender_account: &str,
    client_id: &str,
    room_key: &[u8; 32],
    env: &RoomCiphertext,
) -> Result<String, Error> {
    match open_room_content(room, sender_account, client_id, room_key, env)? {
        MessageContent::Text(t) => Ok(t),
        MessageContent::File(fa) => Ok(fa.summary_text()),
    }
}
