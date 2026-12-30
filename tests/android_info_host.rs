//! The Android Image handoff (100005-PRT-0024), with the four-CPU virt tree from fdt_host.rs.
#[path = "../common/abi.rs"] mod abi;
#[path = "../common/fdt.rs"] mod fdt;
#[path = "../bootloader/src/handoff.rs"] mod handoff;
#[path = "../bootloader/src/android_info.rs"] mod android_info;
mod fdt_edit;

use abi::{BootInfo, ProgramImage, StatPhys};
use fdt_edit::{be, cells, edit, text, Edit::{Child, Drop, Set}};

const VIRT: &[u8] = include_bytes!("data/fdt/virt-gicv3.dtb");
const HEAP: u64 = 0x40_0000;
const FRAMES: u64 = 0x80_0000;

// Only the loaded prefix needs storage on the host. The heap and frame addresses are never followed.
#[repr(C, align(4096))]
struct Image {
    info: BootInfo,
    map: [StatPhys; 2],
    init: [u8; 4096],
    tree: [u8; 16_384],
}

impl Image {
    fn new() -> Box<Self> { Box::new(unsafe { core::mem::zeroed() }) }
    fn start(&self) -> u64 { self as *const Self as u64 }
    fn heap(&self) -> u64 { self.start() + core::mem::size_of::<Self>() as u64 }
    fn end(&self) -> u64 { self.heap() + HEAP + FRAMES }
    fn load(&mut self, tree: &[u8], affinity: u64) -> Result<(), &'static str> {
        let (start, heap, frames, end) = (self.start(), self.heap(), self.heap() + HEAP, self.end());
        self.tree[..tree.len()].copy_from_slice(tree);
        let init = ProgramImage { data: self.init.as_ptr(), len: self.init.len() };
        android_info::populate(&mut self.info, &mut self.map, start..end, heap..frames, frames..end,
                               &self.tree[..tree.len()], affinity, init)
    }
}

fn with_nodes(children: &[fdt_edit::Edit]) -> Vec<u8> {
    let parent = Child("", "reserved-memory", vec![("#address-cells", cells(&[2])), ("#size-cells", cells(&[2])), ("ranges", vec![])]);
    edit(&edit(VIRT, &[parent]), children)
}

fn pair(base: u64, size: u64) -> Vec<u8> { [base.to_be_bytes(), size.to_be_bytes()].concat() }

fn with_reservations(entries: &[(u64, u64)]) -> Vec<u8> {
    let mut blob = VIRT.to_vec();
    let start = be(&blob, 16) as usize;
    blob.splice(start..start, entries.iter().flat_map(|&(a, s)| pair(a, s)));
    for field in [4, 8, 12] {
        let shifted = be(VIRT, field) + 16 * entries.len() as u32;
        blob[field..field + 4].copy_from_slice(&shifted.to_be_bytes());
    }
    blob
}

#[test]
fn only_the_image_and_current_cpu_without_firmware_services() {
    let mut image = Image::new();
    let mut blob = with_nodes(&[
        Set("memory@40000000", "reg", vec![0; 16]),
        Child("reserved-memory", "outside", vec![("reg", pair(image.end(), 4096))]),
        Child("reserved-memory", "dynamic", vec![("size", 0x100000u64.to_be_bytes().to_vec())]),
    ]);
    blob.resize(16_384, 0);
    blob[4..8].copy_from_slice(&16_384u32.to_be_bytes());
    image.load(&blob, 3).unwrap();
    let info = &image.info;
    assert_eq!(info.abi_version, abi::BOOT_HANDOFF_VERSION);
    assert_eq!(info.device_tree, image.tree.as_ptr() as u64);
    assert_eq!((info.cpu_count, info.apic_ids), (1, [3, 0, 0, 0, 0, 0, 0, 0]));
    assert_eq!((info.heap_ptr as u64, info.heap_len as u64), (image.heap(), HEAP));
    assert_eq!((info.memory_map, info.memory_map_len), (image.map.as_ptr(), 2));
    let [loader, frames] = image.map;
    assert_eq!((loader.index, loader.kind, loader.start), (0, 2, image.start()));
    assert_eq!(loader.start + loader.pages * 4096, image.heap() + HEAP);
    assert_eq!((frames.index, frames.kind, frames.start, frames.pages), (1, 7, image.heap() + HEAP, FRAMES / 4096));
    assert_eq!(frames.start + frames.pages * 4096, image.end());
    assert_eq!((info.programs[0].data, info.programs[0].len), (image.init.as_ptr(), image.init.len()));
    assert!(info.images().skip(1).all(|p| p.data.is_null() && p.len == 0));
    assert!(info.fb_ptr.is_null() && info.width == 0 && info.height == 0 && info.screen_mode_count == 0);
    assert_eq!((info.efi_runtime, info.boot_flags, info.acpi_rsdp, info.boot_slot.trial), (0, 0, 0, 0));
}

