#![allow(dead_code)]
//! The A733's HDMI re-timing (205-DRV-0142) as steps: for 1080p60 they give back the pinned firmware's own values
//! (SunxiHdmiDxe, edk2-a733 408c9cb0, its live-Linux lists), for 720p60 CEA-861's timing with phy_top.c's and phy_snps.c's
//! rows; and their order: the timing generator stopped first, the PLL's gate off before its factors and on after its
//! lock, the PHY's I2C writes after its reset is released, TCON TV on after the TMDS lock, the DE's sizes last. Steps
//! only: nothing here is the board's behaviour (MC-12.1).
#[path = "../sunxi_display/src/a733.rs"]
mod a733;
use a733::{Block, Step};

// The firmware's mDwVideo, as its source lists it.
const FIRMWARE_FC: [(usize, u8); 31] = [
    (0x0200, 0x01), (0x0201, 0x07), (0x0802, 0x07), (0x0804, 0x47),
    (0x1000, 0x78), (0x1001, 0x80), (0x1002, 0x07), (0x1003, 0x18), (0x1004, 0x01),
    (0x1005, 0x38), (0x1006, 0x04), (0x1007, 0x2d), (0x1008, 0x58), (0x100a, 0x2c),
    (0x100c, 0x04), (0x100d, 0x05), (0x1011, 0x0c), (0x1012, 0x20), (0x1013, 0x01),
    (0x1014, 0x0b), (0x1015, 0x16), (0x1016, 0x21),
    (0x1018, 0x01), (0x1019, 0x4c), (0x101a, 0xa8), (0x101b, 0x08), (0x101c, 0x10),
    (0x1025, 0x10), (0x1029, 0x03), (0x102a, 0x1b), (0x1030, 0x0c),
];

fn list(t: &a733::Timing) -> Vec<Step> { let (s, n) = a733::steps(t).unwrap(); s[..n].to_vec() }
fn at(steps: &[Step], step: Step) -> usize { steps.iter().position(|s| *s == step).unwrap_or_else(|| panic!("{step:?} missing")) }
fn tcon_writes(steps: &[Step]) -> Vec<(usize, u32)> { steps.iter().filter_map(|s| match s { Step::Write32(Block::Tcon, o, v) => Some((*o, *v)), _ => None }).collect() }

#[test]
fn for_1080p60_the_steps_give_back_the_firmwares_values() {
    let t = a733::CEA_1080P60;
    assert_eq!((t.htotal(), t.vtotal()), (2200, 1125));
    assert_eq!(a733::frame_composer(&t), FIRMWARE_FC);
    let s = list(&t);
    assert_eq!(tcon_writes(&s), [(0x98, 0x8ca), (0x9c, 0x077f0437), (0xa0, 0x089700bf), (0xa4, 0x08ca0028), (0xa8, 0x002b0004), (0x304, 0x00466000), (0x308, 0x00465000), (0x90, 0x800001f0)]);
    // The top PHY's live 0xE80F5A00 is these factors with the enables and the gate.
    assert_eq!(a733::top_pll(148_500), Some((0x000F_5A00, 0x0003_5000, 0x8000_0000, 0x3000_0000)));
    assert_eq!(0xE800_0000 | 0x000F_5A00, 0xE80F_5A00u32);
    let i2c: Vec<Step> = s.iter().copied().filter(|s| matches!(s, Step::PhyI2c(..))).collect();
    assert_eq!(i2c, [Step::PhyI2c(0x06, 0x0001), Step::PhyI2c(0x10, 0x2080), Step::PhyI2c(0x11, 0x020A), Step::PhyI2c(0x19, 0x0007), Step::PhyI2c(0x0E, 0x8160), Step::PhyI2c(0x09, 0x8188)]);
    for offset in a733::DE_SIZES { assert!(s.contains(&Step::Write32(Block::De, offset, 0x0437_077F)), "{offset:#x}"); }
}

