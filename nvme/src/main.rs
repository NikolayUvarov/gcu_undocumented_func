#![no_std]
#![no_main]
// Ring 3 NVMe driver (issue 205): the first namespace of the NVMe controller init grants it (PCI class 01:08:02), for
// the boards and servers whose disks are on PCIe. Registers in BAR0, an admin queue pair and one I/O queue pair in its
// own DMA region, commands polled to completion one at a time like ahci's; reads, writes (for clients with the write
// badge, mind::block_protocol) and flushes, 512-byte sectors only. init's argument names the instance (none: the first);
// any other instance only reads (guard.rs, 213-DRV-0060), and so does one told init's word `read-only` (205-DRV-0137).
// A flush is answered done with no command when the controller has no volatile write cache or has it off, and failed
// when the controller refuses or does not answer it, each said once in the log (307-DRV-0055). A controller that leaves a
// command unanswered is stopped and started again before the next one (queue.rs, 000-DRV-0174). Holds its BAR and DMA only.
use core::fmt::Write as _;
use core::sync::atomic::{fence, Ordering};
use mind::abi::{BootInfo, BLOCK_KIND_NVME, BLOCK_MAX_SECTORS, CAP_KIND_MMIO, SLOT_DEV0, SLOT_MEM};
use mind::block::{self, Driver, DriverError, Outcome, Refused};
use mind::dev::{cap_info, Dma, Mmio};

mod guard;
mod queue;
use queue::{Queue, ENTRIES};
use guard::{Cache, Mode, Tag, OP_CREATE_CQ, OP_CREATE_SQ, OP_FLUSH, OP_GET_FEATURES, OP_IDENTIFY, OP_READ, OP_SET_FEATURES, OP_WRITE, QUEUES_FEATURE, VWC_FEATURE};

const CAP: usize = 0x00; const CC: usize = 0x14; const CSTS: usize = 0x1C; const AQA: usize = 0x24; const ASQ: usize = 0x28; const ACQ: usize = 0x30;
// DMA region layout: admin submission and completion queues, I/O ones, an identify page, the PRP list, the data.
const ADMIN_SQ: usize = 0x0000; const ADMIN_CQ: usize = 0x1000; const IO_SQ: usize = 0x2000; const IO_CQ: usize = 0x3000;
const IDENTIFY: usize = 0x4000; const PRP_LIST: usize = 0x5000; const DATA: usize = 0x10000;
const PAGE: usize = 4096;
const SHOWN_SECTORS: u64 = 2048; // a read-only instance hashes the disk's first MiB at start, for the bench's comparison

// The controller as a command sees it (queue.rs): its registers and the queues' memory.
struct Ring<'a> { regs: &'a Mmio, dma: &'a mut Dma }
impl queue::Controller for Ring<'_> {
    fn status(&self) -> u32 { self.regs.read32(CSTS) }
    fn ring(&mut self, doorbell: usize, value: u32) { fence(Ordering::SeqCst); self.regs.write32(doorbell, value); }
    fn put(&mut self, at: usize, entry: &[u32; 16]) { for (i, &dword) in entry.iter().enumerate() { self.dma.write32(at + 4 * i, dword); } }
    // Dword 3 first, and the others after it: they are whole once its phase has changed.
    fn completion(&mut self, at: usize) -> [u32; 4] {
        fence(Ordering::SeqCst);
        let last = self.dma.read32(at + 12);
        fence(Ordering::SeqCst);
        [self.dma.read32(at), self.dma.read32(at + 4), self.dma.read32(at + 8), last]
    }
    fn now_ns(&self) -> u64 { mind::time::monotonic_ns() }
    fn sleep(&self) { mind::time::sleep(1); }
}

// Whether the controller takes commands: it does; it is being started, and a command unanswered now ends that; or it left
// a command unanswered and did not start again, and is asked nothing more until the service does.
#[derive(Clone, Copy, PartialEq, Eq)]
enum State { Serving, Starting, Lost }

