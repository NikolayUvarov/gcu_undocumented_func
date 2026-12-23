//! The eMMC behind the Allwinner controller's `-emmc` node (100004-MOB-0005: the H5's mmc2, which may hold a vendor's
//! system), after JEDEC's e•MMC standard (JESD84) as this session knew it: identified on one data line, at 400 kHz or
//! less and then at the default speed (CMD0, CMD1, CMD2, CMD3, CMD9, CMD7, CMD8's EXT_CSD, CMD16), then only read
//! (CMD17/18). Every command passes `Guard`, which lets through those alone and never data towards the device: nothing is
//! written, switched (CMD6), erased, locked or programmed, and no partition setting changes. What CMD0 resets is
//! volatile: the bus width, the timing and the partition accessed, which is the user area again. No `mind`, as host.rs.
use crate::card::{self, Card, Slot, Speed};
use crate::host::{Command, Data, Fault, Response, What};

/// CMD1's argument: 2.7 to 3.6 V (the boards' 3.3 V), and the sector access mode a device past 2 GiB answers with.
pub const OCR_REQUEST: u32 = OCR_SECTOR | 0x00FF_8000;
/// OCR: the power-up done; the access mode (bits 30:29), 0b10 sector, 0b00 byte.
pub const OCR_READY: u32 = 1 << 31;
pub const OCR_SECTOR: u32 = 1 << 30;
pub const OCR_ACCESS: u32 = 3 << 29;
/// The RCA the host gives with CMD3 (an eMMC takes its address, unlike an SD card).
pub const RCA: u16 = 1;
/// CMD1 is repeated until the device is ready, within this (the standard's 1 s, with room), RETRY_NS apart.
pub const READY_NS: u64 = 2_000_000_000;
pub const RETRY_NS: u64 = 10_000_000;
/// The commands `Guard` lets through, none of which writes the device: GO_IDLE (argument 0 only), SEND_OP_COND,
/// ALL_SEND_CID, SET_RELATIVE_ADDR, SELECT, SEND_EXT_CSD, SEND_CSD, SEND_STATUS, SET_BLOCKLEN, READ_SINGLE and READ_MULTIPLE.
pub const ALLOWED: [u8; 11] = [0, 1, 2, 3, 7, 8, 9, 13, 16, 17, 18];

// EXT_CSD's bytes read here.
pub const EXT_PARTITION_SETTING_COMPLETED: usize = 155;
pub const EXT_RPMB_SIZE_MULT: usize = 168;
pub const EXT_PARTITION_CONFIG: usize = 179;
pub const EXT_REV: usize = 192;
pub const EXT_CSD_STRUCTURE: usize = 194;
pub const EXT_CARD_TYPE: usize = 196;
pub const EXT_SEC_COUNT: usize = 212;
pub const EXT_BOOT_SIZE_MULT: usize = 226;

/// The slot as the eMMC path uses it: only commands of `ALLOWED`, never data written, one data line, never high speed.
pub struct Guard<S: Slot> { pub slot: S, pub refused: u32 }

impl<S: Slot> Guard<S> {
    pub fn new(slot: S) -> Self { Guard { slot, refused: 0 } }
}

/// Whether `command` with `data` may reach an eMMC: a command of `ALLOWED` that writes nothing.
pub fn allowed(command: &Command, data: &Data) -> bool {
    if !ALLOWED.contains(&command.index) { return false; }
    match (command.index, data) {
        (_, Data::Write { .. }) => false,
        (0, Data::None) => command.arg == 0,
        (1 | 2 | 3 | 7 | 9 | 13 | 16, Data::None) => true,
        (8, Data::Read { block: 512, out }) => out.len() == 512,
        (17 | 18, Data::Read { .. }) => true,
        _ => false,
    }
}

impl<S: Slot> Slot for Guard<S> {
    fn start(&mut self) -> Result<(), Fault> { self.slot.start() }
    fn wide(&self) -> bool { false }
    fn speed(&mut self, speed: Speed) -> Result<(), Fault> { self.slot.speed(if speed == Speed::High { Speed::Default } else { speed }) }
    // One data line whatever is asked: a wider bus needs CMD6 (SWITCH) to the device.
    fn width(&mut self, _four: bool) { self.slot.width(false) }
    fn command(&mut self, command: &Command, data: Data) -> Result<[u32; 4], Fault> {
        if !allowed(command, &data) {
            self.refused += 1;
            return Err(Fault { what: What::Refused, index: command.index, arg: command.arg, rint: 0, status: 0, response: 0, raw: 0 });
        }
        self.slot.command(command, data)
    }
    fn now_ns(&mut self) -> u64 { self.slot.now_ns() }
    fn pause(&mut self, ns: u64) { self.slot.pause(ns) }
    fn high_speed_allowed(&self) -> bool { false }
}

