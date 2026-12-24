// Everest ES8389 audio codec on I2C: registers and the reference driver's sequences as data, with an executor (205-DRV-0156).
// Interface facts read from Linux sound/soc/codecs/es8389.{c,h} (GPL-2.0-only, no code taken); hwdocs/a733-audio.md.
#![allow(dead_code)]

/// The codec's 7-bit address on the Orange Pi 4 Pro's TWI7.
pub const I2C_ADDRESS: u8 = 0x10;

pub const RESET: u8 = 0x00;
pub const MASTER_MODE: u8 = 0x01;
pub const MASTER_CLK: u8 = 0x02;
pub const CLK_OFF1: u8 = 0x03;
pub const CLK_DIV1: u8 = 0x04;
pub const CLK_MUL: u8 = 0x05;
pub const CLK_MUX1: u8 = 0x06;
pub const CLK_MUX2: u8 = 0x07;
pub const CLK_CTL1: u8 = 0x08;
pub const CLK_CTL2: u8 = 0x09;
pub const CLK_CTL3: u8 = 0x0A;
pub const SCLK_DIV: u8 = 0x0B;
pub const LRCK_DIV1: u8 = 0x0C;
pub const LRCK_DIV2: u8 = 0x0D;
pub const CLK_OFF2: u8 = 0x0E;
pub const OSC_CLK: u8 = 0x0F;
pub const CSM_JUMP: u8 = 0x10;
pub const CLK_DIV2: u8 = 0x11;
pub const SYSTEM12: u8 = 0x12;
pub const SYSTEM13: u8 = 0x13;
pub const SYSTEM14: u8 = 0x14;
pub const SYSTEM15: u8 = 0x15;
pub const SYSTEM16: u8 = 0x16;
pub const SYSTEM17: u8 = 0x17;
pub const SYSTEM18: u8 = 0x18;
pub const SYSTEM19: u8 = 0x19;
pub const SYSTEM1A: u8 = 0x1A;
pub const SYSTEM1B: u8 = 0x1B;
pub const SYSTEM1C: u8 = 0x1C;
pub const ADC_FORMAT_MUTE: u8 = 0x20;
pub const ADC_OSR: u8 = 0x21;
pub const ADC_DSP: u8 = 0x22;
pub const ADC_MODE: u8 = 0x23;
pub const ADC_HPF1: u8 = 0x24;
pub const ADC_HPF2: u8 = 0x25;
pub const OSR_VOL: u8 = 0x26;
pub const ADCL_VOL: u8 = 0x27;
pub const ADCR_VOL: u8 = 0x28;
pub const ALC_CTL: u8 = 0x29;
pub const PTDM_SLOT: u8 = 0x2A;
pub const ALC_ON: u8 = 0x2B;
pub const ALC_TARGET: u8 = 0x2C;
pub const ALC_GAIN: u8 = 0x2D;
pub const SYSTEM2E: u8 = 0x2E;
pub const ADC_MUTE: u8 = 0x2F;
pub const SYSTEM30: u8 = 0x30;
pub const ADC_RESET: u8 = 0x31;
pub const DAC_FORMAT_MUTE: u8 = 0x40;
pub const DAC_DSM_OSR: u8 = 0x41;
pub const DAC_DSP_OSR: u8 = 0x42;
pub const DAC_MISC: u8 = 0x43;
pub const DAC_MIX: u8 = 0x44;
pub const DAC_INV: u8 = 0x45;
pub const DACL_VOL: u8 = 0x46;
pub const DACR_VOL: u8 = 0x47;
pub const MIX_VOL: u8 = 0x48;
pub const DAC_RAMP: u8 = 0x49;
pub const SYSTEM4C: u8 = 0x4C;
pub const DAC_RESET: u8 = 0x4D;
pub const VMID: u8 = 0x60;
pub const ANA_CTL1: u8 = 0x61;
pub const ANA_VSEL: u8 = 0x62;
pub const ANA_CTL2: u8 = 0x63;
pub const ADC_EN: u8 = 0x64;
pub const HPSW: u8 = 0x69;
pub const LOW_POWER1: u8 = 0x6B;
pub const LOW_POWER2: u8 = 0x6C;
pub const DMIC_EN: u8 = 0x6D;
pub const PGA_SW: u8 = 0x6E;
pub const MOD_SW1: u8 = 0x6F;
pub const MOD_SW2: u8 = 0x70;
pub const MOD_SW3: u8 = 0x71;
pub const MIC1_GAIN: u8 = 0x72;
pub const MIC2_GAIN: u8 = 0x73;
pub const CHIP_MISC: u8 = 0xF0;
pub const CSM_STATE1: u8 = 0xF1;
pub const PULL_DOWN: u8 = 0xF2;
pub const ISO_CTL: u8 = 0xF3;
pub const CSM_STATE2: u8 = 0xF4;
pub const CHIP_ID0: u8 = 0xFD;
pub const CHIP_ID1: u8 = 0xFE;
/// The driver reads this register once at init and keeps it as the chip's version.
pub const VERSION: u8 = 0xFF;

