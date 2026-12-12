#![no_std]
#![no_main]
// Ring 3 driver of the Allwinner SD/MMC controller's SD slot (100004-MOB-0005): the H616/H618's SMHC0 and the H5's and
// the A64's `-mmc` controllers, by the device-tree node init lends (its registers in SLOT_DEV0; its line is past the ones
// the kernel lends, so every status is polled). The card is set up again from the state U-Boot left (card.rs), on the
// module clock U-Boot left; sectors move through the FIFO by the CPU, one request at a time, each wait with a deadline
// (host.rs). Reads, writes (for clients with the write badge, mind::block_protocol) and flushes, which have nothing to
// empty: the card's cache is off unless a host turns it on. Arguments: the node's compatible string, and `ro` for an
// instance that only reads. Holds its registers only.
use core::fmt;
use mind::abi::{BootInfo, CAP_KIND_MMIO, SLOT_DEV0};
use mind::block::{self, Driver, DriverError, Outcome};
use mind::dev::{cap_info, Mmio};

mod card;
mod host;
#[cfg(feature = "read-check")]
mod read_check;

use card::{Card, Failure, Step};
use host::{Controller, Fault, Host, Said, Stage, What};

/// The block kind this driver answers, after BLOCK_KIND_NVME (6); asked of KRN as `abi::BLOCK_KIND_MMC` (100004-MOB-0005).
const KIND_MMC: usize = 7;
const TAG: &str = "[SUNXI_MMC]";

struct Regs(Mmio);
impl host::Bus for Regs {
    fn read(&mut self, offset: usize) -> u32 { self.0.read32(offset) }
    fn write(&mut self, offset: usize, value: u32) { self.0.write32(offset, value) }
}

struct System;
impl host::Clock for System {
    fn now_ns(&mut self) -> u64 { mind::time::monotonic_ns() }
    fn sleep(&mut self) { mind::time::sleep(1); }
}

// `said`: the kinds of failure already in the log; `failures`: all of them; `flushed`: the flush line said.
struct Mmc { host: Host<Regs, System>, card: Card, read_only: bool, said: Said, failures: u64, model: [u8; 24], model_len: usize, flushed: bool }

// A fault in words, with the registers.
struct Why(Fault);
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
                let (what, ns) = match stage {
                    Stage::Reset => ("ITS RESET", host::RESET_NS), Stage::Clock => ("A CLOCK CHANGE", host::CLOCK_NS),
                    Stage::Command => ("THE COMMAND", host::COMMAND_NS), Stage::Data => ("THE DATA", host::DATA_NS),
                    Stage::Done => ("THE TRANSFER", host::DATA_NS), Stage::Busy => ("THE CARD'S BUSY", host::BUSY_NS),
                };
                write!(f, "NO END OF {} WITHIN {} MS{}", what, ns / 1_000_000, if matches!(stage, Stage::Data | Stage::Done) { " AND 10 MS A BLOCK" } else { "" })?;
            }
            What::Status => f.write_str("THE CARD'S STATUS HAS ERROR BITS")?,
        }
        write!(f, " (CMD{} ARG {:#x}; RINT {:#010x}, STATUS {:#010x}, RESP0 {:#010x})", fault.index, fault.arg, fault.rint, fault.status, fault.response)
    }
}

impl Mmc {
    // A request's failure: Range before the card, else IO, said once for each kind of failure.
    fn failed(&mut self, what: &str, lba: u64, count: usize, error: card::Error) -> DriverError {
        let fault = match error { card::Error::Range => return DriverError::Range, card::Error::Fault(fault) => fault };
        self.failures += 1;
        if self.said.first(&fault) {
            mind::println!("{} A {} OF {} SECTORS AT {} FAILED: {}: ANSWERED AS IO (FAILURE {}; EACH KIND IS SAID ONCE)", TAG, what, count, lba, Why(fault), self.failures);
        }
        DriverError::Io
    }
}

