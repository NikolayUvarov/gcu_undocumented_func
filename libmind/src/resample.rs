//! Sample rates changed for music (268-APP-0254): a polyphase windowed-sinc filter run in fixed point, its passband to
//! 20 kHz (or 45.352 % of the lower rate), its stopband 100 dB down from where an image or alias would reach the
//! passband. Output sample n is input time n × from / to exactly: the filter adds no delay to the time base.
use alloc::vec::Vec;

/// The Kaiser design's stopband attenuation.
pub const ATTENUATION_DB: f64 = 100.0;
/// Samples in and out are 24-bit, in an i32.
pub const LIMIT: i32 = (1 << 23) - 1;
/// Phases tabulated at most; a ratio needing more interpolates between them.
const MAX_PHASES: u64 = 1024;
/// Input frames held besides the filter's span.
const CHUNK: usize = 2048;
// Coefficients in Q30.
const SHIFT: u32 = 30;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Error { Rate, TooLarge }

#[derive(Clone)]
pub struct Resampler {
    channels: usize,
    up: u64,
    down: u64,
    phases: u64,
    exact: bool,
    taps: usize,
    table: Vec<i32>,
    buffer: Vec<i32>,
    held: usize,
    base: i64,
    next: u64,
    fed: u64,
}

/// The passband's edge and the filter's length (taps a phase) for a conversion.
pub fn design(from: u32, to: u32) -> (f64, usize) {
    let lower = from.min(to) as f64;
    let pass = (lower * 0.45352).min(20_000.0);
    let transition = (lower - 2.0 * pass) / from as f64;
    let taps = ((ATTENUATION_DB - 7.95) / (14.36 * transition)) as usize + 2;
    (pass, taps + taps % 2)
}

/// The bytes a resampler takes: its table and its buffer.
pub fn memory(from: u32, to: u32, channels: usize) -> usize {
    let (up, _) = ratio(from, to);
    let (_, taps) = design(from, to);
    let rows = if up <= MAX_PHASES { up } else { MAX_PHASES + 1 };
    (rows as usize * taps + (taps + CHUNK) * channels) * 4
}

fn gcd(a: u64, b: u64) -> u64 { if b == 0 { a } else { gcd(b, a % b) } }
fn ratio(from: u32, to: u32) -> (u64, u64) { let g = gcd(from as u64, to as u64).max(1); (to as u64 / g, from as u64 / g) }

impl Resampler {
    pub fn new(from: u32, to: u32, channels: usize, quota: usize) -> Result<Self, Error> {
        if !(1_000..=768_000).contains(&from) || !(1_000..=768_000).contains(&to) || !(1..=8).contains(&channels) { return Err(Error::Rate); }
        if memory(from, to, channels) > quota { return Err(Error::TooLarge); }
        let (up, down) = ratio(from, to);
        let exact = up <= MAX_PHASES;
        let phases = if exact { up } else { MAX_PHASES };
        let (_, taps) = design(from, to);
        let rows = if exact { phases as usize } else { phases as usize + 1 };
        let mut table = Vec::new();
        table.try_reserve_exact(rows * taps).map_err(|_| Error::TooLarge)?;
        if from != to { fill(&mut table, from, to, phases, rows, taps); }
        let mut buffer = Vec::new();
        buffer.try_reserve_exact((taps + CHUNK) * channels).map_err(|_| Error::TooLarge)?;
        buffer.resize((taps + CHUNK) * channels, 0);
        // The span before the first sample is silence.
        let held = if from == to { 0 } else { taps / 2 - 1 };
        Ok(Self { channels, up, down, phases, exact, taps, table, buffer, held, base: -(held as i64), next: 0, fed: 0 })
    }

    /// Starts again as new, the table kept (after a seek or a pause).
    pub fn reset(&mut self) {
        self.buffer.fill(0);
        self.held = if self.up == self.down { 0 } else { self.taps / 2 - 1 };
        self.base = -(self.held as i64);
        (self.next, self.fed) = (0, 0);
    }