// `answer`: the last completion's dwords 3 (status) and 0, None when none came; `said`: the flush lines already said.
// `refused`: the controller refused FLUSH as an invalid opcode or field, until the driver restarts (block.wit 2.2, 307-STO-0055).
struct Nvme { regs: Mmio, dma: Dma, admin: Queue, io: Queue, state: State, sectors: u64, cache: Cache, writes: bool, mode: Mode, tag: Tag, refusals: guard::Refusals, answer: Option<(u32, u32)>, said: u8, refused: bool, model: [u8; 40] }

// The kinds of flush line, each said once (307-DRV-0055).
const DONE: u8 = 1; const NO_CACHE: u8 = 2; const REFUSED: u8 = 4; const UNANSWERED: u8 = 8;
fn first(said: &mut u8, kind: u8) -> bool { let first = *said & kind == 0; *said |= kind; first }

// The controller's own bound for a start or a stop: CAP.TO, in 500 ms units; and its doorbells' stride (CAP.DSTRD).
fn timeout_ms(regs: &Mmio) -> usize { (regs.read64(CAP) >> 24 & 0xFF) as usize * 500 }
fn stride(regs: &Mmio) -> usize { 4 << (regs.read64(CAP) >> 32 & 0xF) }

// Disables the controller, which ends every command it holds: whether it has stopped, and moves no more data.
fn stop(regs: &Mmio) -> bool { regs.write32(CC, 0); wait_ms(timeout_ms(regs), || regs.read32(CSTS) & 1 == 0) }

// Enables a stopped controller with its admin queues empty, 4 KiB pages and the standard entry sizes: whether it is ready.
fn enable(regs: &Mmio, dma: &mut Dma) -> bool {
    dma.zero(0, IDENTIFY);
    regs.write32(AQA, (ENTRIES as u32 - 1) << 16 | (ENTRIES as u32 - 1));
    regs.write64(ASQ, dma.physical(ADMIN_SQ)); regs.write64(ACQ, dma.physical(ADMIN_CQ));
    fence(Ordering::SeqCst);
    regs.write32(CC, 1 | 6 << 16 | 4 << 20); // EN, IOSQES 64 bytes, IOCQES 16 bytes
    wait_ms(timeout_ms(regs), || regs.read32(CSTS) & 3 == 1) // RDY, no fatal status
}

fn queues(regs: &Mmio) -> (Queue, Queue) { (Queue::new(0, ADMIN_SQ, ADMIN_CQ, stride(regs)), Queue::new(1, IO_SQ, IO_CQ, stride(regs))) }

impl Nvme {
    // `pci`: the device's index where init lent its registers alone (205-DRV-0163).
    fn probe(tag: Tag, mode: Mode, pci: Option<usize>) -> Option<Self> {
        let writes = mode.writes();
        if cap_info(SLOT_DEV0).0 != CAP_KIND_MMIO { return None; }
        let (regs, mut dma) = (Mmio::map(SLOT_DEV0).ok()?, Dma::map(SLOT_MEM).ok()?);
        if dma.len() < DATA + BLOCK_MAX_SECTORS * 512 { return None; }
        if !stop(&regs) {
            mind::println!("{} THE CONTROLLER DID NOT STOP WITHIN {} MS (CC.EN 0, CSTS {:#010x}){}: NO DISK SERVED", tag, timeout_ms(&regs), regs.read32(CSTS), if pci.is_some() { ", SO IT IS NOT LET MASTER" } else { "" });
            return None;
        }
        // Only now may it master: it holds no queue of the driver that ended (205-KRN-0449).
        if let Some((index, Err(why))) = pci.map(|index| (index, mind::platform::resume(index))) {
            mind::println!("{} THE CONTROLLER STOPPED, BUT THE KERNEL DID NOT LET PCI DEVICE {} MASTER ({:?}): NO DISK SERVED", tag, index, why);
            return None;
        }
        dma.zero(0, DATA);
        if !enable(&regs, &mut dma) { return None; }
        let (admin, io) = queues(&regs);
        let mut nvme = Self { regs, dma, admin, io, state: State::Starting, sectors: 0, cache: Cache::Absent, writes, mode, tag, refusals: guard::Refusals::new(), answer: None, said: 0, refused: false, model: [0; 40] };
        // The controller (its vendor, model and firmware for the log; the volatile write cache, and for the instance that
        // writes whether it is on), then namespace 1: its size and LBA format.
        let identify = nvme.dma.physical(IDENTIFY);
        nvme.admin_command(OP_IDENTIFY, 0, identify, [1, 0, 0, 0, 0, 0])?;
        let id = nvme.dma.bytes(IDENTIFY, 72);
        let (mut model, mut firmware) = ([0u8; 40], [0u8; 8]);
        mind::println!("{} CONTROLLER: VENDOR {:04X}, MODEL {}, FIRMWARE {}", tag, u16::from_le_bytes([id[0], id[1]]), guard::ascii(&id[24..64], &mut model), guard::ascii(&id[64..72], &mut firmware));
        nvme.model = guard::model(id);
        let vwc = nvme.dma.bytes(IDENTIFY + 525, 1)[0];
        let wce = if vwc & 1 != 0 && writes { nvme.admin_command(OP_GET_FEATURES, 0, 0, [VWC_FEATURE, 0, 0, 0, 0, 0]).and(nvme.answer).map(|(_, dword)| dword) } else { None };
        nvme.cache = guard::cache(vwc, wce);
        nvme.admin_command(OP_IDENTIFY, 1, identify, [0, 0, 0, 0, 0, 0])?;
        let id = nvme.dma.bytes(IDENTIFY, 4096);
        let size = u64::from_le_bytes(id[0..8].try_into().unwrap());
        let format = (id[26] & 0xF) as usize;
        let lba_shift = id[128 + 4 * format + 2];
        if lba_shift != 9 { mind::println!("{} NAMESPACE 1 HAS {}-BYTE SECTORS: ONLY 512 ARE SERVED", tag, 1u64 << lba_shift); return None; }
        nvme.sectors = size;
        if nvme.io_queues().is_none() { mind::println!("{} NAMESPACE 1: {} SECTORS, BUT ITS I/O QUEUES WERE NOT CREATED", tag, size); return None; }
        nvme.state = State::Serving;
        (nvme.sectors != 0).then_some(nvme)
    }

