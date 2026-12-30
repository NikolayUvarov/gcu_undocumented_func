// The A733 NPU's front end and one job's life: start, completion by event, deadline, reset, quarantine (178-DRV-0154).
// Commands, registers and the reset sequence are facts from VeriSilicon's vipcore v2 (MIT), vip_drv_hardware.c and
// vip_drv_share.h at linux-orangepi 3de7a14a; see THIRD_PARTY.md. The core runs behind its own page tables (mmu.rs).
use crate::mmu;

pub const CLOCK: usize = 0x000;
pub const IDLE: usize = 0x004;
pub const IRQ_ACK: usize = 0x010; // a read acknowledges
pub const IRQ_ENABLE: usize = 0x014;
pub const CMD_ADDRESS: usize = 0x654;
pub const CMD_CONTROL: usize = 0x3a4;
pub const SOFT_RESET: usize = 0x3a8;
pub const MMU_ADDRESS: usize = 0x380; // where the last refused access was
pub const MMU_STATUS: usize = 0x384; // why, four bits a unit: 1 no table, 2 no page, 3 a write to a page only read
pub const MMU_CONTROL: usize = 0x388;
pub const MMU_DESCRIPTOR: usize = 0x3b4;
const MMU_ON: u32 = 0x21; // enabled, by the page descriptor
pub const MMU_FAULT: u32 = 0x4000_0000;
pub const IDLE_ALL: u32 = 0x7fff_ffff;
pub const IRQ_FAULTS: u32 = 0x8000_0000 | MMU_FAULT | 0x1000_0000 | 0x0400_0000; // AXI, MMU, cancel, error
pub const EVENT_ID: u32 = 4;
pub const PREFETCH_MAX: u32 = 0xffff << 3; // the control word's prefetch field, in 8-byte units
const CLOCK_RUN: u32 = 0x0007_0900;
const FLUSH_WAITS: u32 = 100; // of 100 us

pub const fn end() -> [u32; 2] { [0x1000_0000, 0] }
pub const fn wait(cycles: u16) -> [u32; 2] { [(7 << 27) | cycles as u32, 0] }
pub const fn link(prefetch: u32, address: u32) -> [u32; 2] { [(8 << 27) | (prefetch >> 3), address] }
/// The event the front end raises as interrupt bit `id` when it reaches it.
pub const fn event(id: u32) -> [u32; 2] { [(1 << 27) | (1 << 16) | 0x0e01, (id & 0x1f) | (1 << 6)] }
/// What the service appends after a job's commands, as vipcore's append_cmds: the semaphore from the front end and
/// its stall, a cache flush, the job's event, then the end of the stream.
pub const TAIL: [u32; 10] = { let (e, n) = (event(EVENT_ID), end()); [0x0801_0e02, 0x3000_0701, 0x4800_0000, 0x3000_0701, 0x0801_0e03, 0x0000_0c23, e[0], e[1], n[0], n[1]] };

/// A command stream that never ends: a WAIT, then a LINK back to it. For the forced timeout of the board test.
pub const fn hang(address: u32) -> [u32; 4] { let (w, l) = (wait(1600), link(16, address)); [w[0], w[1], l[0], l[1]] }

/// Every store the device may read is done before the doorbell, and every load after the event sees its writes.
pub fn barrier() {
    #[cfg(target_arch = "aarch64")]
    unsafe { core::arch::asm!("dsb sy", options(nostack, preserves_flags)); }
    #[cfg(not(target_arch = "aarch64"))]
    core::sync::atomic::fence(core::sync::atomic::Ordering::SeqCst);
}

