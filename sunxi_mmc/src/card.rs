//! The SD memory card behind the controller (a `Slot`: the Allwinner one of host.rs, or an SDHCI one of sdhci.rs, 100005-DRV-0146),
//! after the SD Physical Layer Simplified Specification: identified and set up again from the state U-Boot left (CMD0,
//! CMD8, ACMD41, CMD2, CMD3, CMD9, CMD7, ACMD6, CMD16, CMD6), then read and written in 512-byte sectors (CMD17/18,
//! CMD24/25, with a CMD12 after several; a write is done once CMD13 says so, 100005-DRV-0162). Its registers are decoded
//! here: the OCR, the CID, the CSD and the capacity. No `mind`, as host.rs.
use crate::host::{Bus, Clock, Command, Data, Fault, Host, Response, Stage, What, BUSY_NS, SPIN_NS, WRITE_NS};

/// The card clock's speeds the set-up asks for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Speed {
    /// 400 kHz or less, for CMD0 to CMD3.
    Identification,
    /// Default speed, up to 25 MHz.
    Default,
    /// High speed, once the card switched to it (CMD6).
    High,
}

/// The controller as the card's set-up and its requests use it.
pub trait Slot {
    /// The controller reset and set for commands polled by the CPU.
    fn start(&mut self) -> Result<(), Fault>;
    /// U-Boot drove four data lines (or more).
    fn wide(&self) -> bool;
    /// The card clock for `speed`, stopped while it changes.
    fn speed(&mut self, speed: Speed) -> Result<(), Fault>;
    /// Four data lines, or one.
    fn width(&mut self, four: bool);
    /// One command, its data and its end: the response's words. After `auto_stop` word 1 is the status CMD12 got, or 0
    /// where the host does not know it.
    fn command(&mut self, command: &Command, data: Data) -> Result<[u32; 4], Fault>;
    /// The register that may hold the status the controller's own CMD12 got, after a write of several blocks: for the log
    /// alone, as no source says that it does (100005-DRV-0162).
    fn stop_word(&mut self) -> Option<u32> { None }
    /// The monotonic clock in ns.
    fn now_ns(&mut self) -> u64;
    /// Lets at least `ns` pass.
    fn pause(&mut self, ns: u64);
    /// Whether the card may be switched to high speed (not on the A733's qualified profile, 205-MOB-0025).
    fn high_speed_allowed(&self) -> bool { true }
}

/// The Allwinner controller: its divider of the module clock U-Boot left (twice the divider; 0 undivided), for
/// identification further divided, at default speed at half U-Boot's card clock (the A733's qualified profile: the
/// module clock undivided, never high speed, 205-MOB-0025), at high speed at U-Boot's.
impl<B: Bus, C: Clock> Slot for Host<B, C> {
    fn start(&mut self) -> Result<(), Fault> { Host::start(self) }
    fn wide(&self) -> bool { self.kept().wide() }
    fn speed(&mut self, speed: Speed) -> Result<(), Fault> {
        let kept = self.kept();
        let scale = if kept.divider() == 0 { 1 } else { 2 * kept.divider() as u32 };
        let divider = match speed {
            Speed::Identification => (IDENT_DIVIDER * scale).min(255) as u8,
            Speed::Default if self.conservative_sdr() => 0,
            Speed::Default => scale.min(255) as u8,
            Speed::High => kept.divider(),
        };
        self.clock(divider)
    }
    fn width(&mut self, four: bool) { Host::width(self, four) }
    fn command(&mut self, command: &Command, data: Data) -> Result<[u32; 4], Fault> { Host::command(self, command, data) }
    fn stop_word(&mut self) -> Option<u32> { self.stop_word.take() }
    fn now_ns(&mut self) -> u64 { self.clock.now_ns() }
    fn pause(&mut self, ns: u64) { Host::pause(self, ns) }
    fn high_speed_allowed(&self) -> bool { !self.conservative_sdr() }
}

/// R1's bits that say this command failed: out of range, address, block length, write protect violation, ECC,
/// controller, general. Not a CRC error or an illegal command, which R1 reports for the command before.
pub const R1_ERRORS: u32 = 0xE438_0000;
/// For data: not OUT_OF_RANGE, which a card may say after several blocks that end at its last one; the driver never
/// asks past the card (`address`).
pub const R1_DATA_ERRORS: u32 = R1_ERRORS & !(1 << 31);
/// Their names for the log.
pub const R1_NAMES: [(u32, &str); 7] = [(1 << 31, "OUT OF RANGE"), (1 << 30, "AN ADDRESS ERROR"), (1 << 29, "A BLOCK LENGTH ERROR"), (1 << 26, "A WRITE PROTECTION VIOLATION"),
    (1 << 21, "ITS ECC FAILED"), (1 << 20, "A CONTROLLER ERROR"), (1 << 19, "A GENERAL ERROR")];