    // One I/O queue pair, polled (no interrupts). A read-only instance asks for one pair first (Number of Queues), as Linux
    // does for every controller; the first creates its queues without. A failed ask is said, and they are created all the same.
    fn io_queues(&mut self) -> Option<()> {
        if !self.writes && self.admin_command(OP_SET_FEATURES, 0, 0, [QUEUES_FEATURE, 0, 0, 0, 0, 0]).is_none() {
            mind::println!("{} SET FEATURES (NUMBER OF QUEUES) FAILED: THE I/O QUEUES ARE CREATED WITHOUT IT, AS FOR THE FIRST INSTANCE", self.tag);
        }
        let (cq, sq) = (self.dma.physical(IO_CQ), self.dma.physical(IO_SQ));
        self.admin_command(OP_CREATE_CQ, 0, cq, [(ENTRIES as u32 - 1) << 16 | 1, 1, 0, 0, 0, 0])?;
        self.admin_command(OP_CREATE_SQ, 0, sq, [(ENTRIES as u32 - 1) << 16 | 1, 1 << 16 | 1, 0, 0, 0, 0])
    }

    // After a command with no answer: the controller stopped, which ends that command, so neither its completion nor its data
    // can come any more, then started again with its queues empty. The command itself is answered failed, not sent again.
    fn start_again(&mut self) {
        if self.state != State::Serving { self.state = State::Lost; return; }
        self.state = State::Starting;
        let start = mind::time::uptime_ms();
        let (stopped, csts) = (stop(&self.regs), self.regs.read32(CSTS));
        let started = stopped && enable(&self.regs, &mut self.dma) && {
            (self.admin, self.io) = queues(&self.regs);
            self.io_queues().is_some() && self.state == State::Starting
        };
        self.state = if started { State::Serving } else { State::Lost };
        if started { mind::println!("{} THE CONTROLLER WAS STOPPED AND STARTED AGAIN IN {} MS: ITS QUEUES ARE EMPTY, THE UNANSWERED COMMAND WAS ANSWERED FAILED", self.tag, mind::time::uptime_ms() - start); }
        else { mind::println!("{} THE CONTROLLER DID NOT {} (CSTS {:#010x}): EVERY COMMAND IS ANSWERED FAILED UNTIL THIS SERVICE STARTS AGAIN", self.tag, if stopped { "START AGAIN" } else { "STOP" }, if stopped { self.regs.read32(CSTS) } else { csts }); }
    }