impl Driver for Mmc {
    fn sectors(&self) -> u64 { self.card.sectors }
    fn read(&mut self, lba: u64, count: usize, out: &mut [u8]) -> Outcome {
        card::read(&mut self.host, &self.card, lba, count, out).map_err(|error| self.failed("READ", lba, count, error))
    }
    fn write(&mut self, lba: u64, count: usize, data: &[u8]) -> Outcome {
        if self.read_only { return Err(DriverError::Range); }
        card::write(&mut self.host, &self.card, lba, count, data).map_err(|error| self.failed("WRITE", lba, count, error))
    }
    fn flush(&mut self) -> Outcome {
        if !self.flushed { self.flushed = true; mind::println!("{} FLUSH: THE CARD'S CACHE IS OFF (NO HOST TURNED IT ON), SO EVERY WRITE WAS DONE WHEN ITS BUSY ENDED: ANSWERED DONE, NO COMMAND SENT", TAG); }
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

fn probe(compatible: &str, ro: bool, a733_profile: bool) -> Option<Mmc> {
    let controller = if compatible.is_empty() {
        mind::println!("{} NO COMPATIBLE STRING IN ITS ARGUMENT: THE NODE IS TAKEN AS AN SD SLOT", TAG);
        Controller::Sd
    } else if let Some(controller) = host::controller(compatible) {
        controller
    } else {
        mind::println!("{} {} IS A CONTROLLER THIS DRIVER DOES NOT KNOW: NOT DRIVEN", TAG, compatible);
        return None;
    };
    if controller == Controller::Emmc {
        mind::println!("{} {}: AN eMMC'S CONTROLLER, WHOSE CARD NEEDS A SEQUENCE NOT WRITTEN YET (CMD1, THE EXT_CSD): NOT DRIVEN", TAG, compatible);
        return None;
    }
    if cap_info(SLOT_DEV0).0 != CAP_KIND_MMIO { mind::println!("{} NO REGISTERS IN SLOT_DEV0", TAG); return None; }
    let registers = Mmio::map(SLOT_DEV0).ok()?;
    if registers.len() < host::SPAN { mind::println!("{} ITS REGISTERS ARE {} BYTES: THE FIFO AT 0x200 IS PAST THEM", TAG, registers.len()); return None; }
    let mut host = if controller == Controller::V5p3x {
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
    let card = match card::init(&mut host) {
        Ok(card) => card,
        Err(failure) => {
            match failure {
                Failure::Fault(Step::Ready, fault) if fault.no_answer() => mind::println!("{} NO CARD ANSWERED {}: THE SLOT IS EMPTY, OR ITS CARD IS NO SD MEMORY CARD ({})", TAG, Step::Ready.name(), Why(fault)),
                Failure::Fault(step, fault) => mind::println!("{} NO CARD SET UP: {} FAILED: {}", TAG, step.name(), Why(fault)),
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
    #[cfg(feature = "read-check")]
    if host.conservative_sdr() && read_only {
        mind::println!("{} READ-CHECK CID {:032x}, CSD {:032x}, SECTORS {}", TAG, card.cid, card.csd, card.sectors);
        if let Err(error) = read_check::run(&mut host, &card, |lba, data| {
            let mut hex = [0u8; 64];
            for (i, byte) in mind::sha256::digest(data).into_iter().enumerate() {
                hex[2 * i] = b"0123456789abcdef"[(byte >> 4) as usize];
                hex[2 * i + 1] = b"0123456789abcdef"[(byte & 15) as usize];
            }
            mind::println!("{} READ-CHECK LBA {} COUNT 1 TWICE SHA256 {}", TAG, lba, text(&hex));
        }) {
            mind::println!("{} READ-CHECK FAILED {:?}: NOT SERVED", TAG, error);
            return None;
        }
    }
    mind::println!("{} {} CARD {:?} (MID {:#04x}, OEM {:?}): {} SECTORS ({} MIB), RCA {:#06x}, {} DATA LINE{}, {} SPEED, {}; THE FIFO BY THE CPU, POLLED{}", TAG,
                   card::family(&card), text(&name), maker, text(&oem), card.sectors, card.sectors / 2048, card.rca, if card.four_bit { 4 } else { 1 }, if card.four_bit { "S" } else { "" },
                   if card.high_speed { "HIGH" } else { "DEFAULT" },
                   if card.divider == kept.divider() { "U-BOOT'S CARD CLOCK" } else { "HALF U-BOOT'S CARD CLOCK" },
                   if card.protected { ", READ-ONLY: THE CARD IS WRITE-PROTECTED" } else if ro { ", READ-ONLY BY ITS ARGUMENT" } else { "" });
    let (model, model_len) = model(&card);
    Some(Mmc { host, card, read_only, said: Said::default(), failures: 0, model, model_len, flushed: false })
}

mind::entry!(main);
fn main(_info: &'static BootInfo) {
    let args = mind::process::args_str();
    let compatible = args.split_whitespace().find(|word| word.contains(',')).unwrap_or("");
    let ro = args.split_whitespace().any(|word| word == "ro");
    let mut disk = probe(compatible, ro, args.split_whitespace().any(|word| word == "a733-sd-24m"));
    if disk.is_none() { mind::println!("{} NO DEVICE: EVERY REQUEST IS ANSWERED NOT-FOUND", TAG); }
    block::serve(KIND_MMC, disk.as_mut().map(|d| d as &mut dyn Driver));
}
