#![no_std]
#![no_main]
// LEGACY: the whole driver: primary IDE channel by PIO on ISA ports (docs/legacy.md).
// Ring 3 primary-channel ATA driver: PIO LBA28 without interrupts (nIEN), block protocol for vfs_server: READ SECTORS,
// WRITE SECTORS and the flush IDENTIFY calls for, as ahci's (ahci/src/cache.rs; writes only for clients with the write
// badge, see mind::block_protocol). Every wait ends at a deadline and fails the request, which the log names once
// (000-DRV-0064, ide.rs), and the channel is reset before the next, as is one the last instance left in the middle of a
// command (000-DRV-0174); a flush's outcome is said once of each kind (307-DRV-0055).
#[path = "../../ahci/src/cache.rs"]
mod cache;
mod ide;
#[path = "../../ahci/src/model.rs"]
mod model;

use cache::{Flush, Said};
use ide::{Bus, Fault, Ide};
use mind::abi::{BootInfo, BLOCK_KIND_ATA, SLOT_DEV0, SLOT_DEV1};
use mind::block::{self, Driver, DriverError, Outcome};
use mind::dev::Ports;

// The command block's ports and the control port, each its own grant.
struct Channel { io: Ports, control: Ports }

impl Bus for Channel {
    fn in8(&self, port: u16) -> u8 { if port == ide::CONTROL { self.control.in8(port) } else { self.io.in8(port) } }
    fn out8(&self, port: u16, value: u8) { if port == ide::CONTROL { self.control.out8(port, value) } else { self.io.out8(port, value) } }
    fn read_words(&self, port: u16, words: &mut [u16]) -> bool { self.io.read_words(port, words).is_ok() }
    fn write_words(&self, port: u16, words: &[u16]) -> bool { self.io.write_words(port, words).is_ok() }
    fn now_ns(&self) -> u64 { mind::time::monotonic_ns() }
    fn sleep(&self) { mind::time::sleep(1); }
}

// `failing`: the fault the last request ended with, so that a run of them is logged once, and the drive's return;
// `cache`: what a flush does, from IDENTIFY.
// `model`: the drive's own name for itself, for the installer's list (352-DRV-0118).
// `refused`: the drive refused its flush command (ABRT), until the driver restarts (block.wit 2.2, for 307-STO-0055).
struct Ata { ide: Ide<Channel>, failing: Option<Fault>, cache: Flush, said: Said, refused: bool, model: [u8; 40] }

impl Ata {
    fn done(&mut self, what: &str, lba: u64, count: usize, result: Result<(), Fault>) -> Outcome {
        match result {
            Ok(()) => { if self.failing.take().is_some() { mind::println!("[ATA] THE DRIVE ANSWERS AGAIN"); } Ok(()) }
            Err(Fault::Refused) => { mind::println!("[ATA] {} OF {} SECTORS AT {} REFUSED: OUTSIDE ONE COMMAND, THE DRIVE OR THE BUFFER", what, count, lba); Err(DriverError::Range) }
            Err(fault) => {
                if self.failing.replace(fault) != Some(fault) {
                    mind::println!("[ATA] {} AT {} FAILED: {}", what, lba, match fault {
                        Fault::Busy => "THE DRIVE STAYED BUSY PAST ITS DEADLINE; THE CHANNEL WAS RESET", Fault::NoData => "NO DATA CAME IN TIME; THE CHANNEL WAS RESET", _ => "THE DRIVE REPORTED AN ERROR" });
                }
                Err(DriverError::Io)
            }
        }
    }
}

impl Driver for Ata {
    fn sectors(&self) -> u64 { self.ide.sectors }
    fn read(&mut self, lba: u64, count: usize, out: &mut [u8]) -> Outcome { let r = self.ide.read(lba, count, out); self.done("READ", lba, count, r) }
    fn write(&mut self, lba: u64, count: usize, data: &[u8]) -> Outcome { let r = self.ide.write(lba, count, data); self.done("WRITE", lba, count, r) }
    fn flush(&mut self) -> Outcome {
        let command = match self.cache {
            Flush::Send(command) => command,
            none => {
                if self.said.first(Said::NO_CACHE) { mind::println!("[ATA] FLUSH: NO WRITE CACHE TO EMPTY ({}): ANSWERED DONE, NO COMMAND SENT", cache::why(none)); }
                return Ok(());
            }
        };
        let r = self.ide.flush(command);
        let name = cache::name(command);
        match r {
            Ok(()) => if self.said.first(Said::DONE) { mind::println!("[ATA] FLUSH: {} SENT, THE DRIVE SAID DONE", name); },
            Err(Fault::Error) => {
                // ABRT alone: the drive does not take the command, so no flush will empty its cache.
                if cache::refused(self.ide.error()) { self.refused = true; }
                if self.said.first(Said::REFUSED) { mind::println!("[ATA] FLUSH: {} REFUSED BY THE DRIVE: ANSWERED AS FAILED, NEVER AS DONE", name); }
            }
            Err(_) => if self.said.first(Said::UNANSWERED) { mind::println!("[ATA] FLUSH: {} NOT ANSWERED BY ITS DEADLINE: ANSWERED AS FAILED, NEVER AS DONE", name); },
        }
        self.done("FLUSH", 0, 0, r)
    }
    fn flushing(&self) -> mind::idl::block::Flushing {
        match self.cache { Flush::Send(_) if self.refused => mind::idl::block::Flushing::Refused, Flush::Send(_) => mind::idl::block::Flushing::Cache, _ => mind::idl::block::Flushing::None }
    }
    fn read_only(&self) -> bool { false }
    fn model(&self) -> &[u8] { &self.model }
}

mind::entry!(main);
fn main(_info: &'static BootInfo) {
    let mut disk = Ide::probe(Channel { io: Ports(SLOT_DEV0), control: Ports(SLOT_DEV1) }).map(|ide| Ata { cache: cache::flush(|i| ide.identify[i]), model: model::model(|i| ide.identify[i]), ide, failing: None, said: Said::new(), refused: false });
    match &disk {
        Some(d) => mind::println!("[ATA] PRIMARY MASTER: {} SECTORS", d.ide.sectors),
        None => mind::println!("[ATA] NO DISK ON PRIMARY CHANNEL"),
    }
    block::serve(BLOCK_KIND_ATA, disk.as_mut().map(|d| d as &mut dyn Driver));
}
