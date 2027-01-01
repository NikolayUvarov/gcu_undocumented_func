//! Windows' metafiles of 32 bits, EMF: what their records say (MS-EMF). What is written beside them for EMF+ (GDI+) is passed by: a file that
//! has it has the same picture in these records too, unless it says otherwise.
use super::words::{Type, Words};
use super::{corners, dashes, dib, hatched, moved, rounded, Bytes, Fill, Goes, How, Ink, Mark, Play, Stroke, Thing, MILLIMETRE, MOST, SEEN};
use crate::outline::{Cap, Join, Matrix, Path};
use crate::raster::Rule;
use alloc::vec::Vec;

/// Whether a file's beginning is that of such a picture.
pub fn is(head: &[u8]) -> bool { head.starts_with(&[1, 0, 0, 0]) && head.get(40..44) == Some(b" EMF") }

/// The size of a picture in points, where its corner is on the device, and how large a dot of that is in millimetres.
pub struct Frame { pub wide: f64, pub high: f64, left: f64, top: f64, dot: [f64; 2] }
pub fn frame(data: &[u8]) -> Option<Frame> {
    let b = Bytes(data);
    let [left, top, right, low] = [b.number(24)?, b.number(28)?, b.number(32)?, b.number(36)?].map(|n| n / 100.0 * MILLIMETRE);
    let (across, down, wide, high) = (b.number(72)?, b.number(76)?, b.number(80)?, b.number(84)?);
    // A device that says nothing of itself has the dots that Windows gives a screen.
    let dot = |long: f64, count: f64| if long > 0.0 && count > 0.0 { long / count } else { 25.4 / 96.0 };
    let dot = [dot(wide, across), dot(high, down)];
    if right > left && low > top { return Some(Frame { wide: right - left, high: low - top, left, top, dot }); }
    // No frame: what is drawn.
    let [left, top, right, low] = [b.number(8)? * dot[0], b.number(12)? * dot[1], (b.number(16)? + 1.0) * dot[0], (b.number(20)? + 1.0) * dot[1]].map(|n| n * MILLIMETRE);
    Some(Frame { wide: right - left, high: low - top, left, top, dot })
}

/// A record's points: `short`, each in two bytes.
fn points(b: Bytes, at: usize, count: usize, short: bool) -> Option<Vec<(f64, f64)>> {
    let size = if short { 4 } else { 8 };
    if count > MOST || b.0.len() < at.checked_add(count.checked_mul(size)?)? { return None; }
    (0..count).map(|nth| { let at = at + nth * size; if short { Some((b.short(at)?, b.short(at + 2)?)) } else { Some((b.number(at)?, b.number(at + 4)?)) } }).collect()
}
fn pair(b: Bytes, at: usize) -> Option<(f64, f64)> { Some((b.number(at)?, b.number(at + 4)?)) }
fn sides(b: Bytes, at: usize) -> Option<[f64; 4]> { Some([b.number(at)?, b.number(at + 4)?, b.number(at + 8)?, b.number(at + 12)?]) }
fn matrix(b: Bytes, at: usize) -> Option<Matrix> { Some(Matrix([b.real(at)?, b.real(at + 4)?, b.real(at + 8)?, b.real(at + 12)?, b.real(at + 16)?, b.real(at + 20)?])) }
/// Curves, each of three points.
fn curves(points: &[(f64, f64)]) -> Vec<Goes> { points.chunks_exact(3).map(|p| Goes::Curve(p[0], p[1], p[2])).collect() }
fn lines(points: &[(f64, f64)]) -> Vec<Goes> { points.iter().map(|&p| Goes::Line(p)).collect() }
/// Types of points, as they are told for a line that has moves and curves in it.
fn drawn(points: &[(f64, f64)], kinds: &[u8], from: (f64, f64)) -> Path {
    let mut path = Path::default();
    path.move_to(from.0, from.1);
    let mut nth = 0;
    while nth < points.len().min(kinds.len()) {
        let (x, y) = points[nth];
        let mut last = nth;
        match kinds[nth] & 6 {
            6 => path.move_to(x, y),
            2 => path.line_to(x, y),
            4 if nth + 2 < points.len().min(kinds.len()) => { last = nth + 2; let (p, q) = (points[nth + 1], points[last]); path.curve_to([x, y, p.0, p.1, q.0, q.1]); }
            _ => {}
        }
        if kinds[last] & 1 != 0 { path.close(); }
        nth = last + 1;
    }
    path
}
/// The rectangles of a region, in dots of the device.
fn region(b: Bytes, at: usize, long: usize) -> Option<Path> {
    let data = Bytes(b.part(at, long)?);
    let (head, count) = (data.u32(0)? as usize, data.u32(8)? as usize);
    if count > MOST / 5 { return None; }
    let mut path = Path::default();
    for nth in 0..count { let [left, top, right, low] = sides(data, head.checked_add(16 * nth)?)?; path.rectangle(left, top, right - left, low - top); }
    Some(path)
}
/// A bitmap that a record has: where its head and its rows are, and how long they are, is told from `at` on.
struct Bitmap<'a> { about: &'a [u8], rows: &'a [u8] }
fn bitmap<'a>(b: Bytes<'a>, at: usize) -> Option<Bitmap<'a>> {
    let [head, long, rows, count] = [b.u32(at)? as usize, b.u32(at + 4)? as usize, b.u32(at + 8)? as usize, b.u32(at + 12)? as usize];
    if long == 0 { return None; }
    // Of one that is cut short what is there.
    Some(Bitmap { about: b.part(head, long)?, rows: b.0.get(rows..)?.get(..count).unwrap_or(&b.0[rows..]) })
}

