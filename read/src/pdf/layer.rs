//! What a page is painted on: pixels that lie over one another (ISO 32000-1, 11.3), how a colour joins what is below it,
//! and what cuts off what is painted.
use alloc::rc::Rc;
use alloc::vec::Vec;

/// How colours join (11.3.5).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Blend { Normal, Multiply, Screen, Overlay, Darken, Lighten, Dodge, Burn, HardLight, SoftLight, Difference, Exclusion, Hue, Saturation, Colour, Luminosity }

impl Blend {
    pub fn named(name: &[u8]) -> Option<Self> {
        Some(match name {
            b"Normal" | b"Compatible" => Blend::Normal, b"Multiply" => Blend::Multiply, b"Screen" => Blend::Screen, b"Overlay" => Blend::Overlay, b"Darken" => Blend::Darken, b"Lighten" => Blend::Lighten,
            b"ColorDodge" => Blend::Dodge, b"ColorBurn" => Blend::Burn, b"HardLight" => Blend::HardLight, b"SoftLight" => Blend::SoftLight, b"Difference" => Blend::Difference, b"Exclusion" => Blend::Exclusion,
            b"Hue" => Blend::Hue, b"Saturation" => Blend::Saturation, b"Color" => Blend::Colour, b"Luminosity" => Blend::Luminosity, _ => return None,
        })
    }

    // What two colours, of 0 to 255, make: `below` and `above`.
    fn join(self, below: [u8; 3], above: [u8; 3]) -> [u8; 3] {
        let each = |f: fn(i32, i32) -> i32| core::array::from_fn(|i| f(below[i] as i32, above[i] as i32).clamp(0, 255) as u8);
        fn part(n: i32) -> i32 { (n + 127) / 255 }
        fn hard(b: i32, s: i32) -> i32 { if s < 128 { part(b * 2 * s) } else { let s = 2 * s - 255; b + s - part(b * s) } }
        match self {
            Blend::Normal => above,
            Blend::Multiply => each(|b, s| part(b * s)),
            Blend::Screen => each(|b, s| b + s - part(b * s)),
            Blend::Overlay => each(|b, s| hard(s, b)),
            Blend::HardLight => each(hard),
            Blend::Darken => each(i32::min),
            Blend::Lighten => each(i32::max),
            Blend::Dodge => each(|b, s| if b == 0 { 0 } else if s == 255 { 255 } else { b * 255 / (255 - s) }),
            Blend::Burn => each(|b, s| if b == 255 { 255 } else if s == 0 { 0 } else { 255 - ((255 - b) * 255 / s).min(255) }),
            Blend::SoftLight => each(|b, s| {
                if s < 128 { return b - part(part((255 - 2 * s) * b) * (255 - b)); }
                // The root, or below a quarter a curve that is near to it.
                let d = if b <= 63 { let x = b as i64; (((16 * x - 12 * 255) * x / 255 + 4 * 255) * x / 255) as i32 } else { ((b * 255) as u32).isqrt() as i32 };
                b + part((2 * s - 255) * (d - b))
            }),
            Blend::Difference => each(|b, s| (b - s).abs()),
            Blend::Exclusion => each(|b, s| b + s - 2 * part(b * s)),
            Blend::Hue => with_light(with_spread(above, spread(below)), light(below)),
            Blend::Saturation => with_light(with_spread(below, spread(above)), light(below)),
            Blend::Colour => with_light(above.map(i32::from), light(below)),
            Blend::Luminosity => with_light(below.map(i32::from), light(above)),
        }
    }
}

fn light(c: [u8; 3]) -> i32 { (c[0] as i32 * 77 + c[1] as i32 * 151 + c[2] as i32 * 28 + 128) >> 8 }
fn spread(c: [u8; 3]) -> i32 { c.iter().max().copied().unwrap_or(0) as i32 - c.iter().min().copied().unwrap_or(0) as i32 }
fn with_spread(c: [u8; 3], spread: i32) -> [i32; 3] {
    let (low, high) = (c.iter().min().copied().unwrap_or(0) as i32, c.iter().max().copied().unwrap_or(0) as i32);
    if high == low { return [0; 3]; }
    c.map(|n| (n as i32 - low) * spread / (high - low))
}
fn with_light(c: [i32; 3], wanted: i32) -> [u8; 3] {
    let own = (c[0] * 77 + c[1] * 151 + c[2] * 28 + 128) >> 8;
    let c = c.map(|n| n + wanted - own);
    let (low, high) = (c[0].min(c[1]).min(c[2]), c[0].max(c[1]).max(c[2]));
    c.map(|n| {
        let mut n = n;
        if low < 0 && wanted > low { n = wanted + (n - wanted) * wanted / (wanted - low); }
        if high > 255 && high > wanted { n = wanted + (n - wanted) * (255 - wanted) / (high - wanted); }
        n.clamp(0, 255) as u8
    })
}

