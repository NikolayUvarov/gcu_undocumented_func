//! JPEG 2000 pictures (ITU-T T.800; ISO 32000-1, 7.4.9): tiles of waves, each packed by planes of bits in small blocks. As a
//! picture is kept in halves of itself, one shown small is read only as far as that size, and a large one never fills memory.
//! The waves are counted in whole numbers: the machines this runs on have no quick fractions.
use super::mq::Mq;
use alloc::vec::Vec;

/// Colours of one picture, the numbers of all of them held at once, and blocks of a tile.
const MOST_COLOURS: usize = 16;
const MOST_NUMBERS: usize = 10_000_000;
const MOST_BLOCKS: usize = 1 << 19;
const DAMAGED: &str = "a damaged JPEG 2000 picture";

/// One colour of a picture, of a size of its own; numbers of more than eight bits have only their first eight.
pub struct Plane { pub wide: usize, pub high: usize, pub bits: usize, pub data: Vec<u8> }
/// What the file says of its colours.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Colours { Gray, Rgb, Ycc, Cmyk, Unsaid }
pub struct Image { pub wide: usize, pub high: usize, /** Colours in their order, then what is not colour. */ pub planes: Vec<Plane>, pub count: usize, pub colours: Colours, /** Which plane tells how much of the page is covered. */ pub opacity: Option<usize> }

fn half(data: &[u8], at: usize) -> Option<usize> { Some(u16::from_be_bytes(data.get(at..at + 2)?.try_into().ok()?) as usize) }
fn whole(data: &[u8], at: usize) -> Option<usize> { Some(u32::from_be_bytes(data.get(at..at + 4)?.try_into().ok()?) as usize) }
fn up(n: usize, by: u32) -> usize { if by > 40 { (n > 0) as usize } else { (n + (1 << by) - 1) >> by } }

// The pieces of a file: a name of four letters, and what it holds.
fn boxes<'a>(data: &'a [u8], visit: &mut dyn FnMut(&[u8], &'a [u8])) {
    let mut at = 0;
    while let (Some(long), Some(name)) = (whole(data, at), data.get(at + 4..at + 8)) {
        let (from, long) = match long { 0 => (8, data.len() - at), 1 => (16, whole(data, at + 12).unwrap_or(0)), long => (8, long) };
        if long < from { return; }
        let end = (at + long).min(data.len());
        visit(name, data.get(at + from..end).unwrap_or(&[]));
        at = end;
    }
}

/// Reads a picture. `shown`: the pixels it takes on the page; `listed`: its numbers are places in a list of colours that the
/// page has, so that one of its own is not looked into; `wanted` is asked now and then.
pub fn read(data: &[u8], shown: (usize, usize), listed: bool, wanted: &dyn Fn() -> bool) -> Result<Image, &'static str> {
    let (mut colours, mut palette, mut maps, mut kinds, mut code) = (Colours::Unsaid, None, None, None, None);
    if !data.starts_with(&[0xFF, 0x4F]) {
        boxes(data, &mut |name, body| match name {
            b"jp2h" => boxes(body, &mut |name, body| match name {
                b"colr" if colours == Colours::Unsaid => colours = match (body.first(), whole(body, 3)) { (Some(1), Some(16)) => Colours::Rgb, (Some(1), Some(17)) => Colours::Gray, (Some(1), Some(18)) => Colours::Ycc, (Some(1), Some(12)) => Colours::Cmyk, _ => Colours::Unsaid },
                b"pclr" => palette = Some(body),
                b"cmap" => maps = Some(body),
                b"cdef" => kinds = Some(body),
                _ => {}
            }),
            b"jp2c" if code.is_none() => code = Some(body),
            _ => {}
        });
    }
    let code = match code { Some(code) => code, None => &data[data.windows(4).position(|four| four == [0xFF, 0x4F, 0xFF, 0x51]).ok_or(DAMAGED)?..] };
    let mut planes = stream(code, shown, wanted)?;
    if let (Some(palette), false) = (palette, listed) { if let Some(own) = looked(&planes, palette, maps) { planes = own; } }
    // Which plane is which colour, and which is none.
    let (mut order, mut opacity): (Vec<(usize, usize)>, Option<usize>) = (Vec::new(), None);
    if let Some(kinds) = kinds {
        for one in kinds.get(2..).unwrap_or(&[]).chunks_exact(6) {
            let (nth, kind, of) = (half(one, 0).unwrap_or(0), half(one, 2).unwrap_or(0), half(one, 4).unwrap_or(0));
            if nth >= planes.len() { continue; }
            match kind { 0 => order.push((of, nth)), 1 if opacity.is_none() => opacity = Some(nth), _ => {} }
        }
        order.sort();
    }
    let mut kept: Vec<Option<Plane>> = planes.into_iter().map(Some).collect();
    let mut sorted: Vec<Plane> = order.iter().filter_map(|&(_, nth)| kept[nth].take()).collect();
    let mut count = sorted.len();
    if count == 0 { sorted = kept.iter_mut().enumerate().filter(|(i, _)| Some(*i) != opacity).filter_map(|(_, one)| one.take()).collect(); count = sorted.len(); }
    let opacity = opacity.and_then(|nth| kept[nth].take()).map(|plane| { sorted.push(plane); sorted.len() - 1 });
    let size = sorted.iter().fold((0, 0), |size, plane| (size.0.max(plane.wide), size.1.max(plane.high)));
    if count == 0 || size.0 == 0 || size.1 == 0 || sorted.iter().any(|plane| plane.wide == 0 || plane.high == 0) { return Err(DAMAGED); }
    Ok(Image { wide: size.0, high: size.1, planes: sorted, count, colours, opacity })
}