pub fn play(data: &[u8], play: &mut Play) -> Option<()> {
    let frame = frame(data)?;
    play.dot = frame.dot;
    play.device = Matrix([frame.dot[0] * MILLIMETRE, 0.0, 0.0, frame.dot[1] * MILLIMETRE, -frame.left, -frame.top]);
    play.hair = play.device.scale();
    play.screen = [Bytes(data).number(72)?.max(1.0), Bytes(data).number(76)?.max(1.0)];
    let mut at = 0usize;
    // GDI+ said that its records are all there is.
    let (mut alone, mut ended) = (false, false);
    while let (Some(kind), Some(long)) = (Bytes(data).u32(at), Bytes(data).u32(at + 4)) {
        let long = long as usize;
        let Some(record) = (if long >= 8 { Bytes(data).part(at, long) } else { None }) else { break };
        if kind == 14 { ended = true; break; }
        if play.room < 0 { break; }
        if kind == 70 && record.get(12..16) == Some(b"EMF+") { alone |= Bytes(record).u16(16) == Some(0x4001) && Bytes(record).u16(18).is_some_and(|flags| flags & 1 == 0); }
        // One that is too short is passed by.
        else if one(kind, Bytes(record), play).is_none() { play.whole = false; }
        at += long;
    }
    play.whole &= ended && !alone;
    Some(())
}