/// How much of each pixel in a box is let through; outside it nothing is.
#[derive(Debug)]
pub struct Cover { pub area: [i32; 4], pub parts: Vec<u8> }

impl Cover {
    /// The row `y` from `x` on; its first pixel that is there, and what of the row is.
    pub fn row(&self, y: i32) -> &[u8] {
        let wide = (self.area[2] - self.area[0]) as usize;
        if y < self.area[1] || y >= self.area[3] { return &[]; }
        &self.parts[(y - self.area[1]) as usize * wide..][..wide]
    }
}

/// What is painted is cut to a box, and to shapes within it.
#[derive(Clone, Debug)]
pub struct Clip { pub area: [i32; 4], pub cover: Option<Rc<Cover>> }

impl Clip {
    pub fn cut(&mut self, to: [i32; 4]) { let a = self.area; self.area = [a[0].max(to[0]), a[1].max(to[1]), a[2].min(to[2]), a[3].min(to[3])]; if self.is_empty() { self.area = [a[0], a[1], a[0], a[1]]; } }
    pub fn is_empty(&self) -> bool { self.area[0] >= self.area[2] || self.area[1] >= self.area[3] }
    /// Takes from the parts of a row what is cut off: `x` is its first pixel.
    pub fn row(&self, y: i32, x: i32, parts: &mut [u8]) { if let Some(cover) = &self.cover { times(cover, y, x, parts); } }
}

/// Multiplies a row by what a cover lets through; where it has nothing nothing comes through.
pub fn times(cover: &Cover, y: i32, x: i32, parts: &mut [u8]) {
    let row = cover.row(y);
    let from = x - cover.area[0];
    for (i, part) in parts.iter_mut().enumerate() {
        let own = usize::try_from(from + i as i32).ok().and_then(|at| row.get(at)).copied().unwrap_or(0);
        if own != 255 { *part = mul(*part, own); }
    }
}

pub fn mul(a: u8, b: u8) -> u8 { let n = a as u32 * b as u32 + 128; ((n + (n >> 8)) >> 8) as u8 }

/// Pixels in a box of the page: 0xAARRGGBB, the colours as they are, not multiplied by how opaque they are. `used` is the
/// box outside which nothing was painted.
#[derive(Clone, Debug)]
pub struct Layer { pub area: [i32; 4], pub used: [i32; 4], pub pixels: Vec<u32> }

impl Layer {
    pub fn new(area: [i32; 4], first: u32) -> Self { Self { area, used: [area[2], area[3], area[0], area[1]], pixels: alloc::vec![first; (area[2] - area[0]).max(0) as usize * (area[3] - area[1]).max(0) as usize] } }
    pub fn wide(&self) -> usize { (self.area[2] - self.area[0]).max(0) as usize }
    pub fn row(&self, y: i32) -> &[u32] { let wide = self.wide(); &self.pixels[(y - self.area[1]) as usize * wide..][..wide] }

    // A row that is painted, from a pixel on, and where in it that is.
    fn line(&mut self, y: i32, x: i32, count: usize) -> Option<&mut [u32]> {
        let wide = self.wide();
        let line = usize::try_from(y - self.area[1]).ok()?;
        let row = self.pixels.get_mut(line * wide..(line + 1) * wide)?;
        let used = &mut self.used;
        *used = [used[0].min(x.max(self.area[0])), used[1].min(y), used[2].max((x + count as i32).min(self.area[2])), used[3].max(y + 1)];
        Some(row)
    }

    /// Paints a row of colours, each as opaque as it says and as its part of `parts` lets through.
    pub fn paint(&mut self, y: i32, x: i32, parts: &[u8], blend: Blend, colour: &mut dyn FnMut(i32) -> u32) {
        let left = self.area[0];
        let Some(row) = self.line(y, x, parts.len()) else { return };
        for (i, &part) in parts.iter().enumerate() {
            if part == 0 { continue; }
            let x = x + i as i32;
            let Some(below) = usize::try_from(x - left).ok().and_then(|at| row.get_mut(at)) else { continue };
            let above = colour(x);
            *below = over(*below, above, mul(part, (above >> 24) as u8), blend);
        }
    }

