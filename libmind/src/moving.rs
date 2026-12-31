//! Pictures that move (267-APP-0389, 000-APP-0391): those of a GIF or a WebP file, drawn one over another on a stage. No system
//! calls: host-tested in tests/image_host.rs and tests/webp_host.rs.
use crate::{gif, webp};
use alloc::vec::Vec;

pub type Error = &'static str;

const MEMORY: Error = "not enough memory for the picture";

/// The pictures of a file, one after another.
enum Pictures<'a> { Gif(gif::Pictures<'a>), Webp(webp::Pictures<'a>) }
enum Picture<'a> { Gif(gif::Gif<'a>), Webp(webp::Frame<'a>) }

impl<'a> Pictures<'a> {
    fn open(data: &'a [u8], limit: usize) -> Result<Self, Error> { if data.starts_with(b"RIFF") { webp::Pictures::open(data, limit).map(Self::Webp) } else { gif::Pictures::open(data, limit).map(Self::Gif) } }
    fn size(&self) -> (usize, usize) { match self { Self::Gif(all) => (all.width, all.height), Self::Webp(all) => (all.width, all.height) } }
    /// How much of the file is after those that were given.
    fn left(&self) -> usize { match self { Self::Gif(all) => all.rest.len(), Self::Webp(all) => all.rest.len() } }
    /// Goes on so far from the file's end, where some were given.
    fn go_on(&mut self, data: &'a [u8], left: usize) {
        let rest = &data[data.len().saturating_sub(left)..];
        match self { Self::Gif(all) => (all.rest, all.within) = (rest, true), Self::Webp(all) => (all.rest, all.given) = (rest, true) }
    }
    fn next(&mut self) -> Result<Option<Picture<'a>>, Error> { Ok(match self { Self::Gif(all) => all.next()?.map(Picture::Gif), Self::Webp(all) => all.next()?.map(Picture::Webp) }) }
}

impl Picture<'_> {
    /// How long it is shown, in milliseconds.
    fn pause(&self) -> u32 { match self { Self::Gif(one) => one.pause(), Self::Webp(one) => one.pause() } }
}

/// How many pictures a file has, up to where it is damaged, and how often they are shown again after the first time, 0: for
/// ever; none if the file does not say, or says once.
pub fn count(data: &[u8]) -> (usize, Option<u16>) {
    let Ok(mut pictures) = Pictures::open(data, usize::MAX) else { return (0, None) };
    let mut count = 0;
    while let Ok(Some(_)) = pictures.next() { count += 1; }
    (count, match pictures { Pictures::Gif(all) => all.repeats, Pictures::Webp(all) => all.repeats })
}

/// How long the first one is shown, in milliseconds.
pub fn pause(data: &[u8]) -> u32 { Pictures::open(data, usize::MAX).and_then(|mut all| all.next()).ok().flatten().map_or(0, |first| first.pause()) }

/// What becomes of the last picture before the next one is drawn.
#[derive(Default)]
enum Gone { #[default] Stays, Clears(Place), /** What was there before it. */ Returns(Place, Vec<u32>) }

/// The part of the stage that a picture takes: its columns and rows.
#[derive(Clone)]
pub struct Place { pub across: core::ops::Range<usize>, pub down: core::ops::Range<usize> }

/// Where the pictures of a file are drawn one over another.
pub struct Stage { pub width: usize, pub height: usize, pub dots: Vec<u32>, under: u32, /** How many were drawn, how long the last one is shown, */ drawn: usize, pause: u32, /** how much of the file is after it, */ left: usize, gone: Gone }

impl Stage {
    /// An empty one for the file; what is clear is `under`. Refuses one of more than `most` dots.
    pub fn new(data: &[u8], under: u32, most: usize) -> Result<Self, Error> {
        let (width, height) = Pictures::open(data, usize::MAX)?.size();
        if width * height > most { return Err("too large a moving picture"); }
        let mut dots = Vec::new();
        dots.try_reserve_exact(width * height).map_err(|_| MEMORY)?;
        dots.resize(width * height, under);
        Ok(Self { width, height, dots, under, drawn: 0, pause: 0, left: 0, gone: Gone::Stays })
    }

    /// Draws those up to the picture `number` of the same file, 0 the first, after those it has; from the first again if it
    /// is before them. Returns how long it is shown, in milliseconds. One that cannot be read leaves the stage empty.
    pub fn show(&mut self, data: &[u8], number: usize) -> Result<u32, Error> {
        if number + 1 < self.drawn { self.clear(); }
        let shown = self.up_to(data, number);
        if shown.is_err() { self.clear(); }
        shown.map(|_| self.pause)
    }

    fn clear(&mut self) {
        self.dots.fill(self.under);
        (self.drawn, self.gone) = (0, Gone::Stays);
    }

    fn up_to(&mut self, data: &[u8], number: usize) -> Result<(), Error> {
        let mut pictures = Pictures::open(data, usize::MAX)?;
        if pictures.size() != (self.width, self.height) { return Err("another picture"); }
        if self.drawn > 0 { pictures.go_on(data, self.left); }
        while self.drawn <= number {
            let picture = pictures.next()?.ok_or("there are fewer pictures in it")?;
            self.draw(&picture)?;
            (self.drawn, self.pause, self.left) = (self.drawn + 1, picture.pause(), pictures.left());
        }
        Ok(())
    }

    fn draw(&mut self, picture: &Picture) -> Result<(), Error> {
        let (width, under) = (self.width, self.under);
        match core::mem::take(&mut self.gone) {
            Gone::Stays => {}
            Gone::Clears(Place { across, down }) => for y in down { self.dots[y * width..][across.clone()].fill(under); },
            Gone::Returns(Place { across, down }, was) => for (y, row) in down.zip(was.chunks_exact(across.len().max(1))) { self.dots[y * width..][across.clone()].copy_from_slice(row); },
        }
        let (left, top, wide, high) = match picture { Picture::Gif(one) => one.place(), Picture::Webp(one) => (one.left, one.top, one.wide, one.high) };
        let place = Place { across: left.min(width)..(left + wide).min(width), down: top.min(self.height)..(top + high).min(self.height) };
        self.gone = match picture {
            Picture::Gif(gif::Gif { after: 2, .. }) | Picture::Webp(webp::Frame { clears: true, .. }) => Gone::Clears(place.clone()),
            Picture::Gif(gif::Gif { after: 3, .. }) => {
                let mut was = Vec::new();
                was.try_reserve_exact(place.across.len() * place.down.len()).map_err(|_| MEMORY)?;
                for y in place.down.clone() { was.extend_from_slice(&self.dots[y * width..][place.across.clone()]); }
                Gone::Returns(place.clone(), was)
            }
            _ => Gone::Stays,
        };
        let dots = &mut self.dots[..];
        let line = |y: usize| (y < place.down.len()).then(|| (place.down.start + y) * width + place.across.start..(place.down.start + y) * width + place.across.end);
        match picture {
            Picture::Gif(one) => one.over(under, &mut |y, row| if let Some(line) = line(y) { row(&mut dots[line]) }),
            Picture::Webp(one) => one.rows(&mut |y, row| if let Some(line) = line(y) {
                for (to, &dot) in dots[line].iter_mut().zip(row) { *to = webp::on(dot, if one.over { *to } else { under }); }
            }),
        }
    }
}
