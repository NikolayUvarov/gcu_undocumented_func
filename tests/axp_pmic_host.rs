//! axp_pmic (100004-MOB-0007) against a model of the AXP313A's registers as U-Boot's axp313.c and Linux's
//! axp20x-regulator.c give them: the version, the enables, and the voltage of each rail by its selector. Each read the
//! driver makes is one register byte then a read, the only shape its `read` badge on the bus allows (100004-KRN-0366).
//! Not the board (MC-12.1).
#![allow(dead_code)]
#[path = "../axp_pmic/src/axp313.rs"]
mod axp313;
#[path = "../common/sunxi_i2c_clients.rs"]
mod sunxi_i2c_clients;

use axp313::{Rail, RAILS};

struct Chip { regs: [u8; 256], transfers: Vec<(u8, usize)> }
impl axp313::Bus for Chip {
    type Error = ();
    fn read(&mut self, register: u8, out: &mut [u8]) -> Result<(), ()> {
        self.transfers.push((register, out.len()));
        for (i, b) in out.iter_mut().enumerate() { *b = self.regs[register as usize + i]; }
        Ok(())
    }
}

// The Zero 3's tree: DCDC1 vdd-gpu-sys 0.81-0.99 V, DCDC2 vdd-cpu 0.81-1.1 V, DCDC3 vdd-dram 1.1 V, ALDO1 1.8 V, DLDO1 3.3 V.
fn zero3() -> Chip {
    let mut regs = [0u8; 256];
    for (r, v) in [(0x03, 0x4B), (0x10, 0x1F), (0x13, 0x2A), (0x14, 0x3C), (0x15, 0x3C), (0x16, 0x0D), (0x17, 0x1C)] { regs[r] = v; }
    Chip { regs, transfers: vec![] }
}

#[test]
fn the_chip_and_its_rails_are_read_in_three_register_reads() {
    let mut chip = zero3();
    let r = axp313::read(&mut chip).unwrap();
    assert_eq!(axp313::chip(r.version), Some("AXP313A"));
    let mv: Vec<_> = r.rails.iter().map(|x| (x.rail, x.on, x.millivolts)).collect();
    assert_eq!(mv, [(Rail::Dcdc1, true, Some(920)), (Rail::Dcdc2, true, Some(1100)), (Rail::Dcdc3, true, Some(1100)), (Rail::Aldo1, true, Some(1800)), (Rail::Dldo1, true, Some(3300))]);
    assert_eq!(chip.transfers, [(0x03, 1), (0x10, 1), (0x13, 5)]);
    for (_, read) in chip.transfers {
        assert!(sunxi_i2c_clients::allows(sunxi_i2c_clients::BADGE_AXP313A, sunxi_i2c_clients::H616_R_I2C, sunxi_i2c_clients::AXP313A, 1, read));
    }
}

#[test]
fn an_output_off_and_a_selector_past_its_steps_are_said() {
    let mut chip = zero3();
    chip.regs[0x10] = 0x17; // ALDO1 off
    chip.regs[0x17] = 0x1F; // DLDO1 at 31, past 3.5 V
    let r = axp313::read(&mut chip).unwrap();
    assert!(!r.rails[3].on && r.rails[4].on);
    assert_eq!(r.rails[4].millivolts, None);
}

#[test]
fn each_rails_steps_are_linuxs() {
    let d1 = Rail::Dcdc1;
    assert_eq!([0, 70, 71, 87, 88, 106].map(|s| d1.millivolts(s)), [Some(500), Some(1200), Some(1220), Some(1540), Some(1600), Some(3400)]);
    assert_eq!(d1.millivolts(107), None);
    assert_eq!(Rail::Dcdc2.millivolts(87), Some(1540));
    assert_eq!(Rail::Dcdc2.millivolts(88), None);
    assert_eq!(Rail::Dcdc3.millivolts(102), Some(1840));
    assert_eq!(Rail::Dcdc3.millivolts(103), None);
    for ldo in [Rail::Aldo1, Rail::Dldo1] { assert_eq!((ldo.millivolts(0), ldo.millivolts(30), ldo.millivolts(31)), (Some(500), Some(3500), None)); }
    assert_eq!(Rail::Dcdc1.millivolts(0x80 | 42), Some(920), "bit 7 is not the selector's");
    assert_eq!(RAILS.len(), 5);
}

#[test]
fn the_version_under_u_boots_mask() {
    assert_eq!(axp313::chip(0x4B), Some("AXP313A"));
    assert_eq!(axp313::chip(0x4B | 0x30), Some("AXP313A"));
    assert_eq!(axp313::chip(0x4C), Some("AXP313B"));
    assert_eq!(axp313::chip(0x48), Some("AXP1530"));
    assert_eq!(axp313::chip(0x00), None);
}
