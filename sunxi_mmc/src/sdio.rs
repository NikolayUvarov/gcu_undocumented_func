//! An SDIO card behind the controller (host.rs), after the SD Specifications Part E1, SDIO Simplified Specification
//! (100004-MOB-0015): reset (RES), CMD5 until the card is ready, CMD3 and CMD7; its CCCR and its common CIS (the
//! manufacturer's and card's IDs); four data lines through the CCCR; CMD52, a register's byte, and CMD53, bytes or
//! blocks, at an incrementing or a fixed address; a function's enable, its ready bit awaited with a deadline, and its
//! block size. No `mind` here, so the host tests drive it against a model (tests/sdio_model.rs).
use crate::host::{Bus, Clock, Command, Data, Fault, Host, Response, What};

// The CCCR, function 0's registers.
pub const CCCR_REVISION: u32 = 0x00;
pub const IO_ENABLE: u32 = 0x02;
pub const IO_READY: u32 = 0x03;
pub const IO_ABORT: u32 = 0x06;
pub const BUS_CONTROL: u32 = 0x07;
pub const CAPABILITY: u32 = 0x08;
pub const CIS_POINTER: u32 = 0x09;
pub const BUS_SPEED: u32 = 0x13;
/// BUS_SPEED: the card can run at high speed (50 MHz), and the mode's field, of which this driver sets high speed alone.
pub const HIGH_SPEED_ABLE: u8 = 1 << 0;
pub const SPEED_MASK: u8 = 7 << 1;
pub const SPEED_HIGH: u8 = 1 << 1;
/// IO_ABORT's RES: the card's I/O part reset, back to before CMD5.
pub const RESET: u8 = 1 << 3;
/// BUS_CONTROL's bus width: 0b10 for four lines.
pub const WIDTH_MASK: u8 = 0x03;
pub const WIDTH_FOUR: u8 = 0x02;
/// CAPABILITY: a low-speed card, and one that has four lines all the same.
pub const LOW_SPEED: u8 = 1 << 6;
pub const FOUR_BIT_LOW_SPEED: u8 = 1 << 7;
/// Function `n`'s FBR, and in it the CIS pointer and the block size; function 0's block size is the CCCR's.
pub const fn fbr(function: u8) -> u32 { 0x100 * function as u32 }
pub const FBR_BLOCK_SIZE: u32 = 0x10;
/// The CIS area of every function.
pub const CIS_START: u32 = 0x0_1000;
pub const CIS_END: u32 = 0x1_7FFF;
// The tuples read.
const TUPLE_NULL: u8 = 0x00;
const TUPLE_MANFID: u8 = 0x20;
const TUPLE_FUNCE: u8 = 0x22;
const TUPLE_END: u8 = 0xFF;
/// The tuples walked at most, so a CIS that loops ends.
const TUPLES_MAX: usize = 64;

/// R4 (CMD5): the card ready, its I/O functions, a memory part, its voltages.
pub const R4_READY: u32 = 1 << 31;
pub const fn r4_functions(ocr: u32) -> u8 { (ocr >> 28 & 7) as u8 }
pub const R4_MEMORY: u32 = 1 << 27;
pub const OCR_MASK: u32 = 0x00FF_FFFF;
/// 3.2 to 3.4 V, the boards' fixed supply.
pub const OCR_VOLTAGES: u32 = 0x0030_0000;
/// R5's flags (bits 15:8 of its 32): CRC error, illegal command, error, function number, out of range; not the state.
pub const R5_ERRORS: u32 = 0xCB00;
/// R6's status (CMD3): CRC error, illegal command, error.
pub const R6_ERRORS: u32 = 0xE000;

/// CMD5 is repeated until the card is ready, within this (the specification's 1 s, with room).
pub const READY_NS: u64 = 2_000_000_000;
/// The first CMD5 is asked again while unanswered, within this.
pub const PROBE_NS: u64 = 50_000_000;
/// Between two CMD5, and between two reads of a function's ready bit.
pub const RETRY_NS: u64 = 10_000_000;
/// The most bytes of one CMD53 in byte mode.
pub const BYTES_MAX: usize = 512;
/// The most blocks of one CMD53 in block mode (its count's 9 bits; 0 would be a transfer without end, never used).
pub const BLOCKS_MAX: usize = 511;

