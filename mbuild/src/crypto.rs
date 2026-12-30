//! Pure `#![no_std]` Git SHA-1 object IDs, SHA-256 helpers, RFC 2104 HMAC-SHA256 request signing,
//! and hex codecs for `mbuild` (`650-DEV-0014`).
#![forbid(unsafe_code)]

use alloc::format;
use alloc::string::String;
use core::fmt;

pub const SHA1_LEN: usize = 20;
pub const SHA256_LEN: usize = 32;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum ObjectKind {
    Commit,
    Tree,
    Blob,
    Tag,
}

impl ObjectKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Commit => "commit",
            Self::Tree => "tree",
            Self::Blob => "blob",
            Self::Tag => "tag",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        match s {
            "commit" => Some(Self::Commit),
            "tree" => Some(Self::Tree),
            "blob" => Some(Self::Blob),
            "tag" => Some(Self::Tag),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ObjectId(pub [u8; SHA1_LEN]);

impl ObjectId {
    pub fn from_hex(hex: &str) -> Option<Self> {
        if hex.len() != 40 {
            return None;
        }
        let mut out = [0u8; SHA1_LEN];
        for (i, pair) in hex.as_bytes().chunks_exact(2).enumerate() {
            out[i] = (hex_nibble_any(pair[0])? << 4) | hex_nibble_any(pair[1])?;
        }
        Some(Self(out))
    }

    pub fn to_hex(self) -> String {
        hex_encode(&self.0)
    }
}

impl fmt::Display for ObjectId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.to_hex())
    }
}

impl fmt::Debug for ObjectId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "ObjectId({})", self.to_hex())
    }
}

fn hex_nibble_any(b: u8) -> Option<u8> {
    match b {
        b'0'..=b'9' => Some(b - b'0'),
        b'a'..=b'f' => Some(b - b'a' + 10),
        b'A'..=b'F' => Some(b - b'A' + 10),
        _ => None,
    }
}

