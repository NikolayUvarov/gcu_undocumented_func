//! Qualcomm QMI wire header and TLV encoder/decoder (100005-MOB-0045, shared with 100005-MOB-0047).
//! Wire format follows public QMI / Linaro `libqrtr` specification (BSD-3-Clause, read for layouts only):
//! 7-byte header (`type: u8, txn_id: u16, msg_id: u16, msg_len: u16`) followed by TLVs (`tag: u8, len: u16, val[len]`).
#![allow(dead_code)]

pub const HEADER_SIZE: usize = 7;
pub const TLV_HEADER_SIZE: usize = 3;
pub const TLV_RESULT: u8 = 0x02;

pub const RESULT_SUCCESS: u16 = 0;
pub const RESULT_FAILURE: u16 = 1;

pub const ERR_NONE: u16 = 0;
pub const ERR_MALFORMED_MSG: u16 = 1;
pub const ERR_NO_MEMORY: u16 = 2;
pub const ERR_INTERNAL: u16 = 3;
pub const ERR_INVALID_HANDLE: u16 = 9;
pub const ERR_INVALID_ARG: u16 = 48;
pub const ERR_INVALID_TXN: u16 = 71;
pub const ERR_NOT_SUPPORTED: u16 = 94;

/// QMI control message type byte.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum MsgType {
    Request = 0x00,
    Response = 0x02,
    Indication = 0x04,
}

impl MsgType {
    pub fn from_u8(v: u8) -> Option<Self> {
        match v {
            0x00 => Some(Self::Request),
            0x02 => Some(Self::Response),
            0x04 => Some(Self::Indication),
            _ => None,
        }
    }
}

/// Decoded 7-byte QMI header.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Header {
    pub msg_type: MsgType,
    pub txn_id: u16,
    pub msg_id: u16,
    pub len: u16,
}

/// Standard QMI response result TLV (`0x02`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct QmiResult {
    pub result: u16,
    pub error: u16,
}

impl QmiResult {
    pub const SUCCESS: Self = Self { result: RESULT_SUCCESS, error: ERR_NONE };
    pub const fn failure(error: u16) -> Self { Self { result: RESULT_FAILURE, error } }
    pub const fn is_ok(self) -> bool { self.result == RESULT_SUCCESS && self.error == ERR_NONE }

    pub fn decode(bytes: &[u8]) -> Result<Self, Error> {
        if bytes.len() < 4 { return Err(Error::Truncated); }
        Ok(Self {
            result: u16::from_le_bytes([bytes[0], bytes[1]]),
            error: u16::from_le_bytes([bytes[2], bytes[3]]),
        })
    }
}

/// Monotonic non-zero QMI transaction ID allocator (wraps 1..=65535, never returning 0).
#[derive(Clone, Copy, Debug)]
pub struct TxnAlloc {
    next: u16,
}

impl TxnAlloc {
    pub const fn new() -> Self { Self { next: 1 } }
    pub fn next(&mut self) -> u16 {
        let id = self.next;
        self.next = self.next.wrapping_add(1);
        if self.next == 0 { self.next = 1; }
        id
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Error {
    BufferTooSmall,
    Truncated,
    BadMsgType(u8),
    MalformedTlv,
    StringTooLong,
    InvalidUtf8,
}

/// Encodes a QMI message (header + TLVs) into a caller-supplied buffer.
pub struct TlvWriter<'a> {
    buf: &'a mut [u8],
    pos: usize,
}

impl<'a> TlvWriter<'a> {
    pub fn new(buf: &'a mut [u8], msg_type: MsgType, txn_id: u16, msg_id: u16) -> Result<Self, Error> {
        if buf.len() < HEADER_SIZE { return Err(Error::BufferTooSmall); }
        buf[0] = msg_type as u8;
        buf[1..3].copy_from_slice(&txn_id.to_le_bytes());
        buf[3..5].copy_from_slice(&msg_id.to_le_bytes());
        buf[5..7].copy_from_slice(&0u16.to_le_bytes());
        Ok(Self { buf, pos: HEADER_SIZE })
    }

