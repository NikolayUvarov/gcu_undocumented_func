#![no_std]
#![no_main]
// Ring 3 driver of an SD card slot, by the device-tree node init lends (its registers in SLOT_DEV0; no line, so every
// status is polled): the Allwinner SD/MMC controller's (100004-MOB-0005: the H616/H618's SMHC0, the H5's and the A64's
// `-mmc`, host.rs), and an SDHCI host (100005-DRV-0146: the JLQ JR510's microSD host, sdhci.rs with jlq.rs; and a PCI
// SDHCI of class 08:05, the standard's case). The card is set up again from the state U-Boot left (card.rs), on the
// clock U-Boot left or one the driver sets; sectors move through the FIFO or the buffer port by the CPU, one request at
// a time, each wait with a deadline. Reads, writes (for clients with the write badge, mind::block_protocol) and
// flushes, which have nothing to empty: the card's cache is off unless a host turns it on. An `-emmc` node's device
// (the H5's mmc2, emmc.rs) is identified and only read, whatever the arguments. Arguments: the node's
// compatible string, `reg=` its address (the JLQ's), `clock=` the card clock left in Hz (the JLQ's without top_crg,
// a PCI host's base), and `ro` for an instance that only reads. Holds its registers only, and for the JLQ top_crg's
// page in SLOT_DEV1 when init lends it, of which it writes only the card clock's divider.
use core::fmt;
use mind::abi::{BootInfo, CAP_KIND_MMIO, SLOT_DEV0, SLOT_DEV1};
use mind::block::{self, Driver, DriverError, Outcome};
use mind::dev::{cap_info, Mmio};

mod card;
mod emmc;
mod host;
mod jlq;
#[cfg(feature = "read-check")]
mod read_check;
mod sdhci;

use card::{After, Card, Failure, Slot, Slow, Step};
use host::{Controller, Fault, Host, Moved, Said, Stage, What};

/// The block kind this driver answers, after BLOCK_KIND_NVME (6); asked of KRN as `abi::BLOCK_KIND_MMC` (100004-MOB-0005).
const KIND_MMC: usize = 7;
const TAG: &str = "[SUNXI_MMC]";
/// The JLQ JR510's microSD host, and a PCI SDHCI (class 08:05).
const JLQ: &str = "jlq,sdhci-jlq";
const PCI_SDHCI: &str = "mind,sdhci-pci";

struct Regs(Mmio);
impl host::Bus for Regs {
    fn read(&mut self, offset: usize) -> u32 { self.0.read32(offset) }
    fn write(&mut self, offset: usize, value: u32) { self.0.write32(offset, value) }
}
impl sdhci::Bus for Regs {
    fn read8(&mut self, offset: usize) -> u8 { self.0.read8(offset) }
    fn read16(&mut self, offset: usize) -> u16 { self.0.read16(offset) }
    fn read32(&mut self, offset: usize) -> u32 { self.0.read32(offset) }
    fn write8(&mut self, offset: usize, value: u8) { self.0.write8(offset, value) }
    fn write16(&mut self, offset: usize, value: u16) { self.0.write16(offset, value) }
    fn write32(&mut self, offset: usize, value: u32) { self.0.write32(offset, value) }
}

// top_crg's page: only the card clock's divider is read and written.
struct Crg(Mmio);
impl jlq::Crg for Crg {
    fn read(&mut self) -> u32 { self.0.read32(jlq::CRG_CLKTX) }
    fn write(&mut self, value: u32) { self.0.write32(jlq::CRG_CLKTX, value) }
}

struct System;
impl host::Clock for System {
    fn now_ns(&mut self) -> u64 { mind::time::monotonic_ns() }
    fn sleep(&mut self) { mind::time::sleep(1); }
}

type JlqHost = sdhci::Sdhci<Regs, System, jlq::Jlq<Crg>>;
type PciHost = sdhci::Sdhci<Regs, System, sdhci::Standard>;

// `said`: the kinds of failure already in the log; `slow`: the longest write said; `failures`: all of them; `flushed`:
// the flush line said.
struct Mmc<S: Slot> { host: S, card: Card, read_only: bool, said: Said, slow: Slow, failures: u64, model: [u8; 24], model_len: usize, flushed: bool, sdhci: bool, stop_said: bool }

