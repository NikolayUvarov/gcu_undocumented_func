//! sunxi_display's page flip on the H5 (100004-DRV-0125) against a model of DE2's RT-mixer 0 and the TCON TV written
//! from the sources the issue names: the mixer's double-buffered OVL_UI registers, which it loads at a frame's load
//! point only while DOUBLE_BUFFER_RDY is set, clearing the bit when it has (Allwinner's DE2.0 Spec, 5.10.6.3 and
//! 5.10.8); its GLB registers, which are not double-buffered; and the TCON's line counter (0xFC, bits 11:0) moving at
//! 2720 pixels a line at 240 MHz over 1481 lines, U-Boot's 2560x1440 as 100004-MOB-0018 read it on the board. Where in
//! the blank the mixer loads is not documented: the tests take several load points and need the driver right for each.
//! The model says what the sources say, not what the board does (MC-12.1, MC-12.2): the board's run is phase 2.
#![allow(dead_code)]
#[path = "../sunxi_display/src/de2.rs"]
mod de2;
#[path = "../sunxi_display/src/flip.rs"]
mod flip;
#[path = "../sunxi_display/src/soc.rs"]
mod soc;
#[path = "../sunxi_display/src/tcon.rs"]
mod tcon;
#[path = "../display/src/timing.rs"]
mod timing;
#[path = "../common/abi.rs"]
mod abi;
#[path = "../common/fdt.rs"]
mod fdt;
#[path = "../common/nodes.rs"]
mod nodes;

use flip::{Fault, Flipped, Refusal, Region, Screen};
use soc::{Block, Soc};
use std::collections::BTreeMap;

// The registers as the sources give them, apart from the driver's constants so that a wrong one shows.
mod hw {
    // DE2.0 Spec 5.10.4 and 5.10.5: GLB at 0, OVL_UI channel 1 at 0x3000; its layer 0 and the high address bytes.
    pub const GLB_CTL: usize = 0x000;
    pub const GLB_STS: usize = 0x004;
    pub const GLB_DBUFFER: usize = 0x008;
    pub const GLB_SIZE: usize = 0x00C;
    pub const BLD_ROUTE: usize = 0x1080;
    pub const OVL_UI1: usize = 0x3000;
    pub const UI_ATTR: usize = 0x3000;
    pub const UI_MBSIZE: usize = 0x3004;
    pub const UI_COOR: usize = 0x3008;
    pub const UI_PITCH: usize = 0x300C;
    pub const UI_TOP_LADD: usize = 0x3010;
    pub const UI_TOP_HADD: usize = 0x3080;
    pub const UI_SIZE: usize = 0x3088;
    // The H5 manual's TCON0 (7.2.4, 7.2.5) and the H616 manual's TV_DEBUG_REG.
    pub const GCTL: usize = 0x00;
    pub const GINT0: usize = 0x04;
    pub const TCON1_CTL: usize = 0x90;
    pub const BASIC0: usize = 0x94;
    pub const BASIC4: usize = 0xA4;
    pub const DEBUG: usize = 0xFC;
}

// U-Boot's scan-out on the H5 as 100004-MOB-0018 read it at the prompt (2026-11-30).
const GOP: u64 = 0x5E00_0000;
const W: u32 = 2560;
const H: u32 = 1440;
const SIZE_1440P: u32 = 0x059F_09FF;
const MIXER: [(usize, u32); 9] = [
    (hw::GLB_CTL, 1), (hw::GLB_SIZE, SIZE_1440P), (hw::BLD_ROUTE, 0x1), (hw::UI_ATTR, 0x401), (hw::UI_MBSIZE, SIZE_1440P),
    (hw::UI_COOR, 0), (hw::UI_PITCH, 0x2800), (hw::UI_TOP_LADD, GOP as u32), (hw::UI_SIZE, SIZE_1440P),
];
const TCON: [(usize, u32); 9] = [
    (hw::GCTL, 0x8000_0000), (hw::GINT0, 0x0000_5000), (hw::TCON1_CTL, 0x8000_01E0), (hw::BASIC0, 0x09FF_059F), (0x98, 0x09FF_059F),
    (0x9C, 0x09FF_059F), (0xA0, 0x0A9F_006F), (hw::BASIC4, 0x0B92_0025), (0xA8, 0x001F_0004),
];
// Its timing: 2720 pixels a line at 240 MHz, 1481 lines a frame, the TCON's start delay 30 lines.
const PIXEL_MHZ: u64 = 240;
const H_TOTAL: u64 = 2720;
const V_TOTAL: u64 = 1481;
const START_DELAY: u32 = 30;
const LINE_PS: u64 = H_TOTAL * 1_000_000 / PIXEL_MHZ; // 11 333 333 ps
const FRAME_NS: u64 = LINE_PS * V_TOTAL / 1000; // 16 784.7 µs
// The back buffers' region: two frames of 2560 x 1440 x 4 bytes, below the GOP's framebuffer.
const REGION: u64 = 0x4A00_0000;
const FRAME: u64 = 2560 * 1440 * 4;

