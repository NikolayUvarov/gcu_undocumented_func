//! A frame: header (version, channel, kind, flags, sequence, payload length; little-endian), payload, CRC-32C of both;
//! COBS-encoded and followed by a zero byte on the line. Version 2 (800-LNK-0026) adds an address after the version, so
//! several slaves can share one line: a version 1 receiver drops a version 2 frame, so it stays silent on such a line.
//! Protocol 3 (800-LNK-0061) puts a preamble byte before a frame where both ends agreed, and allows payloads to 8 KiB.
use crate::{cobs, crc};

pub const VERSION: u8 = 1;
/// The version of a frame with an address.
pub const VERSION_ADDRESSED: u8 = 2;
pub const HEADER: usize = 8;
/// A version 2 header: the address byte more.
pub const HEADER_ADDRESSED: usize = HEADER + 1;
pub const CRC: usize = 4;
/// The largest payload a frame carries (protocol 3, 800-LNK-0061); the ends agree on less in their negotiation.
pub const MAX_PAYLOAD: usize = 8192;
/// The largest payload of protocol 1, and of a hello: what an end that does not negotiate takes.
pub const V1_MAX_PAYLOAD: usize = 1024;
pub const MAX_FRAME: usize = HEADER_ADDRESSED + MAX_PAYLOAD + CRC;
/// The most bytes a run between zeros holds that can still be a frame: the frame COBS-encoded.
pub const MAX_RUN: usize = cobs::max_encoded(MAX_FRAME);
/// The byte before a frame's leading zero where both ends agreed (A, 800-LNK-0060): an RS-485 converter that turns its
/// driver on late damages it, not the zero. Its start bit is its only low bit, so a lost start bit loses it whole.
pub const PREAMBLE: u8 = 0xFF;
/// The most bytes a frame of `payload` bytes takes on the line: the preamble, a zero before the frame, which ends
/// whatever came before (a console's line on the same UART, noise, 800-LNK-0039), and the separating zero after it.
pub const fn wire_len(payload: usize) -> usize { 1 + cobs::max_encoded(HEADER_ADDRESSED + payload + CRC) + 2 }
pub const MAX_WIRE: usize = wire_len(MAX_PAYLOAD);
/// The addresses a slave may have on a shared line; 0 is none, a version 1 frame.
pub const ADDRESS_MAX: u8 = 247;

/// Where a frame goes and what it is. `seq` pairs a request with its answer. `address` is the slave's on a shared line,
/// 1 to ADDRESS_MAX, or 0 for a line with one slave (a version 1 frame).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Header { pub address: u8, pub channel: u8, pub kind: u8, pub flags: u8, pub seq: u16 }

/// `payload` framed into `out`, between a zero before and the separating zero after, with `preamble` the PREAMBLE byte
/// first; the bytes to send, or None when it does not fit.
pub fn encode(h: &Header, payload: &[u8], preamble: bool, out: &mut [u8]) -> Option<usize> {
    if preamble {
        *out.first_mut()? = PREAMBLE;
        return encode(h, payload, false, out.get_mut(1..)?).map(|n| n + 1);
    }
    if payload.len() > MAX_PAYLOAD || h.address > ADDRESS_MAX { return None; }
    let mut raw = [0u8; MAX_FRAME];
    let rest = [h.channel, h.kind, h.flags, h.seq as u8, (h.seq >> 8) as u8, payload.len() as u8, (payload.len() >> 8) as u8];
    let header = if h.address == 0 {
        raw[0] = VERSION;
        HEADER
    } else {
        raw[0] = VERSION_ADDRESSED;
        raw[1] = h.address;
        HEADER_ADDRESSED
    };
    raw[header - rest.len()..header].copy_from_slice(&rest);
    raw[header..header + payload.len()].copy_from_slice(payload);
    let end = header + payload.len();
    let crc = crc::crc32c(&raw[..end]);
    raw[end..end + CRC].copy_from_slice(&crc.to_le_bytes());
    *out.first_mut()? = 0;
    let n = cobs::encode(&raw[..end + CRC], out.get_mut(1..)?)?;
    *out.get_mut(n + 1)? = 0;
    Some(n + 2)
}

/// Frames gathered from the line's bytes. A frame that is malformed, too long or fails its CRC is counted and dropped;
/// the next zero byte starts afresh. A run of one byte is a preamble, whole or damaged: dropped, not counted.
pub struct Decoder { wire: [u8; MAX_RUN + 1], len: usize, overflow: bool, raw: [u8; MAX_FRAME], header: usize, payload_len: usize, pub dropped: u32 }

impl Default for Decoder { fn default() -> Self { Self::new() } }

impl Decoder {
    /// All zeros, so a static of it costs no bytes in a program's file.
    pub const fn new() -> Self { Self { wire: [0; MAX_RUN + 1], len: 0, overflow: false, raw: [0; MAX_FRAME], header: 0, payload_len: 0, dropped: 0 } }

    /// One byte from the line; a frame's header when it completes one, its payload then in `payload`.
    pub fn push(&mut self, byte: u8) -> Option<Header> {
        if byte != 0 {
            if self.len < MAX_RUN + 1 { self.wire[self.len] = byte; self.len += 1; } else { self.overflow = true; }
            return None;
        }
        let (len, overflow) = (self.len, self.overflow);
        self.len = 0;
        self.overflow = false;
        // No frame is shorter than 12 bytes: one byte before a zero is the preamble, or what the converter left of it.
        if len <= 1 { return None; }
        let header = if overflow { None } else { self.check(len) };
        if header.is_none() { self.dropped += 1; }
        header
    }

    fn check(&mut self, len: usize) -> Option<Header> {
        let n = cobs::decode(&self.wire[..len], &mut self.raw)?;
        if n < HEADER + CRC { return None; }
        let r = &self.raw;
        let (header, address) = match r[0] {
            VERSION => (HEADER, 0),
            VERSION_ADDRESSED if n >= HEADER_ADDRESSED + CRC && (1..=ADDRESS_MAX).contains(&r[1]) => (HEADER_ADDRESSED, r[1]),
            _ => return None,
        };
        let h = &r[header - 7..header];
        let payload_len = u16::from_le_bytes([h[5], h[6]]) as usize;
        if payload_len > MAX_PAYLOAD || n != header + payload_len + CRC { return None; }
        let end = header + payload_len;
        if crc::crc32c(&r[..end]).to_le_bytes() != r[end..end + CRC] { return None; }
        (self.header, self.payload_len) = (header, payload_len);
        Some(Header { address, channel: h[0], kind: h[1], flags: h[2], seq: u16::from_le_bytes([h[3], h[4]]) })
    }

    /// The payload of the frame `push` last returned.
    pub fn payload(&self) -> &[u8] { &self.raw[self.header..self.header + self.payload_len] }
}