// A fault in words, with the registers: RINT and STATUS for the Allwinner controller, the interrupt and present
// states for an SDHCI.
struct Why(Fault, bool);
impl fmt::Display for Why {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        let fault = self.0;
        match fault.what {
            What::Errors => {
                f.write_str("THE CONTROLLER SAID")?;
                const NAMES: [(u32, &str); 9] = [(host::RESPONSE_TIMEOUT, "NO RESPONSE"), (host::RESPONSE_CRC, "A RESPONSE CRC ERROR"), (host::RESPONSE_ERROR, "A RESPONSE ERROR"),
                    (host::DATA_CRC, "A DATA CRC ERROR"), (host::DATA_TIMEOUT, "A DATA TIMEOUT"), (host::FIFO_RUN, "A FIFO UNDERRUN OR OVERRUN"),
                    (host::LOCKED, "A COMMAND WHILE LOCKED"), (host::START_BIT, "A START BIT ERROR"), (host::END_BIT, "AN END BIT ERROR")];
                for (bit, name) in NAMES { if fault.rint & bit != 0 { write!(f, " {}", name)?; } }
            }
            What::Deadline(stage) => {
                let what = match stage {
                    Stage::Reset => "ITS RESET", Stage::Clock => "A CLOCK CHANGE", Stage::Command => "THE COMMAND",
                    Stage::Data => "THE DATA", Stage::Done => "THE TRANSFER", Stage::Busy => "THE CARD'S BUSY",
                };
                write!(f, "NO END OF {} WITHIN {} MS", what, fault.limit_ns / 1_000_000)?;
            }
            What::Status => {
                f.write_str("THE CARD'S STATUS SAYS")?;
                let mut any = false;
                for (bit, name) in card::R1_NAMES { if fault.response & bit != 0 { write!(f, " {}", name)?; any = true; } }
                if !any { f.write_str(" NO APPLICATION COMMAND FOLLOWS")?; }
                return write!(f, " (CMD{} ARG {:#x}: {:#010x})", fault.index, fault.arg, fault.response);
            }
            What::Refused => f.write_str("NOT SENT: THE eMMC'S READ-ONLY GUARD LETS NO SUCH COMMAND THROUGH")?,
        }
        if self.1 {
            write!(f, " (CMD{} ARG {:#x}; INT_STATUS {:#010x}, PRESENT_STATE {:#010x}, RESPONSE {:#010x})", fault.index, fault.arg, fault.raw, fault.status, fault.response)
        } else {
            write!(f, " (CMD{} ARG {:#x}; RINT {:#010x}, STATUS {:#010x}, RESP0 {:#010x})", fault.index, fault.arg, fault.rint, fault.status, fault.response)
        }
    }
}

// How far a failed transfer had come, in blocks, and what the card said after a failed write (100005-DRV-0176).
struct Far(Moved, Option<After>);
impl fmt::Display for Far {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        if self.0.asked > 0 {
            write!(f, ": {} OF {} BLOCKS HANDED OVER", self.0.handed, self.0.asked)?;
            if let Some(left) = self.0.left { write!(f, ", {} LEFT IN THE CONTROLLER'S COUNT", left)?; }
        }
        match self.0.stop {
            None => {}
            Some(Ok(status)) => write!(f, "; CMD12 GOT {:#010x}", status)?,
            Some(Err(())) => f.write_str("; CMD12 FAILED")?,
        }
        match self.1 {
            None => Ok(()),
            Some(After::Ready(Some(count))) => write!(f, "; THE CARD READY AGAIN, HOLDING {}", count),
            Some(After::Ready(None)) => f.write_str("; THE CARD READY AGAIN, NO COUNT GIVEN"),
            Some(After::Busy(status)) => write!(f, "; THE CARD NOT READY IN {} MS: {:#010x}", host::BUSY_NS / 1_000_000, status),
            Some(After::Silent) => f.write_str("; THE CARD ANSWERS NO CMD13"),
        }
    }
}

impl<S: Slot> Mmc<S> {
    // A request's failure: Range before the card, else IO, said once for each kind of failure (a write's own deadline each
    // time: it takes ten seconds), in two lines (a log record holds 200 bytes). `after`: what the card said after a failed write.
    fn failed(&mut self, what: &str, lba: u64, count: usize, error: card::Error, after: Option<After>) -> DriverError {
        let fault = match error { card::Error::Range => return DriverError::Range, card::Error::Fault(fault) => fault };
        self.failures += 1;
        let long = fault.limit_ns >= host::WRITE_NS;
        if self.said.first(&fault) || long {
            mind::println!("{} A {} OF {} SECTORS AT {} FAILED: {}", TAG, what, count, lba, Why(fault, self.sdhci));
            mind::println!("{} FAILURE {}, ANSWERED AS IO{}{}", TAG, self.failures, if long { "" } else { " (EACH KIND IS SAID ONCE)" }, Far(fault.moved, after));
        }
        DriverError::Io
    }
}

