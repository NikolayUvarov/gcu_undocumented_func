//! A recording in Opus read from its file a page at a time (269-APP-0273), for `rec`'s list: what the file is by its head
//! and its last page, where that page ends in one whose stop never came, and its sound from any place. What it reads from
//! is `stream`'s trait: tests/rec_host.rs has the file in memory.
use crate::deck::Sound;
use crate::stream::Bytes;
use crate::wav::{Format, State};
use alloc::vec::Vec;
use mind::ogg;
use mind::opus::enc::{head, BLOCK, HEADER, PAGE, SKIP};
use mind::opus::Decoder;

const RATE: u32 = 48_000;
/// Bytes read at a time: a page that begins in the first half of them is whole in them.
const WINDOW: usize = PAGE * 2;
/// How far from the end the last whole page is looked for: a cut spoils a second at most.
const SPOILT: u64 = 1 << 20;
/// The frames decoded before a place that is gone to: 0.4 s, as a steady tone is told by its last period, and is itself
/// again only after some packets. RFC 7845 (section 4.6) asks for 80 ms at least.
const BEFORE: u64 = 19_200;

/// A page: where it is in the file, the decoded frames before it, its packets, and those its sound ends at.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Page { at: u64, end: u64, from: u64, packets: usize, granule: u64 }

fn page(found: &ogg::Page, base: u64) -> Page {
    let (packets, granule) = (found.lacing.iter().filter(|&&n| n < 255).count(), found.granule.max(0) as u64);
    // Only the stream's last packet has less sound in it than the others.
    let from = granule.next_multiple_of(BLOCK as u64).saturating_sub((packets * BLOCK) as u64);
    Page { at: base + found.at as u64, end: base + found.end() as u64, from, packets, granule }
}

/// The channels of a stream `rec` wrote, by its first bytes.
fn channels(bytes: &impl Bytes) -> Option<u16> {
    let mut first = [0; HEADER];
    if bytes.read(0, &mut first) < HEADER { return None; }
    let (channels, serial) = (first[37], u32::from_le_bytes([first[14], first[15], first[16], first[17]]));
    ((1..=2).contains(&channels) && first[..] == head(channels, serial)).then_some(channels as u16)
}

/// The end of the last whole page, the frames up to it, and whether it is marked as the stream's last. None: there is no
/// whole page near the file's end, or it cannot be read.
pub fn last(bytes: &impl Bytes, size: u64) -> Option<(u64, u64, bool)> {
    let (mut from, mut window) = (size, Vec::new());
    while from > size.saturating_sub(SPOILT).max(HEADER as u64) {
        // By half a window at a time, as a page may begin in one half and end in the other.
        from = from.saturating_sub(WINDOW as u64 / 2).max(HEADER as u64);
        hold(bytes, from, size, &mut window)?;
        let (mut at, mut last) = (0, None);
        while let Some(found) = ogg::find(&window, at) {
            let page = page(&found, from);
            (at, last) = (found.end(), Some((page.end, page.granule.saturating_sub(SKIP as u64), found.flags & ogg::LAST != 0)));
        }
        if last.is_some() { return last; }
    }
    None
}

fn hold(bytes: &impl Bytes, at: u64, size: u64, window: &mut Vec<u8>) -> Option<()> {
    window.resize(WINDOW.min(size.saturating_sub(at) as usize), 0);
    (bytes.read(at, window) == window.len()).then_some(())
}

/// What a file of `size` bytes is.
pub fn state(bytes: &impl Bytes, size: u64) -> State {
    if size == 0 { return State::Empty; }
    let Some(channels) = channels(bytes) else { return State::Other };
    if size == HEADER as u64 { return State::Empty; }
    let format = Format { rate: RATE, channels };
    match last(bytes, size) {
        Some((end, frames, true)) if end == size => State::Whole(format, frames),
        found => State::Cut(format, found.map_or(0, |(_, frames, _)| frames)),
    }
}

pub struct Reader<B> {
    bytes: B, size: u64, channels: usize, decoder: Decoder,
    // The page whose packets are decoded, its bytes, and how many of them are.
    page: Page, held: Vec<u8>, taken: usize,
    // The sound of the last packet decoded, and its first frame; frames count from the first decoded one.
    pcm: Vec<i16>, from: u64, window: Vec<u8>,
}