// Numbers that are places in the file's own list of colours.
fn looked(planes: &[Plane], palette: &[u8], maps: Option<&[u8]>) -> Option<Vec<Plane>> {
    let (entries, columns) = (half(palette, 0)?, *palette.get(2)? as usize);
    if entries == 0 || entries > 1024 || columns == 0 || columns > MOST_COLOURS { return None; }
    let bits: Vec<usize> = palette.get(3..3 + columns)?.iter().map(|b| (b & 0x7F) as usize + 1).collect();
    let row: usize = bits.iter().map(|bits| bits.div_ceil(8)).sum();
    let table = palette.get(3 + columns..3 + columns + row * entries)?;
    let maps: Vec<(usize, u8, usize)> = match maps { Some(maps) => maps.chunks_exact(4).map(|one| (half(one, 0).unwrap_or(0), one[2], one[3] as usize)).collect(), None => (0..columns).map(|i| (0, 1, i)).collect() };
    let mut out = Vec::new();
    for (from, kind, column) in maps {
        let plane = planes.get(from)?;
        if kind == 0 || column >= columns { out.push(Plane { data: plane.data.clone(), ..*plane }); continue; }
        let at: usize = bits[..column].iter().map(|bits| bits.div_ceil(8)).sum();
        let one: Vec<u8> = table.chunks_exact(row).map(|line| if bits[column] > 8 { let n = half(line, at).unwrap_or(0); (n >> (bits[column] - 8).min(8)) as u8 } else { line[at] }).collect();
        out.push(Plane { wide: plane.wide, high: plane.high, bits: bits[column].min(8), data: plane.data.iter().map(|&n| one[(n as usize).min(entries - 1)]).collect() });
    }
    Some(out)
}

#[derive(Clone, Copy)]
struct Colour { bits: u32, step: (usize, usize) }
/// The picture, its tiles, and its colours.
struct Size { image: [usize; 4], tile: (usize, usize), first: (usize, usize), across: usize, colours: Vec<Colour> }

/// How one colour of a tile is packed.
#[derive(Clone)]
struct Way { levels: usize, block: (u32, u32), style: u8, exact: bool, precincts: [(u32, u32); 33], guard: u32, quant: u8, steps: Vec<(u32, u32)>, lifted: u32, /** Said of this colour alone. */ own: (bool, bool) }
#[derive(Clone)]
struct Ways { order: u8, layers: usize, mixed: bool, colours: Vec<Way>, changes: Vec<Change> }
/// A change of the order: from which half and colour on, up to which layer, half and colour.
#[derive(Clone, Copy)]
struct Change { from: (usize, usize), layers: usize, to: (usize, usize), order: u8 }

const BYPASS: u8 = 1;
const RESET: u8 = 2;
const ENDED: u8 = 4;
const CAUSAL: u8 = 8;
const MARKED: u8 = 32;

impl Way {
    fn coded(&mut self, body: &[u8], own_precincts: bool) -> Option<()> {
        let &[levels, x, y, style, wave, ref rest @ ..] = body else { return None };
        let (x, y) = ((x & 15) as u32 + 2, (y & 15) as u32 + 2);
        if levels > 32 || x > 10 || y > 10 || x + y > 12 || wave > 1 { return None; }
        *self = Way { levels: levels as usize, block: (x, y), style, exact: wave == 1, precincts: [(15, 15); 33], ..self.clone() };
        if own_precincts { for (to, &byte) in self.precincts.iter_mut().zip(rest.get(..=levels as usize)?) { *to = (byte as u32 & 15, byte as u32 >> 4); } }
        Some(())
    }
    fn counted(&mut self, body: &[u8]) -> Option<()> {
        let (&first, rest) = body.split_first()?;
        (self.guard, self.quant) = (first as u32 >> 5, first & 31);
        self.steps = if self.quant == 0 { rest.iter().map(|&b| (b as u32 >> 3, 0)).collect() } else { rest.chunks_exact(2).map(|two| { let n = (two[0] as u32) << 8 | two[1] as u32; (n >> 11, n & 0x7FF) }).collect() };
        (!self.steps.is_empty()).then_some(())
    }
    // What a step is worth in a band: by the band's place in the list, or from the first one's.
    fn step(&self, r: usize, kind: usize) -> (u32, u32) {
        let last = *self.steps.last().unwrap_or(&(0, 0));
        if self.quant == 1 { let (e, m) = self.steps[0]; return (e.saturating_sub(r.saturating_sub(1) as u32), m); }
        *self.steps.get(if r == 0 { 0 } else { 3 * (r - 1) + kind }).unwrap_or(&last)
    }
}

impl Ways {
    // A mark of the picture's or a tile's head.
    fn mark(&mut self, mark: u8, body: &[u8]) -> Option<()> {
        let wide = if self.colours.len() < 257 { 1 } else { 2 };
        let nth = |at: usize| if wide == 1 { body.get(at).map(|&b| b as usize) } else { half(body, at) };
        match mark {
            0x52 => {
                (self.order, self.layers, self.mixed) = (*body.get(1)?, half(body, 2)?, *body.get(4)? & 1 != 0);
                for way in self.colours.iter_mut().filter(|way| !way.own.0) { way.coded(body.get(5..)?, body[0] & 1 != 0)?; }
            }
            0x53 => { let way = self.colours.get_mut(nth(0)?)?; way.coded(body.get(wide + 1..)?, body[wide] & 1 != 0)?; way.own.0 = true; }
            0x5C => for way in self.colours.iter_mut().filter(|way| !way.own.1) { way.counted(body)?; },
            0x5D => { let way = self.colours.get_mut(nth(0)?)?; way.counted(body.get(wide..)?)?; way.own.1 = true; }
            0x5E => self.colours.get_mut(nth(0)?)?.lifted = *body.get(wide + 1)? as u32,
            0x5F => for one in body.chunks_exact(5 + 2 * wide) {
                let of = |at: usize| if wide == 1 { one[at] as usize } else { half(one, at).unwrap_or(0) };
                let last = of(4 + wide);
                self.changes.push(Change { from: (one[0] as usize, of(1)), layers: half(one, 1 + wide)?, to: (one[3 + wide] as usize, if last == 0 { 256 } else { last }), order: one[4 + 2 * wide] });
            },
            _ => {}
        }
        Some(())
    }
}

struct Part<'a> { nth: usize, ways: Ways, bodies: Vec<&'a [u8]> }