/// A step of the card's set-up, for the log.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Step { Start, Clock, Idle, Probe, Ready, Address, Select, Cccr, Cis, Width }

impl Step {
    pub fn name(self) -> &'static str {
        match self {
            Step::Start => "THE CONTROLLER'S RESET", Step::Clock => "THE CARD CLOCK", Step::Idle => "CMD0 (GO_IDLE_STATE)",
            Step::Probe => "CMD5 (IO_SEND_OP_COND) WITHOUT VOLTAGES", Step::Ready => "CMD5 (IO_SEND_OP_COND)",
            Step::Address => "CMD3 (SEND_RELATIVE_ADDR)", Step::Select => "CMD7 (SELECT_CARD)", Step::Cccr => "THE CCCR'S READ",
            Step::Cis => "THE COMMON CIS'S READ", Step::Width => "THE BUS WIDTH (CCCR 0x07)",
        }
    }
}

/// Why no card was set up.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Failure {
    /// A command of `Step` failed.
    Fault(Step, Fault),
    /// CMD5's OCR has none of the voltages asked.
    Voltage(u32),
    /// CMD5's last R4: still busy at the deadline.
    NotReady(u32),
    /// A card with no I/O function.
    NoFunction(u32),
}

/// A request that did not reach the card.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Error {
    Fault(Fault),
    /// A length that is not a whole number of words, or of blocks, or more than one command moves.
    Length(usize),
    /// A function's ready bit not set within the deadline (its IO_READY).
    NotReady(u8),
}

impl From<Fault> for Error { fn from(fault: Fault) -> Self { Error::Fault(fault) } }

/// The card's clocks: the controller's divider while it is identified (400 kHz or less) and after.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Clocks { pub ident: u8, pub data: u8 }

/// The card clocks asked: to identify, and after (default speed).
pub const IDENT_HZ: u64 = 400_000;
pub const DATA_HZ: u64 = 25_000_000;
/// The most a card takes at high speed.
pub const HIGH_HZ: u64 = 50_000_000;
/// CMD0's initialization sequence, in card clocks; CMD0 is timed this many times each way, the shortest kept.
pub const SEQUENCE_CLOCKS: u64 = 80;
pub const TIMINGS: usize = 4;
/// The sequence timed undivided where it takes this or more (400 kHz or less), else at a divider that makes it so long.
pub const SLOW_NS: u64 = 200_000;

/// The card clock undivided, in Hz, timed on U-Boot's module clock (mmc1's 200 kHz on the Orange Pi Zero Plus 2).
pub fn card_clock<B: Bus, C: Clock>(host: &mut Host<B, C>) -> Result<u64, Fault> {
    host.start()?;
    host.width(false);
    let ns = time_sequence(host, 0)?;
    if ns >= SLOW_NS { return Ok(SEQUENCE_CLOCKS * 1_000_000_000 / ns); }
    let divider = SLOW_NS.div_ceil(ns.max(1)).clamp(1, 255) as u8;
    let ns = time_sequence(host, divider)?;
    Ok(SEQUENCE_CLOCKS * 2 * divider as u64 * 1_000_000_000 / ns.max(1))
}

// The 80 clocks' ns at `divider`: CMD0 with its initialization sequence less CMD0 without, the shortest of TIMINGS each.
fn time_sequence<B: Bus, C: Clock>(host: &mut Host<B, C>, divider: u8) -> Result<u64, Fault> {
    host.clock(divider)?;
    let mut shortest = [u64::MAX; 2];
    for _ in 0..TIMINGS {
        for (k, sequence) in [true, false].into_iter().enumerate() {
            let start = host.clock.now_ns();
            host.idle(sequence)?;
            shortest[k] = shortest[k].min(host.clock.now_ns().saturating_sub(start));
        }
    }
    Ok(shortest[0].saturating_sub(shortest[1]))
}

/// The least dividers that bring `hz` (taken a quarter faster, for the timing's error) to IDENT_HZ and to DATA_HZ.
pub fn clocks(hz: u64) -> Clocks {
    let fast = hz + hz / 4;
    let divider = |limit: u64| if fast <= limit { 0 } else { fast.div_ceil(2 * limit).min(255) as u8 };
    Clocks { ident: divider(IDENT_HZ), data: divider(DATA_HZ) }
}