pub const R1_LOCKED: u32 = 1 << 25;
/// CURRENT_STATE (bits 12:9) and READY_FOR_DATA (bit 8), and both of a card that waits for its next transfer (`tran`).
pub const R1_WAITING: u32 = 0xF << 9 | 1 << 8;
pub const R1_TRAN: u32 = 4 << 9 | 1 << 8;
/// CURRENT_STATE of a card that sends (`data`) or takes (`rcv`) a transfer's blocks: CMD12 ends it.
pub const fn moving(status: u32) -> bool { matches!(status >> 9 & 0xF, 5 | 6) }
pub const R1_APP_CMD: u32 = 1 << 5;
/// OCR: initialisation done; high capacity (block addressing).
pub const OCR_READY: u32 = 1 << 31;
pub const OCR_CCS: u32 = 1 << 30;
/// ACMD41's request: 3.2 to 3.4 V, the boards' fixed supply; with HCS (bit 30) after CMD8 answered.
pub const OCR_VOLTAGES: u32 = 0x0030_0000;
/// CMD8's argument: 2.7 to 3.6 V, the check pattern 0xAA.
pub const IF_COND: u32 = 0x1AA;
/// CMD6: query, then switch, group 1 to function 1 (high speed), the other groups kept.
pub const SWITCH_QUERY: u32 = 0x00FF_FFF1;
pub const SWITCH_SET: u32 = 0x80FF_FFF1;

/// The identification clock's divider: 400 kHz or less from a module clock of up to 52 MHz (U-Boot's highest).
pub const IDENT_DIVIDER: u32 = 65;
/// ACMD41 is repeated until the card is ready, within this (the specification's 1 s, with room).
pub const READY_NS: u64 = 2_000_000_000;
/// Between two ACMD41.
pub const RETRY_NS: u64 = 10_000_000;

/// A step of the card's set-up, for the log.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Step { Start, Clock, Idle, Interface, Ready, Identity, Address, Csd, Select, Width, BlockLength }

impl Step {
    pub fn name(self) -> &'static str {
        match self {
            Step::Start => "THE CONTROLLER'S RESET", Step::Clock => "THE CARD CLOCK", Step::Idle => "CMD0 (GO_IDLE_STATE)",
            Step::Interface => "CMD8 (SEND_IF_COND)", Step::Ready => "ACMD41 (SD_SEND_OP_COND)", Step::Identity => "CMD2 (ALL_SEND_CID)",
            Step::Address => "CMD3 (SEND_RELATIVE_ADDR)", Step::Csd => "CMD9 (SEND_CSD)", Step::Select => "CMD7 (SELECT_CARD)",
            Step::Width => "ACMD6 (SET_BUS_WIDTH)", Step::BlockLength => "CMD16 (SET_BLOCKLEN)",
        }
    }
}

/// Why no card was set up.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Failure {
    /// A command of `Step` failed.
    Fault(Step, Fault),
    /// CMD8's answer: not the voltage and pattern asked.
    Interface(u32),
    /// ACMD41's last OCR: still busy at the deadline.
    NotReady(u32),
    /// A CSD this driver cannot size: SDUC (CSD 3.0, past 2 TiB) or an unknown structure.
    Capacity(u128),
    /// The card is locked by a password (R1's CARD_IS_LOCKED): no data command reaches it.
    Locked(u32),
}

/// A request that did not reach the card.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Error { Range, Fault(Fault) }

/// The card as set up.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Card {
    pub rca: u16,
    /// SDHC and SDXC: addressed by blocks; SDSC by bytes.
    pub blocks: bool,
    /// It answered CMD8 (SD 2.0 and later).
    pub version2: bool,
    pub sectors: u64,
    pub cid: u128,
    pub csd: u128,
    pub four_bit: bool,
    pub high_speed: bool,
    /// The CSD's permanent or temporary write protection.
    pub protected: bool,
}

/// Bits `high` down to `low` of a register of up to 128 bits, as the specification numbers them.
pub fn bits(register: u128, high: u32, low: u32) -> u64 { ((register >> low) & ((1u128 << (high - low + 1)) - 1)) as u64 }

