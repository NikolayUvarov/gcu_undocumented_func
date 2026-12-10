//! `ssh --key` (265-APP-0169): the device's Ed25519 public key as a line of OpenSSH's `authorized_keys`, for a server
//! that `ssh` logs in to with the device key. No system calls: tests/sshc_host.rs.

use alloc::string::String;

const ALPHABET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

/// `ssh-ed25519 BLOB mind@NAME`: the key's blob (RFC 8709) in base64 with its padding, as OpenSSH writes it.
pub fn line(key: &[u8; 32], machine: &str) -> String {
    let mut blob = [0u8; 51];
    blob[..4].copy_from_slice(&11u32.to_be_bytes());
    blob[4..15].copy_from_slice(b"ssh-ed25519");
    blob[15..19].copy_from_slice(&32u32.to_be_bytes());
    blob[19..].copy_from_slice(key);
    let mut out = String::from("ssh-ed25519 ");
    for chunk in blob.chunks(3) {
        let n = chunk.iter().enumerate().fold(0u32, |n, (i, &b)| n | (b as u32) << (16 - 8 * i));
        for i in 0..4 { out.push(if i <= chunk.len() { ALPHABET[(n >> (18 - 6 * i) & 63) as usize] as char } else { '=' }); }
    }
    out.push_str(" mind@");
    out.push_str(machine);
    out
}
