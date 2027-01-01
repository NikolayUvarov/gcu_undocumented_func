#![allow(dead_code)]
extern crate alloc;
#[path = "../common/abi.rs"]
mod abi;
#[path = "../dzen-clock/src/cycle.rs"]
mod dzen_cycle;
use dzen_cycle as cycle;
#[path = "../dzen-clock/src/face.rs"]
mod dzen_face;
use dzen_face as face;
#[path = "../common/font.rs"]
mod font;
#[path = "../dzen-clock/src/view.rs"]
mod dzen_view;
#[path = "../kernel/src/elf.rs"]
mod elf;
#[path = "../bootloader/src/elf_reloc.rs"]
mod elf_reloc;
#[path = "../libmind/src/request_note.rs"]
mod request_note;
#[path = "../libmind/src/elf_note.rs"]
mod elf_note;
#[path = "../kernel/src/memory.rs"]
mod memory;
// The kernel's context switch is not built on the host: what paging.rs reads of it.
mod context {
    pub static XSAVE: core::sync::atomic::AtomicBool = core::sync::atomic::AtomicBool::new(false);
    pub static XCR0: core::sync::atomic::AtomicU64 = core::sync::atomic::AtomicU64::new(0);
    pub fn set_area(_: usize) {}
    pub fn area() -> usize { 1024 }
}
// The kernel's frame pool is not set up on the host: task memory comes from the allocator.
mod frames {
    pub fn ready() -> bool { false }
    pub fn allocate(_: core::alloc::Layout) -> Option<core::ptr::NonNull<u8>> { None }
    pub fn allocate_unzeroed(_: core::alloc::Layout) -> Option<core::ptr::NonNull<u8>> { None }
    pub fn allocate_below(_: core::alloc::Layout, _: u64) -> Option<core::ptr::NonNull<u8>> { None }
    pub unsafe fn free(_: core::ptr::NonNull<u8>, _: core::alloc::Layout) {}
    pub fn owns(_: *const u8) -> bool { false }
}
#[path = "../kernel/src/paging.rs"]
mod paging;
#[path = "../kernel/src/arch/x86_64/mmu.rs"]
mod mmu;
#[path = "../libmind/src/idl/codec.rs"]
mod codec;
#[path = "../kernel/src/cap_table.rs"]
mod cap_table;
#[path = "../kernel/src/task_state.rs"]
mod task_state;
#[path = "../kernel/src/user_heap.rs"]
mod user_heap;
#[path = "../kernel/src/task_table.rs"]
mod task_table;

fn phys(kind: u32, start: u64, end: u64) -> abi::StatPhys {
    assert_eq!(start % 4096, 0);
    assert_eq!(end % 4096, 0);
    abi::StatPhys { kind, index: 0, start, pages: (end - start) / 4096 }
}

// 000-KRN-0233: a task's screen kept read-only after a copy; its first write gives it back, the kernel's write is noted.
#[test]
fn a_kept_range_is_read_only_until_written() {
    use paging::{Space, PAGE, USER_SCREEN};
    let screen = memory::Region::new(2 * PAGE, PAGE).unwrap();
    let physical = screen.ptr() as usize;
    let mut space = Space::new().unwrap();
    space.map(USER_SCREEN, physical, 2 * PAGE, true, false).unwrap();
    space.keep(USER_SCREEN, 2 * PAGE);
    assert!(space.unwritten());
    // STAT VMAP shows what the task may do: read and write.
    let mut regions = Vec::new();
    space.regions(|start, size, w, x, d| regions.push((start, size, w, x, d)));
    assert_eq!(regions, [(USER_SCREEN, 2 * PAGE, true, false, false)]);
    assert!(!space.written(USER_SCREEN - 1) && space.unwritten());
    assert!(space.written(USER_SCREEN + PAGE + 8) && !space.unwritten());
    space.keep(USER_SCREEN, 2 * PAGE);
    assert_eq!(space.writable(USER_SCREEN + 4), Some(physical + 4));
    assert!(!space.unwritten());
}

#[test]
fn realtek_probe_mapping_accepts_only_present_uncached_identity_leaves() {
    let pdpt = memory::Region::new(4096, 4096).unwrap();
    let pd = memory::Region::new(4096, 4096).unwrap();
    let pt = memory::Region::new(4096, 4096).unwrap();
    let physical = 0xfce0_0040u64;
    unsafe {
        let root = pdpt.ptr() as *mut u64;
        let directory = pd.ptr() as *mut u64;
        let leaves = pt.ptr() as *mut u64;
        let pde = directory.add((physical >> 21 & 511) as usize);
        let pte = leaves.add((physical >> 12 & 511) as usize);
        let valid = || mmu::identity_device_u32_in(root, physical);
        assert!(!valid(), "absent PDPT entry");
        root.add(3).write(pd.ptr() as u64 | 3);
        assert!(!valid(), "absent PDE");
        pde.write(0xfce0_0083);
        assert!(!valid(), "large write-back leaf");
        pde.write(0xfce0_009b);
        assert!(valid(), "large UC identity leaf");
        pde.write(0xfcc0_009b);
        assert!(!valid(), "large non-identity mapping");
        pde.write(pt.ptr() as u64 | 3);
        assert!(!valid(), "absent PTE");
        pte.write(0xfce0_0003);
        assert!(!valid(), "small write-back leaf");
        pte.write(0xfce0_001b);
        assert!(valid(), "small UC identity leaf");
        pte.write(0xfce0_101b);
        assert!(!valid(), "small non-identity mapping");
        assert!(!mmu::identity_device_u32_in(root, physical + 1));
        assert!(!mmu::identity_device_u32_in(root, 1 << 32));
        assert!(!mmu::identity_device_u32_in(root, u64::MAX - 3));
        root.add(3).write(0xc000_009b);
        assert!(!valid(), "unexpected 1 GiB leaf is not dereferenced as a table");
    }
}

#[test]
fn identity_cache_keeps_ryzen_loader_ram_write_back_above_three_gib() {
    // Adjacent types and addresses from the Ryzen report; the 64 MiB kernel arena is inside the loader-data range.
    let map = [
        phys(2, 0xC68F_B000, 0xC6D0_B000),
        phys(7, 0xA20_F000, 0xC20A_B000),
        phys(4, 0xC68F_6000, 0xC68F_B000),
        phys(2, 0xC20A_B000, 0xC68F_6000),
        phys(4, 0xC6D0_B000, 0xCA8F_C000),
    ];
    for address in (0xC200_0000..0xC6E0_0000).step_by(0x20_0000) {
        let (entry, table) = mmu::identity_region(&map, address).unwrap();
        assert!(table.is_none(), "adjacent RAM descriptors cover this whole region");
        assert_eq!(entry, address | 0x83, "RAM at {address:x} must use PAT entry 0, supervisor writable");
    }
}