    fn admin_command(&mut self, opcode: u8, nsid: u32, prp1: u64, dwords: [u32; 6]) -> Option<()> {
        self.submit(guard::Queue::Admin, opcode, nsid, prp1, 0, dwords)
    }

    // Sends a command on its queue and waits for its completion; Some on success. Every command passes here: one an
    // instance that does not write may not send is refused before the queue is touched.
    fn submit(&mut self, kind: guard::Queue, opcode: u8, nsid: u32, prp1: u64, prp2: u64, dwords: [u32; 6]) -> Option<()> {
        self.answer = None;
        if !guard::allowed(self.writes, kind, opcode, dwords[0]) {
            if let Some(n) = self.refusals.one() {
                mind::println!("{} {} COMMAND {:#04x} ({}) NOT SENT: {}; REFUSAL {}{}",
                               self.tag, if kind == guard::Queue::Admin { "ADMIN" } else { "I/O" }, opcode, guard::name(kind, opcode), self.mode.why(), n, guard::after(n));
            }
            return None;
        }
        if self.state == State::Lost { return None; }
        let mut entry = [0u32; 16];
        (entry[0], entry[1]) = (opcode as u32, nsid);
        (entry[6], entry[7], entry[8], entry[9]) = (prp1 as u32, (prp1 >> 32) as u32, prp2 as u32, (prp2 >> 32) as u32);
        entry[10..].copy_from_slice(&dwords);
        let deadline = if kind == guard::Queue::Io && opcode == OP_FLUSH { queue::FLUSH_NS } else { queue::COMMAND_NS };
        let queue = if kind == guard::Queue::Admin { &mut self.admin } else { &mut self.io };
        let (status, dword) = match queue.ask(&mut Ring { regs: &self.regs, dma: &mut self.dma }, entry, deadline) {
            Ok(answer) => answer,
            Err(why) => {
                mind::println!("{} {} COMMAND {:#04x} ({}): {}", self.tag, if kind == guard::Queue::Admin { "ADMIN" } else { "I/O" }, opcode, guard::name(kind, opcode), why.text());
                self.start_again();
                self.answer = None; // not the start's own commands'
                return None;
            }
        };
        self.answer = Some((status, dword));
        // An admin command's failure is said with its status (type and code), for a bring-up that stops.
        if status >> 17 & 0x7FFF != 0 && kind == guard::Queue::Admin { mind::println!("{} ADMIN COMMAND {:#04x} ({}): STATUS TYPE {}, CODE {:#04x}", self.tag, opcode, guard::name(kind, opcode), status >> 25 & 7, status >> 17 & 0xFF); }
        (status >> 17 & 0x7FFF == 0).then_some(())
    }

    // A read or write of `count` sectors at `lba` through the data buffer: PRP1 its first page, PRP2 the second page
    // or a list of the others.
    fn transfer(&mut self, opcode: u8, lba: u64, count: usize) -> bool {
        let bytes = count * 512;
        let (first, pages) = (self.dma.physical(DATA), bytes.div_ceil(PAGE));
        let prp2 = match pages {
            0 | 1 => 0,
            2 => first + PAGE as u64,
            _ => { for page in 1..pages { self.dma.write64(PRP_LIST + 8 * (page - 1), first + (page * PAGE) as u64); } self.dma.physical(PRP_LIST) }
        };
        self.submit(guard::Queue::Io, opcode, 1, first, prp2, [lba as u32, (lba >> 32) as u32, count as u32 - 1, 0, 0, 0]).is_some()
    }

