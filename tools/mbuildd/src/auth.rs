//! Constant-time HMAC-SHA256 request authentication for `mbuild/1` (`650-DEV-0014`, `MC-10.3`).
//! Never prints or logs secret tokens or expected MAC values.

use hmac::{Hmac, Mac};
use sha2::{Digest, Sha256};
use std::path::Path;

pub const AUTH_HEADER: &str = "Mbuild-Auth";
pub const AUTH_SCHEME: &str = "hmac-sha256 ";

type HmacSha256 = Hmac<Sha256>;

/// Secret token loaded from `--token-file` (at least 32 hex chars or 16 printable ASCII bytes).
#[derive(Clone)]
pub struct AuthToken {
    key: [u8; 32],
}

impl core::fmt::Debug for AuthToken {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.write_str("AuthToken([REDACTED])")
    }
}

impl AuthToken {
    /// Parses a token from raw file text (either 64 hex digits of a 32-byte key, or >= 16 printable ASCII bytes hashed with SHA-256).
    pub fn from_secret_text(text: &str) -> Result<Self, String> {
        let trimmed = text.trim();
        if trimmed.is_empty() {
            return Err("token file is empty".into());
        }
        if trimmed.bytes().any(|b| !(0x21..=0x7e).contains(&b)) {
            return Err("token must contain printable non-space ASCII bytes only".into());
        }
        if trimmed.len() == 64 && trimmed.bytes().all(|b| b.is_ascii_hexdigit()) {
            let mut key = [0u8; 32];
            for (i, pair) in trimmed.as_bytes().chunks_exact(2).enumerate() {
                let hi = (pair[0] as char).to_digit(16).ok_or("bad hex")?;
                let lo = (pair[1] as char).to_digit(16).ok_or("bad hex")?;
                key[i] = ((hi << 4) | lo) as u8;
            }
            return Ok(Self { key });
        }
        if trimmed.len() < 16 {
            return Err("token must be 64 hex digits or at least 16 printable ASCII characters".into());
        }
        let digest = Sha256::digest(trimmed.as_bytes());
        let mut key = [0u8; 32];
        key.copy_from_slice(&digest);
        Ok(Self { key })
    }

    pub fn from_file(path: &Path) -> Result<Self, String> {
        let raw = std::fs::read_to_string(path).map_err(|e| format!("cannot read token file {}: {e}", path.display()))?;
        Self::from_secret_text(&raw)
    }

    pub fn from_raw_key(key: [u8; 32]) -> Self {
        Self { key }
    }

    pub fn raw_key(&self) -> &[u8; 32] {
        &self.key
    }

    /// Computes `"hmac-sha256 <64-hex>"` over `"mbuild/1\n<METHOD>\n<PATH>\n<body_sha256_hex>\n"`.
    pub fn sign_header(&self, method: &str, path: &str, body: &[u8]) -> String {
        let mac = self.compute_mac(method, path, body);
        format!("{AUTH_SCHEME}{}", hex_encode(&mac))
    }

    fn compute_mac(&self, method: &str, path: &str, body: &[u8]) -> [u8; 32] {
        let body_hash = Sha256::digest(body);
        let body_hex = hex_encode(&body_hash);
        let mut mac = HmacSha256::new_from_slice(&self.key).expect("32-byte HMAC key");
        mac.update(b"mbuild/1\n");
        mac.update(method.as_bytes());
        mac.update(b"\n");
        mac.update(path.as_bytes());
        mac.update(b"\n");
        mac.update(body_hex.as_bytes());
        mac.update(b"\n");
        let bytes = mac.finalize().into_bytes();
        let mut out = [0u8; 32];
        out.copy_from_slice(&bytes);
        out
    }

    /// Verifies an `Mbuild-Auth` header value in constant time.
    pub fn verify_header(&self, header_value: Option<&str>, method: &str, path: &str, body: &[u8]) -> Result<(), &'static str> {
        let Some(raw) = header_value else {
            return Err("missing Mbuild-Auth header");
        };
        let Some(hex_mac) = raw.trim().strip_prefix(AUTH_SCHEME) else {
            return Err("Mbuild-Auth must use scheme 'hmac-sha256 <64-hex>'");
        };
        let Some(given) = hex_decode_32(hex_mac.trim()) else {
            return Err("Mbuild-Auth digest must be 64 lowercase hex digits");
        };
        let expected = self.compute_mac(method, path, body);
        let mut diff = 0u8;
        for (a, b) in given.iter().zip(expected.iter()) {
            diff |= a ^ b;
        }
        if diff == 0 {
            Ok(())
        } else {
            Err("authentication failed: invalid Mbuild-Auth MAC")
        }
    }
}

pub fn hex_encode(bytes: &[u8]) -> String {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut out = String::with_capacity(bytes.len() * 2);
    for &b in bytes {
        out.push(HEX[(b >> 4) as usize] as char);
        out.push(HEX[(b & 0x0f) as usize] as char);
    }
    out
}

pub fn hex_decode_32(s: &str) -> Option<[u8; 32]> {
    if s.len() != 64 {
        return None;
    }
    let mut out = [0u8; 32];
    for (i, pair) in s.as_bytes().chunks_exact(2).enumerate() {
        let hi = match pair[0] {
            b'0'..=b'9' => pair[0] - b'0',
            b'a'..=b'f' => pair[0] - b'a' + 10,
            _ => return None,
        };
        let lo = match pair[1] {
            b'0'..=b'9' => pair[1] - b'0',
            b'a'..=b'f' => pair[1] - b'a' + 10,
            _ => return None,
        };
        out[i] = (hi << 4) | lo;
    }
    Some(out)
}
