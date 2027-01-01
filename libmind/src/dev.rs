//! Ring 3 drivers access devices strictly through capabilities: ports, IRQ lines, input, framebuffer.
use crate::abi::*;
use crate::ipc::Endpoint;
use crate::sys::{call, check, syscall, Result};

/// What a capability slot holds: (CAP_KIND_* kind, base, size).
pub fn cap_info(slot: usize) -> (usize, usize, usize) { let raw = syscall(SYSCALL_CAP_INFO, slot, 0, [0; 4]); (raw.result, raw.arg2, raw.msg[2]) }

/// I/O port range in a capability slot (port numbers are absolute).
#[derive(Clone, Copy)]
pub struct Ports(pub usize);

impl Ports {
    /// Base and port count of the granted range (for PCI devices with a BAR).
    pub fn range(&self) -> Option<(u16, u16)> {
        match cap_info(self.0) { (CAP_KIND_PORTS, base, count) => Some((base as u16, count as u16)), _ => None }
    }
    fn read(&self, port: u16, width: usize) -> usize { syscall(SYSCALL_PORT_IN, self.0, port as usize, [0, width, 0, 0]).result }
    fn write(&self, port: u16, width: usize, value: usize) { syscall(SYSCALL_PORT_OUT, self.0, port as usize, [value, width, 0, 0]); }
    pub fn in8(&self, port: u16) -> u8 { self.read(port, 1) as u8 }
    pub fn in16(&self, port: u16) -> u16 { self.read(port, 2) as u16 }
    pub fn in32(&self, port: u16) -> u32 { self.read(port, 4) as u32 }
    pub fn out8(&self, port: u16, value: u8) { self.write(port, 1, value as usize) }
    pub fn out16(&self, port: u16, value: u16) { self.write(port, 2, value as usize) }
    pub fn out32(&self, port: u16, value: u32) { self.write(port, 4, value as usize) }
    /// Bulk read of 16-bit words (ATA data) directly into a buffer.
    pub fn read_words(&self, port: u16, buffer: &mut [u16]) -> Result<usize> {
        check(syscall(SYSCALL_PORT_IN_BLOCK, self.0, port as usize, [0, 0, buffer.as_mut_ptr() as usize, buffer.len()]).result)
    }
    /// Bulk write of 16-bit words (ATA data) from a buffer.
    pub fn write_words(&self, port: u16, buffer: &[u16]) -> Result<usize> {
        check(syscall(SYSCALL_PORT_OUT_BLOCK, self.0, port as usize, [0, 0, buffer.as_ptr() as usize, buffer.len()]).result)
    }
}

/// Interrupt line in a capability slot. After it fires, the kernel masks it until wait/ack.
#[derive(Clone, Copy)]
pub struct Irq(pub usize);

impl Irq {
    /// Unmasks the line and sleeps until the next interrupt.
    pub fn wait(&self) -> Result<()> { check(call(SYSCALL_IRQ_WAIT, self.0, 0)).map(drop) }
    /// Deliver interrupts as messages to an IPC endpoint (`irq` flag in `Received`).
    pub fn bind(&self, endpoint: Endpoint) -> Result<()> { check(call(SYSCALL_IRQ_BIND, self.0, endpoint.0)).map(drop) }
    /// Acknowledges handling and unmasks the line again.
    pub fn ack(&self) -> Result<()> { check(call(SYSCALL_IRQ_ACK, self.0, 0)).map(drop) }
}

/// Keyboard event from a driver holding the input capability.
pub fn input_event(app: u8, shell: u8, background: bool) -> Result<()> {
    check(syscall(SYSCALL_INPUT_EVENT, app as usize, shell as usize, [background as usize, 0, 0, 0]).result).map(drop)
}

/// Decoded key event (see `mind::input::KeyEvent`) for the focused application and for the focus owner; `attention`
/// returns the focus to the owner instead.
pub fn input_key(app: usize, owner: usize, attention: bool) -> Result<()> { input_key_room(app, owner, attention).map(drop) }

/// `input_key`, and how many more events the queue it went to takes: a sender of many waits at 0, as the next one would drop
/// the oldest (ABI 61, 000-KRN-0489). INPUT_ROOM_ALL where no queue takes any.
pub fn input_key_room(app: usize, owner: usize, attention: bool) -> Result<usize> {
    check(syscall(SYSCALL_INPUT_EVENT, 0, 0, [attention as usize, app, owner, 0]).result)
}

/// How many events the program in front still takes; nothing is sent and nobody woken.
pub fn input_room() -> Result<usize> { input_key_room(0, 0, false) }

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Frame { Unchanged, Dirty, NewSource, Busy }

