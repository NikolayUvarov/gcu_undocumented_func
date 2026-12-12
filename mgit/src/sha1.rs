//! Collision-detecting SHA-1 (`sha1dc`: FIPS 180-4 / RFC 3174 + Marc Stevens & Stéphane Manuel 32-disturbance-vector
//! reduced-round recompression check) for Git object and packfile identifiers (650-DEV-0001, 650-DEV-0008).
//! A Git SHA-1 object ID identifies what bytes were fetched, never who wrote them; authenticity comes from a signed
//! manifest (issue 350; MC-9.2, MC-12.3).
#![forbid(unsafe_code)]

use core::fmt;

pub const DIGEST: usize = 20;
const BLOCK: usize = 64;
const H0: [u32; 5] = [0x6745_2301, 0xEFCD_AB89, 0x98BA_DCFE, 0x1032_5476, 0xC3D2_E1F0];

/// Notice stated on the console and in `help mgit` (MC-12.3).
pub const PROVENANCE_NOTICE: &str =
    "OBJECT IDS ARE GIT SHA-1DC (COLLISION-CHECKED; IDENTIFIES WHAT WAS FETCHED, NOT WHO WROTE IT — MC-12.3)";

/// Details of a detected cryptanalytic SHA-1 differential collision block (`sha1dc`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CollisionInfo {
    pub block_index: u64,
    pub dv_type: u8,
    pub dv_k: u8,
    pub dv_b: u8,
}

impl fmt::Display for CollisionInfo {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let kind = if self.dv_type == 1 { "I" } else { "II" };
        write!(f, "SHA-1 collision vector {}({},{}) at 64B block {}", kind, self.dv_k, self.dv_b, self.block_index)
    }
}

#[derive(Clone, Copy)]
struct DisturbanceMask {
    dv_type: u8,
    dv_k: u8,
    dv_b: u8,
    checkpoint: u8,
    bwd_start: u8,
    probe_step: u8,
    dm: [u32; 80],
}

const fn rotl32(x: u32, n: u32) -> u32 {
    x.rotate_left(n)
}

const fn rotr32(x: u32, n: u32) -> u32 {
    x.rotate_right(n)
}

const fn build_disturbance_mask(dv_type: u8, k: u8, b_rot: u8) -> DisturbanceMask {
    // Manuel's disturbance vector D[-5..79] stored at index (5 + t) in `d[0..85]`.
    let mut d = [0u32; 85];
    let base = 5usize + (k as usize);
    let rot = b_rot as u32;
    if dv_type == 1 {
        d[base + 15] = rotl32(1, rot);
    } else {
        d[base + 1] = rotl32(0x8000_0000, rot);
        d[base + 3] = rotl32(0x8000_0000, rot);
        d[base + 15] = rotl32(1, rot);
    }
    let mut idx = base + 16;
    while idx < 85 {
        d[idx] = rotl32(d[idx - 3] ^ d[idx - 8] ^ d[idx - 14] ^ d[idx - 16], 1);
        idx += 1;
    }
    let mut rev = base;
    while rev > 0 {
        rev -= 1;
        d[rev] = rotr32(d[rev + 16], 1) ^ d[rev + 13] ^ d[rev + 8] ^ d[rev + 2];
    }

    // Derive the exact 80-word message difference mask DM[0..80] from rounds 64..79 (pure XOR rounds)
    // and expand backwards to round 0 via the inverted SHA-1 message schedule recurrence.
    let mut dm = [0u32; 80];
    let mut t = 64usize;
    while t < 80 {
        dm[t] = d[5 + t]
            ^ rotl32(d[5 + t - 1], 5)
            ^ d[5 + t - 2]
            ^ rotl32(d[5 + t - 3] ^ d[5 + t - 4] ^ d[5 + t - 5], 30);
        t += 1;
    }
    let mut bt = 64usize;
    while bt > 0 {
        bt -= 1;
        dm[bt] = rotr32(dm[bt + 16], 1) ^ dm[bt + 13] ^ dm[bt + 8] ^ dm[bt + 2];
    }

    let checkpoint = if k <= 49 { 58u8 } else { 65u8 };
    let mut bwd_start = checkpoint - 1;
    while bwd_start > 0 && dm[bwd_start as usize] == 0 {
        bwd_start -= 1;
    }
    let probe_step = if dv_type == 2 { k + 3 } else { k - 1 };

    DisturbanceMask {
        dv_type,
        dv_k: k,
        dv_b: b_rot,
        checkpoint,
        bwd_start,
        probe_step,
        dm,
    }
}