#[derive(Clone, Debug, PartialEq, Eq)]
enum Event { W32(Block, usize, u32), Load(u32, u64) }

struct Model {
    /// What reads return: the GLB registers, and the double-buffered OVL_UI registers as last written.
    mixer: BTreeMap<usize, u32>,
    /// The OVL_UI registers the mixer scans with, loaded from `mixer` at a load point while RDY is set.
    active: BTreeMap<usize, u32>,
    tcon: BTreeMap<usize, u32>,
    rdy: bool,
    log: Vec<Event>,
    now_ns: u64,
    /// The line scanned at time 0.
    phase: u64,
    /// The counter's line at which the mixer loads.
    load_line: u64,
    scanning: bool,
    frozen_line: u32,
    /// Load points the mixer lets pass while RDY is set; with `stuck`, all.
    skip: u32,
    stuck: bool,
    /// The next wait is stretched by this much (a late wake-up).
    stretch_ns: u64,
    reads: usize,
}

impl Model {
    fn new() -> Model {
        let mixer: BTreeMap<usize, u32> = MIXER.iter().copied().collect();
        let active = mixer.iter().filter(|(o, _)| **o >= hw::OVL_UI1).map(|(o, v)| (*o, *v)).collect();
        Model { mixer, active, tcon: TCON.iter().copied().collect(), rdy: false, log: Vec::new(), now_ns: 0, phase: 700,
                load_line: START_DELAY as u64, scanning: true, frozen_line: 0, skip: 0, stuck: false, stretch_ns: 0, reads: 0 }
    }
    fn lines(&self, ns: u64) -> u64 { ns * 1000 / LINE_PS + self.phase }
    fn line(&self) -> u32 { if self.scanning { (self.lines(self.now_ns) % V_TOTAL) as u32 } else { self.frozen_line } }
    // Time passes; at each load point the mixer loads what RDY asks for.
    fn advance(&mut self, ns: u64) {
        let point = |m: &Model, t: u64| (m.lines(t) + V_TOTAL - m.load_line) / V_TOTAL;
        let (before, after) = (point(self, self.now_ns), point(self, self.now_ns + ns));
        self.now_ns += ns;
        assert!(self.now_ns < 10_000_000_000, "the driver waits for ever");
        if !self.scanning { return; }
        for _ in before..after {
            if !self.rdy || self.stuck { continue; }
            if self.skip > 0 { self.skip -= 1; continue; }
            for (offset, value) in self.mixer.iter().filter(|(o, _)| **o >= hw::OVL_UI1) { self.active.insert(*offset, *value); }
            self.rdy = false;
            let at = self.now_ns;
            self.log.push(Event::Load(self.active[&hw::UI_TOP_LADD], at));
        }
    }
    // The time from now to the moment the counter shows `line`.
    fn until_line(&self, line: u32) -> u64 {
        let now = self.lines(self.now_ns) % V_TOTAL;
        let lines = (line as u64 + V_TOTAL - now) % V_TOTAL;
        // To the start of that line, plus a little: lines() floors.
        (lines * LINE_PS + LINE_PS / 2) / 1000 - (self.now_ns * 1000 % LINE_PS) / 1000
    }
    fn go_to_line(&mut self, line: u32) { let ns = self.until_line(line); self.advance(ns); assert_eq!(self.line(), line); }
    fn freeze(&mut self) { self.frozen_line = self.line(); self.scanning = false; }
    fn writes(&self) -> Vec<Event> { self.log.iter().filter(|e| matches!(e, Event::W32(..))).cloned().collect() }
    fn loads(&self) -> Vec<u32> { self.log.iter().filter_map(|e| if let Event::Load(a, _) = e { Some(*a) } else { None }).collect() }
    fn loaded_ns(&self) -> u64 { self.log.iter().rev().find_map(|e| if let Event::Load(_, t) = e { Some(*t) } else { None }).expect("a load") }
    fn scanned(&self) -> u32 { self.active[&hw::UI_TOP_LADD] }
}

