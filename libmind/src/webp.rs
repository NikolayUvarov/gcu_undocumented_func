//! WebP pictures (RFC 9649; 000-APP-0391): what a file holds of them, one or several that move, each a usual one (`vp8`) or a
//! lossless one (`vp8l`), and how clear their dots are. No system calls: host-tested in tests/webp_host.rs.
use crate::vp8::{self, Lossy};
use crate::vp8l::{self, many, Lossless};
use alloc::vec::Vec;

pub type Error = &'static str;

const SHORT: Error = "a WebP cut short";
const DAMAGED: Error = "a damaged WebP";

fn three(data: &[u8], at: usize) -> Option<usize> { data.get(at..at + 3).map(|b| u32::from_le_bytes([b[0], b[1], b[2], 0]) as usize) }

/// The picture's width and height; the file's first 30 bytes are enough.
pub fn size(data: &[u8]) -> Option<(usize, usize)> {
    if !data.starts_with(b"RIFF") || data.get(8..12) != Some(b"WEBP") { return None; }
    match data.get(12..16)? { b"VP8X" => Some((three(data, 24)? + 1, three(data, 27)? + 1)), b"VP8 " => vp8::size(data.get(20..)?), b"VP8L" => vp8l::size(data.get(20..)?), _ => None }
}

/// The first chunk: its name, what is in it, and what is behind it. One that is cut is as long as it is.
fn chunk(data: &[u8]) -> Option<(&[u8], &[u8], &[u8])> {
    let (head, rest) = data.split_at_checked(8)?;
    let length = u32::from_le_bytes([head[4], head[5], head[6], head[7]]) as usize;
    let (body, behind) = rest.split_at(length.min(rest.len()));
    Some((&head[..4], body, behind.get(length % 2..).unwrap_or(&[])))
}

#[derive(Clone, Copy)]
enum Body<'a> { Lossy(&'a [u8]), Lossless(&'a [u8]) }

/// A picture of a file, and where it lies.
pub struct Frame<'a> {
    pub left: usize, pub top: usize, pub wide: usize, pub high: usize, clear: Option<&'a [u8]>, body: Body<'a>,
    /** How long it is shown, in milliseconds, */ pause: u32, /** whether what is under its clear dots stays, and whether all is clear where it was before the next one. */ pub over: bool, pub clears: bool,
}

/// The pictures of a file, one after another.
pub struct Pictures<'a> {
    pub width: usize, pub height: usize, /** What was not looked at yet. */ pub rest: &'a [u8], moving: bool, /** Some were given. */ pub given: bool,
    /** How often they are shown again after the first time, 0: for ever; none: not at all. */ pub repeats: Option<u16>,
}

impl<'a> Pictures<'a> {
    /// Refuses files whose pictures are wider or taller than `limit` dots.
    pub fn open(data: &'a [u8], limit: usize) -> Result<Self, Error> {
        let (width, height) = size(data).ok_or("not a WebP")?;
        if width == 0 || height == 0 || width > limit || height > limit { return Err("too large a WebP, or an empty one"); }
        let mut all = Self { width, height, rest: &data[12..], moving: false, given: false, repeats: None };
        if let Some((b"VP8X", head, rest)) = chunk(all.rest) { (all.moving, all.rest) = (head.first().is_some_and(|flags| flags & 2 != 0), rest); }
        Ok(all)
    }

    /// The next one; none: there are no more.
    pub fn next(&mut self) -> Result<Option<Frame<'a>>, Error> {
        if !self.moving {
            if core::mem::replace(&mut self.given, true) { return Ok(None); }
            let frame = Frame::of(self.rest)?;
            return if (frame.wide, frame.high) == (self.width, self.height) { Ok(Some(frame)) } else { Err(DAMAGED) };
        }
        while let Some((name, body, rest)) = chunk(self.rest) {
            self.rest = rest;
            match name {
                b"ANIM" => if let Some(&[low, high]) = body.get(4..6) { self.repeats = match u16::from_le_bytes([low, high]) { 0 => Some(0), 1 => None, times => Some(times - 1) }; },
                b"ANMF" => {
                    let (head, body) = body.split_at_checked(16).ok_or(SHORT)?;
                    let ([left, top, wide, high, pause], flags) = ([0, 3, 6, 9, 12].map(|at| three(head, at).unwrap_or(0)), head[15]);
                    let mut frame = Frame::of(body)?;
                    (frame.left, frame.top, frame.pause, frame.over, frame.clears) = (2 * left, 2 * top, pause as u32, flags & 2 == 0, flags & 1 != 0);
                    if (frame.wide, frame.high) != (wide + 1, high + 1) || frame.left + frame.wide > self.width || frame.top + frame.high > self.height { return Err(DAMAGED); }
                    return Ok(Some(frame));
                }
                _ => {}
            }
        }
        Ok(None)
    }
}

