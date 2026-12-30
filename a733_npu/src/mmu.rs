// The NPU's own page tables (178-DRV-0154): the core reaches the pages of the pool it is given, each at its physical
// address, and nothing else. The tables lie in the pool past those pages, so the core cannot write them.
// Formats and the enable and flush sequences are facts from VeriSilicon's vipcore v2 (MIT), memory/vip_drv_mmu.c and
// vip_drv_hardware.c at linux-orangepi 3de7a14a (32-bit addresses, the page-descriptor mode); see THIRD_PARTY.md.
use crate::fe;

pub const PAGE: usize = 0x1000;
const SECTION_SHIFT: u32 = 24; // one directory entry: 16 MiB, a table of 4096 pages
const ENTRIES: usize = 4096;
const TABLE: usize = ENTRIES * 4;
const MAX_TABLES: usize = 2; // the pool crosses one section boundary at most
const DIRECTORY_AT: usize = PAGE;
/// The tables' part of the pool: the flush stream's page, the directory's, then the page tables, each on a multiple of
/// its own size, so an entry's address is the same whether the core adds its index or joins the bits.
pub const BYTES: usize = 2 * PAGE + (TABLE - PAGE) + MAX_TABLES * TABLE;

const PRESENT: u32 = 1;
const EXCEPTION: u32 = 2; // with PRESENT clear: an access is a fault, never a read of zeroes
const WRITABLE: u32 = 4;
const SMALL_DIRECTORY: u32 = 1; // the page descriptor's mode for a directory of 256 entries

/// Pages of the pool, as offsets, which the core may read, or read and write.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Reach { pub from: usize, pub to: usize, pub writable: bool }

/// Written tables: the page descriptor register's word, and the device address of the stream that flushes the core's
/// translations.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Tables { pub descriptor: u32, pub flush: u32 }

/// The flush of the core's translations with its stall, as vipcore runs it, then the end of the stream.
pub const FLUSH: [u32; 8] = { let n = fe::end(); [0x0801_0061, 0xffff_ff7f, 0x0801_0e02, 0x3000_0701, 0x4800_0000, 0x3000_0701, n[0], n[1]] };

fn put(pool: *mut u8, at: usize, v: u32) { unsafe { core::ptr::write_volatile(pool.add(at).cast::<u32>(), v.to_le()) } }

/// Writes the tables at offset `at` of the pool (device address `base`; `at + BYTES` bytes are its), giving the core
/// `reach` alone and the flush stream's page to read. Refused: what is not whole pages, lies above 4 GiB, crosses more
/// than one section boundary, or would let the core reach the tables.
pub fn build(pool: *mut u8, base: u64, at: usize, reach: &[Reach]) -> Result<Tables, &'static str> {
    if base == 0 || base % PAGE as u64 != 0 || at % PAGE != 0 { return Err("POOL NOT ON A PAGE"); }
    if base.checked_add((at + BYTES) as u64).is_none_or(|end| end > 1 << 32) { return Err("POOL ABOVE 4 GIB"); }
    if reach.iter().any(|r| r.from % PAGE != 0 || r.to % PAGE != 0 || r.from >= r.to || r.to > at) { return Err("PAGES THE CORE MAY NOT REACH"); }
    let first = base >> SECTION_SHIFT;
    let tables_at = ((base + (at + 2 * PAGE) as u64).next_multiple_of(TABLE as u64) - base) as usize;
    if ((base + (at + PAGE) as u64 - 1) >> SECTION_SHIFT) - first >= MAX_TABLES as u64 { return Err("POOL OVER TOO MANY SECTIONS"); }
    for i in 0..PAGE / 4 { put(pool, at + DIRECTORY_AT + 4 * i, EXCEPTION); }
    for i in 0..MAX_TABLES * ENTRIES { put(pool, tables_at + 4 * i, EXCEPTION); }
    for k in 0..PAGE / 4 { put(pool, at + 4 * k, FLUSH.get(k).copied().unwrap_or(0)); }
    let stream = Reach { from: at, to: at + PAGE, writable: false };
    for r in reach.iter().chain([&stream]) {
        for offset in (r.from..r.to).step_by(PAGE) {
            let address = base + offset as u64;
            let section = (address >> SECTION_SHIFT) - first;
            let table = tables_at + section as usize * TABLE;
            let index = (address >> 12) as usize % ENTRIES;
            put(pool, at + DIRECTORY_AT + 4 * (first + section) as usize, (base + table as u64) as u32 | PRESENT);
            put(pool, table + 4 * index, address as u32 | if r.writable { WRITABLE } else { 0 } | EXCEPTION | PRESENT);
        }
    }
    Ok(Tables { descriptor: (((base + (at + DIRECTORY_AT) as u64) >> 12) as u32) << 4 | SMALL_DIRECTORY, flush: (base + at as u64) as u32 })
}