fn pull(slot: usize, mode: usize) -> Result<(Frame, u64)> {
    let raw = syscall(SYSCALL_COMPOSITOR_PULL, slot, mode, [0; 4]);
    check(raw.result).map(|state| (match state {
        0 => Frame::Unchanged, 1 => Frame::Dirty, COMPOSITOR_BUSY => Frame::Busy, _ => Frame::NewSource,
    }, raw.arg2 as u64))
}

/// Compositor: active screen state and the PID of the task whose screen is in front, 0 for none (750-KRN-0192); on
/// NewSource the capability for the new screen is in `slot`.
pub fn compositor_pull(slot: usize) -> Result<(Frame, u64)> { pull(slot, 0) }

/// Compositor: as `compositor_pull`, between the focused task's frames only: Busy while it runs with a changed screen;
/// on Dirty the task is held until `compositor_release` (or 50 ms), so the copy is of a whole frame (000-KRN-0086).
pub fn compositor_pull_frame(slot: usize) -> Result<(Frame, u64)> { pull(slot, COMPOSITOR_FRAME) }

/// Compositor: lets the task held by `compositor_pull_frame` run again.
pub fn compositor_release(slot: usize) -> Result<()> { check(call(SYSCALL_COMPOSITOR_PULL, slot, COMPOSITOR_RELEASE)).map(drop) }

/// A dword of the PCI configuration space of the function whose BAR capability is `slot` (read only, offset < 256).
pub fn device_config(slot: usize, offset: usize) -> Result<u32> { check(call(SYSCALL_DEVICE_CONFIG, slot, offset)).map(|v| v as u32) }
/// The same for device `index`, through the platform privilege in `slot` (init).
pub fn device_config_at(slot: usize, index: usize, offset: usize) -> Result<u32> { check(syscall(SYSCALL_DEVICE_CONFIG, slot, offset, [index, 0, 0, 0]).result).map(|v| v as u32) }

/// A serial line in a capability slot, by what the slot holds: a 16550 (port range), a PL011 (registers), or the kernel's
/// console as a byte channel where its registers share a page with another device's (100000-KRN-0222). The firmware or
/// the kernel has set its rate; bytes are sent and taken by polling.
pub enum Uart { Ns16550(Ports, u16), Pl011(Mmio), Channel(usize) }

impl Uart {
    /// The line in `slot`; None where no 16550 answers at its ports (a PC without COM1, 213-KRN-0098).
    pub fn open(slot: usize) -> Option<Self> {
        match cap_info(slot) {
            (CAP_KIND_PORTS, base, count) if count >= 8 => Some(Self::Ns16550(Ports(slot), base as u16)).filter(Self::answers),
            (CAP_KIND_MMIO, _, _) => Mmio::map(slot).ok().map(Self::Pl011),
            (CAP_KIND_CONSOLE, _, _) => Some(Self::Channel(slot)),
            _ => None,
        }
    }
    pub fn write(&self, byte: u8) {
        match self {
            Self::Ns16550(ports, base) => { while ports.in8(base + 5) & 0x20 == 0 {} ports.out8(*base, byte); }
            Self::Pl011(registers) => { while registers.read32(0x18) & 1 << 5 != 0 {} registers.write32(0, byte as u32); } // FR.TXFF, DR
            // Queued for the kernel to send; while its TEXT_QUEUE bytes wait, again a millisecond later.
            Self::Channel(slot) => while syscall(SYSCALL_TEXT_WRITE, *slot, 0, [&byte as *const u8 as usize, 1, 0, 0]).result == 0 { call(SYSCALL_WAIT, 1, 0); },
        }
    }
    // A 16550 keeps what is written to its scratch register, and its line status is never all ones: ports that nothing
    // decodes read 0xFF, which says "a byte is ready" for ever.
    fn answers(&self) -> bool {
        let Self::Ns16550(ports, base) = self else { return true };
        let kept = [0x5A, 0xA5].iter().all(|&value| { ports.out8(base + 7, value); ports.in8(base + 7) == value });
        kept && ports.in8(base + 5) != 0xFF
    }
    pub fn read(&self) -> Option<u8> {
        match self {
            Self::Ns16550(ports, base) => { let status = ports.in8(base + 5); (status != 0xFF && status & 1 != 0).then(|| ports.in8(*base)) }
            Self::Pl011(registers) => (registers.read32(0x18) & 1 << 4 == 0).then(|| registers.read32(0) as u8), // FR.RXFE
            Self::Channel(slot) => { let mut byte = 0u8; (syscall(SYSCALL_TEXT_READ, &mut byte as *mut u8 as usize, 1, [*slot, TEXT_NOWAIT, 0, 0]).result == 1).then_some(byte) }
        }
    }
}