/// Why the controller is not driven at all: what U-Boot left says it is not clocked.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Unclocked {
    /// TMOUT reads 0, never its reset value (0xFFFFFF40) nor what a driver writes: the registers read as zeros, the
    /// controller in reset or its bus gate closed.
    Dead,
}

/// The timing mode U-Boot left: NTSR bit 31 set is the new one; clear, the old one, whose sample and output phases are
/// the clock controller's, as U-Boot's SPL leaves mmc2 on the H5 (seen on the board, 2026-12-13: NTSR 0, width 8).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Timing { New, Old }

/// What U-Boot left, read before any write: whether the controller answers (the clock controller is not this driver's),
/// and in which timing mode, which is kept: identification at 400 kHz or less works in either.
pub fn left_clocked(tmout: u32, ntsr: u32) -> Result<Timing, Unclocked> {
    if tmout == 0 { return Err(Unclocked::Dead); }
    Ok(if ntsr & 1 << 31 != 0 { Timing::New } else { Timing::Old })
}

/// A step of the identification, for the log.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Step { Start, Clock, Idle, OpCond, Identity, Address, Csd, Select, ExtCsd, BlockLength }

impl Step {
    pub fn name(self) -> &'static str {
        match self {
            Step::Start => "THE CONTROLLER'S RESET", Step::Clock => "THE CARD CLOCK", Step::Idle => "CMD0 (GO_IDLE_STATE)",
            Step::OpCond => "CMD1 (SEND_OP_COND)", Step::Identity => "CMD2 (ALL_SEND_CID)", Step::Address => "CMD3 (SET_RELATIVE_ADDR)",
            Step::Csd => "CMD9 (SEND_CSD)", Step::Select => "CMD7 (SELECT_CARD)", Step::ExtCsd => "CMD8 (SEND_EXT_CSD)",
            Step::BlockLength => "CMD16 (SET_BLOCKLEN)",
        }
    }
}

/// Why no eMMC was identified.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Failure {
    Fault(Step, Fault),
    /// CMD1's last OCR: still busy at the deadline.
    NotReady(u32),
    /// R1's CARD_IS_LOCKED after CMD7.
    Locked(u32),
    /// No size: a sector-mode device whose SEC_COUNT is 0, or a byte-mode one whose CSD does not give one.
    Capacity { ocr: u32, sec_count: u32 },
}

/// The EXT_CSD's fields the log names.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ExtCsd {
    pub rev: u8,
    pub csd_structure: u8,
    pub sec_count: u32,
    pub card_type: u8,
    /// Each boot partition's size in 128 KiB.
    pub boot_size_mult: u8,
    /// The RPMB partition's size in 128 KiB.
    pub rpmb_size_mult: u8,
    pub partition_config: u8,
    pub partition_setting_completed: u8,
}

impl ExtCsd {
    pub fn parse(bytes: &[u8; 512]) -> Self {
        let at = EXT_SEC_COUNT;
        ExtCsd {
            rev: bytes[EXT_REV], csd_structure: bytes[EXT_CSD_STRUCTURE],
            sec_count: u32::from_le_bytes([bytes[at], bytes[at + 1], bytes[at + 2], bytes[at + 3]]),
            card_type: bytes[EXT_CARD_TYPE], boot_size_mult: bytes[EXT_BOOT_SIZE_MULT], rpmb_size_mult: bytes[EXT_RPMB_SIZE_MULT],
            partition_config: bytes[EXT_PARTITION_CONFIG], partition_setting_completed: bytes[EXT_PARTITION_SETTING_COMPLETED],
        }
    }
    pub fn boot_kib(&self) -> u32 { self.boot_size_mult as u32 * 128 }
    pub fn rpmb_kib(&self) -> u32 { self.rpmb_size_mult as u32 * 128 }
    /// PARTITION_CONFIG's boot partition enabled (bits 5:3): 0 none, 1 boot 1, 2 boot 2, 7 the user area.
    pub fn boot_from(&self) -> &'static str {
        match self.partition_config >> 3 & 7 { 0 => "NONE", 1 => "BOOT1", 2 => "BOOT2", 7 => "USER", _ => "RESERVED" }
    }
    /// PARTITION_CONFIG's partition accessed (bits 2:0): CMD0 sets it back to the user area (0).
    pub fn access(&self) -> &'static str {
        match self.partition_config & 7 { 0 => "USER", 1 => "BOOT1", 2 => "BOOT2", 3 => "RPMB", 4..=7 => "GENERAL PURPOSE", _ => "?" }
    }
}