/// A long response's 128 bits (RESP3 the highest).
pub fn long(words: [u32; 4]) -> u128 { (words[3] as u128) << 96 | (words[2] as u128) << 64 | (words[1] as u128) << 32 | words[0] as u128 }

/// The card's 512-byte sectors from its CSD: structure 1.0 (SDSC) or 2.0 (SDHC, SDXC); None for 3.0 (SDUC) and others.
pub fn sectors(csd: u128) -> Option<u64> {
    match bits(csd, 127, 126) {
        0 => {
            let (size, multiplier, length) = (bits(csd, 73, 62), bits(csd, 49, 47), bits(csd, 83, 80));
            if !(9..=11).contains(&length) { return None; }
            Some(((size + 1) << (multiplier + 2)) << length >> 9)
        }
        1 => Some((bits(csd, 69, 48) + 1) * 1024),
        _ => None,
    }
}

/// The CSD's command classes include class 10 (switch, CMD6).
pub fn switches(csd: u128) -> bool { bits(csd, 95, 84) & 1 << 10 != 0 }

/// The CSD's permanent (bit 13) or temporary (bit 12) write protection.
pub fn write_protected(csd: u128) -> bool { bits(csd, 13, 12) != 0 }

/// The CID's product name (5 ASCII bytes), manufacturer ID and OEM ID (2 ASCII bytes).
pub fn product(cid: u128) -> ([u8; 5], u8, [u8; 2]) {
    let name = core::array::from_fn(|k| bits(cid, 103 - 8 * k as u32, 96 - 8 * k as u32) as u8);
    (name, bits(cid, 127, 120) as u8, [bits(cid, 119, 112) as u8, bits(cid, 111, 104) as u8])
}

/// SDSC, SDHC (32 GiB or less) or SDXC.
pub fn family(card: &Card) -> &'static str {
    if !card.blocks { "SDSC" } else if card.sectors <= 64 * 1024 * 1024 { "SDHC" } else { "SDXC" }
}

/// The card set up from the state U-Boot left: the controller reset, the card back to idle and identified at 400 kHz
/// or less, selected, on U-Boot's number of data lines; at high speed where it switches to it, else at default speed
/// (the controller's `Slot::speed` says which clock each is).
pub fn init<S: Slot>(host: &mut S) -> Result<Card, Failure> {
    let at = |step| move |fault| Failure::Fault(step, fault);
    host.start().map_err(at(Step::Start))?;
    host.width(false);
    host.speed(Speed::Identification).map_err(at(Step::Clock))?;
    host.command(&Command::new(0, 0, Response::None), Data::None).map_err(at(Step::Idle))?;
    // CMD8: no answer from an SD 1.x card, which then takes no HCS.
    let version2 = match host.command(&Command::new(8, IF_COND, Response::Short), Data::None) {
        Ok([echo, ..]) if echo & 0xFFF == IF_COND => true,
        Ok([echo, ..]) => return Err(Failure::Interface(echo)),
        Err(fault) if fault.no_answer() => false,
        Err(fault) => return Err(Failure::Fault(Step::Interface, fault)),
    };
    let request = OCR_VOLTAGES | if version2 { OCR_CCS } else { 0 };
    let start = host.now_ns();
    let ocr = loop {
        app(host, 0).map_err(at(Step::Ready))?;
        let [ocr, ..] = host.command(&Command::new(41, request, Response::NoCrc), Data::None).map_err(at(Step::Ready))?;
        if ocr & OCR_READY != 0 { break ocr; }
        if host.now_ns().saturating_sub(start) >= READY_NS { return Err(Failure::NotReady(ocr)); }
        host.pause(RETRY_NS);
    };
    let cid = long(host.command(&Command::new(2, 0, Response::Long), Data::None).map_err(at(Step::Identity))?);
    // An RCA of 0 is not one: the card is asked for another.
    let mut rca = 0;
    for _ in 0..3 {
        rca = (host.command(&Command::new(3, 0, Response::Short), Data::None).map_err(at(Step::Address))?[0] >> 16) as u16;
        if rca != 0 { break; }
    }
    let address = (rca as u32) << 16;
    let csd = long(host.command(&Command::new(9, address, Response::Long), Data::None).map_err(at(Step::Csd))?);
    let sectors = sectors(csd).ok_or(Failure::Capacity(csd))?;
    let [status, ..] = host.command(&Command::new(7, address, Response::Busy), Data::None).map_err(at(Step::Select))?;
    if status & R1_LOCKED != 0 { return Err(Failure::Locked(status)); }
    let four_bit = host.wide();
    if four_bit {
        app(host, address).map_err(at(Step::Width))?;
        status_ok(host.command(&Command::new(6, 2, Response::Short), Data::None)).map_err(at(Step::Width))?;
        host.width(true);
    }
    status_ok(host.command(&Command::new(16, 512, Response::Short), Data::None)).map_err(at(Step::BlockLength))?;
    host.speed(Speed::Default).map_err(at(Step::Clock))?;
    // High speed only where the card says it switched; a failed switch leaves it at default speed.
    let high_speed = host.high_speed_allowed() && version2 && switches(csd) && switch_high_speed(host);
    if high_speed { host.speed(Speed::High).map_err(at(Step::Clock))?; }
    Ok(Card { rca, blocks: ocr & OCR_CCS != 0, version2, sectors, cid, csd, four_bit, high_speed, protected: write_protected(csd) })
}

