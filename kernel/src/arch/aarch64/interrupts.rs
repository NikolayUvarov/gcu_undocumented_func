// GICv3 (distributor and the CPU's redistributor at their `virt` addresses, the CPU interface through system
// registers) and the EL1 virtual timer as the 100 Hz tick (issue 201). Device lines are SPIs; line n is SPI 32 + n.
// MSI lines (MSI_FIRST + n) are LPIs 8192 + n, raised by the ITS from the writes of the devices (issue 202).
use super::context::{Event, MSI_FIRST, NODE_LINES};
use core::alloc::Layout;
use core::arch::asm;
use core::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};

// Where the distributor, the first redistributor (CPU 0's; each CPU's has its RD and SGI/PPI pages of 64 KiB) and
// the ITS are, and the virtual timer's PPI: the board's (board.rs, from the MADT and GTDT).
fn gicd() -> usize { super::board::get(&super::board::GICD) }
fn gicr() -> usize { super::board::get(&super::board::GICR) }
fn gits() -> usize { super::board::get(&super::board::GITS) }
fn timer_ppi() -> u32 { super::board::get(&super::board::TIMER_PPI) as u32 }
// GICv2 (issue 205): the CPU interface in memory (GICC, banked per CPU), SGIs through the distributor, MSIs through a
// GICv2m frame that raises the SPI written to it.
fn v2() -> bool { super::board::get(&super::board::GIC_VERSION) == 2 }
fn gicc() -> usize { super::board::get(&super::board::GICC) }
static V2M_SPI: AtomicU64 = AtomicU64::new(0); // GICv2m: the first SPI of its frame, and how many (bits 16-31); 0 unread
// The boot CPU's tick, each one a time slice's end: 100 Hz, as a 1 ms tick cost an idle QEMU (TCG) 0.4 s of host time
// a second (000-KRN-0083); with a shorter TICK_MS the ticks between are Event::Clock, as on x86.
const TICK_MS: u64 = 10;
const QUANTUM_MS: u64 = 10;
static TICKS: AtomicU64 = AtomicU64::new(0);
static TIMER_STEP: AtomicU64 = AtomicU64::new(0);
static NEXT_TICK: AtomicU64 = AtomicU64::new(0); // the counter's value at the next tick
// The counter's value at the nearest sleep's or deadline's end before the next tick, for which the boot CPU's timer fires
// early (100004-KRN-0328); MAX: none.
static SOONER: AtomicU64 = AtomicU64::new(u64::MAX);
// SGIs (software interrupts between CPUs, issue 203): stop, tick, wake.
pub const SGI_STOP: u32 = 1; pub const SGI_TICK: u32 = 2; pub const SGI_WAKE: u32 = 3;

/// Sends SGI `intid` to CPU `index` with MPIDR affinity `affinity` (Aff3.Aff2.Aff1.Aff0 in 32 bits, Aff0 below 16).
pub unsafe fn sgi(index: usize, affinity: u64, intid: u32) {
    if v2() {
        // GICD_SGIR: the target interface in the CPU target list.
        let interface = super::board::get(&super::board::INTERFACE[index]) & 7;
        asm!("dsb ishst");
        write32(gicd() + 0xF00, 1 << (16 + interface) | intid);
        return;
    }
    let value = 1u64 << (affinity & 0xF) | (affinity >> 8 & 0xFF) << 16 | (intid as u64) << 24 | (affinity >> 16 & 0xFF) << 32 | (affinity >> 24 & 0xFF) << 48;
    asm!("dsb ishst", "msr icc_sgi1r_el1, {}", "isb", in(reg) value);
}

unsafe fn write32(address: usize, value: u32) { core::ptr::write_volatile(address as *mut u32, value) }
unsafe fn read32(address: usize) -> u32 { core::ptr::read_volatile(address as *const u32) }
unsafe fn write64(address: usize, value: u64) { core::ptr::write_volatile(address as *mut u64, value) }
unsafe fn read64(address: usize) -> u64 { core::ptr::read_volatile(address as *const u64) }

