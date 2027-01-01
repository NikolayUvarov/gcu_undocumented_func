//! The AIC8800D80's SDIO bus (205-DRV-0141): function 1 carries both the firmware's messages and the data, through the
//! D80's own ("v3") registers: its interrupt enable and pending bits, the word that wakes it, the firmware's free buffers
//! (flow control), the receive status (a count of 512-byte blocks, or byte mode), the two FIFOs. A frame goes out padded
//! to whole blocks with a zero tail word; what comes in is a run of records, each a 4-byte header (length, type) and its
//! bytes. Facts from Linux's aic8800_bsp (aicsdio.c, aicsdio.h, aic_bsp_txrxif.c) and aic8800_fdrv (aicwf_sdio.c,
//! aicwf_txrxif.c), orangepi-xunlong/linux-orangepi 3de7a14a, read for the interface only; no code taken. The CMD52 and
//! CMD53 primitives come through `Sdio`, so the host tests drive this against a model of the chip.
use crate::{host, sdio};

/// Function 1: messages and data on the D80 (function 2 is only its bootloader's identity).
pub const WLAN: u8 = 1;
/// The block size set on function 1, and the unit a transfer is padded to.
pub const BLOCK: usize = 512;
/// One firmware buffer: a message of `n` bytes needs more than `n / BUFFER` credits.
pub const BUFFER: usize = 1536;
/// The zero word that ends a frame which does not fill its last block.
pub const TAIL: usize = 4;

// Function 1's v3 registers (CMD52).
pub const INTR_ENABLE: u32 = 0x00;
pub const INTR_PENDING: u32 = 0x01;
pub const INTR_TO_DEVICE: u32 = 0x02;
pub const FLOW_CTRL_Q1: u32 = 0x03;
pub const MISC_INT_STATUS: u32 = 0x04;
pub const BYTEMODE_LEN: u32 = 0x05;
pub const BYTEMODE_LEN_MSB: u32 = 0x06;
pub const BYTEMODE_ENABLE: u32 = 0x07;
pub const MISC_CTRL: u32 = 0x08;
pub const FLOW_CTRL_Q2: u32 = 0x09;
pub const CLK_TEST_RESULT: u32 = 0x0A;
/// The FIFOs (CMD53 at a fixed address).
pub const RD_FIFO: u32 = 0x0F;
pub const WR_FIFO: u32 = 0x10;

// Function 0: the CCCR's interrupt enable, and the vendor bytes the BSP writes.
pub const CCCR_INT_ENABLE: u32 = 0x04;
pub const F0_VENDOR_F2: u32 = 0xF2;
pub const F0_IOPAD_DELAY: u32 = 0xF1;

// Values written.
/// CCCR 0x04: the master enable and functions 1 and 2.
pub const F0_INTERRUPTS: u8 = 0x07;
/// INTR_ENABLE on function 1.
pub const INTERRUPTS: u8 = 0x07;
pub const F0_VENDOR_VALUE: u8 = 0x7F;
/// BYTEMODE_ENABLE's 1: no byte mode.
pub const NO_BYTE_MODE: u8 = 0x01;
/// INTR_TO_DEVICE: wake (D80), allow sleep, and the BSP's last word once the firmware runs.
pub const WAKE: u8 = 0x11;
pub const SLEEP: u8 = 0x02;
pub const HOST_READY: u8 = 0x04;
/// INTR_PENDING's bit once awake, and the device-to-host soft interrupt it clears.
pub const AWAKE: u8 = 0x10;
pub const SOFT_IRQ: u8 = 0x01;
/// MISC_INT_STATUS's bit for an interrupt besides data.
pub const OTHER: u8 = 0x80;

/// A record's header, and the hardware RX header a data record's length leaves out.
pub const RECORD_HEADER: usize = 4;
pub const RX_HW_HEADER: usize = 60;
/// Record types: data both ways (bit 4 clear), the configuration channel's (bit 4 set) and its kinds.
pub const TYPE_DATA: u8 = 0x01;
pub const TYPE_CFG: u8 = 0x10;
pub const TYPE_MESSAGE: u8 = 0x11;
pub const TYPE_DATA_CFM: u8 = 0x12;
pub const TYPE_PRINT: u8 = 0x13;