fn stream(data: &[u8], shown: (usize, usize), wanted: &dyn Fn() -> bool) -> Result<Vec<Plane>, &'static str> {
    let (mut size, mut ways): (Option<Size>, Option<Ways>) = (None, None);
    let mut parts: Vec<Part> = Vec::new();
    let mut at = 2;
    while let (Some(&[0xFF, mark]), Some(long)) = (data.get(at..at + 2).map(|two| <&[u8; 2]>::try_from(two).unwrap()), half(data, at + 2)) {
        // Marks of nothing more.
        if matches!(mark, 0x30..=0x3F) { at += 2; continue; }
        let Some(body) = data.get(at + 4..at + 2 + long) else { break };
        match mark {
            0x51 => {
                let own = sized(body).ok_or(DAMAGED)?;
                let way = Way { levels: 0, block: (6, 6), style: 0, exact: true, precincts: [(15, 15); 33], guard: 2, quant: 0, steps: Vec::new(), lifted: 0, own: (false, false) };
                ways = Some(Ways { order: 0, layers: 1, mixed: false, colours: alloc::vec![way; own.colours.len()], changes: Vec::new() });
                size = Some(own);
            }
            0x50 => return Err("a JPEG 2000 picture packed the quick way"),
            0x60 | 0x61 => return Err("a JPEG 2000 picture with its heads apart"),
            0x90 => {
                let ways = ways.as_ref().ok_or(DAMAGED)?;
                let (Some(nth), Some(whole)) = (half(body, 0), whole(body, 2)) else { break };
                let end = if whole == 0 { data.len() } else { (at + whole).min(data.len()) };
                if parts.last().is_none_or(|part| part.nth != nth) {
                    match parts.iter().position(|part| part.nth == nth) { Some(place) => { let part = parts.remove(place); parts.push(part); } None => { let mut own = ways.clone(); for way in &mut own.colours { way.own = (false, false); } parts.push(Part { nth, ways: own, bodies: Vec::new() }); } }
                }
                let part = parts.last_mut().unwrap();
                at += 2 + long;
                // The tile's own head, up to its data.
                let fresh = part.bodies.is_empty();
                let mut changes = Vec::new();
                loop {
                    let Some(&[0xFF, mark]) = data.get(at..at + 2).map(|two| <&[u8; 2]>::try_from(two).unwrap()) else { return finish(size, parts, shown, wanted) };
                    if mark == 0x93 { break; }
                    let Some(long) = half(data, at + 2) else { return finish(size, parts, shown, wanted) };
                    let body = data.get(at + 4..at + 2 + long).unwrap_or(&[]);
                    if mark == 0x61 { return Err("a JPEG 2000 picture with its heads apart"); }
                    if mark == 0x5F { let before = core::mem::take(&mut part.ways.changes); part.ways.mark(mark, body).ok_or(DAMAGED)?; changes.append(&mut part.ways.changes); part.ways.changes = before; } else { part.ways.mark(mark, body).ok_or(DAMAGED)?; }
                    at += 2 + long;
                }
                if !changes.is_empty() { if fresh { part.ways.changes = changes; } else { part.ways.changes.append(&mut changes); } }
                if let Some(body) = data.get(at + 2..end) { part.bodies.push(body); }
                at = end.max(at + 2);
                continue;
            }
            0xD9 => break,
            mark => { if let Some(ways) = &mut ways { ways.mark(mark, body).ok_or(DAMAGED)?; } }
        }
        at += 2 + long;
    }
    finish(size, parts, shown, wanted)
}

fn sized(body: &[u8]) -> Option<Size> {
    let of = |i: usize| whole(body, 2 + 4 * i);
    let (x1, y1, x0, y0, wide, high, left, top, count) = (of(0)?, of(1)?, of(2)?, of(3)?, of(4)?, of(5)?, of(6)?, of(7)?, half(body, 34)?);
    let sound = x0 < x1 && y0 < y1 && wide > 0 && high > 0 && left <= x0 && top <= y0 && left + wide > x0 && top + high > y0 && count > 0 && count <= MOST_COLOURS && x1.max(y1) < 1 << 31;
    let colours = body.get(36..36 + 3 * count)?.chunks_exact(3).map(|one| Colour { bits: (one[0] & 0x7F) as u32 + 1, step: (one[1] as usize, one[2] as usize) }).collect::<Vec<_>>();
    if !sound || colours.iter().any(|one| one.step.0 == 0 || one.step.1 == 0 || one.bits > 24) { return None; }
    Some(Size { image: [x0, y0, x1, y1], tile: (wide, high), first: (left, top), across: (x1 - left).div_ceil(wide), colours })
}

fn finish(size: Option<Size>, parts: Vec<Part>, shown: (usize, usize), wanted: &dyn Fn() -> bool) -> Result<Vec<Plane>, &'static str> {
    let size = size.ok_or(DAMAGED)?;
    if parts.is_empty() || parts.iter().any(|part| part.ways.colours.iter().any(|way| way.steps.is_empty())) { return Err(DAMAGED); }
    if parts.iter().any(|part| part.ways.colours.iter().any(|way| way.style & 0x40 != 0)) { return Err("a JPEG 2000 picture packed the quick way"); }
    let [x0, y0, x1, y1] = size.image;
    // How many halvings are left out: what is not seen is not read, and what would not fit in memory neither.
    let most = parts.iter().flat_map(|part| part.ways.colours.iter().map(|way| way.levels)).min().unwrap_or(0) as u32;
    let numbers = |less: u32| size.colours.iter().map(|one| up((x1 - x0) / one.step.0 + 1, less) * up((y1 - y0) / one.step.1 + 1, less)).sum::<usize>();
    let mut less = 0;
    while less < most && (up(x1 - x0, less + 1) >= shown.0 && up(y1 - y0, less + 1) >= shown.1 || numbers(less) > MOST_NUMBERS) { less += 1; }
    if numbers(less) > MOST_NUMBERS { return Err("a JPEG 2000 picture too large to be read"); }
    let mut planes: Vec<Plane> = size.colours.iter().map(|one| {
        let of = |from: usize, to: usize, step: usize| up(to.div_ceil(step), less) - up(from.div_ceil(step), less);
        let (wide, high) = (of(x0, x1, one.step.0), of(y0, y1, one.step.1));
        Plane { wide, high, bits: one.bits.min(8) as usize, data: alloc::vec![0; wide * high] }
    }).collect();
    for part in &parts {
        if !wanted() { return Err(super::picture::STOPPED); }
        // A tile that cannot be read leaves its place empty.
        if let Err(super::picture::STOPPED) = tile(&size, part, less, &mut planes, wanted) { return Err(super::picture::STOPPED); }
    }
    Ok(planes)
}