/// Counts `ticks` ticks; true when they end a time slice.
pub fn advance(ticks: u64) -> bool {
    let slice = QUANTUM_MS / TICK_MS;
    let before = TICKS.fetch_add(ticks, Ordering::Relaxed);
    let second = 1000 / TICK_MS;
    if before / second != (before + ticks) / second {
        super::watchdog::feed();
        // A test kernel stops every CPU for good 20 s after each boot: the watchdog must restart it (100004-PRT-0015).
        if cfg!(feature = "watchdog-test") && (before + ticks) / second == 20 {
            crate::serial_print("MIND CORE KERNEL: WATCHDOG TEST: EVERY CPU STOPPED FOR GOOD\n");
            super::cpu::freeze();
        }
        // The panic test's second panic, while the safe start's list is starting (801-KRN-0261).
        #[cfg(feature = "panic-test")] if (before + ticks) / second == 20 && crate::firmware::PANIC_STAGE.load(Ordering::Relaxed) == 1 { panic!("panic test, 20 s past the boot"); }
    }
    before / slice != (before + ticks) / slice
}
// Uptime from the counter since this boot, not the ticks, so that a deadline can end between two (100004-KRN-0328).
pub fn milliseconds() -> u64 { super::clock::now_ns() / 1_000_000 }

/// The scheduler's nearest sleep's or deadline's end, in nanoseconds of uptime: the boot CPU, which ends them, has its
/// timer fire then when that is before its next tick (100004-KRN-0328); another CPU wakes it to arm it.
pub fn due_at(ns: u64) {
    // In u128: no deadline (u64::MAX) and any past the tick end here, none wraps.
    let at = super::clock::base() as u128 + (ns as u128 * super::clock::tsc_hz() as u128).div_ceil(1_000_000_000);
    let at = match u64::try_from(at) { Ok(at) if at < NEXT_TICK.load(Ordering::Relaxed) => at, _ => return };
    let before = SOONER.fetch_min(at, Ordering::Relaxed);
    if crate::cpu::id() == 0 { unsafe { asm!("msr cntv_cval_el0, {}", in(reg) at.min(before)); } } else if at < before { unsafe { super::cpu::wake(0); } }
}

/// Lets the interrupts pending on this CPU in, from kernel code that runs with them off (262-KRN-0165).
pub unsafe fn window() { asm!("msr daifclr, #2", "isb", "msr daifset, #2", options(nostack)); }

pub fn without<T>(f: impl FnOnce() -> T) -> T {
    unsafe {
        let daif: u64;
        asm!("mrs {}, daif", "msr daifset, #2", out(reg) daif, options(nostack));
        let result = f();
        if daif & (1 << 7) == 0 { asm!("msr daifclr, #2", options(nostack)); }
        result
    }
}

// GICv2 under a device tree, which names no interface numbers: CPU `index`'s own, as the distributor's banked
// GICD_ITARGETSR0 reads on that CPU (zero on a GIC of one interface: the number stays).
unsafe fn own_interface(index: usize) {
    if !v2() || !super::board::INTERFACE_FROM_GIC.load(Ordering::Relaxed) { return; }
    let mask = read32(gicd() + 0x800) & 0xFF;
    if mask != 0 { super::board::set(&super::board::INTERFACE[index], mask.trailing_zeros() as usize); }
}

const RWP: u32 = 1 << 31;
// Each GICv3 wait gets 10 ms of CNTVCT before the tick runs. Only the milestone kernel times its return (100005-KRN-0421).
unsafe fn wait_gic(address: usize, mask: u32, expected: u32, what: &str, _seconds: u64) -> u32 {
    let limit = super::clock::tsc_hz().div_ceil(100);
    let start = super::clock::count();
    loop {
        let value = read32(address);
        #[cfg(feature = "gic-rwp-test")] let value = if address == gicd() { value | RWP } else { value };
        if value & mask == expected { return value; }
        if super::clock::count().wrapping_sub(start) >= limit {
            let _ = core::fmt::Write::write_fmt(&mut crate::PanicSerial, format_args!("MIND CORE KERNEL: GICV3: {} TIMEOUT: {:#010X}, MASK {:#010X}, EXPECTED {:#010X}\n", what, value, mask, expected));
            #[cfg(feature = "milestone-gic")] super::cpu::milestone_reset(_seconds);
            #[cfg(not(feature = "milestone-gic"))] panic!("GICV3: {} TIMEOUT", what);
        }
        core::hint::spin_loop();
    }
}