// CMD55: the next command is an application command, which the card's status confirms (ACMD6 is not CMD6).
fn app<S: Slot>(host: &mut S, address: u32) -> Result<u32, Fault> {
    let [status, ..] = host.command(&Command::new(55, address, Response::Short), Data::None)?;
    if status & R1_APP_CMD == 0 { return Err(Fault::told(What::Status, 55, address, status)); }
    Ok(status)
}

// A response whose R1 has none of the error bits `errors`.
pub fn status_in(result: Result<[u32; 4], Fault>, errors: u32) -> Result<u32, Fault> {
    let [status, ..] = result?;
    if status & errors != 0 { return Err(Fault::told(What::Status, 0, 0, status)); }
    Ok(status)
}

pub fn status_ok(result: Result<[u32; 4], Fault>) -> Result<u32, Fault> { status_in(result, R1_ERRORS) }

// CMD6's query, asked again while the function says busy (bit 273), then its switch, each with its 64-byte status:
// group 1's function 1 supported (bit 401), then selected (bits 379:376).
fn switch_high_speed<S: Slot>(host: &mut S) -> bool {
    let mut status = [0u8; 64];
    for _ in 0..4 {
        if !switch(host, SWITCH_QUERY, &mut status) { return false; }
        if status[29] & 0x02 == 0 { break; }
    }
    if status[13] & 0x02 == 0 { return false; }
    switch(host, SWITCH_SET, &mut status) && status[16] & 0x0F == 1
}

fn switch<S: Slot>(host: &mut S, arg: u32, status: &mut [u8; 64]) -> bool {
    status_ok(host.command(&Command::new(6, arg, Response::Short), Data::Read { block: 64, out: status })).is_ok()
}

// The card's address of `lba`: the block on SDHC and SDXC, the byte on SDSC; Range past the card.
fn address(card: &Card, lba: u64, count: usize) -> Result<u32, Error> {
    if count == 0 || lba.checked_add(count as u64).is_none_or(|end| end > card.sectors) { return Err(Error::Range); }
    let address = if card.blocks { lba } else { lba * 512 };
    u32::try_from(address).map_err(|_| Error::Range)
}

// A transfer's statuses: its own command's, and CMD12's where the host gives it (word 1).
fn transferred(words: [u32; 4], command: &Command) -> Result<(), Fault> {
    status_in(Ok(words), R1_DATA_ERRORS).map_err(|f| stated(f, command))?;
    let stop = Command::new(12, 0, Response::Busy);
    status_in(Ok([words[1], 0, 0, 0]), R1_DATA_ERRORS).map(drop).map_err(|f| stated(f, &stop))
}

fn send_status(card: &Card) -> Command { Command::new(13, (card.rca as u32) << 16, Response::Short) }

// After a write: CMD13 until the card waits for its next transfer. An error it met while programming shows only here;
// a status clears the bits it reports, so those of every one are kept.
fn programmed<S: Slot>(host: &mut S, card: &Card) -> Result<(), Fault> {
    let command = send_status(card);
    let start = host.now_ns();
    let mut seen = 0;
    loop {
        let waited = host.now_ns().saturating_sub(start);
        let [status, ..] = host.command(&command, Data::None)?;
        seen |= status & R1_DATA_ERRORS;
        let waiting = status & R1_WAITING == R1_TRAN;
        if seen != 0 && (waiting || waited >= WRITE_NS) { return status_in(Ok([seen | status, 0, 0, 0]), R1_DATA_ERRORS).map(drop).map_err(|f| stated(f, &command)); }
        if waiting { return Ok(()); }
        if waited >= WRITE_NS { return Err(Fault { limit_ns: WRITE_NS, ..Fault::told(What::Deadline(Stage::Busy), 13, command.arg, status) }); }
        if waited >= SPIN_NS { host.pause(1_000_000); }
    }
}