impl<S: Slot> Driver for Mmc<S> {
    fn sectors(&self) -> u64 { self.card.sectors }
    fn read(&mut self, lba: u64, count: usize, out: &mut [u8]) -> Outcome {
        card::read(&mut self.host, &self.card, lba, count, out).map_err(|error| self.failed("READ", lba, count, error, None))
    }
    fn write(&mut self, lba: u64, count: usize, data: &[u8]) -> Outcome {
        if self.read_only { return Err(DriverError::Range); }
        let start = self.host.now_ns();
        let result = card::write(&mut self.host, &self.card, lba, count, data);
        let ms = self.host.now_ns().saturating_sub(start) / 1_000_000;
        if let (false, Some(word)) = (self.stop_said, self.host.stop_word()) {
            self.stop_said = true;
            mind::println!("{} RESP1 {:#010x} AFTER THE CONTROLLER'S FIRST CMD12 (THE CSD LEFT {:#010x}): FOR THE RECORD, NOT JUDGED; CMD13 JUDGES EACH WRITE", TAG, word, (self.card.csd >> 32) as u32);
        }
        match result {
            Ok(()) => {
                if self.slow.first(ms) { mind::println!("{} A WRITE OF {} SECTORS AT {} TOOK {} MS: THE CARD WAS BUSY (SAID AGAIN AT TWICE THAT)", TAG, count, lba, ms); }
                Ok(())
            }
            Err(error) => {
                let after = matches!(error, card::Error::Fault(_)).then(|| card::after_failed_write(&mut self.host, &self.card));
                Err(self.failed("WRITE", lba, count, error, after))
            }
        }
    }
    fn flush(&mut self) -> Outcome {
        if !self.flushed { self.flushed = true; mind::println!("{} FLUSH: THE CARD'S CACHE IS OFF (NO HOST TURNED IT ON), SO EVERY WRITE WAS DONE WHEN THE CARD'S STATUS AFTER IT SAID SO: ANSWERED DONE, NO COMMAND SENT", TAG); }
        Ok(())
    }
    fn read_only(&self) -> bool { self.read_only }
    fn model(&self) -> &[u8] { &self.model[..self.model_len] }
}

// The card's name for block.wit's model: its family and the CID's product name.
fn model(card: &Card) -> ([u8; 24], usize) {
    let (name, _, _) = card::product(card.cid);
    let mut out = [0u8; 24];
    let mut at = 0;
    for &byte in card::family(card).as_bytes().iter().chain(b" CARD ").chain(&name) { out[at] = byte; at += 1; }
    (out, at)
}

fn text(bytes: &[u8]) -> &str { core::str::from_utf8(bytes).unwrap_or("?") }