/// The distributor, this CPU's redistributor and CPU interface, and the tick.
pub unsafe fn init() {
    own_interface(0);
    let lines = ((read32(gicd() + 4) & 0x1F) as usize + 1) * 32;
    if v2() {
        // Device lines (SPIs) to the boot CPU's interface (GICD_ITARGETSR, a byte each); the non-secure group.
        let target = 0x0101_0101u32 << (super::board::get(&super::board::INTERFACE[0]) & 7);
        for word in 8..lines / 4 { write32(gicd() + 0x800 + 4 * word, target); }
        write32(gicd(), 1);
    } else {
        const ARE_NS: u32 = 1 << 4;
        const GROUP1: u32 = 1 << 1;
        let d = gicd();
        // Disable the groups first. Clearing an ARE_NS already set by firmware is unpredictable (Arm IHI 0069).
        write32(d, read32(d) & ARE_NS);
        wait_gic(d, RWP | 3, 0, "GICD_CTLR DISABLE RWP AND GROUPS", 30);
        write32(d, ARE_NS);
        wait_gic(d, RWP, 0, "GICD_CTLR ARE_NS RWP", 36);
        wait_gic(d, ARE_NS, ARE_NS, "GICD_CTLR ARE_NS READBACK", 42);
        // Device lines (SPIs): group 1, to CPU 0, level-triggered as reset; enabled by their drivers.
        for word in 1..lines / 32 { write32(d + 0x80 + 4 * word, u32::MAX); }
        for spi in 32..lines { write64(d + 0x6000 + 8 * spi, 0); }
        asm!("dsb sy");
        write32(d, ARE_NS | GROUP1);
        wait_gic(d, RWP | ARE_NS | GROUP1, ARE_NS | GROUP1, "GICD_CTLR ENABLE RWP AND GROUP 1", 48);
    }
    load();
    let frequency: u64; asm!("mrs {}, cntfrq_el0", out(reg) frequency);
    TIMER_STEP.store(frequency * TICK_MS / 1000, Ordering::Release);
    let now = super::clock::count();
    NEXT_TICK.store(now, Ordering::Relaxed);
    rearm();
    asm!("msr cntv_ctl_el0, {}", in(reg) 1u64); // enabled, not masked
}

// Test kernel only: poll the CPU interface with IRQs masked. Only the timer PPI advances TICKS, never an SGI.
#[cfg(all(feature = "milestone-gic", not(feature = "milestone-vector")))]
pub unsafe fn milestone_gic() -> ! {
    init();
    let limit = super::clock::tsc_hz().div_ceil(10);
    let start = super::clock::count();
    while super::clock::count().wrapping_sub(start) < limit {
        acknowledge();
        if TICKS.load(Ordering::Relaxed) != 0 {
            crate::serial_print("MIND CORE KERNEL: MILESTONE: TIMER PPI ACKNOWLEDGED\n");
            super::cpu::milestone_reset(18);
        }
        core::hint::spin_loop();
    }
    crate::serial_print("MIND CORE KERNEL: MILESTONE: NO TIMER TICK IN 100 MS\n");
    super::cpu::milestone_reset(24)
}

// One delivery per timer IRQ, even when rearm catches up several elapsed ticks (100005-KRN-0421).
#[cfg(feature = "milestone-vector")]
static MILESTONE_VECTOR_TICKS: AtomicU32 = AtomicU32::new(0);

#[cfg(feature = "milestone-vector")]
#[inline(never)]
pub unsafe fn milestone_interrupt(sp: usize) -> usize {
    let before = TICKS.load(Ordering::Relaxed);
    super::context::event(sp);
    if TICKS.load(Ordering::Relaxed) != before { MILESTONE_VECTOR_TICKS.fetch_add(1, Ordering::Relaxed); }
    sp
}

// Only the interrupted loop can credit a return through eret. Leave debug, SError and FIQ masked throughout.
#[cfg(feature = "milestone-vector")]
#[inline(never)]
pub unsafe fn milestone_vector() -> ! {
    let start = super::clock::count();
    let limit = super::clock::tsc_hz();
    let (mut seen, mut returned) = (0, 0);
    asm!("msr daifset, #0xf", "msr daifclr, #2", "isb", options(nostack));
    while returned < 10 {
        let ticks = MILESTONE_VECTOR_TICKS.load(Ordering::Relaxed);
        if super::clock::count().wrapping_sub(start) >= limit { break; }
        if ticks != seen { seen = ticks; returned += 1; }
        core::hint::spin_loop();
    }
    asm!("msr daifset, #2", "isb", options(nostack));
    let _ = core::fmt::Write::write_fmt(&mut crate::PanicSerial, format_args!("MIND CORE KERNEL: MILESTONE: TIMER PPI VECTOR RETURNS {}\n", returned));
    super::cpu::milestone_reset_from(start, match returned { 10 => 27, 0 => 24, _ => 21 })
}