#[test]
fn cpu_must_match_once_without_truncation_or_a_need_for_cpu_on() {
    let mut image = Image::new();
    for change in [Set("cpu@0", "status", text("disabled")), Set("cpu@1", "reg", cells(&[0])),
                   Set("cpu@0", "reg", vec![0; 3]), Drop("cpu@0", "reg")] {
        assert!(image.load(&edit(VIRT, &[change]), 0).is_err());
    }
    assert!(image.load(VIRT, 4).is_err());
    assert!(image.load(VIRT, 1 << 32).is_err());
    image.load(&edit(VIRT, &[Drop("cpu@0", "enable-method")]), 0).unwrap();
    let mut edits = vec![Set("cpus", "#address-cells", cells(&[2]))];
    for (id, name) in ["cpu@0", "cpu@1", "cpu@2", "cpu@3"].into_iter().enumerate() {
        edits.push(Set(name, "reg", cells(&[0, 0x100 + id as u32])));
    }
    image.load(&edit(VIRT, &edits), 0x102).unwrap();
    assert_eq!(image.info.apic_ids[0], 0x102);
}

#[test]
fn reservation_table_is_checked_beyond_the_normal_reader_limit() {
    let mut image = Image::new();
    let (start, end) = (image.start(), image.end());
    let mut entries = vec![(start - 4096, 4096), (end, 4096)];
    image.load(&with_reservations(&entries), 0).unwrap();
    entries.extend((1..=62).map(|i| (i * 4096, 4096)));
    entries.push((start - 1, 2));
    let blob = with_reservations(&entries);
    assert_eq!(fdt::Tree::open(&blob).unwrap().reservations().count(), 64);
    assert_eq!(image.load(&blob, 0), Err("FDT /memreserve/ overlaps Image"));
    assert_eq!(image.load(&with_reservations(&[(u64::MAX, 2)]), 0), Err("FDT reservation overflow"));
}

#[test]
fn every_fixed_range_is_checked_including_the_last_frame() {
    let mut image = Image::new();
    let reg = [pair(0x1000, 4096), pair(image.end() - 1, 1)].concat();
    let tree = with_nodes(&[Child("reserved-memory", "guard", vec![("reg", reg)])]);
    assert_eq!(image.load(&tree, 0), Err("FDT /reserved-memory overlaps Image"));
    assert!(image.info.memory_map.is_null() && image.map.iter().all(|m| m.pages == 0));
    let held = edit(&tree, &[Set("guard", "status", text("reserved"))]);
    assert_eq!(image.load(&held, 0), Err("FDT /reserved-memory overlaps Image"));
    assert!(image.load(&edit(&tree, &[Set("guard", "status", b"disabled".to_vec())]), 0).is_err());
    let overflow = with_nodes(&[Child("reserved-memory", "guard", vec![("reg", pair(u64::MAX, 1))])]);
    assert_eq!(image.load(&overflow, 0), Err("FDT reservation overflow"));
    for bad in [vec![], vec![("reg", vec![0; 17])], vec![("size", vec![1; 4])],
                vec![("reg", pair(4096, 4096)), ("reg", pair(image.start(), 1))]] {
        assert!(image.load(&with_nodes(&[Child("reserved-memory", "guard", bad)]), 0).is_err());
    }
    assert!(image.load(&edit(&tree, &[Drop("reserved-memory", "ranges")]), 0).is_err());
}

