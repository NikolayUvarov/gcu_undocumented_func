// The transmitter's power detectors read on the PHY (550-DRV-0028): the PHY plays 8 us of samples in a loop and the
// converter's reading (TSSI) of each core is taken meanwhile. With samples of zero that is the idle reading, with a tone the
// reading of a gain entry. Then the PHY estimates the power of the frames it sends. The registers and their order are facts
// about the HT-PHY taken from b43's behaviour; the receiver put on hold around them is as in brcmsmac (ISC). The MAC is
// suspended by the caller, and the PHY's own power control is off.
use crate::power::{tssi, PowerData, STEPS};
use crate::stage3::Core;

const SAMPLES: usize = 160; // 8 us at 20 MS/s
const READS: usize = 4;
// The converter's offset for the detector, by core (table 8), and the value that puts the idle reading at -14 on a board
// of detector range 9. b43's 0x96 and 0x9F leave it below the converter's end until some 5 dBm are sent.
const INPUT: [u16; 3] = [0x0B, 0x1B, 0x2B];
const INPUT_OFFSET: u16 = 0x30;
// What passes for an idle reading: off the converter's lower end, and with room above for the largest power.
const IDLE: core::ops::RangeInclusive<i8> = -28..=0;
const RF_OVERRIDE: [u16; 3] = [0x84C, 0x86C, 0x88C];
// The registers the detector's selection changes, core by core: AFE control and override, and two of the RF control's.
const SELECTION: [u16; 12] = [0x911, 0x910, 0x848, 0x841, 0x915, 0x914, 0x868, 0x861, 0x919, 0x918, 0x888, 0x881];
// The clip thresholds of the three cores: with them at their top and only waited-for frames taken, no frame is begun.
const CLIP: [u16; 3] = [0x40E, 0x44E, 0x48E];
// A tone of 4 MHz: its five samples of a period, for an amplitude of 1000.
const TONE: [(i32, i32); 5] = [(1000, 0), (309, 951), (-809, 588), (-809, -588), (309, -951)];

