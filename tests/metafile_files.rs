//! Metafiles that the tests make themselves (000-APP-0414), for tests/metafile_host.rs and for those of `write`, which shows such pictures.

/// A colour as such files tell it, red first.
pub fn told(rgb: u32) -> u32 { rgb.swap_bytes() >> 8 }

/// A WMF: a head that says how large it is, and its records.
pub struct Wmf(pub Vec<Vec<u8>>);
impl Wmf {
    pub fn new() -> Self { let mut all = Self(Vec::new()); all.say(0x103, &[8]).say(0x20B, &[0, 0]).say(0x20C, &[1000, 2000]); all }
    pub fn bytes(&mut self, kind: u16, data: &[u8]) -> &mut Self {
        let mut one = ((6 + data.len().next_multiple_of(2)) as u32 / 2).to_le_bytes().to_vec();
        one.extend(kind.to_le_bytes());
        one.extend(data);
        if data.len() % 2 == 1 { one.push(0); }
        self.0.push(one);
        self
    }
    pub fn say(&mut self, kind: u16, numbers: &[i16]) -> &mut Self { let data: Vec<u8> = numbers.iter().flat_map(|n| n.to_le_bytes()).collect(); self.bytes(kind, &data) }
    /// A brush or a pen that is chosen at once: of things made one after another this is the one of that number.
    pub fn brush(&mut self, nth: i16, rgb: u32) -> &mut Self { let c = told(rgb); self.say(0x2FC, &[0, c as i16, (c >> 16) as i16, 0]).say(0x12D, &[nth]) }
    pub fn pen(&mut self, nth: i16, style: i16, wide: i16, rgb: u32) -> &mut Self { let c = told(rgb); self.say(0x2FA, &[style, wide, 0, c as i16, (c >> 16) as i16]).say(0x12D, &[nth]) }
    /// 2 inches wide and 1 high, in 1000 parts an inch.
    pub fn file(&self) -> Vec<u8> {
        let mut out = vec![0xD7, 0xCD, 0xC6, 0x9A, 0, 0];
        for n in [0i16, 0, 2000, 1000, 1000, 0, 0, 0] { out.extend(n.to_le_bytes()); }
        out.extend(self.bare());
        out
    }
    pub fn bare(&self) -> Vec<u8> {
        let mut out = Vec::new();
        for n in [1u16, 9, 0x300, 0, 0, 8, 0, 0, 0] { out.extend(n.to_le_bytes()); }
        for one in &self.0 { out.extend(one); }
        out.extend([3, 0, 0, 0, 0, 0]);
        out
    }
}

/// An EMF: 100 by 50 millimetres on a device of 10 dots a millimetre.
pub struct Emf(pub Vec<Vec<u8>>);
impl Emf {
    pub fn new() -> Self { Self(Vec::new()) }
    pub fn bytes(&mut self, kind: u32, data: &[u8]) -> &mut Self {
        let mut one = kind.to_le_bytes().to_vec();
        one.extend((8 + data.len().next_multiple_of(4) as u32).to_le_bytes());
        one.extend(data);
        one.resize(one.len().next_multiple_of(4), 0);
        self.0.push(one);
        self
    }
    pub fn say(&mut self, kind: u32, numbers: &[i32]) -> &mut Self { let data: Vec<u8> = numbers.iter().flat_map(|n| n.to_le_bytes()).collect(); self.bytes(kind, &data) }
    pub fn brush(&mut self, nth: i32, rgb: u32) -> &mut Self { self.say(39, &[nth, 0, told(rgb) as i32, 0]).say(37, &[nth]) }
    /// Without a line around what is filled.
    pub fn bare(&mut self) -> &mut Self { self.say(37, &[0x8000_0008u32 as i32]) }
    /// A polygon of short points.
    pub fn polygon(&mut self, points: &[(i16, i16)]) -> &mut Self {
        let mut data = vec![0; 16];
        data.extend((points.len() as u32).to_le_bytes());
        for (x, y) in points { data.extend(x.to_le_bytes()); data.extend(y.to_le_bytes()); }
        self.bytes(86, &data)
    }
    /// Dots of 32 bits, in one of the ways to put them (76), stretched to a place, or seen through (114).
    pub fn dots(&mut self, kind: u32, how: u32, [x, y, wide, high]: [i32; 4], own: (i32, i32), dots: &[u32]) -> &mut Self {
        let mut data: Vec<u8> = [0, 0, 0, 0, x, y, wide, high, how as i32, 0, 0].iter().flat_map(|n: &i32| n.to_le_bytes()).collect();
        for n in [1f32, 0.0, 0.0, 1.0, 0.0, 0.0] { data.extend(n.to_le_bytes()); }
        let head = if kind == 76 { 100 } else { 108 };
        for n in [0, 0, head, 40, head + 40, 4 * dots.len() as i32] { data.extend(n.to_le_bytes()); }
        if kind != 76 { for n in [own.0, own.1] { data.extend(n.to_le_bytes()); } }
        for n in [40, own.0, own.1, 1 | 32 << 16, 0, 4 * dots.len() as i32, 0, 0, 0, 0] { data.extend(n.to_le_bytes()); }
        // From the lowest row on.
        for row in dots.chunks_exact(own.0 as usize).rev() { for dot in row { data.extend(dot.to_le_bytes()); } }
        self.bytes(kind, &data)
    }
    pub fn words(&mut self, text: &str, (x, y): (i32, i32), steps: &[i32]) -> &mut Self {
        let units: Vec<u16> = text.encode_utf16().collect();
        let from = 76;
        let mut data: Vec<u8> = [0, 0, 0, 0, 1].iter().flat_map(|n: &i32| n.to_le_bytes()).collect();
        for n in [1f32, 1.0] { data.extend(n.to_le_bytes()); }
        for n in [x, y, units.len() as i32, from, 0, 0, 0, 0, 0, from + (2 * units.len() as i32 + 3) / 4 * 4] { data.extend(n.to_le_bytes()); }
        for unit in units { data.extend(unit.to_le_bytes()); }
        data.resize(data.len().next_multiple_of(4), 0);
        for step in steps { data.extend(step.to_le_bytes()); }
        self.bytes(84, &data)
    }
    pub fn font(&mut self, nth: i32, high: i32, name: &str) -> &mut Self {
        let mut data: Vec<u8> = [nth, high, 0, 0, 0, 400].iter().flat_map(|n: &i32| n.to_le_bytes()).collect();
        data.extend([0; 8]);
        let mut units: Vec<u16> = name.encode_utf16().collect();
        units.resize(32, 0);
        data.extend(units.iter().flat_map(|unit| unit.to_le_bytes()));
        self.bytes(82, &data).say(37, &[nth])
    }
    pub fn file(&self) -> Vec<u8> {
        let mut out = Vec::new();
        for n in [1, 108, 0, 0, 999, 499, 0, 0, 10_000, 5_000, 0x464D_4520, 0x1_0000, 0, 0, 0, 0, 0, 0, 1000, 500, 100, 50, 0, 0, 0, 0, 0] { out.extend((n as i32).to_le_bytes()); }
        for one in &self.0 { out.extend(one); }
        for n in [14, 20, 0, 16, 20] { out.extend((n as i32).to_le_bytes()); }
        out
    }
}
