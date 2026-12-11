//! SHA-1 (FIPS 180-4 / RFC 3174) for Git object and packfile identifiers (650-DEV-0001).
//! A Git SHA-1 object ID identifies what bytes were fetched, never who wrote them; authenticity comes from a signed
//! manifest (issue 350; MC-9.2, MC-12.3).
#![forbid(unsafe_code)]

use core::fmt;

pub const DIGEST: usize = 20;
const BLOCK: usize = 64;
const H0: [u32; 5] = [0x6745_2301, 0xEFCD_AB89, 0x98BA_DCFE, 0x1032_5476, 0xC3D2_E1F0];

/// Notice stated on the console and in `help mgit` (MC-12.3).
pub const PROVENANCE_NOTICE: &str =
    "OBJECT IDS ARE GIT SHA-1 (WHAT WAS FETCHED, NOT WHO WROTE IT; PROVENANCE NEEDS A SIGNED MANIFEST, MC-12.3)";

/// Git loose/pack base object types.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ObjectKind {
    Commit,
    Tree,
    Blob,
    Tag,
}

impl ObjectKind {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Commit => "commit",
            Self::Tree => "tree",
            Self::Blob => "blob",
            Self::Tag => "tag",
        }
    }

    pub fn parse(name: &str) -> Option<Self> {
        match name {
            "commit" => Some(Self::Commit),
            "tree" => Some(Self::Tree),
            "blob" => Some(Self::Blob),
            "tag" => Some(Self::Tag),
            _ => None,
        }
    }
}

/// 20-byte Git SHA-1 object identifier.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ObjectId(pub [u8; DIGEST]);

impl ObjectId {
    pub const ZERO: Self = Self([0u8; DIGEST]);

    pub fn from_bytes(bytes: &[u8]) -> Option<Self> {
        let arr: [u8; DIGEST] = bytes.try_into().ok()?;
        Some(Self(arr))
    }

    pub fn from_hex(hex: &str) -> Option<Self> {
        if hex.len() != DIGEST * 2 {
            return None;
        }
        let mut out = [0u8; DIGEST];
        let bytes = hex.as_bytes();
        for (i, slot) in out.iter_mut().enumerate() {
            let hi = hex_nibble(bytes[i * 2])?;
            let lo = hex_nibble(bytes[i * 2 + 1])?;
            *slot = (hi << 4) | lo;
        }
        Some(Self(out))
    }

    pub fn to_hex(self) -> [u8; DIGEST * 2] {
        const HEX: &[u8; 16] = b"0123456789abcdef";
        let mut out = [0u8; DIGEST * 2];
        for (i, &b) in self.0.iter().enumerate() {
            out[i * 2] = HEX[(b >> 4) as usize];
            out[i * 2 + 1] = HEX[(b & 0x0F) as usize];
        }
        out
    }
}

impl fmt::Debug for ObjectId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Display::fmt(self, f)
    }
}

impl fmt::Display for ObjectId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let hex = self.to_hex();
        f.write_str(core::str::from_utf8(&hex).unwrap_or("?"))
    }
}

pub fn hex_nibble(b: u8) -> Option<u8> {
    match b {
        b'0'..=b'9' => Some(b - b'0'),
        b'a'..=b'f' => Some(b - b'a' + 10),
        b'A'..=b'F' => Some(b - b'A' + 10),
        _ => None,
    }
}

/// Streaming SHA-1 state.
#[derive(Clone)]
pub struct Sha1 {
    state: [u32; 5],
    block: [u8; BLOCK],
    filled: usize,
    length: u64,
}

impl Sha1 {
    pub const fn new() -> Self {
        Self { state: H0, block: [0; BLOCK], filled: 0, length: 0 }
    }

    pub fn update(&mut self, mut data: &[u8]) {
        self.length = self.length.wrapping_add(data.len() as u64);
        if self.filled > 0 {
            let take = data.len().min(BLOCK - self.filled);
            self.block[self.filled..self.filled + take].copy_from_slice(&data[..take]);
            self.filled += take;
            data = &data[take..];
            if self.filled < BLOCK {
                return;
            }
            let block = self.block;
            compress(&mut self.state, &block);
            self.filled = 0;
        }
        while data.len() >= BLOCK {
            compress(&mut self.state, data[..BLOCK].try_into().unwrap());
            data = &data[BLOCK..];
        }
        self.block[..data.len()].copy_from_slice(data);
        self.filled = data.len();
    }

    pub fn finish(mut self) -> [u8; DIGEST] {
        let bits = self.length.wrapping_mul(8);
        let mut pad = [0u8; BLOCK + 8];
        pad[0] = 0x80;
        let zeros = (BLOCK + 56 - 1 - self.filled) % BLOCK;
        pad[1 + zeros..1 + zeros + 8].copy_from_slice(&bits.to_be_bytes());
        let length = self.length;
        self.update(&pad[..1 + zeros + 8]);
        self.length = length;
        let mut out = [0u8; DIGEST];
        for (i, word) in self.state.iter().enumerate() {
            out[i * 4..i * 4 + 4].copy_from_slice(&word.to_be_bytes());
        }
        out
    }
}

impl Default for Sha1 {
    fn default() -> Self {
        Self::new()
    }
}

/// SHA-1 digest of `data` in one call.
pub fn digest(data: &[u8]) -> [u8; DIGEST] {
    let mut h = Sha1::new();
    h.update(data);
    h.finish()
}

/// Git object SHA-1 over `"<kind> <len>\0"` followed by `body`.
pub fn git_hash(kind: ObjectKind, body: &[u8]) -> ObjectId {
    let mut h = Sha1::new();
    h.update(kind.as_str().as_bytes());
    h.update(b" ");
    let mut dec = [0u8; 24];
    let len_bytes = format_usize(body.len(), &mut dec);
    h.update(len_bytes);
    h.update(&[0u8]);
    h.update(body);
    ObjectId(h.finish())
}

fn format_usize(mut n: usize, buf: &mut [u8; 24]) -> &[u8] {
    if n == 0 {
        buf[23] = b'0';
        return &buf[23..24];
    }
    let mut at = 24;
    while n > 0 {
        at -= 1;
        buf[at] = b'0' + (n % 10) as u8;
        n /= 10;
    }
    &buf[at..24]
}

fn compress(state: &mut [u32; 5], block: &[u8; BLOCK]) {
    let mut w = [0u32; 80];
    for i in 0..16 {
        w[i] = u32::from_be_bytes(block[i * 4..i * 4 + 4].try_into().unwrap());
    }
    for i in 16..80 {
        w[i] = (w[i - 3] ^ w[i - 8] ^ w[i - 14] ^ w[i - 16]).rotate_left(1);
    }
    let [mut a, mut b, mut c, mut d, mut e] = *state;
    for (i, &wi) in w.iter().enumerate() {
        let (f, k) = match i {
            0..=19 => ((b & c) | ((!b) & d), 0x5A82_7999),
            20..=39 => (b ^ c ^ d, 0x6ED9_EBA1),
            40..=59 => ((b & c) | (b & d) | (c & d), 0x8F1B_BCDC),
            _ => (b ^ c ^ d, 0xCA62_C1D6),
        };
        let temp = a.rotate_left(5).wrapping_add(f).wrapping_add(e).wrapping_add(k).wrapping_add(wi);
        e = d;
        d = c;
        c = b.rotate_left(30);
        b = a;
        a = temp;
    }
    for (s, v) in state.iter_mut().zip([a, b, c, d, e]) {
        *s = s.wrapping_add(v);
    }
}
