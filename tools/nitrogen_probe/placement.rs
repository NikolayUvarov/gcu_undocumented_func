// The kernel bytes are data. No branch, function pointer or stack comes from them.
use core::{arch::asm, ptr, slice};
#[path = "../../bootloader/src/elf_reloc.rs"]
mod elf_reloc;
#[allow(dead_code)]
#[path = "../../libmind/src/sha256.rs"]
mod sha256;
include!(env!("NITROGEN_LAYOUT"));

#[link_section = ".kernel"]
#[used]
static mut IMAGE: [u8; SIZE] = *include_bytes!(env!("NITROGEN_IMAGE"));

fn word(image: &[u8], at: usize) -> u64 {
    u64::from_le_bytes(image[at..at + 8].try_into().unwrap())
}

fn relocated(image: &[u8], base: u64) -> bool {
    (RELA..RELA + BYTES).step_by(24).all(|at| {
        let target = word(image, at) as usize;
        let offset = word(image, at + 16);
        word(image, at + 8) == 1027 && target <= SIZE - 8 && offset <= SIZE as u64 &&
            word(image, target) == base + offset
    })
}

pub unsafe fn probe(start: u64, stack_top: u64) -> u32 {
    let data = ptr::addr_of_mut!(IMAGE).cast::<u8>();
    let base = data as u64;
    if base & 4095 != 0 || base <= start || base.checked_add(SIZE as u64)
        .is_none_or(|end| end > stack_top.saturating_sub(16384) || end > 1 << 32) { return 36; }
    let image = unsafe { slice::from_raw_parts_mut(data, SIZE) };
    let result = if sha256::digest(image) != HASH { 36 }
        else if elf_reloc::apply(image, 0, base, DYNAMIC, DYNAMIC_LEN).is_err() { 48 }
        else if !relocated(image, base) { 60 }
        else { 12 };
    for byte in image { unsafe { ptr::write_volatile(byte, 0) } }
    unsafe { asm!("dsb sy") }
    if (0..SIZE).any(|i| unsafe { data.add(i).read_volatile() } != 0) { return 72; }
    result
}