impl<B: Bytes> Reader<B> {
    /// None: not a stream `rec` wrote.
    pub fn open(bytes: B, size: u64) -> Option<Self> {
        let channels = channels(&bytes)? as usize;
        let page = Page { at: 0, end: HEADER as u64, from: 0, packets: 0, granule: 0 };
        Some(Self { bytes, size, channels, decoder: Decoder::new(channels), page, held: Vec::new(), taken: 0, pcm: Vec::new(), from: 0, window: Vec::new() })
    }

    // The next whole page from `at` on; what is damaged before it is passed over.
    fn find(&mut self, mut at: u64) -> Option<Page> {
        while at < self.size {
            hold(&self.bytes, at, self.size, &mut self.window)?;
            if let Some(found) = ogg::find(&self.window, 0) {
                let page = page(&found, at);
                self.held.clear();
                self.held.extend_from_slice(&self.window[found.at..found.end()]);
                return Some(page);
            }
            at += WINDOW as u64 / 2;
        }
        None
    }

    // The next packet's sound; false at the end.
    fn step(&mut self) -> bool {
        while self.taken == self.page.packets {
            let Some(page) = self.find(self.page.end) else { return false };
            // Past what is damaged the sound begins anew.
            if page.from != self.from + BLOCK as u64 { self.decoder.reset(); }
            (self.page, self.taken) = (page, 0);
        }
        self.from = self.page.from + (self.taken * BLOCK) as u64;
        self.pcm.resize(BLOCK * self.channels, 0);
        if self.decoder.decode(packet(&self.held, self.taken), &mut self.pcm, BLOCK) != Ok(BLOCK) { self.pcm.fill(0); }
        self.taken += 1;
        true
    }

    // The packet that has the decoded frame `at`, or the first one after it: halving the bytes by the pages' positions,
    // then from packet to packet, the decoder begun `BEFORE` it.
    fn go(&mut self, at: u64) -> bool {
        let early = at.saturating_sub(BEFORE);
        let (mut low, mut high) = (HEADER as u64, self.size);
        while high.saturating_sub(low) > WINDOW as u64 {
            let middle = low + (high - low) / 2;
            match self.find(middle) { Some(page) if page.from <= early => low = page.at, _ => high = middle }
        }
        self.decoder.reset();
        (self.page.end, self.page.packets, self.taken) = (low, 0, 0);
        loop {
            // Packets before what the decoder needs are passed by.
            while self.taken < self.page.packets && self.page.from + ((self.taken + 1) * BLOCK) as u64 <= early { self.taken += 1; }
            if self.taken == self.page.packets {
                let Some(page) = self.find(self.page.end) else { return false };
                (self.page, self.taken) = (page, 0);
                continue;
            }
            if !self.step() { return false; }
            if self.from + BLOCK as u64 > at { return true; }
        }
    }
}

fn packet(page: &[u8], n: usize) -> Option<&[u8]> {
    let lacing = page.get(27..27 + *page.get(26)? as usize)?;
    let mut at = 27 + lacing.len();
    for (i, packet) in lacing.split_inclusive(|&n| n < 255).enumerate() {
        let size: usize = packet.iter().map(|&n| n as usize).sum();
        if i == n { return page.get(at..at + size); }
        at += size;
    }
    None
}

impl<B: Bytes> Sound for Reader<B> {
    fn read(&mut self, frame: u64, out: &mut [i16]) -> usize {
        let at = frame + SKIP as u64;
        // The stream's last page says where in its last packet the sound ends.
        let after = (self.from + BLOCK as u64).min(self.page.granule);
        if self.pcm.is_empty() || !(self.from..after).contains(&at) {
            let there = if !self.pcm.is_empty() && at == after { self.step() } else { self.go(at) };
            if !there { self.pcm.clear(); return 0; }
        }
        // Where a page is damaged there is silence, and what follows is heard in its place.
        if at < self.from {
            let count = (self.from - at).min(out.len() as u64 / 2) as usize;
            out[..count * 2].fill(0);
            return count;
        }
        let end = self.page.granule.saturating_sub(self.from).min(BLOCK as u64) as usize * self.channels;
        let sound = self.pcm.get((at - self.from) as usize * self.channels..end).unwrap_or(&[]);
        let mut count = 0;
        for (pair, frame) in out.chunks_exact_mut(2).zip(sound.chunks_exact(self.channels)) { (pair[0], pair[1]) = (frame[0], frame[self.channels - 1]); count += 1; }
        count
    }
}