#[test]
fn truncated_header_blocks_terminators_and_trailing_nodes_are_rejected() {
    let mut image = Image::new();
    for len in 0..VIRT.len() { assert!(image.load(&VIRT[..len], 0).is_err()); }
    let nodes = be(VIRT, 8) as usize;
    let end = nodes + be(VIRT, 36) as usize;
    for (at, value) in [(0, 0), (16, 0), (40, 1), (nodes, 9), (end - 4, 4), (end - 8, 4),
                        (12, nodes as u32), (36, be(VIRT, 36) - 4)] {
        let mut bad = VIRT.to_vec();
        bad[at..at + 4].copy_from_slice(&value.to_be_bytes());
        assert!(image.load(&bad, 0).is_err(), "offset {at}");
    }
    let mut second = VIRT.to_vec();
    second.splice(end - 4..end - 4, cells(&[1, 0, 2]));
    for at in [4, 12, 36] { second[at..at + 4].copy_from_slice(&(be(VIRT, at) + 12).to_be_bytes()); }
    assert!(image.load(&second, 0).is_err());
}

#[test]
fn no_misaligned_ranges_gaps_or_borrowing_from_the_heap() {
    let mut image = Image::new();
    let (start, heap, end) = (image.start(), image.heap(), image.end());
    let frames = heap + HEAP;
    let init = ProgramImage { data: image.init.as_ptr(), len: image.init.len() };
    image.tree[..VIRT.len()].copy_from_slice(VIRT);
    let tree = &image.tree[..VIRT.len()];
    for (a, b, c, d) in [(start + 1, heap, frames, end), (start, heap, frames - 4096, end),
                         (start, heap, frames, end + 4096), (start, start + 4096, frames, end),
                         (start, frames, frames, end)] {
        assert!(android_info::populate(&mut image.info, &mut image.map, a..end, b..c, frames..d, tree, 0, init).is_err());
    }
    let bad = ProgramImage { data: (heap - 4096) as *const u8, len: 4097 };
    assert!(android_info::populate(&mut image.info, &mut image.map, start..end, heap..frames, frames..end, tree, 0, bad).is_err());
}

#[test]
fn initrd_bounds_are_exclusive_and_never_supply_free_pages() {
    let mut image = Image::new();
    let (start, end) = (image.start(), image.end());
    let tree = |a: u64, b: u64| edit(VIRT, &[
        Set("chosen", "linux,initrd-start", a.to_be_bytes().to_vec()),
        Set("chosen", "linux,initrd-end", b.to_be_bytes().to_vec()),
    ]);
    for (a, b) in [(start - 1, start + 1), (end - 1, end), (start - 1, end + 1)] {
        assert_eq!(image.load(&tree(a, b), 0), Err("FDT initrd overlaps Image"));
        assert!(image.info.memory_map.is_null() && image.map.iter().all(|m| m.pages == 0));
    }
    for (a, b) in [(start - 4096, start), (end, end + 1)] {
        image.load(&tree(a, b), 0).unwrap();
        assert_eq!(image.map[1].pages, FRAMES / 4096);
    }
    let short = edit(VIRT, &[Set("chosen", "linux,initrd-start", cells(&[1])),
                              Set("chosen", "linux,initrd-end", cells(&[4096]))]);
    image.load(&short, 0).unwrap();
}

#[test]
fn incomplete_or_ambiguous_initrd_is_refused() {
    let mut image = Image::new();
    let lo = |v| Set("chosen", "linux,initrd-start", v);
    let hi = |v| Set("chosen", "linux,initrd-end", v);
    for changes in [vec![lo(cells(&[1]))], vec![hi(cells(&[2]))],
                    vec![lo(cells(&[1])), hi(cells(&[0, 2]))],
                    vec![lo(vec![1, 2]), hi(vec![3, 4])],
                    vec![lo(cells(&[2])), hi(cells(&[2]))],
                    vec![lo(cells(&[3])), hi(cells(&[2]))],
                    vec![Child("", "chosen@0", vec![])]] {
        assert!(image.load(&edit(VIRT, &changes), 0).is_err());
    }
}

#[test]
fn replaces_stale_efi_fields_on_image_entry() {
    let mut image = Image::new();
    image.info.efi_runtime = 1;
    image.info.boot_slot.trial = 1;
    image.info.screen_mode_count = 3;
    image.info.random_seed.fill(0x7a);
    image.info.extra_programs[0].len = 123;
    image.load(VIRT, 0).unwrap();
    let info = &image.info;
    assert_eq!((info.efi_runtime, info.boot_slot.trial, info.screen_mode_count), (0, 0, 0));
    assert_eq!(info.random_seed, [0; 32]);
    assert_eq!(info.extra_programs[0].len, 0);
    assert!(info.extra_programs[0].data.is_null());
}
