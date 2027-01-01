//! Windows' metafiles of 16 bits, WMF: what their records say (MS-WMF), with the head that says how large the picture is, or without.
use super::words::{Type, Words};
use super::{corners, dashes, dib, hatched, moved, rounded, Bytes, Fill, Goes, How, Ink, Mark, Play, Stroke, Thing, MOST};
use crate::outline::{Cap, Join, Matrix, Path};
use crate::raster::Rule;
use alloc::vec::Vec;

const HEAD: usize = 22;
/// Points of a dot where nothing says how large it is: an inch has 96.
const DOT: f64 = 0.75;

fn sized(head: &[u8]) -> bool { head.starts_with(&[0xD7, 0xCD, 0xC6, 0x9A]) }
/// Whether a file's beginning is that of such a picture.
pub fn is(head: &[u8]) -> bool { sized(head) || matches!(head, [1 | 2, 0, 9, 0, 0, 1 | 3, ..]) }

/// The size of a picture in points, and the window that its lengths are in until it says otherwise.
pub struct Frame { pub wide: f64, pub high: f64, window: [f64; 4] }
pub fn frame(data: &[u8]) -> Option<Frame> {
    let b = Bytes(data);
    if sized(data) {
        let [left, top, right, low] = [b.short(6)?, b.short(8)?, b.short(10)?, b.short(12)?];
        let inch = f64::from(b.u16(14)?.max(1));
        return Some(Frame { wide: (right - left).abs() / inch * 72.0, high: (low - top).abs() / inch * 72.0, window: [left, top, right - left, low - top] });
    }
    // The first window that it opens, in dots of a screen.
    let (mut from, mut found) = ((0.0, 0.0), None);
    records(data, &mut |kind, b| {
        match kind { 0x20B => if let Some(at) = pair(b, 6) { from = at; }, 0x20C => { found = pair(b, 6); } _ => {} }
        found.is_none()
    });
    let (wide, high) = found.filter(|(wide, high)| wide.abs() > 1.0 && high.abs() > 1.0)?;
    Some(Frame { wide: wide.abs() * DOT, high: high.abs() * DOT, window: [from.0, from.1, wide, high] })
}

/// The same picture as an EMF, which some programs put into what such a file says to printers: all of it, or its beginning.
pub fn within(data: &[u8]) -> Option<Vec<u8>> {
    let (mut all, mut whole): (Vec<u8>, usize) = (Vec::new(), 0);
    records(data, &mut |kind, b| {
        if kind == 0x626 && b.u16(6) == Some(15) && b.part(10, 4) == Some(b"WMFC") && b.u32(14) == Some(1) {
            if let (Some(long), Some(size)) = (b.u32(32), b.u32(40)) { if let Some(part) = b.part(44, long as usize) { whole = size as usize; if all.len() + part.len() <= whole { all.extend_from_slice(part); } } }
        }
        // It is told before anything else.
        kind == 0x626 || all.is_empty()
    });
    (super::emf::is(&all)).then_some(all)
}

/// Goes through the records for as long as `one` says; whether they ended as they should.
fn records<'a>(data: &'a [u8], one: &mut dyn FnMut(u16, Bytes<'a>) -> bool) -> bool {
    let mut at = 18 + if sized(data) { HEAD } else { 0 };
    while let (Some(long), Some(kind)) = (Bytes(data).u32(at), Bytes(data).u16(at + 4)) {
        if kind == 0 { return true; }
        let long = (long as usize).saturating_mul(2);
        let Some(record) = (if long >= 6 { Bytes(data).part(at, long) } else { None }) else { return false };
        if !one(kind, Bytes(record)) { return true; }
        at += long;
    }
    false
}

/// Two numbers, which are told from the last to the first.
fn pair(b: Bytes, at: usize) -> Option<(f64, f64)> { Some((b.short(at + 2)?, b.short(at)?)) }
/// Left, top, right, bottom.
fn sides(b: Bytes, at: usize) -> Option<[f64; 4]> { let ((right, low), (left, top)) = (pair(b, at)?, pair(b, at + 4)?); Some([left, top, right, low]) }
/// Where something is put, and how wide and how high it is.
fn place(b: Bytes, at: usize) -> Option<[f64; 4]> { let ((wide, high), (x, y)) = (pair(b, at)?, pair(b, at + 4)?); Some([x, y, wide, high]) }
fn points(b: Bytes, at: usize, count: usize) -> Option<Vec<(f64, f64)>> { (0..count).map(|nth| Some((b.short(at + 4 * nth)?, b.short(at + 4 * nth + 2)?))).collect() }

