use crate::{abi::BootInfo, memory::Region, paging};
use core::arch::{asm, global_asm};
use core::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};

// xAPIC addresses IDs 0..=254 (255 is broadcast): the hardware's limit without x2APIC (issue 171).
pub const MAX: usize = 255;
// CPU index of each APIC ID.
static INDEX: [core::sync::atomic::AtomicU8; 256] = [const { core::sync::atomic::AtomicU8::new(0) }; 256];
pub static COUNT: AtomicUsize = AtomicUsize::new(1);
static LAPIC: AtomicUsize = AtomicUsize::new(0xfee00000);
// The firmware left the local APIC in x2APIC mode: its registers are MSRs, its ID 32 bits (211-PRT-0002).
static X2APIC: AtomicBool = AtomicBool::new(false);
pub static ONLINE: [AtomicBool; MAX] = [const { AtomicBool::new(false) }; MAX];
pub static TICKS: [AtomicU64; MAX] = [const { AtomicU64::new(0) }; MAX];
// Each CPU's CR0 once it started (000-KRN-0220): the hardware report shows whether CD and NW were cleared.
pub static CR0: [AtomicU64; MAX] = [const { AtomicU64::new(0) }; MAX];
pub fn read_cr0() -> u64 { let v: u64; unsafe { asm!("mov {}, cr0", out(reg) v, options(nomem, nostack)); } v }
// PID and name (16 bytes) of the task running on each CPU, 0 when idle: read by the panic handler without locks.
pub static RUNNING: [[AtomicU64; 3]; MAX] = [const { [const { AtomicU64::new(0) }; 3] }; MAX];

#[repr(C, align(16))]
struct Cpu {
    gdt: [u64; 7],
    tss: [u8; 104],
    idle_stack: usize,
    apic_id: u32,
}
static mut CPUS: [Cpu; MAX] = [const {
    Cpu {
        gdt: [0; 7],
        tss: [0; 104],
        idle_stack: 0,
        apic_id: 0,
    }
}; MAX];

unsafe fn cpu(index: usize) -> *mut Cpu {
    core::ptr::addr_of_mut!(CPUS).cast::<Cpu>().add(index)
}

/// Whether the local APICs run in x2APIC mode (211-PRT-0002).
pub fn x2apic() -> bool { X2APIC.load(Ordering::Relaxed) }

pub fn id() -> usize {
    let apic = unsafe { if X2APIC.load(Ordering::Relaxed) { read(0x20) } else { read(0x20) >> 24 } } as usize;
    INDEX[apic & 255].load(Ordering::Relaxed) as usize
}
pub fn apic_id(index: usize) -> u32 {
    unsafe { (*cpu(index)).apic_id }
}
unsafe fn rdmsr(msr: u32) -> u64 { let (lo, hi): (u32, u32); asm!("rdmsr", in("ecx") msr, out("eax") lo, out("edx") hi); (hi as u64) << 32 | lo as u64 }
unsafe fn wrmsr(msr: u32, value: u64) { asm!("wrmsr", in("ecx") msr, in("eax") value as u32, in("edx") (value >> 32) as u32); }
// A local APIC register by its xAPIC offset: memory, or in x2APIC mode the MSR 0x800 + offset / 16.
pub unsafe fn read(register: usize) -> u32 {
    if X2APIC.load(Ordering::Relaxed) { return rdmsr(0x800 + register as u32 / 16) as u32; }
    core::ptr::read_volatile((LAPIC.load(Ordering::Relaxed) + register) as *const u32)
}
pub unsafe fn write(register: usize, value: u32) {
    if X2APIC.load(Ordering::Relaxed) { return wrmsr(0x800 + register as u32 / 16, value as u64); }
    core::ptr::write_volatile(
        (LAPIC.load(Ordering::Relaxed) + register) as *mut u32,
        value,
    );
    let _ = read(0x20);
}
pub unsafe fn eoi() {
    write(0xb0, 0);
}