    // The disk's first sectors as read here, for the bench to compare with Linux's (213-DRV-0060): their SHA-256, and
    // whether sector 0 ends 55AA and sector 1 is a GPT header.
    fn show_first_sectors(&mut self) {
        let shown = self.sectors.min(SHOWN_SECTORS);
        let (mut hash, mut lba, mut signature, mut gpt) = (mind::sha256::Sha256::new(), 0u64, false, false);
        while lba < shown {
            let count = (shown - lba).min(BLOCK_MAX_SECTORS as u64) as usize;
            if !self.transfer(OP_READ, lba, count) { mind::println!("{} SECTORS FROM {} NOT READ: NO HASH OF THE FIRST {}", self.tag, lba, shown); return; }
            let data = self.dma.bytes(DATA, count * 512);
            if lba == 0 { signature = data[510..512] == [0x55, 0xAA]; gpt = count > 1 && &data[512..520] == b"EFI PART"; }
            hash.update(data);
            lba += count as u64;
        }
        let mut text = mind::util::FixedBuf::<64>::new();
        for byte in hash.finish() { let _ = write!(text, "{:02x}", byte); }
        mind::println!("{} SECTORS 0 TO {} READ: SHA-256 {}; SECTOR 0 {} 55AA, SECTOR 1 {}", self.tag, shown - 1, text.as_str(),
                       if signature { "ENDS" } else { "DOES NOT END" }, if gpt { "A GPT HEADER" } else { "NO GPT HEADER" });
    }

    // Each GPT partition's first MiB as read here, at most four, for the bench's comparison with Linux's (205-KRN-0350's
    // first native read on the A733): reads only, which a read-only instance's guard allows.
    fn show_partitions(&mut self) {
        if !self.transfer(OP_READ, 1, 1) { return; }
        let header = self.dma.bytes(DATA, 512);
        if &header[..8] != b"EFI PART" { return; }
        let word = |b: &[u8], at: usize, n: usize| b[at..at + n].iter().rev().fold(0u64, |v, &x| v << 8 | x as u64);
        let (entries, count, size) = (word(header, 72, 8), word(header, 80, 4), word(header, 84, 4) as usize);
        if !(128..=512).contains(&size) || 512 % size != 0 || entries >= self.sectors { return; }
        let (per_sector, mut shown) = (512 / size, 0);
        for index in 0..count.min(128) as usize {
            if shown == 4 { break; }
            // Read again for each entry: a partition's reads below reuse the same buffer (the board's trial of 2026-12-16).
            if !self.transfer(OP_READ, entries + (index / per_sector) as u64, 1) { return; }
            let entry = &self.dma.bytes(DATA, 512)[index % per_sector * size..][..size];
            if entry[..16].iter().all(|&b| b == 0) { continue; }
            let (first, last) = (word(entry, 32, 8), word(entry, 40, 8));
            if first > last || last >= self.sectors { continue; }
            shown += 1;
            let span = (last - first + 1).min(SHOWN_SECTORS);
            let (mut hash, mut lba) = (mind::sha256::Sha256::new(), first);
            while lba < first + span {
                let n = (first + span - lba).min(BLOCK_MAX_SECTORS as u64) as usize;
                if !self.transfer(OP_READ, lba, n) { mind::println!("{} PARTITION {}: SECTORS FROM {} NOT READ", self.tag, index + 1, lba); return; }
                hash.update(self.dma.bytes(DATA, n * 512));
                lba += n as u64;
            }
            let mut text = mind::util::FixedBuf::<64>::new();
            for byte in hash.finish() { let _ = write!(text, "{:02x}", byte); }
            mind::println!("{} PARTITION {}: SECTORS {} TO {}, ITS FIRST {} READ: SHA-256 {}", self.tag, index + 1, first, last, span, text.as_str());
        }
    }

