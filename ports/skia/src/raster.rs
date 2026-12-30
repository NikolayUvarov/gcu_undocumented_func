#![forbid(unsafe_code)]
//! Safe `#![no_std]` + `alloc` CPU-only 2D vector & image rasterization engine (`ports/skia/`,
//! `650-DEV-0017`), backing the Skia 148 C++23 sysroot headers for `--force-cpu-painting`
//! (`HeadlessWebView`, `Compositor`, and CMake `unofficial::skia::skia` consumers).

use alloc::vec;
use alloc::vec::Vec;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u32)]
pub enum ColorType {
    Unknown = 0,
    Alpha8 = 1,
    RGBA8888 = 4,
    BGRA8888 = 6,
}

impl ColorType {
    pub fn from_u32(v: u32) -> Self {
        match v {
            1 => Self::Alpha8,
            4 => Self::RGBA8888,
            6 => Self::BGRA8888,
            _ => Self::BGRA8888,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u32)]
pub enum AlphaType {
    Unknown = 0,
    Opaque = 1,
    Premul = 2,
    Unpremul = 3,
}

impl AlphaType {
    pub fn from_u32(v: u32) -> Self {
        match v {
            1 => Self::Opaque,
            2 => Self::Premul,
            3 => Self::Unpremul,
            _ => Self::Premul,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u32)]
pub enum BlendMode {
    Clear = 0,
    Src = 1,
    Dst = 2,
    SrcOver = 3,
    DstOver = 4,
    SrcIn = 5,
    DstIn = 6,
    SrcOut = 7,
    DstOut = 8,
    SrcATop = 9,
    DstATop = 10,
    Xor = 11,
    Plus = 12,
    Modulate = 13,
    Screen = 14,
    Multiply = 24,
}

impl BlendMode {
    pub fn from_u32(v: u32) -> Self {
        match v {
            0 => Self::Clear,
            1 => Self::Src,
            2 => Self::Dst,
            3 => Self::SrcOver,
            4 => Self::DstOver,
            5 => Self::SrcIn,
            6 => Self::DstIn,
            7 => Self::SrcOut,
            8 => Self::DstOut,
            9 => Self::SrcATop,
            10 => Self::DstATop,
            11 => Self::Xor,
            12 => Self::Plus,
            13 => Self::Modulate,
            14 => Self::Screen,
            24 => Self::Multiply,
            _ => Self::SrcOver,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FillRule {
    Winding,
    EvenOdd,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StrokeCap {
    Butt,
    Round,
    Square,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StrokeJoin {
    Miter,
    Round,
    Bevel,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TileMode {
    Clamp,
    Repeat,
    Mirror,
}

impl TileMode {
    pub fn from_u32(v: u32) -> Self {
        match v {
            1 => Self::Repeat,
            2 => Self::Mirror,
            _ => Self::Clamp,
        }
    }

    pub fn apply(self, t: f32) -> f32 {
        match self {
            Self::Clamp => t.clamp(0.0, 1.0),
            Self::Repeat => {
                let f = t - libm_floor(t);
                if f < 0.0 { f + 1.0 } else { f }
            }
            Self::Mirror => {
                let period = t - 2.0 * libm_floor(t * 0.5);
                let p = if period < 0.0 { period + 2.0 } else { period };
                if p > 1.0 { 2.0 - p } else { p }
            }
        }
    }
}

#[inline]
pub fn libm_sqrt(x: f32) -> f32 {
    if x <= 0.0 {
        return 0.0;
    }
    let mut y = f32::from_bits((x.to_bits() >> 1) + 0x1fc0_0000);
    for _ in 0..4 {
        y = 0.5 * (y + x / y);
    }
    y
}

#[inline]
pub fn libm_floor(x: f32) -> f32 {
    let i = x as i32;
    let f = i as f32;
    if x < f { f - 1.0 } else { f }
}

#[inline]
pub fn libm_ceil(x: f32) -> f32 {
    let i = x as i32;
    let f = i as f32;
    if x > f { f + 1.0 } else { f }
}

#[inline]
pub fn libm_abs(x: f32) -> f32 {
    if x < 0.0 { -x } else { x }
}

#[inline]
pub fn libm_sin_cos(rad: f32) -> (f32, f32) {
    const PI: f32 = core::f32::consts::PI;
    const TWO_PI: f32 = 2.0 * PI;
    let mut x = rad - TWO_PI * libm_floor((rad + PI) / TWO_PI);
    let mut sign_cos = 1.0f32;
    if x > PI * 0.5 {
        x = PI - x;
        sign_cos = -1.0;
    } else if x < -PI * 0.5 {
        x = -PI - x;
        sign_cos = -1.0;
    }
    let x2 = x * x;
    let s = x * (1.0 - x2 / 6.0 * (1.0 - x2 / 20.0 * (1.0 - x2 / 42.0)));
    let c = sign_cos * (1.0 - x2 * 0.5 * (1.0 - x2 / 12.0 * (1.0 - x2 / 30.0)));
    (s, c)
}

#[inline]
pub fn libm_atan2(y: f32, x: f32) -> f32 {
    const PI: f32 = core::f32::consts::PI;
    const HALF_PI: f32 = 0.5 * PI;
    if libm_abs(x) < 1e-12 && libm_abs(y) < 1e-12 {
        return 0.0;
    }
    let ay = libm_abs(y);
    let ax = libm_abs(x);
    let swap = ay > ax;
    let r = if swap { ax / ay } else { ay / ax };
    let r2 = r * r;
    let mut a = r * (0.999_866 + r2 * (-0.330_299_5 + r2 * (0.180_141 - r2 * (0.085_133 - r2 * 0.020_835_1))));
    if swap {
        a = HALF_PI - a;
    }
    if x < 0.0 {
        a = PI - a;
    }
    if y < 0.0 { -a } else { a }
}

/// Premultiplied RGBA pixel (`[r, g, b, a]` in `0..=255`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct PremulPixel {
    pub r: u8,
    pub g: u8,
    pub b: u8,
    pub a: u8,
}

impl PremulPixel {
    pub const TRANSPARENT: Self = Self { r: 0, g: 0, b: 0, a: 0 };

    /// Construct from unpremultiplied `0xAARRGGBB` (`SkColor`).
    pub fn from_argb(argb: u32) -> Self {
        let a = ((argb >> 24) & 0xFF) as u32;
        let r = ((argb >> 16) & 0xFF) as u32;
        let g = ((argb >> 8) & 0xFF) as u32;
        let b = (argb & 0xFF) as u32;
        Self {
            r: ((r * a + 127) / 255) as u8,
            g: ((g * a + 127) / 255) as u8,
            b: ((b * a + 127) / 255) as u8,
            a: a as u8,
        }
    }

    pub fn from_rgba_f32(r: f32, g: f32, b: f32, a: f32) -> Self {
        let af = a.clamp(0.0, 1.0);
        let rf = (r.clamp(0.0, 1.0) * af * 255.0 + 0.5) as u32;
        let gf = (g.clamp(0.0, 1.0) * af * 255.0 + 0.5) as u32;
        let bf = (b.clamp(0.0, 1.0) * af * 255.0 + 0.5) as u32;
        let ai = (af * 255.0 + 0.5) as u32;
        Self {
            r: rf.min(255) as u8,
            g: gf.min(255) as u8,
            b: bf.min(255) as u8,
            a: ai.min(255) as u8,
        }
    }

    pub fn scale_coverage(self, cov: u8) -> Self {
        if cov == 255 {
            return self;
        }
        if cov == 0 {
            return Self::TRANSPARENT;
        }
        let c = u32::from(cov);
        Self {
            r: ((u32::from(self.r) * c + 127) / 255) as u8,
            g: ((u32::from(self.g) * c + 127) / 255) as u8,
            b: ((u32::from(self.b) * c + 127) / 255) as u8,
            a: ((u32::from(self.a) * c + 127) / 255) as u8,
        }
    }
}

#[inline]
fn mul255(a: u32, b: u32) -> u32 {
    (a * b + 127) / 255
}

pub fn blend_pixel(src: PremulPixel, dst: PremulPixel, mode: BlendMode) -> PremulPixel {
    let (sr, sg, sb, sa) = (u32::from(src.r), u32::from(src.g), u32::from(src.b), u32::from(src.a));
    let (dr, dg, db, da) = (u32::from(dst.r), u32::from(dst.g), u32::from(dst.b), u32::from(dst.a));
    let inv_sa = 255 - sa;
    let inv_da = 255 - da;

    let (or, og, ob, oa) = match mode {
        BlendMode::Clear => (0, 0, 0, 0),
        BlendMode::Src => (sr, sg, sb, sa),
        BlendMode::Dst => (dr, dg, db, da),
        BlendMode::SrcOver => {
            if sa == 255 {
                (sr, sg, sb, 255)
            } else if sa == 0 {
                (dr, dg, db, da)
            } else {
                (
                    sr + mul255(dr, inv_sa),
                    sg + mul255(dg, inv_sa),
                    sb + mul255(db, inv_sa),
                    sa + mul255(da, inv_sa),
                )
            }
        }
        BlendMode::DstOver => (
            dr + mul255(sr, inv_da),
            dg + mul255(sg, inv_da),
            db + mul255(sb, inv_da),
            da + mul255(sa, inv_da),
        ),
        BlendMode::SrcIn => (mul255(sr, da), mul255(sg, da), mul255(sb, da), mul255(sa, da)),
        BlendMode::DstIn => (mul255(dr, sa), mul255(dg, sa), mul255(db, sa), mul255(da, sa)),
        BlendMode::SrcOut => (mul255(sr, inv_da), mul255(sg, inv_da), mul255(sb, inv_da), mul255(sa, inv_da)),
        BlendMode::DstOut => (mul255(dr, inv_sa), mul255(dg, inv_sa), mul255(db, inv_sa), mul255(da, inv_sa)),
        BlendMode::SrcATop => (
            mul255(sr, da) + mul255(dr, inv_sa),
            mul255(sg, da) + mul255(dg, inv_sa),
            mul255(sb, da) + mul255(db, inv_sa),
            da,
        ),
        BlendMode::DstATop => (
            mul255(dr, sa) + mul255(sr, inv_da),
            mul255(dg, sa) + mul255(sg, inv_da),
            mul255(db, sa) + mul255(sb, inv_da),
            sa,
        ),
        BlendMode::Xor => (
            mul255(sr, inv_da) + mul255(dr, inv_sa),
            mul255(sg, inv_da) + mul255(dg, inv_sa),
            mul255(sb, inv_da) + mul255(db, inv_sa),
            mul255(sa, inv_da) + mul255(da, inv_sa),
        ),
        BlendMode::Plus => ((sr + dr).min(255), (sg + dg).min(255), (sb + db).min(255), (sa + da).min(255)),
        BlendMode::Modulate => (mul255(sr, dr), mul255(sg, dg), mul255(sb, db), mul255(sa, da)),
        BlendMode::Screen => (
            sr + dr - mul255(sr, dr),
            sg + dg - mul255(sg, dg),
            sb + db - mul255(sb, db),
            sa + da - mul255(sa, da),
        ),
        BlendMode::Multiply => (
            mul255(sr, dr) + mul255(sr, inv_da) + mul255(dr, inv_sa),
            mul255(sg, dg) + mul255(sg, inv_da) + mul255(dg, inv_sa),
            mul255(sb, db) + mul255(sb, inv_da) + mul255(db, inv_sa),
            sa + mul255(da, inv_sa),
        ),
    };
    PremulPixel {
        r: or.min(255) as u8,
        g: og.min(255) as u8,
        b: ob.min(255) as u8,
        a: oa.min(255) as u8,
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Matrix3x3 {
    pub m: [f32; 9],
}

impl Default for Matrix3x3 {
    fn default() -> Self {
        Self::identity()
    }
}

impl Matrix3x3 {
    pub const fn identity() -> Self {
        Self { m: [1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0] }
    }

    pub fn concat(&self, rhs: &Self) -> Self {
        let a = &self.m;
        let b = &rhs.m;
        Self {
            m: [
                a[0] * b[0] + a[1] * b[3] + a[2] * b[6],
                a[0] * b[1] + a[1] * b[4] + a[2] * b[7],
                a[0] * b[2] + a[1] * b[5] + a[2] * b[8],
                a[3] * b[0] + a[4] * b[3] + a[5] * b[6],
                a[3] * b[1] + a[4] * b[4] + a[5] * b[7],
                a[3] * b[2] + a[4] * b[5] + a[5] * b[8],
                a[6] * b[0] + a[7] * b[3] + a[8] * b[6],
                a[6] * b[1] + a[7] * b[4] + a[8] * b[7],
                a[6] * b[2] + a[7] * b[5] + a[8] * b[8],
            ],
        }
    }

    pub fn translate(dx: f32, dy: f32) -> Self {
        Self { m: [1.0, 0.0, dx, 0.0, 1.0, dy, 0.0, 0.0, 1.0] }
    }

    pub fn scale(sx: f32, sy: f32) -> Self {
        Self { m: [sx, 0.0, 0.0, 0.0, sy, 0.0, 0.0, 0.0, 1.0] }
    }

    pub fn rotate_deg(deg: f32) -> Self {
        let (s, c) = libm_sin_cos(deg * (core::f32::consts::PI / 180.0));
        Self { m: [c, -s, 0.0, s, c, 0.0, 0.0, 0.0, 1.0] }
    }

    pub fn map_point(&self, x: f32, y: f32) -> (f32, f32) {
        let w = self.m[6] * x + self.m[7] * y + self.m[8];
        let nx = self.m[0] * x + self.m[1] * y + self.m[2];
        let ny = self.m[3] * x + self.m[4] * y + self.m[5];
        if libm_abs(w - 1.0) < 1e-6 {
            (nx, ny)
        } else if libm_abs(w) > 1e-9 {
            (nx / w, ny / w)
        } else {
            (nx, ny)
        }
    }

    pub fn invert(&self) -> Option<Self> {
        let m = &self.m;
        let c00 = m[4] * m[8] - m[5] * m[7];
        let c01 = -(m[3] * m[8] - m[5] * m[6]);
        let c02 = m[3] * m[7] - m[4] * m[6];
        let det = m[0] * c00 + m[1] * c01 + m[2] * c02;
        if libm_abs(det) < 1e-10 {
            return None;
        }
        let inv = 1.0 / det;
        Some(Self {
            m: [
                c00 * inv,
                -(m[1] * m[8] - m[2] * m[7]) * inv,
                (m[1] * m[5] - m[2] * m[4]) * inv,
                c01 * inv,
                (m[0] * m[8] - m[2] * m[6]) * inv,
                -(m[0] * m[5] - m[2] * m[3]) * inv,
                c02 * inv,
                -(m[0] * m[7] - m[1] * m[6]) * inv,
                (m[0] * m[4] - m[1] * m[3]) * inv,
            ],
        })
    }
}

#[derive(Clone, Debug)]
pub enum Shader {
    Solid(PremulPixel),
    LinearGradient {
        x0: f32,
        y0: f32,
        x1: f32,
        y1: f32,
        stops: Vec<(f32, PremulPixel)>,
        tile: TileMode,
        inv_local: Matrix3x3,
    },
    RadialGradient {
        cx: f32,
        cy: f32,
        radius: f32,
        stops: Vec<(f32, PremulPixel)>,
        tile: TileMode,
        inv_local: Matrix3x3,
    },
    SweepGradient {
        cx: f32,
        cy: f32,
        start_deg: f32,
        end_deg: f32,
        stops: Vec<(f32, PremulPixel)>,
        tile: TileMode,
        inv_local: Matrix3x3,
    },
    ImagePattern {
        image: RasterImage,
        tile_x: TileMode,
        tile_y: TileMode,
        bilinear: bool,
        inv_local: Matrix3x3,
    },
}

impl Shader {
    pub fn sample(&self, x: f32, y: f32, inv_ctm: &Matrix3x3, paint_alpha: u8) -> PremulPixel {
        let base = match self {
            Self::Solid(c) => *c,
            Self::LinearGradient { x0, y0, x1, y1, stops, tile, inv_local } => {
                let (cx0, cy0) = inv_ctm.map_point(x, y);
                let (lx, ly) = inv_local.map_point(cx0, cy0);
                let dx = *x1 - *x0;
                let dy = *y1 - *y0;
                let len2 = dx * dx + dy * dy;
                let raw_t = if len2 > 1e-8 { ((lx - *x0) * dx + (ly - *y0) * dy) / len2 } else { 0.0 };
                sample_stops(stops, tile.apply(raw_t))
            }
            Self::RadialGradient { cx, cy, radius, stops, tile, inv_local } => {
                let (cx0, cy0) = inv_ctm.map_point(x, y);
                let (lx, ly) = inv_local.map_point(cx0, cy0);
                let dx = lx - *cx;
                let dy = ly - *cy;
                let raw_t = if *radius > 1e-6 { libm_sqrt(dx * dx + dy * dy) / *radius } else { 0.0 };
                sample_stops(stops, tile.apply(raw_t))
            }
            Self::SweepGradient { cx, cy, start_deg, end_deg, stops, tile, inv_local } => {
                let (cx0, cy0) = inv_ctm.map_point(x, y);
                let (lx, ly) = inv_local.map_point(cx0, cy0);
                let mut deg = libm_atan2(ly - *cy, lx - *cx) * (180.0 / core::f32::consts::PI);
                if deg < 0.0 {
                    deg += 360.0;
                }
                let span = *end_deg - *start_deg;
                let raw_t = if libm_abs(span) > 1e-6 { (deg - *start_deg) / span } else { 0.0 };
                sample_stops(stops, tile.apply(raw_t))
            }
            Self::ImagePattern { image, tile_x, tile_y, bilinear, inv_local } => {
                if image.width == 0 || image.height == 0 {
                    PremulPixel::TRANSPARENT
                } else {
                    let (cx0, cy0) = inv_ctm.map_point(x, y);
                    let (lx, ly) = inv_local.map_point(cx0, cy0);
                    let u = tile_x.apply(lx / (image.width as f32)) * (image.width as f32);
                    let v = tile_y.apply(ly / (image.height as f32)) * (image.height as f32);
                    if *bilinear {
                        sample_image_bilinear(image, u, v)
                    } else {
                        sample_image_nearest(image, u, v)
                    }
                }
            }
        };
        base.scale_coverage(paint_alpha)
    }
}

fn sample_stops(stops: &[(f32, PremulPixel)], t: f32) -> PremulPixel {
    if stops.is_empty() {
        return PremulPixel::TRANSPARENT;
    }
    if t <= stops[0].0 || stops.len() == 1 {
        return stops[0].1;
    }
    let last = stops[stops.len() - 1];
    if t >= last.0 {
        return last.1;
    }
    for w in stops.windows(2) {
        let (t0, c0) = w[0];
        let (t1, c1) = w[1];
        if t >= t0 && t <= t1 {
            let span = t1 - t0;
            let f = if span > 1e-6 { ((t - t0) / span).clamp(0.0, 1.0) } else { 0.0 };
            let fi = (f * 256.0 + 0.5) as u32;
            let inv = 256 - fi;
            return PremulPixel {
                r: ((u32::from(c0.r) * inv + u32::from(c1.r) * fi + 128) >> 8) as u8,
                g: ((u32::from(c0.g) * inv + u32::from(c1.g) * fi + 128) >> 8) as u8,
                b: ((u32::from(c0.b) * inv + u32::from(c1.b) * fi + 128) >> 8) as u8,
                a: ((u32::from(c0.a) * inv + u32::from(c1.a) * fi + 128) >> 8) as u8,
            };
        }
    }
    last.1
}

#[derive(Clone, Debug)]
pub struct Paint {
    pub color: PremulPixel,
    pub alpha: u8,
    pub anti_alias: bool,
    pub is_stroke: bool,
    pub stroke_width: f32,
    pub stroke_miter: f32,
    pub cap: StrokeCap,
    pub join: StrokeJoin,
    pub blend_mode: BlendMode,
    pub shader: Option<Shader>,
    pub blur_sigma: f32,
}

impl Default for Paint {
    fn default() -> Self {
        Self {
            color: PremulPixel { r: 0, g: 0, b: 0, a: 255 },
            alpha: 255,
            anti_alias: true,
            is_stroke: false,
            stroke_width: 1.0,
            stroke_miter: 4.0,
            cap: StrokeCap::Butt,
            join: StrokeJoin::Miter,
            blend_mode: BlendMode::SrcOver,
            shader: None,
            blur_sigma: 0.0,
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub enum PathVerb {
    MoveTo(f32, f32),
    LineTo(f32, f32),
    QuadTo(f32, f32, f32, f32),
    ConicTo(f32, f32, f32, f32, f32),
    CubicTo(f32, f32, f32, f32, f32, f32),
    Close,
}

#[derive(Clone, Debug)]
pub struct VectorPath {
    pub fill_rule: FillRule,
    pub verbs: Vec<PathVerb>,
}

impl Default for VectorPath {
    fn default() -> Self {
        Self { fill_rule: FillRule::Winding, verbs: Vec::new() }
    }
}

impl VectorPath {
    pub fn move_to(&mut self, x: f32, y: f32) {
        self.verbs.push(PathVerb::MoveTo(x, y));
    }

    pub fn line_to(&mut self, x: f32, y: f32) {
        if self.verbs.is_empty() {
            self.verbs.push(PathVerb::MoveTo(0.0, 0.0));
        }
        self.verbs.push(PathVerb::LineTo(x, y));
    }

    pub fn quad_to(&mut self, cx: f32, cy: f32, x: f32, y: f32) {
        if self.verbs.is_empty() {
            self.verbs.push(PathVerb::MoveTo(0.0, 0.0));
        }
        self.verbs.push(PathVerb::QuadTo(cx, cy, x, y));
    }

    pub fn conic_to(&mut self, cx: f32, cy: f32, x: f32, y: f32, w: f32) {
        if self.verbs.is_empty() {
            self.verbs.push(PathVerb::MoveTo(0.0, 0.0));
        }
        self.verbs.push(PathVerb::ConicTo(cx, cy, x, y, w));
    }

    pub fn cubic_to(&mut self, c1x: f32, c1y: f32, c2x: f32, c2y: f32, x: f32, y: f32) {
        if self.verbs.is_empty() {
            self.verbs.push(PathVerb::MoveTo(0.0, 0.0));
        }
        self.verbs.push(PathVerb::CubicTo(c1x, c1y, c2x, c2y, x, y));
    }

    pub fn close(&mut self) {
        self.verbs.push(PathVerb::Close);
    }

    pub fn add_rect(&mut self, l: f32, t: f32, r: f32, b: f32) {
        self.move_to(l, t);
        self.line_to(r, t);
        self.line_to(r, b);
        self.line_to(l, b);
        self.close();
    }

    pub fn add_oval(&mut self, l: f32, t: f32, r: f32, b: f32) {
        let cx = 0.5 * (l + r);
        let cy = 0.5 * (t + b);
        let rx = 0.5 * libm_abs(r - l);
        let ry = 0.5 * libm_abs(b - t);
        const K: f32 = 0.552_284_8;
        self.move_to(cx + rx, cy);
        self.cubic_to(cx + rx, cy + K * ry, cx + K * rx, cy + ry, cx, cy + ry);
        self.cubic_to(cx - K * rx, cy + ry, cx - rx, cy + K * ry, cx - rx, cy);
        self.cubic_to(cx - rx, cy - K * ry, cx - K * rx, cy - ry, cx, cy - ry);
        self.cubic_to(cx + K * rx, cy - ry, cx + rx, cy - K * ry, cx + rx, cy);
        self.close();
    }

    pub fn add_rrect(&mut self, l: f32, t: f32, r: f32, b: f32, rx_in: f32, ry_in: f32) {
        self.add_rrect_radii(
            l,
            t,
            r,
            b,
            &[rx_in, ry_in, rx_in, ry_in, rx_in, ry_in, rx_in, ry_in],
        );
    }

    pub fn add_rrect_radii(&mut self, l: f32, t: f32, r: f32, b: f32, radii: &[f32; 8]) {
        let w = libm_abs(r - l);
        let h = libm_abs(b - t);
        if w <= 1e-5 || h <= 1e-5 {
            return;
        }
        let x0 = l.min(r);
        let y0 = t.min(b);
        let x1 = l.max(r);
        let y1 = t.max(b);
        let (mut tlx, mut tly) = (radii[0].max(0.0), radii[1].max(0.0));
        let (mut trx, mut try_) = (radii[2].max(0.0), radii[3].max(0.0));
        let (mut brx, mut bry) = (radii[4].max(0.0), radii[5].max(0.0));
        let (mut blx, mut bly) = (radii[6].max(0.0), radii[7].max(0.0));

        if tlx <= 1e-4 && trx <= 1e-4 && brx <= 1e-4 && blx <= 1e-4 {
            self.add_rect(x0, y0, x1, y1);
            return;
        }
        let mut scale = 1.0f32;
        if tlx + trx > w {
            scale = scale.min(w / (tlx + trx));
        }
        if blx + brx > w {
            scale = scale.min(w / (blx + brx));
        }
        if tly + bly > h {
            scale = scale.min(h / (tly + bly));
        }
        if try_ + bry > h {
            scale = scale.min(h / (try_ + bry));
        }
        tlx *= scale; tly *= scale;
        trx *= scale; try_ *= scale;
        brx *= scale; bry *= scale;
        blx *= scale; bly *= scale;

        const K: f32 = 0.552_284_8;
        self.move_to(x0 + tlx, y0);
        self.line_to(x1 - trx, y0);
        if trx > 1e-4 && try_ > 1e-4 {
            self.cubic_to(x1 - trx + K * trx, y0, x1, y0 + try_ - K * try_, x1, y0 + try_);
        } else {
            self.line_to(x1, y0);
        }
        self.line_to(x1, y1 - bry);
        if brx > 1e-4 && bry > 1e-4 {
            self.cubic_to(x1, y1 - bry + K * bry, x1 - brx + K * brx, y1, x1 - brx, y1);
        } else {
            self.line_to(x1, y1);
        }
        self.line_to(x0 + blx, y1);
        if blx > 1e-4 && bly > 1e-4 {
            self.cubic_to(x0 + blx - K * blx, y1, x0, y1 - bly + K * bly, x0, y1 - bly);
        } else {
            self.line_to(x0, y1);
        }
        self.line_to(x0, y0 + tly);
        if tlx > 1e-4 && tly > 1e-4 {
            self.cubic_to(x0, y0 + tly - K * tly, x0 + tlx - K * tlx, y0, x0 + tlx, y0);
        } else {
            self.line_to(x0, y0);
        }
        self.close();
    }

    pub fn flatten(&self, ctm: &Matrix3x3, close_subpaths: bool) -> Vec<(Vec<(f32, f32)>, bool)> {
        let mut contours: Vec<(Vec<(f32, f32)>, bool)> = Vec::new();
        let mut cur: Vec<(f32, f32)> = Vec::new();
        let mut last = (0.0f32, 0.0f32);
        let mut start = (0.0f32, 0.0f32);

        for &verb in &self.verbs {
            match verb {
                PathVerb::MoveTo(x, y) => {
                    if cur.len() >= 2 {
                        contours.push((cur, close_subpaths));
                    }
                    cur = Vec::new();
                    let p = ctm.map_point(x, y);
                    cur.push(p);
                    last = p;
                    start = p;
                }
                PathVerb::LineTo(x, y) => {
                    let p = ctm.map_point(x, y);
                    if cur.is_empty() {
                        cur.push(last);
                    }
                    cur.push(p);
                    last = p;
                }
                PathVerb::QuadTo(cx, cy, x, y) => {
                    let p0 = last;
                    let p1 = ctm.map_point(cx, cy);
                    let p2 = ctm.map_point(x, y);
                    if cur.is_empty() {
                        cur.push(p0);
                    }
                    flatten_quad(p0, p1, p2, 0, &mut cur);
                    last = p2;
                }
                PathVerb::ConicTo(cx, cy, x, y, w) => {
                    let p0 = last;
                    let p1 = ctm.map_point(cx, cy);
                    let p2 = ctm.map_point(x, y);
                    if cur.is_empty() {
                        cur.push(p0);
                    }
                    for step in 1..=16 {
                        let t = (step as f32) / 16.0;
                        let u = 1.0 - t;
                        let denom = u * u + 2.0 * w * u * t + t * t;
                        if libm_abs(denom) > 1e-8 {
                            let px = (u * u * p0.0 + 2.0 * w * u * t * p1.0 + t * t * p2.0) / denom;
                            let py = (u * u * p0.1 + 2.0 * w * u * t * p1.1 + t * t * p2.1) / denom;
                            cur.push((px, py));
                        }
                    }
                    last = p2;
                }
                PathVerb::CubicTo(c1x, c1y, c2x, c2y, x, y) => {
                    let p0 = last;
                    let p1 = ctm.map_point(c1x, c1y);
                    let p2 = ctm.map_point(c2x, c2y);
                    let p3 = ctm.map_point(x, y);
                    if cur.is_empty() {
                        cur.push(p0);
                    }
                    flatten_cubic(p0, p1, p2, p3, 0, &mut cur);
                    last = p3;
                }
                PathVerb::Close => {
                    if cur.len() >= 2 {
                        if libm_abs(last.0 - start.0) > 1e-4 || libm_abs(last.1 - start.1) > 1e-4 {
                            cur.push(start);
                        }
                        contours.push((cur, true));
                        cur = Vec::new();
                    }
                    last = start;
                }
            }
        }
        if cur.len() >= 2 {
            if close_subpaths && (libm_abs(last.0 - start.0) > 1e-4 || libm_abs(last.1 - start.1) > 1e-4) {
                cur.push(start);
            }
            contours.push((cur, close_subpaths));
        }
        contours
    }
}

fn flatten_quad(p0: (f32, f32), p1: (f32, f32), p2: (f32, f32), depth: u8, out: &mut Vec<(f32, f32)>) {
    let mx = 0.25 * (p0.0 + 2.0 * p1.0 + p2.0);
    let my = 0.25 * (p0.1 + 2.0 * p1.1 + p2.1);
    let lx = 0.5 * (p0.0 + p2.0);
    let ly = 0.5 * (p0.1 + p2.1);
    let err2 = (mx - lx) * (mx - lx) + (my - ly) * (my - ly);
    if err2 <= 0.06 || depth >= 8 {
        out.push(p2);
        return;
    }
    let q0 = (0.5 * (p0.0 + p1.0), 0.5 * (p0.1 + p1.1));
    let q1 = (0.5 * (p1.0 + p2.0), 0.5 * (p1.1 + p2.1));
    let mid = (0.5 * (q0.0 + q1.0), 0.5 * (q0.1 + q1.1));
    flatten_quad(p0, q0, mid, depth + 1, out);
    flatten_quad(mid, q1, p2, depth + 1, out);
}

fn flatten_cubic(
    p0: (f32, f32),
    p1: (f32, f32),
    p2: (f32, f32),
    p3: (f32, f32),
    depth: u8,
    out: &mut Vec<(f32, f32)>,
) {
    let dx1 = p1.0 - (2.0 * p0.0 + p3.0) / 3.0;
    let dy1 = p1.1 - (2.0 * p0.1 + p3.1) / 3.0;
    let dx2 = p2.0 - (p0.0 + 2.0 * p3.0) / 3.0;
    let dy2 = p2.1 - (p0.1 + 2.0 * p3.1) / 3.0;
    let err2 = (dx1 * dx1 + dy1 * dy1).max(dx2 * dx2 + dy2 * dy2);
    if err2 <= 0.06 || depth >= 8 {
        out.push(p3);
        return;
    }
    let p01 = (0.5 * (p0.0 + p1.0), 0.5 * (p0.1 + p1.1));
    let p12 = (0.5 * (p1.0 + p2.0), 0.5 * (p1.1 + p2.1));
    let p23 = (0.5 * (p2.0 + p3.0), 0.5 * (p2.1 + p3.1));
    let p012 = (0.5 * (p01.0 + p12.0), 0.5 * (p01.1 + p12.1));
    let p123 = (0.5 * (p12.0 + p23.0), 0.5 * (p12.1 + p23.1));
    let mid = (0.5 * (p012.0 + p123.0), 0.5 * (p012.1 + p123.1));
    flatten_cubic(p0, p01, p012, mid, depth + 1, out);
    flatten_cubic(mid, p123, p23, p3, depth + 1, out);
}

#[derive(Clone)]
struct SaveEntry {
    ctm: Matrix3x3,
    scissor: (i32, i32, i32, i32), // (x0, y0, x1, y1)
    clip_mask: Option<Vec<u8>>,
    layer: Option<LayerEntry>,
}

#[derive(Clone)]
struct LayerEntry {
    saved_pixels: Vec<PremulPixel>,
    alpha: u8,
    blend_mode: BlendMode,
    blur_sigma: f32,
}

#[derive(Clone, Debug)]
pub struct RasterImage {
    pub width: usize,
    pub height: usize,
    pub pixels: Vec<PremulPixel>,
}

pub struct RasterSurface {
    pub width: usize,
    pub height: usize,
    pub color_type: ColorType,
    pub alpha_type: AlphaType,
    pub pixels: Vec<PremulPixel>,
    ctm: Matrix3x3,
    scissor: (i32, i32, i32, i32),
    clip_mask: Option<Vec<u8>>,
    stack: Vec<SaveEntry>,
}

impl RasterSurface {
    pub fn new(width: usize, height: usize, color_type: ColorType, alpha_type: AlphaType) -> Option<Self> {
        if width == 0 || height == 0 || width > 16384 || height > 16384 {
            return None;
        }
        let count = width.checked_mul(height)?;
        Some(Self {
            width,
            height,
            color_type,
            alpha_type,
            pixels: vec![PremulPixel::TRANSPARENT; count],
            ctm: Matrix3x3::identity(),
            scissor: (0, 0, width as i32, height as i32),
            clip_mask: None,
            stack: Vec::new(),
        })
    }

    pub fn ctm(&self) -> Matrix3x3 {
        self.ctm
    }

    pub fn set_matrix(&mut self, m: Matrix3x3) {
        self.ctm = m;
    }

    pub fn concat(&mut self, m: &Matrix3x3) {
        self.ctm = self.ctm.concat(m);
    }

    pub fn save(&mut self) -> usize {
        let depth = self.stack.len();
        self.stack.push(SaveEntry {
            ctm: self.ctm,
            scissor: self.scissor,
            clip_mask: self.clip_mask.clone(),
            layer: None,
        });
        depth
    }

    pub fn save_layer(&mut self, paint: Option<&Paint>) -> usize {
        let depth = self.stack.len();
        let (alpha, blend_mode, blur_sigma) = match paint {
            Some(p) => (p.alpha, p.blend_mode, p.blur_sigma),
            None => (255, BlendMode::SrcOver, 0.0),
        };
        let saved_pixels = core::mem::replace(
            &mut self.pixels,
            vec![PremulPixel::TRANSPARENT; self.width * self.height],
        );
        self.stack.push(SaveEntry {
            ctm: self.ctm,
            scissor: self.scissor,
            clip_mask: self.clip_mask.clone(),
            layer: Some(LayerEntry { saved_pixels, alpha, blend_mode, blur_sigma }),
        });
        depth
    }

    pub fn restore(&mut self) {
        let Some(entry) = self.stack.pop() else {
            return;
        };
        if let Some(layer) = entry.layer {
            let mut layer_px = core::mem::replace(&mut self.pixels, layer.saved_pixels);
            if layer.blur_sigma > 0.25 {
                layer_px = box_blur_3pass(&layer_px, self.width, self.height, layer.blur_sigma);
            }
            let (x0, y0, x1, y1) = self.scissor;
            for y in (y0.max(0) as usize)..(y1.min(self.height as i32).max(0) as usize) {
                for x in (x0.max(0) as usize)..(x1.min(self.width as i32).max(0) as usize) {
                    let idx = y * self.width + x;
                    let mut cov = layer.alpha;
                    if let Some(mask) = &self.clip_mask {
                        cov = ((u32::from(cov) * u32::from(mask[idx]) + 127) / 255) as u8;
                    }
                    let src = layer_px[idx].scale_coverage(cov);
                    self.pixels[idx] = blend_pixel(src, self.pixels[idx], layer.blend_mode);
                }
            }
        }
        self.ctm = entry.ctm;
        self.scissor = entry.scissor;
        self.clip_mask = entry.clip_mask;
    }

    pub fn restore_to_count(&mut self, count: usize) {
        while self.stack.len() > count {
            self.restore();
        }
    }

    pub fn save_count(&self) -> usize {
        self.stack.len() + 1
    }

    pub fn clear(&mut self, argb: u32) {
        let px = PremulPixel::from_argb(argb);
        self.pixels.fill(px);
    }

    pub fn clip_rect(&mut self, l: f32, t: f32, r: f32, b: f32, anti_alias: bool) {
        self.clip_rect_op(l, t, r, b, false, anti_alias);
    }

    pub fn clip_rect_op(&mut self, l: f32, t: f32, r: f32, b: f32, difference: bool, anti_alias: bool) {
        let is_axis_aligned = libm_abs(self.ctm.m[1]) < 1e-5
            && libm_abs(self.ctm.m[3]) < 1e-5
            && libm_abs(self.ctm.m[6]) < 1e-6
            && libm_abs(self.ctm.m[7]) < 1e-6;
        if !difference && is_axis_aligned && !anti_alias {
            let (p0x, p0y) = self.ctm.map_point(l, t);
            let (p1x, p1y) = self.ctm.map_point(r, b);
            let nl = (p0x.min(p1x) + 0.5) as i32;
            let nt = (p0y.min(p1y) + 0.5) as i32;
            let nr = (p0x.max(p1x) + 0.5) as i32;
            let nb = (p0y.max(p1y) + 0.5) as i32;
            self.scissor.0 = self.scissor.0.max(nl).clamp(0, self.width as i32);
            self.scissor.1 = self.scissor.1.max(nt).clamp(0, self.height as i32);
            self.scissor.2 = self.scissor.2.min(nr).clamp(self.scissor.0, self.width as i32);
            self.scissor.3 = self.scissor.3.min(nb).clamp(self.scissor.1, self.height as i32);
        } else {
            let mut p = VectorPath::default();
            p.add_rect(l, t, r, b);
            self.clip_path_op(&p, difference, anti_alias);
        }
    }

    pub fn clip_path(&mut self, path: &VectorPath, anti_alias: bool) {
        self.clip_path_op(path, false, anti_alias);
    }

    pub fn clip_path_op(&mut self, path: &VectorPath, difference: bool, anti_alias: bool) {
        let mut mask = self.rasterize_coverage(path, anti_alias);
        if difference {
            for v in &mut mask {
                *v = 255 - *v;
            }
        }
        match &mut self.clip_mask {
            Some(existing) => {
                for (dst, &m) in existing.iter_mut().zip(mask.iter()) {
                    *dst = ((u32::from(*dst) * u32::from(m) + 127) / 255) as u8;
                }
            }
            None => self.clip_mask = Some(mask),
        }
    }

    pub fn scissor_bounds(&self) -> (i32, i32, i32, i32) {
        self.scissor
    }

    pub fn draw_paint(&mut self, paint: &Paint) {
        let inv_ctm = self.ctm.invert().unwrap_or_default();
        let (x0, y0, x1, y1) = self.scissor;
        for y in (y0.max(0) as usize)..(y1.min(self.height as i32).max(0) as usize) {
            for x in (x0.max(0) as usize)..(x1.min(self.width as i32).max(0) as usize) {
                let idx = y * self.width + x;
                let clip_cov = self.clip_mask.as_ref().map_or(255, |m| m[idx]);
                if clip_cov == 0 {
                    continue;
                }
                let src = match &paint.shader {
                    Some(sh) => sh.sample(x as f32 + 0.5, y as f32 + 0.5, &inv_ctm, paint.alpha),
                    None => paint.color.scale_coverage(paint.alpha),
                }
                .scale_coverage(clip_cov);
                self.pixels[idx] = blend_pixel(src, self.pixels[idx], paint.blend_mode);
            }
        }
    }

    pub fn draw_rect(&mut self, l: f32, t: f32, r: f32, b: f32, paint: &Paint) {
        let mut p = VectorPath::default();
        p.add_rect(l, t, r, b);
        self.draw_path(&p, paint);
    }

    pub fn draw_rrect(&mut self, l: f32, t: f32, r: f32, b: f32, rx: f32, ry: f32, paint: &Paint) {
        let mut p = VectorPath::default();
        p.add_rrect(l, t, r, b, rx, ry);
        self.draw_path(&p, paint);
    }

    pub fn draw_rrect_radii(&mut self, l: f32, t: f32, r: f32, b: f32, radii: &[f32; 8], paint: &Paint) {
        let mut p = VectorPath::default();
        p.add_rrect_radii(l, t, r, b, radii);
        self.draw_path(&p, paint);
    }

    pub fn draw_oval(&mut self, l: f32, t: f32, r: f32, b: f32, paint: &Paint) {
        let mut p = VectorPath::default();
        p.add_oval(l, t, r, b);
        self.draw_path(&p, paint);
    }

    pub fn draw_line(&mut self, x0: f32, y0: f32, x1: f32, y1: f32, paint: &Paint) {
        let mut stroke_paint = paint.clone();
        stroke_paint.is_stroke = true;
        if stroke_paint.stroke_width <= 0.0 {
            stroke_paint.stroke_width = 1.0;
        }
        let mut p = VectorPath::default();
        p.move_to(x0, y0);
        p.line_to(x1, y1);
        self.draw_path(&p, &stroke_paint);
    }

    pub fn draw_path(&mut self, path: &VectorPath, paint: &Paint) {
        if paint.blur_sigma > 0.25 {
            let mut sub = paint.clone();
            let sigma = sub.blur_sigma;
            sub.blur_sigma = 0.0;
            let mut layer = paint.clone();
            layer.alpha = 255;
            layer.blur_sigma = sigma;
            self.save_layer(Some(&layer));
            self.draw_path(path, &sub);
            self.restore();
            return;
        }
        let effective_path = if paint.is_stroke {
            stroke_to_fill_path(path, paint)
        } else {
            path.clone()
        };
        let cov_buf = self.rasterize_coverage(&effective_path, paint.anti_alias);
        let inv_ctm = self.ctm.invert().unwrap_or_default();
        let (x0, y0, x1, y1) = self.scissor;
        for y in (y0.max(0) as usize)..(y1.min(self.height as i32).max(0) as usize) {
            for x in (x0.max(0) as usize)..(x1.min(self.width as i32).max(0) as usize) {
                let idx = y * self.width + x;
                let mut cov = cov_buf[idx];
                if cov == 0 && !matches!(paint.blend_mode, BlendMode::Clear | BlendMode::Src) {
                    continue;
                }
                if let Some(mask) = &self.clip_mask {
                    cov = ((u32::from(cov) * u32::from(mask[idx]) + 127) / 255) as u8;
                }
                if cov == 0 {
                    continue;
                }
                let base = match &paint.shader {
                    Some(sh) => sh.sample(x as f32 + 0.5, y as f32 + 0.5, &inv_ctm, paint.alpha),
                    None => paint.color,
                };
                if matches!(paint.blend_mode, BlendMode::Clear | BlendMode::Src) && cov < 255 {
                    let cleared = blend_pixel(base, self.pixels[idx], paint.blend_mode);
                    let inv_c = 255 - u32::from(cov);
                    let c = u32::from(cov);
                    self.pixels[idx] = PremulPixel {
                        r: ((u32::from(self.pixels[idx].r) * inv_c + u32::from(cleared.r) * c + 127) / 255) as u8,
                        g: ((u32::from(self.pixels[idx].g) * inv_c + u32::from(cleared.g) * c + 127) / 255) as u8,
                        b: ((u32::from(self.pixels[idx].b) * inv_c + u32::from(cleared.b) * c + 127) / 255) as u8,
                        a: ((u32::from(self.pixels[idx].a) * inv_c + u32::from(cleared.a) * c + 127) / 255) as u8,
                    };
                } else {
                    let src = base.scale_coverage(cov);
                    self.pixels[idx] = blend_pixel(src, self.pixels[idx], paint.blend_mode);
                }
            }
        }
    }

    pub fn draw_image_rect(
        &mut self,
        img: &RasterImage,
        sx0: f32,
        sy0: f32,
        sx1: f32,
        sy1: f32,
        dx0: f32,
        dy0: f32,
        dx1: f32,
        dy1: f32,
        bilinear: bool,
        paint: Option<&Paint>,
    ) {
        if img.width == 0 || img.height == 0 || (dx1 - dx0).abs() < 1e-5 || (dy1 - dy0).abs() < 1e-5 {
            return;
        }
        let Some(inv_ctm) = self.ctm.invert() else {
            return;
        };
        let (alpha, blend_mode) = match paint {
            Some(p) => (p.alpha, p.blend_mode),
            None => (255, BlendMode::SrcOver),
        };

        let corners = [
            self.ctm.map_point(dx0, dy0),
            self.ctm.map_point(dx1, dy0),
            self.ctm.map_point(dx1, dy1),
            self.ctm.map_point(dx0, dy1),
        ];
        let mut min_x = corners[0].0;
        let mut max_x = corners[0].0;
        let mut min_y = corners[0].1;
        let mut max_y = corners[0].1;
        for &(cx, cy) in &corners[1..] {
            if cx < min_x { min_x = cx; }
            if cx > max_x { max_x = cx; }
            if cy < min_y { min_y = cy; }
            if cy > max_y { max_y = cy; }
        }

        let x_start = (libm_floor(min_x) as i32).max(self.scissor.0).max(0) as usize;
        let x_end = (libm_ceil(max_x) as i32).min(self.scissor.2).min(self.width as i32).max(0) as usize;
        let y_start = (libm_floor(min_y) as i32).max(self.scissor.1).max(0) as usize;
        let y_end = (libm_ceil(max_y) as i32).min(self.scissor.3).min(self.height as i32).max(0) as usize;

        let dmin_x = dx0.min(dx1);
        let dmax_x = dx0.max(dx1);
        let dmin_y = dy0.min(dy1);
        let dmax_y = dy0.max(dy1);

        for py in y_start..y_end {
            for px in x_start..x_end {
                let idx = py * self.width + px;
                let clip_cov = self.clip_mask.as_ref().map_or(255, |m| m[idx]);
                if clip_cov == 0 {
                    continue;
                }
                let (lx, ly) = inv_ctm.map_point(px as f32 + 0.5, py as f32 + 0.5);
                if lx < dmin_x || lx > dmax_x || ly < dmin_y || ly > dmax_y {
                    continue;
                }
                let u = (lx - dx0) / (dx1 - dx0);
                let v = (ly - dy0) / (dy1 - dy0);
                let sx = sx0 + u * (sx1 - sx0);
                let sy = sy0 + v * (sy1 - sy0);
                let tex = if bilinear {
                    sample_image_bilinear(img, sx, sy)
                } else {
                    sample_image_nearest(img, sx, sy)
                };
                let eff_cov = ((u32::from(alpha) * u32::from(clip_cov) + 127) / 255) as u8;
                let src = tex.scale_coverage(eff_cov);
                self.pixels[idx] = blend_pixel(src, self.pixels[idx], blend_mode);
            }
        }
    }

    pub fn draw_alpha_mask(&mut self, mask: &[u8], mw: usize, mh: usize, dx: f32, dy: f32, paint: &Paint) {
        if mw == 0 || mh == 0 || mask.len() < mw * mh {
            return;
        }
        let (ox, oy) = self.ctm.map_point(dx, dy);
        let ix0 = libm_floor(ox + 0.5) as i32;
        let iy0 = libm_floor(oy + 0.5) as i32;
        let inv_ctm = self.ctm.invert().unwrap_or_default();
        for my in 0..mh {
            let py = iy0 + my as i32;
            if py < self.scissor.1 || py >= self.scissor.3 || py < 0 || py >= self.height as i32 {
                continue;
            }
            for mx in 0..mw {
                let px = ix0 + mx as i32;
                if px < self.scissor.0 || px >= self.scissor.2 || px < 0 || px >= self.width as i32 {
                    continue;
                }
                let mcov = mask[my * mw + mx];
                if mcov == 0 {
                    continue;
                }
                let idx = (py as usize) * self.width + (px as usize);
                let clip_cov = self.clip_mask.as_ref().map_or(255, |m| m[idx]);
                let cov = ((u32::from(mcov) * u32::from(clip_cov) + 127) / 255) as u8;
                if cov == 0 {
                    continue;
                }
                let base = match &paint.shader {
                    Some(sh) => sh.sample(px as f32 + 0.5, py as f32 + 0.5, &inv_ctm, paint.alpha),
                    None => paint.color.scale_coverage(paint.alpha),
                };
                let src = base.scale_coverage(cov);
                self.pixels[idx] = blend_pixel(src, self.pixels[idx], paint.blend_mode);
            }
        }
    }

    pub fn read_pixels_from_bytes(
        &mut self,
        src: &[u8],
        src_row_bytes: usize,
        src_ct: ColorType,
        src_at: AlphaType,
        dst_x: i32,
        dst_y: i32,
        w: usize,
        h: usize,
    ) -> bool {
        if w == 0 || h == 0 {
            return false;
        }
        let bpp = if matches!(src_ct, ColorType::Alpha8) { 1 } else { 4 };
        if src_row_bytes < w * bpp || src.len() < (h - 1) * src_row_bytes + w * bpp {
            return false;
        }
        for sy in 0..h {
            let dy = dst_y + sy as i32;
            if dy < 0 || dy >= self.height as i32 {
                continue;
            }
            let row = &src[sy * src_row_bytes..sy * src_row_bytes + w * bpp];
            for sx in 0..w {
                let dx = dst_x + sx as i32;
                if dx < 0 || dx >= self.width as i32 {
                    continue;
                }
                let px = match src_ct {
                    ColorType::Alpha8 => PremulPixel { r: 0, g: 0, b: 0, a: row[sx] },
                    ColorType::RGBA8888 => {
                        let (r, g, b, a) = (row[sx * 4], row[sx * 4 + 1], row[sx * 4 + 2], row[sx * 4 + 3]);
                        match src_at {
                            AlphaType::Unpremul => PremulPixel::from_argb(
                                (u32::from(a) << 24) | (u32::from(r) << 16) | (u32::from(g) << 8) | u32::from(b),
                            ),
                            AlphaType::Opaque => PremulPixel { r, g, b, a: 255 },
                            _ => PremulPixel { r, g, b, a },
                        }
                    }
                    ColorType::BGRA8888 | ColorType::Unknown => {
                        let (b, g, r, a) = (row[sx * 4], row[sx * 4 + 1], row[sx * 4 + 2], row[sx * 4 + 3]);
                        match src_at {
                            AlphaType::Unpremul => PremulPixel::from_argb(
                                (u32::from(a) << 24) | (u32::from(r) << 16) | (u32::from(g) << 8) | u32::from(b),
                            ),
                            AlphaType::Opaque => PremulPixel { r, g, b, a: 255 },
                            _ => PremulPixel { r, g, b, a },
                        }
                    }
                };
                self.pixels[(dy as usize) * self.width + (dx as usize)] = px;
            }
        }
        true
    }

    pub fn write_rect_bytes(
        &self,
        dst: &mut [u8],
        dst_row_bytes: usize,
        dst_ct: ColorType,
        dst_at: AlphaType,
        src_x: i32,
        src_y: i32,
        w: usize,
        h: usize,
    ) -> bool {
        if w == 0 || h == 0 {
            return false;
        }
        let bpp = if matches!(dst_ct, ColorType::Alpha8) { 1 } else { 4 };
        let min_row = w * bpp;
        if dst_row_bytes < min_row || dst.len() < (h - 1) * dst_row_bytes + min_row {
            return false;
        }
        for y in 0..h {
            let row = &mut dst[y * dst_row_bytes..y * dst_row_bytes + min_row];
            let sy = src_y + y as i32;
            for x in 0..w {
                let sx = src_x + x as i32;
                let p = if sx >= 0 && sx < self.width as i32 && sy >= 0 && sy < self.height as i32 {
                    self.pixels[(sy as usize) * self.width + (sx as usize)]
                } else {
                    PremulPixel::TRANSPARENT
                };
                match dst_ct {
                    ColorType::Alpha8 => row[x] = p.a,
                    ColorType::RGBA8888 => {
                        let (r, g, b, a) = unpack_pixel(p, dst_at);
                        row[x * 4] = r;
                        row[x * 4 + 1] = g;
                        row[x * 4 + 2] = b;
                        row[x * 4 + 3] = a;
                    }
                    ColorType::BGRA8888 | ColorType::Unknown => {
                        let (r, g, b, a) = unpack_pixel(p, dst_at);
                        row[x * 4] = b;
                        row[x * 4 + 1] = g;
                        row[x * 4 + 2] = r;
                        row[x * 4 + 3] = a;
                    }
                }
            }
        }
        true
    }

    pub fn write_pixels_bytes(&self, dst: &mut [u8], dst_row_bytes: usize) -> bool {
        let bpp = match self.color_type {
            ColorType::Alpha8 => 1,
            _ => 4,
        };
        let min_row = self.width * bpp;
        if dst_row_bytes < min_row || dst.len() < (self.height - 1) * dst_row_bytes + min_row {
            return false;
        }
        for y in 0..self.height {
            let row = &mut dst[y * dst_row_bytes..y * dst_row_bytes + min_row];
            let src_row = &self.pixels[y * self.width..(y + 1) * self.width];
            match self.color_type {
                ColorType::Alpha8 => {
                    for (x, p) in src_row.iter().enumerate() {
                        row[x] = p.a;
                    }
                }
                ColorType::RGBA8888 => {
                    for (x, p) in src_row.iter().enumerate() {
                        let (r, g, b, a) = unpack_pixel(*p, self.alpha_type);
                        row[x * 4] = r;
                        row[x * 4 + 1] = g;
                        row[x * 4 + 2] = b;
                        row[x * 4 + 3] = a;
                    }
                }
                ColorType::BGRA8888 | ColorType::Unknown => {
                    for (x, p) in src_row.iter().enumerate() {
                        let (r, g, b, a) = unpack_pixel(*p, self.alpha_type);
                        row[x * 4] = b;
                        row[x * 4 + 1] = g;
                        row[x * 4 + 2] = r;
                        row[x * 4 + 3] = a;
                    }
                }
            }
        }
        true
    }

    fn rasterize_coverage(&self, path: &VectorPath, anti_alias: bool) -> Vec<u8> {
        let mut cov = vec![0u8; self.width * self.height];
        let contours = path.flatten(&self.ctm, true);
        let mut edges: Vec<(f32, f32, f32, f32, i32)> = Vec::new();
        let mut min_y = self.height as f32;
        let mut max_y = 0.0f32;

        for (pts, _) in &contours {
            for w in pts.windows(2) {
                let (x0, y0) = w[0];
                let (x1, y1) = w[1];
                if libm_abs(y1 - y0) < 1e-6 {
                    continue;
                }
                let (top_x, top_y, bot_x, bot_y, dir) = if y0 < y1 {
                    (x0, y0, x1, y1, 1)
                } else {
                    (x1, y1, x0, y0, -1)
                };
                if top_y < min_y { min_y = top_y; }
                if bot_y > max_y { max_y = bot_y; }
                edges.push((top_x, top_y, bot_x, bot_y, dir));
            }
        }
        if edges.is_empty() {
            return cov;
        }

        let y0 = (libm_floor(min_y) as i32).max(self.scissor.1).max(0) as usize;
        let y1 = (libm_ceil(max_y) as i32).min(self.scissor.3).min(self.height as i32).max(0) as usize;
        let x_left = self.scissor.0.max(0) as usize;
        let x_right = self.scissor.2.min(self.width as i32).max(0) as usize;
        if y0 >= y1 || x_left >= x_right {
            return cov;
        }

        let sub_rows: usize = if anti_alias { 4 } else { 1 };
        let sub_cols: usize = if anti_alias { 4 } else { 1 };
        let total_samples = (sub_rows * sub_cols) as u32;
        let mut xs: Vec<(f32, i32)> = Vec::new();
        let mut row_hits = vec![0u32; self.width];

        for py in y0..y1 {
            row_hits[x_left..x_right].fill(0);
            for sr in 0..sub_rows {
                let sy = py as f32 + ((sr as f32) + 0.5) / (sub_rows as f32);
                xs.clear();
                for &(tx, ty, bx, by, dir) in &edges {
                    if sy >= ty && sy < by {
                        let t = (sy - ty) / (by - ty);
                        xs.push((tx + t * (bx - tx), dir));
                    }
                }
                if xs.len() < 2 {
                    continue;
                }
                xs.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap_or(core::cmp::Ordering::Equal));

                let mut winding = 0i32;
                let mut idx = 0usize;
                while idx < xs.len() {
                    let x_enter = xs[idx].0;
                    winding += xs[idx].1;
                    idx += 1;
                    while idx < xs.len() {
                        let inside = match path.fill_rule {
                            FillRule::Winding => winding != 0,
                            FillRule::EvenOdd => (winding & 1) != 0,
                        };
                        if !inside {
                            break;
                        }
                        winding += xs[idx].1;
                        idx += 1;
                    }
                    let x_exit = if idx <= xs.len() && idx >= 1 { xs[idx - 1].0 } else { x_enter };
                    if x_exit <= x_enter {
                        continue;
                    }
                    let sc_start = (libm_floor(x_enter * (sub_cols as f32)) as i32)
                        .max((x_left * sub_cols) as i32) as usize;
                    let sc_end = (libm_ceil(x_exit * (sub_cols as f32)) as i32)
                        .min((x_right * sub_cols) as i32)
                        .max(0) as usize;
                    for sc in sc_start..sc_end {
                        let sx = ((sc as f32) + 0.5) / (sub_cols as f32);
                        if sx >= x_enter && sx < x_exit {
                            row_hits[sc / sub_cols] += 1;
                        }
                    }
                }
            }
            let row_off = py * self.width;
            for px in x_left..x_right {
                let h = row_hits[px];
                if h > 0 {
                    cov[row_off + px] = ((h * 255 + total_samples / 2) / total_samples).min(255) as u8;
                }
            }
        }
        cov
    }
}

fn unpack_pixel(p: PremulPixel, alpha_type: AlphaType) -> (u8, u8, u8, u8) {
    match alpha_type {
        AlphaType::Opaque => (p.r, p.g, p.b, 255),
        AlphaType::Unpremul if p.a > 0 && p.a < 255 => {
            let a = u32::from(p.a);
            (
                ((u32::from(p.r) * 255 + a / 2) / a).min(255) as u8,
                ((u32::from(p.g) * 255 + a / 2) / a).min(255) as u8,
                ((u32::from(p.b) * 255 + a / 2) / a).min(255) as u8,
                p.a,
            )
        }
        _ => (p.r, p.g, p.b, p.a),
    }
}

fn sample_image_nearest(img: &RasterImage, sx: f32, sy: f32) -> PremulPixel {
    let ix = (libm_floor(sx) as isize).clamp(0, img.width as isize - 1) as usize;
    let iy = (libm_floor(sy) as isize).clamp(0, img.height as isize - 1) as usize;
    img.pixels[iy * img.width + ix]
}

fn sample_image_bilinear(img: &RasterImage, sx: f32, sy: f32) -> PremulPixel {
    let fx = sx - 0.5;
    let fy = sy - 0.5;
    let x0 = libm_floor(fx) as isize;
    let y0 = libm_floor(fy) as isize;
    let tx = ((fx - (x0 as f32)).clamp(0.0, 1.0) * 256.0 + 0.5) as u32;
    let ty = ((fy - (y0 as f32)).clamp(0.0, 1.0) * 256.0 + 0.5) as u32;

    let fetch = |x: isize, y: isize| -> PremulPixel {
        let cx = x.clamp(0, img.width as isize - 1) as usize;
        let cy = y.clamp(0, img.height as isize - 1) as usize;
        img.pixels[cy * img.width + cx]
    };
    let p00 = fetch(x0, y0);
    let p10 = fetch(x0 + 1, y0);
    let p01 = fetch(x0, y0 + 1);
    let p11 = fetch(x0 + 1, y0 + 1);

    let lerp_ch = |c00: u8, c10: u8, c01: u8, c11: u8| -> u8 {
        let top = u32::from(c00) * (256 - tx) + u32::from(c10) * tx;
        let bot = u32::from(c01) * (256 - tx) + u32::from(c11) * tx;
        ((top * (256 - ty) + bot * ty + 32768) >> 16).min(255) as u8
    };
    PremulPixel {
        r: lerp_ch(p00.r, p10.r, p01.r, p11.r),
        g: lerp_ch(p00.g, p10.g, p01.g, p11.g),
        b: lerp_ch(p00.b, p10.b, p01.b, p11.b),
        a: lerp_ch(p00.a, p10.a, p01.a, p11.a),
    }
}

fn stroke_to_fill_path(path: &VectorPath, paint: &Paint) -> VectorPath {
    let id = Matrix3x3::identity();
    let contours = path.flatten(&id, false);
    let hw = (paint.stroke_width.max(0.5)) * 0.5;
    let mut out = VectorPath { fill_rule: FillRule::Winding, verbs: Vec::new() };

    for (pts, closed) in contours {
        if pts.len() < 2 {
            continue;
        }
        for w in pts.windows(2) {
            let (x0, y0) = w[0];
            let (x1, y1) = w[1];
            let dx = x1 - x0;
            let dy = y1 - y0;
            let len = libm_sqrt(dx * dx + dy * dy);
            if len < 1e-5 {
                continue;
            }
            let ux = dx / len;
            let uy = dy / len;
            let nx = -uy * hw;
            let ny = ux * hw;
            let (ext0, ext1) = if !closed && matches!(paint.cap, StrokeCap::Square) {
                (hw, hw)
            } else {
                (0.0, 0.0)
            };
            let sx0 = x0 - ux * ext0;
            let sy0 = y0 - uy * ext0;
            let sx1 = x1 + ux * ext1;
            let sy1 = y1 + uy * ext1;
            out.move_to(sx0 + nx, sy0 + ny);
            out.line_to(sx1 + nx, sy1 + ny);
            out.line_to(sx1 - nx, sy1 - ny);
            out.line_to(sx0 - nx, sy0 - ny);
            out.close();

            if matches!(paint.join, StrokeJoin::Round) || (!closed && matches!(paint.cap, StrokeCap::Round)) {
                out.add_oval(x0 - hw, y0 - hw, x0 + hw, y0 + hw);
                out.add_oval(x1 - hw, y1 - hw, x1 + hw, y1 + hw);
            }
        }
    }
    out
}

fn box_blur_3pass(src: &[PremulPixel], w: usize, h: usize, sigma: f32) -> Vec<PremulPixel> {
    let radius = ((sigma * 1.8 + 0.5) as usize).clamp(1, 32);
    let mut cur = src.to_vec();
    let mut tmp = vec![PremulPixel::TRANSPARENT; w * h];
    let kernel = (2 * radius + 1) as u32;

    for _ in 0..3 {
        // Horizontal pass
        for y in 0..h {
            let row = y * w;
            for x in 0..w {
                let (mut sr, mut sg, mut sb, mut sa) = (0u32, 0u32, 0u32, 0u32);
                for k in 0..=(2 * radius) {
                    let sx = (x as isize + k as isize - radius as isize).clamp(0, w as isize - 1) as usize;
                    let p = cur[row + sx];
                    sr += u32::from(p.r);
                    sg += u32::from(p.g);
                    sb += u32::from(p.b);
                    sa += u32::from(p.a);
                }
                tmp[row + x] = PremulPixel {
                    r: ((sr + kernel / 2) / kernel) as u8,
                    g: ((sg + kernel / 2) / kernel) as u8,
                    b: ((sb + kernel / 2) / kernel) as u8,
                    a: ((sa + kernel / 2) / kernel) as u8,
                };
            }
        }
        // Vertical pass
        for x in 0..w {
            for y in 0..h {
                let (mut sr, mut sg, mut sb, mut sa) = (0u32, 0u32, 0u32, 0u32);
                for k in 0..=(2 * radius) {
                    let sy = (y as isize + k as isize - radius as isize).clamp(0, h as isize - 1) as usize;
                    let p = tmp[sy * w + x];
                    sr += u32::from(p.r);
                    sg += u32::from(p.g);
                    sb += u32::from(p.b);
                    sa += u32::from(p.a);
                }
                cur[y * w + x] = PremulPixel {
                    r: ((sr + kernel / 2) / kernel) as u8,
                    g: ((sg + kernel / 2) / kernel) as u8,
                    b: ((sb + kernel / 2) / kernel) as u8,
                    a: ((sa + kernel / 2) / kernel) as u8,
                };
            }
        }
    }
    cur
}

/// Built-in crisp 8x12 fallback ASCII glyph rasterizer for text drawing when no external outline font is attached.
pub fn draw_fallback_ascii(surface: &mut RasterSurface, text: &[u8], x: f32, y: f32, size_px: f32, paint: &Paint) {
    let scale = (size_px / 12.0).max(0.5);
    let mut pen_x = x;
    let top_y = y - 10.0 * scale;
    for &ch in text {
        if ch > b' ' && ch <= b'~' {
            let pat = ascii_glyph_5x7(ch);
            for gy in 0..7usize {
                let row_bits = pat[gy];
                for gx in 0..5usize {
                    if (row_bits & (1 << (4 - gx))) != 0 {
                        let rx0 = pen_x + (gx as f32) * scale * 1.3;
                        let ry0 = top_y + (gy as f32) * scale * 1.4;
                        surface.draw_rect(rx0, ry0, rx0 + scale * 1.35, ry0 + scale * 1.45, paint);
                    }
                }
            }
        }
        pen_x += 7.5 * scale;
    }
}

fn ascii_glyph_5x7(ch: u8) -> [u8; 7] {
    match ch.to_ascii_uppercase() {
        b'A' => [0b01110, 0b10001, 0b10001, 0b11111, 0b10001, 0b10001, 0b10001],
        b'B' => [0b11110, 0b10001, 0b10001, 0b11110, 0b10001, 0b10001, 0b11110],
        b'C' => [0b01110, 0b10001, 0b10000, 0b10000, 0b10000, 0b10001, 0b01110],
        b'D' => [0b11100, 0b10010, 0b10001, 0b10001, 0b10001, 0b10010, 0b11100],
        b'E' => [0b11111, 0b10000, 0b10000, 0b11110, 0b10000, 0b10000, 0b11111],
        b'F' => [0b11111, 0b10000, 0b10000, 0b11110, 0b10000, 0b10000, 0b10000],
        b'G' => [0b01110, 0b10001, 0b10000, 0b10111, 0b10001, 0b10001, 0b01110],
        b'H' => [0b10001, 0b10001, 0b10001, 0b11111, 0b10001, 0b10001, 0b10001],
        b'I' => [0b01110, 0b00100, 0b00100, 0b00100, 0b00100, 0b00100, 0b01110],
        b'J' => [0b00111, 0b00010, 0b00010, 0b00010, 0b10010, 0b10010, 0b01100],
        b'K' => [0b10001, 0b10010, 0b10100, 0b11000, 0b10100, 0b10010, 0b10001],
        b'L' => [0b10000, 0b10000, 0b10000, 0b10000, 0b10000, 0b10000, 0b11111],
        b'M' => [0b10001, 0b11011, 0b10101, 0b10101, 0b10001, 0b10001, 0b10001],
        b'N' => [0b10001, 0b11001, 0b10101, 0b10011, 0b10001, 0b10001, 0b10001],
        b'O' | b'0' => [0b01110, 0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b01110],
        b'P' => [0b11110, 0b10001, 0b10001, 0b11110, 0b10000, 0b10000, 0b10000],
        b'Q' => [0b01110, 0b10001, 0b10001, 0b10001, 0b10101, 0b10010, 0b01101],
        b'R' => [0b11110, 0b10001, 0b10001, 0b11110, 0b10100, 0b10010, 0b10001],
        b'S' => [0b01111, 0b10000, 0b10000, 0b01110, 0b00001, 0b00001, 0b11110],
        b'T' => [0b11111, 0b00100, 0b00100, 0b00100, 0b00100, 0b00100, 0b00100],
        b'U' => [0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b01110],
        b'V' => [0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b01010, 0b00100],
        b'W' => [0b10001, 0b10001, 0b10001, 0b10101, 0b10101, 0b11011, 0b10001],
        b'X' => [0b10001, 0b10001, 0b01010, 0b00100, 0b01010, 0b10001, 0b10001],
        b'Y' => [0b10001, 0b10001, 0b01010, 0b00100, 0b00100, 0b00100, 0b00100],
        b'Z' => [0b11111, 0b00001, 0b00010, 0b00100, 0b01000, 0b10000, 0b11111],
        b'1' => [0b00100, 0b01100, 0b00100, 0b00100, 0b00100, 0b00100, 0b01110],
        b'2' => [0b01110, 0b10001, 0b00001, 0b00110, 0b01000, 0b10000, 0b11111],
        b'3' => [0b11110, 0b00001, 0b00001, 0b01110, 0b00001, 0b00001, 0b11110],
        b'4' => [0b10010, 0b10010, 0b10010, 0b11111, 0b00010, 0b00010, 0b00010],
        b'5' => [0b11111, 0b10000, 0b11110, 0b00001, 0b00001, 0b10001, 0b01110],
        b'6' => [0b01110, 0b10000, 0b11110, 0b10001, 0b10001, 0b10001, 0b01110],
        b'7' => [0b11111, 0b00001, 0b00010, 0b00100, 0b01000, 0b01000, 0b01000],
        b'8' => [0b01110, 0b10001, 0b10001, 0b01110, 0b10001, 0b10001, 0b01110],
        b'9' => [0b01110, 0b10001, 0b10001, 0b01111, 0b00001, 0b00001, 0b01110],
        b'-' => [0b00000, 0b00000, 0b00000, 0b11111, 0b00000, 0b00000, 0b00000],
        b'+' => [0b00000, 0b00100, 0b00100, 0b11111, 0b00100, 0b00100, 0b00000],
        b'.' => [0b00000, 0b00000, 0b00000, 0b00000, 0b00000, 0b01100, 0b01100],
        b':' => [0b00000, 0b01100, 0b01100, 0b00000, 0b01100, 0b01100, 0b00000],
        _ => [0b11111, 0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b11111],
    }
}