impl Soc for Model {
    fn read32(&mut self, block: Block, offset: usize) -> u32 {
        self.advance(100);
        self.reads += 1;
        match (block, offset) {
            (Block::De2Mixer, hw::GLB_DBUFFER) => self.rdy as u32,
            (Block::De2Mixer, _) => *self.mixer.get(&offset).unwrap_or(&0),
            (Block::H5Tcon, hw::DEBUG) => 0x2000_0000 | self.line(),
            (Block::H5Tcon, _) => *self.tcon.get(&offset).unwrap_or(&0),
            _ => panic!("{:?} is no block of the H5's flip", block),
        }
    }
    fn write32(&mut self, block: Block, offset: usize, value: u32) {
        assert!(offset + 4 <= block.window().1, "{:?} +{:#x} lies past the window the driver asks for", block, offset);
        self.log.push(Event::W32(block, offset, value));
        match (block, offset) {
            (Block::De2Mixer, hw::GLB_DBUFFER) => { if value & 1 != 0 { self.rdy = true; } }
            (Block::De2Mixer, _) => { self.mixer.insert(offset, value); }
            (Block::H5Tcon, _) => { self.tcon.insert(offset, value); }
            _ => panic!("{:?} is no block of the H5's flip", block),
        }
    }
    fn read8(&mut self, offset: usize) -> u8 { panic!("a byte read at {:#x}: no HDMI controller on the flip's path", offset) }
    fn write8(&mut self, offset: usize, _value: u8) { panic!("a byte write at {:#x}: no HDMI controller on the flip's path", offset) }
    fn now_us(&mut self) -> u64 { self.advance(100); self.now_ns / 1000 }
    fn delay_us(&mut self, us: u32) { let stretch = std::mem::take(&mut self.stretch_ns); self.advance(us as u64 * 1000 + stretch); }
}

fn screen() -> Screen { Screen { width: W, height: H, stride: W, fb: None } }
fn region() -> Region { Region { physical: REGION, len: 2 * FRAME } }
fn adopted(model: &mut Model) -> flip::Flipper { flip::adopt(model, screen(), region()).expect("U-Boot's scan-out taken") }

// Nothing of U-Boot's mode but the layer's address changed: every other mixer register, shadow and scanned, and every
// TCON register as U-Boot left them, and the TCON never written.
fn untouched_but_the_address(model: &Model) {
    for (offset, value) in MIXER.iter().filter(|(o, _)| *o != hw::UI_TOP_LADD) {
        assert_eq!(model.mixer[offset], *value, "the mixer's {:#x} changed", offset);
        if *offset >= hw::OVL_UI1 { assert_eq!(model.active[offset], *value, "the mixer scans with {:#x} changed", offset); }
    }
    assert_eq!(model.mixer.len(), MIXER.len(), "a mixer register U-Boot did not set was written");
    for (offset, value) in TCON { assert_eq!(model.tcon[&offset], value, "the TCON's {:#x} changed", offset); }
    assert!(!model.log.iter().any(|e| matches!(e, Event::W32(Block::H5Tcon, ..))), "the TCON was written: {:?}", model.log);
    assert!(model.writes().iter().all(|e| matches!(e, Event::W32(Block::De2Mixer, hw::UI_TOP_LADD | hw::GLB_DBUFFER, _))), "{:?}", model.writes());
}