/// This CPU's redistributor: the one whose GICR_TYPER names the CPU's affinity (issue 203).
pub fn redistributor() -> usize {
    let mpidr: u64; unsafe { asm!("mrs {}, mpidr_el1", out(reg) mpidr); }
    let affinity = (mpidr >> 32 & 0xFF) << 24 | mpidr & 0xFF_FFFF;
    let mut frame = gicr();
    for _ in 0..64 {
        let typer = unsafe { read64(frame + 8) };
        if typer >> 32 == affinity { return frame; }
        if typer & 1 << 4 != 0 { break; } // Last
        frame += if typer & 1 << 1 != 0 { 0x4_0000 } else { 0x2_0000 }; // with virtual LPIs: four pages
    }
    gicr()
}

// This CPU's redistributor and CPU interface.
pub unsafe fn load() {
    if v2() {
        own_interface(crate::cpu::id());
        // SGIs and PPIs are banked per CPU in the distributor; the CPU interface takes every priority.
        write32(gicd() + 0x100, 1 << timer_ppi() | 1 << SGI_STOP | 1 << SGI_TICK | 1 << SGI_WAKE);
        write32(gicc() + 0x4, 0xFF); // GICC_PMR
        write32(gicc(), 1); // GICC_CTLR: enabled
        return;
    }
    let gicr = redistributor();
    let waker = gicr + 0x14;
    const SLEEP: u32 = 1 << 1;
    const ASLEEP: u32 = 1 << 2;
    // ProcessorSleep may only go from one to zero with ChildrenAsleep set.
    if read32(waker) & SLEEP != 0 {
        let value = wait_gic(waker, ASLEEP, ASLEEP, "GICR_WAKER QUIESCE", 54);
        write32(waker, value & !SLEEP);
    }
    wait_gic(waker, SLEEP | ASLEEP, 0, "GICR_WAKER WAKE", 54);
    let sgi = gicr + 0x1_0000;
    let enables: u32 = 1 << timer_ppi() | 1 << SGI_STOP | 1 << SGI_TICK | 1 << SGI_WAKE;
    // Mask other private interrupts before assigning them to group 1.
    write32(sgi + 0x180, !enables);
    wait_gic(gicr, 1 << 3, 0, "GICR_CTLR DISABLE RWP", 60);
    write32(sgi + 0x80, u32::MAX); // IGROUPR0: SGIs and PPIs in group 1
    write32(sgi + 0x100, enables);
    wait_gic(sgi + 0x100, enables, enables, "GICR_ISENABLER0 PPI AND SGIS", 60);
    asm!("dsb sy");
    asm!("msr icc_sre_el1, {}", "isb", in(reg) 7u64);
    asm!("msr icc_ctlr_el1, xzr"); // EOIR1 must deactivate the interrupt as well as drop its priority.
    asm!("msr icc_pmr_el1, {}", in(reg) 0xFFu64);
    asm!("msr icc_igrpen1_el1, {}", "isb", in(reg) 1u64);
}

// The next tick a step after the last one, not after now, or a sooner end before it; returns how many ticks passed
// (more than one when taken late, none when it fired for a sooner end).
unsafe fn rearm() -> u64 {
    let (step, now): (u64, u64) = (TIMER_STEP.load(Ordering::Relaxed).max(1), super::clock::count());
    let next = NEXT_TICK.load(Ordering::Relaxed);
    let passed = if now >= next { (now - next) / step + 1 } else { 0 };
    let next = next + passed * step;
    NEXT_TICK.store(next, Ordering::Relaxed);
    let sooner = SOONER.load(Ordering::Relaxed); if now >= sooner { let _ = SOONER.compare_exchange(sooner, u64::MAX, Ordering::Relaxed, Ordering::Relaxed); }
    asm!("msr cntv_cval_el0, {}", in(reg) next.min(SOONER.load(Ordering::Relaxed)));
    passed
}

