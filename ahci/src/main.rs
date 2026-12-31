#![no_std]
#![no_main]
// Ring 3 AHCI (SATA) driver: HBA registers via an MMIO capability, commands and data in its own DMA region. READ DMA
// EXT, WRITE DMA EXT and the flush IDENTIFY calls for (cache.rs; writes only for clients with the write badge, see
// mind::block_protocol): a drive without a write cache, or with it off, is answered done with no command, and one that
// refuses or does not answer a flush is answered failed, each said once in the log (307-DRV-0055).
// Every wait ends at a deadline; a request is checked against the DMA region here; a failed command restarts the port,
// and the log names a run of failures once (000-DRV-0064, checks.rs). Each port's signature is received before it is
// read, as a controller the firmware left untouched needs (307-DRV-0068, checks.rs). Of several disks it serves the one
// the system was started from, else the first (000-DRV-0179).
mod cache;
mod checks;
mod model;

use cache::{Flush, Said};
use checks::{Answer, Bohc, Clock, Handoff, Ports, CLB, CMD, CMD_CR, CMD_FR, CMD_FRE, CMD_ST, COMMAND_NS, FB, FLUSH_NS, READY_NS, SERR, STOP_NS, TFD};
use mind::abi::{BootInfo, BootVolume, BLOCK_KIND_AHCI, SLOT_DEV0, SLOT_MEM, VOLUME_GPT, VOLUME_MBR};
use mind::block::{self, Driver, DriverError, Outcome};
use mind::dev::{Dma, Mmio};
use mind::partition;

const CAP2: usize = 0x24; const BOHC: usize = 0x28; const GHC: usize = 0x04; const PI: usize = 0x0C;
const IS: usize = 0x10; const CI: usize = 0x38; // a port's, the others in checks.rs
const CMD_SUD: u32 = 2; const CMD_POD: u32 = 4;
const IS_TFES: u32 = 1 << 30;
// DMA region layout: command list, received FIS, command table, data buffer (64 KiB aligned).
const LIST: usize = 0; const FIS: usize = 0x400; const TABLE: usize = 0x1000; const DATA: usize = 0x10000;

// Why a disk is this driver's (000-DRV-0179).
const STARTED: &str = ", THE DISK THE SYSTEM WAS STARTED FROM";
const NOT_HERE: &str = ", THE FIRST: NO DISK OF THIS CONTROLLER IS THE ONE THE SYSTEM WAS STARTED FROM";
const UNNAMED: &str = ", THE FIRST: THE FIRMWARE NAMED NO PARTITION THE SYSTEM WAS STARTED FROM";

// The system's clock: polled without pause for checks::SPIN_NS, then 1 ms sleeps (x86's tick, 000-KRN-0083).
struct Time;
impl Clock for Time {
    fn now_ns(&self) -> u64 { mind::time::monotonic_ns() }
    fn sleep(&self) { mind::time::sleep(1); }
}
fn wait(deadline_ns: u64, done: impl FnMut() -> bool) -> bool { checks::wait(&Time, deadline_ns, done) }

// The HBA's BOHC for the handoff, and its ports' registers for their signatures.
struct Hba<'a>(&'a Mmio);
impl Clock for Hba<'_> {
    fn now_ns(&self) -> u64 { Time.now_ns() }
    fn sleep(&self) { Time.sleep() }
}
impl Bohc for Hba<'_> {
    fn bohc(&self) -> u32 { self.0.read32(BOHC) }
    fn set_bohc(&self, value: u32) { self.0.write32(BOHC, value) }
}
impl Ports for Hba<'_> {
    fn reg(&self, port: usize, offset: usize) -> u32 { self.0.read32(0x100 + port * 0x80 + offset) }
    fn set(&self, port: usize, offset: usize, value: u32) { self.0.write32(0x100 + port * 0x80 + offset, value) }
}

// `room`: the data area's bytes in the DMA region; `failing`: whether the last command failed, so that a run of
// failures is logged once; `cache`: what a flush does, from IDENTIFY.
// `why`: this disk and not another; `refused`: the drive refused its flush command (ABRT), until the driver restarts
// (block.wit 2.2, for 307-STO-0055).
struct Ahci { hba: Mmio, dma: Dma, port: usize, sectors: u64, room: usize, failing: bool, cache: Flush, said: Said, refused: bool, why: &'static str, model: [u8; 40] }

// How a command failed: the drive ended it with an error (its TFD: error and status), or it did not end by its deadline.
enum Failed { Error(u32), Late }

impl Ahci {
    fn reg(&self, offset: usize) -> u32 { self.hba.read32(0x100 + self.port * 0x80 + offset) }
    fn set(&self, offset: usize, value: u32) { self.hba.write32(0x100 + self.port * 0x80 + offset, value) }

