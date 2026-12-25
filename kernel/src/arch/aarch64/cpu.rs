// CPUs (issues 201, 203): the boot CPU, and the others the ACPI MADT lists, started through PSCI CPU_ON; per-CPU
// exception stacks, the vector base, SGIs between CPUs, and the processor operations the generic kernel uses.
use crate::abi::BootInfo;
use crate::memory::Region;
use core::arch::{asm, global_asm};
use core::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};

// A table bound, not the hardware's (GICv3 has none; GICv2 addresses 8 interfaces): issue 171.
pub const MAX: usize = 256;
pub static COUNT: AtomicUsize = AtomicUsize::new(1);
pub static ONLINE: [AtomicBool; MAX] = [const { AtomicBool::new(false) }; MAX];
pub static TICKS: [AtomicU64; MAX] = [const { AtomicU64::new(0) }; MAX];
// PID and name (16 bytes) of the task running on each CPU, 0 when idle: read by the panic handler without locks.
pub static RUNNING: [[AtomicU64; 3]; MAX] = [const { [const { AtomicU64::new(0) }; 3] }; MAX];
static IDS: [AtomicU64; MAX] = [const { AtomicU64::new(0) }; MAX]; // MPIDR affinity of each CPU
const STACK: usize = 64 * 1024;

pub fn id() -> usize {
    let mpidr: u64; unsafe { asm!("mrs {}, mpidr_el1", out(reg) mpidr); }
    let affinity = mpidr & 0xFF_FFFF;
    (0..COUNT.load(Ordering::Acquire)).find(|&i| IDS[i].load(Ordering::Relaxed) == affinity).unwrap_or(0)
}
/// The CPU's hardware ID (MPIDR affinity; the APIC ID on x86).
pub fn apic_id(index: usize) -> u32 { IDS[index].load(Ordering::Relaxed) as u32 }

/// The boot CPU first, then enabled CPUs in MADT or tree order up to the loader's limit (100005-KRN-0420).
pub unsafe fn prepare(info: &BootInfo) -> Result<(), &'static str> {
    let limit = info.cpu_count.min(MAX);
    if limit == 0 { return Err("BootInfo leaves no boot CPU"); }
    let boot = info.apic_ids[0] as u64;
    IDS[0].store(boot, Ordering::Relaxed);
    let mut count = 1;
    let listed = super::acpi::CPU_COUNT.load(Ordering::Acquire);
    for i in 0..listed {
        let affinity = super::acpi::CPUS[i].load(Ordering::Relaxed) & 0xFF_FFFF;
        let interface = super::acpi::INTERFACES[i].load(Ordering::Relaxed) as usize; // GICv2: the SGI target
        if affinity == boot { super::board::set(&super::board::INTERFACE[0], interface); }
        else if count < limit { IDS[count].store(affinity, Ordering::Relaxed); super::board::set(&super::board::INTERFACE[count], interface); count += 1; }
    }
    if listed > limit {
        let _ = core::fmt::Write::write_fmt(&mut crate::PanicSerial, format_args!("MIND CORE KERNEL: {} CPUS LISTED, BOOTINFO LIMITS THE KERNEL TO {}\n", listed, limit));
    }
    COUNT.store(count, Ordering::Release);
    load()?;
    crate::serial_print(if pan() { "MIND CORE KERNEL: PROTECTION: PXN PAN\n" } else { "MIND CORE KERNEL: PROTECTION: PXN\n" });
    ONLINE[0].store(true, Ordering::Release);
    #[cfg(feature = "milestone-vector")]
    { super::interrupts::init(); super::interrupts::milestone_vector(); }
    #[cfg(all(feature = "milestone-gic", not(feature = "milestone-vector")))] super::interrupts::milestone_gic();
    #[cfg(all(feature = "milestone-reset", not(feature = "milestone-gic")))] milestone_reset(12);
    #[cfg(not(feature = "milestone-reset"))] { Ok(()) }
}