    /// Input frames held until later output needs them (the filter's half span).
    pub fn latency(&self) -> usize { if self.up == self.down { 0 } else { self.taps / 2 } }

    /// Interleaved input frames taken and output frames written.
    pub fn process(&mut self, input: &[i32], output: &mut [i32]) -> (usize, usize) {
        let channels = self.channels;
        let (inputs, outputs) = (input.len() / channels, output.len() / channels);
        if self.up == self.down {
            let n = inputs.min(outputs);
            for (o, i) in output[..n * channels].iter_mut().zip(&input[..n * channels]) { *o = (*i).clamp(-LIMIT, LIMIT); }
            self.fed += n as u64;
            self.next += n as u64;
            return (n, n);
        }
        let (mut taken, mut made) = (0, 0);
        loop {
            made += self.produce(&mut output[made * channels..outputs * channels]);
            if made == outputs || taken == inputs { break; }
            self.compact();
            let n = (self.buffer.len() / channels - self.held).min(inputs - taken);
            let at = self.held * channels;
            for (b, i) in self.buffer[at..at + n * channels].iter_mut().zip(&input[taken * channels..(taken + n) * channels]) { *b = (*i).clamp(-LIMIT, LIMIT); }
            self.held += n;
            taken += n;
            self.fed += n as u64;
        }
        (taken, made)
    }

    /// At the end of the input: the output frames still owed, ceil(input × to / from) in all; 0 once none are.
    pub fn finish(&mut self, output: &mut [i32]) -> usize {
        let owed = (self.fed * self.up).div_ceil(self.down).saturating_sub(self.next) as usize;
        let outputs = (output.len() / self.channels).min(owed);
        let mut made = 0;
        while made < outputs {
            made += self.produce(&mut output[made * self.channels..outputs * self.channels]);
            if made == outputs { break; }
            self.compact();
            let room = self.buffer.len() / self.channels - self.held;
            self.buffer[self.held * self.channels..(self.held + room) * self.channels].fill(0);
            self.held += room;
        }
        made
    }

    // Output frames whose span is held, into `output`.
    fn produce(&mut self, output: &mut [i32]) -> usize {
        let (channels, taps, half) = (self.channels, self.taps, self.taps as i64 / 2);
        let mut made = 0;
        while (made + 1) * channels <= output.len() {
            let t = self.next * self.down;
            let (i, phase) = ((t / self.up) as i64, t % self.up);
            if i + half >= self.base + self.held as i64 { break; }
            let from = (i + 1 - half - self.base) as usize * channels;
            let span = &self.buffer[from..from + taps * channels];
            for channel in 0..channels {
                let value = if self.exact {
                    dot(&self.table[phase as usize * taps..][..taps], span, channel, channels) as i128
                } else {
                    let scaled = phase * self.phases;
                    let (row, fraction) = ((scaled / self.up) as usize, (scaled % self.up) as i128);
                    let a = dot(&self.table[row * taps..][..taps], span, channel, channels) as i128;
                    let b = dot(&self.table[(row + 1) * taps..][..taps], span, channel, channels) as i128;
                    a + (b - a) * fraction / self.up as i128
                };
                output[made * channels + channel] = ((value + (1 << (SHIFT - 1))) >> SHIFT).clamp(-LIMIT as i128, LIMIT as i128) as i32;
            }
            made += 1;
            self.next += 1;
        }
        made
    }

    // Drops the frames no later output needs.
    fn compact(&mut self) {
        let first = ((self.next * self.down) / self.up) as i64 + 1 - self.taps as i64 / 2;
        let drop = ((first - self.base).max(0) as usize).min(self.held);
        if drop == 0 { return; }
        self.buffer.copy_within(drop * self.channels..self.held * self.channels, 0);
        self.held -= drop;
        self.base += drop as i64;
    }
}

