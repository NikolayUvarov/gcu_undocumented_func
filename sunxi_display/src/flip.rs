//! A page flip at U-Boot's mode on the H5 (100004-DRV-0125). U-Boot leaves the display engine 2.0's RT-mixer 0 scanning
//! the GOP's framebuffer through UI channel 1's layer 0, and the TCON TV's channel 1 making the HDMI's timing. Of all
//! that only the layer's address changes: the compositor draws into a buffer the mixer does not read, the driver points
//! the layer at it through the mixer's double buffer, which the mixer loads at the next frame, and the flip has taken
//! effect when the mixer clears DOUBLE_BUFFER_RDY. The TCON is only read: its line counter shows that it scans, how
//! fast, and when frames start. Buffer 0 is the GOP's framebuffer; buffers 1 to `count - 1` lie in the DMA region init
//! lends, one after another.
use crate::de2;
use crate::soc::{Block, Soc};
use crate::tcon;

/// Buffers at most: the GOP's and three in the region.
pub const BUFFERS: usize = 4;
/// Frame starts (the line counter's wraps) a flip may see before it is given up, once the blank around the last one
/// has passed: the mixer loads in the first blank after the load is asked for (the second, when asked after the
/// first's load point), so a third blank passing without a load means it let two go.
pub const MISSED_FRAMES: u32 = 3;
/// Lines the scan must move for its line period to be measured (at most half a frame); how long a scan that does not
/// move is waited for.
pub const MEASURE_LINES: u32 = 512;
pub const STOPPED_US: u64 = 100_000;
/// Short startup samples preserve the line-period measurement.
pub const MEASURE_POLL_US: u32 = 50;
/// The load bit stays clear after the latch: wait asleep between observations, without spinning on the clock.
pub const LOAD_POLL_US: u32 = 1_000;
/// How long before the next frame starts a longer wait ends.
pub const WAKE_EARLY_US: u64 = 1_000;
/// Lines past the blank in which the mixer's load is still looked for with short waits.
pub const LOAD_SLACK_LINES: u32 = 8;
/// The layer's address register holds 32 bits; its high byte is left 0.
pub const LIMIT: u64 = 1 << 32;

/// The screen the compositor draws (the GOP's mode, from BootInfo; `stride` in pixels) and the GOP framebuffer's
/// physical address when init gives it (`fb=`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Screen { pub width: u32, pub height: u32, pub stride: u32, pub fb: Option<u64> }

impl Screen {
    /// A frame's bytes, pitch times height: the buffers' spacing in the region, as display.wit 1.6 lays them out for
    /// the compositor too.
    pub fn frame_bytes(&self) -> u64 { self.stride as u64 * 4 * self.height as u64 }
}

/// The DMA region of the back buffers: its physical address and length.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Region { pub physical: u64, pub len: u64 }

/// The scan the TCON's channel 1 makes: lines in a frame, lines shown, its start delay in lines, and the line period
/// measured.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Scan { pub total: u32, pub active: u32, pub start_delay: u32, pub line_ns: u32 }

impl Scan {
    pub fn frame_us(&self) -> u64 { self.total as u64 * self.line_ns as u64 / 1000 }
}

/// Why U-Boot's scan-out was not taken. Nothing was written.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refusal {
    /// The mixer is not enabled.
    MixerOff,
    /// The mixer's output size register is not the screen's.
    MixerSize(u32),
    /// The layer is off, or not XRGB8888, or interlaced, or not the screen's size and pitch.
    Layer(de2::Layer),
    /// The layer scans neither the GOP's framebuffer (`fb=`) nor a buffer of the region, or lies past 4 GiB.
    Address(u64),
    /// The region holds no whole buffer, overlaps the GOP's framebuffer, or reaches past 4 GiB.
    Region,
    /// The TCON or its channel 1 is off.
    TconOff,
    /// The TCON shows another number of lines than the screen has.
    TconLines(u32),
    /// The TCON's line counter does not move.
    Stopped,
    /// A load another asked for did not happen within MISSED_FRAMES frames.
    Pending,
}

/// Why a flip failed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fault {
    /// No such buffer.
    NoBuffer(usize),
    /// A load is still pending: nothing was written.
    Busy,
    /// An earlier flip was given up: no more flips.
    Broken,
    /// The mixer did not load the flip by the load point of the MISSED_FRAMES-th frame start: the layer was pointed back
    /// at the GOP's framebuffer.
    NotTaken { frames: u32 },
    /// The scan stopped while a flip waited: the layer was pointed back at the GOP's framebuffer.
    Stopped,
}