/// Numbers told by a tree of the least ones of four and four (B.10.2).
struct Tree { levels: Vec<(usize, usize)>, /** The number, or that it is not known, and what it is not below. */ nodes: Vec<(u32, u32)> }
impl Tree {
    fn new(wide: usize, high: usize) -> Self {
        let (mut levels, mut size, mut all) = (Vec::new(), (wide, high), 0);
        loop { levels.push((size.0, all)); all += size.0 * size.1; if size.0 * size.1 <= 1 { break; } size = (size.0.div_ceil(2), size.1.div_ceil(2)); }
        Self { levels, nodes: alloc::vec![(u32::MAX, 0); all] }
    }
    // Whether the number at a place is below `most`.
    fn below(&mut self, x: usize, y: usize, most: u32, bits: &mut Head) -> Option<bool> {
        let mut low = 0;
        let mut own = u32::MAX;
        for (level, &(wide, from)) in self.levels.iter().enumerate().rev() {
            let node = &mut self.nodes[from + (y >> level) * wide + (x >> level)];
            low = low.max(node.1);
            while low < most && low < node.0 { if bits.bit()? == 1 { node.0 = low; } else { low += 1; } }
            node.1 = low;
            own = node.0;
        }
        Some(own < most)
    }
}

/// The bits of a packet's head: after a byte of ones a bit is left out.
struct Head<'a> { data: &'a [u8], at: usize, byte: u8, left: u32 }
impl Head<'_> {
    fn bit(&mut self) -> Option<u32> {
        if self.left == 0 { self.left = if self.byte == 0xFF { 7 } else { 8 }; self.byte = *self.data.get(self.at)?; self.at += 1; }
        self.left -= 1;
        Some((self.byte >> self.left & 1) as u32)
    }
    fn bits(&mut self, count: u32) -> Option<u32> { let mut all = 0; for _ in 0..count { all = all << 1 | self.bit()?; } Some(all) }
    fn end(self) -> usize { self.at + (self.byte == 0xFF) as usize }
}

/// A block of numbers: where it is in its band, and its pieces: the body of the tile it is in, from where, how long, passes, and
/// whether the decoder begins anew.
struct Block { area: [u32; 4], seen: bool, empty: u32, long: u32, passes: u32, room: u32, pieces: Vec<(u16, u32, u32, u16, bool)> }
struct Group { grid: (usize, usize), seen: Tree, empty: Tree, blocks: Vec<Block> }
struct Precinct { layers: usize, groups: Vec<Group> }
struct Band { area: [usize; 4], kind: usize, planes: u32, step: (u32, u32), at: (usize, usize) }
struct Half { area: [usize; 4], grid: (usize, usize), precinct: (u32, u32), bands: Vec<Band>, precincts: Vec<Precinct> }

fn halves(way: &Way, area: [usize; 4], blocks: &mut usize) -> Option<Vec<Half>> {
    let mut all = Vec::with_capacity(way.levels + 1);
    let mut before: Option<[usize; 4]> = None;
    for r in 0..=way.levels {
        let less = (way.levels - r) as u32;
        let own = area.map(|n| up(n, less));
        let (px, py) = way.precincts[r];
        if r > 0 && (px == 0 || py == 0) { return None; }
        let grid = (if own[2] > own[0] { up(own[2], px) - (own[0] >> px) } else { 0 }, if own[3] > own[1] { up(own[3], py) - (own[1] >> py) } else { 0 });
        let mut bands = Vec::with_capacity(3);
        for kind in if r == 0 { 0..1 } else { 1..4 } {
            let (by, moved) = if r == 0 { (less, (0, 0)) } else { (less + 1, ((kind & 1) << less, (kind >> 1) << less)) };
            let of = |n: usize, moved: usize| if n <= moved { 0 } else { up(n - moved, by) };
            let band = [of(area[0], moved.0), of(area[1], moved.1), of(area[2], moved.0), of(area[3], moved.1)];
            let step = way.step(r, kind);
            let corner = before.map_or((0, 0), |low| (if kind & 1 != 0 { low[2] - low[0] } else { 0 }, if kind & 2 != 0 { low[3] - low[1] } else { 0 }));
            bands.push(Band { area: band, kind, planes: way.guard + step.0, step, at: corner });
        }
        *blocks += grid.0.checked_mul(grid.1)?;
        if *blocks > MOST_BLOCKS { return None; }
        let down = (r > 0) as u32;
        let (bx, by) = (way.block.0.min(px - down), way.block.1.min(py - down));
        let mut precincts = Vec::with_capacity(grid.0 * grid.1);
        for nth in 0..grid.0 * grid.1 {
            let (x, y) = ((own[0] >> px) + nth % grid.0, (own[1] >> py) + nth / grid.0);
            let mut groups = Vec::with_capacity(bands.len());
            for band in &bands {
                let [x0, y0, x1, y1] = [(x << (px - down)).max(band.area[0]), (y << (py - down)).max(band.area[1]), ((x + 1) << (px - down)).min(band.area[2]), ((y + 1) << (py - down)).min(band.area[3])];
                let grid = if x0 < x1 && y0 < y1 { (up(x1, bx) - (x0 >> bx), up(y1, by) - (y0 >> by)) } else { (0, 0) };
                *blocks += grid.0 * grid.1;
                if *blocks > MOST_BLOCKS { return None; }
                let blocks = (0..grid.0 * grid.1).map(|i| {
                    let (x, y) = ((x0 >> bx) + i % grid.0, (y0 >> by) + i / grid.0);
                    Block { area: [(x << bx).max(x0), (y << by).max(y0), ((x + 1) << bx).min(x1), ((y + 1) << by).min(y1)].map(|n| n as u32), seen: false, empty: 0, long: 3, passes: 0, room: 0, pieces: Vec::new() }
                }).collect();
                groups.push(Group { grid, seen: Tree::new(grid.0, grid.1), empty: Tree::new(grid.0, grid.1), blocks });
            }
            precincts.push(Precinct { layers: 0, groups });
        }
        all.push(Half { area: own, grid, precinct: (px, py), bands, precincts });
        before = Some(own);
    }
    Some(all)
}