// The card set up on `host`, said in the log with `clock`, the words of its card clock; None, said, when it was not.
// `check`: the controller's own check of the card before it is served (the A733's read check); false: not served.
fn set_up<S: Slot>(mut host: S, ro: bool, sdhci: bool, clock: &dyn Fn(&S, &Card) -> &'static str, check: &mut dyn FnMut(&mut S, &Card, bool) -> bool) -> Option<Mmc<S>> {
    let card = match card::init(&mut host) {
        Ok(card) => card,
        Err(failure) => {
            match failure {
                Failure::Fault(Step::Ready, fault) if fault.no_answer() => mind::println!("{} NO CARD ANSWERED {}: THE SLOT IS EMPTY, OR ITS CARD IS NO SD MEMORY CARD ({})", TAG, Step::Ready.name(), Why(fault, sdhci)),
                Failure::Fault(step, fault) => mind::println!("{} NO CARD SET UP: {} FAILED: {}", TAG, step.name(), Why(fault, sdhci)),
                Failure::Interface(echo) => mind::println!("{} NO CARD SET UP: CMD8 ANSWERED {:#x}, NOT THE VOLTAGE AND PATTERN {:#x} ASKED", TAG, echo, card::IF_COND),
                Failure::NotReady(ocr) => mind::println!("{} NO CARD SET UP: STILL BUSY AFTER {} MS OF ACMD41 (OCR {:#010x})", TAG, card::READY_NS / 1_000_000, ocr),
                Failure::Capacity(csd) => mind::println!("{} NO CARD SET UP: A CSD OF STRUCTURE {} IS NOT SIZED HERE (SDUC, PAST 2 TIB, IS NOT SERVED): {:#034x}", TAG, card::bits(csd, 127, 126), csd),
                Failure::Locked(status) => mind::println!("{} NO CARD SET UP: IT IS LOCKED BY A PASSWORD (STATUS {:#010x})", TAG, status),
            }
            return None;
        }
    };
    let (name, maker, oem) = card::product(card.cid);
    let read_only = ro || card.protected;
    if !check(&mut host, &card, read_only) { return None; }
    mind::println!("{} {} CARD {:?} (MID {:#04x}, OEM {:?}): {} SECTORS ({} MIB), RCA {:#06x}, {} DATA LINE{}, {} SPEED, {}; {} BY THE CPU, POLLED{}", TAG,
                   card::family(&card), text(&name), maker, text(&oem), card.sectors, card.sectors / 2048, card.rca, if card.four_bit { 4 } else { 1 }, if card.four_bit { "S" } else { "" },
                   if card.high_speed { "HIGH" } else { "DEFAULT" }, clock(&host, &card), if sdhci { "THE BUFFER PORT" } else { "THE FIFO" },
                   if card.protected { ", READ-ONLY: THE CARD IS WRITE-PROTECTED" } else if ro { ", READ-ONLY BY ITS ARGUMENT" } else { "" });
    let (model, model_len) = model(&card);
    Some(Mmc { host, card, read_only, said: Said::default(), slow: Slow::default(), failures: 0, model, model_len, flushed: false, sdhci, stop_said: false })
}

// The registers in SLOT_DEV0, at least `span` bytes.
fn registers(span: usize) -> Option<Mmio> {
    if cap_info(SLOT_DEV0).0 != CAP_KIND_MMIO { mind::println!("{} NO REGISTERS IN SLOT_DEV0", TAG); return None; }
    let registers = Mmio::map(SLOT_DEV0).ok()?;
    if registers.len() < span { mind::println!("{} ITS REGISTERS ARE {} BYTES: {:#x} ARE NEEDED", TAG, registers.len(), span); return None; }
    Some(registers)
}

// The Allwinner controller (100004-MOB-0005).
fn probe_sunxi(compatible: &str, ro: bool, a733_profile: bool) -> Option<Mmc<Host<Regs, System>>> {
    let controller = if compatible.is_empty() {
        mind::println!("{} NO COMPATIBLE STRING IN ITS ARGUMENT: THE NODE IS TAKEN AS AN SD SLOT", TAG);
        Controller::Sd
    } else if let Some(controller) = host::controller(compatible) {
        controller
    } else {
        mind::println!("{} {} IS A CONTROLLER THIS DRIVER DOES NOT KNOW: NOT DRIVEN", TAG, compatible);
        return None;
    };
    let registers = registers(host::SPAN)?;
    let host = if controller == Controller::V5p3x {
        if !a733_profile || registers.len() < host::VERSION + 4 {
            mind::println!("{} V5P3X NEEDS THE QUALIFIED A733 PROFILE AND REVISION REGISTER: NOT DRIVEN", TAG);
            return None;
        }
        match Host::v5p3x(Regs(registers), System) {
            Ok(host) => host,
            Err(why) => { mind::println!("{} {}: NOT DRIVEN", TAG, why); return None; }
        }
    } else { Host::new(Regs(registers), System, true) };
    if host.conservative_sdr() { mind::println!("{} A733 V5P3X REVISION {:#010X}: 24 MHZ MODULE, SDR/2, DEFAULT SPEED; DRV_DL RETAINED", TAG, host::V5P3X_VERSION); }
    let kept = host.kept();
    mind::println!("{} {}: KEPT FROM U-BOOT: CLKCR {:#010x} (DIVIDER {}), WIDTH {}, NTSR {:#010x}, THLDC {:#010x}, SAMP_DL {:#010x}", TAG,
                   if compatible.is_empty() { "?" } else { compatible }, kept.clkcr, kept.divider(), kept.width, kept.ntsr, kept.thldc, kept.samp_dl);
    set_up(host, ro, false, &|host, card| if card.high_speed || host.conservative_sdr() { "U-BOOT'S CARD CLOCK" } else { "HALF U-BOOT'S CARD CLOCK" }, &mut read_check)
}

