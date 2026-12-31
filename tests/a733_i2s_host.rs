// 205-DRV-0156. I2S4's setup, dividers and polled TX feed against a register model, and the test tone; no hardware access.
#[path = "../common/a733_i2s.rs"]
mod a733_i2s;
#[path = "../common/tone.rs"]
mod tone;

use a733_i2s::*;
use tone::{Channels, Tone};

// The controller as 40 registers and a TX FIFO the line drains by `drain` words at each FIFOSTA read.
struct Model {
    regs: [u32; 40],
    fifo: Vec<u32>,
    sent: Vec<u32>,
    drain: usize,
    room_lies: Option<u32>,
    ns: u64,
    step_ns: u64,
    delays_us: Vec<u32>,
    log: Vec<(usize, u32)>,
}

impl Model {
    fn new() -> Model {
        Model { regs: [0; 40], fifo: Vec::new(), sent: Vec::new(), drain: 0, room_lies: None, ns: 0, step_ns: 1000, delays_us: Vec::new(), log: Vec::new() }
    }
    fn reg(&self, off: usize) -> u32 {
        self.regs[off / 4]
    }
}

impl Regs for Model {
    fn read(&mut self, off: usize) -> u32 {
        if off == FIFOSTA {
            let n = self.drain.min(self.fifo.len());
            self.sent.extend(self.fifo.drain(..n));
            let room = self.room_lies.unwrap_or(TX_FIFO_WORDS - self.fifo.len() as u32);
            return room << 16;
        }
        self.reg(off)
    }
    fn write(&mut self, off: usize, value: u32) {
        assert!(off < I2S4_SIZE as usize && off % 4 == 0);
        self.log.push((off, value));
        match off {
            TXFIFO => {
                assert!(self.fifo.len() < TX_FIFO_WORDS as usize, "a write into a full TX FIFO");
                self.fifo.push(value);
            }
            FIFOCTL => {
                if value & FIFOCTL_FTX != 0 {
                    self.fifo.clear();
                }
                self.regs[off / 4] = value & !FIFOCTL_FTX;
            }
            _ => self.regs[off / 4] = value,
        }
    }
    fn now_ns(&mut self) -> u64 {
        self.ns += self.step_ns;
        self.ns
    }
    fn delay_us(&mut self, us: u32) {
        self.delays_us.push(us);
        self.ns += us as u64 * 1000;
    }
}

const CFG_48K: Config = Config { module_hz: 12_288_000, mclk_hz: 12_288_000, rate: 48_000 };

#[test]
fn dividers_give_bclk_64_fs() {
    let c = clocks(&CFG_48K).unwrap();
    assert_eq!((c.mclk_ratio, c.bclk_ratio), (1, 4));
    assert_eq!((c.bclk_hz, c.lrck_hz), (3_072_000, 48_000));
    assert_eq!(c.bclk_hz, 64 * 48_000);
    assert_eq!(c.clkdiv, 0x131, "MCLK out, BCLK code 3 (ratio 4), MCLK code 1 (ratio 1)");
    // A 24.576 MHz module clock (614.4 MHz / 25) halves to MCLK and divides by 8 to BCLK.
    let c = clocks(&Config { module_hz: 24_576_000, ..CFG_48K }).unwrap();
    assert_eq!((c.mclk_ratio, c.bclk_ratio, c.clkdiv), (2, 8, 0x152));
    let c = clocks(&Config { module_hz: 22_579_200, mclk_hz: 11_289_600, rate: 44_100 }).unwrap();
    assert_eq!((c.mclk_ratio, c.bclk_ratio, c.bclk_hz, c.clkdiv), (2, 8, 2_822_400, 0x152));
    let c = clocks(&Config { module_hz: 11_289_600, mclk_hz: 11_289_600, rate: 44_100 }).unwrap();
    assert_eq!(c.clkdiv, 0x131);
    // The encoding table: the vendor driver's ratios and codes.
    let codes: Vec<u32> = [1, 2, 4, 6, 8, 12, 16, 24, 32, 48, 64, 96, 128, 176, 192].iter().map(|&r| divider_code(r).unwrap()).collect();
    assert_eq!(codes, (1..=15).collect::<Vec<u32>>());
    assert_eq!(divider_code(3), None);
    // LRCK = BCLK / (2 * (LRCK_PERIOD + 1)).
    let period = (fmt0() & FMT0_LRCK_PERIOD_MASK) >> FMT0_LRCK_PERIOD_SHIFT;
    assert_eq!(3_072_000 / (2 * (period + 1)), 48_000);
}