    // The disk the system was started from if it is on one of this controller's ports, else the first one with a disk.
    fn probe(boot: &BootVolume) -> Option<Self> {
        let (hba, dma) = (Mmio::map(SLOT_DEV0).ok()?, Dma::map(SLOT_MEM).ok()?);
        if dma.len() < DATA + 512 { mind::println!("[AHCI] THE DMA REGION ({} BYTES) HOLDS NO DATA AREA", dma.len()); return None; }
        hba.write32(GHC, hba.read32(GHC) | 1 << 31); // AHCI mode
        // Taken from the firmware where it offers the handoff (CAP2.BOH); one still busy after 2 s is taken too, as before
        // the handoff was checked, so that a slow firmware does not cost the boot disk (the i5 PC boots from SATA).
        if hba.read32(CAP2) & 1 != 0 {
            match checks::handoff(&Hba(&hba)) {
                Handoff::Taken(ms) => mind::println!("[AHCI] TAKEN FROM THE FIRMWARE IN {} MS", ms),
                Handoff::Silent(ms) => mind::println!("[AHCI] THE FIRMWARE DID NOT LET GO IN {} MS AND IS NOT BUSY: TAKEN, AS AHCI 10.6.3 ALLOWS", ms),
                Handoff::Kept(ms) => mind::println!("[AHCI] THE FIRMWARE STILL SAYS IT IS BUSY AFTER {} MS: TAKEN ANYWAY", ms),
            }
        }
        let room = dma.len() - DATA;
        let ports = hba.read32(PI);
        let mut device = Self { hba, dma, port: 0, sectors: 0, room, failing: false, cache: Flush::Send(cache::FLUSH_CACHE_EXT), said: Said::new(), refused: false, why: UNNAMED, model: [0; 40] };
        let named = matches!(boot.kind, VOLUME_MBR | VOLUME_GPT);
        let (mut left, mut first) = (ports, None);
        while let Some(port) = device.next_disk(left) {
            left &= !(1 << port);
            if device.identify().is_some() {
                if !named { return Some(device); }
                if device.booted(boot) { device.why = STARTED; return Some(device); }
                mind::println!("[AHCI] PORT {}: {} SECTORS, NOT THE DISK THE SYSTEM WAS STARTED FROM", port, device.sectors);
                first.get_or_insert(port);
            }
            // Stopped before the next is set up: the ports share one command list and FIS area.
            checks::stop(&Hba(&device.hba), port);
        }
        // Started from another controller's disk, or one this driver does not see: the first, as with one disk.
        device.next_disk(1 << first?)?;
        device.identify()?;
        device.why = NOT_HERE;
        Some(device)
    }

    // The first port of `ports` with a disk, made this driver's. Each port with a device gets the command list and FIS area
    // and FIS receive before its SIG is read: OVMF hands its ports over started, AAVMF and a firmware that boots from
    // elsewhere may leave them untouched (307-DRV-0068).
    fn next_disk(&mut self, ports: u32) -> Option<usize> {
        self.dma.zero(0, DATA);
        let (list, fis) = (self.dma.physical(LIST), self.dma.physical(FIS));
        self.port = checks::disk_port(&Hba(&self.hba), ports, list, fis, |p, answer| match answer {
            Answer::Signature(sig, true) => mind::println!("[AHCI] PORT {}: SIGNATURE {:08X} AFTER A COMRESET", p, sig),
            Answer::Silent { ssts, tfd, sig } => mind::println!("[AHCI] PORT {}: NO SIGNATURE, EVEN AFTER A COMRESET (SSTS {:X}, TFD {:X}, SIG {:08X}): SKIPPED", p, ssts, tfd, sig),
            Answer::Stuck => mind::println!("[AHCI] PORT {}: IT DID NOT STOP: SKIPPED", p),
            Answer::Signature(_, false) => {}
        })?;
        Some(self.port)
    }

