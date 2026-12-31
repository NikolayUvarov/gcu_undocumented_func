// Observe the virtual timer line twice without enabling delivery or acknowledging an interrupt.
use core::{arch::asm, ptr::read_volatile};

unsafe fn ctl() -> u64 {
    let value: u64;
    asm!("isb", "mrs {}, cntv_ctl_el0", out(reg) value);
    value
}

unsafe fn count() -> u64 {
    let value: u64;
    asm!("isb", "mrs {}, cntvct_el0", out(reg) value);
    value
}

unsafe fn reg(sgi: usize) -> u32 {
    asm!("dsb sy");
    read_volatile((sgi + 0x200) as *const u32) & 0xffff0000
}

pub unsafe fn observe(sgi: usize) -> u32 {
    let original = ctl();
    if original & 1 != 0 { return 96; }
    let (saved, frequency): (u64, u64);
    asm!("mrs {s}, cntv_cval_el0", "mrs {f}, cntfrq_el0", s = out(reg) saved, f = out(reg) frequency);
    if !(100_000..=1_000_000_000).contains(&frequency) { return 96; }
    let before = reg(sgi);
    #[cfg(nitrogen_banked)]
    if before & (1 << 19) != 0 { return if before == (1 << 19) { 108 } else { 114 }; }
    #[cfg(not(nitrogen_banked))]
    if before != 0 { return 108; }
    let mut line = 0;
    let mut result = 12;
    for _ in 0..2 {
        let step = frequency / 100;
        let start = count();
        let deadline = start.wrapping_add(step);
        asm!("msr cntv_cval_el0, {t}", "msr cntv_ctl_el0, {c}", "isb", t = in(reg) deadline, c = in(reg) 1u64);
        let mut fired = false;
        for _ in 0..2_000_000 {
            let state = ctl() & 7;
            let elapsed = count().wrapping_sub(start);
            if state == 5 && elapsed >= step { fired = true; break; }
            if state != 1 || elapsed > step * 4 { break; }
        }
        let mut seen = 0;
        if fired {
            for _ in 0..64 {
                seen = reg(sgi) ^ before;
                if seen != 0 { break; }
            }
        }
        asm!("msr cntv_ctl_el0, xzr", "isb");
        #[cfg(nitrogen_ppi)]
        if !super::ppi::release(sgi, seen) { result = 120; break; }
        if !(0..65536).any(|_| reg(sgi) == before) {
            result = if cfg!(nitrogen_banked) && seen == (1 << 19) && reg(sgi) == before | seen { 132 } else { 120 };
            break;
        }
        if seen & before != 0 { result = 144; break; }
        if !fired { result = 42; break; }
        if seen == 0 {
            let enabled = read_volatile((sgi + 0x100) as *const u32);
            result = if enabled & (1 << 19) == 0 { 54 } else { 66 };
            break;
        }
        if seen.count_ones() != 1 || (line != 0 && line != seen) { result = 144; break; }
        line = seen;
    }
    asm!("msr cntv_cval_el0, {v}", "msr cntv_ctl_el0, {c}", "isb", v = in(reg) saved, c = in(reg) original & 3);
    let actual: u64;
    asm!("mrs {}, cntv_cval_el0", out(reg) actual);
    if actual != saved || ctl() & 3 != original & 3 { return 156; }
    if result != 12 { return result; }
    match line { 0x0008_0000 => 12, 0x0800_0000 => 18, _ => 30 }
}