// An eMMC's controller (100004-MOB-0005, the H5's mmc2): its clock as U-Boot left it, or not driven; the device
// identified through the guard and only read, whatever the arguments say.
fn probe_emmc(compatible: &str, ro: bool) -> Option<Mmc<emmc::Guard<Host<Regs, System>>>> {
    mind::println!("{} {}: AN eMMC, READ-ONLY WHATEVER ITS ARGUMENTS{}: NOTHING IS WRITTEN, SWITCHED (CMD6) OR ERASED; ONE DATA LINE, DEFAULT SPEED AT MOST", TAG,
                   compatible, if ro { "" } else { " (THEY DID NOT SAY ro)" });
    let registers = registers(host::SPAN)?;
    // Linux's sun50i_a64_emmc_cfg masks no DAT0 while the clock changes.
    let mut host = Host::new(Regs(registers), System, false);
    let kept = host.kept();
    let (gctrl, tmout) = { use host::Bus; (host.bus.read(host::GCTRL), host.bus.read(host::TMOUT)) };
    mind::println!("{} {}: KEPT FROM U-BOOT: CLKCR {:#010x} (DIVIDER {}), WIDTH {}, NTSR {:#010x}, THLDC {:#010x}, SAMP_DL {:#010x}; GCTRL {:#010x}, TMOUT {:#010x}", TAG,
                   compatible, kept.clkcr, kept.divider(), kept.width, kept.ntsr, kept.thldc, kept.samp_dl, gctrl, tmout);
    match emmc::left_clocked(tmout, kept.ntsr) {
        Ok(emmc::Timing::New) => {}
        Ok(emmc::Timing::Old) => mind::println!("{} {}: NTSR {:#010x}: THE OLD TIMING MODE, ITS PHASES THE CLOCK CONTROLLER'S, KEPT AS U-BOOT LEFT IT; A STOPPED MODULE CLOCK SHOWS AS THE RESET'S DEADLINE", TAG, compatible, kept.ntsr),
        Err(emmc::Unclocked::Dead) => {
            mind::println!("{} {}: ITS REGISTERS READ AS ZEROS (TMOUT 0, NOT ITS RESET VALUE 0xffffff40): IN RESET OR ITS BUS GATE CLOSED, WHICH THE CLOCK CONTROLLER OPENS, NOT THIS DRIVER: NOT DRIVEN, NOTHING WRITTEN", TAG, compatible);
            return None;
        }
    }
    let mut guard = emmc::Guard::new(host);
    let found = match emmc::init(&mut guard) {
        Ok(found) => found,
        Err(failure) => {
            match failure {
                emmc::Failure::Fault(step, fault) => {
                    let clock = matches!((step, fault.what), (emmc::Step::Start | emmc::Step::Clock, What::Deadline(_)));
                    mind::println!("{} NO eMMC IDENTIFIED: {} FAILED: {}{}", TAG, step.name(), Why(fault, false),
                                   if clock { " (ITS MODULE CLOCK MAY BE STOPPED: THE CLOCK CONTROLLER'S, NOT THIS DRIVER'S)" } else { "" });
                }
                emmc::Failure::NotReady(ocr) => mind::println!("{} NO eMMC IDENTIFIED: STILL BUSY AFTER {} MS OF CMD1 (OCR {:#010x})", TAG, emmc::READY_NS / 1_000_000, ocr),
                emmc::Failure::Locked(status) => mind::println!("{} NO eMMC IDENTIFIED: IT IS LOCKED BY A PASSWORD (STATUS {:#010x})", TAG, status),
                emmc::Failure::Capacity { ocr, sec_count } => mind::println!("{} NO eMMC IDENTIFIED: NO SIZE (OCR {:#010x}, SEC_COUNT {})", TAG, ocr, sec_count),
            }
            return None;
        }
    };
    let (card, ext) = (found.card, found.ext);
    let cid = emmc::cid(card.cid, ext.rev);
    let scale = { let d = guard.slot.kept().divider() as u32; if d == 0 { 1 } else { 2 * d } };
    // Two lines, as a log record holds 200 bytes.
    mind::println!("{} eMMC {:?} (MID {:#04x}, OID {:#04x}, {}, REVISION {}.{}, SERIAL {:#010x}, MADE {}-{:02}): {} SECTORS ({} MIB), {}-ADDRESSED", TAG,
                   text(cid.trimmed()), cid.mid, cid.oid, cid.kind(), cid.prv >> 4, cid.prv & 15, cid.serial, cid.year, cid.month, card.sectors, card.sectors / 2048,
                   if card.blocks { "SECTOR" } else { "BYTE" });
    mind::println!("{} eMMC EXT_CSD REV {} ({}), CARD_TYPE {:#04x}; BOOT PARTITIONS 2 x {} KIB, RPMB {} KIB, PARTITION_CONFIG {:#04x} (BOOT FROM {}, ACCESS {}), PARTITIONING {}; RCA {:#06x}, 1 DATA LINE, DEFAULT SPEED, U-BOOT'S MODULE CLOCK / {}; READ-ONLY{}", TAG,
                   ext.rev, emmc::version(ext.rev), ext.card_type, ext.boot_kib(), ext.rpmb_kib(), ext.partition_config,
                   ext.boot_from(), ext.access(), if ext.partition_setting_completed & 1 != 0 { "COMPLETED" } else { "NOT SET" }, card.rca, 2 * scale,
                   if card.protected { ", AND THE CSD SAYS WRITE-PROTECTED" } else { "" });
    survey(&mut guard, &found);
    let mut out = [0u8; 24];
    let mut at = 0;
    for &byte in b"EMMC ".iter().chain(cid.trimmed()) { out[at] = byte; at += 1; }
    Some(Mmc { host: guard, card, read_only: true, said: Said::default(), slow: Slow::default(), failures: 0, model: out, model_len: at, flushed: false, sdhci: false, stop_said: false })
}

