//! The H5's flip loop over display.wit 1.6 (100004-DRV-0125, phase 2): the region's buffers offered to the compositor
//! with buffer 0, the GOP's framebuffer, on the screen; then each buffer the compositor hands over (`next-frame`, a long
//! call that returns once a frame is drawn into a buffer the DE neither scans nor is about to) flipped to at vertical
//! blank (flip.rs) and reported shown in the next call, so the compositor never draws into what the DE scans. A flip that
//! does not take keeps the buffer shown and is counted; one the mixer never loads, or a compositor that stops answering,
//! ends the flips: the layer pointed back at buffer 0 first, then `screen-gone`, after which the compositor draws into
//! buffer 0 alone again. No `mind` here: tests/sunxi_display_flip_host.rs drives it against a model.
use crate::flip::{Fault, Flipped, Flipper};
use crate::soc::Soc;

/// How often the flips are counted in the log: a line for each minute in which frames came.
pub const MINUTE_US: u64 = 60_000_000;

/// Why the compositor did not take a call: display.wit's error, or no answer at all (the compositor gone).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refused { NoScreen, NoMemory, Denied, BadScreen, NoAnswer }

/// The compositor's side of display.wit 1.6, as the loop calls it.
pub trait Compositor {
    /// `offer-buffers`: `count` buffers of the region, `pitch * height` bytes each, one after the other.
    fn offer_buffers(&mut self, count: u8, width: u32, height: u32, pitch: u32) -> Result<(), Refused>;
    /// `next-frame`: the buffer the DE scans now; the answer is the buffer to flip to.
    fn next_frame(&mut self, shown: u8) -> Result<u8, Refused>;
    /// `screen-gone`: the flips are over, the DE scans buffer 0.
    fn screen_gone(&mut self) -> Result<(), Refused>;
}

/// The flips counted since the last count: taken, missed (not taken, the buffer shown kept), the longest wait from the
/// flip asked to its load seen, the most frame starts any flip saw, and the time the count covers.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Tally { pub taken: u32, pub missed: u32, pub longest_us: u64, pub most_frames: u32, pub span_us: u64, pub min_seen_line: u32, pub max_seen_line: u32 }

/// What the loop has to say, worded by main.rs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Note {
    /// The offer and the compositor's answer: the region's buffers, the screen's width, height and pitch.
    Offered { count: u8, width: u32, height: u32, pitch: u32, answer: Result<(), Refused> },
    /// The first flip that took.
    First(Flipped),
    /// A flip that did not take: the buffer asked for, why, the missed ones so far and the buffer kept on the screen.
    Missed { buffer: u8, fault: Fault, total: u32, kept: u8 },
    /// A minute's count, said at the first flip after it.
    Minute(Tally),
}

/// Why the flips ended, with what was done about it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum End {
    /// The compositor did not take the offer: nothing flipped, buffer 0 on the screen.
    NotOffered(Refused),
    /// The mixer did not load a flip, or the scan stopped: the layer pointed back at buffer 0 (flip.rs), then the
    /// compositor told the screen is gone.
    GaveUp { fault: Fault, gone: Result<(), Refused> },
    /// The compositor answered `next-frame` with an error, or not at all: the layer flipped back to buffer 0 and that
    /// waited for, then the compositor told the screen is gone.
    Compositor { why: Refused, back: Result<Flipped, Fault>, gone: Result<(), Refused> },
}

/// The loop, from the offer to the end of the flips; it returns only when they end.
pub fn run<S: Soc, C: Compositor>(flipper: &mut Flipper, soc: &mut S, compositor: &mut C, note: &mut impl FnMut(Note)) -> End {
    // Offered with buffer 0 shown: a driver started again flips back first.
    if flipper.front != 0 {
        if let Err(fault) = flipper.back(soc) { return End::GaveUp { fault, gone: compositor.screen_gone() }; }
    }
    let s = flipper.screen;
    let (count, pitch) = ((flipper.count - 1) as u8, s.stride * 4);
    let answer = compositor.offer_buffers(count, s.width, s.height, pitch);
    note(Note::Offered { count, width: s.width, height: s.height, pitch, answer });
    if let Err(why) = answer { return End::NotOffered(why); }
    let (mut shown, mut first, mut missed) = (0u8, true, 0u32);
    let (mut tally, mut since) = (Tally::default(), soc.now_us());
    loop {
        let buffer = match compositor.next_frame(shown) {
            Ok(buffer) => buffer,
            Err(why) => {
                let back = flipper.back(soc);
                return End::Compositor { why, back, gone: compositor.screen_gone() };
            }
        };
        match flipper.flip(soc, buffer as usize).and_then(|_| flipper.wait(soc)) {
            Ok(done) => {
                shown = done.buffer as u8;
                // These are polling observations, not the line at which the hardware actually latched the address.
                tally.min_seen_line = if tally.taken == 0 { done.seen_line } else { tally.min_seen_line.min(done.seen_line) };
                tally.max_seen_line = tally.max_seen_line.max(done.seen_line);
                tally.taken += 1;
                tally.longest_us = tally.longest_us.max(done.waited_us);
                tally.most_frames = tally.most_frames.max(done.frames);
                if core::mem::take(&mut first) { note(Note::First(done)); }
            }
            // Given up: flip.rs pointed the layer back at buffer 0.
            Err(fault @ (Fault::NotTaken { .. } | Fault::Stopped | Fault::Broken)) => return End::GaveUp { fault, gone: compositor.screen_gone() },
            Err(fault) => {
                missed += 1;
                tally.missed += 1;
                note(Note::Missed { buffer, fault, total: missed, kept: shown });
            }
        }
        let now = soc.now_us();
        if now.saturating_sub(since) >= MINUTE_US {
            tally.span_us = now - since;
            note(Note::Minute(tally));
            (tally, since) = (Tally::default(), now);
        }
    }
}
