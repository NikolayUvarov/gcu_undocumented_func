// The AIC8800D80's two supplies on the A733 board, as the AXP8191 reports them (205-KRN-0389). No `mind` here: init,
// aic8800 and tests/a733_i2c_host.rs include it. Facts from the vendor's axp2101 driver (linux-orangepi 3de7a14a):
// LDO switches at 0x21 (BLDO5 bit 2, CLDO1 bit 3); each LDO's voltage selector in bits 4:0, 500 mV + 100 mV a step.

/// The slot of aic8800's client of sunxi_i2c#1: SLOT_PRIV's number, which aic8800 never holds. SLOT_DEV1 is SLOT_VFS's
/// number (3), where its firmware scope lands (the 2026-12-16 bench run read Err(Invalid) from vfs_server there).
pub const PMIC_SLOT: usize = 6;
/// The PMIC's address on S_TWI0.
pub const AXP8191: u8 = 0x36;
/// The registers read, in this order: the switches, BLDO5's selector, CLDO1's selector.
pub const REGISTERS: [u8; 3] = [0x21, 0x2E, 0x2F];
const BLDO5_ON: u8 = 1 << 2;
const CLDO1_ON: u8 = 1 << 3;
/// What the radio needs on both.
pub const MICROVOLTS: u32 = 1_800_000;

/// A selector's voltage; none past the regulator's 3.4 V top (selector 29).
pub fn microvolts(selector: u8) -> Option<u32> {
    let step = (selector & 0x1F) as u32;
    (step <= 29).then_some(500_000 + 100_000 * step)
}

/// Both rails' voltages when both are switched on; zero for one that is off.
pub fn read(switches: u8, bldo5: u8, cldo1: u8) -> (u32, u32) {
    let at = |on: bool, selector| if on { microvolts(selector).unwrap_or(0) } else { 0 };
    (at(switches & BLDO5_ON != 0, bldo5), at(switches & CLDO1_ON != 0, cldo1))
}

/// Whether both are on at exactly 1.8 V.
pub fn ready(switches: u8, bldo5: u8, cldo1: u8) -> bool { read(switches, bldo5, cldo1) == (MICROVOLTS, MICROVOLTS) }

// The ES8389's supply is BLDO4, which the firmware leaves off and Linux switches on (205-KRN-0399): with it off the codec
// does not acknowledge (the bench of 2026-12-30, images AI and AJ). init switches it on once, before the codec's gateway.
/// The switches' register and BLDO4's selector.
pub const CODEC_REGISTERS: [u8; 2] = [0x21, 0x2D];
/// The switches as the firmware leaves them and as Linux runs the board: BLDO4 (bit 1) is the only difference.
pub const SWITCHES_BOOT: u8 = 0xBC;
pub const SWITCHES_CODEC: u8 = 0xBE;
/// After the switch, before the codec's first transfer: the device tree's ramp of 1 ms, with room.
pub const CODEC_RAIL_MS: usize = 5;

/// What to do about the codec's rail.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CodecRail { On, SwitchOn, Refused }

/// Only from the two known states of the switches, and only at 1.8 V; anything else is left as it is.
pub fn codec_rail(switches: u8, selector: u8) -> CodecRail {
    if microvolts(selector) != Some(MICROVOLTS) { return CodecRail::Refused; }
    match switches { SWITCHES_CODEC => CodecRail::On, SWITCHES_BOOT => CodecRail::SwitchOn, _ => CodecRail::Refused }
}

// The radio's enable, WLAN_REG_ON, is PM1 in R_PIO (bank M: configuration at +0x30, data at +0x40). init sets it as an
// output and pulses it at boot (205-KRN-0388); aic8800 pulses it again at each start through R_PIO's page in
// R_PIO_SLOT, SLOT_SERIAL's number, which it never holds. The page reaches PL and PM's other pins too (MC-3.1's cost).
pub const PM_MUX: usize = 0x30;
pub const PM_DATA: usize = 0x40;
pub const WLAN_REG_ON: u32 = 1 << 1;
/// PM3, Bluetooth's wake: the chip's Bluetooth takes bytes on its UART only after this pin rose with the patches loaded
/// (205-BLT-0017). init makes it an output, low; aic8800 holds it low while it loads the chip, and raises it then.
pub const BT_WAKE: u32 = 1 << 3;
pub const R_PIO_SLOT: usize = 9;
/// Low, then high, as Linux's aicbsp waits: 50 ms each way at least.
pub const REG_ON_LOW_MS: usize = 50;
pub const REG_ON_HIGH_MS: usize = 100;
