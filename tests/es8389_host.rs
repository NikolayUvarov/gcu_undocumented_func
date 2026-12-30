// 205-DRV-0156. The ES8389 sequences against a register model of the codec, with no hardware access.
#[path = "../common/es8389.rs"]
mod es8389;

use es8389::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Ev {
    R(u8),
    W(u8, u8),
    D(u32),
}

// The codec as registers; CSM_STATE1 reads the state machine, set by CSM_JUMP writes.
struct Model {
    regs: [u8; 256],
    version: u8,
    csm: u8,
    csm_stuck: bool,
    log: Vec<Ev>,
    fail_at: Option<usize>,
}

impl Model {
    fn new(version: u8) -> Model {
        Model { regs: [0; 256], version, csm: 0, csm_stuck: false, log: Vec::new(), fail_at: None }
    }
    fn writes(&self) -> Vec<(u8, u8)> {
        self.log.iter().filter_map(|e| if let Ev::W(r, v) = *e { Some((r, v)) } else { None }).collect()
    }
    fn muted(&self) -> bool {
        self.regs[DAC_FORMAT_MUTE as usize] & MUTE_MASK == MUTE_MASK
    }
    fn biased(&self) -> bool {
        self.regs[HPSW as usize] & HPSW_ON != 0
            && self.regs[ANA_CTL1 as usize] == 0xD9
            && self.regs[ADC_EN as usize] == 0x8F
            && self.regs[CSM_JUMP as usize] == 0xE4
            && self.regs[RESET as usize] == 0x01
            && self.regs[CLK_OFF1 as usize] == 0xC3
    }
}

impl Bus for Model {
    type Error = usize;
    fn read(&mut self, reg: u8) -> Result<u8, usize> {
        self.log.push(Ev::R(reg));
        Ok(match reg {
            VERSION => self.version,
            CSM_STATE1 => self.csm,
            _ => self.regs[reg as usize],
        })
    }
    fn write(&mut self, reg: u8, value: u8) -> Result<(), usize> {
        if self.fail_at == Some(self.log.len()) {
            return Err(self.log.len());
        }
        // Unmuting the DAC is only sound with the bias on.
        if reg == DAC_FORMAT_MUTE && value & MUTE_MASK != MUTE_MASK {
            assert!(self.biased(), "DAC unmuted without bias on");
        }
        // Every step of standby and power-off runs muted.
        if (reg == CSM_JUMP && (value == 0xD4 || value == 0xCC)) || (reg == MASTER_MODE && value == 0x28) {
            assert!(self.muted(), "power-down write {reg:#04x}={value:#04x} while the DAC plays");
        }
        self.log.push(Ev::W(reg, value));
        self.regs[reg as usize] = value;
        if reg == CSM_JUMP && !self.csm_stuck {
            self.csm = match value {
                0xE4 => CSM_ON,
                0xD4 => CSM_STANDBY,
                _ => self.csm,
            };
        }
        Ok(())
    }
    fn delay_ms(&mut self, ms: u32) {
        self.log.push(Ev::D(ms));
    }
}

// Probe's init writes from an all-zero codec, in order; Updates that change nothing write nothing.
const INIT_WRITES: [(u8, u8); 60] = [
    (0xF3, 0x56), (0x00, 0x7E), (0xF3, 0x38), (0x24, 0x64), (0x25, 0x04), (0x45, 0x03),
    (0x60, 0x2A), (0x61, 0xC9), (0x62, 0x4F), (0x63, 0x06), (0x6B, 0x00), (0x6D, 0x16),
    (0x6E, 0xAA), (0x6F, 0x66), (0x70, 0x99), (0x23, 0x00),
    (0x72, 0x10), (0x73, 0x10),
    (0x10, 0xC4), (0x01, 0x08), (0xF1, 0x00), (0x12, 0x01), (0x13, 0x01), (0x14, 0x01), (0x15, 0x01),
    (0x16, 0x35), (0x17, 0x09), (0x18, 0x91), (0x19, 0x28), (0x1A, 0x01), (0x1B, 0x01), (0x1C, 0x11),
    (0xF0, 0x13), (0x02, 0x00), (0x04, 0x00), (0x05, 0x10), (0x06, 0x00), (0x07, 0xC0), (0x08, 0x00),
    (0x09, 0xC0), (0x0A, 0x80), (0x0B, 0x04), (0x0C, 0x01), (0x0D, 0x00), (0x0F, 0x10), (0x21, 0x1F),
    (0x22, 0x7F), (0x2F, 0xC0), (0x30, 0xF4), (0x41, 0x7F), (0x42, 0x7F), (0x43, 0x10), (0x49, 0x0F),
    (0x4C, 0xC0), (0x00, 0x00), (0x03, 0xC1), (0x00, 0x01), (0x4D, 0x02),
    (0x20, 0x03), (0x40, 0x03),
];

