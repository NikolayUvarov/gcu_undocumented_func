// The video engine's one client and its pictures (idl/picture.wit 1.0): a JPEG copied into the pool, its headers read from
// that copy, which the client cannot change any more, then decoded while the client goes on, and taken as pixels. A picture
// that does not end in about three times its time is damaged: the engine never says so of some. It is reset only once it can
// not be at work any more (`STUCK_NS`), as a reset under a picture hangs the machine, and takes no other picture before.
// Generic over the device: tests/sunxi_ve_host.rs runs it on a model engine.
use crate::{engine, words};
use mind::jpegdec::semi_planar_row;

/// The pool: the JPEG, then the two planes.
pub const INPUT: usize = 0x10_0000;
pub const POOL_BYTES: usize = INPUT + engine::MAX_WIDTH * engine::MAX_HEIGHT * 2;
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
pub enum Error { Malformed, Unsupported, Damaged, NotFound, Unavailable, Denied }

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

struct Work { picture: engine::Picture, began_ns: u64, limit_ns: u64 }
enum State { Idle, Working(Work), Decoded(engine::Picture, u32), Damaged }

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Counts { pub decoded: u32, pub damaged: u32, pub refused: u32, pub resets: u32, pub micros: u64 }

// `overdue`: when the picture began that did not end in its time, and may still be in work.
pub struct Service { client: Option<u64>, ready: bool, state: State, overdue: Option<u64>, pub counts: Counts, pub why: &'static str }

impl Service {
    /// The engine behind `dev`, reset unless a picture of the service before is in work; without the A733's identity it is not used.
    pub fn new(dev: &mut impl Device, client: Option<u64>) -> Service {
        let ready = engine::IDENTITY.iter().all(|&(offset, want)| dev.read(offset) == want);
        let overdue = (ready && engine::working(dev)).then(|| dev.now_ns());
        if ready && overdue.is_none() { engine::reset(dev); }
        Service { client, ready, state: State::Idle, overdue, counts: Counts::default(), why: "" }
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

    // The picture in work brought to its end: the engine's word, or its limit.
    fn finish(&mut self, dev: &mut impl Device) {
        let State::Working(work) = &self.state else { return };
        let (began, limit) = (work.began_ns, work.limit_ns);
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
        let State::Working(work) = core::mem::replace(&mut self.state, State::Damaged) else { return };
        match end {
            Some(engine::End::Done) => { self.counts.decoded += 1; self.state = State::Decoded(work.picture, micros); }
            Some(engine::End::Damaged(_)) => { self.counts.damaged += 1; self.why = "bad coded data"; }
            None => { self.overdue = Some(began); self.counts.damaged += 1; self.why = "no end in its time"; }
        }
    }

    /// Starts on `data`, the JPEG a client lends, each byte read once; about how many microseconds it takes.
    pub fn start(&mut self, badge: u64, dev: &mut impl Device, pool: Pool, data: &[u8]) -> Result<u32, Error> {
        self.serves(badge)?;
        if data.len() > INPUT { self.counts.refused += 1; self.why = "too many bytes"; return Err(Error::Unsupported); }
        self.finish(dev);
        self.state = State::Idle;
        self.free(dev)?;
        unsafe { core::ptr::copy_nonoverlapping(data.as_ptr(), pool.at, data.len()); }
        let copy = unsafe { core::slice::from_raw_parts(pool.at, data.len()) };
        let picture = engine::parse(copy).map_err(|e| {
            self.counts.refused += 1;
            let (why, error) = match e { engine::Refused::Malformed(why) => (why, Error::Malformed), engine::Refused::Unsupported(why) => (why, Error::Unsupported) };
            self.why = why;
            error
        })?;
        dev.to_device(0, data.len());
        // No line of the last picture's pixels is left to be written over this one's.
        dev.from_device(INPUT, picture.bytes());
        let micros = picture.micros(data.len() - picture.scan);
        engine::start(dev, &picture, data.len(), engine::Place { input: pool.device, room: INPUT as u32, output: pool.device + INPUT as u32 });
        self.state = State::Working(Work { picture, began_ns: dev.now_ns(), limit_ns: micros as u64 * 3_000 + 4_000_000 });
        Ok(micros)
    }

    /// Waits for the picture and writes it as `width` x `height` pixels, each the nearest one; the engine's microseconds.
    pub fn take(&mut self, badge: u64, dev: &mut impl Device, pool: Pool, width: usize, height: usize, pixels: &mut [u32]) -> Result<u32, Error> {
        self.serves(badge)?;
        if !(1..=LARGEST_SIDE).contains(&width) || !(1..=LARGEST_SIDE).contains(&height) || pixels.len() < width * height { return Err(Error::Malformed); }
        self.finish(dev);
        match core::mem::replace(&mut self.state, State::Idle) {
            State::Decoded(picture, micros) => {
                dev.from_device(INPUT, picture.bytes());
                let planes = unsafe { core::slice::from_raw_parts(pool.at.add(INPUT), picture.bytes()) };
                paint(&picture, planes, width, height, &mut pixels[..width * height]);
                Ok(micros)
            }
            State::Damaged => Err(Error::Damaged),
            _ => Err(Error::NotFound),
        }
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
