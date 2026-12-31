// The transmit power data of a BCM4331's SPROM, the power a TSSI reading stands for, and the power to send at
// (550-DRV-0028). TSSI is the voltage of the power detector behind a core's amplifier; the SPROM holds three constants per
// core that turn it into dBm. The formula is that of brcmsmac (ISC). Plain logic, no hardware, so a host test drives it.

// The 2.4 GHz power data: each core's largest power in quarter dBm and the constants of its estimate; how much less the
// rate that must stay lowest takes, and each antenna's gain, in quarter dB.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PowerData { pub max: [u8; 3], pub a1: [i16; 3], pub b0: [i16; 3], pub b1: [i16; 3], pub less: u8, pub antenna: [i8; 3] }

// Where each core's block starts in the SPROM, in words: bytes 0xC0, 0xE0 and 0x100.
const BLOCKS: [usize; 3] = [0x60, 0x70, 0x80];
// The largest powers taken for true: 10 to 23 dBm in quarter dBm. Outside them the words are not power data.
const MAX_POWER: core::ops::RangeInclusive<u8> = 40..=92;
// Where the reductions by rate lie, in words: CCK's four and OFDM's eight, a nibble each in half dB; and the antennas' gains.
const RATES: [usize; 3] = [0xA0, 0xA2, 0xA3];
const ANTENNAS: [(usize, u32); 3] = [(0x4F, 0), (0x4F, 8), (0x50, 0)];
// Kept below the SPROM's largest power: 1.5 dB, as Broadcom's driver does.
const MARGIN: i32 = 6;
// Three quarters of a power, in quarter dB (801-DRV-0071); what three cores send together above one, 4.77 dB.
const WORLD: i32 = 5;
const THREE_CORES: i32 = 19;
// The least power asked for, 2 dBm.
const LEAST: i32 = 8;
// The steps of a TSSI reading above the idle one, and so the entries of the PHY's table of estimates.
pub const STEPS: usize = 64;

impl PowerData {
    // From a SPROM's words; None where a core's block is not programmed or cannot be power data.
    pub fn from_words(words: &[u16]) -> Option<Self> {
        let at = |core: usize, n: usize| words.get(BLOCKS[core] + n).copied();
        let mut d = PowerData { max: [0; 3], a1: [0; 3], b0: [0; 3], b1: [0; 3], less: 0, antenna: [0; 3] };
        for core in 0..3 {
            d.max[core] = at(core, 0)? as u8;
            d.a1[core] = at(core, 1)? as i16; d.b0[core] = at(core, 2)? as i16; d.b1[core] = at(core, 3)? as i16;
            if !MAX_POWER.contains(&d.max[core]) || d.a1[core] >= 0 || d.b0[core] <= 0 || d.b1[core] >= 0 { return None; }
        }
        for word in RATES { let w = *words.get(word)?; for k in 0..4 { d.less = d.less.max(2 * (w >> (4 * k) & 0xF) as u8); } }
        for (gain, (word, shift)) in d.antenna.iter_mut().zip(ANTENNAS) {
            let v = (*words.get(word)? >> shift) as u8;
            // Whole dB in six signed bits and quarters above them; 0xFF is no gain given, taken as 2 dB.
            *gain = if v == 0xFF { 8 } else { (((v << 2) as i8 >> 2) * 4).wrapping_add((v >> 6) as i8) };
        }
        Some(d)
    }

    // The power each core sends at, in quarter dBm: what the SPROM lets every rate have, less a margin; three quarters of
    // it in a `world` whose country is not known; and no more than leaves the three together under a country's `eirp`
    // (dBm). The antennas' gain is not taken off, as in the other radios' drivers.
    pub fn target(&self, eirp: Option<u8>, world: bool) -> u8 {
        let mut most = self.max[0].min(self.max[1]).min(self.max[2]) as i32 - self.less as i32 - MARGIN - if world { WORLD } else { 0 };
        if let Some(eirp) = eirp { most = most.min(4 * eirp as i32 - THREE_CORES); }
        most.max(LEAST) as u8
    }

    // The power in quarter dBm at `step`: 63 is the idle reading or less, 0 the strongest. At least -8 (-2 dBm).
    pub fn estimate(&self, core: usize, step: usize) -> i8 {
        let i = step.min(STEPS - 1) as i32;
        let numerator = 4 * 8 * (16 * self.b0[core] as i32 + self.b1[core] as i32 * i);
        let denominator = 32768 + self.a1[core] as i32 * i;
        if denominator <= 0 { return -8; }
        (numerator + denominator / 2).div_euclid(denominator).clamp(-8, i8::MAX as i32) as i8
    }
}

// A detector reading: the low six bits of the converter's register, two's complement.
pub fn tssi(register: u16) -> i8 { ((register as u8) << 2) as i8 >> 2 }

// The gain entry a core starts from, b43's fixed one, some 9 dBm on the MacBook Pro; a higher entry is a lower gain. The
// strongest one used: from there on the frames' power grows no more, while a tone's does. The weakest one.
pub const START: u16 = 40;
const START_POWER: i8 = 36;
pub const STRONGEST: u16 = 25;
const WEAKEST: u16 = 80;

// One core's gain entry, moved until the power its detector gives is the one asked for. The PHY's own control does the
// same, but runs to its strongest entry now and then, and stays there, on frames its detector was read too late for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Hold { pub entry: u16, power: i8, last: Option<i8>, over: Option<u16> }

impl Hold {
    pub const fn new() -> Self { Hold { entry: START, power: START_POWER, last: None, over: None } }

    // The estimate of the frames sent at this entry since the last look, against `target`; true when the entry changed.
    // Two estimates in a row must agree, so one read wrong moves nothing.
    pub fn look(&mut self, estimate: Option<i8>, target: u8) -> bool {
        let Some(now) = estimate else { return false };
        let agreed = self.last.replace(now).is_some_and(|last| last.abs_diff(now) <= 2);
        if !agreed { return false; }
        self.power = now;
        // An entry is worth 0.4 to 0.6 dB.
        let missing = target as i32 - now as i32;
        let step = if missing >= 3 { -(missing / 3).min(4) } else if missing <= -2 { (-missing / 2).min(4) } else { 0 };
        // Some entries are 1.75 dB apart: the one found too strong is not taken again until 2 dB are missing.
        if missing <= -2 { self.over = Some(self.entry); } else if missing >= 8 { self.over = None; }
        let strongest = self.over.map_or(STRONGEST, |over| (over + 1).clamp(STRONGEST, WEAKEST));
        let entry = (self.entry as i32 + step).clamp(strongest as i32, WEAKEST as i32) as u16;
        if entry == self.entry { return false; }
        self.entry = entry; self.last = None;
        true
    }

    // Another power is asked for: a lower one is kept to at once, by what the entry is known to send; true when it changed.
    pub fn asked(&mut self, target: u8) -> bool {
        self.last = None; self.over = None;
        let above = self.power as i32 - target as i32;
        if above <= 0 || self.entry == WEAKEST { return false; }
        self.entry = (self.entry + (above as u16 + 1) / 2).min(WEAKEST);
        self.power = target as i8;
        true
    }

    // Whether the core has what it was asked for, or all it can give.
    pub fn settled(&self, estimate: Option<i8>, target: u8) -> bool {
        let strongest = self.entry == STRONGEST || self.over.is_some_and(|over| self.entry == over + 1);
        estimate.is_some_and(|now| (-1..=2).contains(&(target as i32 - now as i32)) || strongest && (now as i32) < target as i32)
    }
}
