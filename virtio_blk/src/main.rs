#![no_std]
#![no_main]
// Ring 3 VirtIO block driver (issue 202): the modern interface over one BAR, one request virtqueue in its own DMA
// region, requests polled to completion one at a time like ahci's, against the clock (wait.rs). Reads, writes (for clients with the write badge,
// mind::block_protocol) and flushes; a read-only device (VIRTIO_BLK_F_RO) refuses writes. A device that offers no
// VIRTIO_BLK_F_FLUSH writes through (virtio 1.1, 5.2.6.2): its flush is answered done with no request; one that fails or
// does not answer a flush is answered failed, each said once (307-DRV-0055). Holds its BAR and DMA only.
use core::sync::atomic::{fence, Ordering};
use mind::abi::{BootInfo, BLOCK_KIND_VIRTIO, BLOCK_MAX_SECTORS, CAP_KIND_MMIO, SLOT_DEV0, SLOT_MEM};
use mind::block::{self, Driver, DriverError, Outcome};
use mind::dev::{cap_info, Dma, Mmio};
use mind::virtio::{Layout, Modern, NO_VECTOR};

mod wait;

const F_RO: u64 = 1 << 5; const F_FLUSH: u64 = 1 << 9;
const T_IN: u32 = 0; const T_OUT: u32 = 1; const T_FLUSH: u32 = 4;
const S_OK: u8 = 0; const S_UNSUPP: u8 = 2;
const DESC_NEXT: u16 = 1; const DESC_WRITE: u16 = 2;
const QUEUE: u16 = 16; // entries; one request uses three
// DMA region layout: descriptors, available ring, used ring (4 KiB aligned), request header and status, data buffer.
const AVAIL: usize = 16 * QUEUE as usize; const USED: usize = 0x1000; const HEADER: usize = 0x2000; const STATUS: usize = 0x2010;
const DATA: usize = 0x10000;

// `said`: the flush lines already said.
// `refused`: the device answered VIRTIO_BLK_S_UNSUPP to a flush, until the driver restarts (block.wit 2.2, 307-STO-0055).
// `lost`: it left a request unanswered and did not start again; nothing more is asked of it until the service does (000-DRV-0174).
struct VirtioBlk { modern: Modern, dma: Dma, size: u16, notify: usize, last_used: u16, sectors: u64, features: u64, said: u8, refused: bool, lost: bool }

// The kinds of flush line, each said once (307-DRV-0055).
const DONE: u8 = 1; const NO_CACHE: u8 = 2; const REFUSED: u8 = 4; const UNANSWERED: u8 = 8;
fn first(said: &mut u8, kind: u8) -> bool { let first = *said & kind == 0; *said |= kind; first }

// Waits for a request's end: polled for wait::SPIN_NS, then with sleeps, until wait::DEADLINE_NS.
fn wait(done: impl FnMut() -> bool) -> bool { wait::wait(mind::time::monotonic_ns, || { mind::time::sleep(1); }, done) }

impl VirtioBlk {
    fn probe() -> Option<Self> {
        if cap_info(SLOT_DEV0).0 != CAP_KIND_MMIO { return None; }
        let layout = Layout::read(SLOT_DEV0)?;
        layout.single_bar()?;
        let modern = Modern { bar: Mmio::map(SLOT_DEV0).ok()?, layout };
        let mut dma = Dma::map(SLOT_MEM).ok()?;
        if dma.len() < DATA + BLOCK_MAX_SECTORS * 512 { return None; }
        let (features, size, notify) = Self::start(&modern, &mut dma)?;
        let sectors = modern.bar.read64(modern.layout.device.offset as usize); // capacity, in 512-byte sectors
        Some(Self { modern, dma, size, notify, last_used: 0, sectors, features, said: 0, refused: false, lost: false })
    }

    // The device reset, which ends every request it holds, and started with its queue empty: the features, the queue's size
    // and where it is notified.
    fn start(modern: &Modern, dma: &mut Dma) -> Option<(u64, u16, usize)> {
        let features = modern.negotiate(F_RO | F_FLUSH)?;
        dma.zero(0, DATA);
        let (size, notify) = modern.queue(0, QUEUE, dma.physical(0), dma.physical(AVAIL), dma.physical(USED), NO_VECTOR)?;
        if size < 3 { return None; }
        modern.ready();
        Some((features, size, notify))
    }

    // After a request with no answer: until the device is reset it may still answer it, and move its data, in the next one's
    // time (000-DRV-0174). The request itself is answered failed, not sent again.
    fn start_again(&mut self, kind: u32, sector: u64) {
        match Self::start(&self.modern, &mut self.dma) {
            Some((features, size, notify)) => {
                (self.features, self.size, self.notify, self.last_used) = (features, size, notify, 0);
                mind::println!("[VIRTIO_BLK] REQUEST {} AT {} NOT ANSWERED BY ITS DEADLINE: ANSWERED FAILED, THE DEVICE RESET AND STARTED AGAIN", kind, sector);
            }
            None => {
                self.lost = true;
                mind::println!("[VIRTIO_BLK] REQUEST {} AT {} NOT ANSWERED BY ITS DEADLINE, AND THE DEVICE DID NOT START AGAIN: EVERY REQUEST IS ANSWERED FAILED UNTIL THIS SERVICE STARTS AGAIN", kind, sector);
            }
        }
    }

