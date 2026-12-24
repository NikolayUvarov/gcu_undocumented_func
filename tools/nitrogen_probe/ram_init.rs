// The virt fixture and the one-CPU handset trial run as the only task in RAM (100005-MOB-0083).
#![no_std]
#![no_main]
#[path = "../../common/abi.rs"] mod abi;
use abi::{SyscallMailbox, StatHeader, StatCpu, StatMemory};
use core::{arch::asm, mem::size_of};

unsafe fn call(m: *mut SyscallMailbox, number: usize, a: usize, b: usize, len: usize) {
    m.write_volatile(SyscallMailbox { syscall_num: number, arg1: a, arg2: b, result: 0, msg: [len, 0, 0, 0] });
    asm!("svc #0", options(nostack));
}

fn log(m: *mut SyscallMailbox, message: &[u8]) {
    unsafe { call(m, abi::SYSCALL_LOG, message.as_ptr() as usize, message.len(), 0); }
}

#[repr(C)]
struct Table<T, const N: usize>(StatHeader, [T; N]);

fn stat<T: Default + Copy, const N: usize>(m: *mut SyscallMailbox, class: usize) -> Table<T, N> {
    let mut table = Table(StatHeader::default(), [T::default(); N]);
    unsafe { call(m, abi::SYSCALL_STAT, class, core::ptr::addr_of_mut!(table) as usize, size_of::<Table<T, N>>()); }
    table
}

#[cfg(not(ram_trial))]
#[no_mangle]
#[link_section = ".text._start"]
pub extern "C" fn _start(_: &abi::BootInfo, m: *mut SyscallMailbox) -> ! {
    unsafe { call(m, abi::SYSCALL_PLATFORM_CAP, abi::PLATFORM_PRIVILEGE, abi::CAP_KIND_OBSERVE, 0); }
    let mem = stat::<StatMemory, 1>(m, abi::STAT_MEMORY);
    let cpus = stat::<StatCpu, 4>(m, abi::STAT_CPUS);
    if mem.0.count == 1 && mem.1[0].frames == 16 << 20 && mem.1[0].arena == 16 << 20 {
        log(m, b"RAM INIT: FRAME POOL 16 MIB, HEAP 16 MIB\n");
    }
    if cpus.0.count == cpus.0.total && cpus.1.iter().filter(|c| c.online != 0).count() == cpus.0.total as usize {
        match cpus.0.total {
            1 => log(m, b"RAM INIT: ONE CPU ONLINE\n"),
            4 => log(m, b"RAM INIT: FOUR CPUS ONLINE\n"),
            _ => (),
        }
    }
    loop { core::hint::spin_loop() }
}

#[cfg(ram_trial)]
mod handset {
    use super::*;

    // Seconds from EL0 entry. A refused restart leaves the kernel's 57 s trial deadline in effect.
    const BAD_STAT: u64 = 33;
    const CHECKED: u64 = 39;
    const NO_TICK: u64 = 45;
    const BAD_WAIT: u64 = 51;
    const NS: u64 = 1_000_000_000;

    fn counter() -> u64 {
        let now: u64;
        unsafe { asm!("isb", "mrs {}, cntvct_el0", out(reg) now, options(nostack)); }
        now
    }

    // Keep the actual checks and calls addressable for QEMU controls on the packaged ELF.
    #[no_mangle]
    #[inline(never)]
    extern "C" fn ram_grant(m: *mut SyscallMailbox, kind: usize) -> bool {
        unsafe {
            call(m, abi::SYSCALL_PLATFORM_CAP, abi::PLATFORM_PRIVILEGE, kind, 0);
            m.read_volatile().result < abi::ERR_FIRST
        }
    }

    fn one<T: Default + Copy>(m: *mut SyscallMailbox, class: usize) -> Option<T> {
        let Table(h, [record]) = stat::<T, 1>(m, class);
        let count = unsafe { m.read_volatile().result };
        (count == 1 && h.version == abi::STAT_VERSION && h.record_size as usize == size_of::<T>()
            && h.count == 1 && h.total == 1).then_some(record)
    }

    #[no_mangle]
    #[inline(never)]
    extern "C" fn ram_memory(mem: &StatMemory) -> bool {
        mem.frames == 16 << 20 && mem.arena == 16 << 20
    }

    // Neither WAIT nor the trial deadline can wake us if the boot CPU's timer never fires.
    #[no_mangle]
    #[inline(never)]
    extern "C" fn ram_tick_probe(m: *mut SyscallMailbox, start: u64, hz: u64) -> u64 {
        let ticks = || one::<StatCpu>(m, abi::STAT_CPUS).filter(|c| c.online == 1).map(|c| c.ticks);
        let Some(first) = ticks() else { return BAD_STAT };
        while counter().wrapping_sub(start) < hz {
            let Some(next) = ticks() else { return BAD_STAT };
            if next < first { return BAD_STAT; }
            if next > first && counter().wrapping_sub(start) < hz { return 0; }
            core::hint::spin_loop();
        }
        NO_TICK
    }

