//! A program's own keys, as `keystore` uses them for it (keystore.wit 1.10, 261-NET-0143): Ed25519 signatures of an
//! OpenPGP signature's digest, and the key that wraps an OpenPGP message's session key, agreed by X25519 (RFC 9580). A
//! private key goes in once and never comes out: neither does the shared point, only what the standard derives from it.
//! No allocation, no I/O and no libmind, so its tests run on the host (`cargo test`).
#![no_std]
#![forbid(unsafe_code)]

use curve25519_dalek::montgomery::MontgomeryPoint;
use ed25519_dalek::{Signer, SigningKey};
use hmac::{Hmac, Mac};
use sha2::{Digest, Sha256};
use zeroize::Zeroize;

/// What a key is for. An Ed25519 key only signs, an X25519 key only agrees.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind { Ed25519, X25519 }

/// How a message's wrapping key is derived from the shared point.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Form {
    /// Algorithm 25, X25519 (RFC 9580, 5.1.6): HKDF-SHA256; no parameters.
    OpenPgp,
    /// Algorithm 18, ECDH with Curve25519Legacy (RFC 9580, 11.5), as version 4 keys have it: SHA-256 over the
    /// parameters, `LEGACY_LEN` bytes of which the last 20 are the subkey's fingerprint.
    OpenPgpLegacy,
}

/// Why a key is not used.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Refused { Kind, Digest, Parameters, Point }

pub const SECRET: usize = 32;
pub const PUBLIC: usize = 32;
/// A key as it is kept: its kind, then its private part.
pub const RECORD: usize = 1 + SECRET;
/// The wrapping key: AES-128's in both forms.
pub const WRAP: usize = 16;
/// The parameters of `Form::OpenPgpLegacy` up to the fingerprint: the curve's OID, algorithm 18, SHA-256 and AES-128 (the
/// only pair the standard has for this curve), and the fixed name.
pub const LEGACY: &[u8; 36] = b"\x0a\x2b\x06\x01\x04\x01\x97\x55\x01\x05\x01\x12\x03\x01\x08\x07Anonymous Sender    ";
/// A version 4 key's fingerprint follows; version 6 keys do not use this form (RFC 9580, 9.2).
pub const LEGACY_LEN: usize = LEGACY.len() + 20;

/// A private key, wiped when it is dropped.
pub struct OwnKey { kind: Kind, secret: [u8; SECRET] }

impl OwnKey {
    pub fn new(kind: Kind, secret: [u8; SECRET]) -> Self { Self { kind, secret } }

    pub fn kind(&self) -> Kind { self.kind }

    /// The key of a record, None for one that is none.
    pub fn decode(record: &[u8]) -> Option<Self> {
        let (&kind, secret) = record.split_first()?;
        let kind = match kind { 1 => Kind::Ed25519, 2 => Kind::X25519, _ => return None };
        Some(Self { kind, secret: secret.try_into().ok()? })
    }

    /// The record, which the caller wipes.
    pub fn encode(&self) -> [u8; RECORD] {
        let mut record = [0; RECORD];
        record[0] = match self.kind { Kind::Ed25519 => 1, Kind::X25519 => 2 };
        record[1..].copy_from_slice(&self.secret);
        record
    }

    pub fn public(&self) -> [u8; PUBLIC] {
        match self.kind {
            Kind::Ed25519 => SigningKey::from_bytes(&self.secret).verifying_key().to_bytes(),
            Kind::X25519 => MontgomeryPoint::mul_base_clamped(self.secret).to_bytes(),
        }
    }

    /// The signature of an OpenPGP signature's digest, SHA-256's, SHA-384's or SHA-512's length: nothing shorter, as the
    /// standard asks, and no text, so the key signs no message of another protocol that is not 32, 48 or 64 bytes.
    pub fn sign(&self, digest: &[u8]) -> Result<[u8; 64], Refused> {
        if self.kind != Kind::Ed25519 { return Err(Refused::Kind); }
        if !matches!(digest.len(), 32 | 48 | 64) { return Err(Refused::Digest); }
        Ok(SigningKey::from_bytes(&self.secret).sign(digest).to_bytes())
    }

    /// The key that wraps the session key of the message whose ephemeral key is `ephemeral`; the caller wipes it. A
    /// point of low order, which would give every key the same one, is refused.
    pub fn agree(&self, form: Form, ephemeral: &[u8; PUBLIC], parameters: &[u8]) -> Result<[u8; WRAP], Refused> {
        if self.kind != Kind::X25519 { return Err(Refused::Kind); }
        let fits = match form { Form::OpenPgp => parameters.is_empty(), Form::OpenPgpLegacy => parameters.len() == LEGACY_LEN && parameters.starts_with(LEGACY) };
        if !fits { return Err(Refused::Parameters); }
        let mut shared = MontgomeryPoint(*ephemeral).mul_clamped(self.secret).to_bytes();
        if shared.iter().fold(0, |all, byte| all | byte) == 0 { return Err(Refused::Point); }
        let mut derived: [u8; 32] = match form {
            Form::OpenPgp => hkdf(&[ephemeral, &self.public(), &shared], b"OpenPGP X25519"),
            Form::OpenPgpLegacy => Sha256::new().chain_update([0, 0, 0, 1]).chain_update(shared).chain_update(parameters).finalize().into(),
        };
        shared.zeroize();
        let mut key = [0; WRAP];
        key.copy_from_slice(&derived[..WRAP]);
        derived.zeroize();
        Ok(key)
    }
}

impl Drop for OwnKey { fn drop(&mut self) { self.secret.zeroize(); } }

// The first 32 bytes of HKDF-SHA256 (RFC 5869) with no salt: its extraction, then its first block.
fn hkdf(input: &[&[u8]], info: &[u8]) -> [u8; 32] {
    let mut extracted: [u8; 32] = mac(&[0; 32], input);
    let block = mac(&extracted, &[info, &[1]]);
    extracted.zeroize();
    block
}

fn mac(key: &[u8; 32], parts: &[&[u8]]) -> [u8; 32] {
    let mut mac = <Hmac<Sha256> as Mac>::new_from_slice(key).expect("HMAC takes a key of any length");
    for part in parts { mac.update(part); }
    mac.finalize().into_bytes().into()
}