fn one(kind: u32, b: Bytes, play: &mut Play) -> Option<()> {
    match kind {
        // Curves, polygons and lines, with long points and with short ones.
        2 | 85 => { let p = points(b, 28, b.u32(24)? as usize, kind == 85)?; if let Some(first) = p.first() { let was = play.now.at; play.now.at = *first; play.path_moves(*first); play.on(&curves(&p[1..])); play.now.at = was; } }
        3 | 86 => { let p = points(b, 28, b.u32(24)? as usize, kind == 86)?; play.shape(&corners(&p, true), true); }
        4 | 87 => { let p = points(b, 28, b.u32(24)? as usize, kind == 87)?; play.shape(&corners(&p, false), false); }
        5 | 88 => { let p = points(b, 28, b.u32(24)? as usize, kind == 88)?; play.on(&curves(&p)); }
        6 | 89 => { let p = points(b, 28, b.u32(24)? as usize, kind == 89)?; play.on(&lines(&p)); }
        7 | 8 | 90 | 91 => {
            let (parts, all, closed) = (b.u32(24)? as usize, b.u32(28)? as usize, matches!(kind, 8 | 91));
            if parts > MOST { return None; }
            let p = points(b, 32 + 4 * parts, all, kind >= 90)?;
            let (mut path, mut from) = (Path::default(), 0usize);
            for nth in 0..parts {
                let count = b.u32(32 + 4 * nth)? as usize;
                let own = p.get(from..from.checked_add(count)?)?;
                path.steps.extend(corners(own, closed).steps);
                from += count;
            }
            play.shape(&path, closed);
        }
        9 => { let (wide, high) = pair(b, 8)?; (play.now.window[2], play.now.window[3]) = (wide, high); }
        10 => { let (x, y) = pair(b, 8)?; (play.now.window[0], play.now.window[1]) = (x, y); }
        11 => { let (wide, high) = pair(b, 8)?; (play.now.view[2], play.now.view[3]) = (wide, high); }
        12 => { let (x, y) = pair(b, 8)?; (play.now.view[0], play.now.view[1]) = (x, y); }
        15 => { let (x, y) = pair(b, 8)?; let ink = Ink { rgb: b.colour(16)?, how: How::Over }; let mut path = Path::default(); path.rectangle(x, y, 1.0, 1.0); let path = moved(&path, &play.all()); play.settled(); play.puts(Mark::Ground { path, rule: Rule::NonZero, ink }); }
        17 => play.measured(b.u32(8)?),
        18 => play.now.solid = b.u32(8)? == 2,
        19 => play.now.even = b.u32(8)? != 2,
        20 => play.now.over = b.u32(8)?,
        22 => play.now.align = b.u32(8)?,
        24 => play.now.ink = b.colour(8)?,
        25 => play.now.paper = b.colour(8)?,
        26 => { let (x, y) = pair(b, 8)?; let by = play.all().way(x, y); play.clip_goes(by); }
        27 => { let p = pair(b, 8)?; play.now.at = p; play.path_moves(p); }
        28 => { play.now.base = play.now.clip.clone(); }
        29 | 30 => { let sides = sides(b, 8)?; play.clips_rectangle(sides, kind == 29); }
        31 | 32 => {
            let [a, over, c, under] = sides(b, 8)?;
            if over == 0.0 || under == 0.0 { return None; }
            let to = if kind == 31 { &mut play.now.view } else { &mut play.now.window };
            (to[2], to[3]) = (to[2] * a / over, to[3] * c / under);
        }
        33 => play.save(),
        34 => play.restore(b.i32(8)?),
        35 => play.now.world = matrix(b, 8)?,
        36 => { let by = matrix(b, 8)?; play.now.world = match b.u32(32)? { 1 => Matrix::SAME, 2 => by.then(&play.now.world), 3 => play.now.world.then(&by), 4 => by, _ => return None }; }
        37 => { let at = b.u32(8)?; let thing = if at & 0x8000_0000 != 0 { stock(at & 0xFF, play) } else { play.things.get(at as usize).cloned().flatten() }; if let Some(thing) = thing { play.select(thing); } }
        38 => {
            let (style, width, rgb) = (b.u32(12)?, b.number(16)?, b.colour(24)?);
            let pen = (style & 0xF != 5).then(|| Stroke { width: width.abs(), fixed: false, rgb, dashes: dashes(style), cap: Cap::Round, join: Join::Round });
            play.put(b.u32(8)? as usize, Thing::Pen(pen));
        }
        39 => { let (style, rgb) = (b.u32(12)?, b.colour(16)?); let fill = match style { 0 => Fill::Solid(rgb), 2 => Fill::Solid(hatched(rgb, play.now.paper)), _ => Fill::None }; play.put(b.u32(8)? as usize, Thing::Brush(fill)); }
        40 => { if let Some(thing) = play.things.get_mut(b.u32(8)? as usize) { *thing = None; } }
        41 => {
            let ((x, y), r, from, by) = (pair(b, 8)?, f64::from(b.u32(16)?), b.real(20)?, b.real(24)?);
            let turn = |degrees: f64| degrees * core::f64::consts::PI / 180.0;
            let mut path = Path::default();
            let start = (x + r * crate::voice::math::cos(turn(from)), y - r * crate::voice::math::sin(turn(from)));
            path.move_to(play.now.at.0, play.now.at.1);
            path.line_to(start.0, start.1);
            path.arc([r, r], turn(-from), turn(-by.clamp(-360.0, 360.0)));
            play.now.at = path.at;
            play.shape(&path, false);
        }
        42 => { let [left, top, right, low] = sides(b, 8)?; let path = play.arc([left, top, right, low], (right.max(left), (top + low) / 2.0), (right.max(left), (top + low) / 2.0), 1); play.shape(&path, true); }
        43 => { let [left, top, right, low] = sides(b, 8)?; let mut path = Path::default(); path.rectangle(left, top, right - left, low - top); play.shape(&path, true); }
        44 => { let (wide, high) = pair(b, 24)?; play.shape(&rounded(sides(b, 8)?, wide, high), true); }
        45..=47 | 55 => {
            let (from, to) = (pair(b, 24)?, pair(b, 32)?);
            let path = play.arc(sides(b, 8)?, from, to, match kind { 46 => 1, 47 => 2, _ => 0 });
            if kind != 55 { play.shape(&path, kind != 45); } else {
                // A line to where it begins, and on along it.
                let end = path.at;
                let mut all = Path::default();
                all.move_to(play.now.at.0, play.now.at.1);
                all.steps.extend(path.steps.iter().map(|step| match *step { crate::outline::Step::Move(x, y) => crate::outline::Step::Line(x, y), step => step }));
                all.at = end;
                play.now.at = end;
                play.shape(&all, false);
            }
        }
        54 => { let p = pair(b, 8)?; play.on(&[Goes::Line(p)]); }
        56 | 92 => {
            let count = b.u32(24)? as usize;
            let (p, size) = (points(b, 28, count, kind == 92)?, if kind == 92 { 4 } else { 8 });
            let path = drawn(&p, b.part(28 + size * count, count)?, play.now.at);
            play.now.at = p.last().copied().unwrap_or(play.now.at);
            play.shape(&path, false);
        }
        57 => play.now.clockwise = b.u32(8)? == 2,
        58 => play.now.miter = b.real(8).filter(|n| *n >= 1.0).unwrap_or(f64::from(b.u32(8)?).clamp(1.0, 1000.0)),
        59 => play.path = Some(Path::default()),
        60 => if let Some(path) = play.path.take() { play.made = path; },
        61 => if let Some(path) = &mut play.path { path.close(); },
        62..=64 => { let path = core::mem::take(&mut play.made); if kind != 64 { let rule = play.rule(); play.ground(path.clone(), rule); } if kind != 62 { play.stroke(path); } }
        65 => {}
        67 => {
            let path = core::mem::take(&mut play.made);
            let rule = play.rule();
            match b.u32(8)? { 5 => { play.settled(); play.now.clip = play.now.base.clone(); play.clips(path, rule); } 1 => play.clips(path, rule), 4 => play.clips_out(path, rule), _ => return None }
        }
        68 => { play.path = None; play.made = Path::default(); }
        71..=74 => {
            let (long, from) = (b.u32(24)? as usize, match kind { 71 => 32, 72 => 40, _ => 28 });
            let path = moved(&region(b, from, long)?, &play.device);
            if matches!(kind, 71 | 72) { let brush = play.things.get(b.u32(28)? as usize).cloned().flatten(); let was = play.now.brush.clone(); if let Some(Thing::Brush(brush)) = brush { play.now.brush = brush; } if kind == 71 { play.ground(path, Rule::NonZero); } else { play.whole = false; } play.now.brush = was; }
            else if kind == 73 { play.settled(); play.puts(Mark::Ground { path, rule: Rule::NonZero, ink: Ink { rgb: 0xFF_FFFF, how: How::Turned } }); } else { play.ground(path, Rule::NonZero); }
        }
        75 => {
            let (long, mode) = (b.u32(8)? as usize, b.u32(12)?);
            if long == 0 { play.settled(); if mode == 5 { play.now.clip = play.now.base.clone(); } return Some(()); }
            let path = moved(&region(b, 16, long)?, &play.device);
            match mode { 5 => { play.settled(); play.now.clip = play.now.base.clone(); play.clips(path, Rule::NonZero); } 1 => play.clips(path, Rule::NonZero), 4 => play.clips_out(path, Rule::NonZero), _ => return None }
        }
        76 | 77 | 114 | 116 => {
            let to = { let ((x, y), (wide, high)) = (pair(b, 24)?, pair(b, 32)?); [x, y, wide, high] };
            let how = b.u32(40)?;
            let Some(own) = bitmap(b, 84) else { play.block(how, to); return Some(()); };
            let (wide, high) = if kind == 76 { (to[2] as i32, to[3] as i32) } else { (b.i32(100)?, b.i32(104)?) };
            let part = Some([b.i32(44)?, b.i32(48)?, wide, high]);
            let mut dots = play.read(own.about, Some(own.rows), part, false, b.u32(80)? == 1, kind == 114 && how >> 24 & 1 != 0)?;
            match kind {
                114 => { let all = how >> 16 & 255; if all < 255 { for dot in &mut dots.dots { *dot = (*dot >> 24) * all / 255 << 24 | *dot & 0xFF_FFFF; } } play.dots(SEEN, to, dots); }
                116 => { let clear = b.colour(40)?; for dot in &mut dots.dots { if *dot & 0xFF_FFFF == clear { *dot = 0; } } play.dots(SEEN, to, dots); }
                _ => play.dots(how, to, dots),
            }
        }
        78 | 79 => return None,
        80 => {
            let own = bitmap(b, 48)?;
            let (wide, high) = (b.i32(40)?, b.i32(44)?);
            let dots = play.read(own.about, Some(own.rows), Some([b.i32(32)?, b.i32(36)?, wide, high]), true, b.u32(64)? == 1, false)?;
            // Its dots are those of the device.
            let (x, y) = pair(b, 24)?;
            let back = play.all().then(&play.device.back()?);
            let scale = (super::length(back.0[0], back.0[1]).max(1e-9), super::length(back.0[2], back.0[3]).max(1e-9));
            play.dots(0xCC_0020, [x, y, f64::from(wide) / scale.0, f64::from(high) / scale.1], dots);
        }
        81 => {
            let to = { let ((x, y), (wide, high)) = (pair(b, 24)?, pair(b, 72)?); [x, y, wide, high] };
            let how = b.u32(68)?;
            let Some(own) = bitmap(b, 48) else { play.block(how, to); return Some(()); };
            let dots = play.read(own.about, Some(own.rows), Some([b.i32(32)?, b.i32(36)?, b.i32(40)?, b.i32(44)?]), true, b.u32(64)? == 1, false)?;
            play.dots(how, to, dots);
        }
        82 => {
            let name: Vec<u16> = (0..32).map_while(|nth| b.u16(40 + 2 * nth).filter(|&unit| unit != 0)).collect();
            let byte = |at: usize| b.0.get(at).copied();
            let font = Type { height: b.number(12)?, width: b.number(16)?, turn: b.number(20)? / 10.0, weight: b.u32(28)?, slanted: byte(32)? != 0, under: byte(33)? != 0, struck: byte(34)? != 0, charset: byte(35)?, pitch: byte(39)?, name: char::decode_utf16(name).map(|ch| ch.unwrap_or('\u{FFFD}')).collect() };
            play.put(b.u32(8)? as usize, Thing::Font(font));
        }
        83 | 84 => text(b, 36, kind == 84, play)?,
        96 | 97 => for nth in 0..(b.u32(36)? as usize).min(MOST) { text(b, 40 + 40 * nth, kind == 97, play)?; },
        108 => {
            let (at, count, how) = (pair(b, 8)?, b.u32(16)? as usize, b.u32(20)?);
            let (place, from) = if how & 0x100 == 0 { (sides(b, 36)?, 52) } else { ([0.0; 4], 36) };
            let text: Vec<char> = if how & 0x200 != 0 { b.part(from, count)?.iter().map(|&byte| byte as char).collect() } else { wide(b.part(from, count.checked_mul(2)?)?) };
            play.words(&Words { text: &text, steps: None, at, place, filled: how & 2 != 0, held: how & 4 != 0 });
        }
        93 | 94 => { let own = bitmap(b, 16)?; let dots = play.read(own.about, Some(own.rows), None, false, b.u32(12)? == 1, false)?; play.put(b.u32(8)? as usize, Thing::Brush(Fill::Solid(dib::mean(&dots)))); }
        95 => {
            let (style, width, brush, rgb) = (b.u32(28)?, f64::from(b.u32(32)?), b.u32(36)?, b.colour(40)?);
            // Widths of the picture's own, or dots of the device.
            let fixed = style & 0xF_0000 == 0;
            let dashes = if style & 0xF == 7 { let count = b.u32(48)? as usize; let unit = if width > 0.0 { width } else { 1.0 }; (0..count.min(32)).map_while(|nth| b.u32(52 + 4 * nth)).map(|n| f64::from(n) / unit).collect() } else { dashes(style) };
            let cap = match style & 0xF00 { 0x100 => Cap::Square, 0x200 => Cap::Butt, _ => Cap::Round };
            let join = match style & 0xF000 { 0x1000 => Join::Bevel, 0x2000 => Join::Miter, _ => Join::Round };
            let rgb = match brush { 2 => hatched(rgb, play.now.paper), 3 | 5 | 6 | 7 | 8 => match bitmap(b, 12).and_then(|own| play.read(own.about, Some(own.rows), None, false, false, false)) { Some(dots) => dib::mean(&dots), None => rgb }, _ => rgb };
            play.put(b.u32(8)? as usize, Thing::Pen((style & 0xF != 5 && brush != 1).then_some(Stroke { width, fixed, rgb, dashes, cap, join })));
        }
        118 => gradient(b, play)?,
        // Who made it, what a screen is to do with colours and with dots that are stretched, and palettes.
        1 | 13 | 16 | 21 | 23 | 48..=52 | 69 | 70 | 98..=101 | 111..=113 | 115 | 119 | 121 | 122 => { if kind == 49 { play.put(b.u32(8)? as usize, Thing::Other); } }
        _ => return None,
    }
    Some(())
}

