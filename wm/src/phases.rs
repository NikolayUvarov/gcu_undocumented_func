//! What the background's frames spend their time on (000-APP-0188): the aquarium's simulation, its scene, the scene's
//! expansion into the screen's pixels, the composition around it (the windows, the pointer, the desk shown), the
//! information read once a second, the wait for the next frame, and the rest of wm's loop (input, the windows' programs,
//! the broker). Over a span of frames, each phase's share of a frame on average, and the cells the expansion drew and
//! those it kept as they were. No system calls: tests/wm_host.rs.
use alloc::format;
use alloc::string::String;

/// The phases timed; the rest of a span is the loop's other work.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Phase { Simulation, Scene, Expansion, Composition, Information, Waiting }

/// The phases as the log names them, in their order.
pub const NAMES: [&str; 6] = ["SIMULATION", "SCENE", "EXPANSION", "COMPOSITION", "INFORMATION", "WAITING"];

/// A span from `since` (ns): its frames, each phase's ns, the waits asked (ms), the cells drawn and kept.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Phases { pub since: u64, pub frames: u64, pub ns: [u64; 6], pub asked_ms: u64, pub drawn: u64, pub kept: u64 }

impl Phases {
    /// A span starting at `now` (ns).
    pub fn new(now: u64) -> Self { Self { since: now, ..Self::default() } }

    /// `ns` spent on `phase`.
    pub fn add(&mut self, phase: Phase, ns: u64) { self.ns[phase as usize] += ns; }

    /// A frame of the background, its expansion having drawn `drawn` cells and kept `kept`.
    pub fn frame(&mut self, drawn: usize, kept: usize) { (self.frames, self.drawn, self.kept) = (self.frames + 1, self.drawn + drawn as u64, self.kept + kept as u64); }

    /// The span up to `now` (ns), a frame's share of each phase; None without a frame.
    /// `40 FRAMES IN 2.0 S, ONE EVERY 50.0 MS: SIMULATION 1.0, SCENE 9.5, …, WAITING 20.1 (19 ASKED), THE REST 0.6 MS A FRAME; 3000 CELLS DRAWN AND 1000 KEPT A FRAME`
    pub fn line(&self, now: u64) -> Option<String> {
        if self.frames == 0 { return None; }
        let wall = now.saturating_sub(self.since);
        let rest = wall.saturating_sub(self.ns.iter().sum());
        let each = |ns: u64| tenths(ns / self.frames / 100_000);
        let mut line = format!("{} FRAMES IN {} S, ONE EVERY {} MS:", self.frames, tenths(wall / 100_000_000), each(wall));
        for (i, name) in NAMES.iter().enumerate() {
            line.push_str(&format!(" {} {}", name, each(self.ns[i])));
            line.push_str(if i + 1 == NAMES.len() { "" } else { "," });
        }
        line.push_str(&format!(" ({} ASKED), THE REST {} MS A FRAME; {} CELLS DRAWN AND {} KEPT A FRAME", self.asked_ms / self.frames, each(rest), self.drawn / self.frames, self.kept / self.frames));
        Some(line)
    }
}

// Tenths as a number with one decimal: 123 → 12.3.
fn tenths(t: u64) -> String { format!("{}.{}", t / 10, t % 10) }

/// The spans timed at once: the minute the log's frame line covers, and a reef run's ten seconds and its whole.
#[derive(Clone, Debug, Default)]
pub struct Spans { pub minute: Phases, pub part: Option<Phases>, pub all: Option<Phases> }

impl Spans {
    /// Each span present.
    fn each(&mut self) -> impl Iterator<Item = &mut Phases> { core::iter::once(&mut self.minute).chain(self.part.as_mut()).chain(self.all.as_mut()) }

    /// `ns` spent on `phase`, in every span.
    pub fn add(&mut self, phase: Phase, ns: u64) { for s in self.each() { s.add(phase, ns); } }

    /// A wait of `asked` ms.
    pub fn asked(&mut self, asked: usize) { for s in self.each() { s.asked_ms += asked as u64; } }

    /// A frame, in every span.
    pub fn frame(&mut self, drawn: usize, kept: usize) { for s in self.each() { s.frame(drawn, kept); } }
}

/// Which cells the expansion draws again (000-APP-0188): the reef's cells as last drawn, None where the screen may hold
/// something else there (another picture, the information, a window, the pointer, another program's drawing).
#[derive(Clone, Debug, Default)]
pub struct Drawn<T> { cells: alloc::vec::Vec<Option<T>> }

impl<T: Copy + PartialEq> Drawn<T> {
    /// Nothing known: every cell is drawn at its next frame.
    pub fn forget(&mut self) { self.cells.clear(); }

    /// Cell `index` may show something else now.
    pub fn stale(&mut self, index: usize) { if let Some(c) = self.cells.get_mut(index) { *c = None; } }

    /// Whether cell `index` of a grid of `count` must be drawn to show `cell` (None: not the reef's); it is then taken
    /// as drawn.
    pub fn draw(&mut self, index: usize, count: usize, cell: Option<T>) -> bool {
        if self.cells.len() != count { self.cells = alloc::vec![None; count]; }
        let Some(slot) = self.cells.get_mut(index) else { return true };
        if cell.is_some() && *slot == cell { return false; }
        *slot = cell;
        true
    }
}
