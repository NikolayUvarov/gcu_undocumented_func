//! Opus's range decoder (RFC 6716 section 4.1), after the reference implementation's `entdec.c`: symbols from the
//! front of a frame, raw bits from its back, and the bits used so far in whole and eighth bits. And the encoder of what
//! the speech layer writes, after `entenc.c` (269-APP-0273).
//! A port of code of RFC 6716's Appendix A: Copyright 1994-2011 IETF Trust, Xiph.Org, Skype Limited, Octasic, Jean-Marc
//! Valin, Timothy B. Terriberry, CSIRO, Gregory Maxwell, Mark Borgerding, Erik de Castro Lopo; BSD-3-Clause,
//! LICENSES/BSD-3-Clause-opus.txt.

use alloc::vec::Vec;

const SYM_BITS: u32 = 8;
const CODE_TOP: u32 = 1 << 31;
const CODE_BOT: u32 = CODE_TOP >> SYM_BITS;
const CODE_EXTRA: u32 = 7;
const UINT_BITS: u32 = 8;
/// Eighth bits: the resolution of `tell_frac`.
pub const BITRES: u32 = 3;

/// The number of bits needed to hold `x` (0 for 0).
pub fn ilog(x: u32) -> i32 { 32 - x.leading_zeros() as i32 }

pub struct Range<'a> {
    buf: &'a [u8],
    storage: u32,
    end_offs: u32,
    end_window: u32,
    nend_bits: i32,
    nbits_total: i32,
    offs: u32,
    pub rng: u32,
    val: u32,
    ext: u32,
    rem: u32,
    /// A value out of range was read.
    pub error: bool,
}

impl<'a> Range<'a> {
    pub fn new(buf: &'a [u8]) -> Self {
        let mut d = Range {
            buf, storage: buf.len() as u32, end_offs: 0, end_window: 0, nend_bits: 0,
            nbits_total: 32 + 1 - ((32 - CODE_EXTRA as i32) / 8) * 8, offs: 0, rng: 1 << CODE_EXTRA, val: 0, ext: 0, rem: 0, error: false,
        };
        d.rem = d.read_byte();
        d.val = d.rng - 1 - (d.rem >> (SYM_BITS - CODE_EXTRA));
        d.normalize();
        d
    }

    fn read_byte(&mut self) -> u32 {
        if self.offs < self.storage { self.offs += 1; self.buf[self.offs as usize - 1] as u32 } else { 0 }
    }

    fn read_byte_from_end(&mut self) -> u32 {
        if self.end_offs < self.storage { self.end_offs += 1; self.buf[(self.storage - self.end_offs) as usize] as u32 } else { 0 }
    }

    fn normalize(&mut self) {
        while self.rng <= CODE_BOT {
            self.nbits_total += SYM_BITS as i32;
            self.rng <<= SYM_BITS;
            let mut sym = self.rem;
            self.rem = self.read_byte();
            sym = (sym << SYM_BITS | self.rem) >> (SYM_BITS - CODE_EXTRA);
            self.val = ((self.val << SYM_BITS).wrapping_add(255 & !sym)) & (CODE_TOP - 1);
        }
    }

    /// The cumulative frequency of the next symbol out of `ft`; `update` must follow.
    pub fn decode(&mut self, ft: u32) -> u32 {
        self.ext = self.rng / ft;
        let s = self.val / self.ext;
        ft - (s + 1).min(ft)
    }

    /// As `decode` with `ft` = 2^bits.
    pub fn decode_bin(&mut self, bits: u32) -> u32 {
        self.ext = self.rng >> bits;
        let s = self.val / self.ext;
        (1 << bits) - (s + 1).min(1 << bits)
    }

    pub fn update(&mut self, fl: u32, fh: u32, ft: u32) {
        let s = self.ext.wrapping_mul(ft - fh);
        self.val = self.val.wrapping_sub(s);
        self.rng = if fl > 0 { self.ext.wrapping_mul(fh - fl) } else { self.rng.wrapping_sub(s) };
        self.normalize();
    }

    /// A bit whose chance of being one is 1/2^logp.
    pub fn bit_logp(&mut self, logp: u32) -> bool {
        let (r, d) = (self.rng, self.val);
        let s = r >> logp;
        let one = d < s;
        if !one { self.val = d - s; }
        self.rng = if one { s } else { r - s };
        self.normalize();
        one
    }

    /// A symbol by an inverse cumulative table of 2^ftb.
    pub fn icdf(&mut self, icdf: &[u8], ftb: u32) -> usize {
        let (mut s, d) = (self.rng, self.val);
        let r = s >> ftb;
        let mut ret = 0usize;
        let mut t;
        loop {
            t = s;
            s = r.wrapping_mul(icdf[ret] as u32);
            if d >= s { break; }
            ret += 1;
            // A table always ends in 0, so the loop ends; a damaged table cannot come from a stream.
            if ret >= icdf.len() { s = 0; break; }
        }
        self.val = d.wrapping_sub(s);
        self.rng = t.wrapping_sub(s);
        self.normalize();
        ret
    }