fn wide(bytes: &[u8]) -> Vec<char> { char::decode_utf16(bytes.chunks_exact(2).map(|two| u16::from_le_bytes([two[0], two[1]]))).map(|ch| ch.unwrap_or('\u{FFFD}')).collect() }

/// A line of words: where it stands, how many characters it has and where they are, what is done to its place, and how far each goes on.
fn text(b: Bytes, at: usize, long: bool, play: &mut Play) -> Option<()> {
    let (place, count, from, how) = (pair(b, at)?, b.u32(at + 8)? as usize, b.u32(at + 12)? as usize, b.u32(at + 16)?);
    let (sides, steps) = (sides(b, at + 20)?, b.u32(at + 36)? as usize);
    if count > MOST { return None; }
    // Numbers of the letters in a font that is not here.
    if how & 0x10 != 0 { return None; }
    let bytes = if count == 0 { &[][..] } else { b.part(from, count * if long { 2 } else { 1 })? };
    let text = if long { wide(bytes) } else { play.now.font.letters(bytes) };
    // With a way down for each too.
    let each = if how & 0x2000 != 0 { 8 } else { 4 };
    let steps: Option<Vec<f64>> = if steps == 0 { None } else { (0..count).map(|nth| b.number(steps + each * nth)).collect() };
    play.words(&Words { text: &text, steps: steps.as_deref(), at: place, place: sides, filled: how & 2 != 0, held: how & 4 != 0 });
    Some(())
}