pub trait Registers {
    fn read(&mut self, offset: usize) -> u32;
    fn write(&mut self, offset: usize, value: u32);
    fn delay_us(&mut self, us: u32);
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum State { Idle, Running { generation: u32, deadline_ms: u64 }, Quarantined(&'static str) }

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Outcome {
    /// The job of `generation` reached its event.
    Done(u32),
    Pending,
    /// The job missed its deadline or faulted; the core was reset and takes the next job after `init`.
    Reset { generation: u32, faults: u32 },
    /// An interrupt with no job running, after a reset: discarded.
    Stale(u32),
    /// The core did not come back from a reset: no job is taken again, its memory is not reused.
    Quarantined(&'static str),
}

/// `Unconfined`: the core's page tables are not on, as before `init` or after a reset without it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refused { Busy, Quarantined(&'static str), Unconfined, Address, Length }

pub struct Engine {
    pub state: State, generation: u32, tables: mmu::Tables,
    /// The status and address of the last access the core's page tables refused.
    pub refused: Option<(u32, u32)>,
}

impl Engine {
    pub const fn new(tables: mmu::Tables) -> Self { Engine { state: State::Idle, generation: 0, tables, refused: None } }

    /// The page tables the next `init` turns on.
    pub fn tables(&mut self, tables: mmu::Tables) { self.tables = tables; }

    /// vipcore's init_vip for this core: clock, counters, module gating, the page tables on and the core's translations
    /// flushed, the reorder bypass (no AXI SRAM here), unlimited outstanding reads, every interrupt on. The idle word.
    pub fn init(&mut self, regs: &mut impl Registers) -> Result<u32, &'static str> {
        regs.write(CLOCK, CLOCK_RUN);
        regs.write(CLOCK, CLOCK_RUN & !(1 << 11));
        regs.write(SOFT_RESET, 1 << 1);
        regs.write(0x03c, !0); // memory counters reset
        regs.write(0x03c, 0);
        regs.write(0x100, 0x0014_0021); // module clock gating; bit 10 clear, as this core has the conformance fix
        barrier(); // the tables are in memory before the core may walk them
        regs.write(MMU_DESCRIPTOR, self.tables.descriptor);
        regs.write(MMU_CONTROL, MMU_ON);
        regs.write(0x104, 0);
        let v = regs.read(0x10c);
        regs.write(0x10c, (v & !(1 << 16)) | 1 << 17);
        let v = regs.read(0x090);
        regs.write(0x090, v | 1 << 6);
        let v = regs.read(0x414);
        regs.write(0x414, v & !1);
        regs.write(IRQ_ENABLE, !0);
        if regs.read(MMU_CONTROL) & 1 == 0 { return Err("PAGE TABLES NOT TAKEN"); }
        regs.write(CMD_ADDRESS, self.tables.flush);
        regs.write(CMD_CONTROL, 0x0001_0000 | (mmu::FLUSH.len() as u32 * 4) >> 3);
        for _ in 0..FLUSH_WAITS { if regs.read(IDLE) & 1 != 0 { break; } regs.delay_us(100); }
        match regs.read(IDLE) { IDLE_ALL => Ok(IDLE_ALL), _ => Err("NOT IDLE AFTER INIT") }
    }

    /// Starts one job whose commands, already in the pool and ending with TAIL, are `bytes` long at device `address`.
    pub fn submit(&mut self, regs: &mut impl Registers, address: u64, bytes: u32, now_ms: u64, timeout_ms: u64) -> Result<u32, Refused> {
        match self.state { State::Running { .. } => return Err(Refused::Busy), State::Quarantined(why) => return Err(Refused::Quarantined(why)), State::Idle => {} }
        if address == 0 || address % 8 != 0 || address.checked_add(bytes as u64).is_none_or(|end| end > 1 << 32) { return Err(Refused::Address); }
        if bytes < TAIL.len() as u32 * 4 || bytes % 8 != 0 || bytes > PREFETCH_MAX { return Err(Refused::Length); }
        if regs.read(MMU_CONTROL) & 1 == 0 { return Err(Refused::Unconfined); }
        self.generation = self.generation.wrapping_add(1);
        self.state = State::Running { generation: self.generation, deadline_ms: now_ms.saturating_add(timeout_ms) };
        let _ = regs.read(IRQ_ACK); // an event left from before this job is not its completion
        regs.write(IRQ_ENABLE, !0);
        barrier();
        regs.write(CMD_ADDRESS, address as u32);
        regs.write(CMD_CONTROL, 0x0001_0000 | (bytes >> 3));
        Ok(self.generation)
    }

    /// The interrupt line fired, or a poll: the acknowledge read once, then the deadline.
    pub fn check(&mut self, regs: &mut impl Registers, now_ms: u64) -> Outcome {
        let irq = match self.state { State::Quarantined(why) => return Outcome::Quarantined(why), _ => regs.read(IRQ_ACK) };
        let State::Running { generation, deadline_ms } = self.state else {
            return if irq != 0 { Outcome::Stale(irq) } else { Outcome::Pending };
        };
        if irq & MMU_FAULT != 0 { self.refused = Some((regs.read(MMU_STATUS), regs.read(MMU_ADDRESS))); }
        if irq & IRQ_FAULTS != 0 || (irq & (1 << EVENT_ID) == 0 && now_ms >= deadline_ms) {
            return match self.reset(regs) {
                Ok(()) => Outcome::Reset { generation, faults: irq & IRQ_FAULTS },
                Err(why) => Outcome::Quarantined(why),
            };
        }
        if irq & (1 << EVENT_ID) != 0 { barrier(); self.state = State::Idle; return Outcome::Done(generation); }
        Outcome::Pending
    }

    /// Cancels the running job, as at a client's exit: the core reset, the job's generation over.
    #[allow(dead_code)] // the service has no clients yet
    pub fn cancel(&mut self, regs: &mut impl Registers) -> Outcome {
        match self.state {
            State::Running { generation, .. } => match self.reset(regs) { Ok(()) => Outcome::Reset { generation, faults: 0 }, Err(why) => Outcome::Quarantined(why) },
            State::Idle => Outcome::Pending,
            State::Quarantined(why) => Outcome::Quarantined(why),
        }
    }

    /// vipcore's soft reset, two clean passes within ten tries, then all modules idle; otherwise quarantined.
    pub fn reset(&mut self, regs: &mut impl Registers) -> Result<(), &'static str> {
        self.generation = self.generation.wrapping_add(1);
        let (mut passes, mut tries) = (0, 0);
        regs.write(CLOCK, CLOCK_RUN);
        while passes < 2 && tries < 10 {
            regs.write(0x104, 0); // clock gating off
            regs.write(0x10c, 0x015a_0881); // pulse eater off, its load bit, then cleared
            regs.write(0x10c, 0x015a_0880);
            regs.write(CLOCK, CLOCK_RUN | 0x200); // frequency scale loaded
            regs.delay_us(5);
            regs.write(CLOCK, CLOCK_RUN);
            regs.delay_us(20);
            regs.write(CLOCK, CLOCK_RUN | 0x8_0000); // isolated
            regs.write(SOFT_RESET, 1);
            regs.delay_us(20);
            regs.write(SOFT_RESET, 0);
            regs.delay_us(40);
            regs.write(CLOCK, CLOCK_RUN);
            regs.delay_us(50);
            tries += 1;
            if regs.read(IDLE) & 1 == 0 || regs.read(CLOCK) & 0x3_0000 != 0x3_0000 || regs.read(MMU_CONTROL) & 1 != 0 { continue; }
            passes += 1;
        }
        let quarantine = |engine: &mut Self, why| { engine.state = State::Quarantined(why); Err(why) };
        if passes < 2 { return quarantine(self, "RESET DID NOT COMPLETE"); }
        regs.write(0x55c, 0x00ff_ffff);
        let v = regs.read(0x90);
        regs.write(0x90, v & !0x40);
        if regs.read(IDLE) != IDLE_ALL { return quarantine(self, "NOT IDLE AFTER RESET"); }
        let _ = regs.read(IRQ_ACK); // what the reset left is no job's
        self.state = State::Idle;
        Ok(())
    }
}