impl Core<'_> {
    // `during` called while a tone of `amplitude` (0 to 511) plays; with 0 every core's gain is forced to its least.
    // `over` is the RF control override meanwhile. None when the samples did not start.
    pub(crate) fn playing<T>(&self, amplitude: i32, over: u16, during: impl FnOnce(&Self) -> T) -> Option<T> {
        let classifier = self.phy(0x0B0) & 7;
        let clip = CLIP.map(|r| self.phy(r));
        self.classifier(7, 4);
        for r in CLIP { self.phy_w(r, 0xFFFF); }
        self.cca_reset(true);
        let rf = RF_OVERRIDE.map(|r| self.phy(r));
        for r in RF_OVERRIDE { self.phy_w(r, over); }
        let gains = [0x840u16, 0x860, 0x880].map(|b| (b, self.phy(b), self.phy(b + 6), self.phy(b + 7)));
        if amplitude == 0 {
            for (b, ..) in gains { self.phy_w(b + 6, 0); self.phy_clear(b + 7, 0x000F); self.phy_set(b, 0x0400); self.phy_set(b, 0x1000); }
        }

        self.phy_w(0x072, 0x11 << 10);
        for k in 0..SAMPLES {
            let (i, q) = TONE[k % TONE.len()];
            let v = ((i * amplitude / 1000) as u32 & 0x3FF) << 10 | (q * amplitude / 1000) as u32 & 0x3FF;
            self.phy_w(0x074, (v >> 16) as u16); self.phy_w(0x073, v as u16);
        }
        let multipliers = [0x63u16, 0x67, 0x6B].map(|o| (o, self.table16_read(0x0D, o)));
        self.phy_w(0x0C6, SAMPLES as u16 - 1); self.phy_w(0x0C4, 0xFFFF); self.phy_w(0x0C5, 0);
        let mode = self.phy(0x800);
        self.phy_w(0x800, mode | 0x0001);
        self.phy_w(0x0C3, 0x0001);
        let mut busy = self.phy(0x804);
        for _ in 0..100 { if busy & 1 == 0 { break; } self.us(10); busy = self.phy(0x804); }
        self.phy_w(0x800, mode);
        self.us(20);
        let taken = during(self);

        if self.phy(0x0C7) & 1 != 0 { self.phy_set(0x0C3, 0x0002); }
        self.phy_clear(0x0C3, 0x0004);
        for (o, v) in multipliers { self.table16(0x0D, o, &[v]); }
        for (b, first, sixth, seventh) in gains { self.phy_w(b, first); self.phy_w(b + 6, sixth); self.phy_w(b + 7, seventh); }
        for (r, v) in RF_OVERRIDE.into_iter().zip(rf) { self.phy_w(r, v); }
        self.classifier(7, classifier);
        for (r, v) in CLIP.into_iter().zip(clip) { self.phy_w(r, v); }
        self.cca_reset(true);
        (busy & 1 == 0).then_some(taken)
    }

    // Four readings of the three cores' converters with their input `select` (3: the power detectors).
    pub(crate) fn converters(&self, select: u16) -> [[u16; 3]; READS] {
        let saved = SELECTION.map(|r| self.phy(r));
        for r in [0x911, 0x915, 0x919] { self.phy_ms(r, !0x0F00, select << 8 | select << 10); }
        for r in [0x910, 0x914, 0x918] { self.phy_set(r, 0x0600); }
        self.radio_set(0x8BF, 0x0001);
        for r in [0x159, 0x559, 0x959] { self.radio_w(r, 0x0011); }
        self.us(5);
        let readings = [(); READS].map(|_| [0x219, 0x21A, 0x21B].map(|r| self.phy(r)));
        for (r, v) in SELECTION.into_iter().zip(saved) { self.phy_w(r, v); }
        readings
    }

    // The detectors made ready and the estimates on, power control left off: the converters' input moved off its end, the
    // idle readings taken, an average over 8 frames, and each core's table of the 64 powers. The PHY then gives the power of
    // the frames it sends. None, with the input as it was, where a core's idle reading is no idle reading; the readings are
    // returned either way.
    pub(crate) fn estimates_on(&self, data: &PowerData) -> (Option<()>, [i8; 3]) {
        let before = INPUT.map(|at| self.table16_read(8, at));
        for at in INPUT { self.table16(8, at, &[INPUT_OFFSET]); }
        let idle = match self.playing(0, 0, |c| c.converters(3)) {
            Some(v) => core::array::from_fn(|core| { let sum: i32 = v.iter().map(|r| tssi(r[core]) as i32).sum(); (sum + READS as i32 / 2).div_euclid(READS as i32) as i8 }),
            None => [i8::MIN; 3],
        };
        if idle.iter().any(|v| !IDLE.contains(v)) {
            for (at, v) in INPUT.into_iter().zip(before) { self.table16(8, at, &[v]); }
            return (None, idle);
        }
        self.phy_set(0x122, 0x0001);
        self.phy_clear(0x1E7, 0xE000);
        let six = |v: i8| v as u16 & 0x3F;
        self.phy_ms(0x1E9, 0x00C0, 0xC000 | six(idle[1]) << 8 | six(idle[0]));
        self.phy_ms(0x965, 0xFFC0, six(idle[2]));
        self.phy_ms(0x1E8, 0xF800, 0x03F0);
        for (core, table) in [0x1Au16, 0x1B, 0x1C].into_iter().enumerate() {
            let powers: [u32; STEPS] = core::array::from_fn(|i| data.estimate(core, i) as i32 as u32);
            self.table32(table, 0, &powers);
        }
        self.phy_set(0x1E7, 0x2000);
        (Some(()), idle)
    }

    // The power of each core's last frames in quarter dBm, where there is an estimate.
    pub(crate) fn sent_power(&self) -> [Option<i8>; 3] { [0x118, 0x119, 0x11A].map(|r| { let v = self.phy(r); (v & 0x0100 != 0).then_some(v as i8) }) }
}