// Test kernel only: CNTVCT runs with IRQs masked, independent of the GIC and tick (100005-KRN-0420).
#[cfg(feature = "milestone-reset")]
pub unsafe fn milestone_reset(seconds: u64) -> ! {
    let _ = core::fmt::Write::write_fmt(&mut crate::PanicSerial, format_args!("MIND CORE KERNEL: MILESTONE: MAP, FRAMES AND VECTORS READY, RESET IN {} S\n", seconds));
    super::clock::spin_us(seconds * 1_000_000);
    super::acpi::reset();
    halt_here()
}

// Include the observation window in the return delay so a missing interrupt cannot shift the timing code.
#[cfg(feature = "milestone-vector")]
#[inline(never)]
pub unsafe fn milestone_reset_from(start: u64, seconds: u64) -> ! {
    let duration = super::clock::tsc_hz() * seconds;
    while super::clock::count().wrapping_sub(start) < duration { core::hint::spin_loop(); }
    super::acpi::reset();
    halt_here()
}

// This CPU's exception stack (TPIDR_EL1 holds its top), FP/SIMD for programs (250-KRN-0056; enabled before the vectors,
// whose common entry saves the registers), the vectors, and the counter readable but nothing else of the timer at EL0.
unsafe fn load() -> Result<(), &'static str> {
    // From the frame pool: many CPUs would otherwise take a large part of the arena (issue 171).
    let stack = Region::task(STACK, 16)?;
    let top = stack.ptr() as usize + STACK;
    core::mem::forget(stack);
    asm!("msr tpidr_el1, {}", in(reg) top);
    asm!("msr cpacr_el1, {}", "isb", in(reg) 3u64 << 20); // FPEN: no trap at EL0 or EL1
    asm!("msr vbar_el1, {}", "isb", in(reg) core::ptr::addr_of!(super::context::exception_vectors) as usize);
    asm!("msr cntkctl_el1, {}", in(reg) 0b10u64); // EL0VCTEN
    // The kernel never reads or writes a program's page through the program's address (PAN) where the core has it; each
    // exception entry sets it again (SPAN clear). Programs' pages are PXN already (000-KRN-0039).
    if pan() {
        let sctlr: u64;
        asm!("mrs {}, sctlr_el1", out(reg) sctlr);
        asm!("msr sctlr_el1, {}", "isb", in(reg) sctlr & !(1 << 23));
        asm!("msr S3_0_C4_C2_3, {}", "isb", in(reg) 1u64 << 22);
    }
    Ok(())
}
/// Whether the core has Privileged Access Never (ID_AA64MMFR1_EL1.PAN).
pub fn pan() -> bool { let mmfr1: u64; unsafe { asm!("mrs {}, id_aa64mmfr1_el1", out(reg) mmfr1); } (mmfr1 >> 20) & 0xF != 0 }

// A secondary CPU starts at ap_boot with its MMU and caches off and x0 = its record: the boot CPU's translation
// registers and system control, its stack, its index and the Rust entry. It turns the MMU on like the boot CPU's and
// jumps; the kernel is identity-mapped, so addresses do not change. One the firmware started at EL2 (TF-A starts them
// there where the core has EL2) goes on at EL1 (100004-PRT-0014).
#[repr(C, align(64))]
struct Record { mair: u64, tcr: u64, ttbr0: u64, sctlr: u64, stack: u64, index: u64, entry: u64 }
static mut RECORDS: [Record; MAX] = [const { Record { mair: 0, tcr: 0, ttbr0: 0, sctlr: 0, stack: 0, index: 0, entry: 0 } }; MAX];