fn tile(size: &Size, part: &Part, less: u32, planes: &mut [Plane], wanted: &dyn Fn() -> bool) -> Result<(), &'static str> {
    let ways = &part.ways;
    let (p, q) = (part.nth % size.across, part.nth / size.across);
    let edge = |nth: usize, first: usize, long: usize, low: usize, high: usize| ((first + nth * long).clamp(low, high), (first + (nth + 1) * long).clamp(low, high));
    let ((x0, x1), (y0, y1)) = (edge(p, size.first.0, size.tile.0, size.image[0], size.image[2]), edge(q, size.first.1, size.tile.1, size.image[1], size.image[3]));
    if x0 >= x1 || y0 >= y1 { return Err(DAMAGED); }
    let mut blocks = 0;
    let mut colours: Vec<Vec<Half>> = Vec::new();
    for (way, one) in ways.colours.iter().zip(&size.colours) {
        colours.push(halves(way, [x0.div_ceil(one.step.0), y0.div_ceil(one.step.1), x1.div_ceil(one.step.0), y1.div_ceil(one.step.1)], &mut blocks).ok_or(DAMAGED)?);
    }
    // What is damaged ends the packets; what came before it is shown.
    let _ = packets(size, part, (x0, y0), &mut colours);
    let mut waves: Vec<Wave> = Vec::new();
    for ((halves, way), one) in colours.iter().zip(&ways.colours).zip(&size.colours) { waves.push(wave(halves, way, one, less, &part.bodies, wanted)?); }
    drop(colours);
    if ways.mixed && waves.len() > 2 && waves[1].numbers.len() == waves[0].numbers.len() && waves[2].numbers.len() == waves[0].numbers.len() {
        let [first, second, third, ..] = &mut waves[..] else { unreachable!() };
        let exact = ways.colours[0].exact;
        for ((a, b), c) in first.numbers.iter_mut().zip(&mut second.numbers).zip(&mut third.numbers) {
            let (y, u, v) = (*a, *b, *c);
            if exact {
                let green = y.wrapping_sub(u.wrapping_add(v) >> 2);
                (*a, *b, *c) = (v.wrapping_add(green), green, u.wrapping_add(green));
            } else {
                // 1.402, 0.344136, 0.714136 and 1.772 of 65536.
                let by = |n: i32, k: i64| (n as i64 * k >> 16) as i32;
                (*a, *b, *c) = (y.wrapping_add(by(v, 91881)), y.wrapping_sub(by(u, 22553)).wrapping_sub(by(v, 46802)), y.wrapping_add(by(u, 116130)));
            }
        }
    }
    for ((wave, plane), one) in waves.iter().zip(planes).zip(&size.colours) {
        let from = (up(size.image[0].div_ceil(one.step.0), less), up(size.image[1].div_ceil(one.step.1), less));
        let (top, round) = ((1i32 << one.bits) - 1, if wave.part > 0 { 1 << (wave.part - 1) } else { 0 });
        // Numbers with a sign are moved up, as those without one were.
        let middle = 1i32 << (one.bits - 1);
        for (y, line) in wave.numbers.chunks_exact(wave.wide.max(1)).enumerate() {
            let at = (wave.at.1 + y - from.1) * plane.wide + wave.at.0 - from.0;
            let Some(to) = plane.data.get_mut(at..at + wave.wide) else { break };
            for (to, &n) in to.iter_mut().zip(line) {
                let n = (n.wrapping_add(round) >> wave.part).wrapping_add(middle).clamp(0, top);
                *to = if one.bits > 8 { (n >> (one.bits - 8)) as u8 } else { n as u8 };
            }
        }
    }
    Ok(())
}

/// Goes through the packets of a tile in the order the file says (B.12) and notes where the pieces of each block are.
fn packets(size: &Size, part: &Part, corner: (usize, usize), colours: &mut [Vec<Half>]) -> Option<()> {
    let ways = &part.ways;
    let mut from = (0usize, 0usize);
    let own = [Change { from: (0, 0), layers: ways.layers, to: (33, colours.len()), order: ways.order }];
    let changes = if ways.changes.is_empty() { &own[..] } else { &ways.changes[..] };
    for change in changes {
        // All precincts in question, with their place on the page: half, colour, precinct, y, x.
        let mut all: Vec<(u32, u32, u32, u32, u32)> = Vec::new();
        for (c, halves) in colours.iter().enumerate().take(change.to.1).skip(change.from.1) {
            let (levels, step) = (halves.len() - 1, size.colours[c].step);
            for (r, half) in halves.iter().enumerate().take(change.to.0).skip(change.from.0) {
                let place = |nth: usize, from: usize, precinct: u32, step: usize, first: usize| {
                    // The first one may begin before the tile does.
                    if nth == 0 && (from >> precinct) << precinct != from { return first as u32; }
                    ((((from >> precinct) + nth) << precinct << (levels - r)).saturating_mul(step)).min(u32::MAX as usize) as u32
                };
                for nth in 0..half.precincts.len() {
                    let (x, y) = (nth % half.grid.0, nth / half.grid.0);
                    all.push((r as u32, c as u32, nth as u32, place(y, half.area[1], half.precinct.1, step.1, corner.1), place(x, half.area[0], half.precinct.0, step.0, corner.0)));
                }
            }
        }
        match change.order { 0 | 1 => {} 2 => all.sort_by_key(|&(r, c, p, y, x)| (r, y, x, c, p)), 3 => all.sort_by_key(|&(r, c, p, y, x)| (y, x, c, r, p)), 4 => all.sort_by_key(|&(r, c, p, y, x)| (c, y, x, r, p)), _ => return None }
        if change.order < 2 { all.sort_by_key(|&(r, c, p, _, _)| (r, c, p)); }
        let layers = change.layers.min(ways.layers);
        let mut one = |layer: usize, &(r, c, p, _, _): &(u32, u32, u32, u32, u32)| -> Option<()> {
            let precinct = &mut colours[c as usize][r as usize].precincts[p as usize];
            // Those of before a change are not told again.
            if precinct.layers != layer { return Some(()); }
            precinct.layers += 1;
            packet(precinct, layer as u32, ways.colours[c as usize].style, &part.bodies, &mut from)
        };
        match change.order {
            0 => for layer in 0..layers { for item in &all { one(layer, item)?; } },
            1 => for same in all.chunk_by(|a, b| a.0 == b.0) { for layer in 0..layers { for item in same { one(layer, item)?; } } },
            _ => for item in &all { for layer in 0..layers { one(layer, item)?; } },
        }
    }
    Some(())
}