/// The most blocks one receive status names (function 1's block mode, 0x70).
pub const RX_BLOCKS_MAX: usize = 0x70;

/// Waits: the wake-up's poll and its tries, the credits' polls, the receive's.
pub const WAKE_POLL_NS: u64 = 200_000;
pub const WAKE_POLLS: u32 = 10;
pub const WAKE_WRITES: u32 = 20;
pub const CREDIT_NS: u64 = 1_000_000_000;
/// A frame of the station's waits no longer than this for buffers: the driver serves nothing else meanwhile, and `wlan` offers it again.
pub const FRAME_CREDIT_NS: u64 = 1_000_000;
/// Function 1's IO_READY awaited this long after its enable.
pub const ENABLE_NS: u64 = 100_000_000;

/// CMD52 and CMD53 as the bus needs them, with a clock; one implementation drives sunxi_mmc, the tests a model.
pub trait Sdio {
    type Fault: Copy + core::fmt::Debug + PartialEq;
    fn read_byte(&mut self, function: u8, address: u32) -> Result<u8, Self::Fault>;
    fn write_byte(&mut self, function: u8, address: u32, value: u8) -> Result<(), Self::Fault>;
    /// CMD53 reads at a fixed address of `out.len()` bytes, a multiple of 4: whole blocks, then the rest in byte mode.
    fn read_fifo(&mut self, function: u8, address: u32, out: &mut [u8]) -> Result<(), Self::Fault>;
    fn write_fifo(&mut self, function: u8, address: u32, data: &[u8]) -> Result<(), Self::Fault>;
    fn set_block_size(&mut self, function: u8, size: u16) -> Result<(), Self::Fault>;
    fn enable(&mut self, function: u8) -> Result<(), Self::Fault>;
    /// The chip's interrupt let through to the CPU, or kept back; a bus without one does nothing.
    fn card_interrupt(&mut self, _on: bool) {}
    fn now_ns(&mut self) -> u64;
    fn pause(&mut self, ns: u64);
}

/// The Allwinner controller (sunxi_mmc) as the bus.
impl<B: host::Bus, C: host::Clock> Sdio for host::Host<B, C> {
    type Fault = sdio::Error;
    fn read_byte(&mut self, function: u8, address: u32) -> Result<u8, sdio::Error> { Ok(sdio::read_byte(self, function, address)?) }
    fn write_byte(&mut self, function: u8, address: u32, value: u8) -> Result<(), sdio::Error> { Ok(sdio::write_byte(self, function, address, value)?) }
    fn read_fifo(&mut self, function: u8, address: u32, out: &mut [u8]) -> Result<(), sdio::Error> { sdio::read(self, function, address, false, BLOCK, out) }
    fn write_fifo(&mut self, function: u8, address: u32, data: &[u8]) -> Result<(), sdio::Error> { sdio::write(self, function, address, false, BLOCK, data) }
    fn set_block_size(&mut self, function: u8, size: u16) -> Result<(), sdio::Error> { Ok(sdio::set_block_size(self, function, size)?) }
    fn enable(&mut self, function: u8) -> Result<(), sdio::Error> { sdio::enable(self, function, ENABLE_NS) }
    fn card_interrupt(&mut self, on: bool) { host::Host::card_interrupt(self, on) }
    fn now_ns(&mut self) -> u64 { host::Clock::now_ns(&mut self.clock) }
    fn pause(&mut self, ns: u64) { host::Host::pause(self, ns) }
}

/// Why the bus did not do it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Error<F> {
    Bus(F),
    /// INTR_PENDING never showed AWAKE after the wake-up word.
    Asleep(u8),
    /// The firmware's credits did not cover the frame by the deadline: the last credits read, the bytes to send.
    NoCredit(u8, usize),
    /// A frame or a read that does not fit its buffer, or a length the bus cannot move.
    Length(usize),
    /// A receive status asking more than the receive buffer: the bytes, drained and dropped.
    TooLong(usize),
    /// A record that runs past what was read, or a message shorter than its header says.
    Record(Bad),
    /// No confirm of this request within the deadline.
    Timeout(u16),
}

impl<F> From<Bad> for Error<F> { fn from(bad: Bad) -> Self { Error::Record(bad) } }