#[test]
fn inexact_or_unencodable_dividers_are_refused() {
    assert_eq!(clocks(&Config { rate: 44_100, ..CFG_48K }), Err(Refusal::Bclk { module_hz: 12_288_000, bclk_hz: 2_822_400 }));
    assert_eq!(clocks(&Config { module_hz: 22_579_200, mclk_hz: 12_288_000, rate: 48_000 }), Err(Refusal::Mclk { module_hz: 22_579_200, mclk_hz: 12_288_000 }));
    assert_eq!(clocks(&Config { module_hz: 61_440_000, ..CFG_48K }), Err(Refusal::Mclk { module_hz: 61_440_000, mclk_hz: 12_288_000 }), "ratio 5 has no code");
    assert_eq!(clocks(&Config { mclk_hz: 0, ..CFG_48K }), Err(Refusal::Mclk { module_hz: 12_288_000, mclk_hz: 0 }));
    assert_eq!(clocks(&Config { rate: 0, ..CFG_48K }), Err(Refusal::Rate(0)));
    assert_eq!(clocks(&Config { rate: 384_000, ..CFG_48K }), Err(Refusal::Rate(384_000)));
    let mut m = Model::new();
    assert!(setup(&mut m, &Config { rate: 44_100, ..CFG_48K }).is_err());
    assert!(m.log.is_empty(), "a refused configuration writes nothing");
}

#[test]
fn setup_for_48k_i2s_master_16_in_32() {
    let mut m = Model::new();
    setup(&mut m, &CFG_48K).unwrap();
    assert_eq!(m.reg(CTL), CTL_GLOBAL_EN | CTL_MODE_LEFT | CTL_LRCK_OUT | CTL_BCLK_OUT);
    assert_eq!(m.reg(CTL), 0x0006_0011);
    assert_eq!(m.reg(FMT0), 0x0000_1F37, "LRCK period 31, 16-bit samples, 32-bit slots, normal polarities");
    assert_eq!(m.reg(FMT0), fmt0());
    assert_eq!(m.reg(FMT1), 0, "MSB first, no sign extension, no PDM");
    assert_eq!(m.reg(CLKDIV), 0x131);
    assert_eq!(m.reg(CHCFG), 1, "two TX channels");
    assert_eq!(m.reg(TX0CHSEL), 0x0011_0003, "offset 1, two slots, slots 0 and 1 on");
    assert_eq!((m.reg(TX0CHMAP0), m.reg(TX0CHMAP1)), (0xFEDC_BA98, 0x7654_3210));
    assert_eq!(m.reg(FIFOCTL) & FIFOCTL_TXIM, FIFOCTL_TXIM);
    for sel in [TX1CHSEL, TX2CHSEL, TX3CHSEL, RXCHSEL] {
        assert_eq!(m.reg(sel), 1 << CHSEL_OFFSET_SHIFT);
    }
    // Clocks out before the controller is enabled; enable is last.
    let mclk_on = m.log.iter().position(|&(o, v)| o == CLKDIV && v & CLKDIV_MCLKOUT_EN != 0).unwrap();
    let enable = m.log.iter().position(|&(o, v)| o == CTL && v & CTL_GLOBAL_EN != 0).unwrap();
    assert!(mclk_on < enable && enable == m.log.len() - 1);
    assert!(m.log.iter().all(|&(o, _)| o != INTCTL), "no DMA request is enabled");
    run(&mut m, PREPARE);
    assert_eq!(m.delays_us, [1000; 10]);
    assert_eq!(m.log.iter().filter(|&&(o, v)| o == FIFOCTL && v & FIFOCTL_FTX != 0).count(), 10);
    assert_eq!(m.log.last(), Some(&(TXCNT, 0)));
    run(&mut m, START_PIO);
    assert_eq!(m.reg(CTL), 0x0006_0115, "SDO0 and TX on");
}