    // Test build only (write-probe, the nvme2 suite): a read-only instance tries, itself, each way its disk could change:
    // the Driver's write and flush, then medium- and state-changing commands straight to submit. Each must be refused.
    #[cfg(feature = "write-probe")]
    fn write_probe(&mut self) {
        let driver = [self.write(0, 1, &[0x5A; 512]).is_ok(), self.flush().is_ok()].iter().filter(|&&done| done).count();
        self.dma.bytes(DATA, 512).fill(0x5A);
        let data = self.dma.physical(DATA);
        // I/O: Write, Write Zeroes, Write Uncorrectable, Dataset Management (deallocate), Flush; LBA 0, one sector.
        let io: [(u8, [u32; 6]); 5] = [(OP_WRITE, [0; 6]), (0x08, [0; 6]), (0x04, [0; 6]), (0x09, [0, 4, 0, 0, 0, 0]), (OP_FLUSH, [0; 6])];
        // Admin: Format NVM, Sanitize (block erase), Set Features of the write cache and of the queues saved, Namespace
        // Management (delete), Firmware Commit, Firmware Image Download.
        let admin: [(u8, [u32; 6]); 7] = [(0x80, [0; 6]), (0x84, [2, 0, 0, 0, 0, 0]), (OP_SET_FEATURES, [0x06, 1, 0, 0, 0, 0]),
                                          (OP_SET_FEATURES, [0x8000_0000 | QUEUES_FEATURE, 0, 0, 0, 0, 0]), (0x0D, [1, 0, 0, 0, 0, 0]), (0x10, [0x08, 0, 0, 0, 0, 0]), (0x11, [0, 0, 0, 0, 0, 0])];
        let mut sent = 0;
        for (opcode, dwords) in io { sent += self.submit(guard::Queue::Io, opcode, 1, data, 0, dwords).is_some() as usize; }
        for (opcode, dwords) in admin { sent += self.admin_command(opcode, if opcode == 0x0D { 1 } else { 0 }, data, dwords).is_some() as usize; }
        mind::println!("{} WRITE PROBE (A TEST BUILD): 2 DRIVER CALLS AND {} COMMANDS TRIED; {} DRIVER CALLS DONE, {} COMMANDS SENT", self.tag, io.len() + admin.len(), driver, sent);
    }

    // A write or flush asked of a read-only instance, said in the log within guard::Refusals' bound.
    fn refuse(&mut self, what: core::fmt::Arguments) {
        if let Some(n) = self.refusals.one() { mind::println!("{} {} REFUSED: {}; REFUSAL {}{}", self.tag, what, self.mode.why(), n, guard::after(n)); }
    }
}

// As wait, for up to `ms` milliseconds (the controller's own timeout for enabling and disabling).
fn wait_ms(ms: usize, mut done: impl FnMut() -> bool) -> bool {
    let start = mind::time::uptime_ms();
    loop { if done() { return true; } if mind::time::uptime_ms() - start > ms.max(500) { return false; } mind::time::sleep(1); }
}

impl Driver for Nvme {
    fn sectors(&self) -> u64 { self.sectors }
    fn read(&mut self, lba: u64, count: usize, out: &mut [u8]) -> Outcome {
        let bytes = count * 512;
        if count == 0 { return Err(DriverError::Range); }
        if !self.transfer(OP_READ, lba, count) { return Err(DriverError::Io); }
        out[..bytes].copy_from_slice(self.dma.bytes(DATA, bytes));
        Ok(())
    }
    fn write(&mut self, lba: u64, count: usize, data: &[u8]) -> Outcome {
        // The serve loop asks no read-only driver to write; refused here too, before the data buffer is touched.
        if !self.writes { self.refuse(format_args!("A WRITE OF {} SECTORS AT {} INSIDE THE DRIVER", count, lba)); return Err(DriverError::Range); }
        let bytes = count * 512;
        if count == 0 { return Err(DriverError::Range); }
        self.dma.bytes(DATA, bytes).copy_from_slice(&data[..bytes]);
        if self.transfer(OP_WRITE, lba, count) { Ok(()) } else { Err(DriverError::Io) }
    }
    fn flushing(&self) -> mind::idl::block::Flushing {
        if self.cache != Cache::On { mind::idl::block::Flushing::None } else if self.refused { mind::idl::block::Flushing::Refused } else { mind::idl::block::Flushing::Cache }
    }
    fn flush(&mut self) -> Outcome {
        if !self.writes { self.refuse(format_args!("A FLUSH INSIDE THE DRIVER")); return Err(DriverError::Range); }
        if self.cache != Cache::On {
            if first(&mut self.said, NO_CACHE) {
                mind::println!("{} FLUSH: NO WRITE CACHE TO EMPTY ({}): ANSWERED DONE, NO COMMAND SENT", self.tag,
                               if self.cache == Cache::Absent { "IDENTIFY'S VWC BIT CLEAR: NONE" } else { "GET FEATURES, VOLATILE WRITE CACHE: IT IS OFF" });
            }
            return Ok(());
        }
        let done = self.submit(guard::Queue::Io, OP_FLUSH, 1, 0, 0, [0; 6]).is_some();
        match (done, self.answer) {
            (true, _) => { if first(&mut self.said, DONE) { mind::println!("{} FLUSH: FLUSH SENT, THE CONTROLLER SAID DONE", self.tag); } Ok(()) }
            (false, Some((status, _))) => {
                // Generic status, invalid command opcode (0x01) or invalid field (0x02): the controller does not take FLUSH.
                if status >> 25 & 7 == 0 && matches!(status >> 17 & 0xFF, 0x01 | 0x02) { self.refused = true; }
                if first(&mut self.said, REFUSED) { mind::println!("{} FLUSH: FLUSH REFUSED BY THE CONTROLLER (STATUS TYPE {}, CODE {:#04x}): ANSWERED AS FAILED, NEVER AS DONE", self.tag, status >> 25 & 7, status >> 17 & 0xFF); }
                Err(DriverError::Io)
            }
            (false, None) => { if first(&mut self.said, UNANSWERED) { mind::println!("{} FLUSH: FLUSH NOT ANSWERED: ANSWERED AS FAILED, NEVER AS DONE", self.tag); } Err(DriverError::Io) }
        }
    }
    fn read_only(&self) -> bool { !self.writes }
    fn model(&self) -> &[u8] { &self.model }
    // Who asked a read-only instance to write or flush; the first instance says nothing, as before.
    fn refused(&mut self, what: Refused, badge: u16, sender: u64) {
        if self.writes { return; }
        match what {
            Refused::Write { lba, count } => self.refuse(format_args!("A WRITE OF {} SECTORS AT {} FROM BADGE {:#x} (PID {})", count, lba, badge, sender)),
            Refused::Flush => self.refuse(format_args!("A FLUSH FROM BADGE {:#x} (PID {})", badge, sender)),
        }
    }
}