#[test]
fn u_boots_scan_out_is_taken_as_it_is_and_nothing_is_written() {
    for fb in [None, Some(GOP)] {
        let mut model = Model::new();
        let f = flip::adopt(&mut model, Screen { fb, ..screen() }, region()).expect("taken");
        assert_eq!((f.buffers, f.count, f.front), ([GOP, REGION, REGION + FRAME, 0], 3, 0));
        assert_eq!((f.scan.total, f.scan.active, f.scan.start_delay), (1481, 1440, START_DELAY));
        // Within 0.3 %: a microsecond's clock over 512 lines.
        assert!(f.scan.line_ns.abs_diff((LINE_PS / 1000) as u32) <= 34, "a line every {} ns", f.scan.line_ns);
        assert!(f.scan.frame_us().abs_diff(FRAME_NS / 1000) <= 50, "a frame every {} us", f.scan.frame_us());
        assert_eq!(model.log, vec![], "adopt writes nothing");
    }
    // A third buffer when the region holds one; a fourth never.
    for (len, count) in [(FRAME, 2), (3 * FRAME, 4), (5 * FRAME, 4)] {
        let mut model = Model::new();
        assert_eq!(flip::adopt(&mut model, screen(), Region { physical: REGION - 2 * FRAME, len }).expect("taken").count, count);
    }
}

#[test]
fn what_is_not_u_boots_scan_out_is_refused_unwritten() {
    let layer = |attr: u32, size: u32, pitch: u32, address: u64| Refusal::Layer(de2::Layer { attr, size, pitch, address });
    let cases: Vec<(&str, Box<dyn Fn(&mut Model, &mut Screen, &mut Region)>, Refusal)> = vec![
        ("mixer off", Box::new(|m, _, _| { m.mixer.insert(hw::GLB_CTL, 0); }), Refusal::MixerOff),
        ("mixer at 1080p", Box::new(|m, _, _| { m.mixer.insert(hw::GLB_SIZE, 0x0437_077F); }), Refusal::MixerSize(0x0437_077F)),
        ("layer off", Box::new(|m, _, _| { m.mixer.insert(hw::UI_ATTR, 0x400); }), layer(0x400, SIZE_1440P, 0x2800, GOP)),
        ("RGB565", Box::new(|m, _, _| { m.mixer.insert(hw::UI_ATTR, 0xA01); }), layer(0xA01, SIZE_1440P, 0x2800, GOP)),
        ("fields apart", Box::new(|m, _, _| { m.mixer.insert(hw::UI_ATTR, 0x80_0401); }), layer(0x80_0401, SIZE_1440P, 0x2800, GOP)),
        ("layer smaller", Box::new(|m, _, _| { m.mixer.insert(hw::UI_MBSIZE, 0x0437_09FF); }), layer(0x401, 0x0437_09FF, 0x2800, GOP)),
        ("pitch", Box::new(|m, _, _| { m.mixer.insert(hw::UI_PITCH, 0x3000); }), layer(0x401, SIZE_1440P, 0x3000, GOP)),
        ("stride", Box::new(|_, s, _| { s.stride = 2816; }), layer(0x401, SIZE_1440P, 0x2800, GOP)),
        ("above 4 GiB", Box::new(|m, _, _| { m.mixer.insert(hw::UI_TOP_HADD, 1); }), Refusal::Address(0x1_0000_0000 | GOP)),
        ("not the GOP's", Box::new(|_, s, _| { s.fb = Some(0x5F00_0000); }), Refusal::Address(GOP)),
        ("region small", Box::new(|_, _, r| { r.len = FRAME - 4096; }), Refusal::Region),
        ("region high", Box::new(|_, _, r| { r.physical = 0xFF00_0000; }), Refusal::Region),
        ("region on the GOP's", Box::new(|_, _, r| { r.physical = GOP - 4096; }), Refusal::Region),
        ("TCON off", Box::new(|m, _, _| { m.tcon.insert(hw::GCTL, 0); }), Refusal::TconOff),
        ("channel 1 off", Box::new(|m, _, _| { m.tcon.insert(hw::TCON1_CTL, 0x1E0); }), Refusal::TconOff),
        ("TCON at 1080 lines", Box::new(|m, _, _| { m.tcon.insert(hw::BASIC0, 0x09FF_0437); }), Refusal::TconLines(1080)),
        ("no blank", Box::new(|m, _, _| { m.tcon.insert(hw::BASIC4, 0x0B40_0025); }), Refusal::TconLines(1440)),
        ("scan stopped", Box::new(|m, _, _| { m.freeze(); }), Refusal::Stopped),
        ("a load that never comes", Box::new(|m, _, _| { m.rdy = true; m.stuck = true; }), Refusal::Pending),
    ];
    for (name, change, want) in cases {
        let (mut model, mut s, mut r) = (Model::new(), screen(), region());
        change(&mut model, &mut s, &mut r);
        assert_eq!(flip::adopt(&mut model, s, r).map(|f| f.buffers), Err(want), "{}", name);
        assert_eq!(model.writes(), vec![], "{}: nothing written", name);
    }
    // A load asked for before, which comes, is waited out.
    let mut model = Model::new();
    model.rdy = true;
    assert!(flip::adopt(&mut model, screen(), region()).is_ok());
    assert_eq!((model.rdy, model.writes()), (false, vec![]));
}