fn dot(coefficients: &[i32], span: &[i32], channel: usize, channels: usize) -> i64 {
    coefficients.iter().enumerate().map(|(k, &c)| c as i64 * span[k * channels + channel] as i64).sum()
}

// The rows of the table: row r is the filter at a fraction r / phases of an input sample, each summing to exactly 1.
fn fill(table: &mut Vec<i32>, from: u32, to: u32, phases: u64, rows: usize, taps: usize) {
    let cutoff = from.min(to) as f64 / 2.0 / from as f64;
    let half = taps as f64 / 2.0;
    let window = Kaiser::new(0.1102 * (ATTENUATION_DB - 8.7));
    let a = PI * 2.0 * cutoff;
    // sin(a(d - φ)) = sin(ad)cos(aφ) - cos(ad)sin(aφ), with sin and cos of ad once per tap.
    let offsets: Vec<f64> = (0..taps).map(|k| k as f64 - (half - 1.0)).collect();
    let (sines, cosines): (Vec<f64>, Vec<f64>) = offsets.iter().map(|&d| (sin(a * d), sin(a * d + PI / 2.0))).unzip();
    let mut row = alloc::vec![0f64; taps];
    for r in 0..rows {
        let phase = r as f64 / phases as f64;
        let (s, c) = (sin(a * phase), sin(a * phase + PI / 2.0));
        let mut sum = 0.0;
        for k in 0..taps {
            let tau = offsets[k] - phase;
            let x = tau / half;
            let sinc = if tau.abs() < 1e-12 { 2.0 * cutoff } else { (sines[k] * c - cosines[k] * s) / (PI * tau) };
            row[k] = sinc * window.at(x * x);
            sum += row[k];
        }
        let start = table.len();
        let mut total = 0i64;
        for &v in &row { let q = round(v / sum * (1u64 << SHIFT) as f64); total += q; table.push(q as i32); }
        let centre = start + (taps / 2 - 1);
        table[centre] += ((1i64 << SHIFT) - total) as i32;
    }
}

const PI: f64 = core::f64::consts::PI;

fn round(x: f64) -> i64 { if x >= 0.0 { (x + 0.5) as i64 } else { -((-x + 0.5) as i64) } }

// Sine without libm: reduced to [-π/2, π/2], then its Taylor series.
fn sin(x: f64) -> f64 {
    let turns = round(x / (2.0 * PI));
    let mut x = x - turns as f64 * 2.0 * PI;
    if x > PI / 2.0 { x = PI - x } else if x < -PI / 2.0 { x = -PI - x }
    let (x2, mut term, mut sum) = (x * x, x, x);
    for n in 1..12 { term = -term * x2 / ((2 * n) as f64 * (2 * n + 1) as f64); sum += term; }
    sum
}

// The Kaiser window as a function of x², tabulated: I0(β√(1−u)) is a power series in 1−u, so no square root is needed.
struct Kaiser { table: Vec<f64> }

const KAISER_POINTS: usize = 4096;

impl Kaiser {
    fn new(beta: f64) -> Self {
        let i0 = |z2: f64| { let (mut term, mut sum) = (1.0, 1.0); for k in 1..60 { term *= z2 / 4.0 / (k * k) as f64; sum += term; if term < sum * 1e-17 { break; } } sum };
        let peak = i0(beta * beta);
        Self { table: (0..=KAISER_POINTS).map(|i| i0(beta * beta * (1.0 - i as f64 / KAISER_POINTS as f64)) / peak).collect() }
    }
    fn at(&self, u: f64) -> f64 {
        if u >= 1.0 { return self.table[KAISER_POINTS]; }
        let x = u.max(0.0) * KAISER_POINTS as f64;
        let i = x as usize;
        self.table[i] + (self.table[i + 1] - self.table[i]) * (x - i as f64)
    }
}