    // Bracket each CLOCK read so the agreement check allows for time spent inside the call.
    struct Sample { before: u64, ns: u64, after: u64 }

    fn clock(m: *mut SyscallMailbox, hz: u64) -> Option<Sample> {
        let before = counter();
        unsafe { call(m, abi::SYSCALL_CLOCK, 0, 0, 0); }
        let after = counter();
        let reply = unsafe { m.read_volatile() };
        (reply.result < abi::ERR_FIRST && reply.msg[2] as u64 == hz && reply.arg2 as u64 == (NS / hz).max(1))
            .then_some(Sample { before, ns: reply.result as u64, after })
    }

    #[no_mangle]
    #[inline(never)]
    extern "C" fn ram_wait(m: *mut SyscallMailbox, ms: u64) -> u64 {
        unsafe {
            call(m, abi::SYSCALL_WAIT, ms as usize, 0, 0);
            m.read_volatile().result as u64
        }
    }

    fn checked_wait(m: *mut SyscallMailbox, hz: u64, ms: u64) -> bool {
        let Some(a) = clock(m, hz) else { return false };
        let slept_at = ram_wait(m, ms);
        let Some(b) = clock(m, hz) else { return false };
        let Some(ns) = b.ns.checked_sub(a.ns) else { return false };
        let inner = b.before.wrapping_sub(a.after);
        let outer = b.after.wrapping_sub(a.before);
        // CLOCK rounds both timestamps down. Their difference can round either way by less than one ns.
        (a.ns / 1_000_000..=b.ns / 1_000_000).contains(&slept_at)
            && (ms * 1_000_000..=(ms + 50) * 1_000_000).contains(&ns)
            && inner <= outer && inner >= (ms * hz).div_ceil(1000) && outer <= (ms + 50) * hz / 1000
            && (inner * NS / hz..=(outer * NS).div_ceil(hz)).contains(&ns)
    }

    fn exercise(m: *mut SyscallMailbox, start: u64, hz: u64) -> u64 {
        if !ram_grant(m, abi::CAP_KIND_RESTART) { ram_refused(m); }
        if !ram_grant(m, abi::CAP_KIND_OBSERVE) { return BAD_STAT; }
        let Some(mem) = one::<StatMemory>(m, abi::STAT_MEMORY) else { return BAD_STAT };
        if !ram_memory(&mem) { return BAD_STAT; }
        let failure = ram_tick_probe(m, counter(), hz);
        if failure != 0 { return failure; }
        for _ in 0..100 {
            if !checked_wait(m, hz, 100) { return BAD_WAIT; }
        }
        loop {
            let left = (CHECKED * hz).saturating_sub(counter().wrapping_sub(start));
            if left == 0 { return CHECKED; }
            let ms = (left * 1000).div_ceil(hz).min(100);
            if !checked_wait(m, hz, ms) { return BAD_WAIT; }
        }
    }

    #[no_mangle]
    #[inline(never)]
    extern "C" fn ram_refused(m: *mut SyscallMailbox) -> ! {
        log(m, b"RAM INIT: RESTART REFUSED, AWAITING TRIAL DEADLINE\n");
        loop { core::hint::spin_loop(); }
    }

    #[no_mangle]
    #[inline(never)]
    extern "C" fn ram_restart(m: *mut SyscallMailbox, seconds: u64) -> ! {
        log(m, match seconds {
            BAD_STAT => b"RAM INIT: INVALID STAT, REQUESTING RESTART AT 33 S\n",
            CHECKED => b"RAM INIT: REQUESTING RESTART AT 39 S\n",
            NO_TICK => b"RAM INIT: NO TICK, REQUESTING RESTART AT 45 S\n",
            _ => b"RAM INIT: WAIT OR CLOCK ERROR, REQUESTING RESTART AT 51 S\n",
        });
        unsafe { call(m, abi::SYSCALL_REBOOT, 0, 0, 0); }
        ram_refused(m)
    }

    #[no_mangle]
    #[link_section = ".text._start"]
    pub extern "C" fn _start(info: &abi::BootInfo, m: *mut SyscallMailbox) -> ! {
        let start = counter();
        let hz: u64;
        unsafe { asm!("mrs {}, cntfrq_el0", out(reg) hz, options(nostack)); }
        assert!(hz != 0 && hz <= u32::MAX as u64 && info.abi_version == abi::ABI_VERSION);
        let seconds = exercise(m, start, hz);
        // On failure the tick or WAIT itself may be broken. Only the raw counter times the return.
        while counter().wrapping_sub(start) < seconds * hz { core::hint::spin_loop(); }
        ram_restart(m, seconds)
    }
}

#[panic_handler]
fn panic(_: &core::panic::PanicInfo) -> ! {
    // A fault in the handset's only task takes the ordinary trial restart.
    #[cfg(ram_trial)] unsafe { asm!("udf #0", options(noreturn)); }
    #[cfg(not(ram_trial))] loop { core::hint::spin_loop() }
}