#[test]
fn a_flip_writes_the_address_then_the_load_and_nothing_else() {
    let mut model = Model::new();
    let mut f = adopted(&mut model);
    model.go_to_line(700);
    f.flip(&mut model, 1).expect("asked for");
    assert_eq!(model.writes(), vec![Event::W32(Block::De2Mixer, hw::UI_TOP_LADD, REGION as u32), Event::W32(Block::De2Mixer, hw::GLB_DBUFFER, 1)]);
    // Double-buffered: the mixer still scans the GOP's framebuffer until it loads.
    assert_eq!((model.scanned(), model.rdy), (GOP as u32, true));
    let done = f.wait(&mut model).expect("flipped");
    assert_eq!((done.buffer, f.front, model.scanned(), model.loads()), (1, 1, REGION as u32, vec![REGION as u32]));
    untouched_but_the_address(&model);
}

#[test]
fn the_flip_is_seen_once_the_mixer_loaded_it_and_soon_after() {
    // The load point anywhere in the blank, which lies at the counter's start or end; the flip asked anywhere in a frame.
    for load_line in [0, 12, START_DELAY as u64, 41, 1440, 1478] {
        for asked in [3, 11, 13, 29, 31, 45, 400, 1100, 1440, 1470, 1480] {
            let mut model = Model::new();
            model.load_line = load_line;
            let mut f = adopted(&mut model);
            model.go_to_line(asked);
            f.flip(&mut model, 1).expect("asked for");
            let done = f.wait(&mut model).expect("flipped");
            let case = format!("load at line {}, asked at line {}", load_line, asked);
            // Never before the load: the mixer scans the buffer when the driver says so.
            assert_eq!((model.scanned(), model.loads().len()), (REGION as u32, 1), "{}", case);
            // The counter's wraps between: none when asked before the load point of its count, else one.
            assert_eq!(done.frames, if (asked as u64) < load_line { 0 } else { 1 }, "{}", case);
            // Seen within a few short waits of the load.
            let late = model.now_ns - model.loaded_ns();
            assert!(late <= 3 * flip::POLL_US as u64 * 1000, "{}: seen {} us after the load", case, late / 1000);
        }
    }
}

#[test]
fn a_flip_asked_just_after_the_load_point_waits_a_whole_frame() {
    // The missed vertical blank: asked one line after the mixer loaded, the flip comes a frame later, not at the next
    // frame's start before the load point.
    let mut model = Model::new();
    let mut f = adopted(&mut model);
    model.go_to_line(START_DELAY + 1);
    f.flip(&mut model, 2).expect("asked for");
    let reads = model.reads;
    let done = f.wait(&mut model).expect("flipped");
    assert_eq!((done.buffer, done.frames, model.scanned()), (2, 1, (REGION + FRAME) as u32));
    assert!(done.waited_us * 1000 >= FRAME_NS - LINE_PS / 1000 - 1000 && done.waited_us * 1000 <= FRAME_NS + 200_000, "{} us", done.waited_us);
    // Asleep for most of the frame: short waits only around the blank.
    assert!(model.reads - reads <= 150, "{} reads in a frame's wait", model.reads - reads);
}

#[test]
fn frame_starts_are_counted_from_the_flip_not_from_the_wait() {
    // The compositor may answer its client between the flip and the wait: a frame start in between still counts.
    let mut model = Model::new();
    model.load_line = 1478;
    let mut f = adopted(&mut model);
    model.go_to_line(1479);
    f.flip(&mut model, 1).expect("asked for");
    model.go_to_line(5);
    assert_eq!(f.wait(&mut model).map(|d| (d.buffer, d.frames)), Ok((1, 1)));
}