fn packet(precinct: &mut Precinct, layer: u32, style: u8, bodies: &[&[u8]], from: &mut (usize, usize)) -> Option<()> {
    while from.1 >= bodies.get(from.0)?.len() { *from = (from.0 + 1, 0); }
    let data = bodies[from.0];
    if data[from.1..].starts_with(&[0xFF, 0x91]) { from.1 += 6; }
    let mut bits = Head { data, at: from.1, byte: 0, left: 0 };
    let mut found: Vec<(usize, usize, u32, u32, bool)> = Vec::new();
    if bits.bit()? == 1 {
        for (g, group) in precinct.groups.iter_mut().enumerate() {
            for (i, block) in group.blocks.iter_mut().enumerate() {
                let (x, y) = (i % group.grid.0, i / group.grid.0);
                let here = if block.seen { bits.bit()? == 1 } else { group.seen.below(x, y, layer + 1, &mut bits)? };
                if !here { continue; }
                if !block.seen {
                    block.seen = true;
                    while !group.empty.below(x, y, block.empty + 1, &mut bits)? { block.empty += 1; if block.empty > 64 { return None; } }
                }
                let mut passes = if bits.bit()? == 0 { 1 } else if bits.bit()? == 0 { 2 } else { match bits.bits(2)? { 3 => match bits.bits(5)? { 31 => 37 + bits.bits(7)?, n => 6 + n }, n => 3 + n } };
                while bits.bit()? == 1 { block.long += 1; }
                while passes > 0 {
                    let fresh = block.room == 0;
                    if fresh { block.room = if style & ENDED != 0 { 1 } else if style & BYPASS == 0 { u32::MAX } else if block.passes < 10 { 10 } else if (block.passes - 10) % 3 == 0 { 2 } else { 1 }; }
                    let own = passes.min(block.room);
                    let long = block.long + own.ilog2();
                    if long > 31 { return None; }
                    found.push((g, i, bits.bits(long)?, own, fresh));
                    block.passes += own;
                    block.room -= own;
                    passes -= own;
                }
            }
        }
    }
    let mut at = bits.end();
    if data.get(at..).is_some_and(|rest| rest.starts_with(&[0xFF, 0x92])) { at += 2; }
    for (g, i, long, passes, fresh) in found {
        let own = (long as usize).min(data.len().saturating_sub(at));
        precinct.groups[g].blocks[i].pieces.push((from.0 as u16, at as u32, own as u32, passes as u16, fresh));
        at += own;
        // One cut off is read as far as it goes.
        if own < long as usize { from.1 = data.len(); return None; }
    }
    from.1 = at;
    Some(())
}

/// The numbers of a colour of a tile, with so many bits of parts, and where they are on the picture.
struct Wave { wide: usize, at: (usize, usize), part: u32, numbers: Vec<i32> }

fn wave(halves: &[Half], way: &Way, one: &Colour, less: u32, bodies: &[&[u8]], wanted: &dyn Fn() -> bool) -> Result<Wave, &'static str> {
    let shown = &halves[..halves.len() - less as usize];
    let last = shown.last().ok_or(DAMAGED)?;
    let (wide, high) = (last.area[2] - last.area[0], last.area[3] - last.area[1]);
    let part = if way.exact { 0 } else { 26u32.saturating_sub(one.bits).min(13) };
    let mut numbers = alloc::vec![0i32; wide * high];
    let mut coder = Coder::default();
    let mut asked = 0;
    for half in shown {
        for precinct in &half.precincts {
            for (group, band) in precinct.groups.iter().zip(&half.bands) {
                // Of the waves that are not exact a step is worth (2048 + m) / 2048 of a power of two (E.1.1); a number has a bit of parts.
                let gain = [0, 1, 1, 2][band.kind];
                let power = one.bits as i32 + gain - band.step.0 as i32 - 12 + part as i32;
                for block in &group.blocks {
                    if block.passes == 0 { continue; }
                    asked += 1;
                    if asked % 64 == 0 && !wanted() { return Err(super::picture::STOPPED); }
                    let [x0, y0, x1, y1] = block.area.map(|n| n as usize);
                    let size = (x1 - x0, y1 - y0);
                    if !coder.block(block, band, way, size, bodies) { continue; }
                    let (x, y) = (x0 - band.area[0] + band.at.0, y0 - band.area[1] + band.at.1);
                    for (row, line) in coder.numbers.chunks_exact(size.0).enumerate() {
                        let to = &mut numbers[(y + row) * wide + x..][..size.0];
                        if way.exact { for (to, &n) in to.iter_mut().zip(line) { *to = n / 2; } } else {
                            let by = 2048 + band.step.1 as i64;
                            if power >= 0 { for (to, &n) in to.iter_mut().zip(line) { *to = ((n as i64 * by) << power.min(20)) as i32; } } else { for (to, &n) in to.iter_mut().zip(line) { *to = (n as i64 * by >> (-power).min(63)) as i32; } }
                        }
                    }
                }
            }
        }
    }
    // Each half with what it lacks gives the next one.
    let mut line = Vec::new();
    for two in shown.windows(2) {
        let (low, own) = (&two[0].area, &two[1].area);
        let (w, h) = (own[2] - own[0], own[3] - own[1]);
        let (lw, lh) = (low[2] - low[0], low[3] - low[1]);
        if w == 0 || h == 0 { continue; }
        line.resize(w.max(h * GROUP), 0);
        for y in 0..h {
            let row = &mut numbers[y * wide..][..w];
            let first = own[0] & 1;
            for (i, &n) in row[..lw].iter().enumerate() { line[2 * i + first] = n; }
            for (i, &n) in row[lw..].iter().enumerate() { line[2 * i + 1 - first] = n; }
            joined::<1>(&mut line[..w], first, way.exact);
            row.copy_from_slice(&line[..w]);
        }
        let first = own[1] & 1;
        for x in (0..w).step_by(GROUP) {
            let count = GROUP.min(w - x);
            for y in 0..h {
                let to = if y < lh { 2 * y + first } else { 2 * (y - lh) + 1 - first };
                line[to * GROUP..][..count].copy_from_slice(&numbers[y * wide + x..][..count]);
            }
            joined::<GROUP>(&mut line[..h * GROUP], first, way.exact);
            for y in 0..h { numbers[y * wide + x..][..count].copy_from_slice(&line[y * GROUP..][..count]); }
        }
    }
    Ok(Wave { wide, at: (last.area[0], last.area[1]), part, numbers })
}