/// Serial format field of ADC_FORMAT_MUTE and DAC_FORMAT_MUTE: I2S is 0.
pub const FORMAT_MASK: u8 = 0x1C;
pub const FORMAT_I2S: u8 = 0x00;
/// Word length field of the same registers.
pub const WORD_MASK: u8 = 0xE0;
/// Soft-mute bits of the same registers (both set: muted).
pub const MUTE_MASK: u8 = 0x03;
/// MASTER_MODE bit 0: the codec drives BCLK/LRCK; clear for a consumer of the SoC's clocks.
pub const MASTER_EN: u8 = 0x01;
/// HPSW bit the bias-on sequence sets.
pub const HPSW_ON: u8 = 0x20;
/// DMIC_EN bit 7: digital microphone selected (the driver's coefficient choice reads it).
pub const DMIC_SELECTED: u8 = 0x80;
/// CSM_STATE1 reads this when the codec's state machine is on; 7 in standby.
pub const CSM_ON: u8 = 13;
pub const CSM_STANDBY: u8 = 7;

/// One step of a sequence; Delay is a minimum in milliseconds.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Op {
    Write(u8, u8),
    Update(u8, u8, u8),
    Read(u8),
    Delay(u32),
}
use Op::*;

/// Probe-time init (the driver's es8389_init): version read first, both paths muted last.
pub const INIT: &[Op] = &[
    Read(VERSION),
    Write(ISO_CTL, 0x56),
    Write(RESET, 0x7E),
    Write(ISO_CTL, 0x38),
    Write(ADC_HPF1, 0x64),
    Write(ADC_HPF2, 0x04),
    Write(DAC_INV, 0x03),
    Write(VMID, 0x2A),
    Write(ANA_CTL1, 0xC9),
    Write(ANA_VSEL, 0x4F),
    Write(ANA_CTL2, 0x06),
    Write(LOW_POWER1, 0x00),
    Write(DMIC_EN, 0x16),
    Write(PGA_SW, 0xAA),
    Write(MOD_SW1, 0x66),
    Write(MOD_SW2, 0x99),
    Write(ADC_MODE, 0x00),
    Update(DMIC_EN, 0xC0, 0x00),
    Update(ADC_MODE, 0x03, 0x00),
    Update(MIC1_GAIN, 0x70, 0x10),
    Update(MIC2_GAIN, 0x70, 0x10),
    Write(CSM_JUMP, 0xC4),
    Write(MASTER_MODE, 0x08),
    Write(CSM_STATE1, 0x00),
    Write(SYSTEM12, 0x01),
    Write(SYSTEM13, 0x01),
    Write(SYSTEM14, 0x01),
    Write(SYSTEM15, 0x01),
    Write(SYSTEM16, 0x35),
    Write(SYSTEM17, 0x09),
    Write(SYSTEM18, 0x91),
    Write(SYSTEM19, 0x28),
    Write(SYSTEM1A, 0x01),
    Write(SYSTEM1B, 0x01),
    Write(SYSTEM1C, 0x11),
    Write(CHIP_MISC, 0x13),
    Write(MASTER_CLK, 0x00),
    Write(CLK_DIV1, 0x00),
    Write(CLK_MUL, 0x10),
    Write(CLK_MUX1, 0x00),
    Write(CLK_MUX2, 0xC0),
    Write(CLK_CTL1, 0x00),
    Write(CLK_CTL2, 0xC0),
    Write(CLK_CTL3, 0x80),
    Write(SCLK_DIV, 0x04),
    Write(LRCK_DIV1, 0x01),
    Write(LRCK_DIV2, 0x00),
    Write(OSC_CLK, 0x10),
    Write(ADC_OSR, 0x1F),
    Write(ADC_DSP, 0x7F),
    Write(ADC_MUTE, 0xC0),
    Write(SYSTEM30, 0xF4),
    Write(DAC_DSM_OSR, 0x7F),
    Write(DAC_DSP_OSR, 0x7F),
    Write(DAC_MISC, 0x10),
    Write(DAC_RAMP, 0x0F),
    Write(SYSTEM4C, 0xC0),
    Write(RESET, 0x00),
    Write(CLK_OFF1, 0xC1),
    Write(RESET, 0x01),
    Write(DAC_RESET, 0x02),
    Update(ADC_FORMAT_MUTE, MUTE_MASK, MUTE_MASK),
    Update(DAC_FORMAT_MUTE, MUTE_MASK, MUTE_MASK),
];

