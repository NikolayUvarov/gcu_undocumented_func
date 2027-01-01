// What each client of sunxi_i2c may reach, by its badge (100004-MOB-0006, 100004-KRN-0366): one bus, a range of 7-bit
// addresses, an access. init mints each client with one of these badges; the service refuses by the badge alone, never
// by what a request says. No `mind` here: init, sunxi_i2c and tests/sunxi_i2c_host.rs include it.
#![allow(dead_code)]

/// What a client may do at its addresses.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Access {
    /// Two shapes only: a read alone, or one register byte written then a read after a repeated START. A write alone,
    /// a longer write and an empty probe are refused (100004-KRN-0366, condition 2).
    Read,
    /// Any transfer.
    ReadWrite,
}

/// Addresses `first..=last` of the bus whose controller is at `bus`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Grant { pub bus: u64, pub first: u8, pub last: u8, pub access: Access }

/// The H616's R_I2C (the Zero 3's PMIC bus).
pub const H616_R_I2C: u64 = 0x0708_1400;
/// The H5's TWI0, on the Orange Pi Zero Plus 2's header (pins 3 and 5).
pub const H5_TWI0: u64 = 0x01C2_AC00;
/// The AXP313A's address on the Zero 3's R_I2C (sun50i-h618-orangepi-zero3.dts, `pmic@36`).
pub const AXP313A: u8 = 0x36;

/// axp_pmic (100004-MOB-0007): the Zero 3's AXP313A, read only.
pub const BADGE_AXP313A: u16 = 1;
// Only calendar snapshots from the A733 RTC (205-DRV-0143).
pub const BADGE_HYM8563: u16 = 2;
pub const A733_R_TWI2: u64 = 0x0708_5000;
pub const HYM8563: u8 = 0x51;
pub const RTC_BYTES: usize = 9;
const RTC: Grant = Grant { bus: A733_R_TWI2, first: HYM8563, last: HYM8563, access: Access::Read };

pub fn snapshot(write: &[u8], read: usize) -> bool { write == [0] && read == RTC_BYTES }

// The A733's AXP8191 on S_TWI0, read only, three registers (205-KRN-0389): the LDO switches, BLDO5's and CLDO1's voltages.
pub const BADGE_AXP8191: u16 = 3;
pub const A733_S_TWI0: u64 = 0x0708_3000;
pub const AXP8191: u8 = 0x36;
pub const AXP8191_REGISTERS: [u8; 3] = [0x21, 0x2E, 0x2F];
const RAILS: Grant = Grant { bus: A733_S_TWI0, first: AXP8191, last: AXP8191, access: Access::Read };

/// One of the three registers, one byte back.
pub fn rails(write: &[u8], read: usize) -> bool { write.len() == 1 && AXP8191_REGISTERS.contains(&write[0]) && read == 1 }

// H5 bench only, MPU-6050 with AD0 low. No other sensor addresses.
pub const BADGE_GY521: u16 = 4;
pub const GY521_ADDRESS: u8 = 0x68;
const GY521: Grant = Grant { bus: H5_TWI0, first: GY521_ADDRESS, last: GY521_ADDRESS, access: Access::ReadWrite };

/// Identity, power, one coherent sample or a change between reset sleep and awake.
pub fn gy521(write: &[u8], read: usize) -> bool {
    matches!((write, read), ([0x75] | [0x6b], 1) | ([0x3b], 14) | ([0x6b, 0x00 | 0x40], 0))
}

// The A733's ES8389 codec on TWI7, for audio_gw alone (205-KRN-0399): one register read, or one written.
pub const BADGE_ES8389: u16 = 5;
pub const A733_TWI7: u64 = 0x0251_7000;
pub const ES8389: u8 = 0x10;
const CODEC: Grant = Grant { bus: A733_TWI7, first: ES8389, last: ES8389, access: Access::ReadWrite };

/// One register and one byte back, or one register and its new byte.
pub fn codec(write: &[u8], read: usize) -> bool { matches!((write.len(), read), (1, 1) | (2, 0)) }

// The codec's rail on the AXP8191, for init alone (205-KRN-0399): the switches and BLDO4's voltage read, and one write, the
// switches as Linux runs the board (0xBE, BLDO4 on with the rails that were on). No other value, so no rail goes off by it.
// The service does not know the switches' state: init alone holds this badge, and checks it first (a733_rails::codec_rail).
// Whoever adds a second writer of 0x21 has to change this, or that writer's rail goes off here.
pub const BADGE_ES8389_RAIL: u16 = 6;
pub const ES8389_RAIL_REGISTERS: [u8; 2] = [0x21, 0x2D];
pub const ES8389_RAIL_ON: [u8; 2] = [0x21, 0xBE];
const CODEC_RAIL: Grant = Grant { bus: A733_S_TWI0, first: AXP8191, last: AXP8191, access: Access::ReadWrite };

pub fn codec_rail(write: &[u8], read: usize) -> bool {
    match read { 0 => write == ES8389_RAIL_ON, 1 => write.len() == 1 && ES8389_RAIL_REGISTERS.contains(&write[0]), _ => false }
}

const AXP: Grant = Grant { bus: H616_R_I2C, first: AXP313A, last: AXP313A, access: Access::Read };

/// The grant of `badge`; none for any badge not listed here, 0 among them.
pub fn grant(badge: u16) -> Option<Grant> {
    match badge { BADGE_AXP313A => Some(AXP), BADGE_HYM8563 => Some(RTC), BADGE_AXP8191 => Some(RAILS), BADGE_GY521 => Some(GY521), BADGE_ES8389 => Some(CODEC),
        BADGE_ES8389_RAIL => Some(CODEC_RAIL), _ => None }
}

/// Whether an access allows `write` bytes then `read` bytes.
pub fn shape(access: Access, write: usize, read: usize) -> bool {
    match access { Access::ReadWrite => true, Access::Read => read > 0 && write <= 1 }
}

/// Whether `badge` may make a transfer of `write` bytes then `read` bytes to `address` on the bus at `bus`.
pub fn allows(badge: u16, bus: u64, address: u8, write: usize, read: usize) -> bool {
    grant(badge).is_some_and(|g| g.bus == bus && (g.first..=g.last).contains(&address) && shape(g.access, write, read))
}