#[test]
fn a_frame_the_mixer_lets_pass_is_waited_through() {
    for (load_line, skip, frames) in [(30, 1, 2), (30, 2, 3), (1440, 1, 1), (1440, 2, 2)] { // two let go: loaded in the third blank
        let mut model = Model::new();
        model.load_line = load_line;
        let mut f = adopted(&mut model);
        model.go_to_line(900);
        model.skip = skip;
        f.flip(&mut model, 1).expect("asked for");
        let done = f.wait(&mut model).expect("flipped after the frames let pass");
        assert_eq!((done.frames, model.scanned()), (frames, REGION as u32), "{} frames let go, the load at line {}", skip, load_line);
    }
}

#[test]
fn a_flip_the_mixer_never_loads_is_given_up_after_three_frames() {
    let mut model = Model::new();
    let mut f = adopted(&mut model);
    model.go_to_line(900);
    model.stuck = true;
    f.flip(&mut model, 1).expect("asked for");
    let start = model.now_ns;
    assert_eq!(f.wait(&mut model), Err(Fault::NotTaken { frames: flip::MISSED_FRAMES }));
    let took = model.now_ns - start;
    // Asked at line 900: the third frame start's load window ends some 2.4 frames later.
    assert!(took > 2 * FRAME_NS && took < 3 * FRAME_NS, "given up after {} us", took / 1000);
    // The layer pointed back at the GOP's framebuffer, its load asked for: whenever the mixer loads, it shows that.
    assert_eq!(model.writes()[2..], [Event::W32(Block::De2Mixer, hw::UI_TOP_LADD, GOP as u32), Event::W32(Block::De2Mixer, hw::GLB_DBUFFER, 1)]);
    assert_eq!((model.mixer[&hw::UI_TOP_LADD], model.rdy), (GOP as u32, true));
    // No more flips.
    let before = model.writes().len();
    model.stuck = false;
    model.advance(FRAME_NS);
    assert_eq!(f.flip(&mut model, 2), Err(Fault::Broken));
    assert_eq!((model.writes().len(), model.scanned()), (before, GOP as u32));
}

#[test]
fn a_scan_that_stops_is_given_up_by_the_clock() {
    let mut model = Model::new();
    let mut f = adopted(&mut model);
    model.go_to_line(900);
    f.flip(&mut model, 1).expect("asked for");
    model.freeze();
    let start = model.now_ns;
    assert_eq!(f.wait(&mut model), Err(Fault::Stopped));
    let took = model.now_ns - start;
    // Four frames after the flip was asked for, seen at the end of the wait that passes them.
    assert!(took >= 4 * FRAME_NS - 1_000_000 && took <= 5 * FRAME_NS, "given up after {} us", took / 1000);
    assert_eq!((model.mixer[&hw::UI_TOP_LADD], model.rdy), (GOP as u32, true));
}

#[test]
fn a_flip_while_a_load_is_pending_is_refused_unwritten() {
    let mut model = Model::new();
    let mut f = adopted(&mut model);
    f.flip(&mut model, 1).expect("asked for");
    assert_eq!(f.flip(&mut model, 2), Err(Fault::Busy));
    assert_eq!(model.writes().len(), 2, "the second flip wrote nothing");
    // Loaded but not yet waited for: still refused, so the buffer on screen is never lost track of.
    model.advance(2 * FRAME_NS);
    assert_eq!((model.rdy, f.flip(&mut model, 2)), (false, Err(Fault::Busy)));
    assert_eq!(model.writes().len(), 2);
    f.wait(&mut model).expect("the first flipped");
    // A load someone else asked for, pending: not overwritten either.
    model.rdy = true;
    assert_eq!(f.flip(&mut model, 2), Err(Fault::Busy));
    assert_eq!(model.writes().len(), 2);
    model.rdy = false;
    // No such buffer.
    assert_eq!(f.flip(&mut model, 3), Err(Fault::NoBuffer(3)));
    assert_eq!(model.writes().len(), 2);
    untouched_but_the_address(&model);
}

