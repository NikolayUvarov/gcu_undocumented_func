// Temporarily enable only the virtual timer PPI on the matched boot redistributor.
use core::{arch::asm, ptr::{read_volatile, write_volatile}};

const MASK: u32 = 1 << 19;

unsafe fn read(address: usize) -> u32 {
    asm!("dsb sy");
    read_volatile(address as *const u32)
}

unsafe fn write(address: usize) {
    write_volatile(address as *mut u32, MASK);
    asm!("dsb sy", "isb");
}

unsafe fn settled(sgi: usize) -> bool {
    (0..4096).any(|_| read(sgi - 0x10000) & 8 == 0)
}

pub unsafe fn probe(sgi: usize) -> u32 {
    let (daif, timer): (u64, u64);
    asm!("mrs {}, daif", "mrs {}, cntv_ctl_el0", out(reg) daif, out(reg) timer);
    if daif & 0x3c0 != 0x3c0 || timer & 1 != 0 || !settled(sgi) { return 90; }
    let control = read(super::interrupt::DIST);
    if control & (1 << 31) != 0 { return 132; }
    if control & (1 << 4) == 0 { return if control & 3 == 0 { 18 } else { 30 }; }
    let id = read(sgi - 0x10000 + 4);
    if id == 0 || id == u32::MAX { return 150; }
    let initial = read(sgi + 0x100);
    if initial & MASK != 0 || read(sgi + 0x300) & MASK != 0 || read(sgi + 0x200) & 0xffff0000 != 0 {
        return 102;
    }
    write(sgi + 0x100);
    let result = if !settled(sgi) {
        78
    } else {
        let after = read(sgi + 0x100);
        if after == initial | MASK {
            let code = super::pending::observe(sgi);
            match code { 18 => 162, 30 => 168, _ => code }
        } else if after == initial {
            if control & 3 == 0 { 180 } else { 174 }
        } else {
            138
        }
    };
    write(sgi + 0x180);
    if !settled(sgi) || read(sgi + 0x100) != initial || read(sgi + 0x300) & MASK != 0 {
        return 114;
    }
    if read(sgi + 0x200) & MASK != 0 { return 126; }
    result
}

// A latched pulse belongs to the idle line we armed with CPU delivery masked.
pub unsafe fn release(sgi: usize, seen: u32) -> bool {
    if read(sgi + 0x200) & MASK != 0 {
        if seen != MASK || read(sgi + 0x300) & MASK != 0 { return false; }
        write(sgi + 0x280);
    }
    true
}