// Node SPIs above 15 the kernel lent, each the line NODE_FIRST + k past the MSI lines (205-KRN-0398); 0 a free entry. An
// entry stays its SPI's for the boot, so a driver that starts again gets the same line.
const NODE_FIRST: usize = MSI_FIRST + LPIS;
static NODE_SPI: [AtomicU32; NODE_LINES] = [const { AtomicU32::new(0) }; NODE_LINES];

/// The line of a node's SPI: SPI 0..15 its own number, a higher one its entry, taken the first time; None past the
/// distributor's lines, in GICv2m's frame or with every entry taken.
pub fn node_line(spi: u32) -> Option<usize> {
    let (lines, v2m) = (unsafe { ((read32(gicd() + 4) & 0x1F) + 1) * 32 }, V2M_SPI.load(Ordering::Relaxed) as u32);
    let intid = spi.saturating_add(32);
    if intid >= lines.min(1020) || (intid >= v2m & 0xFFFF && intid < (v2m & 0xFFFF) + (v2m >> 16)) { return None; }
    line_of(spi).or_else(|| NODE_SPI.iter().position(|e| e.compare_exchange(0, spi, Ordering::AcqRel, Ordering::Acquire).is_ok()).map(|k| NODE_FIRST + k))
}
// The SPI of a device line: its number below MSI_FIRST, a node line's entry; None for an MSI line or a free entry.
fn spi_of(line: usize) -> Option<usize> {
    if line < MSI_FIRST { return Some(line); }
    NODE_SPI.get(line.checked_sub(NODE_FIRST)?).map(|e| e.load(Ordering::Acquire) as usize).filter(|&spi| spi != 0)
}
// The line of SPI `spi`, as `spi_of` gives it back.
fn line_of(spi: u32) -> Option<usize> {
    if (spi as usize) < MSI_FIRST { return Some(spi as usize); }
    NODE_SPI.iter().position(|e| e.load(Ordering::Acquire) == spi).map(|k| NODE_FIRST + k)
}
// Test kernel only: SPIs 40 and 41 lent as lines, 40 again, one past the distributor; 40 raised and taken (205-KRN-0398).
#[cfg(feature = "node-line-test")]
pub unsafe fn node_test() {
    let (line, again, next, past) = (node_line(40), node_line(40), node_line(41), node_line(2000));
    let raised = line.and_then(|line| {
        set_irq_masked(line as u8, false);
        write32(gicd() + 0x200 + (32 + 40) / 32 * 4, 1 << ((32 + 40) % 32)); // GICD_ISPENDR
        (0..100_000).find_map(|_| match acknowledge() { Event::Irq(taken) => Some(taken), _ => None })
    });
    let _ = core::fmt::Write::write_fmt(&mut crate::PanicSerial, format_args!("MIND CORE KERNEL: NODE LINE TEST: SPI 40 AS LINE {:?}, AGAIN {:?}, SPI 41 AS {:?}, SPI 2000 AS {:?}; RAISED AS LINE {:?}, MASKED AFTER: {}\n",
        line, again, next, past, raised, line.is_some_and(|l| irq_masked(l as u8))));
}
unsafe fn mask_spi(spi: usize, masked: bool) { write32(gicd() + if masked { 0x180 } else { 0x100 } + (32 + spi) / 32 * 4, 1 << ((32 + spi) % 32)); }

// MSI lines are edge-triggered LPIs: like MSI on x86 they are not masked at the controller.
pub fn irq_masked(line: u8) -> bool {
    let Some(spi) = spi_of(line as usize) else { return false };
    unsafe { read32(gicd() + 0x100 + (32 + spi) / 32 * 4) & 1 << ((32 + spi) % 32) == 0 }
}
pub unsafe fn set_irq_masked(line: u8, masked: bool) {
    if let Some(spi) = spi_of(line as usize) { mask_spi(spi, masked); }
}

