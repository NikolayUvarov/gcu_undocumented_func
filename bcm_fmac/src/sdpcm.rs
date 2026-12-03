//! The frames between the host and a Broadcom FullMAC chip's firmware over SDIO function 2 (100004-MOB-0015): SDPCM,
//! a hardware header (the length and its complement) and a software header (sequence, channel, next length, data
//! offset; the firmware's flow control and its window of sequence numbers the host may send to); and on the control
//! channel BCDC, a command, its length, flags (its id, set or get, the interface, an error) and the firmware's status.
//! Written from what is publicly known of the protocol; Linux's brcmfmac (sdio.c, bcdc.c) was read as a check only.

/// The hardware header, the software header, both.
pub const HW_HEADER: usize = 4;
pub const SW_HEADER: usize = 8;
pub const HEADER: usize = HW_HEADER + SW_HEADER;
pub const CHANNEL_CONTROL: u8 = 0;
pub const CHANNEL_EVENT: u8 = 1;
pub const CHANNEL_DATA: u8 = 2;
pub const CHANNEL_GLOM: u8 = 3;
/// What the host reads of a frame first: both headers and the start of what follows.
pub const FIRST_READ: usize = 64;
/// The software headers' protocol version, told to the chip before function 2 (its SDIO core's mailbox data).
pub const VERSION: u32 = 4;

/// A frame's headers.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Header {
    /// The frame's bytes, headers included.
    pub length: u16,
    pub sequence: u8,
    pub channel: u8,
    /// The next frame's length in 16-byte units, 0 unknown.
    pub next: u8,
    /// Where the payload starts, from the frame's first byte.
    pub offset: u8,
    pub flow: u8,
    /// The last sequence number the host may send.
    pub window: u8,
}

/// A header that is none.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Bad {
    /// The length's complement is not.
    Checksum(u16, u16),
    /// Shorter than its headers.
    Short(u16),
    /// The payload's offset is inside the headers or past the frame.
    Offset(u8, u16),
}

fn u16_at(bytes: &[u8], at: usize) -> u16 { u16::from_le_bytes([bytes[at], bytes[at + 1]]) }
fn u32_at(bytes: &[u8], at: usize) -> u32 { u32::from_le_bytes([bytes[at], bytes[at + 1], bytes[at + 2], bytes[at + 3]]) }

/// The headers at the start of `frame` (HEADER bytes at least); None for no frame, both length words zero.
pub fn parse(frame: &[u8]) -> Result<Option<Header>, Bad> {
    let (length, check) = (u16_at(frame, 0), u16_at(frame, 2));
    if length == 0 && check == 0 { return Ok(None); }
    if length != !check { return Err(Bad::Checksum(length, check)); }
    if (length as usize) < HEADER { return Err(Bad::Short(length)); }
    let (first, second) = (u32_at(frame, 4), u32_at(frame, 8));
    let header = Header {
        length, sequence: first as u8, channel: (first >> 8 & 0xF) as u8, next: (first >> 16) as u8, offset: (first >> 24) as u8,
        flow: second as u8, window: (second >> 8) as u8,
    };
    if (header.offset as usize) < HEADER || header.offset as u16 > length { return Err(Bad::Offset(header.offset, length)); }
    Ok(Some(header))
}

/// The headers of a frame on `channel` with `sequence`, whose payload of `payload` bytes follows them, into out[..HEADER];
/// the frame's length.
pub fn header(out: &mut [u8], channel: u8, sequence: u8, payload: usize) -> usize {
    let length = (HEADER + payload) as u16;
    out[0..2].copy_from_slice(&length.to_le_bytes());
    out[2..4].copy_from_slice(&(!length).to_le_bytes());
    let first = sequence as u32 | ((channel & 0xF) as u32) << 8 | (HEADER as u32) << 24;
    out[4..8].copy_from_slice(&first.to_le_bytes());
    out[8..12].copy_from_slice(&0u32.to_le_bytes());
    length as usize
}

/// The bytes sent for a frame of `length`: past one block, whole blocks (as Linux's brcmfmac pads them); else words.
pub fn padded(length: usize, block: usize) -> usize { if length > block { length.next_multiple_of(block) } else { length.next_multiple_of(4) } }

/// Whether the host may send `sequence` under the firmware's `window` (both counting up and wrapping).
pub fn credit(sequence: u8, window: u8) -> bool { let ahead = window.wrapping_sub(sequence); ahead != 0 && ahead & 0x80 == 0 }

/// A window that is no more than this ahead of the host's sequence is taken; the firmware gives a few.
pub const WINDOW_MAX: u8 = 0x40;

