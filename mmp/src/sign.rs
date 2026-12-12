//! Ed25519 session challenge signing and strict verification for `mmp/2` (950-COM-0001, 950-COM-0014).
//! Domain-separated over `"mmp/2 session\n<account>\n<32-byte challenge>"` so signatures cannot cross protocols,
//! versions, or accounts.

use crate::{validate_account_name, Error};
use alloc::vec::Vec;
use ed25519_dalek::{Signature, Signer, SigningKey, VerifyingKey};
use sha2::{Digest, Sha256};

pub const CHALLENGE_LEN: usize = 32;
const DOMAIN: &[u8] = b"mmp/2 session\n";

/// Canonical bytes covered by an account's session-challenge signature.
pub fn transcript(account: &str, challenge: &[u8; CHALLENGE_LEN]) -> Result<Vec<u8>, Error> {
    validate_account_name(account)?;
    let mut out = Vec::with_capacity(DOMAIN.len() + account.len() + 1 + CHALLENGE_LEN);
    out.extend_from_slice(DOMAIN);
    out.extend_from_slice(account.as_bytes());
    out.push(b'\n');
    out.extend_from_slice(challenge);
    Ok(out)
}

/// SHA-256 fingerprint of an Ed25519 public key (32 bytes).
pub fn key_fingerprint(public_key: &[u8; 32]) -> [u8; 32] {
    Sha256::digest(public_key).into()
}

/// Validates that `public_key` decodes to a non-weak Ed25519 verifying key.
pub fn check_public_key(public_key: &[u8; 32]) -> Result<VerifyingKey, Error> {
    let vk = VerifyingKey::from_bytes(public_key).map_err(|_| Error::InvalidField("public_key"))?;
    if vk.is_weak() {
        return Err(Error::InvalidField("public_key"));
    }
    Ok(vk)
}

/// Signs `challenge` for `account` with `key`.
pub fn sign_challenge(key: &SigningKey, account: &str, challenge: &[u8; CHALLENGE_LEN]) -> Result<[u8; 64], Error> {
    let msg = transcript(account, challenge)?;
    Ok(key.sign(&msg).to_bytes())
}

/// Strictly verifies `signature` over `challenge` for `account` under `public_key`.
pub fn verify_challenge(
    public_key: &[u8; 32],
    account: &str,
    challenge: &[u8; CHALLENGE_LEN],
    signature: &[u8; 64],
) -> Result<(), Error> {
    let vk = check_public_key(public_key)?;
    let msg = transcript(account, challenge)?;
    let sig = Signature::from_bytes(signature);
    vk.verify_strict(&msg, &sig).map_err(|_| Error::InvalidSignature)
}
