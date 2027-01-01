// The video engine's one client and its pictures (idl/picture.wit 2.0): a JPEG copied into the pool, its headers read from
// that copy, which the client cannot change any more, then decoded while the client goes on, and taken as pixels. A second
// one waits behind it where both have room, so that the engine works while the first is turned into pixels (205-DRV-0202).
// A picture that does not end in about three times its time is damaged: the engine never says so of some. It is reset only
// once it can not be at work any more (`STUCK_NS`), as a reset under a picture hangs the machine, and takes no other before.
// Generic over the device: tests/sunxi_ve_host.rs runs it on a model engine.
use crate::{engine, words};
use mind::jpegdec::semi_planar_row;

/// The pool: one picture's JPEG and its two planes, or two halves of it with a picture each. A half takes 1280x720 of 4:2:2.
pub const INPUT: usize = 0x10_0000;
pub const POOL_BYTES: usize = INPUT + engine::MAX_WIDTH * engine::MAX_HEIGHT * 2;
pub const HALF: usize = POOL_BYTES / 2;
pub const HALF_INPUT: usize = HALF - 1280 * 720 * 2;
const _: () = assert!(HALF % 4096 == 0 && HALF_INPUT % 4096 == 0);
/// The widest and tallest picture a client may ask for.
pub const LARGEST_SIDE: usize = 4096;
/// The status is looked at this often even when no line fires.
const WAIT_MS: u32 = 4;
/// No picture is in work this long: 1 MiB of coded data, the most there is, takes about 25 ms.
pub const STUCK_NS: u64 = 100_000_000;
// A line of a plane begins on 16 bytes; it is read from the 32 before, as wide loads need (words.rs).
const WIDE: usize = 32;
type Line = [u8; engine::MAX_WIDTH + WIDE];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Error { Malformed, Unsupported, Damaged, NotFound, Unavailable, Busy, Denied }

pub trait Device: engine::Registers {
    fn now_ns(&mut self) -> u64;
    /// Waits for the engine's line, at most `ms`.
    fn wait_event(&mut self, ms: u32);
    /// The line, if it fired, may fire again: the engine does not hold it now, or fires it at once.
    fn acknowledge(&mut self);
    /// `len` bytes of the pool from `offset` written out of the CPU's caches, for the engine to read or to write over.
    fn to_device(&mut self, offset: usize, len: usize);
    /// The same bytes dropped from the caches: the engine wrote them.
    fn from_device(&mut self, offset: usize, len: usize);
}

/// The pool where the CPU has it and where the engine has it.
#[derive(Clone, Copy)]
pub struct Pool { pub at: *mut u8, pub device: u32 }

// A picture's place in the pool: `room` bytes for its JPEG from `input`, and its planes from `output`.
#[derive(Clone, Copy)]
struct Place { input: usize, room: usize, output: usize, end: usize }
const WHOLE: Place = Place { input: 0, room: INPUT, output: INPUT, end: POOL_BYTES };
const HALVES: [Place; 2] = [half(0), half(HALF)];
const fn half(at: usize) -> Place { Place { input: at, room: HALF_INPUT, output: at + HALF_INPUT, end: at + HALF } }

#[derive(Clone, Copy, PartialEq, Eq)]
enum State { Waiting, Working { began_ns: u64, limit_ns: u64 }, Decoded(u32), Damaged }
// `len`: the JPEG's bytes.
struct Held { number: u32, place: Place, picture: engine::Picture, len: usize, state: State }

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Counts { pub decoded: u32, pub damaged: u32, pub refused: u32, pub resets: u32, pub micros: u64 }

// `held`: the pictures not taken, the older first; `next`: the next one's number, begun at the clock so that a client of the
// service before never takes another's picture by its number. `overdue`: when the picture began that did not end in its
// time, and may still be in work.
pub struct Service { client: Option<u64>, ready: bool, held: [Option<Held>; 2], next: u32, overdue: Option<u64>, pub counts: Counts, pub why: &'static str }

impl Service {
    /// The engine behind `dev`, reset unless a picture of the service before is in work; without the A733's identity it is not used.
    pub fn new(dev: &mut impl Device, client: Option<u64>) -> Service {
        let ready = engine::IDENTITY.iter().all(|&(offset, want)| dev.read(offset) == want);
        let overdue = (ready && engine::working(dev)).then(|| dev.now_ns());
        if ready && overdue.is_none() { engine::reset(dev); }
        Service { client, ready, held: [None, None], next: (dev.now_ns() / 1000) as u32, overdue, counts: Counts::default(), why: "" }
    }
    pub fn ready(&self) -> bool { self.ready }
    pub fn serves(&self, badge: u64) -> Result<(), Error> {
        if self.client != Some(badge) { return Err(Error::Denied); }
        if self.ready { Ok(()) } else { Err(Error::Unavailable) }
    }