#[test]
fn identity_cache_splits_ram_mmio_and_unknown_pages_in_one_large_region() {
    let start = 0xC800_0000;
    let map = [
        phys(7, start, start + 7 * 4096),
        phys(11, start + 7 * 4096, start + 8 * 4096),
        phys(2, start + 9 * 4096, start + 0x20_0000),
    ];
    let (entry, table) = mmu::identity_region(&map, start).unwrap();
    let table = table.expect("a 4 KiB table is required at a RAM/device boundary");
    assert_eq!(entry, table.ptr() as u64 | 3, "the table itself is cached and supervisor-only");
    let leaves = unsafe { core::slice::from_raw_parts(table.ptr() as *const u64, 512) };
    for (page, &leaf) in leaves.iter().enumerate() {
        let cache = if matches!(page, 7 | 8) { 0x18 } else { 0 };
        assert_eq!(leaf, (start + page as u64 * 4096) | 3 | cache, "page {page}");
    }
}

#[test]
fn identity_cache_never_assumes_low_addresses_are_ram() {
    for start in [0, 0x8000_0000, 0xC000_0000, 0xFEE0_0000] {
        for kind in [0, 8, 11, 12, 13, 14, u32::MAX] {
            let (entry, table) = mmu::identity_region(&[phys(kind, start, start + 0x20_0000)], start).unwrap();
            assert!(table.is_none());
            assert_eq!(entry, start | 0x9B, "kind {kind} at {start:x}");
        }
        let (entry, table) = mmu::identity_region(&[], start).unwrap();
        assert!(table.is_none());
        assert_eq!(entry, start | 0x9B, "an absent descriptor is not RAM");
    }
}

#[test]
fn identity_cache_reserved_overlap_stays_uncached_regardless_of_descriptor_order() {
    let start = 0xC800_0000;
    let mut map = [phys(2, start, start + 0x20_0000), phys(0, start + 4096, start + 8192)];
    for _ in 0..2 {
        let (_, table) = mmu::identity_region(&map, start).unwrap();
        let table = table.unwrap();
        let leaves = unsafe { core::slice::from_raw_parts(table.ptr() as *const u64, 512) };
        assert_eq!(leaves[0], start | 3);
        assert_eq!(leaves[1], (start + 4096) | 0x1B);
        assert_eq!(leaves[2], (start + 8192) | 3);
        map.reverse();
    }
}

#[test]
fn identity_cache_device_remap_changes_large_and_small_leaves_not_table_pointer() {
    let start = 0xC800_0000;
    let (mut entry, table) = mmu::identity_region(&[phys(2, start, start + 0x20_0000)], start).unwrap();
    assert!(table.is_none());
    unsafe { mmu::uncache_identity(&mut entry, start as usize); }
    assert_eq!(entry, start | 0x9B);
    let (mut entry, table) = mmu::identity_region(&[phys(2, start, start + 4096)], start).unwrap();
    let table = table.unwrap();
    let pointer = entry;
    unsafe { mmu::uncache_identity(&mut entry, start as usize); }
    assert_eq!(entry, pointer, "PCD/PWT on a table pointer do not change the memory type of its leaves");
    let leaves = unsafe { core::slice::from_raw_parts(table.ptr() as *const u64, 512) };
    for (page, &leaf) in leaves.iter().enumerate() {
        assert_eq!(leaf, (start + page as u64 * 4096) | 0x1B);
    }
}

#[test]
fn real_program_instances_have_fresh_bss_and_rebased_private_pointers() {
    for file in [
        "usb_root/app.elf",
        "usb_root/app2.elf",
        "usb_root/clock.elf",
        "usb_root/dzen-clock.elf",
    ] {
        let data = std::fs::read(file).unwrap();
        let image = elf::Image::parse(&data).unwrap();
        let mut first = vec![0xaa; image.size];
        let mut second = vec![0xbb; image.size];
        assert_eq!(image.load(&mut first, 0x100000).unwrap(), 0x100000);
        assert_eq!(image.load(&mut second, 0x200000).unwrap(), 0x200000);
        let phoff = u64::from_le_bytes(data[32..40].try_into().unwrap()) as usize;
        let count = u16::from_le_bytes(data[56..58].try_into().unwrap()) as usize;
        for p in data[phoff..phoff + count * 56].chunks_exact(56) {
            if u32::from_le_bytes(p[0..4].try_into().unwrap()) != 1 {
                continue;
            }
            let address = u64::from_le_bytes(p[16..24].try_into().unwrap()) as usize;
            let filesz = u64::from_le_bytes(p[32..40].try_into().unwrap()) as usize;
            let memsz = u64::from_le_bytes(p[40..48].try_into().unwrap()) as usize;
            assert!(first[address + filesz..address + memsz]
                .iter()
                .all(|b| *b == 0));
            assert!(second[address + filesz..address + memsz]
                .iter()
                .all(|b| *b == 0));
            if memsz > filesz {
                first[address + filesz] = 123;
                assert_eq!(second[address + filesz], 0);
            }
        }
        // GOT/function pointer relocations must point into the matching copy.
        let mut relocated = 0;
        for offset in (0..image.size.saturating_sub(7)).step_by(8) {
            let a = u64::from_le_bytes(first[offset..offset + 8].try_into().unwrap());
            let b = u64::from_le_bytes(second[offset..offset + 8].try_into().unwrap());
            if (0x100000..0x100000 + image.size as u64).contains(&a) && b == a + 0x100000 {
                relocated += 1;
            }
        }
        if file.ends_with("/app.elf") {
            assert!(relocated > 0, "app must exercise GOT relocation");
        }
    }
}

#[test]
fn an_image_up_to_image_max_is_taken_and_the_windows_lie_above_it() {
    // 262-KRN-0292: app.elf's last segment grown by a .bss to just under IMAGE_MAX loads; past it, the kernel refuses.
    let data = std::fs::read("usb_root/app.elf").unwrap();
    let grown = |to: usize| {
        let mut elf = data.clone();
        let (offset, count) = (u64::from_le_bytes(elf[32..40].try_into().unwrap()) as usize, u16::from_le_bytes(elf[56..58].try_into().unwrap()) as usize);
        let last = (0..count).map(|i| offset + i * 56).filter(|&p| u32::from_le_bytes(elf[p..p + 4].try_into().unwrap()) == 1)
            .max_by_key(|&p| u64::from_le_bytes(elf[p + 16..p + 24].try_into().unwrap())).unwrap();
        let address = u64::from_le_bytes(elf[last + 16..last + 24].try_into().unwrap()) as usize & !4095;
        elf[last + 40..last + 48].copy_from_slice(&((to - address) as u64).to_le_bytes());
        elf
    };
    let near = grown(abi::IMAGE_MAX - 4096);
    let image = elf::Image::parse(&near).unwrap();
    assert!(image.size > 8 << 20 && image.size <= abi::IMAGE_MAX, "{}", image.size);
    let mut memory = vec![0xaa; image.size];
    assert_eq!(image.load(&mut memory, 0x100000).unwrap() - 0x100000, u64::from_le_bytes(data[24..32].try_into().unwrap()) as usize);
    assert!(memory[image.size - 4096..].iter().all(|&b| b == 0), "the .bss ends zeroed");
    assert_eq!(elf::Image::parse(&grown(abi::IMAGE_MAX + 4096)).err(), Some("ELF IMAGE ABOVE 512 MIB"));
    // The image's window, then an unmapped page, the stack (up to STACK_MAX_BYTES), the screen, the task's pages and the heap.
    use paging::*;
    assert_eq!(USER_STACK, USER_IMAGE + abi::IMAGE_MAX + PAGE);
    assert!(USER_STACK + abi::STACK_MAX_BYTES <= USER_SCREEN && USER_SCREEN + (32 << 20) <= USER_INFO);
    assert!(USER_MAILBOX + PAGE <= USER_EXIT && USER_EXIT + PAGE <= USER_HEAP && USER_HEAP + (510 << 30) < USER_END);
}