#[test]
fn feed_stops_at_the_deadline_and_never_overfills() {
    // Nothing drains: the FIFO fills to 128 words, then the feed polls until the deadline.
    let mut m = Model::new();
    let samples = vec![0x1234i16; 1000];
    let fed = feed(&mut m, &samples, 50_000);
    assert_eq!(fed, Fed { samples: 128, timed_out: true });
    assert_eq!(m.fifo.len(), 128);
    assert!(m.ns >= 50_000);
    // A FIFOSTA that claims more room than the depth is held to the depth.
    let mut m = Model::new();
    m.room_lies = Some(0xFF);
    m.fifo.extend([0; 100]);
    assert_eq!(tx_room(0xFF << 16), TX_FIFO_WORDS);
    let fed = feed(&mut m, &[1, 2, 3, 4], 10_000);
    assert_eq!(fed.samples, 4);
    // A deadline already passed writes nothing.
    let mut m = Model::new();
    m.ns = 9_000;
    assert_eq!(feed(&mut m, &samples, 5_000), Fed { samples: 0, timed_out: true });
    assert!(m.log.is_empty());
}

#[test]
fn feed_writes_every_sample_in_order_as_room_appears() {
    let mut m = Model::new();
    m.drain = 7;
    let mut samples = vec![0i16; 2 * 480];
    let mut t = Tone::new(48_000, 1000, 8000, Channels::Left, 480).unwrap();
    assert_eq!(t.fill(&mut samples), 480);
    let fed = feed(&mut m, &samples, 100_000_000);
    assert_eq!(fed, Fed { samples: 960, timed_out: false });
    let mut out = m.sent.clone();
    out.extend(m.fifo.iter());
    let expected: Vec<u32> = samples.iter().map(|&s| word(s)).collect();
    assert_eq!(out, expected);
    assert!(out.iter().skip(1).step_by(2).all(|&w| w == 0), "the right slot is silent for a left-only tone");
    assert_eq!(word(-1), 0x0000_FFFF);
    assert_eq!(word(0x1234), 0x0000_1234);
    assert_eq!(word(i16::MIN), 0x0000_8000);
}

#[test]
fn stop_is_bounded_and_turns_tx_off() {
    let mut m = Model::new();
    setup(&mut m, &CFG_48K).unwrap();
    run(&mut m, START_PIO);
    m.fifo.extend([1; 30]);
    assert!(stop(&mut m, 1_000_000));
    assert_eq!(m.reg(CTL) & (CTL_TXEN | CTL_SDO0_EN), 0);
    assert_eq!(m.delays_us.last(), Some(&250));
    // A FIFO that never reads empty: stop gives up at the deadline and still turns TX off.
    let mut m = Model::new();
    run(&mut m, START_PIO);
    m.room_lies = Some(5);
    assert!(!stop(&mut m, 30_000));
    assert!(m.ns >= 30_000);
    assert_eq!(m.reg(CTL) & (CTL_TXEN | CTL_SDO0_EN), 0);
    run(&mut m, DISABLE);
    assert_eq!(m.reg(CTL) & CTL_GLOBAL_EN, 0);
    assert_eq!(m.reg(CLKDIV) & CLKDIV_MCLKOUT_EN, 0);
}

#[test]
fn quarter_table_is_the_sine() {
    assert_eq!((tone::QUARTER[0], tone::QUARTER[256]), (0, 32768));
    assert!(tone::QUARTER.windows(2).all(|w| w[0] < w[1]));
    for (i, &q) in tone::QUARTER.iter().enumerate() {
        let exact = 32768.0 * (i as f64 * std::f64::consts::PI / 512.0).sin();
        assert!((q as f64 - exact).abs() <= 0.5, "entry {i}");
    }
}

