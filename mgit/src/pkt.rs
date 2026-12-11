//! Git `pkt-line` framing and sideband demultiplexing (650-DEV-0001).
//! Enforces Git's exact packet bound (`MAX_PKT_LEN = 65520`, payload `MAX_PAYLOAD = 65516`) and refuses malformed hex
//! headers, reserved length `0003`, lengths above `fff0`, truncated payloads and remote error packets.
#![forbid(unsafe_code)]

use alloc::string::String;
use alloc::vec::Vec;
use crate::sha1::hex_nibble;

/// Maximum total `pkt-line` length including the 4-byte hex header (`0xfff0`).
pub const MAX_PKT_LEN: usize = 65_520;
/// Maximum payload bytes in one `pkt-line` (`65520 - 4`).
pub const MAX_PAYLOAD: usize = MAX_PKT_LEN - 4;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Error {
    /// Fewer than 4 header bytes or fewer payload bytes than the header names.
    Truncated,
    /// Header contains a non-hexadecimal byte.
    BadHex,
    /// Length `0003` (reserved/invalid) or greater than `MAX_PKT_LEN` (`fff0`).
    BadLength(u16),
    /// Payload given to encoder exceeds `MAX_PAYLOAD`.
    PayloadTooLarge(usize),
    /// Empty sideband packet or unknown sideband channel (`0` or `> 3`).
    BadSideband(u8),
    /// Server reported `ERR ...` or sideband channel 3 error.
    Remote(String),
}

/// One decoded `pkt-line` frame.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pkt<'a> {
    /// `0000`: end of message or section.
    Flush,
    /// `0001`: protocol v2 section delimiter.
    Delim,
    /// `0002`: protocol v2 response end.
    ResponseEnd,
    /// `0004..=fff0`: payload bytes (without the 4-byte length header).
    Data(&'a [u8]),
}

/// Decodes one `pkt-line` from the start of `input`, returning `(frame, remaining_slice)`.
pub fn decode(input: &[u8]) -> Result<(Pkt<'_>, &[u8]), Error> {
    if input.len() < 4 {
        return Err(Error::Truncated);
    }
    let mut len: u16 = 0;
    for &b in &input[..4] {
        let nib = hex_nibble(b).ok_or(Error::BadHex)? as u16;
        len = (len << 4) | nib;
    }
    match len {
        0 => Ok((Pkt::Flush, &input[4..])),
        1 => Ok((Pkt::Delim, &input[4..])),
        2 => Ok((Pkt::ResponseEnd, &input[4..])),
        3 => Err(Error::BadLength(3)),
        n if (n as usize) > MAX_PKT_LEN => Err(Error::BadLength(n)),
        n => {
            let total = n as usize;
            if input.len() < total {
                return Err(Error::Truncated);
            }
            Ok((Pkt::Data(&input[4..total]), &input[total..]))
        }
    }
}

/// Iterator over a `pkt-line` buffer.
pub struct Reader<'a> {
    rest: &'a [u8],
}

impl<'a> Reader<'a> {
    pub const fn new(data: &'a [u8]) -> Self {
        Self { rest: data }
    }

    pub const fn is_empty(&self) -> bool {
        self.rest.is_empty()
    }

    pub const fn remaining(&self) -> &'a [u8] {
        self.rest
    }

    pub fn next_pkt(&mut self) -> Result<Option<Pkt<'a>>, Error> {
        if self.rest.is_empty() {
            return Ok(None);
        }
        let (pkt, rest) = decode(self.rest)?;
        self.rest = rest;
        Ok(Some(pkt))
    }
}

/// Appends a data `pkt-line` (`4-hex-len` + `payload`) to `out`.
#[allow(dead_code)]
pub fn encode_data(payload: &[u8], out: &mut Vec<u8>) -> Result<(), Error> {
    if payload.len() > MAX_PAYLOAD {
        return Err(Error::PayloadTooLarge(payload.len()));
    }
    let total = (payload.len() + 4) as u16;
    const HEX: &[u8; 16] = b"0123456789abcdef";
    out.extend_from_slice(&[
        HEX[((total >> 12) & 0xF) as usize],
        HEX[((total >> 8) & 0xF) as usize],
        HEX[((total >> 4) & 0xF) as usize],
        HEX[(total & 0xF) as usize],
    ]);
    out.extend_from_slice(payload);
    Ok(())
}

/// Appends a text `pkt-line` ending in `\n` to `out`.
pub fn encode_line(line: &str, out: &mut Vec<u8>) -> Result<(), Error> {
    let need_nl = !line.ends_with('\n');
    let payload_len = line.len() + usize::from(need_nl);
    if payload_len > MAX_PAYLOAD {
        return Err(Error::PayloadTooLarge(payload_len));
    }
    let total = (payload_len + 4) as u16;
    const HEX: &[u8; 16] = b"0123456789abcdef";
    out.extend_from_slice(&[
        HEX[((total >> 12) & 0xF) as usize],
        HEX[((total >> 8) & 0xF) as usize],
        HEX[((total >> 4) & 0xF) as usize],
        HEX[(total & 0xF) as usize],
    ]);
    out.extend_from_slice(line.as_bytes());
    if need_nl {
        out.push(b'\n');
    }
    Ok(())
}

pub fn encode_flush(out: &mut Vec<u8>) {
    out.extend_from_slice(b"0000");
}

pub fn encode_delim(out: &mut Vec<u8>) {
    out.extend_from_slice(b"0001");
}

/// Strips a single trailing `\n` (or `\r\n`) from a `pkt-line` payload.
pub fn trim_lf(bytes: &[u8]) -> &[u8] {
    let bytes = bytes.strip_suffix(b"\n").unwrap_or(bytes);
    bytes.strip_suffix(b"\r").unwrap_or(bytes)
}

/// Printable ASCII summary of an untrusted remote message (bounded to 160 bytes).
pub fn clean_message(bytes: &[u8]) -> String {
    let bytes = trim_lf(bytes);
    let mut s = String::new();
    for &b in bytes.iter().take(160) {
        s.push(if (0x20..0x7F).contains(&b) { b as char } else { '?' });
    }
    s
}

/// Sideband channel decoded from a `Data` packet when `side-band` or `side-band-64k` is active.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Sideband<'a> {
    /// Channel 1: packfile bytes.
    Pack(&'a [u8]),
    /// Channel 2: remote progress text.
    Progress(&'a [u8]),
}

/// Demultiplexes one `pkt-line` data payload under Git's sideband protocol.
pub fn decode_sideband(payload: &[u8]) -> Result<Sideband<'_>, Error> {
    let Some((&band, rest)) = payload.split_first() else {
        return Err(Error::BadSideband(0));
    };
    match band {
        1 => Ok(Sideband::Pack(rest)),
        2 => Ok(Sideband::Progress(rest)),
        3 => Err(Error::Remote(clean_message(rest))),
        other => Err(Error::BadSideband(other)),
    }
}
