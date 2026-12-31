//! The pictures of a page (ISO 32000-1, 8.9): dots of any depth and colours, what lets the page through them, and stencils.
//! A picture is made smaller while it is read, to the size it is shown at, so that a large one takes no more memory than that.
use super::colour::{inks, Space};
use super::fax::{Fax, Way};
use super::file::File;
use super::filter::{self, Kind, Unpacked};
use super::function::numbers;
use super::value::{Dict, Value};
use alloc::rc::Rc;
use alloc::vec::Vec;

/// A picture's sides, and its bytes where they cannot be read row by row.
pub const LIMIT: usize = 20_000;
pub const BYTES: usize = 48 << 20;
/// The answer when a picture is not wanted any more.
pub const STOPPED: &str = "stopped";

/// Dots with how much of the page each covers: 0xAARRGGBB. Of a stencil only that counts.
pub struct Picture { pub wide: usize, pub high: usize, pub dots: Vec<u32>, /** What lets the page through, of a size of its own. */ pub soft: Option<Soft>, pub stencil: bool }
pub struct Soft { pub wide: usize, pub high: usize, pub parts: Vec<u8> }

// Takes the rows of a picture and gives those of one no larger than it is shown: each dot is the mean of all that it covers,
// parts of dots counted as parts.
struct Less { size: (usize, usize), to: (usize, usize), /** Where each dot goes, and how much of it goes there: the rest goes to the next one. */ places: Vec<(u32, u32)>, row: Vec<[u32; 4]>, sums: Vec<[u64; 4]>, /** Rows taken, and how much of the present one is filled. */ taken: usize, filled: u64, dots: Vec<u32>, transparent: bool }

impl Less {
    fn new(size: (usize, usize), shown: (usize, usize), transparent: bool) -> Self {
        let to = (size.0.min(shown.0.max(1)), size.1.min(shown.1.max(1)));
        let same = to == size;
        // Of `size` dots side by side each has `to` parts, and each new one takes `size` of these.
        let places = if same { Vec::new() } else { (0..size.0).map(|x| { let from = x * to.0; (from / size.0, ((from / size.0 + 1) * size.0 - from).min(to.0)) }).map(|(at, part)| (at as u32, part as u32)).collect() };
        let line = if same { 0 } else { to.0 + 1 };
        Self { size, to, places, row: alloc::vec![[0; 4]; line], sums: alloc::vec![[0; 4]; line], taken: 0, filled: 0, dots: Vec::with_capacity(to.0 * to.1), transparent }
    }

    fn row(&mut self, dots: &[u32]) {
        if self.places.is_empty() { self.dots.extend_from_slice(dots); return; }
        self.row.fill([0; 4]);
        let whole = self.to.0 as u32;
        for (&dot, &(at, part)) in dots.iter().zip(&self.places) {
            // What is not seen gives no colour.
            let seen = if self.transparent { dot >> 24 } else { 255 };
            if seen == 0 { continue; }
            let of = |shift: u32| { let own = dot >> shift & 255; if seen == 255 { own } else { (own * seen + 127) / 255 } };
            let own = [of(16), of(8), of(0), seen];
            for (sum, n) in self.row[at as usize].iter_mut().zip(own) { *sum += n * part; }
            if part < whole { for (sum, n) in self.row[at as usize + 1].iter_mut().zip(own) { *sum += n * (whole - part); } }
        }
        let (high, to) = (self.size.1 as u64, self.to.1 as u64);
        let part = to.min(high - self.filled);
        self.add(part);
        if self.filled == high { self.hand(); if part < to { self.add(to - part); } }
        self.taken += 1;
    }

    fn add(&mut self, part: u64) {
        for (sum, row) in self.sums.iter_mut().zip(&self.row) { for (sum, &n) in sum.iter_mut().zip(row) { *sum += n as u64 * part; } }
        self.filled += part;
    }