    // The port started and its drive asked for its size and cache.
    fn identify(&mut self) -> Option<()> {
        self.failing = false; // another drive's
        self.start()?;
        let mut identify = [0u8; 512];
        self.command(0xEC, 0, 0, &mut identify, COMMAND_NS)?;
        let word = |i: usize| u16::from_le_bytes([identify[i * 2], identify[i * 2 + 1]]) as u64;
        let lba48 = word(100) | word(101) << 16 | word(102) << 32 | word(103) << 48;
        self.sectors = if lba48 != 0 { lba48 } else { word(60) | word(61) << 16 };
        self.cache = cache::flush(|i| word(i) as u16);
        self.model = model::model(|i| word(i) as u16);
        (self.sectors != 0).then_some(())
    }

    // Whether this disk holds the partition the loader read the system from (000-DRV-0179).
    fn booted(&mut self, boot: &BootVolume) -> bool {
        let table = partition::read_table(self.sectors, &mut |lba, out| self.command(0x25, lba, 1, out, COMMAND_NS).is_some());
        partition::boot_disk(&table, boot.start, boot.sectors, &boot.signature)
    }

    fn start(&mut self) -> Option<()> {
        self.set(CMD, self.reg(CMD) & !CMD_ST);
        if !wait(STOP_NS, || self.reg(CMD) & CMD_CR == 0) { return None; }
        self.set(CMD, self.reg(CMD) & !CMD_FRE);
        if !wait(STOP_NS, || self.reg(CMD) & CMD_FR == 0) { return None; }
        self.dma.zero(0, DATA);
        self.set(CLB, self.dma.physical(LIST) as u32); self.set(CLB + 4, (self.dma.physical(LIST) >> 32) as u32);
        self.set(FB, self.dma.physical(FIS) as u32); self.set(FB + 4, (self.dma.physical(FIS) >> 32) as u32);
        self.set(SERR, u32::MAX); self.set(IS, u32::MAX);
        self.set(CMD, self.reg(CMD) | CMD_FRE | CMD_SUD | CMD_POD);
        self.set(CMD, self.reg(CMD) | CMD_ST);
        wait(READY_NS, || self.reg(TFD) & 0x88 == 0).then_some(())
    }

    // One command in slot 0: H2D FIS and, with data, one PRDT entry for `bytes` of the data area (checked by the
    // caller against `room`); `write` sends them.
    fn issue(&mut self, command: u8, lba: u64, count: usize, bytes: usize, write: bool, deadline_ns: u64) -> Result<(), Failed> {
        let table = self.dma.physical(TABLE); let data = self.dma.physical(DATA);
        self.dma.zero(TABLE, 0x100);
        let fis = self.dma.bytes(TABLE, 20);
        fis[0] = 0x27; fis[1] = 0x80; fis[2] = command; fis[7] = 0x40;
        for i in 0..3 { fis[4 + i] = (lba >> (8 * i)) as u8; fis[8 + i] = (lba >> (24 + 8 * i)) as u8; }
        fis[12] = count as u8; fis[13] = (count >> 8) as u8;
        let entries = if bytes > 0 { self.dma.write64(TABLE + 0x80, data); self.dma.write32(TABLE + 0x8C, bytes as u32 - 1); 1 } else { 0 };
        // Header: FIS length 5 dwords, W (bit 6) for host-to-device data, PRDT entries.
        self.dma.write32(LIST, 5 | if write { 1 << 6 } else { 0 } | entries << 16); self.dma.write32(LIST + 4, 0); self.dma.write64(LIST + 8, table);
        self.set(IS, u32::MAX);
        self.set(CI, 1);
        let finished = wait(deadline_ns, || self.reg(CI) & 1 == 0 || self.reg(IS) & IS_TFES != 0);
        let ok = finished && self.reg(IS) & IS_TFES == 0 && self.reg(TFD) & 1 == 0;
        if ok { if core::mem::take(&mut self.failing) { mind::println!("[AHCI] PORT {}: THE DRIVE ANSWERS AGAIN", self.port); } return Ok(()); }
        let failed = if finished { Failed::Error(self.reg(TFD) & 0xFFFF) } else { Failed::Late };
        // The slot stays issued, or the port halted on the error: it is stopped and started again (AHCI 6.2.2).
        if !core::mem::replace(&mut self.failing, true) {
            mind::println!("[AHCI] PORT {}: COMMAND {:02X} AT {} {} (TFD {:02X}); THE PORT IS RESTARTED", self.port, command, lba,
                           if finished { "ENDED WITH AN ERROR" } else { "DID NOT END BY ITS DEADLINE" }, self.reg(TFD) & 0xFF);
        }
        if self.start().is_none() { mind::println!("[AHCI] PORT {}: IT DID NOT START AGAIN", self.port); }
        Err(failed)
    }