#[test]
fn init_reads_the_version_then_writes_in_order() {
    assert_eq!(INIT[0], Op::Read(VERSION), "the version is read before any write");
    let mut m = Model::new(0x5A);
    assert_eq!(run(&mut m, INIT), Ok(Some(0x5A)));
    assert_eq!(m.writes(), INIT_WRITES);
    assert!(m.muted() && m.regs[ADC_FORMAT_MUTE as usize] & MUTE_MASK == MUTE_MASK, "init leaves both paths muted");
    assert_eq!(m.regs[MASTER_MODE as usize] & MASTER_EN, 0, "init leaves the codec a clock consumer");
    assert!(!INIT.iter().any(|op| matches!(op, Op::Delay(_))), "init has no waits");
}

#[test]
fn probe_is_init_then_standby() {
    let mut m = Model::new(1);
    let codec = Es8389::probe(&mut m).unwrap();
    assert_eq!((codec.version, codec.state()), (1, State::Standby));
    let w = m.writes();
    assert_eq!(&w[..INIT_WRITES.len()], &INIT_WRITES[..]);
    assert_eq!(
        &w[INIT_WRITES.len()..],
        &[(0x10, 0xD4), (0x61, 0x59), (0x64, 0x00), (0x03, 0x00), (0x00, 0x3E), (0x45, 0x83), (0x45, 0x03)],
        "HPF1/HPF2 already hold 4 in their low nibble, so standby writes only the rest"
    );
    let delays: Vec<u32> = m.log.iter().filter_map(|e| if let Ev::D(ms) = *e { Some(ms) } else { None }).collect();
    assert_eq!(delays, [70, 8]);
    let jump = m.log.iter().position(|e| *e == Ev::W(CSM_JUMP, 0xD4)).unwrap();
    assert_eq!(m.log[jump + 1], Ev::D(70), "70 ms after the standby jump");
    assert_eq!(m.csm, CSM_STANDBY);
}