/// The card as set up.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Card {
    pub rca: u16,
    /// CMD5's OCR, its voltages.
    pub ocr: u32,
    /// Its I/O functions, 1 to 7, and whether it has a memory part too (not driven).
    pub functions: u8,
    pub memory: bool,
    /// The CCCR's revision byte (CCCR in bits 3:0, SDIO in bits 7:4) and its capability.
    pub revision: u8,
    pub capability: u8,
    /// The common CIS's MANFID: the manufacturer, and the card's ID.
    pub vendor: u16,
    pub device: u16,
    /// FUNCE for function 0: the largest block, and TPLFE_MAX_TRAN_SPEED as coded.
    pub block_max: u16,
    pub speed: u8,
    pub four_bit: bool,
}

/// CMD52's argument: write, function, read after write, register, data.
pub const fn direct(write: bool, function: u8, raw: bool, address: u32, data: u8) -> u32 {
    (write as u32) << 31 | ((function & 7) as u32) << 28 | (raw as u32) << 27 | (address & 0x1_FFFF) << 9 | data as u32
}

/// CMD53's argument: write, function, block mode, incrementing address, address, count (bytes, 512 as 0; or blocks).
pub const fn extended(write: bool, function: u8, blocks: bool, incrementing: bool, address: u32, count: u16) -> u32 {
    (write as u32) << 31 | ((function & 7) as u32) << 28 | (blocks as u32) << 27 | (incrementing as u32) << 26 | (address & 0x1_FFFF) << 9 | (count & 0x1FF) as u32
}

// A response whose status has none of `errors`, as a fault of its command.
fn checked(result: Result<[u32; 4], Fault>, command: &Command, errors: u32) -> Result<u32, Fault> {
    let [status, ..] = result?;
    if status & errors != 0 { return Err(Fault::told(What::Status, command.index, command.arg, status)); }
    Ok(status)
}

/// The card set up from any state: its I/O reset (an error ignored: a card not yet set up does not answer), CMD0 with
/// the 80 clocks, CMD5 until ready on the voltages asked, its address and its selection at `clocks.ident`; the CCCR and
/// the common CIS; four lines where `four` and the card has them; then `clocks.data`, at default speed.
pub fn init<B: Bus, C: Clock>(host: &mut Host<B, C>, clocks: Clocks, four: bool) -> Result<Card, Failure> {
    let at = |step| move |fault| Failure::Fault(step, fault);
    host.start().map_err(at(Step::Start))?;
    host.width(false);
    host.clock(clocks.ident).map_err(at(Step::Clock))?;
    let _ = host.command(&Command::new(52, direct(true, 0, false, IO_ABORT, RESET), Response::Short), Data::None);
    host.command(&Command::new(0, 0, Response::None), Data::None).map_err(at(Step::Idle))?;
    // Just after RES the card does not answer yet (the AP6212 at 200 kHz: the second CMD5, 1 ms on): asked within PROBE_NS.
    let start = host.clock.now_ns();
    let probe = loop {
        match host.command(&Command::new(5, 0, Response::NoCrc), Data::None) {
            Ok([probe, ..]) => break probe,
            Err(fault) if fault.no_answer() && host.clock.now_ns().saturating_sub(start) < PROBE_NS => host.pause(RETRY_NS),
            Err(fault) => return Err(Failure::Fault(Step::Probe, fault)),
        }
    };
    if r4_functions(probe) == 0 { return Err(Failure::NoFunction(probe)); }
    let voltages = probe & OCR_MASK & OCR_VOLTAGES;
    if voltages == 0 { return Err(Failure::Voltage(probe)); }
    let start = host.clock.now_ns();
    let ocr = loop {
        let [ocr, ..] = host.command(&Command::new(5, voltages, Response::NoCrc), Data::None).map_err(at(Step::Ready))?;
        if ocr & R4_READY != 0 { break ocr; }
        if host.clock.now_ns().saturating_sub(start) >= READY_NS { return Err(Failure::NotReady(ocr)); }
        host.pause(RETRY_NS);
    };
    // An RCA of 0 is not one: the card is asked for another.
    let mut rca = 0;
    for _ in 0..3 {
        let command = Command::new(3, 0, Response::Short);
        rca = (checked(host.command(&command, Data::None), &command, R6_ERRORS).map_err(at(Step::Address))? >> 16) as u16;
        if rca != 0 { break; }
    }
    host.command(&Command::new(7, (rca as u32) << 16, Response::Busy), Data::None).map_err(at(Step::Select))?;
    let byte = |host: &mut Host<B, C>, address| read_byte(host, 0, address).map_err(at(Step::Cccr));
    let revision = byte(host, CCCR_REVISION)?;
    let capability = byte(host, CAPABILITY)?;
    let pointer = byte(host, CIS_POINTER)? as u32 | (byte(host, CIS_POINTER + 1)? as u32) << 8 | (byte(host, CIS_POINTER + 2)? as u32) << 16;
    let mut card = Card { rca, ocr, functions: r4_functions(ocr), memory: ocr & R4_MEMORY != 0, revision, capability, vendor: 0, device: 0, block_max: 0, speed: 0, four_bit: false };
    cis(host, pointer, |code, body| match (code, body) {
        (TUPLE_MANFID, [v0, v1, d0, d1, ..]) => { card.vendor = u16::from_le_bytes([*v0, *v1]); card.device = u16::from_le_bytes([*d0, *d1]); }
        (TUPLE_FUNCE, [0, b0, b1, speed, ..]) => { card.block_max = u16::from_le_bytes([*b0, *b1]); card.speed = *speed; }
        _ => {}
    }).map_err(at(Step::Cis))?;
    // A low-speed card has four lines only where it says so.
    if four && (capability & LOW_SPEED == 0 || capability & FOUR_BIT_LOW_SPEED != 0) {
        let control = read_byte(host, 0, BUS_CONTROL).map_err(at(Step::Width))?;
        write_byte(host, 0, BUS_CONTROL, control & !WIDTH_MASK | WIDTH_FOUR).map_err(at(Step::Width))?;
        host.width(true);
        card.four_bit = true;
    }
    host.clock(clocks.data).map_err(at(Step::Clock))?;
    Ok(card)
}