/// The standard's version an EXT_CSD_REV stands for.
pub fn version(rev: u8) -> &'static str {
    match rev { 0 => "4.0", 1 => "4.1", 2 => "4.2", 3 => "4.3", 5 => "4.41", 6 => "4.5", 7 => "5.0", 8 => "5.1", 4 => "OBSOLETE", _ => "PAST 5.1" }
}

/// The CID as an eMMC lays it out (not an SD card's): manufacturer, device type, OEM, a 6-byte name, revision, serial, date.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Cid { pub mid: u8, pub cbx: u8, pub oid: u8, pub name: [u8; 6], pub prv: u8, pub serial: u32, pub month: u8, pub year: u16 }

/// The CID's fields; `rev` the EXT_CSD_REV, past 4 of which the year's 0 to 12 are 2013 to 2025 (not 1997 to 2009).
pub fn cid(cid: u128, rev: u8) -> Cid {
    let mut year = 1997 + card::bits(cid, 11, 8) as u16;
    if rev > 4 && year < 2010 { year += 16; }
    Cid {
        mid: card::bits(cid, 127, 120) as u8, cbx: card::bits(cid, 113, 112) as u8, oid: card::bits(cid, 111, 104) as u8,
        name: core::array::from_fn(|k| card::bits(cid, 103 - 8 * k as u32, 96 - 8 * k as u32) as u8),
        prv: card::bits(cid, 55, 48) as u8, serial: card::bits(cid, 47, 16) as u32, month: card::bits(cid, 15, 12) as u8, year,
    }
}

impl Cid {
    pub fn kind(&self) -> &'static str { match self.cbx { 0 => "REMOVABLE", 1 => "BGA", 2 => "POP", _ => "RESERVED" } }
    /// The name without its trailing spaces or NULs.
    pub fn trimmed(&self) -> &[u8] {
        let end = self.name.iter().rposition(|&b| b != b' ' && b != 0).map_or(0, |k| k + 1);
        &self.name[..end]
    }
}

/// A byte-mode device's size in sectors from its CSD (C_SIZE, C_SIZE_MULT, READ_BL_LEN; every structure lays them out so).
pub fn csd_sectors(csd: u128) -> Option<u64> {
    let (size, multiplier, length) = (card::bits(csd, 73, 62), card::bits(csd, 49, 47), card::bits(csd, 83, 80));
    if !(9..=11).contains(&length) { return None; }
    Some(((size + 1) << (multiplier + 2)) << length >> 9)
}

/// The eMMC as identified: as `Card` for its reads, the OCR and the EXT_CSD.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Emmc { pub card: Card, pub ocr: u32, pub ext: ExtCsd }

