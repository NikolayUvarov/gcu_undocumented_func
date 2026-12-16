// The AIC8800D80's two supplies on the A733 board, as the AXP8191 reports them (205-KRN-0389). No `mind` here: init,
// aic8800 and tests/a733_i2c_host.rs include it. Facts from the vendor's axp2101 driver (linux-orangepi 3de7a14a):
// LDO switches at 0x21 (BLDO5 bit 2, CLDO1 bit 3); each LDO's voltage selector in bits 4:0, 500 mV + 100 mV a step.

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