/// Columns gone through at once.
const GROUP: usize = 16;

// Adds to every other line `by` of the two beside it: at an end the one beside it counts twice (F.3).
fn lift<const G: usize>(line: &mut [i32], from: usize, by: impl Fn(i32, i32, i32) -> i32) {
    let count = line.len() / G;
    for i in (from..count).step_by(2) {
        let (before, after) = (if i > 0 { i - 1 } else { i + 1 }, if i + 1 < count { i + 1 } else { i - 1 });
        for g in 0..G { line[i * G + g] = by(line[i * G + g], line[before * G + g], line[after * G + g]); }
    }
}

// Makes a line of its smooth half and what differs from it, set in turn; `first`: the smooth ones begin at the second place.
fn joined<const G: usize>(line: &mut [i32], first: usize, exact: bool) {
    if line.len() == G { if first == 1 { for n in line { *n >>= 1; } } return; }
    if exact {
        lift::<G>(line, first, |n, a, b| n.wrapping_sub(a.wrapping_add(b).wrapping_add(2) >> 2));
        lift::<G>(line, 1 - first, |n, a, b| n.wrapping_add(a.wrapping_add(b) >> 1));
        return;
    }
    let by = |n: i32, k: i64| (n as i64 * k + (1 << 17) >> 18) as i32;
    // K and 1 / K, then the steps back (F.3.8.2), of 2 to the 18th.
    for (i, own) in line.chunks_exact_mut(G).enumerate() { let k = if i % 2 == first { 322_483 } else { 213_095 }; for n in own { *n = by(*n, k); } }
    for (from, k) in [(first, 116_263), (1 - first, 231_450), (first, -13_888), (1 - first, -415_796)] { lift::<G>(line, from, |n, a, b| n.wrapping_sub(by(a.wrapping_add(b), k))); }
}

// What is known around a number: which of its neighbours are not 0, the signs of the four next to it, and of itself.
const NORTH: u16 = 1 << 4;
const EAST: u16 = 1 << 5;
const SOUTH: u16 = 1 << 6;
const WEST: u16 = 1 << 7;
const AROUND: u16 = 0xFF;
const MINUS: u32 = 4;
const SEEN: u16 = 1 << 12;
const AGAIN: u16 = 1 << 13;
const GONE: u16 = 1 << 14;
/// All of the row below.
const BELOW: u16 = SOUTH | 1 << 1 | 1 << 2 | SOUTH << MINUS;

/// Which of the first nine states goes before a number, by the kind of the band and what is around it (Table D.1).
static AMONG: [[u8; 256]; 4] = {
    let mut all = [[0; 256]; 4];
    let mut kind = 0;
    while kind < 4 {
        let mut n = 0;
        while n < 256usize {
            let (d, mut h, mut v) = ((n & 15).count_ones() as u8, (n >> 5 & 1) as u8 + (n >> 7 & 1) as u8, (n >> 4 & 1) as u8 + (n >> 6 & 1) as u8);
            if kind == 1 { let turned = h; h = v; v = turned; }
            all[kind][n] = if kind == 3 {
                let both = h + v;
                if d > 2 { 8 } else if d == 2 { if both > 0 { 7 } else { 6 } } else if d == 1 { if both > 1 { 5 } else { 3 + both } } else if both > 1 { 2 } else { both }
            } else if h == 2 { 8 } else if h == 1 { if v > 0 { 7 } else if d > 0 { 6 } else { 5 } } else if v > 0 { 2 + v } else if d > 1 { 2 } else { d };
            n += 1;
        }
        kind += 1;
    }
    all
};

