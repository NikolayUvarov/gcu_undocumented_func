//! The servers `sshc` knows, `data/ssh/known_hosts` (265-APP-0169). It reads OpenSSH's lines, `HOSTS ssh-ed25519 KEY
//! [comment]`, a server's pin being the SHA-256 of the key's blob. It writes `HOSTS SHA256:FINGERPRINT`, because the SSH
//! service gives a new server's key as that hash alone (`ssh.wit` 1.1 `host-key`). OpenSSH skips such a line.
//! HOSTS are names apart by commas: `host` on port 22, `[host]:port` on another. Hashed names (`|1|`), wildcards and
//! certificate authorities are not read; `@revoked` takes its key from the trusted ones.

use alloc::string::String;
use alloc::vec::Vec;

pub const PATH: &str = "data/ssh/known_hosts";
pub const DIR: &str = "data/ssh";
const ED25519: &str = "ssh-ed25519";
const FINGERPRINT: &str = "SHA256:";

/// How `host`:`port` is named in a line: the host alone on port 22, `[host]:port` on another, in lower case.
pub fn name(host: &str, port: u16) -> String {
    let host = host.to_ascii_lowercase();
    if port == 22 { host } else { alloc::format!("[{}]:{}", host, port) }
}

/// OpenSSH's form of a fingerprint: `SHA256:` and the hash in base64 without its padding.
pub fn fingerprint(pin: &[u8; 32]) -> String { alloc::format!("{}{}", FINGERPRINT, encode(pin)) }

/// The line `sshc` writes for a server trusted always.
pub fn line(host: &str, port: u16, pin: &[u8; 32]) -> String { alloc::format!("{} {}\n", name(host, port), fingerprint(pin)) }

/// The pins the file trusts for `host`:`port`, in its order, none twice; `digest` is SHA-256.
pub fn lookup(text: &str, host: &str, port: u16, digest: fn(&[u8]) -> [u8; 32]) -> Vec<[u8; 32]> {
    let wanted = name(host, port);
    let (mut trusted, mut revoked) = (Vec::new(), Vec::new());
    for line in text.lines() {
        let mut words = line.split_whitespace();
        let Some(mut first) = words.next() else { continue };
        if first.starts_with('#') { continue; }
        let marker = first.starts_with('@').then_some(first);
        if marker.is_some() { let Some(next) = words.next() else { continue }; first = next; }
        if !first.split(',').any(|h| h.eq_ignore_ascii_case(&wanted)) { continue; }
        let Some(pin) = words.next().and_then(|kind| pin(kind, words.next(), digest)) else { continue };
        match marker {
            None => if !trusted.contains(&pin) { trusted.push(pin) },
            Some("@revoked") => revoked.push(pin),
            Some(_) => {}
        }
    }
    trusted.retain(|pin| !revoked.contains(pin));
    trusted
}

/// A line's key as a pin: `ssh-ed25519` and its blob, or the fingerprint `sshc` wrote.
fn pin(kind: &str, key: Option<&str>, digest: fn(&[u8]) -> [u8; 32]) -> Option<[u8; 32]> {
    if let Some(text) = kind.strip_prefix(FINGERPRINT) { return decode(text)?.try_into().ok(); }
    if kind != ED25519 { return None; }
    let blob = decode(key?)?;
    ed25519_blob(&blob).then(|| digest(&blob))
}

/// An ssh-ed25519 public key blob (RFC 8709): the string `ssh-ed25519`, then a string of 32 bytes.
fn ed25519_blob(blob: &[u8]) -> bool {
    let name = ED25519.as_bytes();
    blob.len() == 4 + name.len() + 4 + 32 && blob[..4] == (name.len() as u32).to_be_bytes() && &blob[4..4 + name.len()] == name
        && blob[4 + name.len()..8 + name.len()] == 32u32.to_be_bytes()
}

const ALPHABET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

/// Base64 (RFC 4648) without padding.
pub fn encode(data: &[u8]) -> String {
    let mut out = String::new();
    for chunk in data.chunks(3) {
        let n = chunk.iter().enumerate().fold(0u32, |n, (i, &b)| n | (b as u32) << (16 - 8 * i));
        for i in 0..chunk.len() + 1 { out.push(ALPHABET[(n >> (18 - 6 * i) & 63) as usize] as char); }
    }
    out
}

/// Base64 with or without its padding; None for any other character or a length no encoding gives.
pub fn decode(text: &str) -> Option<Vec<u8>> {
    let text = text.trim_end_matches('=');
    if text.len() % 4 == 1 { return None; }
    let mut out = Vec::with_capacity(text.len() * 3 / 4);
    let (mut bits, mut held) = (0u32, 0);
    for &c in text.as_bytes() {
        bits = bits << 6 | ALPHABET.iter().position(|&a| a == c)? as u32;
        held += 6;
        if held >= 8 { held -= 8; out.push((bits >> held) as u8); }
    }
    // The bits left over must be zero, as an encoder leaves them.
    (bits & ((1 << held) - 1) == 0).then_some(out)
}