    /// The same, but the colours are asked for all dots one after another, whether a dot is painted or not.
    pub fn paint_all(&mut self, y: i32, x: i32, parts: &[u8], blend: Blend, colour: &mut dyn FnMut(i32) -> u32) {
        let left = self.area[0];
        let Some(row) = self.line(y, x, parts.len()) else { return };
        for (i, &part) in parts.iter().enumerate() {
            let x = x + i as i32;
            let above = colour(x);
            if part == 0 || above < 0x0100_0000 { continue; }
            let Some(below) = usize::try_from(x - left).ok().and_then(|at| row.get_mut(at)) else { continue };
            *below = if part == 255 && above >= 0xFF00_0000 && blend == Blend::Normal { above } else { over(*below, above, mul(part, (above >> 24) as u8), blend) };
        }
    }

    /// The same with one opaque colour, which most of a page is.
    pub fn fill(&mut self, y: i32, x: i32, parts: &[u8], colour: u32) {
        let from = x - self.area[0];
        let Some(row) = self.line(y, x, parts.len()) else { return };
        let skip = (-from).max(0) as usize;
        let Some(row) = row.get_mut(from.max(0) as usize..) else { return };
        let full = colour | 0xFF00_0000;
        for (below, &part) in row.iter_mut().zip(parts.get(skip..).unwrap_or(&[])) {
            match part {
                0 => {}
                255 => *below = full,
                _ if *below >= 0xFF00_0000 => *below = mixed(*below, full, part) | 0xFF00_0000,
                _ => *below = over(*below, full, part, Blend::Normal),
            }
        }
    }

    /// The same without what nothing was painted on around it.
    pub fn cut(self) -> Self {
        let used = self.used;
        if used == self.area { return self; }
        if used[0] >= used[2] || used[1] >= used[3] { let a = self.area; return Self::new([a[0], a[1], a[0], a[1]], 0); }
        let mut pixels = Vec::with_capacity((used[2] - used[0]) as usize * (used[3] - used[1]) as usize);
        for y in used[1]..used[3] { pixels.extend_from_slice(&self.row(y)[(used[0] - self.area[0]) as usize..(used[2] - self.area[0]) as usize]); }
        Self { area: used, used, pixels }
    }

    /// Paints another layer over this one, by parts and through what cuts it.
    pub fn lay(&mut self, other: &Layer, clip: &Clip, soft: Option<&Cover>, opaque: u8, blend: Blend) {
        let mut parts = Vec::new();
        let (from, to) = (other.used[0].max(clip.area[0]), other.used[2].min(clip.area[2]));
        if from >= to { return; }
        for y in other.used[1].max(clip.area[1])..other.used[3].min(clip.area[3]) {
            parts.clear();
            parts.resize((to - from) as usize, opaque);
            clip.row(y, from, &mut parts);
            if let Some(soft) = soft { times(soft, y, from, &mut parts); }
            let row = other.row(y);
            self.paint(y, from, &parts, blend, &mut |x| row[(x - other.area[0]) as usize]);
        }
    }
}

// Two colours by how much there is of the second, of 255.
fn mixed(a: u32, b: u32, part: u8) -> u32 {
    let part = part as u32 + (part >> 7) as u32;
    let two = |mask: u32| ((a & mask) * (256 - part) + (b & mask) * part) >> 8 & mask;
    // Red and blue at once, then green.
    two(0x00FF_00FF) | two(0x0000_FF00)
}

fn parts(c: u32) -> [u8; 3] { [(c >> 16) as u8, (c >> 8) as u8, c as u8] }

/// A colour over another, as opaque as `part` says.
fn over(below: u32, above: u32, part: u8, blend: Blend) -> u32 {
    let under = below >> 24;
    if part == 0 { return below; }
    if under == 0 { return (part as u32) << 24 | above & 0xFF_FFFF; }
    // Where there is nothing below a colour is itself; where there is, both make one.
    let above = if blend == Blend::Normal { above } else {
        let [r, g, b] = blend.join(parts(below), parts(above));
        let joined = (r as u32) << 16 | (g as u32) << 8 | b as u32;
        if under == 255 { joined } else { mixed(above, joined, under as u8) }
    };
    if under == 255 { return mixed(below, above, part) | 0xFF00_0000; }
    let all = part as u32 + under - mul(part, under as u8) as u32;
    let share = (part as u32 * 255 + all / 2) / all.max(1);
    mixed(below, above, share.min(255) as u8) | all << 24
}