#[test]
fn rejects_corrupt_headers_segments_and_entries_without_panicking() {
    let data = std::fs::read("usb_root/app.elf").unwrap();
    for length in [0, 1, 7, 63, 64, 100] {
        assert!(elf::Image::parse(&data[..length]).is_err());
    }
    for (offset, value) in [(16, 2u8), (18, 1), (54, 0), (4, 1)] {
        let mut bad = data.clone();
        bad[offset] = value;
        assert!(elf::Image::parse(&bad).is_err());
    }
    for offset in [24, 32, 64 + 8, 64 + 16, 64 + 32, 64 + 40] {
        let mut bad = data.clone();
        bad[offset..offset + 8].fill(255);
        assert!(elf::Image::parse(&bad).is_err());
    }
    let image = elf::Image::parse(&data).unwrap();
    assert!(image.load(&mut [0; 16], 0x100000).is_err());
}

#[test]
fn pt_tls_accepts_one_aligned_segment_and_refuses_second_or_misaligned() {
    // 650-KRN-0354: one PT_TLS segment gives TlsTemplate; a second, bad alignment or unloaded template is refused.
    let data = std::fs::read("usb_root/app.elf").unwrap();
    let base_img = elf::Image::parse(&data).unwrap();
    assert_eq!(base_img.tls(paging::USER_IMAGE), abi::TlsTemplate::default());
    let add_phdrs = |extra: &[[u8; 56]]| {
        let mut out = data.clone();
        let phoff = u64::from_le_bytes(out[32..40].try_into().unwrap()) as usize;
        let count = u16::from_le_bytes([out[56], out[57]]) as usize;
        let new_off = out.len().next_multiple_of(8);
        out.resize(new_off, 0);
        out.extend_from_slice(&data[phoff..phoff + count * 56]);
        for p in extra { out.extend_from_slice(p); }
        out[32..40].copy_from_slice(&(new_off as u64).to_le_bytes());
        out[56..58].copy_from_slice(&((count + extra.len()) as u16).to_le_bytes());
        out
    };
    let phoff = u64::from_le_bytes(data[32..40].try_into().unwrap()) as usize;
    let count = u16::from_le_bytes([data[56], data[57]]) as usize;
    let load = (0..count).map(|i| &data[phoff + i * 56..phoff + (i + 1) * 56])
        .find(|p| u32::from_le_bytes(p[0..4].try_into().unwrap()) == 1 && u64::from_le_bytes(p[32..40].try_into().unwrap()) >= 64).unwrap();
    let (l_off, l_vaddr) = (u64::from_le_bytes(load[8..16].try_into().unwrap()), u64::from_le_bytes(load[16..24].try_into().unwrap()));
    let mk_tls = |off: u64, vaddr: u64, filesz: u64, memsz: u64, align: u64| {
        let mut p = [0u8; 56];
        p[0..4].copy_from_slice(&7u32.to_le_bytes());
        p[4..8].copy_from_slice(&4u32.to_le_bytes());
        p[8..16].copy_from_slice(&off.to_le_bytes());
        p[16..24].copy_from_slice(&vaddr.to_le_bytes());
        p[32..40].copy_from_slice(&filesz.to_le_bytes());
        p[40..48].copy_from_slice(&memsz.to_le_bytes());
        p[48..56].copy_from_slice(&align.to_le_bytes());
        p
    };
    let one = add_phdrs(&[mk_tls(l_off, l_vaddr, 32, 96, 64)]);
    let parsed = elf::Image::parse(&one).unwrap();
    let tmpl = parsed.tls(paging::USER_IMAGE);
    assert_eq!((tmpl.filesz, tmpl.memsz, tmpl.align), (32, 96, 64));
    assert!(tmpl.vaddr >= paging::USER_IMAGE as u64);
    assert_eq!(elf::Image::parse(&add_phdrs(&[mk_tls(l_off, l_vaddr, 16, 32, 8), mk_tls(l_off, l_vaddr, 16, 32, 8)])).err(),
        Some("MULTIPLE ELF PT_TLS SEGMENTS"));
    for bad_align in [0u64, 3, 6, 8192] {
        assert_eq!(elf::Image::parse(&add_phdrs(&[mk_tls(l_off, l_vaddr, 16, 32, bad_align)])).err(),
            Some("INVALID ELF PT_TLS ALIGNMENT"));
    }
    assert_eq!(elf::Image::parse(&add_phdrs(&[mk_tls(l_off, l_vaddr + 3, 16, 32, 16)])).err(),
        Some("INVALID ELF PT_TLS SEGMENT"));
    assert_eq!(elf::Image::parse(&add_phdrs(&[mk_tls(l_off, 0x3FFF_0000, 16, 32, 16)])).err(),
        Some("ELF PT_TLS TEMPLATE NOT IN LOADED SEGMENT"));
}

#[test]
fn the_stack_is_what_pt_gnu_stack_asks_within_its_bounds() {
    // 262-KRN-0164: no PT_GNU_STACK gives the least; memstack asks 4 MiB; whole pages; more than the most is refused.
    assert_eq!(elf::Image::parse(&std::fs::read("usb_root/app.elf").unwrap()).unwrap().stack, abi::STACK_MIN_BYTES);
    let data = std::fs::read("usb_root/memstack.elf").unwrap();
    assert_eq!(elf::Image::parse(&data).unwrap().stack, 4 << 20);
    let (table, count) = (u64::from_le_bytes(data[32..40].try_into().unwrap()) as usize, u16::from_le_bytes([data[56], data[57]]) as usize);
    let header = (0..count).map(|i| table + i * 56).find(|&at| data[at..at + 4] == 0x6474_e551u32.to_le_bytes()).unwrap();
    for (asked, stack) in [(0, Some(abi::STACK_MIN_BYTES)), (5000, Some(abi::STACK_MIN_BYTES)), ((1 << 20) + 1, Some((1 << 20) + 4096)),
                           (abi::STACK_MAX_BYTES, Some(abi::STACK_MAX_BYTES)), (abi::STACK_MAX_BYTES + 1, None), (usize::MAX, None)] {
        let mut changed = data.clone();
        changed[header + 40..header + 48].copy_from_slice(&(asked as u64).to_le_bytes());
        assert_eq!(elf::Image::parse(&changed).ok().map(|image| image.stack), stack, "{asked}");
    }
}