    // Gives a row, though it may be filled in part.
    fn hand(&mut self) {
        if self.filled == 0 { return; }
        let all = (self.size.0 as u64 * self.filled).max(1);
        for sum in &mut self.sums[..self.to.0] {
            let [r, g, b, seen] = core::mem::take(sum);
            // The colour is that of what is seen.
            let of = |n: u64| if seen == 0 { 0 } else { ((n * 255 + seen / 2) / seen).min(255) as u32 };
            let cover = if self.transparent { ((seen + all / 2) / all).min(255) as u32 } else { 255 };
            self.dots.push(cover << 24 | of(r) << 16 | of(g) << 8 | of(b));
        }
        self.sums[self.to.0] = [0; 4];
        self.filled = 0;
    }
}

/// Reads a picture. `short`: its entries may have short names, as within what a page is drawn by; `space`: finds a colour
/// space by its name among the page's; `shown`: the pixels it takes; `wanted` is asked now and then.
pub fn read(file: &File, dict: &Dict, data: Unpacked, space: &dyn Fn(&Value) -> Option<Rc<Space>>, shown: (usize, usize), wanted: &dyn Fn() -> bool) -> Result<Picture, &'static str> {
    let of = |long: &str, short: &str| { let value = file.get(dict, long); if value.is_null() { file.get(dict, short) } else { value } };
    let size = (of("Width", "W").count().unwrap_or(0), of("Height", "H").count().unwrap_or(0));
    let stencil = of("ImageMask", "IM").truth() == Some(true);
    let decode = numbers(file, &of("Decode", "D"));
    let bits = if stencil { 1 } else { of("BitsPerComponent", "BPC").count().unwrap_or(8) };
    if !matches!(bits, 1 | 2 | 4 | 8 | 16) { return Err("a picture of an odd depth"); }
    let kind = data.left.as_ref().map(|left| left.0);
    let mut own = space(&of("ColorSpace", "CS"));
    // JPEG 2000 says its size and its depth itself, and may be read smaller than it is.
    let waves = match kind { Some(Kind::Jpeg2000) => Some(super::jpx::read(&data.data, shown, matches!(own.as_deref(), Some(Space::Listed(_))), wanted)?), _ => None };
    let size = waves.as_ref().map_or(size, |waves| (waves.wide, waves.high));
    if size.0 == 0 || size.1 == 0 || size.0 > LIMIT || size.1 > LIMIT { return Err("a picture without a size, or too large"); }
    let key: Option<Vec<u32>> = file.get(dict, "Mask").list().map(|list| list.iter().map(|one| file.value(one).number().unwrap_or(0.0).max(0.0) as u32).collect());
    let mut less = Less::new(size, shown, stencil || key.is_some());
    let mut row = Vec::with_capacity(size.0);
    let mut rows = 0;
    if let Some(waves) = &waves {
        use super::jpx::Colours;
        let own = own.take().filter(|own| own.count() <= waves.count).unwrap_or_else(|| Rc::new(match (waves.colours, waves.count) { (Colours::Cmyk, 4..) | (Colours::Unsaid, 4) => Space::Cmyk, (_, 3..) => Space::Rgb, _ => Space::Gray }));
        let count = own.count();
        let planes = &waves.planes[..count];
        let bits = if planes.iter().all(|plane| plane.bits == planes[0].bits) { planes[0].bits } else { 8 };
        let turned = waves.colours == Colours::Ycc && count == 3;
        let mut dots = Dots::new(own, bits, &decode, key);
        let mut one = alloc::vec![0u32; count];
        for y in 0..size.1 {
            row.clear();
            for x in 0..size.0 {
                // A colour may be told of fewer places than others.
                for (to, plane) in one.iter_mut().zip(planes) { *to = plane.data[y * plane.high / size.1 * plane.wide + if plane.wide == size.0 { x } else { x * plane.wide / size.0 }] as u32; if plane.bits != bits { *to = *to * 255 / ((1 << plane.bits) - 1); } }
                if turned {
                    let (l, b, r) = (one[0] as i32, one[1] as i32 - 128, one[2] as i32 - 128);
                    for (to, n) in one.iter_mut().zip([l + (r * 91881 >> 16), l - (b * 22553 + r * 46802 >> 16), l + (b * 116130 >> 16)]) { *to = n.clamp(0, 255) as u32; }
                }
                row.push(dots.look(&one));
            }
            less.row(&row);
            rows += 1;
            if rows % 64 == 0 && !wanted() { return Err(STOPPED); }
        }
    } else if let Some((Kind::Jpeg, said)) = &data.left {
        // The colours are bytes.
        let turned = file.get(said, "ColorTransform").whole().map(|n| n != 0);
        let mut dots: Option<Dots> = None;
        let read = mind::jpegdec::inks(&data.data, LIMIT, turned, &mut |count, _, pixels| {
            if rows >= size.1 { return; }
            let dots = dots.get_or_insert_with(|| { let own = own.clone().filter(|own| own.count() == count).unwrap_or_else(|| Rc::new(match count { 1 => Space::Gray, 3 => Space::Rgb, _ => Space::Cmyk })); Dots::new(own, 8, &decode, key.clone()) });
            row.clear();
            let mut one = [0u32; 4];
            for &pixel in &pixels[..pixels.len().min(size.0)] {
                let count = count.min(4);
                if count == 1 { one[0] = pixel & 255; } else { for (i, c) in one[..count].iter_mut().enumerate() { *c = pixel >> (8 * (count - 1 - i)) & 255; } }
                row.push(dots.look(&one[..count]));
            }
            // The picture and what is said of it may differ in size.
            row.resize(size.0, 0);
            less.row(&row);
            rows += 1;
        });
        // What was read before the damage is shown.
        if let Err(why) = read { if rows == 0 { return Err(why); } }
    } else if stencil {
        // A dot is painted where the bit is 0, unless the numbers are the other way round.
        let turned = decode.first() == Some(&1.0);
        let wide = size.0.div_ceil(8);
        lines(file, &data, size, wide, &mut |line| {
            row.clear();
            row.extend((0..size.0).map(|x| { let bit = line.get(x / 8).map_or(!turned, |byte| byte >> (7 - x % 8) & 1 == 1); if bit == turned { 0xFF00_0000 } else { 0 } }));
            less.row(&row);
            rows += 1;
            rows < size.1 && (rows % 64 != 0 || wanted())
        })?;
    } else {
        let own = own.ok_or("a picture of unknown colours")?;
        if matches!(*own, Space::Pattern(_)) { return Err("a picture of patterns"); }
        let count = own.count();
        let wide = (size.0 * count * bits).div_ceil(8);
        let (key, deep) = if bits == 16 { (None, key) } else { (key, None) };
        let mut dots = Dots::new(own, bits, &decode, key);
        let mut one = alloc::vec![0u32; count];
        lines(file, &data, size, wide, &mut |line| {
            row.clear();
            match bits {
                8 => for x in 0..size.0 { for (c, to) in one.iter_mut().enumerate() { *to = line.get(x * count + c).copied().unwrap_or(0) as u32; } row.push(dots.look(&one)); },
                // Of two bytes the first is what can be seen.
                16 => for x in 0..size.0 {
                    let byte = |c: usize, low: usize| line.get(2 * (x * count + c) + low).copied().unwrap_or(0) as u32;
                    // What is clear is told of all 16 bits; of the colours 8 are enough.
                    let clear = deep.as_ref().is_some_and(|key| key.len() >= 2 * count && key.chunks_exact(2).take(count).enumerate().all(|(c, two)| (two[0]..=two[1]).contains(&(byte(c, 0) << 8 | byte(c, 1)))));
                    for (c, to) in one.iter_mut().enumerate() { *to = byte(c, 0); }
                    row.push(if clear { 0 } else { dots.look(&one) });
                },
                _ => {
                    let mut at = 0;
                    for _ in 0..size.0 { for to in one.iter_mut() { *to = line.get(at / 8).map_or(0, |byte| byte >> (8 - bits - at % 8)) as u32 & ((1 << bits) - 1); at += bits; } row.push(dots.look(&one)); }
                }
            }
            less.row(&row);
            rows += 1;
            rows < size.1 && (rows % 64 != 0 || wanted())
        })?;
    }
    if rows < size.1 && !wanted() { return Err(STOPPED); }
    // Rows that the file does not have let the page through.
    less.hand();
    let mut picture = Picture { wide: less.to.0, high: less.to.1, dots: less.dots, soft: None, stencil };
    picture.dots.resize(picture.wide * picture.high, 0);
    if !stencil { picture.soft = soft(file, dict, shown, wanted)?; }
    // What lets the page through may be told with the colours (11.6.5.3).
    if let (None, Some(waves), true) = (&picture.soft, &waves, file.get(dict, "SMaskInData").whole().is_some_and(|n| n > 0)) {
        if let Some(plane) = waves.opacity.map(|nth| &waves.planes[nth]) { picture.soft = Some(Soft { wide: plane.wide, high: plane.high, parts: plane.data.iter().map(|&n| (n as u32 * 255 / ((1 << plane.bits) - 1)) as u8).collect() }); }
    }
    Ok(picture)
}