// What the eMMC holds, for the human: sector 0's table (and sector 1's GPT header behind a protective MBR), and whether
// sector 16 holds an Allwinner boot program.
fn survey(host: &mut emmc::Guard<Host<Regs, System>>, found: &emmc::Emmc) {
    let mut sector = [0u8; 512];
    let read = |host: &mut emmc::Guard<Host<Regs, System>>, lba: u64, sector: &mut [u8; 512]| match emmc::read(host, found, lba, 1, sector) {
        Ok(()) => true,
        Err(card::Error::Range) => { mind::println!("{} eMMC SECTOR {}: PAST ITS END", TAG, lba); false }
        Err(card::Error::Fault(fault)) => { mind::println!("{} eMMC SECTOR {}: NOT READ: {}", TAG, lba, Why(fault, false)); false }
    };
    if read(host, 0, &mut sector) {
        let table = emmc::table(&sector);
        match table {
            emmc::Table::Mbr { signature, entries } => {
                mind::println!("{} eMMC SECTOR 0: AN MBR, DISK SIGNATURE {:08X}, {} PARTITIONS{}", TAG, signature, entries.iter().flatten().count(), if table.protective() { " (A GPT'S PROTECTIVE MBR)" } else { "" });
                for entry in entries.iter().flatten() {
                    mind::println!("{} eMMC MBR PARTITION {}: TYPE {:02X}{}, {} SECTORS ({} MIB) FROM {}", TAG, entry.number, entry.kind, if entry.boot { ", ACTIVE" } else { "" }, entry.count, entry.count / 2048, entry.first);
                }
            }
            emmc::Table::Blank => mind::println!("{} eMMC SECTOR 0: ALL ZEROS, NO PARTITION TABLE", TAG),
            emmc::Table::Unknown => mind::println!("{} eMMC SECTOR 0: NO MBR (NO 55 AA AT ITS END); ITS FIRST BYTES {:02x?}", TAG, &sector[..16]),
        }
        if table.protective() && read(host, 1, &mut sector) {
            match emmc::gpt(&sector) {
                Some(g) => mind::println!("{} eMMC SECTOR 1: A GPT HEADER (EFI PART, REVISION {:#010x}): {} ENTRIES OF {} BYTES FROM SECTOR {}, USABLE {} TO {}", TAG,
                                          g.revision, g.entries, g.entry_size, g.entries_at, g.first_usable, g.last_usable),
                None => mind::println!("{} eMMC SECTOR 1: NO GPT HEADER (NO EFI PART)", TAG),
            }
        }
    }
    if read(host, emmc::BOOT0_SECTOR, &mut sector) {
        mind::println!("{} eMMC SECTOR {} (8 KIB IN): {}", TAG, emmc::BOOT0_SECTOR, if emmc::boot0(&sector) { "AN ALLWINNER BOOT PROGRAM (eGON.BT0)" } else { "NO ALLWINNER BOOT PROGRAM (NO eGON.BT0)" });
    }
}

