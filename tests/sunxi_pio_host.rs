//! One pin of the H5's and the H616's PIO (100004-MOB-0036): each operation one masked write of that pin's bits alone,
//! at the offsets Linux's pinctrl-sunxi.c gives. Host only (MC-12.1).
#[path = "../common/sunxi_pio.rs"] mod pio;
use pio::*;

#[test]
fn the_h5s_twi0_pins_and_the_zero_3s_r_i2c_pins_match_the_masked_writes_init_makes() {
    // 100004-KRN-0366's lists: PA11 and PA12 as function 2 in PA_CFG1; PL0 and PL1 as function 3 in PL_CFG0.
    let (a11, a12) = (parse(Soc::H5, "PA11").unwrap(), parse(Soc::H5, "PA12").unwrap());
    let (f11, f12) = (a11.function(Soc::H5, 2), a12.function(Soc::H5, 2));
    assert_eq!((f11.offset, f11.mask | f12.mask, f11.value | f12.value), (0x04, 0x0007_7000, 0x0002_2000));
    let (p11, p12) = (a11.pull(Pull::Up), a12.pull(Pull::Up));
    assert_eq!((p11.offset, p11.mask | p12.mask, p11.value | p12.value), (0x1C, 0x03C0_0000, 0x0140_0000));
    let (l0, l1) = (parse(Soc::H616, "PL0").unwrap(), parse(Soc::H616, "PL1").unwrap());
    assert_eq!(l0.block, Block::RPio);
    let (g0, g1) = (l0.function(Soc::H616, 3), l1.function(Soc::H616, 3));
    assert_eq!((g0.offset, g0.mask | g1.mask, g0.value | g1.value), (0x00, 0xFF, 0x33));
}

#[test]
fn level_input_and_pull_touch_one_pin() {
    let p = parse(Soc::H616, "PC17").unwrap();
    assert_eq!(p.level(true), Masked { offset: 2 * 0x24 + 0x10, mask: 1 << 17, value: 1 << 17 });
    assert_eq!(p.level(false).value, 0);
    assert_eq!(p.input(), (0x58, 17));
    assert_eq!(p.pull(Pull::Down), Masked { offset: 0x48 + 0x20, mask: 3 << 2, value: 2 << 2 });
    assert_eq!(p.function(Soc::H616, 1), Masked { offset: 0x48 + 8, mask: 0xF << 4, value: 1 << 4 });
}

#[test]
fn edges_live_in_the_banks_that_have_them() {
    // The H5: PA, PF, PG; the H616: PA and PC-PI.
    let pa7 = parse(Soc::H5, "PA7").unwrap();
    let (cfg, ctl, status) = pa7.edge(Soc::H5, Edge::Falling).unwrap();
    assert_eq!((cfg, ctl, status), (Masked { offset: 0x200, mask: 0xF << 28, value: 1 << 28 }, Masked { offset: 0x210, mask: 1 << 7, value: 1 << 7 }, (0x214, 7)));
    let pg9 = parse(Soc::H5, "PG9").unwrap();
    assert_eq!(pg9.edge(Soc::H5, Edge::Both).unwrap().0, Masked { offset: 0x200 + 2 * 0x20 + 4, mask: 0xF << 4, value: 4 << 4 });
    assert!(parse(Soc::H5, "PC3").unwrap().edge(Soc::H5, Edge::Rising).is_none(), "the H5's PC has no interrupt");
    let ph4 = parse(Soc::H616, "PH4").unwrap();
    assert_eq!(ph4.eint_bank(Soc::H616), Some(6));
    assert!(parse(Soc::H616, "PC3").unwrap().edge(Soc::H616, Edge::Rising).is_some());
}

#[test]
fn names_outside_the_socs_banks_are_refused() {
    for (soc, name) in [(Soc::H5, "PB0"), (Soc::H5, "PH1"), (Soc::H616, "PB0"), (Soc::H616, "PJ0"), (Soc::H5, "PA32"), (Soc::H5, "XA1"), (Soc::H5, "P"), (Soc::H616, "PA")] {
        assert_eq!(parse(soc, name), None, "{name}");
    }
}