// What lets the page through a picture: another one of greys, or a stencil that is painted where nothing is to be seen.
fn soft(file: &File, dict: &Dict, shown: (usize, usize), wanted: &dyn Fn() -> bool) -> Result<Option<Soft>, &'static str> {
    let (value, grey) = match file.get(dict, "SMask") { Value::Stream(stream) => (stream, true), _ => match file.get(dict, "Mask") { Value::Stream(stream) => (stream, false), _ => return Ok(None) } };
    let data = filter::picture(file, &value, BYTES);
    let none = |_: &Value| Some(Rc::new(Space::Gray));
    // One that says it has masks of its own has none.
    let dict = Dict(value.dict.0.iter().filter(|entry| !matches!(&*entry.0, b"SMask" | b"Mask")).cloned().chain((!grey).then(|| (b"ImageMask"[..].into(), Value::Truth(true)))).collect());
    let picture = match read(file, &dict, data, &none, shown, wanted) { Ok(picture) => picture, Err(STOPPED) => return Err(STOPPED), Err(_) => return Ok(None) };
    Ok(Some(Soft { wide: picture.wide, high: picture.high, parts: picture.dots.iter().map(|dot| if grey { *dot as u8 } else { (dot >> 24) as u8 }).collect() }))
}

// Hands over rows of so many bytes, whatever they are packed in, for as long as `take` asks for more.
fn lines(file: &File, data: &Unpacked, size: (usize, usize), wide: usize, take: &mut dyn FnMut(&[u8]) -> bool) -> Result<(), &'static str> {
    let Some((kind, said)) = &data.left else { for line in data.data.chunks(wide) { if !take(line) { break; } } return Ok(()) };
    let truth = |name: &str, own: bool| file.get(said, name).truth().unwrap_or(own);
    match kind {
        Kind::Flate => filter::rows(file, &data.data, said, wide, take),
        Kind::Fax => {
            let columns = file.get(said, "Columns").count().unwrap_or(1728).clamp(1, super::fax::WIDEST);
            let mut fax = Fax::new(&data.data, Way { k: file.get(said, "K").whole().unwrap_or(0), columns, aligned: truth("EncodedByteAlign", false), marked: truth("EndOfLine", false), ended: truth("EndOfBlock", true) });
            let turned = !truth("BlackIs1", false);
            let mut line = alloc::vec![0; columns.div_ceil(8).max(wide)];
            while fax.next() {
                fax.bits(&mut line);
                if turned { for byte in &mut line { *byte = !*byte; } }
                if !take(&line[..wide]) { break; }
            }
        }
        Kind::Jbig2 => {
            let shared = file.get(said, "JBIG2Globals").stream().map(|stream| file.unpacked(stream, BYTES).data).unwrap_or_default();
            let map = super::jbig2::picture(&shared, &data.data, None, size).ok_or("a damaged JBIG2 picture")?;
            let mut line = Vec::with_capacity(wide);
            // In a PDF file 0 is black.
            for y in 0..map.high { line.clear(); line.extend(map.row(y).iter().map(|byte| !byte)); line.resize(wide, 0xFF); if !take(&line) { break; } }
        }
        Kind::Jpeg | Kind::Jpeg2000 => return Err("a picture packed as none is"),
    }
    Ok(())
}