global_asm!(r#"
    .section .text.ap_boot,"ax"
    .balign 64
    .global ap_boot, ap_boot_end
ap_boot:
    msr daifset, #0xf
    ldr x1, [x0, #0]
    msr mair_el1, x1
    ldr x1, [x0, #8]
    msr tcr_el1, x1
    ldr x1, [x0, #16]
    msr ttbr0_el1, x1
    isb
    tlbi vmalle1
    dsb nsh
    ldr x1, [x0, #24]
    msr sctlr_el1, x1
    isb
    ldr x1, [x0, #32]
    mov sp, x1
    ldr x2, [x0, #48]
    ldr x0, [x0, #40]
    mrs x3, CurrentEL
    cmp x3, #8
    b.ne 3f
    bl el2_for_el1
    msr sp_el1, x1
    mov x3, #0x3c5
    msr spsr_el2, x3
    msr elr_el2, x2
    eret
3:  br x2

// EL2 set for a kernel at EL1 (100004-PRT-0014), here so that a CPU with its caches off reads it as written: EL1 runs
// AArch64 and nothing traps to EL2; EL1 has the physical counter and timer, and the virtual count is the physical; no
// stage 2; FP and SIMD untrapped; the GICv3 system registers EL1's where the core has them (ICC_SRE_EL2, ICH_HCR_EL2);
// the CPU's own ID registers. Clobbers x9.
el2_for_el1:
    mov x9, #0x80000000
    msr hcr_el2, x9
    mov x9, #3
    msr cnthctl_el2, x9
    msr cntvoff_el2, xzr
    msr vttbr_el2, xzr
    mov x9, #0x33ff
    msr cptr_el2, x9
    msr hstr_el2, xzr
    mrs x9, midr_el1
    msr vpidr_el2, x9
    mrs x9, mpidr_el1
    msr vmpidr_el2, x9
    mrs x9, id_aa64pfr0_el1
    ubfx x9, x9, #24, #4
    cbz x9, 1f
    mrs x9, S3_4_C12_C9_5
    orr x9, x9, #1
    orr x9, x9, #8
    msr S3_4_C12_C9_5, x9
    msr S3_4_C12_C11_0, xzr
1:  isb
    ret

// Reuse EL1's live translation, otherwise install the identity map before any lock or heap access.
// x0 returns the incoming level, x9 and x10 are scratch.
    .global to_el1
to_el1:
    mrs x0, CurrentEL
    lsr x0, x0, #2
    cmp x0, #2
    b.eq 1f
    // Keep the caller's stack even when the loader used SP_EL0. IRQ entry uses SP_EL1.
    mov x9, sp
    msr spsel, #1
    mov sp, x9
    mrs x9, sctlr_el1
    tbnz x9, #0, 4f
    b 2f
1:  mov x10, x30
    bl el2_for_el1
    mov x30, x10
2:  adrp x9, EL1_BOOT_L1
    orr x10, x9, #3
    adrp x9, EL1_BOOT_L0
    str x10, [x9]
    cmp x0, #2
    b.eq 3f
    // Only EL1's MMU-off store bypassed the cache. EL2 can have dirty data here.
    dsb sy
    dc ivac, x9
    ic iallu
3:  dsb sy
    msr ttbr0_el1, x9
    mov x9, #0xff00
    movk x9, #0x44, lsl #16
    msr mair_el1, x9
    mrs x9, id_aa64mmfr0_el1
    and x9, x9, #0xf
    mov x10, #5
    cmp x9, x10
    csel x9, x9, x10, lo
    lsl x9, x9, #32
    mov x10, #0x3510
    movk x10, #0x80, lsl #16
    orr x9, x9, x10
    msr tcr_el1, x9
    isb
    tlbi vmalle1
    dsb nsh
    mov x9, #0xd91d
    movk x9, #0x34d5, lsl #16
    msr sctlr_el1, x9
    isb
    cmp x0, #2
    b.ne 4f
    mov x9, sp
    msr sp_el1, x9
    mov x9, #0x3c5
    msr spsr_el2, x9
    msr elr_el2, x30
    eret
4:  ret
ap_boot_end:
    .previous
"#);

// EL1's early map until mmu::init takes over (100004-PRT-0014), as the kernel's own map treats memory: the
// first GiB device memory, the next 511 normal, in 1 GiB blocks, EL1 only; the root's entry 0 is written on the way.
#[repr(C, align(4096))]
struct BootTable([u64; 512]);
#[no_mangle]
static EL1_BOOT_L1: BootTable = BootTable({ let (mut t, mut i) = ([0; 512], 0); while i < 512 { t[i] = (i as u64) << 30 | 1 << 10 | 1 | if i == 0 { 3 << 53 } else { 1 << 2 | 3 << 8 | 1 << 54 }; i += 1; } t });
#[no_mangle]
static mut EL1_BOOT_L0: BootTable = BootTable([0; 512]);

/// At entry: a boot CPU entered at EL2 goes on at EL1, and the EL it was entered at is kept for the board's line.
pub unsafe fn kernel_level() {
    let el: usize;
    asm!("bl to_el1", out("x0") el, out("x9") _, out("x10") _, out("lr") _);
    super::board::set(&super::board::ENTRY_EL, el);
}
unsafe extern "C" { static ap_boot: u8; static ap_boot_end: u8; }

// Writes the data cache lines of [start, start + len) back to memory, for a CPU that reads it with caches off.
unsafe fn clean(start: usize, len: usize) {
    let mut line = start & !63;
    while line < start + len { asm!("dc cvac, {}", in(reg) line); line += 64; }
    asm!("dsb sy");
}
/// Writes [start, start + len) back and drops its lines: a DMA region mapped uncached elsewhere (100004-KRN-0304).
pub unsafe fn write_back_and_drop(start: usize, len: usize) {
    let mut line = start & !63;
    while line < start + len { asm!("dc civac, {}", in(reg) line); line += 64; }
    asm!("dsb sy");
}

/// Writes the cache lines of [start, start + len) back to memory: the kernel's text on a write-back framebuffer.
pub unsafe fn write_back(start: usize, len: usize) { clean(start, len) }

/// Starts the other CPUs through PSCI CPU_ON and waits until each is online (a second at most each).
pub unsafe fn start(_info: &BootInfo) {
    let (mair, tcr, sctlr): (u64, u64, u64);
    asm!("mrs {}, mair_el1", "mrs {}, tcr_el1", "mrs {}, sctlr_el1", out(reg) mair, out(reg) tcr, out(reg) sctlr);
    let code = core::ptr::addr_of!(ap_boot) as usize;
    clean(code, core::ptr::addr_of!(ap_boot_end) as usize - code);
    for index in 1..COUNT.load(Ordering::Acquire) {
        let Ok(stack) = Region::task(STACK, 16) else { break };
        let top = stack.ptr() as u64 + STACK as u64;
        core::mem::forget(stack);
        let record = &mut *core::ptr::addr_of_mut!(RECORDS[index]);
        *record = Record { mair, tcr, ttbr0: crate::mmu::kernel_root() as u64, sctlr, stack: top, index: index as u64, entry: ap_entry as *const () as u64 };
        clean(record as *const Record as usize, core::mem::size_of::<Record>());
        let affinity = IDS[index].load(Ordering::Relaxed);
        let status = super::acpi::psci(super::acpi::PSCI_CPU_ON, affinity, code as u64, record as *const Record as u64);
        if status != 0 { crate::serial_print("MIND CORE KERNEL: PSCI CPU_ON REFUSED\n"); continue; }
        let deadline = cycles() + super::clock::tsc_hz();
        while !ONLINE[index].load(Ordering::Acquire) && cycles() < deadline { core::hint::spin_loop(); }
        if !ONLINE[index].load(Ordering::Acquire) { crate::serial_print("MIND CORE KERNEL: A CPU DID NOT COME ONLINE\n"); }
    }
}

extern "C" fn ap_entry(index: usize) -> ! {
    unsafe {
        if load().is_err() { halt_here(); }
        crate::interrupts::load();
        ONLINE[index].store(true, Ordering::Release);
    }
    loop { crate::scheduler::idle(); }
}

// SGIs to the other online CPUs: the tick (from the boot CPU's timer), a wake-up, a stop.
// The tick goes only to CPUs that run a task (time slices); an idle CPU sleeps until a wake SGI (issue 171).
pub unsafe fn tick_others() {
    for i in 1..COUNT.load(Ordering::Acquire) {
        if ONLINE[i].load(Ordering::Acquire) && RUNNING[i][0].load(Ordering::Relaxed) != 0 { crate::interrupts::sgi(i, IDS[i].load(Ordering::Relaxed), crate::interrupts::SGI_TICK); }
    }
}
pub unsafe fn wake(index: usize) {
    if ONLINE[index].load(Ordering::Acquire) { crate::interrupts::sgi(index, IDS[index].load(Ordering::Relaxed), crate::interrupts::SGI_WAKE); }
}
pub fn stop_others() {
    let this = id();
    for i in 0..COUNT.load(Ordering::Acquire) {
        if i != this && ONLINE[i].load(Ordering::Acquire) { unsafe { crate::interrupts::sgi(i, IDS[i].load(Ordering::Relaxed), crate::interrupts::SGI_STOP); } }
    }
}

pub fn halt_all() -> ! {
    super::watchdog::stop();
    freeze()
}

/// Every CPU stopped for good, interrupts off; the watchdog, if any, goes on (`halt_all` stops it first).
pub fn freeze() -> ! {
    unsafe { asm!("msr daifset, #0xf"); }
    stop_others();
    loop { unsafe { asm!("wfi"); } }
}

pub fn cycles() -> u64 { super::clock::cycles() }
/// Enters the scheduler from kernel mode, as a system call does.
pub unsafe fn reschedule() { asm!("svc #0"); }
/// Sleeps until an interrupt with interrupts enabled only meanwhile.
pub unsafe fn wait_for_interrupt() { asm!("msr daifclr, #2", "wfi", "msr daifset, #2"); }
pub unsafe fn disable_interrupts() { asm!("msr daifset, #2"); }
pub unsafe fn halt_here() -> ! { asm!("msr daifset, #0xf"); loop { asm!("wfi"); } }
/// Code copied to [start, start + len) reaches the point of unification, where instruction fetch finds it; `code_written`
/// follows (000-KRN-0436). Not needed where the CPU says so (CTR_EL0.IDC); QEMU does not model it.
pub unsafe fn code_copied(start: usize, len: usize) {
    let ctr: usize;
    asm!("mrs {}, ctr_el0", out(reg) ctr);
    if ctr & 1 << 28 != 0 { return; }
    let line = 4 << (ctr >> 16 & 0xF); // DminLine, in words
    for at in (start & !(line - 1)..start + len).step_by(line) { asm!("dc cvau, {}", in(reg) at); }
}
/// Code was written to memory a task will execute (program images, the exit page).
pub fn code_written() { unsafe { asm!("dsb ish", "ic ialluis", "dsb ish", "isb"); } }
/// User thread pointer in TPIDR_EL0, which EL0 may also write directly (650-KRN-0354).
pub fn valid_tls(_pointer: u64) -> bool { true }
pub unsafe fn read_tls() -> u64 { let v: u64; asm!("mrs {}, tpidr_el0", out(reg) v, options(nomem, nostack)); v }
pub unsafe fn write_tls(pointer: u64) { asm!("msr tpidr_el0, {}", in(reg) pointer, options(nomem, nostack)); }

/// What the processor offers programs (BootInfo.cpu_features): RNDR and SHA-256 when ID_AA64ISAR0_EL1 lists them.
pub fn features() -> u64 {
    let isar0: u64; unsafe { asm!("mrs {}, id_aa64isar0_el1", out(reg) isar0); }
    (if isar0 >> 60 != 0 { crate::abi::FEATURE_ENTROPY } else { 0 }) | if isar0 >> 12 & 0xF != 0 { crate::abi::FEATURE_SHA2 } else { 0 }
}