// The boot CPU first, then the other enabled processors of the MADT (or the bootloader's list without one).
fn processors(info: &BootInfo) -> ([u32; MAX], usize) {
    let mut ids = [0u32; MAX];
    ids[0] = core::arch::x86_64::__cpuid(1).ebx >> 24;
    let mut count = 1;
    let madt = super::acpi::CPU_COUNT.load(Ordering::Acquire);
    let listed = |i: usize| if madt > 0 { super::acpi::CPUS[i].load(Ordering::Relaxed) } else { info.apic_ids[i] };
    for i in 0..if madt > 0 { madt } else { info.cpu_count.min(info.apic_ids.len()) } {
        let id = listed(i);
        if id < 255 && !ids[..count].contains(&id) && count < MAX { ids[count] = id; count += 1; }
    }
    (ids, count)
}

pub unsafe fn prepare(info: &BootInfo) -> Result<(), &'static str> {
    CR0[0].store(read_cr0(), Ordering::Relaxed); // the BSP's, its boot map active (000-KRN-0220)
    let saved = crate::context::saved_state();
    let _ = core::fmt::Write::write_fmt(&mut crate::PanicSerial, format_args!("MIND CORE KERNEL: VECTOR STATE: {}, XCR0 {:#X}, {} BYTES A TASK\n",
        if saved == 0 { "FXSAVE" } else { "XSAVE" }, saved, crate::context::area()));
    let _ = core::fmt::Write::write_fmt(&mut crate::PanicSerial, format_args!("MIND CORE KERNEL: PROTECTION: {}\n", crate::mmu::protection_names()));
    let (ids, count) = processors(info);
    COUNT.store(count, Ordering::Release);
    // Test-only: what many PCs' firmware does, x2APIC on before the kernel starts.
    #[cfg(feature = "x2apic-test")]
    if core::arch::x86_64::__cpuid(1).ecx & (1 << 21) != 0 { wrmsr(0x1b, rdmsr(0x1b) | 1 << 10); }
    let base = rdmsr(0x1b);
    if base & 1 << 10 != 0 {
        X2APIC.store(true, Ordering::Release);
    } else {
        assert_eq!(base >> 32, 0, "LAPIC must be below 4 GiB");
        LAPIC.store((base as usize) & 0xfffff000, Ordering::Release);
    }
    for i in 0..count {
        let c = &mut *cpu(i);
        c.apic_id = ids[i];
        INDEX[ids[i] as usize].store(i as u8, Ordering::Relaxed);
        c.gdt = [
            0,
            0x00af9a000000ffff,
            0x00cf92000000ffff,
            0x00cff2000000ffff,
            0x00affa000000ffff,
            0,
            0,
        ];
        // Stacks from the frame pool: 160 KiB a CPU would take a large part of the arena with many CPUs (issue 171).
        let stack = Region::task(64 * 1024, 16)?;
        core::ptr::write_unaligned(
            c.tss.as_mut_ptr().add(4).cast::<u64>(),
            stack.ptr() as u64 + 64 * 1024,
        );
        core::mem::forget(stack);
        // Each IST entry saves one vector area as large as the enabled components need (174-KRN-0037).
        let ist_size = (16 * 1024 + crate::context::size()).div_ceil(4096) * 4096;
        for ist in 0..2 {
            let stack = Region::task(ist_size, 16)?;
            core::ptr::write_unaligned(
                c.tss.as_mut_ptr().add(36 + ist * 8).cast::<u64>(),
                (stack.ptr() as usize + ist_size) as u64,
            );
            core::mem::forget(stack);
        }
        core::ptr::write_unaligned(c.tss.as_mut_ptr().add(102).cast::<u16>(), 104);
        let base = c.tss.as_ptr() as u64;
        c.gdt[5] = 103 | ((base & 0xffffff) << 16) | (0x89 << 40) | (((base >> 24) & 255) << 56);
        c.gdt[6] = base >> 32;
        let stack = Region::task(64 * 1024, 16)?;
        c.idle_stack = stack.ptr() as usize + stack.len() - 8;
        core::mem::forget(stack);
    }
    load(0);
    lapic_init(true);
    ONLINE[0].store(true, Ordering::Release);
    Ok(())
}