#[test]
fn input_event_words_round_trip() {
    let word = abi::input_event(0x1E, abi::KEY_CHAR, abi::MOD_SHIFT | abi::MOD_CTRL, true, 'Ж' as u32);
    assert_eq!((abi::event_byte(word), abi::event_key(word), abi::event_mods(word), abi::event_pressed(word), abi::event_char(word)), (0x1E, abi::KEY_CHAR, 3, true, 'Ж' as u32));
    let release = abi::input_event(0, abi::KEY_F1 + 11, 0, false, 0);
    assert_eq!((abi::event_byte(release), abi::event_key(release), abi::event_pressed(release), abi::event_char(release)), (0, abi::KEY_F1 + 11, false, 0));
    assert_eq!(abi::event_char(abi::input_event(0, abi::KEY_CHAR, 0, true, 0x10FFFF)), 0x10FFFF);
}

#[test]
fn idl_codec_round_trips_and_rejects_malformed_payloads() {
    use codec::{List, Reader, Text, Wire, Writer};
    let mut buffer = [0u8; 64];
    let mut w = Writer::new(&mut buffer);
    codec::encode_str::<8>("путь", &mut w).unwrap();
    codec::encode_slice::<u16, 3>(&[1, 2, 3], &mut w).unwrap();
    true.encode(&mut w).unwrap();
    0x0102_0304_0506_0708u64.encode(&mut w).unwrap();
    let length = w.len();
    assert_eq!(length, 2 + 8 + 2 + 6 + 1 + 8);
    let mut r = Reader::new(&buffer[..length]);
    assert_eq!(Text::<8>::decode(&mut r).unwrap().as_str(), "путь");
    assert_eq!(List::<u16, 3>::decode(&mut r).unwrap().as_slice(), &[1, 2, 3]);
    assert!(bool::decode(&mut r).unwrap());
    assert_eq!(u64::decode(&mut r), Some(0x0102_0304_0506_0708));
    assert!(r.done());
    // Bounds are checked on both sides.
    let mut w = Writer::new(&mut buffer);
    assert!(codec::encode_str::<3>("long", &mut w).is_none());
    assert!(codec::encode_slice::<u8, 2>(&[1, 2, 3], &mut w).is_none());
    assert!(Text::<4>::new("toolong").is_none());
    let malformed: [&[u8]; 5] = [
        &[5, 0, b'a', b'b'],         // length beyond the payload
        &[9, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0], // length beyond the declared bound (8)
        &[2, 0, 0xC3, 0x28],         // invalid UTF-8
        &[],                         // missing length
        &[1, 0, 0xFF],               // invalid UTF-8 (lone byte)
    ];
    for payload in malformed { assert!(Text::<8>::decode(&mut Reader::new(payload)).is_none(), "{:?}", payload); }
    assert!(bool::decode(&mut Reader::new(&[2])).is_none());
    assert!(List::<u8, 2>::decode(&mut Reader::new(&[3, 0, 1, 2, 3])).is_none());
    let mut r = Reader::new(&[1, 0, b'x', 7]);
    assert!(Text::<8>::decode(&mut r).is_some() && !r.done(), "trailing bytes are visible to the caller");
    assert_eq!(<List<Text<16>, 64> as Wire>::MAX, 2 + 64 * 18);
}

