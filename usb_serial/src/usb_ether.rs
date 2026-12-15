//! USB Ethernet v1 over the JR510 ACM byte stream. CRC covers version and frame.
// IEEE CRC-32, also available in mind::zip for services with an allocator.
fn crc32_update(prev: u32, bytes: &[u8]) -> u32 {
    let mut crc = !prev;
    for &b in bytes {
        crc ^= b as u32;
        for _ in 0..8 { crc = (crc >> 1) ^ (0xedb8_8320 & (crc & 1).wrapping_neg()); }
    }
    !crc
}

pub const MAX: usize = 1514;
const RAW: usize = MAX + 5;
pub const ENCODED: usize = RAW * 2 + 2;
const FLAG: u8 = 0x7e;
const ESC: u8 = 0x7d;
const VERSION: u8 = 1;

pub fn encode(frame: &[u8], out: &mut [u8; ENCODED]) -> Option<usize> {
    if !(14..=MAX).contains(&frame.len()) { return None; }
    let crc = crc32_update(crc32_update(0, &[VERSION]), frame);
    out[0] = FLAG;
    let mut n = 1;
    for b in [VERSION].into_iter().chain(frame.iter().copied()).chain(crc.to_le_bytes()) {
        if matches!(b, FLAG | ESC) {
            out[n] = ESC;
            out[n + 1] = b ^ 0x20;
            n += 2;
        } else {
            out[n] = b;
            n += 1;
        }
    }
    out[n] = FLAG;
    Some(n + 1)
}

pub struct Decoder {
    bytes: [u8; RAW],
    len: usize,
    started: bool,
    escape: bool,
}

impl Decoder {
    pub const fn new() -> Self {
        Self { bytes: [0; RAW], len: 0, started: false, escape: false }
    }

    pub fn feed(&mut self, b: u8) -> Result<Option<&[u8]>, ()> {
        if b == FLAG {
            let (n, bad) = (self.len, self.escape);
            self.len = 0;
            self.escape = false;
            self.started = true;
            if bad { return Err(()); }
            if n == 0 { return Ok(None); }
            if n < 19 || self.bytes[0] != VERSION ||
                crc32_update(0, &self.bytes[..n-4]).to_le_bytes() != self.bytes[n-4..n] {
                return Err(());
            }
            return Ok(Some(&self.bytes[1..n-4]));
        }
        if !self.started { return Ok(None); }
        if self.len == RAW || (self.escape && !matches!(b ^ 0x20, ESC | FLAG)) {
            self.started = false;
            self.len = 0;
            self.escape = false;
            return Err(());
        }
        if !self.escape && b == ESC { self.escape = true; return Ok(None); }
        self.bytes[self.len] = if self.escape { b ^ 0x20 } else { b };
        self.escape = false;
        self.len += 1;
        Ok(None)
    }
}