const DV_SPECS: [(u8, u8, u8); 32] = [
    (1, 43, 0), (1, 44, 0), (1, 45, 0), (1, 46, 0), (1, 47, 0),
    (1, 48, 0), (1, 49, 0), (1, 50, 0), (1, 51, 0), (1, 52, 0),
    (1, 46, 2), (1, 47, 2), (1, 48, 2), (1, 49, 2), (1, 50, 2), (1, 51, 2),
    (2, 45, 0), (2, 46, 0), (2, 47, 0), (2, 48, 0), (2, 49, 0), (2, 50, 0),
    (2, 51, 0), (2, 52, 0), (2, 53, 0), (2, 54, 0), (2, 55, 0), (2, 56, 0),
    (2, 46, 2), (2, 49, 2), (2, 50, 2), (2, 51, 2),
];

const fn build_all_dvs() -> [DisturbanceMask; 32] {
    let dummy = build_disturbance_mask(1, 43, 0);
    let mut out = [dummy; 32];
    let mut i = 0;
    while i < 32 {
        let (t, k, b) = DV_SPECS[i];
        out[i] = build_disturbance_mask(t, k, b);
        i += 1;
    }
    out
}

static SHA1_DVS: [DisturbanceMask; 32] = build_all_dvs();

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

pub fn parse_hex_32(hex: &str) -> Option<[u8; 32]> {
    if hex.len() != 64 {
        return None;
    }
    let mut out = [0u8; 32];
    let bytes = hex.as_bytes();
    for (i, slot) in out.iter_mut().enumerate() {
        let hi = hex_nibble(bytes[i * 2])?;
        let lo = hex_nibble(bytes[i * 2 + 1])?;
        *slot = (hi << 4) | lo;
    }
    Some(out)
}

/// Streaming collision-detecting SHA-1 (`sha1dc`) state.
#[derive(Clone)]
pub struct Sha1 {
    state: [u32; 5],
    block: [u8; BLOCK],
    filled: usize,
    length: u64,
    blocks_compressed: u64,
    collision: Option<CollisionInfo>,
}

impl Sha1 {
    pub const fn new() -> Self {
        Self {
            state: H0,
            block: [0; BLOCK],
            filled: 0,
            length: 0,
            blocks_compressed: 0,
            collision: None,
        }
    }

    pub fn collision(&self) -> Option<CollisionInfo> {
        self.collision
    }

    fn process_block(&mut self, block: &[u8; BLOCK]) {
        if let Some(hit) = compress_dc(&mut self.state, block, self.blocks_compressed) {
            if self.collision.is_none() {
                self.collision = Some(hit);
            }
        }
        self.blocks_compressed = self.blocks_compressed.wrapping_add(1);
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
            self.process_block(&block);
            self.filled = 0;
        }
        while data.len() >= BLOCK {
            self.process_block(data[..BLOCK].try_into().unwrap());
            data = &data[BLOCK..];
        }
        self.block[..data.len()].copy_from_slice(data);
        self.filled = data.len();
    }

    fn finalize_raw(&mut self) -> [u8; DIGEST] {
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

    /// Finalizes and returns `Err(CollisionInfo)` if any block triggered `sha1dc` collision detection.
    pub fn finish_checked(mut self) -> Result<[u8; DIGEST], CollisionInfo> {
        let digest = self.finalize_raw();
        if let Some(hit) = self.collision {
            Err(hit)
        } else {
            Ok(digest)
        }
    }

    /// Finalizes into a 20-byte digest (`sha1dc` safe-hash mode: matches standard SHA-1 on all non-colliding inputs,
    /// and yields distinct modified digests on colliding blocks).
    pub fn finish(mut self) -> [u8; DIGEST] {
        self.finalize_raw()
    }
}

impl Default for Sha1 {
    fn default() -> Self {
        Self::new()
    }
}

/// SHA-1 digest of `data` in one call (`sha1dc` safe-hash mode).
pub fn digest(data: &[u8]) -> [u8; DIGEST] {
    let mut h = Sha1::new();
    h.update(data);
    h.finish()
}

/// Collision-checked SHA-1 digest of `data`: returns `Err(CollisionInfo)` on a cryptanalytic collision attack block.
pub fn digest_checked(data: &[u8]) -> Result<[u8; DIGEST], CollisionInfo> {
    let mut h = Sha1::new();
    h.update(data);
    h.finish_checked()
}

/// Git object SHA-1 over `"<kind> <len>\0"` followed by `body` (`sha1dc` safe-hash mode).
pub fn git_hash(kind: ObjectKind, body: &[u8]) -> ObjectId {
    let mut h = Sha1::new();
    update_git_header(&mut h, kind, body.len());
    h.update(body);
    ObjectId(h.finish())
}

/// Collision-checked Git object SHA-1 over `"<kind> <len>\0"` followed by `body`.
pub fn git_hash_checked(kind: ObjectKind, body: &[u8]) -> Result<ObjectId, CollisionInfo> {
    let mut h = Sha1::new();
    update_git_header(&mut h, kind, body.len());
    h.update(body);
    h.finish_checked().map(ObjectId)
}