// Takes the pending interrupt from the CPU interface and ends it; a device line stays disabled until its driver
// acknowledges it.
pub unsafe fn acknowledge() -> Event {
    let iar: u64;
    if v2() { iar = read32(gicc() + 0xC) as u64; } else { asm!("mrs {}, icc_iar1_el1", out(reg) iar); }
    let intid = if v2() { iar as u32 & 0x3FF } else { iar as u32 & 0xFF_FFFF };
    if (1020..1024).contains(&intid) { return Event::Wake; } // spurious
    // A GICv2m SPI is an MSI line: edge-triggered, not masked.
    let v2m = V2M_SPI.load(Ordering::Relaxed);
    let (v2m_first, v2m_count) = (v2m as u32 & 0xFFFF, (v2m >> 16) as u32 & 0xFFFF);
    let event = match intid {
        id if id == timer_ppi() => { if advance(rearm()) { super::cpu::tick_others(); Event::Tick } else { Event::Clock } }
        SGI_STOP => Event::Stop,
        SGI_TICK => Event::Tick,
        SGI_WAKE => Event::Wake,
        LPI_FIRST.. => Event::Irq(MSI_FIRST + (intid - LPI_FIRST) as usize),
        id if id >= v2m_first && id < v2m_first + v2m_count.min(16) => Event::Irq(MSI_FIRST + (id - v2m_first) as usize),
        // A device line stays masked until its driver acknowledges it; an SPI no line has is masked for good.
        32..1020 => match line_of(intid - 32) {
            Some(line) => { set_irq_masked(line as u8, true); Event::Irq(line) }
            None => { mask_spi((intid - 32) as usize, true); Event::Wake }
        },
        _ => Event::Wake,
    };
    if v2() { write32(gicc() + 0x10, iar as u32); } else { asm!("msr icc_eoir1_el1, {}", "isb", in(reg) intid as u64); }
    event
}

// The ITS (interrupt translation service), where the MADT puts it: device writes to GITS_TRANSLATER carry an event
// ID; the ITS maps (device ID, event) to an LPI for a collection, here collection 0 on CPU 0. Its tables, the command queue and the
// redistributor's LPI configuration and pending tables are taken from the frame pool when the first MSI is routed.
const LPI_FIRST: u32 = 8192;
const LPI_ID_BITS: u64 = 14; // INTIDs below 16384
const LPIS: usize = 16; // MSI lines
const EVENT_BITS: u64 = 4; // events 0..15 per device: the MSI line index
const DEVICES: usize = 16; // devices with an interrupt translation table
const QUEUE_BYTES: usize = 4096;
const CACHED: u64 = 0b111 << 59 | 1 << 10; // inner write-back, inner shareable (table registers)

struct Its { queue: usize, write: usize, devices: [Option<u32>; DEVICES] }
static mut STATE: Option<Its> = None;
static LOCK: AtomicBool = AtomicBool::new(false);

unsafe fn zeroed(bytes: usize, align: usize) -> Option<u64> {
    crate::frames::allocate(Layout::from_size_align(bytes, align).ok()?).map(|p| p.as_ptr() as u64)
}

impl Its {
    unsafe fn start() -> Option<Self> {
        if gits() == 0 { return None; } // no ITS: drivers keep their wired lines
        // Redistributor: LPI configuration (priority 0xA0, enabled, for the MSI lines) and pending tables, then LPIs on.
        let properties = zeroed((1usize << LPI_ID_BITS) - LPI_FIRST as usize, 4096)?;
        for lpi in 0..LPIS { core::ptr::write_volatile((properties as usize + lpi) as *mut u8, 0xA0 | 1); }
        let pending = zeroed((1usize << LPI_ID_BITS) / 8, 0x1_0000)?;
        // LPIs go to the boot CPU (collection 0): its redistributor takes them.
        write64(gicr() + 0x70, properties | 0b111 << 7 | 1 << 10 | (LPI_ID_BITS - 1));
        write64(gicr() + 0x78, pending | 0b111 << 7 | 1 << 10);
        write32(gicr(), read32(gicr()) | 1); // EnableLPIs
        // ITS tables: device and collection tables, 64 KiB each, flat, 4 KiB pages.
        for n in 0..8 {
            let register = gits() + 0x100 + 8 * n;
            let kind = read64(register) >> 56 & 7;
            if kind != 1 && kind != 4 { continue; }
            let table = zeroed(0x1_0000, 0x1_0000)?;
            let entry = read64(register) >> 48 & 0x1F;
            write64(register, 1 << 63 | CACHED | kind << 56 | entry << 48 | table | 15);
        }
        let queue = zeroed(QUEUE_BYTES, 0x1_0000)? as usize;
        write64(gits() + 0x80, 1 << 63 | CACHED | queue as u64); // GITS_CBASER: one page
        write64(gits() + 0x88, 0); // GITS_CWRITER
        write32(gits(), read32(gits()) | 1); // enabled
        let mut its = Self { queue, write: 0, devices: [None; DEVICES] };
        // Collection 0 targets this CPU: its redistributor's address or its number, as GITS_TYPER.PTA says.
        let target = if read64(gits() + 8) & 1 << 19 != 0 { gicr() as u64 } else { 0 };
        its.command([0x09, 0, 1 << 63 | target << 16, 0]); // MAPC
        its.command([0x05, 0, target << 16, 0]); // SYNC
        Some(its)
    }

