// Everest ES8389 audio codec on I2C (205-DRV-0156): the registers it is set to for 48 kHz, 16-bit I2S, MCLK 12.288 MHz on
// its pin, the SoC driving the clocks. Order and values are the board's own driver's (linux-orangepi 3de7a14a,
// bsp/drivers/sound/codecs/es8323.c, which holds the ES8389's; GPL, facts only) and match the registers read while Linux
// played and captured 48 kHz on the Orange Pi 4 Pro; hwdocs/es8389.md.
#![allow(dead_code)]

/// The codec's 7-bit address on the Orange Pi 4 Pro's TWI7.
pub const I2C_ADDRESS: u8 = 0x10;
/// Its identity: registers 0xFD and 0xFE read these.
pub const CHIP_ID: [(u8, u8); 2] = [(0xFD, 0x83), (0xFE, 0x89)];

/// Serial port of the ADC and of the DAC: 16-bit I2S (0x60), both mute bits of each (3).
pub const ADC_PORT: u8 = 0x20;
pub const DAC_PORT: u8 = 0x40;
const MUTED: u8 = 0x63;
const OPEN: u8 = 0x60;
/// The state machine, in bits 4:0: 13 once the analogue part runs.
pub const STATE: u8 = 0xF1;
pub const STATE_ON: u8 = 13;
/// Digital mix of what the DAC plays into what the ADC gives, bits 7:6 (one a channel): a loopback inside the codec.
pub const ADC_MIX: u8 = 0x31;

/// Reset, the analogue references, the ports muted, the clocks at rest.
pub const SETUP: [(u8, u8); 59] = [
    (0xF3, 0x00), (0x00, 0x7E), (0xF3, 0x38), (0x24, 0x64), (0x25, 0x04), (0x45, 0x03),
    (0x60, 0x2A), (0x61, 0xC9), (0x62, 0x4F), (0x63, 0x06), (0x6B, 0x00), (0x6D, 0x28),
    (0x6E, 0xAA), (0x6F, 0x66), (0x70, 0x99), (0x23, 0x20),
    // Input 1 into both amplifiers, 30 dB: as the board's Ubuntu has them.
    (0x72, 0x1A), (0x73, 0x1A),
    (0x10, 0xC4), (0x01, 0x08), (0xF1, 0x00), (0x12, 0x01), (0x13, 0x01), (0x14, 0x01), (0x15, 0x01),
    (0x17, 0x09), (0x1A, 0x01), (0x1B, 0x01), (0x1C, 0x11),
    (0x02, 0x00), (0x05, 0x10), (0x06, 0x00), (0x07, 0xC0), (0x08, 0x00), (0x09, 0xC0), (0x0A, 0x80),
    (0x0B, 0x04), (0x0C, 0x01), (0x0D, 0x00), (0x0F, 0x00), (0x2F, 0xC0), (0x30, 0xF4), (0x43, 0x10),
    (0x49, 0x0F), (0x4C, 0xC0), (0x00, 0x00), (0x03, 0xC1), (0x00, 0x01), (0x4D, 0x02), (0x2A, 0x00),
    (ADC_PORT, MUTED), (DAC_PORT, MUTED),
    // Every digital volume at 0 dB, nothing mixed from one side into the other.
    (0x27, 0xBF), (0x28, 0xBF), (ADC_MIX, 0x00), (0x44, 0x00), (0x46, 0xBF), (0x47, 0xBF), (0x48, 0xBE),
];
/// The clock tree for 48 kHz at 256 fs.
pub const CLOCKS: [(u8, u8); 21] = [
    (0x04, 0x01), (0x05, 0x41), (0x06, 0x04), (0x07, 0xD0), (0x08, 0x10), (0x09, 0xD1), (0x0A, 0x80), (0x0F, 0x40),
    (0x11, 0x00), (0x21, 0x1F), (0x22, 0x7F), (0x26, 0xBF), (0x30, 0xF4), (0x41, 0x7F), (0x42, 0x7F), (0x43, 0x10),
    (0xF0, 0x12), (0xF1, 0x00), (0x16, 0x35), (0x18, 0x91), (0x19, 0x28),
];
/// The analogue part on; MCLK must run. After it BIAS_MS, then DAC_RELEASE.
pub const BIAS: [(u8, u8); 7] = [(0x69, 0x23), (0x61, 0xD9), (0x64, 0x8F), (0x10, 0xE4), (0x00, 0x01), (0x03, 0xC3), (0x24, 0x6A)];
pub const BIAS_MS: u32 = 70;
pub const DAC_RELEASE: (u8, u8) = (0x4D, 0x00);
/// How long after the ports open the state is read, and what is written if it is not on by then.
pub const STATE_MS: u32 = 15;
pub const AGAIN: [(u8, u8); 6] = [(0x69, 0x23), (0x61, 0xF9), (0x64, 0x8F), (0x10, 0xE4), (0x00, 0x01), (0x03, 0xC3)];
/// The analogue part's control, and its bit that the codec sets by itself once it runs: D9 written read F9 on the board.
const ANALOGUE: u8 = 0x61;
pub const ANALOGUE_OWN: u8 = 1 << 5;
/// Registers that read as the codec's state, not as what was written.
pub const STATUS: [u8; 4] = [0x10, 0x60, STATE, 0xF3];

