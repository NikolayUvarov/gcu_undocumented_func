// Read only the identification, affinity and sleep fields at the checked board addresses.
use core::{arch::asm, ptr::read_volatile};

pub(super) const DIST: usize = 0x17a0_0000;
const REDIST: usize = 0x17b0_0000;
const REGION: usize = 0x10_0000;

pub unsafe fn probe() -> u32 {
    let (features, affinity, frequency): (u64, u64, u64);
    asm!("mrs {f}, id_aa64pfr0_el1", "mrs {a}, mpidr_el1", "mrs {t}, cntfrq_el0",
         f = out(reg) features, a = out(reg) affinity, t = out(reg) frequency);
    if (features >> 24) & 15 == 0 || affinity & 0xff_00ff_ffff != 0 || frequency == 0 { return 36; }
    let d = read_volatile((DIST + 4) as *const u32);
    if d == u32::MAX || d & 31 == 0 { return 48; }
    let mut offset = 0;
    while offset + 0x20000 <= REGION {
        let page = REDIST + offset;
        let ty = read_volatile((page + 8) as *const u64);
        if ty == u64::MAX { break; }
        if ty >> 32 == 0 {
            let waker = read_volatile((page + 0x14) as *const u32);
            if waker & 6 != 0 { return 72; }
            let sre: u64;
            asm!("mrs {}, icc_sre_el1", out(reg) sre);
            if sre & 1 == 0 { return 84; }
            #[cfg(nitrogen_ppi)]
            return super::ppi::probe(page + 0x10000);
            #[cfg(nitrogen_banked)]
            {
                let control = read_volatile(DIST as *const u32);
                if control & 0x80000013 != 0 { return 90; }
                let result = super::pending::observe(DIST);
                return if read_volatile(DIST as *const u32) == control { result } else { 102 };
            }
            #[cfg(all(nitrogen_pending, not(any(nitrogen_ppi, nitrogen_banked))))]
            return super::pending::observe(page + 0x10000);
            #[cfg(not(nitrogen_pending))]
            return 12;
        }
        if ty & 16 != 0 { break; }
        offset += if ty & 2 != 0 { 0x40000 } else { 0x20000 };
    }
    60
}