    // A command that reads `out.len()` bytes (checked by the caller against `room`) into `out`.
    fn command(&mut self, command: u8, lba: u64, count: usize, out: &mut [u8], deadline_ns: u64) -> Option<()> {
        let bytes = out.len();
        self.issue(command, lba, count, bytes, false, deadline_ns).ok()?;
        out.copy_from_slice(self.dma.bytes(DATA, bytes));
        Some(())
    }

    // A request of `count` sectors at `lba`, checked here: one command, the drive, the buffer and the data area.
    fn checked(&self, what: &str, lba: u64, count: usize, buffer: usize) -> Option<usize> {
        let inside = lba.checked_add(count as u64).is_some_and(|end| end <= self.sectors);
        let bytes = checks::data_bytes(count, buffer, self.room).filter(|_| inside);
        if bytes.is_none() { mind::println!("[AHCI] {} OF {} SECTORS AT {} REFUSED: OUTSIDE ONE COMMAND, THE DRIVE, THE BUFFER OR THE DMA REGION", what, count, lba); }
        bytes
    }
}

impl Driver for Ahci {
    fn sectors(&self) -> u64 { self.sectors }
    fn read(&mut self, lba: u64, count: usize, out: &mut [u8]) -> Outcome { // READ DMA EXT
        let bytes = self.checked("READ", lba, count, out.len()).ok_or(DriverError::Range)?;
        self.command(0x25, lba, count, &mut out[..bytes], COMMAND_NS).ok_or(DriverError::Io)
    }
    fn write(&mut self, lba: u64, count: usize, data: &[u8]) -> Outcome { // WRITE DMA EXT
        let bytes = self.checked("WRITE", lba, count, data.len()).ok_or(DriverError::Range)?;
        self.dma.bytes(DATA, bytes).copy_from_slice(&data[..bytes]);
        self.issue(0x35, lba, count, bytes, true, COMMAND_NS).map_err(|_| DriverError::Io)
    }
    fn flush(&mut self) -> Outcome {
        let command = match self.cache {
            Flush::Send(command) => command,
            none => {
                if self.said.first(Said::NO_CACHE) { mind::println!("[AHCI] PORT {}: FLUSH: NO WRITE CACHE TO EMPTY ({}): ANSWERED DONE, NO COMMAND SENT", self.port, cache::why(none)); }
                return Ok(());
            }
        };
        let (port, name) = (self.port, cache::name(command));
        match self.issue(command, 0, 0, 0, false, FLUSH_NS) {
            Ok(()) => { if self.said.first(Said::DONE) { mind::println!("[AHCI] PORT {}: FLUSH: {} SENT, THE DRIVE SAID DONE", port, name); } Ok(()) }
            Err(Failed::Error(tfd)) => {
                // ABRT alone in the error register: the drive does not take the command, so no flush will empty its cache.
                if cache::refused((tfd >> 8) as u8) { self.refused = true; }
                if self.said.first(Said::REFUSED) { mind::println!("[AHCI] PORT {}: FLUSH: {} REFUSED BY THE DRIVE (ERROR {:02X}, STATUS {:02X}): ANSWERED AS FAILED, NEVER AS DONE", port, name, tfd >> 8, tfd & 0xFF); }
                Err(DriverError::Io)
            }
            Err(Failed::Late) => {
                if self.said.first(Said::UNANSWERED) { mind::println!("[AHCI] PORT {}: FLUSH: {} NOT ANSWERED IN {} S: ANSWERED AS FAILED, NEVER AS DONE", port, name, FLUSH_NS / 1_000_000_000); }
                Err(DriverError::Io)
            }
        }
    }
    fn flushing(&self) -> mind::idl::block::Flushing {
        match self.cache { Flush::Send(_) if self.refused => mind::idl::block::Flushing::Refused, Flush::Send(_) => mind::idl::block::Flushing::Cache, _ => mind::idl::block::Flushing::None }
    }
    fn read_only(&self) -> bool { false }
    fn model(&self) -> &[u8] { &self.model }
}

mind::entry!(main);
fn main(info: &'static BootInfo) {
    let mut disk = Ahci::probe(&info.boot_volume);
    match &disk {
        Some(d) => mind::println!("[AHCI] PORT {}: {} SECTORS{}", d.port, d.sectors, d.why),
        None => mind::println!("[AHCI] NO SATA DISK"),
    }
    block::serve(BLOCK_KIND_AHCI, disk.as_mut().map(|d| d as &mut dyn Driver));
}