    pub fn bytes(&mut self, tag: u8, val: &[u8]) -> Result<&mut Self, Error> {
        if val.len() > u16::MAX as usize { return Err(Error::BufferTooSmall); }
        let need = TLV_HEADER_SIZE + val.len();
        if self.buf.len() - self.pos < need { return Err(Error::BufferTooSmall); }
        self.buf[self.pos] = tag;
        self.buf[self.pos + 1..self.pos + 3].copy_from_slice(&(val.len() as u16).to_le_bytes());
        self.buf[self.pos + 3..self.pos + 3 + val.len()].copy_from_slice(val);
        self.pos += need;
        Ok(self)
    }

    pub fn u8(&mut self, tag: u8, v: u8) -> Result<&mut Self, Error> { self.bytes(tag, &[v]) }
    pub fn bool(&mut self, tag: u8, v: bool) -> Result<&mut Self, Error> { self.u8(tag, if v { 1 } else { 0 }) }
    pub fn u16(&mut self, tag: u8, v: u16) -> Result<&mut Self, Error> { self.bytes(tag, &v.to_le_bytes()) }
    pub fn u32(&mut self, tag: u8, v: u32) -> Result<&mut Self, Error> { self.bytes(tag, &v.to_le_bytes()) }
    pub fn u64(&mut self, tag: u8, v: u64) -> Result<&mut Self, Error> { self.bytes(tag, &v.to_le_bytes()) }

    /// Writes a top-level QMI string TLV (raw UTF-8/ASCII bytes without NUL).
    pub fn str(&mut self, tag: u8, s: &str) -> Result<&mut Self, Error> { self.bytes(tag, s.as_bytes()) }

    /// Writes a TLV containing a 1-byte length-prefixed string.
    pub fn str_u8(&mut self, tag: u8, s: &str) -> Result<&mut Self, Error> {
        self.write_tlv(tag, |w| w.str_u8(s))
    }

    /// Writes a TLV containing a 2-byte LE length-prefixed string.
    pub fn str_u16(&mut self, tag: u8, s: &str) -> Result<&mut Self, Error> {
        self.write_tlv(tag, |w| w.str_u16(s))
    }

    /// Writes the standard response result TLV (`0x02`).
    pub fn result(&mut self, r: QmiResult) -> Result<&mut Self, Error> {
        let mut raw = [0u8; 4];
        raw[0..2].copy_from_slice(&r.result.to_le_bytes());
        raw[2..4].copy_from_slice(&r.error.to_le_bytes());
        self.bytes(TLV_RESULT, &raw)
    }