pub unsafe fn load(index: usize) {
    #[repr(C, packed)]
    struct Pointer {
        limit: u16,
        base: u64,
    }
    let c = &*cpu(index);
    let pointer = Pointer {
        limit: 55,
        base: c.gdt.as_ptr() as u64,
    };
    asm!("lgdt [{}]", in(reg) &pointer);
    asm!("push 8", "lea rax, [rip + 2f]", "push rax", "retfq", "2:",
         "mov ax, 0x10", "mov ds, ax", "mov es, ax", "mov ss, ax",
         "xor eax, eax", "mov fs, ax", "mov gs, ax", out("rax") _);
    asm!("ltr ax", in("ax") 0x28u16);
    for msr in [0xc0000100u32, 0xc0000101, 0xc0000102] {
        asm!("wrmsr", in("ecx") msr, in("eax") 0u32, in("edx") 0u32);
    }
}

pub unsafe fn lapic_init(bsp: bool) {
    // Enabled, then in x2APIC mode like the boot CPU: the architecture allows no step from disabled to x2APIC.
    wrmsr(0x1b, rdmsr(0x1b) | 1 << 11);
    if X2APIC.load(Ordering::Acquire) { wrmsr(0x1b, rdmsr(0x1b) | 1 << 10); }
    write(0x80, 0); // TPR: accept all priorities.
    write(0xf0, 0x1ff); // enabled, spurious vector 255
    for register in [0x320, 0x330, 0x340, 0x360, 0x370] {
        write(register, 1 << 16);
    }
    write(0x350, if bsp { 7 << 8 } else { 1 << 16 }); // BSP PIC via ExtINT
    eoi();
}

// The LAPIC timer divided by 16 (211-PRT-0003): periodic on the tick vector, or a masked one-shot count to measure it.
pub unsafe fn lapic_timer(initial: u32, periodic: bool) {
    write(0x3e0, 3);
    write(0x320, if periodic { 1 << 17 | 0x20 } else { 1 << 16 | 0x20 });
    write(0x380, initial);
}
pub unsafe fn lapic_timer_count() -> u32 { read(0x390) }

pub unsafe fn ipi(target: u32, command: u32) {
    // x2APIC: one write of the ICR, the 32-bit destination above the command; there is no delivery status to wait for.
    if X2APIC.load(Ordering::Relaxed) { return crate::interrupts::without(|| wrmsr(0x830, (target as u64) << 32 | command as u64)); }
    crate::interrupts::without(|| {
        for _ in 0..1_000_000 {
            if read(0x300) & (1 << 12) == 0 {
                write(0x310, target << 24);
                write(0x300, command);
                return;
            }
            core::hint::spin_loop();
        }
        panic!("LAPIC IPI timeout");
    });
}

// The tick goes only to CPUs that run a task (time slices); an idle CPU sleeps until a wake IPI (issue 171).
pub unsafe fn tick_others() {
    for i in 1..COUNT.load(Ordering::Acquire) {
        if ONLINE[i].load(Ordering::Acquire) && RUNNING[i][0].load(Ordering::Relaxed) != 0 {
            ipi(apic_id(i), 0x30);
        }
    }
}

// Wakes an idle CPU that has a task ready to run (otherwise it would wait for its next timer tick).
pub unsafe fn wake(index: usize) {
    if ONLINE[index].load(Ordering::Acquire) { ipi(apic_id(index), 0x32); }
}

// Sends the halt IPI to every other online CPU.
pub fn stop_others() {
    let this = id();
    for i in 0..COUNT.load(Ordering::Acquire) {
        if i != this && ONLINE[i].load(Ordering::Acquire) {
            unsafe { ipi(apic_id(i), 0x31); }
        }
    }
}

pub fn halt_all() -> ! {
    super::watchdog::stop();
    freeze()
}

/// Every CPU stopped for good, interrupts off; the watchdog, if any, goes on (`halt_all` stops it first).
pub fn freeze() -> ! {
    unsafe {
        asm!("cli");
        stop_others();
        loop {
            asm!("hlt");
        }
    }
}