pub fn play(data: &[u8], play: &mut Play) -> Option<()> {
    let frame = frame(data)?;
    play.device = Matrix::scaled(DOT, DOT);
    play.dot = [25.4 / 96.0; 2];
    play.hair = DOT;
    play.now.mode = 8;
    play.now.window = frame.window;
    play.now.view = [0.0, 0.0, frame.wide / DOT, frame.high / DOT];
    let (mut whole, mut room) = (true, true);
    let ended = records(data, &mut |kind, b| { if one(kind, b, play).is_none() { whole = false; } room = play.room >= 0; room });
    play.whole &= whole && room && ended;
    Some(())
}

/// What a picture makes is found by the first number that is free.
fn put(play: &mut Play, thing: Thing) { let at = play.things.iter().position(Option::is_none).unwrap_or(play.things.len()); play.put(at, thing); }

fn one(kind: u16, b: Bytes, play: &mut Play) -> Option<()> {
    match kind {
        0x01E => play.save(),
        0x127 => play.restore(i32::from(b.i16(6)?)),
        0x102 => play.now.solid = b.u16(6)? == 2,
        0x103 => play.now.mode = u32::from(b.u16(6)?),
        0x104 => play.now.over = u32::from(b.u16(6)?),
        0x106 => play.now.even = b.u16(6)? != 2,
        0x12E => play.now.align = u32::from(b.u16(6)?),
        0x201 => play.now.paper = b.colour(6)?,
        0x209 => play.now.ink = b.colour(6)?,
        0x20B => (play.now.window[0], play.now.window[1]) = pair(b, 6)?,
        0x20C => (play.now.window[2], play.now.window[3]) = pair(b, 6)?,
        0x20D => (play.now.view[0], play.now.view[1]) = pair(b, 6)?,
        0x20E => (play.now.view[2], play.now.view[3]) = pair(b, 6)?,
        0x20F | 0x211 => { let (x, y) = pair(b, 6)?; let to = if kind == 0x20F { &mut play.now.window } else { &mut play.now.view }; to[0] += x; to[1] += y; }
        0x410 | 0x412 => {
            let (under, over, below, a) = (b.short(6)?, b.short(8)?, b.short(10)?, b.short(12)?);
            if under == 0.0 || below == 0.0 { return None; }
            let to = if kind == 0x410 { &mut play.now.window } else { &mut play.now.view };
            (to[2], to[3]) = (to[2] * a / below, to[3] * over / under);
        }
        0x213 => { let p = pair(b, 6)?; play.on(&[Goes::Line(p)]); }
        0x214 => play.now.at = pair(b, 6)?,
        0x220 => { let (x, y) = pair(b, 6)?; let by = play.all().way(x, y); play.clip_goes(by); }
        0x415 | 0x416 => { let sides = sides(b, 6)?; play.clips_rectangle(sides, kind == 0x415); }
        0x12C => {
            let region = play.things.get(usize::from(b.u16(6)?)).cloned().flatten();
            play.settled();
            play.now.clip = None;
            if let Some(Thing::Region([left, top, right, low])) = region { let mut path = Path::default(); path.rectangle(left, top, right - left, low - top); let path = moved(&path, &play.device); play.clips(path, Rule::NonZero); }
        }
        0x12D => if let Some(thing) = play.things.get(usize::from(b.u16(6)?)).cloned().flatten() { play.select(thing); },
        0x1F0 => if let Some(thing) = play.things.get_mut(usize::from(b.u16(6)?)) { *thing = None; },
        0x2FA => {
            let (style, width, rgb) = (u32::from(b.u16(6)?), b.short(8)?, b.colour(12)?);
            put(play, Thing::Pen((style & 0xF != 5).then(|| Stroke { width: width.abs(), fixed: false, rgb, dashes: dashes(style), cap: Cap::Round, join: Join::Round })));
        }
        0x2FB => {
            let byte = |at: usize| b.0.get(at).copied();
            let mut font = Type { height: b.short(6)?, width: b.short(8)?, turn: b.short(10)? / 10.0, weight: u32::from(b.u16(14)?), slanted: byte(16)? != 0, under: byte(17)? != 0, struck: byte(18)? != 0, charset: byte(19)?, pitch: byte(23)?, ..Type::default() };
            font.name = b.0[24..].iter().take_while(|&&byte| byte != 0).take(32).map(|&byte| byte as char).collect();
            put(play, Thing::Font(font));
        }
        0x2FC => { let (style, rgb) = (b.u16(6)?, b.colour(8)?); put(play, Thing::Brush(match style { 0 => Fill::Solid(rgb), 2 => Fill::Solid(hatched(rgb, play.now.paper)), _ => Fill::None })); }
        0x142 => { let dots = play.read(b.0.get(10..)?, None, None, false, b.u16(8)? == 1, false); put(play, Thing::Brush(dots.map_or(Fill::None, |dots| Fill::Solid(dib::mean(&dots))))); }
        // What is made has its number even if nothing here can use it.
        0x0F7 | 0x1F9 => { put(play, Thing::Other); if kind == 0x1F9 { return None; } }
        0x6FF => { let sides = [b.short(18)?, b.short(20)?, b.short(22)?, b.short(24)?]; put(play, Thing::Region(sides)); }
        0x324 | 0x325 => { let p = points(b, 8, usize::from(b.u16(6)?))?; play.shape(&corners(&p, kind == 0x324), kind == 0x324); }
        0x538 => {
            let parts = usize::from(b.u16(6)?);
            let (mut path, mut from) = (Path::default(), 8 + 2 * parts);
            for nth in 0..parts { let count = usize::from(b.u16(8 + 2 * nth)?); path.steps.extend(corners(&points(b, from, count)?, true).steps); from += 4 * count; if path.steps.len() > MOST { return None; } }
            play.shape(&path, true);
        }
        0x418 => { let [left, top, right, low] = sides(b, 6)?; let side = (right.max(left), (top + low) / 2.0); let path = play.arc([left, top, right, low], side, side, 1); play.shape(&path, true); }
        0x41B => { let [left, top, right, low] = sides(b, 6)?; let mut path = Path::default(); path.rectangle(left, top, right - left, low - top); play.shape(&path, true); }
        0x61C => { let (wide, high) = pair(b, 6)?; play.shape(&rounded(sides(b, 10)?, wide, high), true); }
        0x817 | 0x81A | 0x830 => { let (to, from) = (pair(b, 6)?, pair(b, 10)?); let path = play.arc(sides(b, 14)?, from, to, match kind { 0x817 => 0, 0x830 => 1, _ => 2 }); play.shape(&path, kind != 0x817); }
        0x41F => { let (rgb, (x, y)) = (b.colour(6)?, pair(b, 10)?); let mut path = Path::default(); path.rectangle(x, y, 1.0, 1.0); let path = moved(&path, &play.all()); play.settled(); play.puts(Mark::Ground { path, rule: Rule::NonZero, ink: Ink { rgb, how: How::Over } }); }
        0x521 => {
            let count = usize::from(b.u16(6)?);
            let (text, at) = (play.now.font.letters(b.part(8, count)?), pair(b, 8 + count.next_multiple_of(2))?);
            play.words(&Words { text: &text, steps: None, at, place: [0.0; 4], filled: false, held: false });
        }
        0xA32 => {
            let (at, count, how) = (pair(b, 6)?, usize::from(b.u16(10)?), b.u16(12)?);
            let (place, from) = if how & 6 != 0 { ([b.short(14)?, b.short(16)?, b.short(18)?, b.short(20)?], 22) } else { ([0.0; 4], 14) };
            let text = play.now.font.letters(b.part(from, count)?);
            let steps = from + count.next_multiple_of(2);
            let steps: Option<Vec<f64>> = (0..count).map(|nth| b.short(steps + 2 * nth)).collect();
            play.words(&Words { text: &text, steps: steps.as_deref(), at, place, filled: how & 2 != 0, held: how & 4 != 0 });
        }
        0x61D => play.block(b.u32(6)?, place(b, 10)?),
        0x940 | 0xB41 => {
            let how = b.u32(6)?;
            let ((x, y), (wide, high)) = if kind == 0x940 { (pair(b, 10)?, pair(b, 14)?) } else { (pair(b, 14)?, pair(b, 10)?) };
            let from = if kind == 0x940 { 14 } else { 18 };
            // Without a bitmap there is a number more, which says nothing.
            if b.0.len() == 2 * (usize::from(kind >> 8) + 3) { play.block(how, place(b, from + 2)?); return Some(()); }
            let dots = play.read(b.0.get(from + 8..)?, None, Some([x as i32, y as i32, wide as i32, high as i32]), false, false, false)?;
            play.dots(how, place(b, from)?, dots);
        }
        0xF43 => {
            let (how, numbers, (wide, high), (x, y)) = (b.u32(6)?, b.u16(10)? == 1, pair(b, 12)?, pair(b, 16)?);
            let to = place(b, 20)?;
            if b.0.len() <= 28 { play.block(how, to); return Some(()); }
            let dots = play.read(b.0.get(28..)?, None, Some([x as i32, y as i32, wide as i32, high as i32]), true, numbers, false)?;
            play.dots(how, to, dots);
        }
        0xD33 => {
            let (numbers, (x, y), to) = (b.u16(6)? == 1, pair(b, 12)?, place(b, 16)?);
            let dots = play.read(b.0.get(24..)?, None, Some([x as i32, y as i32, to[2] as i32, to[3] as i32]), true, numbers, false)?;
            play.dots(0xCC_0020, to, dots);
        }
        // What is said to a printer, how the blanks of a line are, and palettes.
        0x626 | 0x035 | 0x037 | 0x105 | 0x107 | 0x108 | 0x139 | 0x149 | 0x20A | 0x231 | 0x234 | 0x436 => {}
        _ => return None,
    }
    Some(())
}