/// `count` sectors from `lba` into `out`: CMD17, or CMD18 with a CMD12.
pub fn read<S: Slot>(host: &mut S, card: &Card, lba: u64, count: usize, out: &mut [u8]) -> Result<(), Error> {
    let arg = address(card, lba, count)?;
    if out.len() < count * 512 { return Err(Error::Range); }
    let several = count > 1;
    let command = Command { auto_stop: several, ..Command::new(if several { 18 } else { 17 }, arg, Response::Short) };
    let words = host.command(&command, Data::Read { block: 512, out: &mut out[..count * 512] }).map_err(Error::Fault)?;
    transferred(words, &command).map_err(Error::Fault)
}

/// `count` sectors to `lba` from `data`: CMD24, or CMD25 with a CMD12; done once DAT0 is no longer busy and the card's
/// status after it (CMD13) has no error (100005-DRV-0162).
pub fn write<S: Slot>(host: &mut S, card: &Card, lba: u64, count: usize, data: &[u8]) -> Result<(), Error> {
    let arg = address(card, lba, count)?;
    if data.len() < count * 512 { return Err(Error::Range); }
    let several = count > 1;
    let command = Command { auto_stop: several, wait_ns: WRITE_NS, ..Command::new(if several { 25 } else { 24 }, arg, Response::Short) };
    let words = host.command(&command, Data::Write { block: 512, data: &data[..count * 512] }).map_err(Error::Fault)?;
    // CMD13 even after an error, so that what it reports is not taken for the next command's.
    let after = programmed(host, card);
    transferred(words, &command).and(after).map_err(Error::Fault)
}

/// The longest write said in the log, in ms: from SLOW_MS on, each that took twice as long as the last one said.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Slow(u64);
pub const SLOW_MS: u64 = 1000;

impl Slow {
    pub fn first(&mut self, ms: u64) -> bool {
        let new = ms >= SLOW_MS && ms >= 2 * self.0;
        if new { self.0 = ms; }
        new
    }
}

/// What the card says after a write that failed in its transfer (100005-DRV-0176).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum After {
    /// It waits for its next transfer; ACMD22's count of the failed write's blocks it holds, where it gave one.
    Ready(Option<u32>),
    /// Not within BUSY_NS: its last status.
    Busy(u32),
    /// It answered no CMD13.
    Silent,
}

/// After a write whose transfer failed (the host has reset its lines and, after several blocks, sent CMD12): the card
/// asked with CMD13 until it waits for its next transfer, a CMD12 sent where it still takes blocks, so that the next
/// request does not meet a card that programs; then how many blocks it holds, for the log. The write stays failed.
pub fn after_failed_write<S: Slot>(host: &mut S, card: &Card) -> After {
    let command = send_status(card);
    let start = host.now_ns();
    let mut stopped = false;
    loop {
        let waited = host.now_ns().saturating_sub(start);
        let Ok([status, ..]) = host.command(&command, Data::None) else { return After::Silent };
        if status & R1_WAITING == R1_TRAN { return After::Ready(blocks_written(host, card)); }
        if waited >= BUSY_NS { return After::Busy(status); }
        if moving(status) && !stopped { stopped = true; let _ = host.command(&Command::new(12, 0, Response::Busy), Data::None); }
        if waited >= SPIN_NS { host.pause(1_000_000); }
    }
}

// ACMD22 (SEND_NUM_WR_BLOCKS): the blocks of the last write the card holds without an error, four bytes, the highest first.
fn blocks_written<S: Slot>(host: &mut S, card: &Card) -> Option<u32> {
    app(host, (card.rca as u32) << 16).ok()?;
    let mut count = [0u8; 4];
    status_ok(host.command(&Command::new(22, 0, Response::Short), Data::Read { block: 4, out: &mut count })).ok()?;
    Some(u32::from_be_bytes(count))
}

// A status fault names its command.
fn stated(fault: Fault, command: &Command) -> Fault {
    if fault.what == What::Status { Fault { index: command.index, arg: command.arg, ..fault } } else { fault }
}