/// One register access over I2C.
pub trait Bus {
    type Error;
    fn read(&mut self, register: u8) -> Result<u8, Self::Error>;
    fn write(&mut self, register: u8, value: u8) -> Result<(), Self::Error>;
    fn wait_ms(&mut self, ms: u32);
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fault<E> {
    Bus(E),
    /// Another chip answers at this address: the two identity registers.
    Chip([u8; 2]),
    /// A register that does not keep what was written: (register, written, read).
    Register(u8, u8, u8),
    /// The analogue part does not start: STATE's value after the second try. MCLK missing is one cause.
    State(u8),
}

/// The codec identified, set for 48 kHz and opened both ways, every register read back; whether it took a second start,
/// as it does under Linux on the board. MCLK, BCLK and LRCK must run before this.
pub fn start<B: Bus>(bus: &mut B) -> Result<bool, Fault<B::Error>> {
    let mut id = [0; 2];
    for (read, (register, _)) in id.iter_mut().zip(CHIP_ID) { *read = bus.read(register).map_err(Fault::Bus)?; }
    if id != CHIP_ID.map(|(_, value)| value) { return Err(Fault::Chip(id)); }
    let mut held = [None; 256];
    let mut put = |bus: &mut B, list: &[(u8, u8)]| -> Result<(), Fault<B::Error>> {
        for &(register, value) in list {
            bus.write(register, value).map_err(Fault::Bus)?;
            held[register as usize] = Some(value);
        }
        Ok(())
    };
    put(bus, &SETUP)?;
    put(bus, &CLOCKS)?;
    put(bus, &BIAS)?;
    bus.wait_ms(BIAS_MS);
    put(bus, &[DAC_RELEASE, (DAC_PORT, OPEN), (ADC_PORT, OPEN)])?;
    bus.wait_ms(STATE_MS);
    let on = |bus: &mut B| bus.read(STATE).map(|s| (s & 0x1F == STATE_ON, s)).map_err(Fault::Bus);
    let again = !on(bus)?.0;
    if again {
        put(bus, &AGAIN)?;
        put(bus, &[DAC_RELEASE])?;
        bus.wait_ms(BIAS_MS);
        let (running, state) = on(bus)?;
        if !running { return Err(Fault::State(state)); }
    }
    for (register, value) in held.iter().enumerate().filter_map(|(r, v)| v.map(|v| (r as u8, v))) {
        if STATUS.contains(&register) { continue; }
        let read = bus.read(register).map_err(Fault::Bus)?;
        let own = if register == ANALOGUE { ANALOGUE_OWN } else { 0 };
        if (read ^ value) & !own != 0 { return Err(Fault::Register(register, value, read)); }
    }
    Ok(again)
}