/// Device registers (MMIO), mapped uncached; accessed by offset.
pub struct Mmio { map: crate::mem::Mapping }

impl Mmio {
    pub fn map(slot: usize) -> Result<Self> { crate::mem::Mapping::new(slot).map(|map| Self { map }) }
    pub fn len(&self) -> usize { self.map.len() }
    pub fn is_empty(&self) -> bool { self.map.is_empty() }
    fn at<T>(&self, offset: usize) -> *mut T { (self.map.address() + offset) as *mut T }
    pub fn read8(&self, offset: usize) -> u8 { unsafe { core::ptr::read_volatile(self.at(offset)) } }
    pub fn read16(&self, offset: usize) -> u16 { unsafe { core::ptr::read_volatile(self.at(offset)) } }
    pub fn read32(&self, offset: usize) -> u32 { unsafe { core::ptr::read_volatile(self.at(offset)) } }
    pub fn write8(&self, offset: usize, value: u8) { unsafe { core::ptr::write_volatile(self.at(offset), value) } }
    pub fn write16(&self, offset: usize, value: u16) { unsafe { core::ptr::write_volatile(self.at(offset), value) } }
    pub fn write32(&self, offset: usize, value: u32) { unsafe { core::ptr::write_volatile(self.at(offset), value) } }
    /// 64-bit registers are written as two dwords: low, then high.
    pub fn write64(&self, offset: usize, value: u64) { self.write32(offset, value as u32); self.write32(offset + 4, (value >> 32) as u32); }
    pub fn read64(&self, offset: usize) -> u64 { self.read32(offset) as u64 | (self.read32(offset + 4) as u64) << 32 }
}

/// Driver DMA region: virtual address for the CPU and physical address for the device.
pub struct Dma { map: crate::mem::Mapping, physical: u64, cached: bool }

impl Dma {
    pub fn map(slot: usize) -> Result<Self> {
        let physical = crate::mem::dma_physical(slot)? as u64;
        crate::mem::Mapping::new(slot).map(|map| Self { map, physical, cached: false })
    }
    /// The region cached for the CPU also where the bus is not coherent (205-KRN-0476): for much data that a device writes
    /// and the driver reads. `to_device` and `from_device` then keep the two in step; registers and rings stay with `map`.
    pub fn map_cached(slot: usize) -> Result<Self> {
        let physical = crate::mem::dma_physical(slot)? as u64;
        crate::mem::Mapping::new_cached(slot).map(|map| Self { map, physical, cached: true })
    }
    /// Before the device reads [offset, offset + len): what the CPU wrote there is in memory.
    pub fn to_device(&self, offset: usize, len: usize) -> Result<()> { self.sync(offset, len, DMA_TO_DEVICE) }
    /// Before the device writes [offset, offset + len), and again before the CPU reads what it wrote: no line of it stays
    /// in a cache. The range begins and ends on a 64-byte line, or what the CPU keeps beside it is lost with it or goes over it.
    pub fn from_device(&self, offset: usize, len: usize) -> Result<()> { self.sync(offset, len, DMA_FROM_DEVICE) }
    fn sync(&self, offset: usize, len: usize, direction: usize) -> Result<()> {
        if !self.cached { return Ok(()); }
        let mut done = 0;
        while done < len {
            let piece = (len - done).min(DMA_SYNC_MAX);
            check(syscall(SYSCALL_DMA_SYNC, self.map.address() + offset + done, piece, [direction, 0, 0, 0]).result)?;
            done += piece;
        }
        Ok(())
    }
    pub fn len(&self) -> usize { self.map.len() }
    pub fn is_empty(&self) -> bool { self.map.is_empty() }
    pub fn physical(&self, offset: usize) -> u64 { self.physical + offset as u64 }
    pub fn bytes(&mut self, offset: usize, len: usize) -> &mut [u8] { &mut self.map.as_mut_slice()[offset..offset + len] }
    pub fn zero(&mut self, offset: usize, len: usize) { for byte in self.bytes(offset, len) { unsafe { core::ptr::write_volatile(byte, 0) } } }
    pub fn read32(&self, offset: usize) -> u32 { unsafe { core::ptr::read_volatile((self.map.address() + offset) as *const u32) } }
    pub fn write32(&mut self, offset: usize, value: u32) { unsafe { core::ptr::write_volatile((self.map.address() + offset) as *mut u32, value) } }
    pub fn write64(&mut self, offset: usize, value: u64) { self.write32(offset, value as u32); self.write32(offset + 4, (value >> 32) as u32); }
}