    // Whether the engine and the pool are free: a picture past its limit has ended by now, or is stuck and the engine is reset.
    fn free(&mut self, dev: &mut impl Device) -> Result<(), Error> {
        let Some(began) = self.overdue else { return Ok(()) };
        if engine::working(dev) {
            if dev.now_ns() - began < STUCK_NS { self.why = "the picture before has not ended yet"; return Err(Error::Unavailable); }
            self.counts.resets += 1;
        }
        engine::reset(dev);
        self.overdue = None;
        Ok(())
    }

    fn in_work(&mut self) -> Option<&mut Held> { self.held.iter_mut().flatten().find(|h| matches!(h.state, State::Working { .. })) }

    // The picture in work brought to its end: the engine's word, or its limit.
    fn finish(&mut self, dev: &mut impl Device) {
        let Some(&mut Held { state: State::Working { began_ns: began, limit_ns: limit }, .. }) = self.in_work() else { return };
        // Waited before the status is read, so that the line's message is taken with the picture it is of; one left from a
        // picture before is acknowledged.
        let end = loop {
            let left = limit.saturating_sub(dev.now_ns() - began) / 1_000_000;
            dev.wait_event((left as u32).clamp(1, WAIT_MS));
            let end = engine::ended(dev);
            dev.acknowledge();
            if end.is_some() || dev.now_ns() - began >= limit { break end; }
        };
        let micros = ((dev.now_ns() - began) / 1000) as u32;
        self.counts.micros += micros as u64;
        let state = match end {
            Some(engine::End::Done) => { self.counts.decoded += 1; State::Decoded(micros) }
            Some(engine::End::Damaged(_)) => { self.counts.damaged += 1; self.why = "bad coded data"; State::Damaged }
            None => { self.overdue = Some(began); self.counts.damaged += 1; self.why = "no end in its time"; State::Damaged }
        };
        if let Some(h) = self.in_work() { h.state = state; }
    }

    // The engine started on the picture that waits, when none is in work. One it can not be started on is damaged.
    fn advance(&mut self, dev: &mut impl Device, pool: Pool) {
        if self.in_work().is_some() || !self.held.iter().flatten().any(|h| h.state == State::Waiting) { return; }
        let free = self.free(dev);
        let Some(h) = self.held.iter_mut().flatten().find(|h| h.state == State::Waiting) else { return };
        if free.is_err() { self.counts.damaged += 1; h.state = State::Damaged; return; }
        let at = |offset: usize| pool.device + offset as u32;
        let micros = h.picture.micros(h.len - h.picture.scan);
        engine::start(dev, &h.picture, h.len, engine::Place { input: at(h.place.input), room: h.place.room as u32, output: at(h.place.output) });
        h.state = State::Working { began_ns: dev.now_ns(), limit_ns: micros as u64 * 3_000 + 4_000_000 };
    }

    // Only picture `keep` stays, in the first place; the engine's work on another is waited for, as it can not be stopped.
    fn keep(&mut self, keep: u32, dev: &mut impl Device, pool: Pool) {
        for i in 0..self.held.len() {
            let Some(h) = &self.held[i] else { continue };
            if h.number == keep { continue; }
            if matches!(h.state, State::Working { .. }) { self.finish(dev); }
            self.held[i] = None;
        }
        if self.held[0].is_none() { self.held.swap(0, 1); }
        self.advance(dev, pool);
    }