/// Bias on (set_bias_level ON); MCLK must already run.
pub const BIAS_ON: &[Op] = &[
    Update(HPSW, HPSW_ON, HPSW_ON),
    Write(ANA_CTL1, 0xD9),
    Write(ADC_EN, 0x8F),
    Write(CSM_JUMP, 0xE4),
    Write(RESET, 0x01),
    Write(CLK_OFF1, 0xC3),
];

/// Standby (es8389_standby): run after probe's init and on every power-down; MCLK may stop after it.
pub const STANDBY: &[Op] = &[
    Update(ADC_HPF1, 0x0F, 0x04),
    Update(ADC_HPF2, 0x0F, 0x04),
    Write(CSM_JUMP, 0xD4),
    Delay(70),
    Write(ANA_CTL1, 0x59),
    Write(ADC_EN, 0x00),
    Write(CLK_OFF1, 0x00),
    Write(RESET, 0x3E),
    Update(DAC_INV, 0x80, 0x80),
    Delay(8),
    Update(DAC_INV, 0x80, 0x00),
];

/// Playback mute and unmute (mute_stream); the driver checks CSM_STATE1 before an unmute.
pub const MUTE_PLAYBACK: &[Op] = &[Update(DAC_FORMAT_MUTE, MUTE_MASK, MUTE_MASK)];
pub const UNMUTE_PLAYBACK: &[Op] = &[Update(DAC_FORMAT_MUTE, MUTE_MASK, 0x00)];
/// Before a playback unmute, only when VERSION read 0.
pub const DAC_RESET_VERSION0: &[Op] = &[Write(DAC_RESET, 0x00), Delay(70)];

/// Power off (the driver's remove and I2C shutdown), before the supplies go.
pub const POWER_OFF: &[Op] = &[
    Write(MASTER_MODE, 0x28),
    Write(HPSW, 0x00),
    Write(VMID, 0x00),
    Write(RESET, 0x00),
    Write(CSM_JUMP, 0xCC),
    Delay(500),
    Write(CSM_JUMP, 0x00),
    Write(ANA_CTL1, 0x08),
    Write(ISO_CTL, 0xC1),
    Write(PULL_DOWN, 0x00),
];

/// set_fmt for I2S with the codec consuming BCLK and LRCK: MASTER_MODE stays as init left it (bit 0 clear).
pub const FORMAT_I2S_CONSUMER: &[Op] = &[
    Update(ADC_FORMAT_MUTE, FORMAT_MASK, FORMAT_I2S),
    Update(DAC_FORMAT_MUTE, FORMAT_MASK, FORMAT_I2S),
];

/// Sample word length the codec reads from each slot.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Width {
    S16,
    S32,
}

impl Width {
    pub fn bits(self) -> u8 {
        match self {
            Width::S16 => 0x60,
            Width::S32 => 0x80,
        }
    }
}

/// DVDD as the driver classifies its regulator: 1.8-2.0 V is 1.8 V, anything else 3.3 V.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Dvdd {
    V1_8,
    V3_3,
}

impl Dvdd {
    pub fn from_microvolts(uv: u32) -> Dvdd {
        if (1_800_000..=2_000_000).contains(&uv) {
            Dvdd::V1_8
        } else {
            Dvdd::V3_3
        }
    }