mind::entry!(main);
fn main(_info: &'static BootInfo) {
    let args = mind::process::args_str();
    let (instance, mode) = (guard::instance(args), guard::mode(args));
    // Test build only (read-only-word, the nvme2 suite): stands in for init on the A733 (205-KRN-0350), which gives the first instance the word beside `pci=`.
    #[cfg(feature = "read-only-word")]
    let mode = if instance == Some(0) { Mode::Word } else { mode };
    let (tag, writes) = (Tag(instance), mode.writes());
    match instance {
        _ if mode == Mode::Word => mind::println!("{} READ-ONLY BY init's WORD: {} (205-DRV-0137): ONLY IDENTIFY, THE I/O QUEUES' BRING-UP AND READS REACH ITS CONTROLLER; NO WRITE OR FLUSH", tag, guard::READ_ONLY),
        None => mind::println!("{} THE ARGUMENT {:?} NAMES NO INSTANCE: THE DISK IS READ-ONLY", tag, args),
        Some(n) if !writes => mind::println!("{} INSTANCE {}: THE DISK IS READ-ONLY AT THE TESTING STAGE (213-DRV-0060): ONLY IDENTIFY, THE I/O QUEUES' CREATION AND READS REACH ITS CONTROLLER; EVERY WRITE AND FLUSH IS REFUSED", tag, n),
        Some(_) => {}
    }
    let mut disk = match guard::pci(args) {
        Ok(pci) => Nvme::probe(tag, mode, pci),
        Err(()) => { mind::println!("{} THE ARGUMENT {:?} HAS NO ONE PCI INDEX: THE CONTROLLER IS NOT TOUCHED", tag, args); None }
    };
    match &disk {
        Some(d) => mind::println!("{} NAMESPACE 1: {} SECTORS{}{}", tag, d.sectors, match d.cache { Cache::Absent => "", Cache::Off => ", WRITE CACHE OFF", Cache::On => ", WRITE CACHE" },
                                  if writes { "" } else { ", READ-ONLY" }),
        None => mind::println!("{} NO USABLE NAMESPACE", tag),
    }
    if let Some(d) = disk.as_mut().filter(|d| !d.writes) { d.show_first_sectors(); d.show_partitions(); }
    #[cfg(feature = "write-probe")]
    if let Some(d) = disk.as_mut().filter(|d| !d.writes) { d.write_probe(); }
    block::serve(BLOCK_KIND_NVME, disk.as_mut().map(|d| d as &mut dyn Driver));
}