/// BCDC: its header, the get and set of a variable, its flags.
pub const DCMD_HEADER: usize = 16;
pub const GET_VAR: u32 = 262;
pub const SET_VAR: u32 = 263;
/// Commands besides the variables' (WLC_*): the firmware's chanspec encoding, the radio up, a scan (to stop one).
pub const GET_VERSION: u32 = 1;
pub const UP: u32 = 2;
pub const SCAN: u32 = 50;
pub const GET_VALID_CHANNELS: u32 = 217;
/// The join's commands (phase 2b): infrastructure mode, the BSS joined, a join by SSID, leaving, the PMK.
pub const GET_INFRA: u32 = 19;
pub const SET_INFRA: u32 = 20;
pub const GET_BSSID: u32 = 23;
pub const SET_SSID: u32 = 26;
pub const DISASSOC: u32 = 52;
pub const SET_WSEC_PMK: u32 = 268;
pub const DCMD_ERROR: u32 = 1 << 0;
pub const DCMD_SET: u32 = 1 << 1;
/// What one control message carries at most (an Ethernet frame with its FCS, as the firmware takes it).
pub const DCMD_MAX: usize = 1518;

/// A BCDC request of `cmd` into out[..]: its header, then `data`, then zeros to `length` bytes of data; the bytes
/// written, the header's length being `length`.
pub fn dcmd(out: &mut [u8], cmd: u32, set: bool, interface: u8, id: u16, data: &[u8], length: usize) -> usize {
    let flags = (id as u32) << 16 | ((interface & 0xF) as u32) << 12 | if set { DCMD_SET } else { 0 };
    out[0..4].copy_from_slice(&cmd.to_le_bytes());
    out[4..8].copy_from_slice(&(length as u32).to_le_bytes());
    out[8..12].copy_from_slice(&flags.to_le_bytes());
    out[12..16].copy_from_slice(&0u32.to_le_bytes());
    out[DCMD_HEADER..DCMD_HEADER + data.len()].copy_from_slice(data);
    out[DCMD_HEADER + data.len()..DCMD_HEADER + length].fill(0);
    DCMD_HEADER + length
}

/// A BCDC answer's header.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Answer { pub cmd: u32, pub length: u32, pub flags: u32, pub status: u32 }

impl Answer {
    pub fn id(&self) -> u16 { (self.flags >> 16) as u16 }
    pub fn failed(&self) -> bool { self.flags & DCMD_ERROR != 0 }
}

/// The answer at the start of a control frame's payload.
pub fn answer(payload: &[u8]) -> Option<Answer> {
    (payload.len() >= DCMD_HEADER).then(|| Answer { cmd: u32_at(payload, 0), length: u32_at(payload, 4), flags: u32_at(payload, 8), status: u32_at(payload, 12) })
}

/// A variable's request into out[..]: its name, a NUL, and `value` (which a get leaves zero); its length.
pub fn variable(out: &mut [u8], name: &str, value: &[u8]) -> usize {
    out[..name.len()].copy_from_slice(name.as_bytes());
    out[name.len()] = 0;
    out[name.len() + 1..name.len() + 1 + value.len()].copy_from_slice(value);
    name.len() + 1 + value.len()
}

/// The firmware's download header (`clmload`'s value): flags (the first and last chunk, the handler's version 1 in
/// bits 15:12), the type (2: a CLM), the chunk's length, a CRC of 0; then the chunk.
pub const DLOAD_HEADER: usize = 12;
pub const DL_BEGIN: u16 = 0x0002;
pub const DL_END: u16 = 0x0004;
pub const DLOAD_VERSION: u16 = 1 << 12;
pub const DL_TYPE_CLM: u16 = 2;
/// A CLM blob goes in chunks of this many bytes at most (as Linux's brcmfmac sends it).
pub const CLM_CHUNK: usize = 1400;

/// One chunk of a CLM blob into out[..]: its header, then `chunk`; the bytes written.
pub fn dload(out: &mut [u8], first: bool, last: bool, chunk: &[u8]) -> usize {
    let flags = DLOAD_VERSION | if first { DL_BEGIN } else { 0 } | if last { DL_END } else { 0 };
    out[0..2].copy_from_slice(&flags.to_le_bytes());
    out[2..4].copy_from_slice(&DL_TYPE_CLM.to_le_bytes());
    out[4..8].copy_from_slice(&(chunk.len() as u32).to_le_bytes());
    out[8..12].copy_from_slice(&0u32.to_le_bytes());
    out[DLOAD_HEADER..DLOAD_HEADER + chunk.len()].copy_from_slice(chunk);
    DLOAD_HEADER + chunk.len()
}

/// The firmware's error code (BCME) by name, for the log.
pub fn error_name(code: i32) -> &'static str {
    match code {
        -1 => "ERROR", -2 => "BADARG", -3 => "BADOPTION", -4 => "NOTUP", -5 => "NOTDOWN", -7 => "NOTSTA", -9 => "RADIOOFF",
        -11 => "NOCLK", -14 => "BUFTOOSHORT", -15 => "BUFTOOLONG", -16 => "BUSY", -17 => "NOTASSOCIATED", -19 => "OUTOFRANGECHAN",
        -20 => "BADCHAN", -22 => "NORESOURCE", -23 => "UNSUPPORTED", -24 => "BADLEN", -25 => "NOTREADY", -26 => "EPERM",
        -27 => "NOMEM", -29 => "RANGE", -30 => "NOTFOUND", -37 => "VERSION", -43 => "SCANREJECT",
        _ => "?",
    }
}