#[test]
fn pixels_reach_every_framebuffer_format() {
    use abi::{pixel_to_device, PIXEL_BGR, PIXEL_BITMASK, PIXEL_RGB};
    let orange = 0x00FF_8000;
    assert_eq!(pixel_to_device(orange, PIXEL_BGR, [0; 3]), 0x00FF_8000);
    assert_eq!(pixel_to_device(orange, PIXEL_RGB, [0; 3]), 0x0000_80FF);
    // 8-bit channels at the BGR positions give the same word; 10-bit channels (2:10:10:10) are scaled.
    assert_eq!(pixel_to_device(orange, PIXEL_BITMASK, [0xFF_0000, 0xFF00, 0xFF]), 0x00FF_8000);
    assert_eq!(pixel_to_device(0x00FF_0001, PIXEL_BITMASK, [0x3FF0_0000, 0xF_FC00, 0x3FF]), 0x3FC0_0004);
    // A 5:6:5 layout keeps the high bits of each channel.
    assert_eq!(pixel_to_device(0x00FF_FFFF, PIXEL_BITMASK, [0xF800, 0x07E0, 0x001F]), 0xFFFF);
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Held { Page(usize), Other }
impl cap_table::Names for Held { fn memory(&self) -> bool { matches!(self, Held::Page(_)) } }

#[test]
fn a_capability_table_gives_every_entry_that_names_memory_whatever_was_set_before() {
    // The walks that decide whether memory is still in use see what this gives and nothing else.
    let mut seed = 0x9e37_79b9_7f4a_7c15u64;
    let mut random = move || { seed ^= seed << 13; seed ^= seed >> 7; seed ^= seed << 17; seed as usize };
    let mut table = cap_table::Caps::new_in(std::alloc::Global);
    assert!(table.naming_memory().next().is_none());
    assert!(table.grow(8));
    for step in 0..20_000 {
        if table.len() < 64 && random() % 500 == 0 { let more = table.len(); assert!(table.grow(more)); }
        let index = random() % table.len();
        table.set(index, match random() % 4 { 0 | 1 => None, 2 => Some(Held::Page(step)), _ => Some(Held::Other) });
        let given: Vec<Held> = table.naming_memory().copied().collect();
        let there: Vec<Held> = table.iter().flatten().copied().filter(|c| matches!(c, Held::Page(_))).collect();
        assert_eq!(given, there, "step {step}");
    }
}

fn picked(mine: &[usize], current: usize, ready: &impl Fn(usize) -> bool) -> usize {
    let mut pick = task_state::Pick::after(current);
    for &slot in mine { if ready(slot) { pick.offer(slot); } }
    pick.slot()
}

#[test]
fn round_robin_over_a_cpus_slots_picks_as_over_the_whole_table() {
    // 171-KRN-0009: select picks among one CPU's sorted slots (Pick) what the pass over every slot picked (next_by).
    let mut seed = 0x2545_f491_4f6c_dd1du64;
    let mut random = move || { seed ^= seed << 13; seed ^= seed >> 7; seed ^= seed << 17; seed };
    for _ in 0..2000 {
        let len = 1 + (random() % 96) as usize;
        let cpu_of: Vec<u64> = (0..len).map(|_| random() % 4).collect();
        let ready: Vec<bool> = (0..len).map(|slot| slot != 0 && random() % 3 == 0).collect();
        let cpu = random() % 4;
        let mine: Vec<usize> = (1..len).filter(|&slot| cpu_of[slot] == cpu).collect();
        let current = (random() % len as u64) as usize;
        let on_cpu = |slot: usize| slot < len && cpu_of[slot] == cpu && ready[slot];
        assert_eq!(picked(&mine, current, &on_cpu), task_state::next_by(len, current, on_cpu), "{len} {current}");
        // A cursor past the table (it shrank since) starts from the first slot.
        assert_eq!(picked(&mine, len + 5, &on_cpu), mine.iter().copied().find(|&slot| on_cpu(slot)).unwrap_or(0));
    }
}

#[test]
fn a_task_slot_kept_across_a_shrink_reads_as_empty() {
    // A client waiting for a reply in the second chunk ends; its chunk goes; the server's reply then looks at its slot.
    let mut table: task_table::Table<String> = task_table::Table::new();
    assert!(table.grow());
    let client = task_table::CHUNK + 2;
    table[client] = Some("client".into());
    assert_eq!(table.len(), 2 * task_table::CHUNK);
    table.shrink();
    assert_eq!(table.len(), 2 * task_table::CHUNK, "a chunk with a task stays");
    table[client] = None;
    table.shrink();
    assert_eq!(table.len(), task_table::CHUNK, "the empty chunk at the end goes");
    assert!(table[client].is_none(), "the slot past the end reads as empty, not a panic");
    assert!(table[client].as_mut().is_none());
    table[client] = Some("lost".into());
    assert!(table[client].is_none(), "nothing written past the end stays");
    assert!(table[1].is_none());
    table[1] = Some("first".into());
    table.shrink();
    assert_eq!((table.len(), table[1].as_deref()), (task_table::CHUNK, Some("first")), "the first chunk is kept");
}

#[test]
fn absolute_pointer_events_carry_horizontal_steps() {
    // 211-KRN-0150: across steps from -8 to 7 in an absolute event, the rest unchanged; an older event reads 0.
    use abi::*;
    for across in -8..=7 {
        let event = pointer_absolute_scroll(POINTER_LEFT, 4095, 17, -3, across);
        assert_eq!((pointer_absolute_fields(event), pointer_across(event)), (Some((POINTER_LEFT, 4095, 17, -3)), across));
    }
    assert_eq!(pointer_absolute_scroll(0, 1, 2, 0, 99), pointer_absolute_scroll(0, 1, 2, 0, 7), "clamped");
    let older = pointer_absolute(POINTER_RIGHT, 100, 200, 5);
    assert_eq!((pointer_across(older), event_byte(older)), (0, 0));
    assert_eq!(pointer_across(pointer_scroll(0, 1, 1, 0, -4)), -4, "a relative event as before");
}

#[test]
fn application_slots_are_distinct_fixed_and_launchers_reach_the_new_ones() {
    // 211-KRN-0058: SLOT_SHELL and SLOT_CLIPBOARD below SLOT_DYNAMIC, each named slot once, the loader's own kept.
    use abi::*;
    let named = [SLOT_INIT, SLOT_RTC, SLOT_VFS, SLOT_AUDIO, SLOT_LOADER, SLOT_TTS, SLOT_FILE, SLOT_WINDOW, SLOT_CONSOLE,
        SLOT_SYSINFO, SLOT_LIFECYCLE, SLOT_LOG, SLOT_AUTHORITY, SLOT_KEYBOARD, SLOT_DISPLAY, SLOT_NET, SLOT_SOCKET,
        SLOT_NETWORK, SLOT_NETPOLICY, SLOT_TLS, SLOT_WINDOWS, SLOT_WINDOW_MANAGER, SLOT_GPIO, SLOT_CAMERA, SLOT_BLOCKSTORE,
        SLOT_BLOCKSTORE_READ, SLOT_FIRMWARE, SLOT_PARSE, SLOT_TPM, SLOT_SHELL, SLOT_CLIPBOARD, SLOT_BATTERY, SLOT_WIFI, SLOT_SSH, SLOT_UPDATE, SLOT_MODE, SLOT_COMMANDS, SLOT_APPS, SLOT_OWN, SLOT_SECRETS, SLOT_NN, SLOT_STOREFS, SLOT_RECOVER, SLOT_PASSPHRASE, SLOT_EFFECTOR, SLOT_INSTALL, SLOT_UPDATE_READ, SLOT_BENCH, SLOT_MICROPHONE];
    let mut seen = std::collections::BTreeSet::new();
    for slot in named {
        assert!((1..SLOT_DYNAMIC).contains(&slot), "slot {} is not a fixed one", slot);
        assert!(seen.insert(slot), "slot {} is named twice", slot);
    }
    assert_eq!(seen.len(), SLOT_DYNAMIC - 1, "every fixed application slot has one name");
    assert_eq!([SLOT_SHELL, SLOT_CLIPBOARD, SLOT_BATTERY, SLOT_WIFI, SLOT_SSH, SLOT_UPDATE, SLOT_MODE, SLOT_COMMANDS, SLOT_APPS, SLOT_OWN, SLOT_SECRETS, SLOT_NN, SLOT_STOREFS, SLOT_RECOVER, SLOT_PASSPHRASE, SLOT_EFFECTOR, SLOT_INSTALL, SLOT_UPDATE_READ, SLOT_BENCH, SLOT_MICROPHONE],
        [30, 31, 32, 33, 34, 35, 36, 37, 38, 39, 40, 41, 42, 43, 44, 45, 46, 47, 48, 49]);
    assert_eq!((SLOT_DYNAMIC, ABI_VERSION), (50, 60));
    assert_eq!(SPAWN_CHARGED, 32);
    assert_eq!(SPAWN_CHARGED & (SPAWN_SERVICE | SPAWN_SCREEN | SPAWN_FOREGROUND | SPAWN_TEXT | SPAWN_WORKERS), 0);
    assert!(SPAWN_CHARGED <= 0xFF);
    // 262-KRN-0178: the shell lends nnd's client, badged for each start, to a program's SLOT_NN.
    for slot in [SLOT_SHELL, SLOT_CLIPBOARD, SLOT_PARSE, SLOT_CAMERA, SLOT_WINDOW, SLOT_BATTERY, SLOT_WIFI, SLOT_NET, SLOT_SSH, SLOT_NN, SLOT_STOREFS, SLOT_RECOVER, SLOT_UPDATE_READ, SLOT_BENCH, SLOT_MICROPHONE] { assert!(LAUNCH_SLOTS.contains(&slot), "a launcher may fill {}", slot); }
    assert!(!LAUNCH_SLOTS.contains(&SLOT_UPDATE), "the updater's client is the shell's alone; programs get the reading one (100003-KRN-0291)");
    assert!(!LAUNCH_SLOTS.contains(&SLOT_MODE), "the mode client is the shell's alone");
    assert!(!LAUNCH_SLOTS.contains(&SLOT_PASSPHRASE), "the passphrase's client is the shell's alone (308-KRN-0205)");
    assert!(!LAUNCH_SLOTS.contains(&SLOT_EFFECTOR), "the Effector gateway's owner client is the shell's alone (801-KRN-0246)");
    assert!(!LAUNCH_SLOTS.contains(&SLOT_INSTALL), "the installer's client is the shell's alone (352-KRN-0269)");
    assert!(!LAUNCH_SLOTS.contains(&SLOT_COMMANDS), "the shell's own command endpoint is no program's");
    assert!(!LAUNCH_SLOTS.contains(&SLOT_APPS), "the gateway's scope of data/apps/ is no program's (750-KRN-0169)");
    assert!(!LAUNCH_SLOTS.contains(&SLOT_OWN), "a program's own directory is the loader's to give (000-KRN-0170)");
    assert!(!LAUNCH_SLOTS.contains(&SLOT_SECRETS), "a program's secrets client is the loader's to give (000-KRN-0182)");
    for slot in [SLOT_RTC, SLOT_VFS, SLOT_AUDIO, SLOT_LOADER, SLOT_TTS] { assert!(!LAUNCH_SLOTS.contains(&slot), "{} stays the loader's", slot); }
    assert!(LAUNCH_SLOTS.iter().all(|&slot| slot < SLOT_DYNAMIC));
    assert!(CAP_SLOTS - SLOT_DYNAMIC >= 64, "dynamic slots left in the initial capability space");
}

#[test]
fn a_linux_programs_interpreter_is_named_and_no_header_outside_the_image_is_followed() {
    let image = |kind: u32, at: u64, len: u64, name: &[u8]| {
        let mut b = vec![0u8; 120];
        b[..5].copy_from_slice(b"\x7fELF\x02");
        b[0x20..0x28].copy_from_slice(&64u64.to_le_bytes());
        b[0x36..0x38].copy_from_slice(&56u16.to_le_bytes());
        b[0x38..0x3a].copy_from_slice(&1u16.to_le_bytes());
        b[64..68].copy_from_slice(&kind.to_le_bytes());
        b[72..80].copy_from_slice(&at.to_le_bytes());
        b[96..104].copy_from_slice(&len.to_le_bytes());
        b.extend_from_slice(name);
        b
    };
    let path = b"/lib/ld-linux-aarch64.so.1\0";
    let linux = image(3, 120, path.len() as u64, path);
    assert_eq!(elf_note::elf_interpreter(&linux), Some("/lib/ld-linux-aarch64.so.1"));
    assert_eq!(elf_note::elf_interpreter(&image(4, 120, path.len() as u64, path)), None);
    for (at, len) in [(u64::MAX, 27), (120, u64::MAX), (120, 28), (121, 27), (120, 0)] {
        assert_eq!(elf_note::elf_interpreter(&image(3, at, len, path)), None, "{at} {len}");
    }
    assert_eq!(elf_note::elf_interpreter(&image(3, 120, 5, b"/a\x1bb\0")), None); // no control byte reaches the log
    for cut in 0..linux.len() { assert_eq!(elf_note::elf_interpreter(&linux[..cut]), None, "{cut}"); }
    let mut far = linux.clone();
    far[0x20..0x28].copy_from_slice(&u64::MAX.to_le_bytes());
    assert_eq!(elf_note::elf_interpreter(&far), None);
}

#[test]
fn elf_pt_note_requests_and_streaming_sections_scale_past_64_sections_and_refuse_malformed() {
    // 262-KRN-0356: PT_NOTE `.mind_request` works with > 64 section headers and > 4 KiB `.shstrtab`, while malformed or legacy notes fail.
    fn slice_reader(buf: &[u8]) -> impl FnMut(usize, &mut [u8]) -> usize + '_ {
        move |off, out| {
            if off >= buf.len() { return 0; }
            let n = out.len().min(buf.len() - off);
            out[..n].copy_from_slice(&buf[off..off + n]);
            n
        }
    }
    let build_synthetic = |note_bytes: Option<&[u8]>, legacy_section: bool, extra_sections: usize| -> Vec<u8> {
        let mut elf = vec![0u8; 64];
        elf[..7].copy_from_slice(b"\x7fELF\x02\x01\x01");
        elf[16..18].copy_from_slice(&3u16.to_le_bytes());
        elf[18..20].copy_from_slice(&62u16.to_le_bytes());
        elf[20..24].copy_from_slice(&1u32.to_le_bytes());
        elf[52..54].copy_from_slice(&64u16.to_le_bytes());
        elf[54..56].copy_from_slice(&56u16.to_le_bytes());
        elf[58..60].copy_from_slice(&64u16.to_le_bytes());

        let mut phdrs: Vec<[u8; 56]> = Vec::new();
        if let Some(nb) = note_bytes {
            let note_off = elf.len();
            elf.extend_from_slice(nb);
            while elf.len() % 8 != 0 { elf.push(0); }
            let mut ph = [0u8; 56];
            ph[0..4].copy_from_slice(&4u32.to_le_bytes()); // PT_NOTE
            ph[4..8].copy_from_slice(&4u32.to_le_bytes()); // PF_R
            ph[8..16].copy_from_slice(&(note_off as u64).to_le_bytes());
            ph[32..40].copy_from_slice(&(nb.len() as u64).to_le_bytes());
            ph[40..48].copy_from_slice(&(nb.len() as u64).to_le_bytes());
            ph[48..56].copy_from_slice(&4u64.to_le_bytes());
            phdrs.push(ph);
        }
        let about_off = elf.len();
        let about_payload = "ladybird — graphical browser\n".as_bytes();
        elf.extend_from_slice(about_payload);
        let legacy_off = elf.len();
        if legacy_section { elf.extend_from_slice(b"MINDREQ1\x05\x00\x00\x00\x40\x00\x00\x00"); }

        let mut strtab = vec![0u8];
        let mut shdrs: Vec<[u8; 64]> = vec![[0u8; 64]]; // SHT_NULL
        for idx in 0..extra_sections {
            let name_off = strtab.len();
            let sname = format!(".text._ZN8Ladybird13SectionFiller{:04}Ev\0", idx);
            strtab.extend_from_slice(sname.as_bytes());
            let mut sh = [0u8; 64];
            sh[0..4].copy_from_slice(&(name_off as u32).to_le_bytes());
            sh[4..8].copy_from_slice(&1u32.to_le_bytes());
            shdrs.push(sh);
        }
        let about_name_off = strtab.len();
        strtab.extend_from_slice(b".mind_about\0");
        let mut about_sh = [0u8; 64];
        about_sh[0..4].copy_from_slice(&(about_name_off as u32).to_le_bytes());
        about_sh[4..8].copy_from_slice(&1u32.to_le_bytes());
        about_sh[24..32].copy_from_slice(&(about_off as u64).to_le_bytes());
        about_sh[32..40].copy_from_slice(&(about_payload.len() as u64).to_le_bytes());
        shdrs.push(about_sh);

        if legacy_section {
            let leg_name_off = strtab.len();
            strtab.extend_from_slice(b".mind_request\0");
            let mut leg_sh = [0u8; 64];
            leg_sh[0..4].copy_from_slice(&(leg_name_off as u32).to_le_bytes());
            leg_sh[4..8].copy_from_slice(&1u32.to_le_bytes());
            leg_sh[24..32].copy_from_slice(&(legacy_off as u64).to_le_bytes());
            leg_sh[32..40].copy_from_slice(&16u64.to_le_bytes());
            shdrs.push(leg_sh);
        }

        let shstr_name_off = strtab.len();
        strtab.extend_from_slice(b".shstrtab\0");
        let strtab_off = elf.len();
        elf.extend_from_slice(&strtab);
        while elf.len() % 8 != 0 { elf.push(0); }

        let shstrndx = shdrs.len();
        let mut str_sh = [0u8; 64];
        str_sh[0..4].copy_from_slice(&(shstr_name_off as u32).to_le_bytes());
        str_sh[4..8].copy_from_slice(&3u32.to_le_bytes());
        str_sh[24..32].copy_from_slice(&(strtab_off as u64).to_le_bytes());
        str_sh[32..40].copy_from_slice(&(strtab.len() as u64).to_le_bytes());
        shdrs.push(str_sh);

        let phoff = if phdrs.is_empty() { 0 } else { elf.len() };
        for ph in &phdrs { elf.extend_from_slice(ph); }
        let shoff = elf.len();
        for sh in &shdrs { elf.extend_from_slice(sh); }

        elf[32..40].copy_from_slice(&(phoff as u64).to_le_bytes());
        elf[40..48].copy_from_slice(&(shoff as u64).to_le_bytes());
        elf[56..58].copy_from_slice(&(phdrs.len() as u16).to_le_bytes());
        elf[60..62].copy_from_slice(&(shdrs.len() as u16).to_le_bytes());
        elf[62..64].copy_from_slice(&(shstrndx as u16).to_le_bytes());
        elf
    };

    // 1. 180 sections (> 64) and > 6 KiB `.shstrtab`: 40-byte PT_NOTE `MINDREQ2` `.mind_request` and `.mind_about` section both succeed.
    let valid_note = elf_note::elf_request_note(1 | 32, 384, request_note::more::BENCH);
    let large = build_synthetic(Some(&valid_note.0), false, 180);
    assert_eq!(elf_note::elf_requests(&mut slice_reader(&large)), Ok((1 | 32, 384, 1)));
    let (about_at, about_len) = elf_note::section(&mut slice_reader(&large), ".mind_about").expect("section beyond 64");
    assert_eq!(&large[about_at..about_at + about_len], "ladybird — graphical browser\n".as_bytes());

    // 2. ELF with no note and no `.mind_request` section asks for `(0, 0, 0)`.
    let plain = build_synthetic(None, false, 90);
    assert_eq!(elf_note::elf_requests(&mut slice_reader(&plain)), Ok((0, 0, 0)));

    // 3. Malformed PT_NOTE (wrong descsz, bad magic, truncated note, obsolete MINDREQ1) is refused, naming MINDREQ1 when old.
    let mut bad_size = valid_note.0;
    bad_size[4..8].copy_from_slice(&12u32.to_le_bytes());
    assert!(elf_note::elf_requests(&mut slice_reader(&build_synthetic(Some(&bad_size[..32]), false, 10))).is_err());

    let mut old_pt = valid_note.0;
    old_pt[20..28].copy_from_slice(b"MINDREQ1");
    assert!(elf_note::elf_requests(&mut slice_reader(&build_synthetic(Some(&old_pt), false, 10))).unwrap_err().contains("MINDREQ1"));

    let mut bad_magic = valid_note.0;
    bad_magic[20..28].copy_from_slice(b"MINDREQ9");
    assert!(elf_note::elf_requests(&mut slice_reader(&build_synthetic(Some(&bad_magic), false, 10))).is_err());

    assert!(elf_note::elf_requests(&mut slice_reader(&build_synthetic(Some(&valid_note.0[..24]), false, 10))).is_err());
    assert!(elf_note::elf_requests(&mut slice_reader(&build_synthetic(Some(b"MINDREQ1\x01\x00\x00\x00\x10\x00\x00\x00"), false, 10))).unwrap_err().contains("MINDREQ1"));
    assert!(elf_note::elf_requests(&mut slice_reader(&build_synthetic(None, true, 10))).unwrap_err().contains("MINDREQ1"));
    assert!(elf_note::elf_requests_with_fallback(&mut slice_reader(&build_synthetic(None, true, 10)), true).unwrap_err().contains("MINDREQ1"));

    // 4. `< 8 MiB` fallback accepts a valid MINDREQ2 `.mind_request` section without PT_NOTE, while strict/large refuses it.
    let build_sec_v2 = |payload: &[u8]| -> Vec<u8> {
        let mut elf = vec![0u8; 64];
        elf[..7].copy_from_slice(b"\x7fELF\x02\x01\x01");
        elf[52..54].copy_from_slice(&64u16.to_le_bytes());
        elf[58..60].copy_from_slice(&64u16.to_le_bytes());
        let p_off = elf.len();
        elf.extend_from_slice(payload);
        let strtab = b"\0.mind_request\0.shstrtab\0";
        let s_off = elf.len();
        elf.extend_from_slice(strtab);
        while elf.len() % 8 != 0 { elf.push(0); }
        let shoff = elf.len();
        let sh0 = [0u8; 64];
        let mut sh1 = [0u8; 64];
        sh1[0..4].copy_from_slice(&1u32.to_le_bytes());
        sh1[4..8].copy_from_slice(&1u32.to_le_bytes());
        sh1[24..32].copy_from_slice(&(p_off as u64).to_le_bytes());
        sh1[32..40].copy_from_slice(&(payload.len() as u64).to_le_bytes());
        let mut sh2 = [0u8; 64];
        sh2[0..4].copy_from_slice(&15u32.to_le_bytes());
        sh2[4..8].copy_from_slice(&3u32.to_le_bytes());
        sh2[24..32].copy_from_slice(&(s_off as u64).to_le_bytes());
        sh2[32..40].copy_from_slice(&(strtab.len() as u64).to_le_bytes());
        elf.extend_from_slice(&sh0);
        elf.extend_from_slice(&sh1);
        elf.extend_from_slice(&sh2);
        elf[40..48].copy_from_slice(&(shoff as u64).to_le_bytes());
        elf[60..62].copy_from_slice(&3u16.to_le_bytes());
        elf[62..64].copy_from_slice(&2u16.to_le_bytes());
        elf
    };
    let raw20 = build_sec_v2(&request_note::request_note(5, 64, request_note::more::BENCH));
    let nhdr40 = build_sec_v2(&valid_note.0);
    assert!(elf_note::elf_requests(&mut slice_reader(&raw20)).is_err());
    assert!(elf_note::elf_requests(&mut slice_reader(&nhdr40)).is_err());
    assert_eq!(elf_note::elf_requests_with_fallback(&mut slice_reader(&raw20), true), Ok((5, 64, 1)));
    assert_eq!(elf_note::elf_requests_with_fallback(&mut slice_reader(&nhdr40), true), Ok((1 | 32, 384, 1)));
}