#[test]
fn buffers_take_turns_and_back_returns_to_the_gops() {
    let mut model = Model::new();
    let mut f = adopted(&mut model);
    for (buffer, address) in [(1, REGION), (2, REGION + FRAME), (0, GOP), (2, REGION + FRAME)] {
        f.flip(&mut model, buffer).expect("asked for");
        assert_eq!(f.wait(&mut model).map(|d| d.buffer), Ok(buffer));
        assert_eq!((f.front, model.scanned()), (buffer, address as u32));
        model.advance(5_000_000);
    }
    assert_eq!(f.back(&mut model).map(|d| d.buffer), Ok(0));
    assert_eq!((f.front, model.scanned()), (0, GOP as u32));
    // Already there: nothing written.
    let before = model.writes().len();
    assert_eq!(f.back(&mut model), Ok(Flipped { buffer: 0, frames: 0, waited_us: 0 }));
    assert_eq!(model.writes().len(), before);
    // A flip still pending is waited for first.
    f.flip(&mut model, 1).expect("asked for");
    assert_eq!(f.back(&mut model).map(|d| d.buffer), Ok(0));
    assert_eq!(model.loads().last(), Some(&(GOP as u32)));
    assert!(model.loads().ends_with(&[REGION as u32, GOP as u32]));
    untouched_but_the_address(&model);
}

#[test]
fn a_driver_started_again_finds_a_buffer_of_the_region_on_the_screen() {
    for (fb, want) in [(Some(GOP), Ok(2)), (None, Err(Refusal::Address(REGION + FRAME)))] {
        let mut model = Model::new();
        model.mixer.insert(hw::UI_TOP_LADD, (REGION + FRAME) as u32);
        model.active.insert(hw::UI_TOP_LADD, (REGION + FRAME) as u32);
        let taken = flip::adopt(&mut model, Screen { fb, ..screen() }, region());
        assert_eq!(taken.as_ref().map(|f| f.front).map_err(|e| *e), want);
        let Ok(mut f) = taken else { assert_eq!(model.writes(), vec![]); continue };
        assert_eq!(f.buffers[0], GOP);
        assert_eq!(f.back(&mut model).map(|d| d.buffer), Ok(0));
        assert_eq!(model.scanned(), GOP as u32);
    }
}

#[test]
fn the_line_period_survives_a_stretched_wait() {
    // One wait of the measurement comes back 20 ms late, past a whole frame: the middle of three measurements holds.
    let mut model = Model::new();
    model.stretch_ns = 20_000_000;
    let f = adopted(&mut model);
    assert!(f.scan.line_ns.abs_diff((LINE_PS / 1000) as u32) <= 34, "a line every {} ns", f.scan.line_ns);
}

#[test]
fn the_h5s_tree_has_the_mixer_and_the_tcon_the_driver_reads() {
    // U-Boot's tree for the Zero Plus2, as on the card (tests/data/fdt): DE2's mixer 0 and the TCON TV, enabled, the
    // driver's windows inside them, sharing their pages with no other node; RAM starts at 0x40000000.
    let blob = &include_bytes!("data/fdt/orangepi-zero-plus2-h5.dtb")[..];
    let tree = fdt::Tree::open(blob).expect("a tree");
    let mut list = nodes::Nodes::new();
    fdt::devices(&tree, |d| { list.add(d.compatible, 0, &d.regs[..d.reg_count], &d.lines[..d.line_count]); });
    let find = |name: &str| list.iter().position(|n| n.compatible() == name.as_bytes()).unwrap_or_else(|| panic!("no {} node", name));
    let (mixer, tcon) = (find("allwinner,sun8i-h3-de2-mixer-0"), find("allwinner,sun8i-h3-tcon-tv"));
    assert_eq!(list.get(mixer).unwrap().regs[0], [0x0110_0000, 0x10_0000]);
    assert_eq!(list.get(tcon).unwrap().regs[0], [0x01C0_C000, 0x1000]);
    assert_eq!(list.line(tcon, 0), Some(86), "the TCON's line, not lent: the driver polls");
    for (node, block) in [(mixer, Block::De2Mixer), (tcon, Block::H5Tcon)] {
        let [base, size] = list.get(node).unwrap().regs[0];
        let (at, need) = block.window();
        assert!(at >= base && at + need as u64 <= base + size && at + (need as u64) < 0x4000_0000, "{:?}", block);
        assert_eq!(list.sharers(node, 0).count(), 0, "{:?}'s pages are shared", block);
    }
    // What the driver reads lies in its windows: the mixer's last register, the TCON's line counter.
    assert!(de2::UI_SIZE + 4 <= Block::De2Mixer.window().1 && tcon::DEBUG + 4 <= Block::H5Tcon.window().1);
}