fn hex_nibble_lower(b: u8) -> Option<u8> {
    match b {
        b'0'..=b'9' => Some(b - b'0'),
        b'a'..=b'f' => Some(b - b'a' + 10),
        _ => None,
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

pub fn parse_hex_32_lower(s: &str) -> Option<[u8; 32]> {
    if s.len() != 64 {
        return None;
    }
    let mut out = [0u8; 32];
    for (i, pair) in s.as_bytes().chunks_exact(2).enumerate() {
        out[i] = (hex_nibble_lower(pair[0])? << 4) | hex_nibble_lower(pair[1])?;
    }
    Some(out)
}

pub fn sha256_bytes(data: &[u8]) -> [u8; SHA256_LEN] {
    crate::sha256::digest(data)
}

/// Derives a 32-byte HMAC key from a secret token string, matching `tools/mbuildd::auth::AuthToken` (`MC-10.3`).
pub fn derive_token_key(secret: &str) -> Result<[u8; 32], &'static str> {
    let trimmed = secret.trim();
    if trimmed.is_empty() {
        return Err("AUTH TOKEN IS EMPTY");
    }
    if trimmed.bytes().any(|b| !(0x21..=0x7e).contains(&b)) {
        return Err("AUTH TOKEN MUST CONTAIN PRINTABLE NON-SPACE ASCII ONLY");
    }
    if trimmed.len() == 64 && trimmed.bytes().all(|b| b.is_ascii_hexdigit()) {
        let mut key = [0u8; 32];
        for (i, pair) in trimmed.as_bytes().chunks_exact(2).enumerate() {
            key[i] = (hex_nibble_any(pair[0]).ok_or("BAD TOKEN HEX")? << 4)
                | hex_nibble_any(pair[1]).ok_or("BAD TOKEN HEX")?;
        }
        return Ok(key);
    }
    if trimmed.len() < 16 {
        return Err("AUTH TOKEN MUST BE 64 HEX DIGITS OR AT LEAST 16 PRINTABLE ASCII CHARACTERS");
    }
    Ok(sha256_bytes(trimmed.as_bytes()))
}

/// RFC 2104 HMAC-SHA256 over arbitrary message slices.
pub fn hmac_sha256(key: &[u8; 32], parts: &[&[u8]]) -> [u8; 32] {
    let mut ipad = [0x36u8; 64];
    let mut opad = [0x5cu8; 64];
    for i in 0..32 {
        ipad[i] ^= key[i];
        opad[i] ^= key[i];
    }
    let mut inner = crate::sha256::Sha256::new();
    inner.update(&ipad);
    for p in parts {
        inner.update(p);
    }
    let inner_digest = inner.finish();

    let mut outer = crate::sha256::Sha256::new();
    outer.update(&opad);
    outer.update(&inner_digest);
    outer.finish()
}

/// Formats `Mbuild-Auth` value: `"hmac-sha256 <64-hex>"` over `"mbuild/1\n<METHOD>\n<PATH>\n<body_sha256_hex>\n"`.
pub fn sign_mbuild_auth(key: &[u8; 32], method: &str, path: &str, body: &[u8]) -> String {
    let body_hex = hex_encode(&sha256_bytes(body));
    let mac = hmac_sha256(
        key,
        &[
            b"mbuild/1\n",
            method.as_bytes(),
            b"\n",
            path.as_bytes(),
            b"\n",
            body_hex.as_bytes(),
            b"\n",
        ],
    );
    format!("hmac-sha256 {}", hex_encode(&mac))
}

/// RFC 3174 SHA-1 for Git object IDs (`blob <len>\0<bytes>`).
#[derive(Clone)]
pub struct Sha1 {
    state: [u32; 5],
    block: [u8; 64],
    filled: usize,
    total_len: u64,
}

impl Sha1 {
    pub const fn new() -> Self {
        Self {
            state: [0x6745_2301, 0xefcd_ab89, 0x98ba_dcfe, 0x1032_5476, 0xc3d2_e1f0],
            block: [0u8; 64],
            filled: 0,
            total_len: 0,
        }
    }

    pub fn update(&mut self, mut data: &[u8]) {
        self.total_len = self.total_len.wrapping_add(data.len() as u64);
        if self.filled > 0 {
            let take = data.len().min(64 - self.filled);
            self.block[self.filled..self.filled + take].copy_from_slice(&data[..take]);
            self.filled += take;
            data = &data[take..];
            if self.filled < 64 {
                return;
            }
            let b = self.block;
            self.compress(&b);
            self.filled = 0;
        }
        while data.len() >= 64 {
            let mut b = [0u8; 64];
            b.copy_from_slice(&data[..64]);
            self.compress(&b);
            data = &data[64..];
        }
        if !data.is_empty() {
            self.block[..data.len()].copy_from_slice(data);
            self.filled = data.len();
        }
    }

    pub fn finish(mut self) -> [u8; SHA1_LEN] {
        let bits = self.total_len.wrapping_mul(8);
        let mut pad = [0u8; 72];
        pad[0] = 0x80;
        let zeros = (64 + 56 - 1 - self.filled) % 64;
        pad[1 + zeros..1 + zeros + 8].copy_from_slice(&bits.to_be_bytes());
        self.update(&pad[..1 + zeros + 8]);
        let mut out = [0u8; SHA1_LEN];
        for (i, w) in self.state.iter().enumerate() {
            out[i * 4..(i + 1) * 4].copy_from_slice(&w.to_be_bytes());
        }
        out
    }

    fn compress(&mut self, block: &[u8; 64]) {
        let mut w = [0u32; 80];
        for i in 0..16 {
            w[i] = u32::from_be_bytes([
                block[i * 4],
                block[i * 4 + 1],
                block[i * 4 + 2],
                block[i * 4 + 3],
            ]);
        }
        for i in 16..80 {
            w[i] = (w[i - 3] ^ w[i - 8] ^ w[i - 14] ^ w[i - 16]).rotate_left(1);
        }
        let [mut a, mut b, mut c, mut d, mut e] = self.state;
        for (i, &wi) in w.iter().enumerate() {
            let (f, k) = match i {
                0..=19 => ((b & c) | ((!b) & d), 0x5a82_7999),
                20..=39 => (b ^ c ^ d, 0x6ed9_eba1),
                40..=59 => ((b & c) | (b & d) | (c & d), 0x8f1b_bcdc),
                _ => (b ^ c ^ d, 0xca62_c1d6),
            };
            let temp = a
                .rotate_left(5)
                .wrapping_add(f)
                .wrapping_add(e)
                .wrapping_add(k)
                .wrapping_add(wi);
            e = d;
            d = c;
            c = b.rotate_left(30);
            b = a;
            a = temp;
        }
        self.state[0] = self.state[0].wrapping_add(a);
        self.state[1] = self.state[1].wrapping_add(b);
        self.state[2] = self.state[2].wrapping_add(c);
        self.state[3] = self.state[3].wrapping_add(d);
        self.state[4] = self.state[4].wrapping_add(e);
    }
}

pub fn git_hash(kind: ObjectKind, data: &[u8]) -> ObjectId {
    let hdr = format!("{} {}\0", kind.as_str(), data.len());
    let mut h = Sha1::new();
    h.update(hdr.as_bytes());
    h.update(data);
    ObjectId(h.finish())
}
