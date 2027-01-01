//! Dots within a metafile: a bitmap's head, its palette and its rows, of which a part may be asked for.
use super::{Bytes, Dots};
use alloc::vec::Vec;

/// The most dots of one picture.
pub const MOST: usize = 16 << 20;

/// What a bitmap's head says.
struct Head { wide: usize, high: usize, down: bool, bits: usize, packing: u32, masks: [u32; 4], palette: Vec<u32>, /** Where its dots begin if nothing else says it. */ end: usize }

fn head(data: &[u8], numbers: bool) -> Option<Head> {
    let b = Bytes(data);
    let long = b.u32(0)? as usize;
    // The oldest kind has short numbers and colours of three bytes.
    if long == 12 {
        let bits = b.u16(10)? as usize;
        let count = if bits <= 8 { 1 << bits } else { 0 };
        let palette = (0..count).map_while(|i| b.part(12 + 3 * i, 3).map(|c| u32::from(c[2]) << 16 | u32::from(c[1]) << 8 | u32::from(c[0]))).collect();
        return Some(Head { wide: b.u16(4)? as usize, high: b.u16(6)? as usize, down: false, bits, packing: 0, masks: [0; 4], palette, end: 12 + 3 * count });
    }
    if long < 40 { return None; }
    let (wide, high) = (b.i32(4)?, b.i32(8)?);
    let (bits, packing, colours) = (b.u16(14)? as usize, b.u32(16)?, b.u32(32)? as usize);
    let masks = match (packing, bits) {
        (3 | 6, 16 | 32) => [b.u32(40)?, b.u32(44)?, b.u32(48)?, if packing == 6 || long >= 56 { b.u32(52)? } else { 0 }],
        (_, 16) => [0x7C00, 0x3E0, 0x1F, 0], _ => [0xFF_0000, 0xFF00, 0xFF, 0],
    };
    let from = long + if packing == 3 && long == 40 { 12 } else { 0 };
    let count = if bits <= 8 && bits > 0 { let most = 1 << bits; if colours == 0 { most } else { colours.min(most) } } else { 0 };
    // Numbers of a palette that is not here: as if it were the greys.
    let palette = if numbers { (0..count).map(|i| (i * 255 / count.max(2).saturating_sub(1)) as u32 * 0x1_0101).collect() } else { (0..count).map_while(|i| b.u32(from + 4 * i).map(|c| c & 0xFF_FFFF)).collect() };
    let long = if bits <= 8 { count * if numbers { 2 } else { 4 } } else { colours.min(256) * 4 };
    Some(Head { wide: usize::try_from(wide).ok()?, high: high.unsigned_abs() as usize, down: high < 0, bits, packing, masks, palette, end: from + long })
}

// A channel under its mask, stretched to 8 bits.
fn channel(dot: u32, mask: u32) -> u32 { if mask == 0 { return 0; } let low = mask.trailing_zeros(); (u64::from((dot & mask) >> low) * 255 / u64::from(mask >> low)) as u32 }

/// Runs of 8 or 4 bits a dot, told as a byte for each.
fn runs(data: &[u8], head: &Head) -> Vec<u8> {
    let (wide, high, four) = (head.wide, head.high, head.packing == 2);
    let mut out = alloc::vec![0u8; wide * high];
    let (mut at, mut x, mut y) = (0, 0, 0);
    let nth = |byte: u8, i: usize| if !four { byte } else if i % 2 == 0 { byte >> 4 } else { byte & 15 };
    while let (Some(&count), Some(&what)) = (data.get(at), data.get(at + 1)) {
        at += 2;
        let mut put = |x: usize, byte: u8| if x < wide && y < high { out[y * wide + x] = byte; };
        match (count, what) {
            (0, 0) => { x = 0; y += 1; }
            (0, 1) => break,
            (0, 2) => { let (Some(&a), Some(&b)) = (data.get(at), data.get(at + 1)) else { break }; x += a as usize; y += b as usize; at += 2; }
            (0, count) => {
                let count = count as usize;
                for i in 0..count { let Some(&byte) = data.get(at + if four { i / 2 } else { i }) else { break }; put(x + i, nth(byte, i)); }
                x += count;
                at += if four { count.div_ceil(2) } else { count }.next_multiple_of(2);
            }
            (count, what) => { for i in 0..count as usize { put(x + i, nth(what, i)); } x += count as usize; }
        }
        if y >= high { break; }
    }
    out
}