/// A malformed record or message: where it starts, and the length it claims.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Bad {
    /// A record whose bytes run past the read: its offset, its claimed length.
    Overrun(usize, usize),
    /// A message shorter than its own header, or whose parameter length runs past its record.
    Short(usize, usize),
    /// A parameter block shorter than its structure: the bytes there, the bytes needed.
    Param(usize, usize),
    /// A field out of its range.
    Field(&'static str, u32),
}

/// Function 1 set up as aicbsp does before the firmware load: 512-byte blocks, enabled, F0 0xF2 and 1 ms, byte mode off,
/// then the interrupts on (CCCR and function 1) as its bus start does. Raising the card clock is the caller's.
pub fn init<S: Sdio>(s: &mut S) -> Result<(), Error<S::Fault>> {
    s.set_block_size(WLAN, BLOCK as u16).map_err(Error::Bus)?;
    s.enable(WLAN).map_err(Error::Bus)?;
    s.write_byte(0, F0_VENDOR_F2, F0_VENDOR_VALUE).map_err(Error::Bus)?;
    s.pause(1_000_000);
    s.write_byte(WLAN, BYTEMODE_ENABLE, NO_BYTE_MODE).map_err(Error::Bus)?;
    interrupts(s)
}

/// The interrupt enables of the bus start (both drivers do it again at their start).
pub fn interrupts<S: Sdio>(s: &mut S) -> Result<(), Error<S::Fault>> {
    s.write_byte(0, CCCR_INT_ENABLE, F0_INTERRUPTS).map_err(Error::Bus)?;
    s.write_byte(WLAN, INTR_ENABLE, INTERRUPTS).map_err(Error::Bus)
}

/// The chip woken: WAKE into INTR_TO_DEVICE until INTR_PENDING shows AWAKE (aicbsp's 20 writes of 10 polls each).
pub fn wake<S: Sdio>(s: &mut S) -> Result<(), Error<S::Fault>> {
    let mut last = 0;
    for _ in 0..WAKE_WRITES {
        s.write_byte(WLAN, INTR_TO_DEVICE, WAKE).map_err(Error::Bus)?;
        for _ in 0..WAKE_POLLS {
            last = s.read_byte(WLAN, INTR_PENDING).map_err(Error::Bus)?;
            if last & AWAKE != 0 { return Ok(()); }
            s.pause(WAKE_POLL_NS);
        }
    }
    Err(Error::Asleep(last))
}

/// Polls of INTR_TO_DEVICE after the wake word before a message, and their spacing (aic8800_fdrv's power control).
pub const TAKE_POLLS: u32 = 50;
pub const TAKE_POLL_NS: u64 = 200_000;

/// The wake word as aic8800_fdrv's power control gives it before a message: WAKE into INTR_TO_DEVICE, then that register
/// read until the chip clears its bit 0. The polls it took; None when it did not clear in TAKE_POLLS (Linux goes on).
pub fn wake_taken<S: Sdio>(s: &mut S) -> Result<Option<u32>, Error<S::Fault>> {
    s.write_byte(WLAN, INTR_TO_DEVICE, WAKE).map_err(Error::Bus)?;
    for n in 0..TAKE_POLLS {
        if s.read_byte(WLAN, INTR_TO_DEVICE).map_err(Error::Bus)? & 0x01 == 0 { return Ok(Some(n)); }
        s.pause(TAKE_POLL_NS);
    }
    Ok(None)
}

// The pause before the n-th poll of the credits: 200 µs, then 2 ms, then 10 ms (Linux's schedule).
fn credit_pause(n: u32) -> u64 { if n < 30 { 200_000 } else if n < 40 { 2_000_000 } else { 10_000_000 } }

/// The firmware's free buffers once `enough` says they suffice, polled until `limit_ns`; else the last count read.
pub fn credits<S: Sdio>(s: &mut S, limit_ns: u64, enough: impl Fn(u8) -> bool) -> Result<u8, Error<S::Fault>> {
    let start = s.now_ns();
    let mut n = 0;
    loop {
        let count = s.read_byte(WLAN, FLOW_CTRL_Q1).map_err(Error::Bus)?;
        if enough(count) { return Ok(count); }
        if s.now_ns().saturating_sub(start) >= limit_ns { return Err(Error::NoCredit(count, 0)); }
        s.pause(credit_pause(n));
        n += 1;
    }
}