    /// An integer uniformly in 0..ft (ft > 1).
    pub fn uint(&mut self, ft: u32) -> u32 {
        let ft1 = ft - 1;
        let mut ftb = ilog(ft1) as u32;
        if ftb > UINT_BITS {
            ftb -= UINT_BITS;
            let f = (ft1 >> ftb) + 1;
            let s = self.decode(f);
            self.update(s, s + 1, f);
            let t = s << ftb | self.bits(ftb);
            if t <= ft1 { return t; }
            self.error = true;
            ft1
        } else {
            let s = self.decode(ft);
            self.update(s, s + 1, ft);
            s
        }
    }

    /// Raw bits from the end of the frame.
    pub fn bits(&mut self, bits: u32) -> u32 {
        let (mut window, mut available) = (self.end_window, self.nend_bits);
        if (available as u32) < bits {
            loop {
                window |= self.read_byte_from_end() << available;
                available += SYM_BITS as i32;
                if available > 32 - SYM_BITS as i32 { break; }
            }
        }
        let ret = if bits == 32 { window } else { window & ((1u32 << bits) - 1) };
        window = if bits == 32 { 0 } else { window >> bits };
        available -= bits as i32;
        self.end_window = window;
        self.nend_bits = available;
        self.nbits_total += bits as i32;
        ret
    }

    /// Whole bits used so far, rounded up.
    pub fn tell(&self) -> i32 { self.nbits_total - ilog(self.rng) }

    /// Eighth bits used so far.
    pub fn tell_frac(&self) -> u32 {
        let nbits = (self.nbits_total as u32) << BITRES;
        let mut l = ilog(self.rng) as u32;
        let mut r = self.rng >> (l - 16);
        for _ in 0..BITRES {
            r = r * r >> 15;
            let b = r >> 16;
            l = l << 1 | b;
            r >>= b;
        }
        nbits.wrapping_sub(l)
    }

    /// Counts the rest of the frame as read, as a silent CELT frame does.
    pub fn skip_to(&mut self, bits: i32) { self.nbits_total += bits - self.tell(); }

    /// The frame's length in bytes; a later layer may shorten it (`shrink`).
    pub fn storage(&self) -> u32 { self.storage }

    /// Gives up the last `bytes` of the frame (the redundant CELT frame of a SILK or hybrid one).
    pub fn shrink(&mut self, bytes: u32) { self.storage -= bytes.min(self.storage); }
}

/// What a range decoder reads, written: symbols only, as the speech layer has no raw bits.
#[derive(Clone)]
pub struct Writer {
    buf: Vec<u8>,
    /// The state after the last symbol: the decoder has the same once it has read as many.
    pub rng: u32,
    val: u32,
    // A byte not yet safe from a carry, and how many of ones follow it.
    rem: Option<u8>,
    ext: u32,
}

impl Writer {
    pub fn new() -> Self { Writer { buf: Vec::new(), rng: CODE_TOP, val: 0, rem: None, ext: 0 } }

    // Nine bits: a byte and the carry into those before it.
    fn carry_out(&mut self, c: u32) {
        if c == 255 { self.ext += 1; return; }
        let carry = (c >> SYM_BITS) as u8;
        if let Some(rem) = self.rem { self.buf.push(rem.wrapping_add(carry)); }
        for _ in 0..self.ext { self.buf.push(255u8.wrapping_add(carry)); }
        (self.ext, self.rem) = (0, Some(c as u8));
    }

    fn normalize(&mut self) {
        while self.rng <= CODE_BOT {
            self.carry_out(self.val >> 23);
            self.val = (self.val << SYM_BITS) & (CODE_TOP - 1);
            self.rng <<= SYM_BITS;
        }
    }

    /// A bit whose chance of being one is 1/2^logp.
    pub fn bit_logp(&mut self, one: bool, logp: u32) {
        let s = self.rng >> logp;
        let r = self.rng - s;
        if one { self.val += r; }
        self.rng = if one { s } else { r };
        self.normalize();
    }

    /// A symbol by an inverse cumulative table of 256.
    pub fn icdf(&mut self, symbol: usize, icdf: &[u8]) {
        let r = self.rng >> 8;
        if symbol > 0 {
            self.val += self.rng - r * icdf[symbol - 1] as u32;
            self.rng = r * (icdf[symbol - 1] - icdf[symbol]) as u32;
        } else {
            self.rng -= r * icdf[0] as u32;
        }
        self.normalize();
    }

    /// The fewest bytes that are read as the symbols written, whatever follows them.
    pub fn done(mut self) -> Vec<u8> {
        let mut l = 32 - ilog(self.rng);
        let mut mask = (CODE_TOP - 1) >> l;
        let mut end = (self.val + mask) & !mask;
        if end | mask >= self.val + self.rng {
            l += 1;
            mask >>= 1;
            end = (self.val + mask) & !mask;
        }
        while l > 0 {
            self.carry_out(end >> 23);
            end = (end << SYM_BITS) & (CODE_TOP - 1);
            l -= SYM_BITS as i32;
        }
        if self.rem.is_some() || self.ext > 0 { self.carry_out(0); }
        self.buf
    }
}