// The A733's opt-in read check (205-MOB-0025): six sectors read twice and compared, before the card is served.
#[cfg(feature = "read-check")]
fn read_check(host: &mut Host<Regs, System>, card: &Card, read_only: bool) -> bool {
    if !(host.conservative_sdr() && read_only) { return true; }
    mind::println!("{} READ-CHECK CID {:032x}, CSD {:032x}, SECTORS {}", TAG, card.cid, card.csd, card.sectors);
    if let Err(error) = read_check::run(host, card, |lba, data| {
        let mut hex = [0u8; 64];
        for (i, byte) in mind::sha256::digest(data).into_iter().enumerate() {
            hex[2 * i] = b"0123456789abcdef"[(byte >> 4) as usize];
            hex[2 * i + 1] = b"0123456789abcdef"[(byte & 15) as usize];
        }
        mind::println!("{} READ-CHECK LBA {} COUNT 1 TWICE SHA256 {}", TAG, lba, text(&hex));
    }) {
        mind::println!("{} READ-CHECK FAILED {:?}: NOT SERVED", TAG, error);
        return false;
    }
    true
}
#[cfg(not(feature = "read-check"))]
fn read_check(_host: &mut Host<Regs, System>, _card: &Card, _read_only: bool) -> bool { true }

// An SDHCI's identity in the log, and whether it is one this driver may drive: a version it knows, and no eMMC's slot.
fn sdhci_seen(name: &str, regs: &mut Regs) -> Option<u32> {
    use sdhci::Bus;
    let (version, caps, caps1) = (regs.read16(sdhci::HOST_VERSION), regs.read32(sdhci::CAPABILITIES), regs.read32(sdhci::CAPABILITIES1));
    let (present, control, clock) = (regs.read32(sdhci::PRESENT_STATE), regs.read8(sdhci::HOST_CONTROL), regs.read16(sdhci::CLOCK_CONTROL));
    mind::println!("{} {}: HOST VERSION {:#06x}, CAPABILITIES {:#010x} {:#010x}; LEFT BY U-BOOT: PRESENT {:#010x}, HOST CONTROL {:#04x}, CLOCK CONTROL {:#06x}", TAG,
                   name, version, caps, caps1, present, control, clock);
    if version == 0xFFFF || caps == 0xFFFF_FFFF {
        mind::println!("{} {}: ITS REGISTERS READ ALL ONES: ITS GATES OR ITS RESET ARE CLOSED (THE PLATFORM'S, U-BOOT OPENS THEM): NOT DRIVEN", TAG, name);
        return None;
    }
    if version & 0xFF > 5 { mind::println!("{} {}: SPECIFICATION VERSION {} IS PAST 4.20, WHICH THIS DRIVER KNOWS: NOT DRIVEN", TAG, name, version & 0xFF); return None; }
    if sdhci::slot_type(caps) == sdhci::SLOT_EMBEDDED { mind::println!("{} {}: AN EMBEDDED SLOT (AN eMMC'S): NOT DRIVEN", TAG, name); return None; }
    Some(caps)
}

// The word after `key=` among the arguments, as a number (0x for hexadecimal).
fn number(args: &str, key: &str) -> Option<u64> {
    let value = args.split_whitespace().find_map(|word| word.strip_prefix(key)?.strip_prefix('='))?;
    match value.strip_prefix("0x") { Some(hex) => u64::from_str_radix(hex, 16).ok(), None => value.parse().ok() }
}