/// The bytes sent for a message of `length`: words, then a tail word and up to the next block past it (Linux's
/// `(len / 512 + 1) * 512`, so a frame 4 short of a block takes two), unless it fills its blocks.
pub fn message_length(length: usize) -> usize {
    let words = length.next_multiple_of(4);
    if words % BLOCK == 0 { words } else { ((words + TAIL) / BLOCK + 1) * BLOCK }
}

/// The bytes sent for data frames of `length` (each already word-aligned): a tail word unless the blocks are full, then
/// whole blocks.
pub fn data_length(length: usize) -> usize {
    let words = length.next_multiple_of(4);
    if words % BLOCK == 0 { words } else { (words + TAIL).next_multiple_of(BLOCK) }
}

/// A message frame of `length` bytes at the start of `buffer` sent: zeros to `message_length`, credits that cover it
/// (more buffers than its bytes fill), the write FIFO. The bytes sent.
pub fn send_message<S: Sdio>(s: &mut S, buffer: &mut [u8], length: usize) -> Result<usize, Error<S::Fault>> {
    let padded = message_length(length);
    if length == 0 || padded > buffer.len() { return Err(Error::Length(length)); }
    buffer[length..padded].fill(0);
    credits(s, CREDIT_NS, |count| count > 0 && padded < count as usize * BUFFER).map_err(|e| match e {
        Error::NoCredit(count, _) => Error::NoCredit(count, padded),
        other => other,
    })?;
    s.write_fifo(WLAN, WR_FIFO, &buffer[..padded]).map_err(Error::Bus)?;
    Ok(padded)
}

/// Data frames (`length` bytes of records at the start of `buffer`) sent once more than two buffers are free
/// (aic8800_fdrv's threshold), waited for `limit_ns` at most: padded with `data_length`. The bytes sent.
pub fn send_data<S: Sdio>(s: &mut S, buffer: &mut [u8], length: usize, limit_ns: u64) -> Result<usize, Error<S::Fault>> {
    let padded = data_length(length);
    if length == 0 || padded > buffer.len() { return Err(Error::Length(length)); }
    buffer[length..padded].fill(0);
    credits(s, limit_ns, |count| count > DATA_CREDITS_KEPT).map_err(|e| match e {
        Error::NoCredit(count, _) => Error::NoCredit(count, padded),
        other => other,
    })?;
    s.write_fifo(WLAN, WR_FIFO, &buffer[..padded]).map_err(Error::Bus)?;
    Ok(padded)
}

/// Credits data leaves to the messages.
pub const DATA_CREDITS_KEPT: u8 = 2;

/// What a receive status asks to read.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pending {
    None,
    /// `count` blocks; `second` is the status's other queue (Linux's "func2" branch), read through function 1 too.
    Blocks { count: u8, second: bool },
    /// Byte mode: the length is BYTEMODE_LEN's words.
    Bytes { second: bool },
}

/// MISC_INT_STATUS decoded as aic8800 decodes it: with bit 3 set it is past 120 for the second queue (127 byte mode,
/// else its low 3 bits in blocks); else 120 is byte mode and the low 7 bits are blocks.
pub fn decode(status: u8) -> Pending {
    if status == 0 { return Pending::None; }
    let second = (status | 0x08) > 120;
    if second {
        if status | 0x08 == 127 { Pending::Bytes { second } } else { Pending::Blocks { count: status & 0x07, second } }
    } else if status == 120 {
        Pending::Bytes { second }
    } else {
        Pending::Blocks { count: status & 0x7F, second }
    }
}