#[test]
fn tone_1khz_at_48k_is_exactly_periodic() {
    let mut t = Tone::new(48_000, 1000, 16_384, Channels::Both, 48_000).unwrap();
    assert_eq!(t.period_frames(), 48);
    let mut out = vec![0i16; 2 * 48_000];
    assert_eq!(t.fill(&mut out), 48_000);
    assert_eq!(t.frames_left(), 0);
    for n in 0..out.len() - 96 {
        assert_eq!(out[n], out[n + 96], "sample {n} differs one period later");
    }
    let left: Vec<i16> = out.iter().step_by(2).copied().collect();
    assert_eq!((left[0], left[12], left[24], left[36]), (0, 16_384, 0, -16_384), "zero, peak, zero, trough");
    assert!(out.chunks_exact(2).all(|f| f[0] == f[1]));
    assert_eq!(left[..48].iter().map(|&s| s as i64).sum::<i64>(), 0, "no DC over a period");
}

#[test]
fn tone_amplitude_and_accuracy() {
    for (hz, amp) in [(1000, 32_767), (440, 32_767), (997, 20_000), (1000, 1), (23_999, 32_767), (1, 32_767), (1000, 0)] {
        let mut t = Tone::new(48_000, hz, amp, Channels::Both, 4800).unwrap();
        let mut out = vec![0i16; 2 * 4800];
        t.fill(&mut out);
        let peak = out.iter().map(|&s| (s as i32).abs()).max().unwrap();
        assert!(peak <= amp as i32, "{hz} Hz exceeds {amp}");
        for (n, f) in out.chunks_exact(2).enumerate() {
            let exact = amp as f64 * (2.0 * std::f64::consts::PI * ((n as u64 * hz as u64) % 48_000) as f64 / 48_000.0).sin();
            assert!((f[0] as f64 - exact).abs() <= 1.0, "{hz} Hz frame {n}: {} vs {exact}", f[0]);
        }
    }
    let mut t = Tone::new(48_000, 1000, 32_767, Channels::Both, 48).unwrap();
    let mut out = [0i16; 96];
    t.fill(&mut out);
    assert_eq!((out.iter().max(), out.iter().min()), (Some(&32_767), Some(&-32_767)));
}

#[test]
fn tone_channels_and_bounds() {
    let mut t = Tone::new(48_000, 1000, 1000, Channels::Right, 100).unwrap();
    let mut out = vec![7i16; 2 * 64 + 1];
    assert_eq!(t.fill(&mut out), 64, "whole frames only");
    assert_eq!(out[2 * 64], 7, "the odd sample is left alone");
    assert!(out[..128].iter().step_by(2).all(|&s| s == 0));
    assert!(out[1..128].iter().step_by(2).any(|&s| s != 0));
    assert_eq!(t.fill(&mut out), 36);
    assert_eq!(t.fill(&mut out), 0, "the bound holds");
    assert_eq!(Tone::new(48_000, 0, 1000, Channels::Both, 1).err(), Some(tone::Refusal::Frequency(0)));
    assert_eq!(Tone::new(48_000, 24_000, 1000, Channels::Both, 1).err(), Some(tone::Refusal::Frequency(24_000)));
    assert_eq!(Tone::new(48_000, 1000, -1, Channels::Both, 1).err(), Some(tone::Refusal::Amplitude(-1)));
    assert_eq!(Tone::new(4_000, 1000, 1, Channels::Both, 1).err(), Some(tone::Refusal::Rate(4_000)));
    assert_eq!(Tone::new(48_000, 1000, 1, Channels::Both, 48_000 * 60 + 1).err(), Some(tone::Refusal::Frames(48_000 * 60 + 1)));
    assert_eq!(Tone::new(44_100, 1000, 1, Channels::Both, 1).unwrap().period_frames(), 441);
}