/// A CIS's tuples from `pointer`, each code with its body, to the end tuple, the CIS area's end or TUPLES_MAX.
pub fn cis<B: Bus, C: Clock>(host: &mut Host<B, C>, pointer: u32, mut visit: impl FnMut(u8, &[u8])) -> Result<(), Fault> {
    let mut at = pointer;
    let mut body = [0u8; 255];
    for _ in 0..TUPLES_MAX {
        if !(CIS_START..=CIS_END).contains(&at) { break; }
        let code = read_byte(host, 0, at)?;
        if code == TUPLE_END { break; }
        if code == TUPLE_NULL { at += 1; continue; }
        let link = read_byte(host, 0, at + 1)?;
        if link == 0xFF { break; }
        for (k, byte) in body[..link as usize].iter_mut().enumerate() { *byte = read_byte(host, 0, at + 2 + k as u32)?; }
        visit(code, &body[..link as usize]);
        at += 2 + link as u32;
    }
    Ok(())
}

/// A register's byte of `function` (CMD52).
pub fn read_byte<B: Bus, C: Clock>(host: &mut Host<B, C>, function: u8, address: u32) -> Result<u8, Fault> {
    let command = Command::new(52, direct(false, function, false, address, 0), Response::Short);
    Ok(checked(host.command(&command, Data::None), &command, R5_ERRORS)? as u8)
}

/// A byte into a register of `function` (CMD52).
pub fn write_byte<B: Bus, C: Clock>(host: &mut Host<B, C>, function: u8, address: u32, value: u8) -> Result<(), Fault> {
    let command = Command::new(52, direct(true, function, false, address, value), Response::Short);
    checked(host.command(&command, Data::None), &command, R5_ERRORS).map(drop)
}