fn update_git_header(h: &mut Sha1, kind: ObjectKind, len: usize) {
    h.update(kind.as_str().as_bytes());
    h.update(b" ");
    let mut dec = [0u8; 24];
    let len_bytes = format_usize(len, &mut dec);
    h.update(len_bytes);
    h.update(&[0u8]);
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

#[inline]
fn round_f_k(t: usize, b: u32, c: u32, d: u32) -> (u32, u32) {
    match t {
        0..=19 => ((b & c) | ((!b) & d), 0x5A82_7999),
        20..=39 => (b ^ c ^ d, 0x6ED9_EBA1),
        40..=59 => ((b & c) | (b & d) | (c & d), 0x8F1B_BCDC),
        _ => (b ^ c ^ d, 0xCA62_C1D6),
    }
}

#[inline]
fn step_fwd(st: [u32; 5], t: usize, wt: u32) -> [u32; 5] {
    let [a, b, c, d, e] = st;
    let (f, k) = round_f_k(t, b, c, d);
    let na = a.rotate_left(5).wrapping_add(f).wrapping_add(e).wrapping_add(k).wrapping_add(wt);
    [na, a, b.rotate_left(30), c, d]
}

#[inline]
fn step_bwd(st_next: [u32; 5], t: usize, wt: u32) -> [u32; 5] {
    let [na, nb, nc, nd, ne] = st_next;
    let a = nb;
    let b = nc.rotate_right(30);
    let c = nd;
    let d = ne;
    let (f, k) = round_f_k(t, b, c, d);
    let e = na.wrapping_sub(a.rotate_left(5)).wrapping_sub(f).wrapping_sub(k).wrapping_sub(wt);
    [a, b, c, d, e]
}

fn add_state(a: [u32; 5], b: [u32; 5]) -> [u32; 5] {
    [
        a[0].wrapping_add(b[0]),
        a[1].wrapping_add(b[1]),
        a[2].wrapping_add(b[2]),
        a[3].wrapping_add(b[3]),
        a[4].wrapping_add(b[4]),
    ]
}

fn compress_raw(ihv_in: [u32; 5], w: &[u32; 80]) -> [u32; 5] {
    let mut st = ihv_in;
    for (t, &wt) in w.iter().enumerate() {
        st = step_fwd(st, t, wt);
    }
    add_state(ihv_in, st)
}

fn compress_dc(state: &mut [u32; 5], block: &[u8; BLOCK], block_index: u64) -> Option<CollisionInfo> {
    let mut w = [0u32; 80];
    for i in 0..16 {
        w[i] = u32::from_be_bytes(block[i * 4..i * 4 + 4].try_into().unwrap());
    }
    for i in 16..80 {
        w[i] = (w[i - 3] ^ w[i - 8] ^ w[i - 14] ^ w[i - 16]).rotate_left(1);
    }

    let ihv_in = *state;
    let mut states = [[0u32; 5]; 81];
    states[0] = ihv_in;
    for t in 0..80 {
        states[t + 1] = step_fwd(states[t], t, w[t]);
    }
    let mut ihv_out = add_state(ihv_in, states[80]);
    let mut detected = None;

    for dv in &SHA1_DVS {
        let probe = dv.probe_step as usize;
        let bwd_start = dv.bwd_start as usize;
        let mut sb = states[bwd_start + 1];
        let mut t = bwd_start;
        loop {
            sb = step_bwd(sb, t, w[t] ^ dv.dm[t]);
            if t == probe {
                break;
            }
            t -= 1;
        }
        // Fast 32-bit local-collision closure check at `probe_step` (`2^-32` filter in ~6 steps).
        if sb[0] != states[probe][0] {
            continue;
        }
        while t > 0 {
            t -= 1;
            sb = step_bwd(sb, t, w[t] ^ dv.dm[t]);
        }
        let chk = dv.checkpoint as usize;
        let mut sf = states[chk];
        for tf in chk..80 {
            sf = step_fwd(sf, tf, w[tf] ^ dv.dm[tf]);
        }
        let out_recomp = add_state(sb, sf);
        if sb == ihv_in || out_recomp == ihv_out {
            detected = Some(CollisionInfo {
                block_index,
                dv_type: dv.dv_type,
                dv_k: dv.dv_k,
                dv_b: dv.dv_b,
            });
            // `sha1dc` safe-hash mitigation: re-compress twice more so colliding message pairs diverge.
            ihv_out = compress_raw(ihv_out, &w);
            ihv_out = compress_raw(ihv_out, &w);
            break;
        }
    }

    *state = ihv_out;
    detected
}