    fn descriptor(&mut self, index: usize, address: u64, length: u32, flags: u16, next: u16) {
        let at = 16 * index;
        self.dma.write64(at, address); self.dma.write32(at + 8, length);
        self.dma.bytes(at + 12, 4).copy_from_slice(&[flags as u8, (flags >> 8) as u8, next as u8, (next >> 8) as u8]);
    }

    // One request: header, `bytes` of the data buffer (device-written for reads), status; the status the device wrote,
    // None when it did not end in time.
    fn request(&mut self, kind: u32, sector: u64, bytes: usize) -> Option<u8> {
        if self.lost { return None; }
        self.dma.write32(HEADER, kind); self.dma.write32(HEADER + 4, 0); self.dma.write64(HEADER + 8, sector);
        self.dma.bytes(STATUS, 1)[0] = 0xFF;
        let (header, data, status) = (self.dma.physical(HEADER), self.dma.physical(DATA), self.dma.physical(STATUS));
        self.descriptor(0, header, 16, DESC_NEXT, 1);
        let last = if bytes > 0 { self.descriptor(1, data, bytes as u32, DESC_NEXT | if kind == T_IN { DESC_WRITE } else { 0 }, 2); 2 } else { 1 };
        self.descriptor(last, status, 1, DESC_WRITE, 0);
        let index = u16::from_le_bytes(self.dma.bytes(AVAIL + 2, 2).try_into().unwrap());
        let slot = AVAIL + 4 + 2 * (index % self.size) as usize;
        self.dma.bytes(slot, 2).copy_from_slice(&0u16.to_le_bytes());
        fence(Ordering::SeqCst); // the chain and ring entry are visible before the index moves
        self.dma.bytes(AVAIL + 2, 2).copy_from_slice(&index.wrapping_add(1).to_le_bytes());
        fence(Ordering::SeqCst);
        self.modern.notify(self.notify, 0);
        let expected = self.last_used.wrapping_add(1);
        let dma = &mut self.dma;
        let done = wait(|| { fence(Ordering::SeqCst); u16::from_le_bytes(dma.bytes(USED + 2, 2).try_into().unwrap()) == expected });
        if !done { self.start_again(kind, sector); return None; }
        self.last_used = expected;
        fence(Ordering::SeqCst);
        Some(self.dma.bytes(STATUS, 1)[0])
    }
}

impl Driver for VirtioBlk {
    fn sectors(&self) -> u64 { self.sectors }
    fn read(&mut self, lba: u64, count: usize, out: &mut [u8]) -> Outcome {
        let bytes = count * 512;
        if self.request(T_IN, lba, bytes) != Some(S_OK) { return Err(DriverError::Io); }
        out[..bytes].copy_from_slice(self.dma.bytes(DATA, bytes));
        Ok(())
    }
    fn write(&mut self, lba: u64, count: usize, data: &[u8]) -> Outcome {
        let bytes = count * 512;
        self.dma.bytes(DATA, bytes).copy_from_slice(&data[..bytes]);
        if self.request(T_OUT, lba, bytes) == Some(S_OK) { Ok(()) } else { Err(DriverError::Io) }
    }
    fn flush(&mut self) -> Outcome {
        if self.features & F_FLUSH == 0 {
            if first(&mut self.said, NO_CACHE) { mind::println!("[VIRTIO_BLK] FLUSH: NO WRITE CACHE TO EMPTY (NO VIRTIO_BLK_F_FLUSH OFFERED: IT WRITES THROUGH): ANSWERED DONE, NO REQUEST SENT"); }
            return Ok(());
        }
        // The test build (refuse-flush-test) answers as a device that does not take the request, sending none.
        let status = if cfg!(feature = "refuse-flush-test") { Some(S_UNSUPP) } else { self.request(T_FLUSH, 0, 0) };
        if status == Some(S_UNSUPP) { self.refused = true; }
        match status {
            Some(S_OK) => { if first(&mut self.said, DONE) { mind::println!("[VIRTIO_BLK] FLUSH: VIRTIO_BLK_T_FLUSH SENT, THE DEVICE SAID DONE"); } Ok(()) }
            Some(status) => {
                if first(&mut self.said, REFUSED) { mind::println!("[VIRTIO_BLK] FLUSH: VIRTIO_BLK_T_FLUSH REFUSED BY THE DEVICE (STATUS {}): ANSWERED AS FAILED, NEVER AS DONE", status); }
                Err(DriverError::Io)
            }
            None => { if first(&mut self.said, UNANSWERED) { mind::println!("[VIRTIO_BLK] FLUSH: VIRTIO_BLK_T_FLUSH NOT ANSWERED BY ITS DEADLINE: ANSWERED AS FAILED, NEVER AS DONE"); } Err(DriverError::Io) }
        }
    }
    fn flushing(&self) -> mind::idl::block::Flushing {
        if self.features & F_FLUSH == 0 { mind::idl::block::Flushing::None } else if self.refused { mind::idl::block::Flushing::Refused } else { mind::idl::block::Flushing::Cache }
    }
    fn read_only(&self) -> bool { self.features & F_RO != 0 }
}

mind::entry!(main);
fn main(_info: &'static BootInfo) {
    let mut disk = VirtioBlk::probe();
    match &disk {
        Some(d) => mind::println!("[VIRTIO_BLK] {} SECTORS, QUEUE {}{}", d.sectors, d.size, if d.read_only() { ", READ ONLY" } else { "" }),
        None => mind::println!("[VIRTIO_BLK] NO DEVICE"),
    }
    block::serve(BLOCK_KIND_VIRTIO, disk.as_mut().map(|d| d as &mut dyn Driver));
}