/// One receive: the status read, OTHER acknowledged (INTR_PENDING's SOFT_IRQ cleared), the bytes it names read from the
/// read FIFO into `out`. The bytes read, 0 when there was nothing; a status past `out` is drained through it and refused.
pub fn receive<S: Sdio>(s: &mut S, out: &mut [u8]) -> Result<usize, Error<S::Fault>> {
    let status = s.read_byte(WLAN, MISC_INT_STATUS).map_err(Error::Bus)?;
    if status & OTHER != 0 {
        let pending = s.read_byte(WLAN, INTR_PENDING).map_err(Error::Bus)?;
        s.write_byte(WLAN, INTR_PENDING, pending & !SOFT_IRQ).map_err(Error::Bus)?;
    }
    let length = match decode(status) {
        Pending::None => 0,
        Pending::Blocks { count, .. } => count as usize * BLOCK,
        Pending::Bytes { .. } => s.read_byte(WLAN, BYTEMODE_LEN).map_err(Error::Bus)? as usize * 4,
    };
    if length == 0 { return Ok(0); }
    if length > out.len() {
        // The FIFO is drained anyway, in pieces the buffer holds, so the next status is the chip's next.
        let piece = out.len() / BLOCK * BLOCK;
        if piece == 0 { return Err(Error::Length(out.len())); }
        let mut left = length;
        while left > 0 {
            let take = left.min(piece);
            s.read_fifo(WLAN, RD_FIFO, &mut out[..take]).map_err(Error::Bus)?;
            left -= take;
        }
        return Err(Error::TooLong(length));
    }
    s.read_fifo(WLAN, RD_FIFO, &mut out[..length]).map_err(Error::Bus)?;
    Ok(length)
}

/// One record of a read.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Record<'a> {
    /// A received frame: the record whole, its RX header (RX_HW_HEADER bytes) first.
    Data(&'a [u8]),
    /// A firmware message (E2A), its bytes after the record header.
    Message(&'a [u8]),
    /// Transmit confirms.
    DataConfirm(&'a [u8]),
    /// The firmware's log text.
    Print(&'a [u8]),
    /// A configuration record of another type.
    Other(u8, &'a [u8]),
}

/// The records of a read, in order, to a zero length or the end; one that runs past the read ends it with `Bad`.
pub struct Records<'a> { bytes: &'a [u8], at: usize, done: bool }

pub fn records(bytes: &[u8]) -> Records<'_> { Records { bytes, at: 0, done: false } }

impl<'a> Iterator for Records<'a> {
    type Item = Result<Record<'a>, Bad>;
    fn next(&mut self) -> Option<Self::Item> {
        if self.done || self.bytes.len() < self.at + RECORD_HEADER { return None; }
        let header = &self.bytes[self.at..self.at + RECORD_HEADER];
        let length = u16::from_le_bytes([header[0], header[1]]) as usize;
        if length == 0 { self.done = true; return None; }
        let kind = header[2];
        let start = self.at;
        if kind & TYPE_CFG == 0 {
            // A data record's length leaves out its RX header, which the record starts with.
            let total = length + RX_HW_HEADER;
            if start + total > self.bytes.len() { self.done = true; return Some(Err(Bad::Overrun(start, total))); }
            self.at = start + total.next_multiple_of(4);
            return Some(Ok(Record::Data(&self.bytes[start..start + total])));
        }
        let body = start + RECORD_HEADER;
        if body + length > self.bytes.len() { self.done = true; return Some(Err(Bad::Overrun(start, length))); }
        self.at = body + length.next_multiple_of(4);
        let bytes = &self.bytes[body..body + length];
        Some(Ok(match kind & 0x7F {
            TYPE_MESSAGE => Record::Message(bytes),
            TYPE_DATA_CFM => Record::DataConfirm(bytes),
            TYPE_PRINT => Record::Print(bytes),
            other => Record::Other(other, bytes),
        }))
    }
}

/// CRC-8 over x^8 + x^2 + x + 1 from 0, most significant bit first: the D80's check byte of a record header.
pub fn crc8(bytes: &[u8]) -> u8 {
    let mut crc = 0u8;
    for &byte in bytes {
        crc ^= byte;
        for _ in 0..8 { crc = if crc & 0x80 != 0 { crc << 1 ^ 0x07 } else { crc << 1 }; }
    }
    crc
}

/// A record header for a frame of `length` bytes after it (12 bits) of `kind`, with the D80's CRC-8 of its first three.
pub fn record_header(length: usize, kind: u8) -> [u8; RECORD_HEADER] {
    let low = length as u8;
    let high = (length >> 8) as u8 & 0x0F;
    [low, high, kind, crc8(&[low, high, kind])]
}