    /// Takes `data`, the JPEG a client lends, each byte read once; its number. The engine starts on it once it has ended picture
    /// `keep`, the only other one still held.
    pub fn start(&mut self, badge: u64, dev: &mut impl Device, pool: Pool, keep: u32, data: &[u8]) -> Result<u32, Error> {
        self.serves(badge)?;
        if data.len() > INPUT { self.counts.refused += 1; self.why = "too many bytes"; return Err(Error::Unsupported); }
        self.keep(keep, dev, pool);
        // The one kept has ended by now: the next begins at once.
        if self.in_work().is_some() && !engine::working(dev) { self.finish(dev); }
        if self.in_work().is_none() { self.free(dev)?; }
        let beside = self.held[0].as_ref().map(|h| h.place);
        let mut place = match beside {
            None => if data.len() <= HALF_INPUT { HALVES[0] } else { WHOLE },
            Some(p) if p.end - p.input > HALF || data.len() > HALF_INPUT => return Err(Error::Busy),
            Some(p) => HALVES[(p.input == 0) as usize],
        };
        // SAFETY: the place is no other picture's, lies in the pool (`Place`) and has room for `data`; the engine writes planes only.
        unsafe { core::ptr::copy_nonoverlapping(data.as_ptr(), pool.at.add(place.input), data.len()); }
        let copy = unsafe { core::slice::from_raw_parts(pool.at.add(place.input), data.len()) };
        let picture = engine::parse(copy).map_err(|e| {
            self.counts.refused += 1;
            let (why, error) = match e { engine::Refused::Malformed(why) => (why, Error::Malformed), engine::Refused::Unsupported(why) => (why, Error::Unsupported) };
            self.why = why;
            error
        })?;
        if picture.bytes() > place.end - place.output {
            if beside.is_some() { return Err(Error::Busy); }
            place = WHOLE; // its JPEG lies at the same place
        }
        dev.to_device(place.input, data.len());
        // No line of the last picture's pixels is left to be written over this one's.
        dev.from_device(place.output, picture.bytes());
        self.next = self.next.wrapping_add(1).max(1);
        let number = self.next;
        self.held[beside.is_some() as usize] = Some(Held { number, place, picture, len: data.len(), state: State::Waiting });
        self.advance(dev, pool);
        Ok(number)
    }

    /// Waits for picture `number` and writes it as `width` x `height` pixels, each the nearest one; the engine's microseconds.
    pub fn take(&mut self, badge: u64, dev: &mut impl Device, pool: Pool, number: u32, width: usize, height: usize, pixels: &mut [u32]) -> Result<u32, Error> {
        self.serves(badge)?;
        if !(1..=LARGEST_SIDE).contains(&width) || !(1..=LARGEST_SIDE).contains(&height) || pixels.len() < width * height { return Err(Error::Malformed); }
        let i = self.held.iter().position(|h| h.as_ref().is_some_and(|h| h.number == number)).ok_or(Error::NotFound)?;
        // One before it was not wanted; the one behind it is started on before this one is painted.
        if i == 1 { self.keep(number, dev, pool); }
        while self.held[0].as_ref().is_some_and(|h| matches!(h.state, State::Working { .. } | State::Waiting)) { self.finish(dev); self.advance(dev, pool); }
        let Some(h) = self.held[0].take() else { return Err(Error::NotFound) };
        self.held.swap(0, 1);
        let State::Decoded(micros) = h.state else { return Err(Error::Damaged) };
        dev.from_device(h.place.output, h.picture.bytes());
        let planes = unsafe { core::slice::from_raw_parts(pool.at.add(h.place.output), h.picture.bytes()) };
        paint(&h.picture, planes, width, height, &mut pixels[..width * height]);
        Ok(micros)
    }
}

// `len` bytes of the plane from `at`, in the cache.
fn line<'a>(held: &'a mut Line, planes: &[u8], at: usize, len: usize) -> &'a [u8] {
    let before = at % WIDE;
    words::copy(&mut held[..before + len], &planes[at - before..at + len]);
    &held[before..before + len]
}

// The planes as pixels at the size asked for, sampled as `mind::video::scale_row` samples a picture decoded in software.
fn paint(picture: &engine::Picture, planes: &[u8], width: usize, height: usize, pixels: &mut [u32]) {
    let ((stride, lines), chroma_lines) = (picture.planes(), picture.chroma_lines());
    let (mut luma, mut chroma, mut whole) = ([0; engine::MAX_WIDTH + WIDE], [0; engine::MAX_WIDTH + WIDE], [0u32; engine::MAX_WIDTH]);
    let mut last = None;
    for y in 0..height {
        let from = y * picture.height / height;
        if last == Some(from) { pixels.copy_within((y - 1) * width..y * width, y * width); continue; }
        last = Some(from);
        let luma = line(&mut luma, planes, from * stride, stride);
        let chroma = line(&mut chroma, planes, (lines + if chroma_lines == lines { from } else { from / 2 }) * stride, stride);
        let row = &mut pixels[y * width..][..width];
        if width == picture.width { semi_planar_row(luma, chroma, row); continue; }
        semi_planar_row(luma, chroma, &mut whole[..picture.width]);
        for (x, p) in row.iter_mut().enumerate() { *p = whole[x * picture.width / width]; }
    }
}