#[test]
fn for_720p60_the_steps_carry_cea_861_and_the_vendors_rows() {
    let t = a733::timing("1280x720").unwrap();
    assert_eq!((t.htotal(), t.vtotal(), t.khz, t.vic), (1650, 750, 74_250, 4));
    let fc = a733::frame_composer(&t);
    let byte = |o: usize| fc.iter().find(|(x, _)| *x == o).unwrap().1;
    // 1280 active, 370 blanking, 720 active, 30 blanking, 110/40 and 5/5 front porch and sync, VIC 4.
    assert_eq!([byte(0x1001), byte(0x1002), byte(0x1003), byte(0x1004), byte(0x1005), byte(0x1006), byte(0x1007)], [0x00, 0x05, 0x72, 0x01, 0xD0, 0x02, 30]);
    assert_eq!([byte(0x1008), byte(0x100A), byte(0x100C), byte(0x100D), byte(0x101C)], [110, 40, 5, 5, 4]);
    let s = list(&t);
    assert_eq!(tcon_writes(&s), [(0x98, 1500), (0x9c, 0x04FF_02CF), (0xa0, 0x0671_0103), (0xa4, 0x05DC_0018), (0xa8, 0x0027_0004), (0x304, 751 << 12), (0x308, 750 << 12), (0x90, 0x8000_0190)]);
    assert!(s.contains(&Step::Update32(Block::TopPhy, 0x20, 0x7F_FFE2, 0x001F_5A00)), "phy_top.c's 0xE81F5A00");
    assert_eq!(a733::phy_writes(74_250).unwrap()[..3], [(0x06, 0x0002), (0x10, 0x1142), (0x11, 0x0214)]);
    for offset in a733::DE_SIZES { assert!(s.contains(&Step::Write32(Block::De, offset, 0x02CF_04FF))); }
}

#[test]
fn the_order_keeps_the_output_safe_while_it_changes() {
    for t in [a733::CEA_720P60, a733::CEA_1080P60] {
        let s = list(&t);
        assert_eq!(s[0], Step::Update32(Block::Tcon, 0x90, a733::TCON_ENABLE, 0), "the timing generator stopped first");
        let gate_off = at(&s, Step::Update32(Block::TopPhy, 0x20, (1 << 27) | (1 << 29), 0));
        let factors = s.iter().position(|x| matches!(x, Step::Update32(Block::TopPhy, 0x20, 0x7F_FFE2, _))).unwrap();
        let lock = at(&s, Step::WaitPllLock);
        let gate_on = at(&s, Step::Update32(Block::TopPhy, 0x20, 0, 1 << 27));
        assert!(gate_off < factors && factors < lock && lock < gate_on);
        let released = at(&s, Step::Mask8(a733::MC_PHYRSTZ, 1, false));
        let slave = at(&s, Step::Write8(a733::PHY_I2CM_SLAVE, 0x69));
        let first_i2c = s.iter().position(|x| matches!(x, Step::PhyI2c(..))).unwrap();
        assert!(gate_on < released && released < slave && slave < first_i2c);
        let tmds = at(&s, Step::WaitTmdsLock);
        let enable = s.iter().rposition(|x| matches!(x, Step::Write32(Block::Tcon, 0x90, v) if v & a733::TCON_ENABLE != 0)).unwrap();
        let de = s.iter().position(|x| matches!(x, Step::Write32(Block::De, ..))).unwrap();
        assert!(first_i2c < tmds && tmds < enable && enable < de);
        assert_eq!(*s.last().unwrap(), Step::Touch8(a733::FC_INVIDCONF));
        assert!(s.len() <= a733::STEPS_MAX);
    }
}

#[test]
fn clocks_and_modes_without_rows_are_refused() {
    assert_eq!(a733::top_pll(108_000), None);
    assert_eq!(a733::phy_writes(297_000), None);
    assert_eq!(a733::timing("3440x1440"), None);
    let odd = a733::Timing { khz: 65_000, ..a733::CEA_720P60 };
    assert!(a733::steps(&odd).is_none());
}

#[test]
fn the_running_timing_is_read_back_from_tcon_tv() {
    assert_eq!(a733::running(0x800001f0, 0x077f0437, 0x089700bf, 0x08ca0028), Some((1920, 1080, 2200, 1125)));
    assert_eq!(a733::running(0x0, 0x077f0437, 0x089700bf, 0x08ca0028), None);
}
