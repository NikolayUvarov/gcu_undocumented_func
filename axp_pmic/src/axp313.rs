//! The X-Powers AXP313A's registers as U-Boot's drivers/power/axp313.c and Linux's axp20x-regulator.c give them
//! (100004-MOB-0007): its version at 0x03, the outputs' enables at 0x10, and each rail's voltage selector at 0x13-0x17.
//! Read only: nothing here writes the chip. No `mind` here: tests/axp_pmic_host.rs.
#![allow(dead_code)]

/// The chip's registers, as one register byte then a read.
pub trait Bus {
    type Error;
    fn read(&mut self, register: u8, out: &mut [u8]) -> Result<(), Self::Error>;
}

pub const VERSION: u8 = 0x03;
/// U-Boot's AXP313_CHIP_VERSION_MASK and the values it names.
pub const VERSION_MASK: u8 = 0xCF;
pub const AXP1530: u8 = 0x48;
pub const AXP313A: u8 = 0x4B;
pub const AXP313B: u8 = 0x4C;
pub const OUTPUT_CONTROL: u8 = 0x10;
pub const DCDC1_CONTROL: u8 = 0x13;
/// The registers a client may read through pmic.wit: 0x00-0x2F, the chip's documented ones and the gaps between them.
pub const REGISTERS: u16 = 0x30;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Rail { Dcdc1, Dcdc2, Dcdc3, Aldo1, Dldo1 }

/// The rails in register order: their enable bit in OUTPUT_CONTROL is their index, their selector DCDC1_CONTROL + index.
pub const RAILS: [Rail; 5] = [Rail::Dcdc1, Rail::Dcdc2, Rail::Dcdc3, Rail::Aldo1, Rail::Dldo1];

impl Rail {
    pub fn name(self) -> &'static str {
        match self { Rail::Dcdc1 => "DCDC1", Rail::Dcdc2 => "DCDC2", Rail::Dcdc3 => "DCDC3", Rail::Aldo1 => "ALDO1", Rail::Dldo1 => "DLDO1" }
    }

    /// The selector's bits: 7 for the DCDCs, 5 for the LDOs.
    pub fn mask(self) -> u8 { match self { Rail::Aldo1 | Rail::Dldo1 => 0x1F, _ => 0x7F } }

    /// The voltage a selector gives, in millivolts; None past the rail's last step. Linux's ranges: DCDC1 0.5-1.2 V by
    /// 10 mV (0-70), 1.22-1.54 V by 20 mV (71-87), 1.6-3.4 V by 100 mV (88-106); DCDC2 the first two; DCDC3 0.5-1.2 V
    /// by 10 mV and 1.22-1.84 V by 20 mV (71-102); the LDOs 0.5-3.5 V by 100 mV.
    pub fn millivolts(self, selector: u8) -> Option<u32> {
        let s = (selector & self.mask()) as u32;
        let low = |s: u32| if s <= 70 { Some(500 + 10 * s) } else { None };
        let mid = |s: u32, last: u32| if (71..=last).contains(&s) { Some(1220 + 20 * (s - 71)) } else { None };
        match self {
            Rail::Dcdc1 => low(s).or(mid(s, 87)).or(if (88..=106).contains(&s) { Some(1600 + 100 * (s - 88)) } else { None }),
            Rail::Dcdc2 => low(s).or(mid(s, 87)),
            Rail::Dcdc3 => low(s).or(mid(s, 102)),
            Rail::Aldo1 | Rail::Dldo1 => if s <= 30 { Some(500 + 100 * s) } else { None },
        }
    }
}

/// The chip's name for a version register's value, under U-Boot's mask.
pub fn chip(version: u8) -> Option<&'static str> {
    match version & VERSION_MASK { AXP313A => Some("AXP313A"), AXP313B => Some("AXP313B"), AXP1530 => Some("AXP1530"), _ => None }
}

/// One rail as read: enabled, its selector, its voltage.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Reading { pub rail: Rail, pub on: bool, pub selector: u8, pub millivolts: Option<u32> }

/// What the chip says: its version register, the output control, and each rail.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Report { pub version: u8, pub outputs: u8, pub rails: [Reading; 5] }

/// Reads the version, the enables and the five selectors: three transfers, each one register byte then a read.
pub fn read<B: Bus>(bus: &mut B) -> Result<Report, B::Error> {
    let mut version = [0u8; 1];
    bus.read(VERSION, &mut version)?;
    let mut outputs = [0u8; 1];
    bus.read(OUTPUT_CONTROL, &mut outputs)?;
    let mut selectors = [0u8; 5];
    bus.read(DCDC1_CONTROL, &mut selectors)?;
    let rails = core::array::from_fn(|i| {
        let rail = RAILS[i];
        Reading { rail, on: outputs[0] & (1 << i) != 0, selector: selectors[i] & rail.mask(), millivolts: rail.millivolts(selectors[i]) }
    });
    Ok(Report { version: version[0], outputs: outputs[0], rails })
}