/// Where bits come from: the decoder, or the file as it is.
enum Source<'a> { Mq(Mq<'a>), Plain(Head<'a>) }

/// Reads blocks (Annex D). A number has a bit of parts, so that one not told to its end is in the middle of what it may be.
#[derive(Default)]
struct Coder { numbers: Vec<i32>, around: Vec<u16>, states: [u8; 19], data: Vec<u8>, wide: usize, high: usize, kind: usize, causal: bool }

impl Coder {
    fn reset(&mut self) { self.states = [0; 19]; self.states[0] = 4 * 2; self.states[17] = 3 * 2; self.states[18] = 46 * 2; }

    fn block(&mut self, block: &Block, band: &Band, way: &Way, size: (usize, usize), bodies: &[&[u8]]) -> bool {
        (self.wide, self.high, self.kind, self.causal) = (size.0, size.1, band.kind, way.style & CAUSAL != 0);
        self.numbers.clear();
        self.numbers.resize(size.0 * size.1, 0);
        self.around.clear();
        self.around.resize((size.0 + 2) * (size.1 + 2), 0);
        self.reset();
        // Planes of bits, the highest first; those that are all 0 are not told.
        let planes = band.planes + way.lifted;
        if planes == 0 || planes - 1 <= block.empty { return false; }
        let top = planes - 1 - block.empty;
        if top > 30 { return false; }
        let mut data = core::mem::take(&mut self.data);
        let (mut pass, mut i) = (0u32, 0);
        'all: while i < block.pieces.len() {
            let end = block.pieces[i + 1..].iter().position(|one| one.4).map_or(block.pieces.len(), |n| i + 1 + n);
            data.clear();
            let mut count = 0;
            for &(body, at, long, passes, _) in &block.pieces[i..end] { data.extend_from_slice(&bodies[body as usize][at as usize..][..long as usize]); count += passes as u32; }
            i = end;
            let plain = way.style & BYPASS != 0 && pass >= 10 && (pass + 2) % 3 != 2;
            let mut source = if plain { Source::Plain(Head { data: &data, at: 0, byte: 0, left: 0 }) } else { Source::Mq(Mq::new(&data)) };
            for _ in 0..count {
                let down = (pass + 2) / 3;
                if down >= top { break 'all; }
                let plane = top - 1 - down;
                match (pass + 2) % 3 { 0 => self.beside(&mut source, plane), 1 => self.further(&mut source, plane), _ => { self.rest(&mut source, plane); if way.style & MARKED != 0 { for _ in 0..4 { self.even(&mut source); } } } }
                if way.style & RESET != 0 { self.reset(); }
                pass += 1;
            }
        }
        self.data = data;
        if way.lifted > 0 {
            // What was lifted above all else is put back (H.1).
            let high = 2i64 << way.lifted;
            for n in &mut self.numbers { if (*n as i64).abs() >= high { *n = if way.lifted > 30 { 0 } else { n.signum() * (n.abs() >> way.lifted) }; } }
        }
        true
    }

    #[inline(always)]
    fn bit(&mut self, source: &mut Source, state: usize) -> u32 { match source { Source::Mq(mq) => mq.bit(&mut self.states[state]), Source::Plain(bits) => bits.bit().unwrap_or(0) } }
    fn even(&mut self, source: &mut Source) -> u32 { self.bit(source, 18) }

    // The place of a number among those with a margin around them, and what is known around it.
    #[inline(always)]
    fn at(&self, x: usize, y: usize) -> usize { (y + 1) * (self.wide + 2) + x + 1 }
    #[inline(always)]
    fn around(&self, at: usize, y: usize) -> u16 { let own = self.around[at]; if self.causal && y % 4 == 3 { own & !BELOW } else { own } }

    // A number that is not 0 any more: its sign, by those of the four beside it (D.3.2).
    #[inline(always)]
    fn found(&mut self, source: &mut Source, at: usize, place: usize, around: u16, plane: u32) {
        let minus = if let Source::Plain(bits) = source { bits.bit().unwrap_or(0) == 1 } else {
            let of = |side: u16| if around & side == 0 { 0 } else if around & side << MINUS != 0 { -1 } else { 1 };
            let (h, v) = ((of(EAST) + of(WEST)).clamp(-1, 1), (of(NORTH) + of(SOUTH)).clamp(-1, 1));
            let (state, turned) = match (h, v) { (1, 1) => (13, 0), (1, 0) => (12, 0), (1, _) => (11, 0), (0, 1) => (10, 0), (0, 0) => (9, 0), (0, _) => (10, 1), (_, 1) => (11, 1), (_, 0) => (12, 1), _ => (13, 1) };
            self.bit(source, state) ^ turned == 1
        };
        let worth = 3i32 << plane;
        self.numbers[place] = if minus { -worth } else { worth };
        let line = self.wide + 2;
        let sign = |side: u16| if minus { side | side << MINUS } else { side };
        self.around[at] |= SEEN;
        self.around[at - line] |= sign(SOUTH);
        self.around[at + line] |= sign(NORTH);
        self.around[at - 1] |= sign(EAST);
        self.around[at + 1] |= sign(WEST);
        self.around[at - line - 1] |= 1 << 1;
        self.around[at - line + 1] |= 1 << 2;
        self.around[at + line - 1] |= 1 << 0;
        self.around[at + line + 1] |= 1 << 3;
    }

    // The numbers that are still 0 and have neighbours that are not (D.3.1).
    fn beside(&mut self, source: &mut Source, plane: u32) {
        for stripe in (0..self.high).step_by(4) { for x in 0..self.wide { for y in stripe..(stripe + 4).min(self.high) {
            let at = self.at(x, y);
            let around = self.around(at, y);
            if around & SEEN != 0 || around & AROUND == 0 { continue; }
            if self.bit(source, AMONG[self.kind][(around & AROUND) as usize] as usize) == 1 { self.found(source, at, y * self.wide + x, around, plane); }
            self.around[at] |= GONE;
        } } }
    }

    // The next bit of those that are not 0 (D.3.3).
    fn further(&mut self, source: &mut Source, plane: u32) {
        for stripe in (0..self.high).step_by(4) { for x in 0..self.wide { for y in stripe..(stripe + 4).min(self.high) {
            let at = self.at(x, y);
            let around = self.around(at, y);
            if around & (SEEN | GONE) != SEEN { continue; }
            let state = if around & AGAIN != 0 { 16 } else if around & AROUND != 0 { 15 } else { 14 };
            let bit = self.bit(source, state);
            let own = &mut self.numbers[y * self.wide + x];
            let by = if (bit == 1) == (*own > 0) { 1 << plane } else { -(1 << plane) };
            *own += by;
            self.around[at] |= AGAIN;
        } } }
    }

    // All the others; four of them that have nothing around are told by one bit (D.3.4).
    fn rest(&mut self, source: &mut Source, plane: u32) {
        for stripe in (0..self.high).step_by(4) { for x in 0..self.wide {
            let end = (stripe + 4).min(self.high);
            let mut y = stripe;
            if end - stripe == 4 && (stripe..end).all(|y| self.around(self.at(x, y), y) & (SEEN | GONE | AROUND) == 0) {
                if self.bit(source, 17) == 0 { continue; }
                y += (self.even(source) << 1 | self.even(source)) as usize;
                let at = self.at(x, y);
                self.found(source, at, y * self.wide + x, self.around(at, y), plane);
                y += 1;
            }
            while y < end {
                let at = self.at(x, y);
                let around = self.around(at, y);
                if around & (SEEN | GONE) == 0 && self.bit(source, AMONG[self.kind][(around & AROUND) as usize] as usize) == 1 { self.found(source, at, y * self.wide + x, around, plane); }
                y += 1;
            }
        } }
        for own in &mut self.around { *own &= !GONE; }
    }
}