/// A flip that took effect: the buffer scanned, observed counter wraps, and time until its load was seen.
/// A sleeping poll may see an extra wrap after the latch; long scheduling delays may hide whole frames.
/// Neither the wrap count nor the observed lines are hardware latch timestamps or a missed-frame count.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Flipped { pub buffer: usize, pub frames: u32, pub waited_us: u64, pub asked_line: u32, pub seen_line: u32 }

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Pending { buffer: usize, at_us: u64, line: u32 }

/// The buffers and which one the mixer scans.
#[derive(Debug)]
pub struct Flipper {
    /// Each buffer's physical address: 0 the GOP's.
    pub buffers: [u64; BUFFERS],
    /// Buffers in all, the GOP's included.
    pub count: usize,
    /// The buffer the mixer scans.
    pub front: usize,
    pub scan: Scan,
    /// The screen the buffers hold.
    pub screen: Screen,
    pending: Option<Pending>,
    broken: bool,
}

/// The line the TCON scans now.
pub fn line<S: Soc>(soc: &mut S) -> u32 { soc.read32(Block::H5Tcon, tcon::DEBUG) & tcon::DEBUG_LINE_MASK }

/// The TCON's scan as U-Boot set it, and its line period measured. Only reads.
pub fn scan<S: Soc>(soc: &mut S) -> Result<Scan, Refusal> {
    let ctl = soc.read32(Block::H5Tcon, tcon::TCON1_CTL);
    if soc.read32(Block::H5Tcon, tcon::GCTL) & tcon::GCTL_ENABLE == 0 || ctl & tcon::TCON1_ENABLE == 0 { return Err(Refusal::TconOff); }
    let active = (soc.read32(Block::H5Tcon, tcon::BASIC0) & 0xFFF) + 1;
    // The vertical total is held in half lines.
    let total = (soc.read32(Block::H5Tcon, tcon::BASIC4) >> 16 & 0x1FFF) / 2;
    if total <= active { return Err(Refusal::TconLines(active)); }
    let start_delay = (ctl & tcon::TCON1_CLK_DELAY_MASK) >> 4;
    Ok(Scan { total, active, start_delay, line_ns: measure(soc, total)? })
}

// The line period: the time the scan takes to move MEASURE_LINES lines, read between short waits. Three times, and the
// middle one taken: a wait the scheduler stretched past a frame counts the lines wrong.
fn measure<S: Soc>(soc: &mut S, total: u32) -> Result<u32, Refusal> {
    let lines = MEASURE_LINES.min(total / 2);
    let mut once = || {
        let (start, from) = (soc.now_us(), line(soc));
        loop {
            soc.delay_us(MEASURE_POLL_US);
            let (now, at) = (soc.now_us(), line(soc));
            let moved = (at + total - from) % total;
            if moved >= lines { return Ok(((now - start) * 1000 / moved as u64) as u32); }
            if now - start > STOPPED_US { return Err(Refusal::Stopped); }
        }
    };
    let mut three = [once()?, once()?, once()?];
    three.sort_unstable();
    Ok(three[1])
}

/// U-Boot's scan-out taken as it is: the mixer, the layer and the TCON read and checked against the screen the
/// compositor draws, the buffers laid out, and a load another asked for waited out. Writes nothing.
pub fn adopt<S: Soc>(soc: &mut S, screen: Screen, region: Region) -> Result<Flipper, Refusal> {
    let (on, size) = de2::mixer(soc);
    if !on { return Err(Refusal::MixerOff); }
    let want = de2::size(screen.width, screen.height);
    if size != want { return Err(Refusal::MixerSize(size)); }
    let layer = de2::layer(soc);
    let format = (layer.attr & de2::ATTR_FBFMT_MASK) >> de2::ATTR_FBFMT_SHIFT;
    if layer.attr & de2::ATTR_EN == 0 || format != de2::FBFMT_XRGB8888 || layer.attr & de2::ATTR_TOP_BOTTOM != 0
        || layer.size != want || layer.pitch != screen.stride * 4 {
        return Err(Refusal::Layer(layer));
    }
    let frame = screen.frame_bytes();
    let count = (region.len / frame).min(BUFFERS as u64 - 1) as usize;
    if count == 0 || region.physical + count as u64 * frame > LIMIT { return Err(Refusal::Region); }
    let mut buffers = [0u64; BUFFERS];
    for (k, buffer) in buffers.iter_mut().enumerate().skip(1).take(count) { *buffer = region.physical + (k as u64 - 1) * frame; }
    // A driver started again may find the layer on a buffer of the region: the GOP's framebuffer is then init's `fb=`.
    let shown = buffers[1..=count].iter().position(|&b| b == layer.address).map(|k| k + 1);
    buffers[0] = match (screen.fb, shown) {
        (Some(fb), Some(_)) => fb,
        (Some(fb), None) if fb == layer.address => fb,
        (None, None) => layer.address,
        _ => return Err(Refusal::Address(layer.address)),
    };
    if buffers[0] + frame > LIMIT { return Err(Refusal::Address(buffers[0])); }
    if buffers[0] < region.physical + count as u64 * frame && region.physical < buffers[0] + frame { return Err(Refusal::Region); }
    let scan = scan(soc)?;
    if scan.active != screen.height { return Err(Refusal::TconLines(scan.active)); }
    let start = soc.now_us();
    while de2::pending(soc) {
        if soc.now_us() - start > MISSED_FRAMES as u64 * scan.frame_us() { return Err(Refusal::Pending); }
        soc.delay_us(LOAD_POLL_US);
    }
    Ok(Flipper { buffers, count: count + 1, front: shown.unwrap_or(0), scan, screen, pending: None, broken: false })
}