// The JLQ JR510's microSD host (100005-DRV-0146): only at 0x34456000, never the eMMC host; top_crg's page when lent.
fn probe_jlq(args: &str, ro: bool) -> Option<Mmc<JlqHost>> {
    use sdhci::Bus;
    let Some(address) = number(args, "reg") else {
        mind::println!("{} {}: NO reg= IN ITS ARGUMENT, SO NOT KNOWN TO BE THE MICROSD HOST AT {:#x}: NOT DRIVEN", TAG, JLQ, jlq::SD_HOST);
        return None;
    };
    if let Some(why) = jlq::refused(address, 0) { mind::println!("{} {} AT {:#x}: {}: NOT DRIVEN", TAG, JLQ, address, why); return None; }
    let page = registers(jlq::SPAN)?;
    let length = page.len();
    let mut regs = Regs(page);
    let caps = sdhci_seen(JLQ, &mut regs)?;
    if let Some(why) = jlq::refused(address, caps) { mind::println!("{} {} AT {:#x}: {}: NOT DRIVEN", TAG, JLQ, address, why); return None; }
    let crg = if cap_info(SLOT_DEV1).0 == CAP_KIND_MMIO { Mmio::map(SLOT_DEV1).ok().filter(|m| m.len() >= jlq::CRG_CLKTX + 4).map(Crg) } else { None };
    let left = number(args, "clock").map_or(jlq::LEFT_HZ, |hz| hz as u32);
    let vendor = regs.read16(jlq::VENDOR_POINTER) as usize & 0xFFF;
    let version = if vendor + 4 <= length { regs.read32(vendor + jlq::MSHC_VERSION) } else { 0 };
    match &crg {
        Some(crg) => mind::println!("{} {}: VENDOR AREA AT {:#x} (MSHC {:#010x}); THE CARD CLOCK BY TOP_CRG'S DIVIDER (+{:#x} READS {:#010x}), THE HOST'S AT 0", TAG,
                                    JLQ, vendor, version, jlq::CRG_CLKTX, crg.0.read32(jlq::CRG_CLKTX)),
        None => mind::println!("{} {}: VENDOR AREA AT {:#x} (MSHC {:#010x}); TOP_CRG NOT LENT: THE CARD CLOCK BY THE HOST'S OWN DIVIDER OF THE {} HZ LEFT, WHICH JLQ'S DRIVER DOES NOT USE (THE CARD MAY BE IDENTIFIED FASTER THAN 400 KHZ)", TAG,
                                JLQ, vendor, version, left),
    }
    let platform = jlq::Jlq::new(&mut regs, length, crg, left);
    let host = sdhci::Sdhci::new(regs, System, platform);
    set_up(host, ro, true, &|host, _| {
        match (host.platform.crg.is_some(), host.hz) {
            (true, hz) if hz >= 25_000_000 => "25 MHZ FROM TOP_CRG",
            (true, _) => "TOP_CRG'S CLOCK",
            (false, _) => "THE HOST'S DIVIDER",
        }
    }, &mut |_, _, _| true)
}

// A PCI SDHCI (class 08:05): the standard's divider of the capabilities' base clock, or of `clock=`.
fn probe_pci(args: &str, ro: bool) -> Option<Mmc<PciHost>> {
    let mut regs = Regs(registers(sdhci::SPAN)?);
    sdhci_seen(PCI_SDHCI, &mut regs)?;
    let platform = sdhci::Standard { base_hz: number(args, "clock").map(|hz| hz as u32), max_hz: sdhci::HIGH_HZ };
    set_up(sdhci::Sdhci::new(regs, System, platform), ro, true, &|_, card| if card.high_speed { "50 MHZ OR LESS" } else { "25 MHZ OR LESS" }, &mut |_, _, _| true)
}

mind::entry!(main);
fn main(_info: &'static BootInfo) {
    let args = mind::process::args_str();
    let compatible = args.split_whitespace().find(|word| word.contains(',')).unwrap_or("");
    let ro = args.split_whitespace().any(|word| word == "ro");
    match compatible {
        JLQ => {
            let mut disk = probe_jlq(args, ro);
            if disk.is_none() { mind::println!("{} NO DEVICE: EVERY REQUEST IS ANSWERED NOT-FOUND", TAG); }
            block::serve(KIND_MMC, disk.as_mut().map(|d| d as &mut dyn Driver));
        }
        PCI_SDHCI => {
            let mut disk = probe_pci(args, ro);
            if disk.is_none() { mind::println!("{} NO DEVICE: EVERY REQUEST IS ANSWERED NOT-FOUND", TAG); }
            block::serve(KIND_MMC, disk.as_mut().map(|d| d as &mut dyn Driver));
        }
        _ if host::controller(compatible) == Some(Controller::Emmc) => {
            let mut disk = probe_emmc(compatible, ro);
            if disk.is_none() { mind::println!("{} NO DEVICE: EVERY REQUEST IS ANSWERED NOT-FOUND", TAG); }
            block::serve(KIND_MMC, disk.as_mut().map(|d| d as &mut dyn Driver));
        }
        _ => {
            let mut disk = probe_sunxi(compatible, ro, args.split_whitespace().any(|word| word == "a733-sd-24m"));
            if disk.is_none() { mind::println!("{} NO DEVICE: EVERY REQUEST IS ANSWERED NOT-FOUND", TAG); }
            block::serve(KIND_MMC, disk.as_mut().map(|d| d as &mut dyn Driver));
        }
    }
}