/// A part of a bitmap, from its upper left corner on: left, top, wide, high. `numbers`: its palette is told by numbers of another.
/// `clear`: its dots say how far they are seen through, and are as dark as that leaves them. Gives how many dots had to be unpacked too.
pub fn read(about: &[u8], rows: Option<&[u8]>, part: Option<[i32; 4]>, low: bool, numbers: bool, clear: bool) -> Option<(Dots, usize)> {
    let head = head(about, numbers)?;
    if head.wide == 0 || head.high == 0 || head.wide.checked_mul(head.high)? > MOST { return None; }
    let rows = match rows { Some(rows) => rows, None => about.get(head.end..)? };
    let [x, y, wide, high] = match part { None => [0, 0, head.wide as i32, head.high as i32], Some([x, y, wide, high]) => [x.min(x.saturating_add(wide)), y.min(y.saturating_add(high)), wide.saturating_abs(), high.saturating_abs()] };
    // Some say where a part is from the lowest row of a picture that is told from there.
    let y = if low && !head.down { (head.high as i32).saturating_sub(y).saturating_sub(high) } else { y };
    if wide <= 0 || high <= 0 || (wide as usize).checked_mul(high as usize)? > MOST { return None; }
    let (wide, high) = (wide as usize, high as usize);
    let mut dots = Vec::new();
    dots.try_reserve_exact(wide * high).ok()?;
    // A picture of another kind that is within as its file is.
    if matches!(head.packing, 4 | 5) {
        let own = crate::picture::Picture::decode(rows, 0xFF_FFFF, (head.wide, head.high), &mut || {}).ok()?;
        for b in 0..high { for a in 0..wide { let (a, b) = (i64::from(x) + a as i64, i64::from(y) + b as i64); dots.push(if a >= 0 && b >= 0 && (a as usize) < own.width && (b as usize) < own.height { 0xFF00_0000 | own.dots[b as usize * own.width + a as usize] } else { 0 }); } }
        return Some((Dots { wide, high, dots }, head.wide * head.high));
    }
    let packed;
    let (rows, bits) = if matches!((head.packing, head.bits), (1, 8) | (2, 4)) { packed = runs(rows, &head); (packed.as_slice(), 8) } else if matches!(head.packing, 0 | 3 | 6) { (rows, head.bits) } else { return None };
    if !matches!(bits, 1 | 4 | 8 | 16 | 24 | 32) { return None; }
    let stride = if matches!(head.packing, 1 | 2) { head.wide } else { (head.wide * bits).div_ceil(32) * 4 };
    let plain = head.masks[..3] == [0xFF_0000, 0xFF00, 0xFF];
    for b in 0..high {
        let row = i64::from(y) + b as i64;
        let row = if row < 0 || row >= head.high as i64 { None } else { let row = row as usize; Some(if head.down { row } else { head.high - 1 - row }) };
        let line = row.and_then(|row| rows.get(row * stride..)).unwrap_or(&[]);
        for a in 0..wide {
            let at = i64::from(x) + a as i64;
            if line.is_empty() || at < 0 || at >= head.wide as i64 { dots.push(0); continue; }
            let at = at as usize;
            let b = Bytes(line);
            let dot = match bits {
                24 => b.part(3 * at, 3).map(|c| 0xFF00_0000 | u32::from(c[2]) << 16 | u32::from(c[1]) << 8 | u32::from(c[0])),
                16 | 32 => (if bits == 16 { b.u16(2 * at).map(u32::from) } else { b.u32(4 * at) }).map(|dot| {
                    let rgb = if plain { dot & 0xFF_FFFF } else { channel(dot, head.masks[0]) << 16 | channel(dot, head.masks[1]) << 8 | channel(dot, head.masks[2]) };
                    if clear && bits == 32 { let seen = dot >> 24; if seen == 0 { 0 } else { let whole = |n: u32| (n * 255 / seen).min(255); seen << 24 | whole(rgb >> 16 & 255) << 16 | whole(rgb >> 8 & 255) << 8 | whole(rgb & 255) } } else { 0xFF00_0000 | rgb }
                }),
                _ => line.get(at * bits / 8).map(|&byte| { let index = usize::from(byte) >> (8 - bits - at * bits % 8) & ((1 << bits) - 1); 0xFF00_0000 | head.palette.get(index).copied().unwrap_or(0) }),
            };
            dots.push(dot.unwrap_or(0));
        }
    }
    Some((Dots { wide, high, dots }, if matches!(head.packing, 1 | 2) { head.wide * head.high } else { 0 }))
}

/// The one colour that a pattern of dots looks like from afar.
pub fn mean(dots: &Dots) -> u32 {
    let mut all = [0u64; 3];
    for dot in &dots.dots { for (nth, sum) in all.iter_mut().enumerate() { *sum += u64::from(dot >> (16 - 8 * nth) & 255); } }
    let count = dots.dots.len().max(1) as u64;
    all.iter().fold(0, |rgb, sum| rgb << 8 | (sum / count) as u32)
}