impl Flipper {
    /// The layer pointed at `buffer` from the next frame: its address, then the load asked for. Refused, with nothing
    /// written, while a load is pending (the driver's own or another's).
    pub fn flip<S: Soc>(&mut self, soc: &mut S, buffer: usize) -> Result<(), Fault> {
        if self.broken { return Err(Fault::Broken); }
        if buffer >= self.count { return Err(Fault::NoBuffer(buffer)); }
        if self.pending.is_some() || de2::pending(soc) { return Err(Fault::Busy); }
        de2::point(soc, self.buffers[buffer] as u32);
        self.pending = Some(Pending { buffer, at_us: soc.now_us(), line: line(soc) });
        Ok(())
    }

    /// The flip asked for, once the mixer loaded it: from then on the buffer scanned before is free. Without a load by
    /// the load point of the MISSED_FRAMES-th frame start, or in a frame's time more when the scan stops, the flip is
    /// given up.
    pub fn wait<S: Soc>(&mut self, soc: &mut S) -> Result<Flipped, Fault> {
        let Some(Pending { buffer, at_us, line: asked }) = self.pending else {
            let at = line(soc);
            return Ok(Flipped { buffer: self.front, frames: 0, waited_us: 0, asked_line: at, seen_line: at });
        };
        let deadline = at_us + (MISSED_FRAMES as u64 + 1) * self.scan.frame_us();
        // Frame starts are counted from the line at which the load was asked for.
        let (mut last, mut frames) = (asked, 0);
        loop {
            // The load before the line: a frame that started between the two reads is still counted.
            let loaded = !de2::pending(soc);
            let at = line(soc);
            if at < last { frames += 1; }
            last = at;
            if loaded {
                self.pending = None;
                self.front = buffer;
                return Ok(Flipped { buffer, frames, waited_us: soc.now_us() - at_us, asked_line: asked, seen_line: at });
            }
            if frames >= MISSED_FRAMES && !self.near_load(at) { return Err(self.give_up(soc, Fault::NotTaken { frames })); }
            if soc.now_us() >= deadline { return Err(self.give_up(soc, Fault::Stopped)); }
            soc.delay_us(self.pause(at));
        }
    }

    /// Back to the GOP's framebuffer, waited for: before the compositor draws there alone again.
    pub fn back<S: Soc>(&mut self, soc: &mut S) -> Result<Flipped, Fault> {
        if self.pending.is_some() { self.wait(soc)?; }
        if self.front == 0 { return self.wait(soc); }
        self.flip(soc, 0)?;
        self.wait(soc)
    }

    // Whether the mixer may load at line `at`: in the vertical blank, which lies at the counter's start or at its end
    // (where the counter starts is not documented), so the blank's length of lines either side of its wrap.
    fn near_load(&self, at: u32) -> bool {
        let blank = self.scan.total - self.scan.active;
        at <= blank + LOAD_SLACK_LINES || at + blank >= self.scan.total
    }

    // Sleep between load observations, or until just before the blank when most of a frame remains.
    fn pause(&self, at: u32) -> u32 {
        if self.near_load(at) { return LOAD_POLL_US; }
        let left = (self.scan.active - at) as u64 * self.scan.line_ns as u64 / 1000;
        if left > WAKE_EARLY_US + LOAD_POLL_US as u64 { (left - WAKE_EARLY_US) as u32 } else { LOAD_POLL_US }
    }

    // A flip the mixer did not take: the layer pointed back at the GOP's framebuffer with its load asked for again, so
    // whenever the mixer loads it shows the buffer the compositor draws into without flips. No more flips.
    fn give_up<S: Soc>(&mut self, soc: &mut S, fault: Fault) -> Fault {
        de2::point(soc, self.buffers[0] as u32);
        self.pending = None;
        self.broken = true;
        fault
    }
}