    fn bit(self) -> u8 {
        match self {
            Dvdd::V1_8 => 0,
            Dvdd::V3_3 => 1,
        }
    }
}

/// Registers a coefficient row sets, in the driver's order; Some(mask) is a masked update.
pub const COEFF_REGS: [(u8, Option<u8>); 21] = [
    (CLK_DIV1, None),
    (CLK_MUL, None),
    (CLK_MUX1, None),
    (CLK_MUX2, None),
    (CLK_CTL1, None),
    (CLK_CTL2, None),
    (CLK_CTL3, None),
    (OSC_CLK, Some(0xC0)),
    (CLK_DIV2, None),
    (ADC_OSR, None),
    (ADC_DSP, None),
    (OSR_VOL, None),
    (SYSTEM30, Some(0xC0)),
    (DAC_DSM_OSR, None),
    (DAC_DSP_OSR, None),
    (DAC_MISC, Some(0x81)),
    (CHIP_MISC, Some(0x72)),
    (CSM_STATE1, None),
    (SYSTEM16, None),
    (SYSTEM18, None),
    (SYSTEM19, None),
];

/// One coefficient row: values for COEFF_REGS; dvdd and dmic match any value when even, else their low bit.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Coeff {
    pub rate: u32,
    pub mclk: u32,
    pub values: [u8; 21],
    pub dvdd: u8,
    pub dmic: u8,
}

impl Coeff {
    pub fn admits(&self, dvdd: Dvdd, dmic: bool) -> bool {
        let fits = |field: u8, bit: u8| field % 2 == 0 || field & 1 == bit;
        fits(self.dvdd, dvdd.bit()) && fits(self.dmic, dmic as u8)
    }
}

const ROW_256FS: [u8; 21] = [
    0x01, 0x41, 0x04, 0xD0, 0x10, 0xC1, 0x80, 0x40, 0x00, 0x1F, 0x7F, 0xBF, 0xC0, 0x7F, 0x7F, 0x00, 0x12, 0x00, 0x35, 0x91, 0x28,
];

/// The driver's rows for 256 fs only: 44.1 kHz at 11.2896 MHz and 48 kHz at 12.288 MHz (both admit any DVDD).
pub const COEFFS: [Coeff; 2] = [
    Coeff { rate: 44_100, mclk: 11_289_600, values: ROW_256FS, dvdd: 2, dmic: 2 },
    Coeff { rate: 48_000, mclk: 12_288_000, values: ROW_256FS, dvdd: 2, dmic: 2 },
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refusal {
    Rate(u32),
    Mclk(u32),
    Volume(i32),
}

/// The row for this rate and MCLK; Linux only warns when none fits, this refuses.
pub fn coeff(rate: u32, mclk: u32, dvdd: Dvdd, dmic: bool) -> Result<&'static Coeff, Refusal> {
    if !COEFFS.iter().any(|c| c.rate == rate) {
        return Err(Refusal::Rate(rate));
    }
    COEFFS.iter().find(|c| c.rate == rate && c.mclk == mclk && c.admits(dvdd, dmic)).ok_or(Refusal::Mclk(mclk))
}

pub const HW_PARAMS_OPS: usize = 2 + COEFF_REGS.len();

/// hw_params with MCLK on the MCLK pin: word length into both format registers, then the row's clock registers.
pub fn hw_params(rate: u32, mclk: u32, width: Width, dvdd: Dvdd, dmic: bool) -> Result<[Op; HW_PARAMS_OPS], Refusal> {
    let row = coeff(rate, mclk, dvdd, dmic)?;
    let mut ops = [Delay(0); HW_PARAMS_OPS];
    ops[0] = Update(ADC_FORMAT_MUTE, WORD_MASK, width.bits());
    ops[1] = Update(DAC_FORMAT_MUTE, WORD_MASK, width.bits());
    for (i, (&(reg, mask), &value)) in COEFF_REGS.iter().zip(row.values.iter()).enumerate() {
        ops[2 + i] = match mask {
            Some(mask) => Update(reg, mask, value),
            None => Write(reg, value),
        };
    }
    Ok(ops)
}

/// DAC volume register for 0 dB; each step is 0.5 dB, 0x00 is -95.5 dB.
pub const DAC_0DB: u8 = 0xBF;