    /// Writes a composite TLV whose body is encoded via `SubWriter`, automatically patching the 16-bit TLV length.
    pub fn write_tlv<F>(&mut self, tag: u8, f: F) -> Result<&mut Self, Error>
    where
        F: FnOnce(&mut SubWriter<'_>) -> Result<(), Error>,
    {
        if self.buf.len() - self.pos < TLV_HEADER_SIZE { return Err(Error::BufferTooSmall); }
        let hdr_at = self.pos;
        let body_start = self.pos + TLV_HEADER_SIZE;
        let mut sub = SubWriter::new(&mut self.buf[body_start..]);
        f(&mut sub)?;
        let body_len = sub.written();
        if body_len > u16::MAX as usize { return Err(Error::BufferTooSmall); }
        self.buf[hdr_at] = tag;
        self.buf[hdr_at + 1..hdr_at + 3].copy_from_slice(&(body_len as u16).to_le_bytes());
        self.pos = body_start + body_len;
        Ok(self)
    }

    /// Patches the QMI header's payload length and returns the total encoded message length.
    pub fn finish(self) -> Result<usize, Error> {
        let body_len = self.pos - HEADER_SIZE;
        if body_len > u16::MAX as usize { return Err(Error::BufferTooSmall); }
        self.buf[5..7].copy_from_slice(&(body_len as u16).to_le_bytes());
        Ok(self.pos)
    }
}

/// Little-endian cursor for writing composite QMI TLV bodies (structs, nested strings, arrays).
pub struct SubWriter<'a> {
    buf: &'a mut [u8],
    pos: usize,
}

impl<'a> SubWriter<'a> {
    pub fn new(buf: &'a mut [u8]) -> Self { Self { buf, pos: 0 } }
    pub fn written(&self) -> usize { self.pos }

    pub fn bytes(&mut self, data: &[u8]) -> Result<(), Error> {
        if self.buf.len() - self.pos < data.len() { return Err(Error::BufferTooSmall); }
        self.buf[self.pos..self.pos + data.len()].copy_from_slice(data);
        self.pos += data.len();
        Ok(())
    }

    pub fn u8(&mut self, v: u8) -> Result<(), Error> { self.bytes(&[v]) }
    pub fn bool(&mut self, v: bool) -> Result<(), Error> { self.u8(if v { 1 } else { 0 }) }
    pub fn u16(&mut self, v: u16) -> Result<(), Error> { self.bytes(&v.to_le_bytes()) }
    pub fn u32(&mut self, v: u32) -> Result<(), Error> { self.bytes(&v.to_le_bytes()) }
    pub fn u64(&mut self, v: u64) -> Result<(), Error> { self.bytes(&v.to_le_bytes()) }

    /// Nested QMI string with 1-byte length prefix (max <= 255 bytes).
    pub fn str_u8(&mut self, s: &str) -> Result<(), Error> {
        let b = s.as_bytes();
        if b.len() > u8::MAX as usize { return Err(Error::StringTooLong); }
        self.u8(b.len() as u8)?;
        self.bytes(b)
    }

    /// Nested QMI string with 2-byte LE length prefix (for max > 256).
    pub fn str_u16(&mut self, s: &str) -> Result<(), Error> {
        let b = s.as_bytes();
        if b.len() > u16::MAX as usize { return Err(Error::StringTooLong); }
        self.u16(b.len() as u16)?;
        self.bytes(b)
    }

    /// Fixed-width zero-padded ASCII/byte array.
    pub fn fixed_bytes(&mut self, data: &[u8], width: usize) -> Result<(), Error> {
        if data.len() > width || self.buf.len() - self.pos < width { return Err(Error::BufferTooSmall); }
        self.buf[self.pos..self.pos + data.len()].copy_from_slice(data);
        for b in &mut self.buf[self.pos + data.len()..self.pos + width] { *b = 0; }
        self.pos += width;
        Ok(())
    }
}

/// Validated view over a decoded QMI message and its TLV stream.
#[derive(Clone, Copy)]
pub struct TlvReader<'a> {
    header: Header,
    body: &'a [u8],
}

impl<'a> TlvReader<'a> {
    /// Parses the 7-byte header and validates that all TLVs fit cleanly inside `data`.
    pub fn parse(data: &'a [u8]) -> Result<(Header, Self), Error> {
        if data.len() < HEADER_SIZE { return Err(Error::Truncated); }
        let msg_type = MsgType::from_u8(data[0]).ok_or(Error::BadMsgType(data[0]))?;
        let txn_id = u16::from_le_bytes([data[1], data[2]]);
        let msg_id = u16::from_le_bytes([data[3], data[4]]);
        let len = u16::from_le_bytes([data[5], data[6]]);
        let end = HEADER_SIZE + len as usize;
        if end > data.len() { return Err(Error::Truncated); }
        let body = &data[HEADER_SIZE..end];
        // Pre-validate TLV framing so later iteration/lookups never encounter corrupt bounds.
        let mut at = 0;
        while at < body.len() {
            if at + TLV_HEADER_SIZE > body.len() { return Err(Error::MalformedTlv); }
            let tlen = u16::from_le_bytes([body[at + 1], body[at + 2]]) as usize;
            let next = at + TLV_HEADER_SIZE + tlen;
            if next > body.len() { return Err(Error::MalformedTlv); }
            at = next;
        }
        let header = Header { msg_type, txn_id, msg_id, len };
        Ok((header, Self { header, body }))
    }

    pub fn header(&self) -> Header { self.header }
    pub fn iter(&self) -> TlvIter<'a> { TlvIter { body: self.body, pos: 0 } }
    pub fn find(&self, tag: u8) -> Option<&'a [u8]> { self.iter().find(|&(t, _)| t == tag).map(|(_, v)| v) }