#[test]
fn hw_params_for_48k_at_12288k() {
    let ops = hw_params(48_000, 12_288_000, Width::S16, Dvdd::V3_3, false).unwrap();
    use Op::*;
    assert_eq!(
        ops,
        [
            Update(0x20, 0xE0, 0x60), Update(0x40, 0xE0, 0x60),
            Write(0x04, 0x01), Write(0x05, 0x41), Write(0x06, 0x04), Write(0x07, 0xD0), Write(0x08, 0x10),
            Write(0x09, 0xC1), Write(0x0A, 0x80), Update(0x0F, 0xC0, 0x40), Write(0x11, 0x00), Write(0x21, 0x1F),
            Write(0x22, 0x7F), Write(0x26, 0xBF), Update(0x30, 0xC0, 0xC0), Write(0x41, 0x7F), Write(0x42, 0x7F),
            Update(0x43, 0x81, 0x00), Update(0xF0, 0x72, 0x12), Write(0xF1, 0x00), Write(0x16, 0x35),
            Write(0x18, 0x91), Write(0x19, 0x28),
        ]
    );
    // After probe, configure leaves these values; the mute bits are kept.
    let mut m = Model::new(1);
    let mut codec = Es8389::probe(&mut m).unwrap();
    codec.configure(&mut m, 48_000, 12_288_000, Width::S16, Dvdd::V1_8).unwrap();
    let r = |reg: u8| m.regs[reg as usize];
    assert_eq!((r(DAC_FORMAT_MUTE), r(ADC_FORMAT_MUTE)), (0x63, 0x63), "S16, I2S, muted");
    assert_eq!((r(OSC_CLK), r(SYSTEM30), r(DAC_MISC), r(CHIP_MISC)), (0x50, 0xF4, 0x10, 0x13));
    assert_eq!((r(CLK_DIV1), r(CLK_MUL), r(CLK_CTL3), r(OSR_VOL), r(CSM_STATE1)), (0x01, 0x41, 0x80, 0xBF, 0x00));
    assert_eq!(r(MASTER_MODE) & MASTER_EN, 0, "the codec stays a clock consumer");
    assert!(m.log.contains(&Ev::R(DMIC_EN)), "the driver's DMIC read precedes the coefficients");
    // 44.1 kHz at 11.2896 MHz is the same 256 fs row; 32-bit words set 0x80.
    let ops44 = hw_params(44_100, 11_289_600, Width::S32, Dvdd::V3_3, true).unwrap();
    assert_eq!(ops44[0], Update(0x20, 0xE0, 0x80));
    assert_eq!(&ops44[2..], &ops[2..]);
}

#[test]
fn unsupported_rates_and_mclk_are_refused_before_any_write() {
    assert_eq!(hw_params(96_000, 12_288_000, Width::S16, Dvdd::V3_3, false), Err(Refusal::Rate(96_000)));
    assert_eq!(hw_params(8_000, 12_288_000, Width::S16, Dvdd::V3_3, false), Err(Refusal::Rate(8_000)));
    assert_eq!(hw_params(48_000, 11_289_600, Width::S16, Dvdd::V3_3, false), Err(Refusal::Mclk(11_289_600)));
    assert_eq!(hw_params(44_100, 12_288_000, Width::S16, Dvdd::V3_3, false), Err(Refusal::Mclk(12_288_000)));
    assert_eq!(hw_params(48_000, 24_576_000, Width::S16, Dvdd::V3_3, false), Err(Refusal::Mclk(24_576_000)));
    let mut m = Model::new(1);
    let mut codec = Es8389::probe(&mut m).unwrap();
    let before = m.log.len();
    assert_eq!(codec.configure(&mut m, 32_000, 12_288_000, Width::S16, Dvdd::V3_3), Err(Error::Refused(Refusal::Rate(32_000))));
    assert_eq!(m.log.len(), before);
    assert_eq!(codec.bias_on(&mut m), Err(Error::Order(State::Standby)), "no bias without a configured clock");
}

#[test]
fn dvdd_and_dmic_selection_follows_the_driver() {
    assert_eq!(Dvdd::from_microvolts(1_800_000), Dvdd::V1_8);
    assert_eq!(Dvdd::from_microvolts(2_000_000), Dvdd::V1_8);
    assert_eq!(Dvdd::from_microvolts(3_300_000), Dvdd::V3_3);
    assert_eq!(Dvdd::from_microvolts(2_200_000), Dvdd::V3_3, "outside both ranges the driver assumes 3.3 V");
    for c in COEFFS {
        for d in [Dvdd::V1_8, Dvdd::V3_3] {
            assert!(c.admits(d, false) && c.admits(d, true), "the 256 fs rows admit any DVDD and either microphone");
        }
    }
    // Only an odd field selects, by its low bit; 0 and 2 both admit anything.
    let odd = Coeff { dvdd: 1, dmic: 1, ..COEFFS[1] };
    assert!(odd.admits(Dvdd::V3_3, true));
    assert!(!odd.admits(Dvdd::V1_8, true));
    assert!(!odd.admits(Dvdd::V3_3, false));
    let zero = Coeff { dvdd: 0, dmic: 0, ..COEFFS[1] };
    assert!(zero.admits(Dvdd::V3_3, true) && zero.admits(Dvdd::V1_8, false));
}

