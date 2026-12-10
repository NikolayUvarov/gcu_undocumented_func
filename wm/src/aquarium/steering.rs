//! The reference aquarium's steering model, steering-v1 (MIT, THIRD_PARTY.md; 000-APP-0174): 16 features, two layers
//! of 64 with ReLU, and 3 outputs, the direction a fish wants to swim in. Its float32 weights are read once into the
//! aquarium's Q16.16 and run in integers, the same on every target; its features come from the reef as the reference
//! takes them from its school. The reef has no side walls and its fish keep no energy: those features are 0 and 0.7.
use alloc::vec::Vec;

use super::brain::Steer;
use super::math::{div, hash, mul, q, sin, F, ONE, V3};
use super::world::{World, FLOOR};

pub const FEATURES: usize = 16;
pub const HIDDEN: usize = 64;
pub const OUTPUTS: usize = 3;
// Where each array starts in the one vector of weights: w0 16 × 64, b0, w1 64 × 64, b1, w2 64 × 3, b2, row-major.
const W0: usize = 0;
const B0: usize = W0 + FEATURES * HIDDEN;
const W1: usize = B0 + HIDDEN;
const B1: usize = W1 + HIDDEN * HIDDEN;
const W2: usize = B1 + HIDDEN;
const B2: usize = W2 + HIDDEN * OUTPUTS;
pub const WEIGHTS: usize = B2 + OUTPUTS;

/// The six arrays as the reference ships them: little-endian float32, input by output (SHA-256 in THIRD_PARTY.md).
pub const ARRAYS: [&[u8]; 6] = [include_bytes!("steering-v1/w0.f32le"), include_bytes!("steering-v1/b0.f32le"), include_bytes!("steering-v1/w1.f32le"),
                                include_bytes!("steering-v1/b1.f32le"), include_bytes!("steering-v1/w2.f32le"), include_bytes!("steering-v1/b2.f32le")];

// The water's top and the height over the sand the fish keep from, and how far they feel them (the reference's 0.65).
const TOP: F = q!(0.9);
const BOTTOM: F = FLOOR + q!(0.2);
const MARGIN: F = q!(0.65);
const ENERGY: F = q!(0.7);

/// A float32's bits in Q16.16, rounded to the nearest; None for an infinity, a NaN or a value beyond ±32768.
pub fn fixed(bits: u32) -> Option<F> {
    let (exp, man) = (((bits >> 23) & 0xFF) as i32, (bits & 0x7F_FFFF) as i64 | 1 << 23);
    if exp == 0xFF { return None; }
    if exp == 0 { return Some(0); } // zero, and what is below Q16.16's step
    // the value is man × 2^(exp - 150), in Q16.16 man × 2^(exp - 134)
    let shift = exp - 134;
    let v = if shift >= 0 { if shift > 8 { return None; } man << shift } else if shift < -40 { 0 } else { (man + (1 << (-shift - 1))) >> -shift };
    if v > i32::MAX as i64 { return None; }
    Some(if bits >> 31 == 1 { -(v as F) } else { v as F })
}

/// The network, its weights in Q16.16.
pub struct Mlp { w: Vec<F> }

impl Mlp {
    /// steering-v1 from its arrays; None when one is not the size or a weight not finite, or the memory is refused.
    pub fn v1() -> Option<Self> {
        let sizes = [FEATURES * HIDDEN, HIDDEN, HIDDEN * HIDDEN, HIDDEN, HIDDEN * OUTPUTS, OUTPUTS];
        let mut w = Vec::new();
        w.try_reserve_exact(WEIGHTS).ok()?;
        for (bytes, n) in ARRAYS.iter().zip(sizes) {
            if bytes.len() != n * 4 { return None; }
            for b in bytes.chunks_exact(4) { w.push(fixed(u32::from_le_bytes([b[0], b[1], b[2], b[3]]))?); }
        }
        Some(Self { w })
    }

    /// The outputs for one fish's features: relu(x·w0 + b0), relu(·w1 + b1), ·w2 + b2, each sum in 64 bits.
    pub fn run(&self, x: &[F; FEATURES]) -> [F; OUTPUTS] {
        let w = &self.w;
        let layer = |input: &[F], weights: usize, bias: usize, out: &mut [F], relu: bool| {
            let n = out.len();
            for (j, o) in out.iter_mut().enumerate() {
                let mut sum = (w[bias + j] as i64) << 16;
                for (i, &v) in input.iter().enumerate() { sum += v as i64 * w[weights + i * n + j] as i64; }
                let v = ((sum + (1 << 15)) >> 16).clamp(i32::MIN as i64, i32::MAX as i64) as F;
                *o = if relu { v.max(0) } else { v };
            }
        };
        let (mut h0, mut h1, mut y) = ([0; HIDDEN], [0; HIDDEN], [0; OUTPUTS]);
        layer(x, W0, B0, &mut h0, true);
        layer(&h0, W1, B1, &mut h1, true);
        layer(&h1, W2, B2, &mut y, false);
        y
    }
}

/// The features of fish `i` as the reference's `School.decide` takes them: the way to its aim, its velocity, the
/// school about it, the water's top and bottom near it, its hunger and energy, its tail's beat and its boldness.
pub fn features(world: &World, i: usize) -> [F; FEATURES] {
    let f = &world.fish[i];
    let gap = f.target.sub(f.pos);
    let far = gap.len().max(q!(0.3));
    let aim = V3::new(div(gap.x, far), div(gap.y, far), div(gap.z, far));
    let velocity = f.velocity();
    // Apart from those too near, towards the middle of those within 3 and along their headings.
    let heading = f.heading();
    let (mut apart, mut middle, mut along, mut near) = (V3::new(0, 0, 0), V3::new(0, 0, 0), V3::new(0, 0, 0), 0);
    for (j, o) in world.fish.iter().enumerate() {
        if j == i { continue; }
        let off = f.pos.sub(o.pos);
        let d = off.len();
        if d < q!(1.25) { apart = apart.add(off.scale(div(q!(1.25) - d, d.max(q!(0.08))))); }
        if d < q!(3.0) { (middle, along, near) = (middle.sub(off), along.add(o.heading()), near + 1); }
    }
    let n = near.max(1);
    let (middle, along) = (V3::new(middle.x / n, middle.y / n, middle.z / n), V3::new(along.x / n, along.y / n, along.z / n).sub(heading));
    let social = apart.scale(q!(1.5)).add(middle.scale(q!(0.08))).add(along.scale(q!(0.12)));
    let wall = (MARGIN - (f.pos.y - BOTTOM)).max(0) - (MARGIN - (TOP - f.pos.y)).max(0);
    let one = |v: F| v.clamp(-ONE, ONE);
    let bold = q!(0.65) + mul(q!(0.55), (hash(f.id, 0xB01D) & 0xFFFF) as F) - ONE;
    [aim.x, aim.y, aim.z, velocity.x, velocity.y, velocity.z, one(social.x), one(social.y), one(social.z), 0, one(2 * wall), 0,
     f.hunger, ENERGY, sin(f.phase), bold]
}

impl Steer for Mlp {
    fn decide(&mut self, world: &World, i: usize) -> Option<V3> {
        let y = self.run(&features(world, i));
        Some(V3::new(y[0].clamp(-ONE, ONE), y[1].clamp(-ONE, ONE), y[2].clamp(-ONE, ONE)))
    }
    fn bytes(&self) -> usize { self.w.capacity() * core::mem::size_of::<F>() }
}