    pub fn find_u8(&self, tag: u8) -> Option<u8> { self.find(tag).and_then(|v| v.first().copied()) }
    pub fn find_bool(&self, tag: u8) -> Option<bool> { self.find_u8(tag).map(|v| v != 0) }
    pub fn find_u16(&self, tag: u8) -> Option<u16> {
        self.find(tag).and_then(|v| (v.len() >= 2).then(|| u16::from_le_bytes([v[0], v[1]])))
    }
    pub fn find_u32(&self, tag: u8) -> Option<u32> {
        self.find(tag).and_then(|v| (v.len() >= 4).then(|| u32::from_le_bytes([v[0], v[1], v[2], v[3]])))
    }
    pub fn find_u64(&self, tag: u8) -> Option<u64> {
        self.find(tag).and_then(|v| {
            (v.len() >= 8).then(|| u64::from_le_bytes([v[0], v[1], v[2], v[3], v[4], v[5], v[6], v[7]]))
        })
    }
    pub fn find_str(&self, tag: u8) -> Option<&'a str> {
        let raw = self.find(tag)?;
        let trimmed = match raw.iter().position(|&b| b == 0) { Some(i) => &raw[..i], None => raw };
        core::str::from_utf8(trimmed).ok()
    }
    pub fn find_result(&self) -> Option<QmiResult> {
        self.find(TLV_RESULT).and_then(|v| QmiResult::decode(v).ok())
    }
}

/// Iterator over `(tag, value_bytes)` inside a validated QMI message.
pub struct TlvIter<'a> {
    body: &'a [u8],
    pos: usize,
}

impl<'a> Iterator for TlvIter<'a> {
    type Item = (u8, &'a [u8]);
    fn next(&mut self) -> Option<Self::Item> {
        if self.pos + TLV_HEADER_SIZE > self.body.len() { return None; }
        let tag = self.body[self.pos];
        let len = u16::from_le_bytes([self.body[self.pos + 1], self.body[self.pos + 2]]) as usize;
        let start = self.pos + TLV_HEADER_SIZE;
        let end = start + len;
        if end > self.body.len() { return None; }
        self.pos = end;
        Some((tag, &self.body[start..end]))
    }
}

/// Little-endian cursor for reading composite QMI TLV bodies.
#[derive(Clone, Copy)]
pub struct SubReader<'a> {
    data: &'a [u8],
    pos: usize,
}

impl<'a> SubReader<'a> {
    pub fn new(data: &'a [u8]) -> Self { Self { data, pos: 0 } }
    pub fn remaining(&self) -> usize { self.data.len() - self.pos }
    pub fn is_empty(&self) -> bool { self.pos >= self.data.len() }
    pub fn rest(&self) -> &'a [u8] { &self.data[self.pos..] }

    pub fn bytes(&mut self, n: usize) -> Result<&'a [u8], Error> {
        if self.remaining() < n { return Err(Error::Truncated); }
        let slice = &self.data[self.pos..self.pos + n];
        self.pos += n;
        Ok(slice)
    }

    pub fn u8(&mut self) -> Result<u8, Error> { Ok(self.bytes(1)?[0]) }
    pub fn bool(&mut self) -> Result<bool, Error> { Ok(self.u8()? != 0) }
    pub fn u16(&mut self) -> Result<u16, Error> { let b = self.bytes(2)?; Ok(u16::from_le_bytes([b[0], b[1]])) }
    pub fn u32(&mut self) -> Result<u32, Error> { let b = self.bytes(4)?; Ok(u32::from_le_bytes([b[0], b[1], b[2], b[3]])) }
    pub fn u64(&mut self) -> Result<u64, Error> {
        let b = self.bytes(8)?;
        Ok(u64::from_le_bytes([b[0], b[1], b[2], b[3], b[4], b[5], b[6], b[7]]))
    }

    pub fn str_u8(&mut self) -> Result<&'a str, Error> {
        let n = self.u8()? as usize;
        let b = self.bytes(n)?;
        let trimmed = match b.iter().position(|&c| c == 0) { Some(i) => &b[..i], None => b };
        core::str::from_utf8(trimmed).map_err(|_| Error::InvalidUtf8)
    }

    pub fn str_u16(&mut self) -> Result<&'a str, Error> {
        let n = self.u16()? as usize;
        let b = self.bytes(n)?;
        let trimmed = match b.iter().position(|&c| c == 0) { Some(i) => &b[..i], None => b };
        core::str::from_utf8(trimmed).map_err(|_| Error::InvalidUtf8)
    }

    pub fn fixed_cstr(&mut self, width: usize) -> Result<&'a str, Error> {
        let b = self.bytes(width)?;
        let trimmed = match b.iter().position(|&c| c == 0) { Some(i) => &b[..i], None => b };
        core::str::from_utf8(trimmed).map_err(|_| Error::InvalidUtf8)
    }
}