/// Both DAC volumes in half-dB steps from -95.5 dB to 0 dB; positive digital gain is refused (it only clips).
pub fn dac_volume(half_db: i32) -> Result<[Op; 2], Refusal> {
    let value = DAC_0DB as i32 + half_db;
    if !(0..=DAC_0DB as i32).contains(&value) {
        return Err(Refusal::Volume(half_db));
    }
    Ok([Write(DACL_VOL, value as u8), Write(DACR_VOL, value as u8)])
}

/// One register access over I2C.
pub trait Bus {
    type Error;
    fn read(&mut self, reg: u8) -> Result<u8, Self::Error>;
    fn write(&mut self, reg: u8, value: u8) -> Result<(), Self::Error>;
    fn delay_ms(&mut self, ms: u32);
}

/// Runs ops in order; an Update writes only a changed value, as regmap does; returns the last Read op's value.
pub fn run<B: Bus>(bus: &mut B, ops: &[Op]) -> Result<Option<u8>, B::Error> {
    let mut last = None;
    for op in ops {
        match *op {
            Write(reg, value) => bus.write(reg, value)?,
            Update(reg, mask, value) => {
                let old = bus.read(reg)?;
                let new = (old & !mask) | (value & mask);
                if new != old {
                    bus.write(reg, new)?;
                }
            }
            Read(reg) => last = Some(bus.read(reg)?),
            Delay(ms) => bus.delay_ms(ms),
        }
    }
    Ok(last)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum State {
    Standby,
    BiasOn,
    Playing,
}

#[derive(Debug, PartialEq, Eq)]
pub enum Error<E> {
    Bus(E),
    Refused(Refusal),
    /// A step asked for in the wrong state: unmute before bias on, bias on before configure, configure while playing.
    Order(State),
}

// `run` with the bus error wrapped.
fn go<B: Bus>(bus: &mut B, ops: &[Op]) -> Result<Option<u8>, Error<B::Error>> {
    run(bus, ops).map_err(Error::Bus)
}

/// The codec's playback life: probe, configure, bias on, unmute; mute before standby or power off.
#[derive(Debug)]
pub struct Es8389 {
    pub version: u8,
    state: State,
    configured: bool,
}

impl Es8389 {
    /// Init then standby, as the driver's probe; MCLK should already run.
    pub fn probe<B: Bus>(bus: &mut B) -> Result<Es8389, Error<B::Error>> {
        let version = go(bus, INIT)?.unwrap_or(0);
        go(bus, STANDBY)?;
        Ok(Es8389 { version, state: State::Standby, configured: false })
    }

    pub fn state(&self) -> State {
        self.state
    }

    /// I2S, codec as clock consumer, then hw_params for this rate and MCLK; refused while playing.
    pub fn configure<B: Bus>(&mut self, bus: &mut B, rate: u32, mclk: u32, width: Width, dvdd: Dvdd) -> Result<(), Error<B::Error>> {
        if self.state == State::Playing {
            return Err(Error::Order(self.state));
        }
        coeff(rate, mclk, dvdd, false).map_err(Error::Refused)?;
        go(bus, FORMAT_I2S_CONSUMER)?;
        let dmic = go(bus, &[Read(DMIC_EN)])?.unwrap_or(0) & DMIC_SELECTED != 0;
        let ops = hw_params(rate, mclk, width, dvdd, dmic).map_err(Error::Refused)?;
        go(bus, &ops)?;
        self.configured = true;
        Ok(())
    }

    pub fn set_volume<B: Bus>(&mut self, bus: &mut B, half_db: i32) -> Result<(), Error<B::Error>> {
        let ops = dac_volume(half_db).map_err(Error::Refused)?;
        go(bus, &ops)?;
        Ok(())
    }

    pub fn bias_on<B: Bus>(&mut self, bus: &mut B) -> Result<(), Error<B::Error>> {
        if !self.configured {
            return Err(Error::Order(self.state));
        }
        if self.state == State::Standby {
            go(bus, BIAS_ON)?;
            self.state = State::BiasOn;
        }
        Ok(())
    }

    /// Playback unmute: only after bias on; bias on again if CSM_STATE1 is not on; the DAC reset for version 0.
    pub fn unmute<B: Bus>(&mut self, bus: &mut B) -> Result<(), Error<B::Error>> {
        match self.state {
            State::Standby => return Err(Error::Order(self.state)),
            State::Playing => return Ok(()),
            State::BiasOn => {}
        }
        if go(bus, &[Read(CSM_STATE1)])? != Some(CSM_ON) {
            go(bus, BIAS_ON)?;
        }
        if self.version == 0 {
            go(bus, DAC_RESET_VERSION0)?;
        }
        go(bus, UNMUTE_PLAYBACK)?;
        self.state = State::Playing;
        Ok(())
    }

    pub fn mute<B: Bus>(&mut self, bus: &mut B) -> Result<(), Error<B::Error>> {
        go(bus, MUTE_PLAYBACK)?;
        if self.state == State::Playing {
            self.state = State::BiasOn;
        }
        Ok(())
    }

    /// Mute if playing, then the standby sequence.
    pub fn standby<B: Bus>(&mut self, bus: &mut B) -> Result<(), Error<B::Error>> {
        if self.state == State::Playing {
            self.mute(bus)?;
        }
        if self.state == State::BiasOn {
            go(bus, STANDBY)?;
            self.state = State::Standby;
        }
        Ok(())
    }

    /// Mute if playing, then the power-off sequence.
    pub fn power_off<B: Bus>(mut self, bus: &mut B) -> Result<(), Error<B::Error>> {
        if self.state == State::Playing {
            self.mute(bus)?;
        }
        go(bus, POWER_OFF)?;
        Ok(())
    }
}

/// The board's own codec state while Linux played 48 kHz on 2026-12-16 (regmap `7-0010`, registers not 0xFF; 0x41 kept):
/// Orange Pi's vendor driver, not upstream's sequence above. 21 registers differ from the model's state after probe, 48 kHz,
/// bias on and unmute (tests/es8389_host.rs); a board run must take these words (205-DRV-0156).
pub const BOARD_48K: &[(u8, u8)] = &[(0x00, 0x01), (0x01, 0x08), (0x02, 0x00), (0x03, 0xC3), (0x04, 0x02), (0x05, 0x41), (0x06, 0x04), (0x07, 0xC0), (0x08, 0x01), (0x09, 0xD1), (0x0A, 0x90), (0x0B, 0x04), (0x0C, 0x01), (0x0D, 0x00), (0x0E, 0x00), (0x0F, 0x40), (0x10, 0xC4), (0x11, 0x00), (0x12, 0x01), (0x13, 0x01), (0x14, 0x01), (0x15, 0x01), (0x16, 0x12), (0x17, 0x09), (0x18, 0x31), (0x19, 0x0E), (0x1A, 0x01), (0x1B, 0x01), (0x1C, 0x11), (0x20, 0x60), (0x21, 0x1F), (0x22, 0x7F), (0x23, 0x20), (0x24, 0x6A), (0x25, 0x04), (0x26, 0xBF), (0x27, 0xBF), (0x28, 0xBF), (0x29, 0x00), (0x2A, 0x00), (0x2B, 0x00), (0x2C, 0xC0), (0x2D, 0x00), (0x2E, 0x20), (0x2F, 0xC0), (0x30, 0xF4), (0x31, 0x00), (0x40, 0x60), (0x41, 0xFF), (0x42, 0x7F), (0x43, 0x10), (0x44, 0x00), (0x45, 0x03), (0x46, 0xBF), (0x47, 0xBF), (0x48, 0xBE), (0x49, 0x0F), (0x4A, 0x00), (0x4B, 0x00), (0x4C, 0xC0), (0x4D, 0x00), (0x60, 0xAA), (0x61, 0xF9), (0x62, 0x4F), (0x63, 0x06), (0x64, 0x8F), (0x65, 0x69), (0x66, 0x68), (0x67, 0xCD), (0x68, 0xCD), (0x69, 0x23), (0x6A, 0x05), (0x6B, 0x00), (0x6C, 0x00), (0x6D, 0x28), (0x6E, 0xAA), (0x6F, 0x66), (0x70, 0x99), (0x71, 0x44), (0x72, 0x1A), (0x73, 0x1A), (0xF0, 0x12), (0xF1, 0x0D), (0xF2, 0x7F), (0xF3, 0x3E), (0xF4, 0x00), (0xFD, 0x83), (0xFE, 0x89), (0xFF, 0x01)];