/// What Windows has by itself.
fn stock(nth: u32, play: &Play) -> Option<Thing> {
    let pen = |rgb| Thing::Pen(Some(Stroke { width: 0.0, fixed: true, rgb, dashes: Vec::new(), cap: Cap::Round, join: Join::Round }));
    let brush = |rgb| Thing::Brush(Fill::Solid(rgb));
    Some(match nth {
        0 => brush(0xFF_FFFF), 1 => brush(0xC0_C0C0), 2 => brush(0x80_8080), 3 => brush(0x40_4040), 4 => brush(0), 5 => Thing::Brush(Fill::None),
        6 => pen(0xFF_FFFF), 7 => pen(0), 8 => Thing::Pen(None),
        // Letters of 16 dots of the device.
        10..=14 | 16 | 17 => Thing::Font(Type { height: 16.0 * play.device.scale() / play.all().scale().max(1e-9), name: alloc::string::String::from(if matches!(nth, 10 | 11 | 16) { "Courier" } else { "System" }), ..Type::default() }),
        18 => brush(0xFF_FFFF), 19 => pen(0),
        _ => return None,
    })
}

/// Rectangles and triangles whose corners have colours: each in strips of one colour, or in that of its middle.
fn gradient(b: Bytes, play: &mut Play) -> Option<()> {
    const STRIPS: usize = 64;
    let (corners_, parts, mode) = (b.u32(24)? as usize, b.u32(28)? as usize, b.u32(32)?);
    if corners_ > MOST || parts > MOST / STRIPS { return None; }
    let corner = |nth: usize| -> Option<((f64, f64), [f64; 3])> { if nth >= corners_ { return None; } let at = 36 + 16 * nth; Some((pair(b, at)?, [f64::from(b.u16(at + 8)? >> 8), f64::from(b.u16(at + 10)? >> 8), f64::from(b.u16(at + 12)? >> 8)])) };
    let from = 36 + 16 * corners_;
    play.settled();
    let all = play.all();
    let mut put = |path: Path, [r, g, b]: [f64; 3]| { let ink = Ink { rgb: (r as u32) << 16 | (g as u32) << 8 | b as u32, how: How::Over }; play.puts(Mark::Ground { path: moved(&path, &all), rule: Rule::NonZero, ink }); };
    for nth in 0..parts {
        if mode == 2 {
            let p = [corner(b.u32(from + 12 * nth)? as usize)?, corner(b.u32(from + 12 * nth + 4)? as usize)?, corner(b.u32(from + 12 * nth + 8)? as usize)?];
            put(corners(&[p[0].0, p[1].0, p[2].0], true), [0, 1, 2].map(|i| (p[0].1[i] + p[1].1[i] + p[2].1[i]) / 3.0));
            continue;
        }
        let (a, z) = (corner(b.u32(from + 8 * nth)? as usize)?, corner(b.u32(from + 8 * nth + 4)? as usize)?);
        let ((x, y), (wide, high)) = (a.0, (z.0.0 - a.0.0, z.0.1 - a.0.1));
        for strip in 0..STRIPS {
            let (part, one) = (strip as f64 / STRIPS as f64, 1.0 / STRIPS as f64);
            let mut path = Path::default();
            // Each goes on under those after it, so that nothing is seen between them.
            if mode == 0 { path.rectangle(x + wide * part, y, wide * (1.0 - part), high); } else { path.rectangle(x, y + high * part, wide, high * (1.0 - part)); }
            put(path, [0, 1, 2].map(|i| a.1[i] + (z.1[i] - a.1[i]) * (part + one / 2.0)));
        }
    }
    Some(())
}
