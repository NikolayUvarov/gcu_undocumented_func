// A bounded sine tone for audio checks (205-DRV-0156): interleaved stereo i16 in integer arithmetic, from a quarter-wave table.
#![allow(dead_code)]

/// round(32768 * sin(i * pi / 512)) for i in 0..=256: a quarter period of 1024 points.
pub const QUARTER: [u16; 257] = [
    0, 201, 402, 603, 804, 1005, 1206, 1407, 1608, 1809, 2009, 2210, 2411, 2611, 2811, 3012,
    3212, 3412, 3612, 3812, 4011, 4211, 4410, 4609, 4808, 5007, 5205, 5404, 5602, 5800, 5998, 6195,
    6393, 6590, 6787, 6983, 7180, 7376, 7571, 7767, 7962, 8157, 8351, 8546, 8740, 8933, 9127, 9319,
    9512, 9704, 9896, 10088, 10279, 10469, 10660, 10850, 11039, 11228, 11417, 11605, 11793, 11980, 12167, 12354,
    12540, 12725, 12910, 13095, 13279, 13463, 13646, 13828, 14010, 14192, 14373, 14553, 14733, 14912, 15091, 15269,
    15447, 15624, 15800, 15976, 16151, 16326, 16500, 16673, 16846, 17018, 17190, 17361, 17531, 17700, 17869, 18037,
    18205, 18372, 18538, 18703, 18868, 19032, 19195, 19358, 19520, 19681, 19841, 20001, 20160, 20318, 20475, 20632,
    20788, 20943, 21097, 21251, 21403, 21555, 21706, 21856, 22006, 22154, 22302, 22449, 22595, 22740, 22884, 23028,
    23170, 23312, 23453, 23593, 23732, 23870, 24008, 24144, 24279, 24414, 24548, 24680, 24812, 24943, 25073, 25202,
    25330, 25457, 25583, 25708, 25833, 25956, 26078, 26199, 26320, 26439, 26557, 26674, 26791, 26906, 27020, 27133,
    27246, 27357, 27467, 27576, 27684, 27791, 27897, 28002, 28106, 28209, 28311, 28411, 28511, 28610, 28707, 28803,
    28899, 28993, 29086, 29178, 29269, 29359, 29448, 29535, 29622, 29707, 29792, 29875, 29957, 30038, 30118, 30196,
    30274, 30350, 30425, 30499, 30572, 30644, 30715, 30784, 30853, 30920, 30986, 31050, 31114, 31177, 31238, 31298,
    31357, 31415, 31471, 31527, 31581, 31634, 31686, 31737, 31786, 31834, 31881, 31927, 31972, 32015, 32058, 32099,
    32138, 32177, 32214, 32251, 32286, 32319, 32352, 32383, 32413, 32442, 32470, 32496, 32522, 32546, 32568, 32590,
    32610, 32629, 32647, 32664, 32679, 32693, 32706, 32718, 32729, 32738, 32746, 32753, 32758, 32762, 32766, 32767,
    32768,
];

pub const RATE: u32 = 48_000;
/// The longest tone: one minute.
pub const MAX_SECONDS: u32 = 60;

/// Which channels carry the tone; the other is silent (channel identity check).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Channels {
    Both,
    Left,
    Right,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refusal {
    Rate(u32),
    Frequency(u32),
    Amplitude(i16),
    Frames(u32),
}

/// amplitude * sin(2 pi phase / rate) for phase < rate, rounded; never above amplitude in magnitude.
pub fn sample(phase: u32, rate: u32, amplitude: i16) -> i16 {
    // Position in 1/1024 periods with 16 fraction bits.
    let pos = ((phase as u64) << 26) / rate as u64;
    let quadrant = (pos >> 24) & 3;
    let i = ((pos >> 16) & 0xFF) as usize;
    let frac = (pos & 0xFFFF) as i64;
    let (a, b) = if quadrant & 1 == 0 { (QUARTER[i], QUARTER[i + 1]) } else { (QUARTER[256 - i], QUARTER[255 - i]) };
    // Interpolated in Q31, scaled, rounded once.
    let s = ((a as i64) << 16) + (b as i64 - a as i64) * frac;
    let m = ((s * amplitude.max(0) as i64 + (1 << 30)) >> 31) as i16;
    if quadrant >= 2 { -m } else { m }
}

fn gcd(mut a: u32, mut b: u32) -> u32 {
    while b != 0 {
        (a, b) = (b, a % b);
    }
    a
}

/// A tone of a fixed number of frames; the phase steps exactly by frequency modulo rate.
#[derive(Clone, Debug)]
pub struct Tone {
    rate: u32,
    hz: u32,
    amplitude: i16,
    channels: Channels,
    phase: u32,
    left: u32,
}

impl Tone {
    pub fn new(rate: u32, hz: u32, amplitude: i16, channels: Channels, frames: u32) -> Result<Tone, Refusal> {
        if !(8_000..=192_000).contains(&rate) {
            return Err(Refusal::Rate(rate));
        }
        if hz == 0 || hz >= rate / 2 {
            return Err(Refusal::Frequency(hz));
        }
        if amplitude < 0 {
            return Err(Refusal::Amplitude(amplitude));
        }
        if frames > rate * MAX_SECONDS {
            return Err(Refusal::Frames(frames));
        }
        Ok(Tone { rate, hz, amplitude, channels, phase: 0, left: frames })
    }

    /// Frames in one exact period (48 for 1 kHz at 48 kHz).
    pub fn period_frames(&self) -> u32 {
        self.rate / gcd(self.hz, self.rate)
    }

    pub fn frames_left(&self) -> u32 {
        self.left
    }

    /// Fills whole frames (left, right) up to the bound; returns the frames written.
    pub fn fill(&mut self, out: &mut [i16]) -> usize {
        let frames = (out.len() / 2).min(self.left as usize);
        for frame in out[..frames * 2].chunks_exact_mut(2) {
            let s = sample(self.phase, self.rate, self.amplitude);
            frame[0] = if self.channels == Channels::Right { 0 } else { s };
            frame[1] = if self.channels == Channels::Left { 0 } else { s };
            self.phase += self.hz;
            if self.phase >= self.rate {
                self.phase -= self.rate;
            }
        }
        self.left -= frames as u32;
        frames
    }
}