// One CMD53: `blocks` of `block` bytes in block mode, else `data`'s bytes; a failure aborts the function's transfer.
fn extended_one<B: Bus, C: Clock>(host: &mut Host<B, C>, function: u8, address: u32, incrementing: bool, block: Option<usize>, data: Data) -> Result<(), Fault> {
    let (write, length) = match &data { Data::Read { out, .. } => (false, out.len()), Data::Write { data, .. } => (true, data.len()), Data::None => (false, 0) };
    let (count, size) = match block { Some(size) => (length / size, size), None => (length % BYTES_MAX, length) };
    let command = Command::new(53, extended(write, function, block.is_some(), incrementing, address, count as u16), Response::Short);
    let data = match data { Data::Read { out, .. } => Data::Read { block: size, out }, Data::Write { data, .. } => Data::Write { block: size, data }, Data::None => Data::None };
    let result = checked(host.command(&command, data), &command, R5_ERRORS);
    if result.is_err() { let _ = write_byte(host, 0, IO_ABORT, function & 7); }
    result.map(drop)
}

// The FIFO moves words, and a block is at most what byte mode moves.
fn check(length: usize, block: usize) -> Result<(), Error> {
    if length % 4 != 0 || block == 0 || block > BYTES_MAX || block % 4 != 0 { return Err(Error::Length(length)); }
    Ok(())
}

// The next command of a transfer with `left` bytes to go: whole blocks in block mode, BLOCKS_MAX at most, else the
// rest in byte mode (as Linux's sdio_memcpy_toio splits too).
fn next(left: usize, block: usize) -> (usize, Option<usize>) {
    if left >= block { ((left / block).min(BLOCKS_MAX) * block, Some(block)) } else { (left, None) }
}

/// `out.len()` bytes of `function` from `address` (CMD53), in blocks of `block` bytes where they fill one; the address
/// moves on after each command where it increments.
pub fn read<B: Bus, C: Clock>(host: &mut Host<B, C>, function: u8, address: u32, incrementing: bool, block: usize, out: &mut [u8]) -> Result<(), Error> {
    check(out.len(), block)?;
    let (mut at, mut done) = (address, 0);
    while done < out.len() {
        let (take, mode) = next(out.len() - done, block);
        extended_one(host, function, at, incrementing, mode, Data::Read { block, out: &mut out[done..done + take] })?;
        done += take;
        if incrementing { at += take as u32; }
    }
    Ok(())
}

/// `data` into `function` at `address` (CMD53), split as `read` splits.
pub fn write<B: Bus, C: Clock>(host: &mut Host<B, C>, function: u8, address: u32, incrementing: bool, block: usize, data: &[u8]) -> Result<(), Error> {
    check(data.len(), block)?;
    let (mut at, mut done) = (address, 0);
    while done < data.len() {
        let (take, mode) = next(data.len() - done, block);
        extended_one(host, function, at, incrementing, mode, Data::Write { block, data: &data[done..done + take] })?;
        done += take;
        if incrementing { at += take as u32; }
    }
    Ok(())
}

/// Function `function`'s block size, in its FBR (function 0's in the CCCR).
pub fn set_block_size<B: Bus, C: Clock>(host: &mut Host<B, C>, function: u8, size: u16) -> Result<(), Fault> {
    let [low, high] = size.to_le_bytes();
    write_byte(host, 0, fbr(function) + FBR_BLOCK_SIZE, low)?;
    write_byte(host, 0, fbr(function) + FBR_BLOCK_SIZE + 1, high)
}

/// Function `function` enabled (IO_ENABLE), then its IO_READY bit awaited within `limit` ns.
pub fn enable<B: Bus, C: Clock>(host: &mut Host<B, C>, function: u8, limit: u64) -> Result<(), Error> {
    let bit = 1u8 << function;
    let enabled = read_byte(host, 0, IO_ENABLE)?;
    write_byte(host, 0, IO_ENABLE, enabled | bit)?;
    let start = host.clock.now_ns();
    loop {
        if read_byte(host, 0, IO_READY)? & bit != 0 { return Ok(()); }
        if host.clock.now_ns().saturating_sub(start) >= limit { return Err(Error::NotReady(function)); }
        host.pause(RETRY_NS);
    }
}

/// Function `function` disabled (IO_ENABLE).
pub fn disable<B: Bus, C: Clock>(host: &mut Host<B, C>, function: u8) -> Result<(), Fault> {
    let enabled = read_byte(host, 0, IO_ENABLE)?;
    write_byte(host, 0, IO_ENABLE, enabled & !(1 << function))
}
