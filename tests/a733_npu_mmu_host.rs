//! The A733 NPU's page tables (178-DRV-0154): what a walk of them by vipcore's formats reaches is the pages given and
//! nothing else, and what they cannot describe is refused.
#![allow(dead_code)]
#[path = "../a733_npu/src/fe.rs"] mod fe;
#[path = "../a733_npu/src/mmu.rs"] mod mmu;
use mmu::{Reach, BYTES, PAGE};

const AT: usize = 0x10000;
const REACH: [Reach; 2] = [Reach { from: 0, to: 0x4000, writable: false }, Reach { from: 0x4000, to: AT, writable: true }];

fn build(base: u64, reach: &[Reach]) -> (Vec<u8>, Result<mmu::Tables, &'static str>) {
    let mut pool = vec![0xa5u8; AT + BYTES];
    let tables = mmu::build(pool.as_mut_ptr(), base, AT, reach);
    (pool, tables)
}
fn word(pool: &[u8], base: u64, address: u64) -> u32 {
    let at = (address - base) as usize;
    u32::from_le_bytes(pool[at..at + 4].try_into().unwrap())
}

// Every page the tables let the core reach, from every entry of the directory and of each table: device address,
// physical address, writable. An absent entry must be a fault (2), not a silent read.
fn reached(pool: &[u8], base: u64, tables: &mmu::Tables) -> Vec<(u64, u64, bool)> {
    assert_eq!(tables.descriptor & 0xf, 1);
    let directory = ((tables.descriptor >> 4) as u64) << 12;
    let mut out = Vec::new();
    for section in 0..256u64 {
        let entry = word(pool, base, directory + 4 * section);
        if entry & 1 == 0 { assert_eq!(entry, 2, "section {section}"); continue; }
        assert_eq!(entry & 0x3f, 1, "4 KiB pages, present");
        // Whether a core adds an entry's place to the table's address or joins the bits, it finds the same one.
        assert_eq!((entry & !0x3f) % 0x4000, 0, "a table on a multiple of its size");
        for index in 0..4096u64 {
            let page = word(pool, base, (entry & !0x3f) as u64 | 4 * index);
            if page & 1 == 0 { assert_eq!(page, 2, "section {section} page {index}"); continue; }
            assert_eq!(page & 0xffa, 2, "no address above 4 GiB, a fault where refused");
            out.push((section << 24 | index << 12, (page & !0xfff) as u64, page & 4 != 0));
        }
    }
    out
}
fn expected(base: u64) -> Vec<(u64, u64, bool)> {
    (0..=AT / PAGE).map(|p| (base + (p * PAGE) as u64, base + (p * PAGE) as u64, (4..AT / PAGE).contains(&p))).collect()
}

#[test]
fn the_core_reaches_its_pages_at_their_own_addresses_and_nothing_else() {
    // The board's pool; one at a section's start; one whose job part, and one whose tables, cross into the next section; every
    // place of the pool within 16 KiB.
    for base in [0xef40_0000u64, 0x4000_0000, 0x40ff_8000, 0x40ff_0000, 0x40fe_f000, 0x40f8_1000, 0x40f8_2000, 0x40f8_3000, (1 << 32) - (AT + BYTES) as u64] {
        let (pool, tables) = build(base, &REACH);
        let tables = tables.unwrap();
        assert_eq!(reached(&pool, base, &tables), expected(base), "{base:#x}");
        assert_eq!(tables.flush as u64, base + AT as u64);
        for (i, w) in mmu::FLUSH.iter().enumerate() { assert_eq!(word(&pool, base, base + (AT + 4 * i) as u64), *w); }
        // The job's part is not the tables' to write.
        assert!(pool[..AT].iter().all(|&b| b == 0xa5));
    }
    assert_eq!(build(0xef40_0000, &REACH).1.unwrap(), mmu::Tables { descriptor: 0x00ef_4111, flush: 0xef41_0000 });
}

#[test]
fn the_flush_is_vipcores_and_ends() {
    assert_eq!(mmu::FLUSH, [0x0801_0061, 0xffff_ff7f, 0x0801_0e02, 0x3000_0701, 0x4800_0000, 0x3000_0701, 0x1000_0000, 0]);
}

#[test]
fn what_the_tables_cannot_describe_or_must_not_give_is_refused() {
    let ok = Reach { from: 0, to: 0x4000, writable: true };
    for (base, reach, why) in [(0u64, vec![ok], "POOL NOT ON A PAGE"), (0x4000_0800, vec![ok], "POOL NOT ON A PAGE"),
        ((1 << 32) - AT as u64, vec![ok], "POOL ABOVE 4 GIB"), (1 << 32, vec![ok], "POOL ABOVE 4 GIB"), (!0xfff, vec![ok], "POOL ABOVE 4 GIB"),
        (0x4000_0000, vec![ok, Reach { from: 0x4000, to: AT + PAGE, writable: true }], "PAGES THE CORE MAY NOT REACH"),
        (0x4000_0000, vec![Reach { from: 0x800, to: 0x4000, writable: true }], "PAGES THE CORE MAY NOT REACH"),
        (0x4000_0000, vec![Reach { from: 0, to: 0x4001, writable: true }], "PAGES THE CORE MAY NOT REACH"),
        (0x4000_0000, vec![Reach { from: 0x4000, to: 0x4000, writable: true }], "PAGES THE CORE MAY NOT REACH")] {
        let (pool, tables) = build(base, &reach);
        assert_eq!(tables, Err(why), "{base:#x} {reach:?}");
        assert!(pool.iter().all(|&b| b == 0xa5), "a refusal writes nothing");
    }
}

#[test]
fn a_page_not_given_is_absent() {
    let gap = [Reach { from: 0, to: 0x1000, writable: false }, Reach { from: 0x8000, to: 0x9000, writable: true }];
    let (pool, tables) = build(0x4000_0000, &gap);
    let pages: Vec<u64> = reached(&pool, 0x4000_0000, &tables.unwrap()).iter().map(|p| p.0).collect();
    assert_eq!(pages, [0x4000_0000, 0x4000_8000, 0x4001_0000]);
}