#[test]
fn a_large_bss_is_lazy_past_the_page_that_ends_its_file_data() {
    // 000-KRN-0431: memlazy's writable segment, 256 MiB of .bss, has its file data in eager pages and the rest lazy.
    let data = std::fs::read("usb_root/memlazy.elf").unwrap();
    let image = elf::Image::parse(&data).unwrap();
    let lazy: Vec<_> = image.page_segments().filter(|s| s.3 != 0).collect();
    assert_eq!(lazy.len(), 1);
    let (offset, length, flags, bytes) = lazy[0];
    assert!(flags & 3 == 2 && bytes % 4096 == 0 && bytes >= 256 << 20 && length - bytes < 64 * 1024, "{length} {bytes}");
    let mut end = 0;
    image.copy_segment(offset, length - bytes, |at, file| end = end.max(at + file.len()));
    assert!(end > offset && end <= offset + length - bytes, "every file byte lies in the eager pages");
    assert_eq!(abi::LAZY_BSS_MIN, 2 << 20);
}

#[test]
fn segmented_elf_loader_relocates_across_4k_pieces_and_enforces_wx_and_disjoint_pages() {
    // 262-KRN-0356: loading an ELF into individual 4 KiB pieces produces identical bytes and relocations to contiguous load,
    // refuses relocations targeting read-only segments, and rejects W+X or page-overlapping PT_LOAD headers.
    let data = std::fs::read("usb_root/app.elf").unwrap();
    let image = elf::Image::parse(&data).unwrap();
    let mut contiguous = vec![0u8; image.size.next_multiple_of(4096)];
    let expected_entry = image.load(&mut contiguous, 0x200000).unwrap();

    let mut ro_pages: std::collections::BTreeMap<usize, [u8; 4096]> = std::collections::BTreeMap::new();
    let rw_pages: core::cell::RefCell<std::collections::BTreeMap<usize, [u8; 4096]>> = core::cell::RefCell::new(std::collections::BTreeMap::new());
    for (seg_off, seg_len, flags, lazy) in image.page_segments() {
        assert_eq!(lazy, 0, "a small .bss stays eager");
        assert_eq!(seg_off % 4096, 0);
        assert_eq!(seg_len % 4096, 0);
        assert!(flags & 3 != 3, "no segment is W+X");
        for page in (seg_off..seg_off + seg_len).step_by(4096) {
            assert!(!ro_pages.contains_key(&page) && !rw_pages.borrow().contains_key(&page));
            if flags & 2 == 0 { ro_pages.insert(page, [0u8; 4096]); } else { rw_pages.borrow_mut().insert(page, [0u8; 4096]); }
        }
        image.copy_segment(seg_off, seg_len, |mut at, mut bytes| {
            while !bytes.is_empty() {
                let p = at & !4095;
                let off = at & 4095;
                let n = bytes.len().min(4096 - off);
                if flags & 2 == 0 {
                    ro_pages.get_mut(&p).unwrap()[off..off + n].copy_from_slice(&bytes[..n]);
                } else {
                    rw_pages.borrow_mut().get_mut(&p).unwrap()[off..off + n].copy_from_slice(&bytes[..n]);
                }
                at += n;
                bytes = &bytes[n..];
            }
        });
    }
    let seg_entry = image.relocate(
        0x200000,
        |off| {
            let rw = rw_pages.borrow();
            let mut b = [0u8; 8];
            for (i, out) in b.iter_mut().enumerate() {
                let p = (off + i) & !4095;
                let r = (off + i) & 4095;
                *out = rw.get(&p).or_else(|| ro_pages.get(&p))?[r];
            }
            Some(u64::from_le_bytes(b))
        },
        |off, val| {
            let mut rw = rw_pages.borrow_mut();
            for i in 0..8 {
                if !rw.contains_key(&((off + i) & !4095)) { return false; }
            }
            for (i, byte) in val.to_le_bytes().into_iter().enumerate() {
                rw.get_mut(&((off + i) & !4095)).unwrap()[(off + i) & 4095] = byte;
            }
            true
        },
    ).unwrap();
    assert_eq!(seg_entry, expected_entry);
    for (&page, bytes) in ro_pages.iter().chain(rw_pages.borrow().iter()) {
        let end = (page + 4096).min(contiguous.len());
        assert_eq!(&bytes[..end - page], &contiguous[page..end], "mismatch at page {:#x}", page);
    }

    // W+X PT_LOAD is rejected.
    let phoff = u64::from_le_bytes(data[32..40].try_into().unwrap()) as usize;
    let count = u16::from_le_bytes(data[56..58].try_into().unwrap()) as usize;
    let first_load = (0..count).map(|i| phoff + i * 56).find(|&p| u32::from_le_bytes(data[p..p + 4].try_into().unwrap()) == 1).unwrap();
    let mut wx = data.clone();
    wx[first_load + 4..first_load + 8].copy_from_slice(&7u32.to_le_bytes()); // PF_R | PF_W | PF_X
    assert_eq!(elf::Image::parse(&wx).err(), Some("WRITABLE AND EXECUTABLE ELF SEGMENT"));

    // Overlapping 4 KiB page ranges across two PT_LOAD segments are rejected.
    let loads: Vec<usize> = (0..count).map(|i| phoff + i * 56).filter(|&p| u32::from_le_bytes(data[p..p + 4].try_into().unwrap()) == 1).collect();
    if loads.len() >= 2 {
        let mut overlap = data.clone();
        let second_vaddr = u64::from_le_bytes(overlap[loads[1] + 16..loads[1] + 24].try_into().unwrap());
        let first_vaddr = u64::from_le_bytes(overlap[loads[0] + 16..loads[0] + 24].try_into().unwrap());
        overlap[loads[0] + 40..loads[0] + 48].copy_from_slice(&(second_vaddr + 16 - first_vaddr).to_le_bytes());
        assert_eq!(elf::Image::parse(&overlap).err(), Some("OVERLAPPING ELF LOAD SEGMENTS"));
    }
}
