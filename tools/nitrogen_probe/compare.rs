// Exercise the EL1 virtual timer comparator without routing its interrupt.
use core::arch::asm;

unsafe fn control() -> u64 {
    let v: u64;
    asm!("isb", "mrs {}, cntv_ctl_el0", out(reg) v, options(nostack));
    v
}

unsafe fn count() -> u64 {
    let v: u64;
    asm!("isb", "mrs {}, cntvct_el0", out(reg) v, options(nostack));
    v
}

pub unsafe fn probe() -> u32 {
    let original = control();
    if original & 1 != 0 { return 36; }
    let (saved, frequency): (u64, u64);
    asm!("mrs {s}, cntv_cval_el0", "mrs {f}, cntfrq_el0", s = out(reg) saved, f = out(reg) frequency);
    if !(100_000..=1_000_000_000).contains(&frequency) { return 48; }
    let step = frequency / 100;
    let mut outcome = 12;
    for _ in 0..2 {
        let start = count();
        let target = start.wrapping_add(step);
        asm!("msr cntv_cval_el0, {v}", "msr cntv_ctl_el0, {c}", "isb", v = in(reg) target, c = in(reg) 3u64);
        if control() & 7 != 3 { outcome = 60; break; }
        let mut fired = false;
        for _ in 0..2_000_000 {
            let state = control() & 7;
            let elapsed = count().wrapping_sub(start);
            if state == 7 && (step..=step * 4).contains(&elapsed) { fired = true; break; }
            if state != 3 || elapsed > step * 4 { break; }
        }
        if !fired { outcome = 72; break; }
    }
    asm!("msr cntv_ctl_el0, {c}", "isb", "msr cntv_cval_el0, {v}", "isb", c = in(reg) original & 3, v = in(reg) saved);
    let value: u64;
    asm!("mrs {}, cntv_cval_el0", out(reg) value);
    if value != saved || control() & 3 != original & 3 { return 84; }
    outcome
}
