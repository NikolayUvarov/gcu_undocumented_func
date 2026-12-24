// The kernel the loader copied, made fit for instruction fetch (205-PRT-0022): out of the data cache on aarch64, and in
// memory the firmware lets run. Free of UEFI so the host tests (tests/boot_fetch_host.rs) check the arithmetic and the order.

/// The data cache line to clean copied code by, from CTR_EL0; None where the CPU needs no clean (IDC, bit 28).
pub fn data_line(ctr: u64) -> Option<usize> {
    if ctr >> 28 & 1 != 0 { None } else { Some(4 << (ctr >> 16 & 0xF)) } // DminLine, in words of 4 bytes
}

/// An address in each line of `line` bytes that [start, start + len) touches.
pub fn lines(start: usize, len: usize, line: usize) -> impl Iterator<Item = usize> {
    (start & !(line - 1)..start + len).step_by(line)
}

/// What the firmware lets the kernel's pages do, for the loader's line. `blocked` reads whether they are kept from
/// running or from being written, None when the firmware does not tell; `clear` asks it to lift that.
pub fn runs(mut blocked: impl FnMut() -> Option<bool>, clear: impl FnOnce() -> bool) -> Result<&'static str, &'static str> {
    let before = blocked();
    if before == Some(false) { return Ok("EXECUTABLE"); }
    if clear() && blocked() != Some(true) { return Ok("MADE EXECUTABLE"); }
    if before.is_none() { Ok("THE FIRMWARE DOES NOT TELL ITS ATTRIBUTES") } else { Err("the firmware keeps its memory from running") }
}

/// Code written to [start, start + len) is what every CPU fetches from here on: cleaned to the point of unification,
/// then the instruction caches emptied (Arm DDI 0487, B2.4.4). QEMU models neither cache.
#[cfg(target_arch = "aarch64")]
pub unsafe fn visible(start: usize, len: usize) {
    use core::arch::asm;
    let ctr: u64;
    asm!("mrs {}, ctr_el0", out(reg) ctr);
    if let Some(line) = data_line(ctr) { for at in lines(start, len, line) { asm!("dc cvau, {}", in(reg) at); } }
    asm!("dsb ish", "ic ialluis", "dsb ish", "isb");
}
/// x86 keeps instruction fetches coherent.
#[cfg(not(target_arch = "aarch64"))]
pub unsafe fn visible(_start: usize, _len: usize) {}