fn delay(ms: u64) {
    let start = crate::interrupts::milliseconds();
    while crate::interrupts::milliseconds().wrapping_sub(start) < ms {
        unsafe {
            asm!("sti", "hlt");
        }
    }
}

// Position independent real-mode bootstrap, copied to a UEFI-reserved page.
// Only label differences are assembled; runtime physical addresses are patched.
global_asm!(
    r#"
    .section .text.ap_boot,"ax"
    .code16
    .global ap_boot_start, ap_boot_end, ap_boot_gdt, ap_boot_gdtr, ap_boot_far
    .global ap_boot_cr3, ap_boot_stack, ap_boot_index, ap_boot_entry, ap_boot_long
ap_boot_start:
    cli
    cld
    mov ax, cs
    mov ds, ax
    .set gdtr_offset, ap_boot_gdtr - ap_boot_start
    .set cr3_offset, ap_boot_cr3 - ap_boot_start
    lgdt [gdtr_offset]
    mov eax, [cr3_offset]
    mov cr3, eax
    mov eax, cr4
    or eax, 0x620
    mov cr4, eax
    mov ecx, 0xc0000080
    rdmsr
    or eax, 0x900
    wrmsr
    mov eax, cr0
    and eax, 0xfffffff3
    or eax, 0x80010003
    mov cr0, eax
    .byte 0x66, 0xff, 0x2e
    .word ap_boot_far - ap_boot_start
    .code64
ap_boot_long:
    mov ax, 0x10
    mov ds, ax
    mov es, ax
    mov ss, ax
    mov rsp, [rip + ap_boot_stack]
    mov rdi, [rip + ap_boot_index]
    mov rax, [rip + ap_boot_entry]
    jmp rax
    .balign 8
ap_boot_gdt:
    .quad 0, 0x00af9a000000ffff, 0x00cf92000000ffff
ap_boot_gdtr:
    .word 23
    .long 0
ap_boot_far:
    .long 0
    .word 8
ap_boot_cr3:
    .quad 0
ap_boot_stack:
    .quad 0
ap_boot_index:
    .quad 0
ap_boot_entry:
    .quad 0
ap_boot_end:
    .previous
"#
);
unsafe extern "C" {
    static ap_boot_start: u8;
    static ap_boot_end: u8;
    static ap_boot_gdt: u8;
    static ap_boot_gdtr: u8;
    static ap_boot_far: u8;
    static ap_boot_cr3: u8;
    static ap_boot_stack: u8;
    static ap_boot_index: u8;
    static ap_boot_entry: u8;
    static ap_boot_long: u8;
}

pub unsafe fn start(info: &BootInfo) {
    let source = core::ptr::addr_of!(ap_boot_start) as usize;
    let size = core::ptr::addr_of!(ap_boot_end) as usize - source;
    assert!(size < 4096 && info.ap_trampoline < 0x100000);
    let base = info.ap_trampoline;
    core::ptr::copy_nonoverlapping(source as *const u8, base as *mut u8, size);
    let target = |symbol: *const u8| base + symbol as usize - source;
    ((target(core::ptr::addr_of!(ap_boot_gdtr)) + 2) as *mut u32)
        .write_unaligned(target(core::ptr::addr_of!(ap_boot_gdt)) as u32);
    (target(core::ptr::addr_of!(ap_boot_far)) as *mut u32)
        .write_unaligned(target(core::ptr::addr_of!(ap_boot_long)) as u32);
    (target(core::ptr::addr_of!(ap_boot_cr3)) as *mut u64)
        .write_unaligned(paging::kernel_root() as u64);
    (target(core::ptr::addr_of!(ap_boot_entry)) as *mut u64)
        .write_unaligned(ap_entry as *const () as u64);
    for i in 1..COUNT.load(Ordering::Acquire) {
        (target(core::ptr::addr_of!(ap_boot_stack)) as *mut u64)
            .write_unaligned((*cpu(i)).idle_stack as u64);
        (target(core::ptr::addr_of!(ap_boot_index)) as *mut u64).write_unaligned(i as u64);
        ipi(apic_id(i), 0xc500);
        delay(10);
        // The level de-assert INIT has no x2APIC form.
        if !X2APIC.load(Ordering::Relaxed) { ipi(apic_id(i), 0x8500); }
        delay(10);
        ipi(apic_id(i), 0x600 | (base >> 12) as u32);
        delay(10);
        if !ONLINE[i].load(Ordering::Acquire) {
            ipi(apic_id(i), 0x600 | (base >> 12) as u32);
        }
        // A processor the MADT lists that does not start stays offline; the others still start.
        let start = crate::interrupts::milliseconds();
        while !ONLINE[i].load(Ordering::Acquire) && crate::interrupts::milliseconds() - start < 1000 { delay(10); }
        if !ONLINE[i].load(Ordering::Acquire) { crate::serial_print("MIND CORE KERNEL: A CPU DID NOT START\n"); }
    }
}