#[test]
fn unmute_only_after_bias_on() {
    let mut m = Model::new(1);
    let mut codec = Es8389::probe(&mut m).unwrap();
    codec.configure(&mut m, 48_000, 12_288_000, Width::S16, Dvdd::V3_3).unwrap();
    codec.set_volume(&mut m, 0).unwrap();
    assert_eq!(codec.unmute(&mut m), Err(Error::Order(State::Standby)));
    assert!(m.muted());
    codec.bias_on(&mut m).unwrap();
    let w = m.writes();
    assert_eq!(&w[w.len() - 6..], &[(0x69, 0x20), (0x61, 0xD9), (0x64, 0x8F), (0x10, 0xE4), (0x00, 0x01), (0x03, 0xC3)]);
    let mark = m.log.len();
    codec.unmute(&mut m).unwrap();
    assert_eq!(codec.state(), State::Playing);
    assert_eq!(&m.log[mark..], &[Ev::R(CSM_STATE1), Ev::R(DAC_FORMAT_MUTE), Ev::W(DAC_FORMAT_MUTE, 0x60)], "CSM on, version 1: unmute alone");
}

#[test]
fn unmute_bias_again_when_the_state_machine_is_not_on() {
    let mut m = Model::new(1);
    let mut codec = Es8389::probe(&mut m).unwrap();
    codec.configure(&mut m, 48_000, 12_288_000, Width::S16, Dvdd::V3_3).unwrap();
    codec.bias_on(&mut m).unwrap();
    m.csm = CSM_STANDBY;
    m.csm_stuck = true;
    let mark = m.log.len();
    codec.unmute(&mut m).unwrap();
    let w: Vec<Ev> = m.log[mark..].iter().copied().filter(|e| matches!(e, Ev::W(..))).collect();
    assert_eq!(
        w,
        [Ev::W(0x61, 0xD9), Ev::W(0x64, 0x8F), Ev::W(0x10, 0xE4), Ev::W(0x00, 0x01), Ev::W(0x03, 0xC3), Ev::W(0x40, 0x60)],
        "HPSW already on; the rest of bias on again, then unmute"
    );
}

#[test]
fn version_zero_resets_the_dac_before_unmute() {
    let mut m = Model::new(0);
    let mut codec = Es8389::probe(&mut m).unwrap();
    codec.configure(&mut m, 48_000, 12_288_000, Width::S16, Dvdd::V3_3).unwrap();
    codec.bias_on(&mut m).unwrap();
    let mark = m.log.len();
    codec.unmute(&mut m).unwrap();
    assert_eq!(
        &m.log[mark..],
        &[Ev::R(CSM_STATE1), Ev::W(DAC_RESET, 0x00), Ev::D(70), Ev::R(DAC_FORMAT_MUTE), Ev::W(DAC_FORMAT_MUTE, 0x60)]
    );
}

#[test]
fn mute_comes_before_standby_and_power_off() {
    let mut m = Model::new(1);
    let mut codec = Es8389::probe(&mut m).unwrap();
    codec.configure(&mut m, 48_000, 12_288_000, Width::S16, Dvdd::V3_3).unwrap();
    codec.bias_on(&mut m).unwrap();
    codec.unmute(&mut m).unwrap();
    assert_eq!(codec.configure(&mut m, 44_100, 11_289_600, Width::S16, Dvdd::V3_3), Err(Error::Order(State::Playing)));
    let mark = m.log.len();
    codec.standby(&mut m).unwrap();
    assert_eq!(codec.state(), State::Standby);
    let w: Vec<Ev> = m.log[mark..].iter().copied().filter(|e| matches!(e, Ev::W(..))).collect();
    assert_eq!(w[0], Ev::W(DAC_FORMAT_MUTE, 0x63), "mute first");
    assert!(w.contains(&Ev::W(CSM_JUMP, 0xD4)));
    // A second play, then power off from playing: the model asserts the mute precedes every power-down write.
    codec.bias_on(&mut m).unwrap();
    codec.unmute(&mut m).unwrap();
    let mark = m.log.len();
    codec.power_off(&mut m).unwrap();
    let w: Vec<Ev> = m.log[mark..].iter().copied().filter(|e| matches!(e, Ev::W(..))).collect();
    assert_eq!(
        w,
        [
            Ev::W(0x40, 0x63), Ev::W(0x01, 0x28), Ev::W(0x69, 0x00), Ev::W(0x60, 0x00), Ev::W(0x00, 0x00), Ev::W(0x10, 0xCC),
            Ev::W(0x10, 0x00), Ev::W(0x61, 0x08), Ev::W(0xF3, 0xC1), Ev::W(0xF2, 0x00),
        ]
    );
    assert!(m.log[mark..].contains(&Ev::D(500)));
}