// What the numbers of a dot look like, by a table where there are few of them.
struct Dots { space: Rc<Space>, bits: usize, /** The first number and what a step adds, for each colour. */ ways: Vec<[f64; 2]>, plain: bool, table: Vec<u32>, key: Option<Vec<u32>>, /** Colours seen, by a part of them. */ seen: Vec<(u32, u32)> }

impl Dots {
    fn new(space: Rc<Space>, bits: usize, decode: &[f64], key: Option<Vec<u32>>) -> Self {
        let bits = bits.min(8);
        let (count, top) = (space.count(), ((1u32 << bits) - 1) as f64);
        let scale = space.scale();
        let listed = matches!(*space, Space::Listed(_));
        let own = |c: usize| if listed { [0.0, top] } else { scale[c.min(3)] };
        let ways: Vec<[f64; 2]> = (0..count).map(|c| { let [from, to] = decode.get(2 * c..2 * c + 2).map_or(own(c), |two| [two[0], two[1]]); [from, (to - from) / top] }).collect();
        let plain = bits == 8 && ways.iter().all(|way| way[0] == 0.0 && (way[1] * 255.0 - 1.0).abs() < 1e-9);
        let table = if count == 1 { (0..1u32 << bits).map(|n| space.look(&[ways[0][0] + n as f64 * ways[0][1]]) | 0xFF00_0000).collect() } else { Vec::new() };
        Self { space, bits, ways, plain, table, key, seen: Vec::new() }
    }

