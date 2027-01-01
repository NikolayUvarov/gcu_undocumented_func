// The video gateway's choices that need no device (158-DRV-0082): which camera a number names, whether a program may
// open it beside the streams held, and how many test patterns the boot disk asks for. No system calls:
// tests/video_gw_host.rs.

use alloc::vec::Vec;

/// What a stream reads: test pattern `n` (from 0), or the USB camera of that streaming interface handle.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Key { Pattern(u8), Camera(u32) }

/// Why an open is refused before a camera is touched: no such camera, or another program owns it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refused { NotFound, Busy }

/// How many USB cameras `cameras` lists: as many as there are, up to `listed` places less the patterns'.
pub fn real(usb: usize, patterns: usize, listed: usize) -> usize { usb.min(listed.saturating_sub(patterns)) }

/// The camera numbered `camera` in `cameras`' order: the USB cameras (their streaming handles, in order), then the
/// patterns.
pub fn key(camera: u8, usb: &[u32], patterns: usize, listed: usize) -> Option<Key> {
    let (n, real) = (camera as usize, real(usb.len(), patterns, listed));
    if n < real { Some(Key::Camera(usb[n])) } else if n - real < patterns.min(listed) { Some(Key::Pattern((n - real) as u8)) } else { None }
}

/// Whether `sender` may open `key` beside the streams `held` (owner and key each): refused while another owner holds
/// that camera (one owner a camera, video.wit), else the place in `held` of the sender's own earlier stream, which is
/// closed first (one stream a program: `read` and `close` name no camera). Another owner's stream of another camera
/// stays open beside it.
pub fn admit(held: &[(u64, Key)], sender: u64, key: Option<Key>) -> Result<Option<usize>, Refused> {
    let key = key.ok_or(Refused::NotFound)?;
    if held.iter().any(|&(owner, k)| owner != sender && k == key) { return Err(Refused::Busy); }
    Ok(held.iter().position(|&(owner, _)| owner == sender))
}

/// How many programs may follow one stream besides its owner (video.wit 1.3).
pub const FOLLOWERS: usize = 3;

/// Why a stream is not followed: no such camera, nobody streams it, the caller's own, or FOLLOWERS follow it already.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Unfollowed { NotFound, NotOpen, Own, Full }

/// Whether `sender` may follow `key`'s stream among those `held` (each its key and its readers, the owner first).
pub fn follow(held: &[(Key, Vec<u64>)], sender: u64, key: Option<Key>) -> Result<(), Unfollowed> {
    let key = key.ok_or(Unfollowed::NotFound)?;
    let (_, readers) = held.iter().find(|(k, _)| *k == key).ok_or(Unfollowed::NotOpen)?;
    if readers.first() == Some(&sender) { return Err(Unfollowed::Own); }
    if readers.iter().skip(1).filter(|&&pid| pid != sender).count() >= FOLLOWERS { return Err(Unfollowed::Full); }
    Ok(())
}

/// Whether a reader that saw frame `seen` last (0: none) is given the frame `made` last (None: none yet) at once: one it
/// has not seen, whole in the stream's pixels (`torn`: a frame dropped since left its rows there).
pub fn at_once(made: Option<u32>, seen: u32, torn: bool) -> bool { !torn && made.is_some_and(|n| n > seen) }

/// The number of the frame made for a read that was promised `due`: past the last one made, which another reader's
/// read may have taken meanwhile.
pub fn number(due: u32, made: u32) -> u32 { due.max(made.saturating_add(1)) }

/// The test patterns `video/synthetic` asks for, from its first byte: none without the file, two when it is `2`, else one.
pub fn patterns(first: Option<Option<u8>>) -> usize {
    match first { None => 0, Some(Some(b'2')) => 2, Some(_) => 1 }
}

/// The frame of pattern `n` that a stream's frame `sequence` shows: the second pattern runs half a minute ahead, so two
/// streams of the two differ in their counters.
pub fn pattern_frame(n: u8, sequence: u32, rate: u8) -> u32 { if n == 0 { sequence } else { sequence.wrapping_add(30 * rate as u32) } }

/// The frame sizes and rates `open` takes for a USB camera (158-DRV-0083): what a frame's pages and the conversion
/// were sized for.
pub const WIDTHS: core::ops::RangeInclusive<u16> = 16..=1280;
pub const HEIGHTS: core::ops::RangeInclusive<u16> = 16..=1024;
pub const RATES: core::ops::RangeInclusive<u32> = 1..=60;

/// Whether `open` takes a USB camera at `width` × `height` and `rate`.
pub fn opens(width: u16, height: u16, rate: u32) -> bool { WIDTHS.contains(&width) && HEIGHTS.contains(&height) && RATES.contains(&rate) }