    // Queues one command and waits until the ITS has read it.
    unsafe fn command(&mut self, words: [u64; 4]) -> bool {
        for (i, word) in words.iter().enumerate() { core::ptr::write_volatile((self.queue + self.write + 8 * i) as *mut u64, *word); }
        asm!("dsb ish");
        self.write = (self.write + 32) % QUEUE_BYTES;
        write64(gits() + 0x88, self.write as u64);
        for _ in 0..1_000_000 { if read64(gits() + 0x90) as usize & (QUEUE_BYTES - 1) == self.write { return true; } core::hint::spin_loop(); }
        false
    }

    // Maps event `index` of device `device` to LPI 8192 + index in collection 0.
    unsafe fn route(&mut self, device: u32, index: usize) -> Option<()> {
        if index >= LPIS { return None; }
        if !self.devices.contains(&Some(device)) {
            let slot = self.devices.iter().position(Option::is_none)?;
            let entry = (read64(gits() + 8) >> 4 & 0xF) + 1; // GITS_TYPER.ITT_entry_size
            let table = zeroed((entry << EVENT_BITS).next_multiple_of(256) as usize, 256)?;
            if !self.command([0x08 | (device as u64) << 32, EVENT_BITS - 1, 1 << 63 | table, 0]) { return None; } // MAPD
            self.devices[slot] = Some(device);
        }
        let mapped = self.command([0x0A | (device as u64) << 32, index as u64 | ((LPI_FIRST as usize + index) as u64) << 32, 0, 0]) // MAPTI
            && self.command([0x0D, 0, 0, 0]) // INVALL: collection 0 rereads the configuration
            && self.command([0x05, 0, 0, 0]); // SYNC
        mapped.then_some(())
    }
}

/// The MSI message of line MSI_FIRST + `index` for the PCI function with requester ID `device`: through the ITS, or
/// a GICv2m frame (the SPI number written to MSI_SETSPI_NS; any device could write any of the frame's SPIs).
pub unsafe fn msi_route(device: u32, index: usize) -> Option<(u64, u32)> {
    if gits() == 0 { return v2m_route(index); }
    without(|| {
        while LOCK.compare_exchange(false, true, Ordering::Acquire, Ordering::Relaxed).is_err() { core::hint::spin_loop(); }
        let state = &mut *core::ptr::addr_of_mut!(STATE);
        if state.is_none() { *state = Its::start(); }
        let routed = state.as_mut().and_then(|its| its.route(device, index));
        LOCK.store(false, Ordering::Release);
        routed.map(|()| (gits() as u64 + 0x1_0040, index as u32)) // GITS_TRANSLATER
    })
}

unsafe fn v2m_route(index: usize) -> Option<(u64, u32)> {
    let frame = super::board::get(&super::board::V2M);
    if frame == 0 { return None; }
    // MSI_TYPER: the first SPI (bits 16-25) and how many (bits 0-9).
    let typer = read32(frame + 0x8);
    let (first, count) = (typer >> 16 & 0x3FF, typer & 0x3FF);
    if index as u32 >= count.min(16) { return None; }
    V2M_SPI.store(first as u64 | (count as u64) << 16, Ordering::Relaxed);
    let spi = first + index as u32;
    // Edge-triggered (GICD_ICFGR: bit 1 of the line's two), enabled.
    let config = gicd() + 0xC00 + (spi as usize / 16) * 4;
    write32(config, read32(config) | 2 << (spi % 16 * 2));
    write32(gicd() + 0x100 + (spi as usize / 32) * 4, 1 << (spi % 32));
    Some((frame as u64 + 0x40, spi))
}