extern "C" fn ap_entry(index: usize) -> ! {
    unsafe {
        crate::mmu::enable_protection(false);
        CR0[index].store(read_cr0(), Ordering::Relaxed);
        load(index);
        crate::interrupts::load();
        lapic_init(false);
        ONLINE[index].store(true, Ordering::Release);
        asm!("sti");
    }
    loop {
        crate::scheduler::idle();
    }
}

// Processor operations the generic kernel uses.

/// The cycle counter (RDTSC).
pub fn cycles() -> u64 { unsafe { core::arch::x86_64::_rdtsc() } }
/// The address of the last page fault (CR2).
pub unsafe fn fault_address() -> u64 { let address: u64; asm!("mov {}, cr2", out(reg) address); address }
/// Enters the scheduler from kernel mode, as a system call does.
pub unsafe fn reschedule() { asm!("int 0x80"); }
/// Writes the cache lines of [start, start + len) back to memory: the kernel's text on a write-back framebuffer.
pub unsafe fn write_back(start: usize, len: usize) {
    let mut line = start & !63;
    while line < start + len { asm!("clflush [{}]", in(reg) line); line += 64; }
    asm!("mfence");
}
pub unsafe fn write_back_and_drop(start: usize, len: usize) { write_back(start, len) } // CLFLUSH drops the lines too
/// Sleeps until an interrupt with interrupts enabled only meanwhile.
pub unsafe fn wait_for_interrupt() { asm!("sti", "hlt", "cli"); }
pub unsafe fn disable_interrupts() { asm!("cli"); }
/// The kernel's privilege level at entry: ring 0 already on x86 (aarch64 leaves EL2, 100004-PRT-0014).
pub unsafe fn kernel_level() {}
/// Stops this CPU for good.
pub unsafe fn halt_here() -> ! { asm!("cli"); loop { asm!("hlt"); } }

/// What the processor offers programs (BootInfo.cpu_features).
pub fn features() -> u64 {
    let entropy = if core::arch::x86_64::__cpuid(1).ecx & (1 << 30) != 0 { crate::abi::FEATURE_ENTROPY } else { 0 };
    let saved = crate::context::saved_state();
    let has = |group: u64, feature: u64| if group != 0 && saved & group == group { feature } else { 0 };
    entropy | has(0b110, crate::abi::FEATURE_AVX) | has(crate::mmu::AVX512, crate::abi::FEATURE_AVX512) | has(crate::mmu::AMX, crate::abi::FEATURE_AMX)
}
/// Code was written to memory a task will execute: x86 keeps instruction fetches coherent.
pub fn code_written() {}
pub unsafe fn code_copied(_start: usize, _len: usize) {}
/// Whether `pointer` is a canonical user-half address for IA32_FS_BASE (650-KRN-0354).
pub fn valid_tls(pointer: u64) -> bool { pointer >> 47 == 0 }
pub unsafe fn read_tls() -> u64 { rdmsr(0xc000_0100) }
pub unsafe fn write_tls(pointer: u64) { wrmsr(0xc000_0100, pointer); }