#[test]
fn dac_volume_in_half_db_steps_up_to_0_db() {
    use Op::Write;
    assert_eq!(dac_volume(0), Ok([Write(DACL_VOL, 0xBF), Write(DACR_VOL, 0xBF)]));
    assert_eq!(dac_volume(-1), Ok([Write(DACL_VOL, 0xBE), Write(DACR_VOL, 0xBE)]), "-0.5 dB");
    assert_eq!(dac_volume(-12), Ok([Write(DACL_VOL, 0xB3), Write(DACR_VOL, 0xB3)]), "-6 dB");
    assert_eq!(dac_volume(-191), Ok([Write(DACL_VOL, 0x00), Write(DACR_VOL, 0x00)]), "-95.5 dB");
    assert_eq!(dac_volume(1), Err(Refusal::Volume(1)));
    assert_eq!(dac_volume(-192), Err(Refusal::Volume(-192)));
}

#[test]
fn update_writes_only_a_change_and_bus_errors_stop_the_run() {
    let mut m = Model::new(1);
    m.regs[0x20] = 0x63;
    run(&mut m, &[Op::Update(0x20, 0x03, 0x03)]).unwrap();
    assert_eq!(m.log, [Ev::R(0x20)]);
    run(&mut m, &[Op::Update(0x20, 0x03, 0x00)]).unwrap();
    assert_eq!(m.log[1..], [Ev::R(0x20), Ev::W(0x20, 0x60)]);
    let mut m = Model::new(1);
    m.fail_at = Some(3);
    assert_eq!(Es8389::probe(&mut m).map(|_| ()), Err(Error::Bus(3)));
    assert_eq!(m.writes().len(), 2, "nothing after the failed write");
}


// 205-DRV-0156: the board's state while Linux played differs from the upstream-derived model in these 21 registers; the
// list is kept so that a change of either side is seen.
#[test]
fn the_board_state_differs_from_upstreams_in_21_known_registers() {
    use es8389::BOARD_48K;
    struct Regs([u8; 256]);
    impl es8389::Bus for Regs {
        type Error = ();
        fn read(&mut self, reg: u8) -> Result<u8, ()> { Ok(self.0[reg as usize]) }
        fn write(&mut self, reg: u8, v: u8) -> Result<(), ()> { self.0[reg as usize] = v; Ok(()) }
        fn delay_ms(&mut self, _: u32) {}
    }
    let mut regs = Regs([0xff; 256]);
    for &(r, v) in BOARD_48K { regs.0[r as usize] = v; }
    let mut c = es8389::Es8389::probe(&mut regs).unwrap();
    c.configure(&mut regs, 48000, 12_288_000, es8389::Width::S16, es8389::Dvdd::V3_3).unwrap();
    c.bias_on(&mut regs).unwrap();
    c.unmute(&mut regs).unwrap();
    let differ: Vec<u8> = BOARD_48K.iter().filter(|&&(r, v)| regs.0[r as usize] != v).map(|&(r, _)| r).collect();
    assert_eq!(differ, [0x04, 0x07, 0x08, 0x09, 0x0A, 0x0F, 0x10, 0x16, 0x18, 0x19, 0x20, 0x23, 0x24, 0x41, 0x4D, 0x60, 0x61, 0x6D, 0xF0, 0xF1, 0xF3]);
}