/// Whether the gateway offers a camera's mode: one it decodes (YUY2, or Motion JPEG since 158-DRV-0084), within what
/// `open` takes, and carried by the camera's streaming settings, which move `capacity` bytes a second at most (None:
/// a bulk camera, whose payloads take the bus as it comes). A compressed mode's `bytes_per_second` is 0: its frames
/// are as large as the picture makes them, and the probe's answer chooses its setting.
pub fn offered(decoded: bool, width: u16, height: u16, rate: u32, bytes_per_second: u64, capacity: Option<u64>) -> bool {
    decoded && opens(width, height, rate) && capacity.is_none_or(|c| bytes_per_second <= c)
}

/// The modes a test pattern lists (any width a multiple of 32 up to 640 is drawn; these are for the tests).
pub const PATTERN_MODES: [(u16, u16, u8); 3] = [(640, 480, 30), (320, 240, 10), (160, 120, 5)];

/// A bulk camera's stop after its stream closed (158-DRV-0082): its endpoint's halt cleared, as Linux stops one, then
/// its one setting selected again, without which a camera kept its old frame size (158-DRV-0083).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Step { Halt, Reset }

/// The step after `step`: none after the reset.
pub fn after(step: Step) -> Option<Step> { match step { Step::Halt => Some(Step::Reset), Step::Reset => None } }

/// The time a bulk camera is given after its reset before it is probed again: the Ryzen's answered a probe sent sooner
/// 0.15 to 0.4 s late, and the gateway waited with it.
pub const SETTLE_MS: u32 = 250;
pub const SETTLE_MAX_MS: u32 = 1000;
/// A probe and commit that take longer than this were answered late.
pub const PROMPT_MS: u32 = 20;

/// The settling to give next, after a probe and commit of `probe_ms` that followed `settle_ms` of it: lengthened by
/// the lateness of a late one, up to SETTLE_MAX_MS; a prompt one keeps it.
pub fn learned(settle_ms: u32, probe_ms: u32) -> u32 { if probe_ms <= PROMPT_MS { settle_ms } else { settle_ms.saturating_add(probe_ms).min(SETTLE_MAX_MS) } }

/// A bulk camera's stop and settling, a step at a time (158-DRV-0082): the closing program has its answer first, the
/// steps run one a turn of the gateway's loop with every other stream pumped between, and an open of the camera that
/// comes sooner finishes them and waits out the settling, pumping the other streams, instead of holding them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Settle { pub next: Option<Step>, pub closed_ns: u64, pub reset_ns: u64, pub ms: u32 }

impl Default for Settle { fn default() -> Self { Settle { next: None, closed_ns: 0, reset_ns: 0, ms: SETTLE_MS } } }

impl Settle {
    /// Its stream closed at `now`: the halt is cleared next.
    pub fn closed(&mut self, now: u64) { (self.next, self.closed_ns) = (Some(Step::Halt), now); }
    /// Step `step` ended at `now`, done or failed: the next one is tried all the same.
    pub fn done(&mut self, step: Step, now: u64) { self.next = after(step); if step == Step::Reset { self.reset_ns = now; } }
    /// Whether it may be probed at `now`: no step left, and `ms` past its reset.
    pub fn ready(&self, now: u64) -> bool { self.next.is_none() && (self.reset_ns == 0 || now.saturating_sub(self.reset_ns) >= self.ms as u64 * 1_000_000) }
    /// Opened with a probe and commit of `probe_ms`: after a reset, the settling learns from it. True when it changed.
    pub fn opened(&mut self, probe_ms: u32) -> bool {
        let was = self.ms;
        if self.reset_ns != 0 { self.ms = learned(self.ms, probe_ms); }
        self.reset_ns = 0;
        self.ms != was
    }
}

/// How long requests are taken before the video engine's next picture: about as long as it works on one. One request can
/// take far longer, as when the CPU decodes a camera's picture (90 ms).
pub const LAND_NS: u64 = 10_000_000;

/// Whether the gateway takes the picture the video engine holds first before it looks for another request (205-DRV-0202), with
/// `flights` pictures there, `waiting` of the streams' `readers` with a read that waits, and `since_ns` gone since the last
/// one was taken. A program asks for its next picture right after it was given one, in two requests. Were the engine's picture waited
/// for before they are taken, every other program would stand in the queue and the engine have one picture at a time.
pub fn land_first(flights: usize, readers: usize, waiting: usize, since_ns: u64) -> bool { flights > 0 && (waiting >= readers || since_ns >= LAND_NS) }

/// Whether a camera's packets are left for the next look: pictures are with the engine, and they were taken less than
/// `PUMPED_NS` ago. usb_host's queue holds more than that, and each look costs a call.
pub fn rests(flights: usize, pumped_ns: u64, now: u64) -> bool { flights > 0 && now.saturating_sub(pumped_ns) < PUMPED_NS }
pub const PUMPED_NS: u64 = 3_000_000;