/// How clear the dots of a usual picture are, stored beside it: a row at a time, each foretold from those before it.
struct Clear<'a> { way: u8, from: From<'a>, first: bool, line: Vec<u8> }
enum From<'a> { Bytes(&'a [u8]), Lossless(Lossless<'a>) }

impl<'a> Clear<'a> {
    fn open(data: &'a [u8], size: (usize, usize)) -> Result<Self, Error> {
        let (&head, data) = data.split_first().ok_or(SHORT)?;
        let from = match head & 3 { 0 => From::Bytes(data), 1 => From::Lossless(Lossless::sized(data, size)?), _ => return Err(DAMAGED) };
        Ok(Self { way: head >> 2 & 3, from, first: true, line: many(size.0, 0)? })
    }

    fn row(&mut self) -> Result<&[u8], Error> {
        let Self { way, from, first, line } = self;
        let wide = line.len();
        let mut foretell = |stored: &mut dyn Iterator<Item = u8>| {
            // Of the row before: `line` ahead of the dot, and the one above the dot before.
            let (mut left, mut corner) = (0u8, line[0]);
            for (x, (dot, more)) in line.iter_mut().zip(stored).enumerate() {
                let above = *dot;
                let by = match (*way, *first, x) { (0, ..) => 0, (_, true, _) => left, (1 | 3, _, 0) | (2, ..) => above, (1, ..) => left, _ => (i32::from(left) + i32::from(above) - i32::from(corner)).clamp(0, 255) as u8 };
                (*dot, corner) = (more.wrapping_add(by), above);
                left = *dot;
            }
        };
        match from {
            From::Bytes(data) => { let (row, rest) = data.split_at_checked(wide).ok_or(SHORT)?; *data = rest; foretell(&mut row.iter().copied()); }
            From::Lossless(picture) => foretell(&mut picture.row()?.iter().map(|dot| (dot >> 8) as u8)),
        }
        *first = false;
        Ok(line)
    }
}

impl<'a> Frame<'a> {
    // The picture in some chunks: how clear it is before it, if that is told.
    fn of(mut data: &'a [u8]) -> Result<Self, Error> {
        let mut clear = None;
        while let Some((name, chunk, rest)) = chunk(data) {
            let (body, size) = match name { b"VP8 " => (Body::Lossy(chunk), vp8::size(chunk)), b"VP8L" => (Body::Lossless(chunk), vp8l::size(chunk)), _ => { if name == b"ALPH" { clear = Some(chunk); } data = rest; continue; } };
            let (wide, high) = size.ok_or(DAMAGED)?;
            return Ok(Self { left: 0, top: 0, wide, high, clear, body, pause: 0, over: true, clears: false });
        }
        Err("a WebP without a picture")
    }

    /// Its dots are the very ones that it was made of.
    pub fn exact(&self) -> bool { matches!(self.body, Body::Lossless(_)) }

    /// How long it is shown, in milliseconds; of a hundredth of a second or less nothing would be seen.
    pub fn pause(&self) -> u32 { if self.pause <= 10 { 100 } else { self.pause } }

    /// Its rows in order, 0xAARRGGBB: how clear a dot is, and its colour.
    pub fn rows(&self, row: &mut dyn FnMut(usize, &[u32])) -> Result<(), Error> {
        match self.body {
            Body::Lossless(data) => { let mut picture = Lossless::open(data)?; for y in 0..self.high { row(y, picture.row()?); } }
            Body::Lossy(data) => {
                let mut picture = Lossy::open(data)?;
                let Some(clear) = self.clear else { for y in 0..self.high { row(y, picture.row()?); } return Ok(()); };
                let (mut clear, mut line) = (Clear::open(clear, (self.wide, self.high))?, many(self.wide, 0u32)?);
                for y in 0..self.high {
                    for ((to, &dot), &clear) in line.iter_mut().zip(picture.row()?).zip(clear.row()?) { *to = dot & 0xFF_FFFF | u32::from(clear) << 24; }
                    row(y, &line);
                }
            }
        }
        Ok(())
    }
}

/// The colour of a dot 0xAARRGGBB on `under`, 0xRRGGBB.
#[inline(always)]
pub fn on(dot: u32, under: u32) -> u32 {
    let clear = dot >> 24;
    if clear == 255 { return dot & 0xFF_FFFF; }
    let part = |shift: u32| ((dot >> shift & 255) * clear + (under >> shift & 255) * (255 - clear)) / 255 << shift;
    part(16) | part(8) | part(0)
}

/// Decodes the first picture of `data`, handing each row (its number, its pixels) to `row`; what is clear is `under`. Refuses
/// pictures wider or taller than `limit` pixels.
pub fn decode(data: &[u8], under: u32, limit: usize, row: &mut dyn FnMut(usize, &[u32])) -> Result<(usize, usize), Error> {
    let mut pictures = Pictures::open(data, limit)?;
    let first = pictures.next()?.ok_or("a WebP without a picture")?;
    let mut line = many(pictures.width, under)?;
    for y in 0..first.top { row(y, &line); }
    first.rows(&mut |y, dots| {
        for (to, &dot) in line[first.left..].iter_mut().zip(dots) { *to = on(dot, under); }
        row(first.top + y, &line);
    })?;
    line.fill(under);
    for y in first.top + first.high..pictures.height { row(y, &line); }
    Ok((pictures.width, pictures.height))
}