    fn look(&mut self, one: &[u32]) -> u32 {
        if let Some(key) = &self.key { if key.len() >= 2 * one.len() && one.iter().zip(key.chunks_exact(2)).all(|(n, two)| (two[0]..=two[1]).contains(n)) { return 0; } }
        if let [n] = one { return self.table.get(*n as usize).copied().unwrap_or(0xFF00_0000); }
        match (&*self.space, one) {
            (Space::Rgb, &[r, g, b]) if self.plain => return 0xFF00_0000 | r << 16 | g << 8 | b,
            _ => {}
        }
        // Dots next to one another are mostly alike.
        let four = one.len() <= 4;
        let mark = one.iter().fold(0, |all, &n| all << 8 | n);
        let place = (mark ^ mark >> 10 ^ mark >> 21) as usize & 1023;
        if four { if self.seen.is_empty() { self.seen.resize(1024, (0, 0)); } let (own, look) = self.seen[place]; if own == mark && look != 0 { return look; } }
        let look = 0xFF00_0000 | if let (Space::Cmyk, true, &[c, m, y, k]) = (&*self.space, self.bits == 8, one) {
            let of = |i: usize, n: u32| if self.plain { n as u8 } else { ((self.ways[i][0] + n as f64 * self.ways[i][1]).clamp(0.0, 1.0) * 255.0 + 0.5) as u8 };
            inks([of(0, c), of(1, m), of(2, y), of(3, k)])
        } else { let all: Vec<f64> = one.iter().zip(&self.ways).map(|(&n, way)| way[0] + n as f64 * way[1]).collect(); self.space.look(&all) };
        if four { self.seen[place] = (mark, look); }
        look
    }
}