/// The eMMC identified through `host`: the controller reset, one data line at 400 kHz or less, CMD0 and CMD1 until ready,
/// its CID, the RCA given, its CSD, selected, its EXT_CSD read, then the default speed (25 MHz or less).
pub fn init<S: Slot>(host: &mut Guard<S>) -> Result<Emmc, Failure> {
    let at = |step| move |fault| Failure::Fault(step, fault);
    host.start().map_err(at(Step::Start))?;
    host.width(false);
    host.speed(Speed::Identification).map_err(at(Step::Clock))?;
    host.command(&Command::new(0, 0, Response::None), Data::None).map_err(at(Step::Idle))?;
    let start = host.now_ns();
    let ocr = loop {
        let [ocr, ..] = host.command(&Command::new(1, OCR_REQUEST, Response::NoCrc), Data::None).map_err(at(Step::OpCond))?;
        if ocr & OCR_READY != 0 { break ocr; }
        if host.now_ns().saturating_sub(start) >= READY_NS { return Err(Failure::NotReady(ocr)); }
        host.pause(RETRY_NS);
    };
    let cid = card::long(host.command(&Command::new(2, 0, Response::Long), Data::None).map_err(at(Step::Identity))?);
    let address = (RCA as u32) << 16;
    card::status_ok(host.command(&Command::new(3, address, Response::Short), Data::None)).map_err(at(Step::Address))?;
    let csd = card::long(host.command(&Command::new(9, address, Response::Long), Data::None).map_err(at(Step::Csd))?);
    let [status, ..] = host.command(&Command::new(7, address, Response::Busy), Data::None).map_err(at(Step::Select))?;
    if status & card::R1_LOCKED != 0 { return Err(Failure::Locked(status)); }
    let mut bytes = [0u8; 512];
    card::status_ok(host.command(&Command::new(8, 0, Response::Short), Data::Read { block: 512, out: &mut bytes })).map_err(at(Step::ExtCsd))?;
    let ext = ExtCsd::parse(&bytes);
    card::status_ok(host.command(&Command::new(16, 512, Response::Short), Data::None)).map_err(at(Step::BlockLength))?;
    host.speed(Speed::Default).map_err(at(Step::Clock))?;
    let blocks = ocr & OCR_ACCESS == OCR_SECTOR;
    let sectors = if blocks { Some(ext.sec_count as u64).filter(|&n| n > 0) } else { csd_sectors(csd) };
    let sectors = sectors.ok_or(Failure::Capacity { ocr, sec_count: ext.sec_count })?;
    let card = Card { rca: RCA, blocks, version2: false, sectors, cid, csd, four_bit: false, high_speed: false, protected: card::write_protected(csd) };
    Ok(Emmc { card, ocr, ext })
}

/// `count` sectors from `lba` into `out`, through the guard (CMD17, or CMD18 with the controller's CMD12).
pub fn read<S: Slot>(host: &mut Guard<S>, emmc: &Emmc, lba: u64, count: usize, out: &mut [u8]) -> Result<(), card::Error> {
    card::read(host, &emmc.card, lba, count, out)
}

/// An MBR's partition entry.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Entry { pub number: u8, pub kind: u8, pub boot: bool, pub first: u32, pub count: u32 }

/// What the first sector holds: an MBR (its disk signature and entries; type 0xEE a GPT's protective one), or none.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Table { Mbr { signature: u32, entries: [Option<Entry>; 4] }, Blank, Unknown }

impl Table {
    pub fn protective(&self) -> bool {
        matches!(self, Table::Mbr { entries, .. } if entries.iter().flatten().any(|e| e.kind == 0xEE))
    }
}

/// The table in sector 0: an MBR by its 55 AA, its non-empty entries; all zeros is blank.
pub fn table(sector: &[u8]) -> Table {
    if sector.len() < 512 { return Table::Unknown; }
    if sector[510..512] != [0x55, 0xAA] { return if sector[..512].iter().all(|&b| b == 0) { Table::Blank } else { Table::Unknown }; }
    let word = |at: usize| u32::from_le_bytes([sector[at], sector[at + 1], sector[at + 2], sector[at + 3]]);
    let entries = core::array::from_fn(|k| {
        let at = 446 + 16 * k;
        let entry = Entry { number: k as u8 + 1, kind: sector[at + 4], boot: sector[at] == 0x80, first: word(at + 8), count: word(at + 12) };
        (entry.kind != 0 && entry.count != 0).then_some(entry)
    });
    Table::Mbr { signature: word(440), entries }
}

/// A GPT header's fields the log names.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Gpt { pub revision: u32, pub first_usable: u64, pub last_usable: u64, pub entries_at: u64, pub entries: u32, pub entry_size: u32 }

/// The GPT header in `sector` (sector 1), by its "EFI PART" signature.
pub fn gpt(sector: &[u8]) -> Option<Gpt> {
    if sector.len() < 92 || &sector[..8] != b"EFI PART" { return None; }
    let word = |at: usize| u32::from_le_bytes([sector[at], sector[at + 1], sector[at + 2], sector[at + 3]]);
    let long = |at: usize| word(at) as u64 | (word(at + 4) as u64) << 32;
    Some(Gpt { revision: word(8), first_usable: long(40), last_usable: long(48), entries_at: long(72), entries: word(80), entry_size: word(84) })
}

/// The sector where an Allwinner boot ROM looks for its boot program (8 KiB in), and the header's name at byte 4.
pub const BOOT0_SECTOR: u64 = 16;
pub fn boot0(sector: &[u8]) -> bool { sector.len() >= 12 && &sector[4..12] == b"eGON.BT0" }
