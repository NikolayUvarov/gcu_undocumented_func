//! A repeatable run of the aquarium (000-APP-0180): `wm reef SECONDS [key=value ...]` draws the reef with
//! data/wm.conf's settings and the keys given over them, unsaved, for that many seconds; it logs the settings it used,
//! then every ten seconds and in sum the frames a second, a frame's cost, the fish and the points drawn for them, and
//! the intelligence's backend and decisions; then wm leaves.
use crate::aquarium::Aquarium;
use crate::background::Config;
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

/// Seconds a run lasts when not said, and at most.
pub const SECONDS: (u32, u32) = (60, 3600);
/// Seconds between a run's lines.
pub const EVERY_S: usize = 10;

/// A run: how long, and the keys given over data/wm.conf's, as its lines.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Run { pub seconds: u32, pub lines: String }

/// The run wm's arguments ask for: None when they do not start with `reef`; else its seconds and keys, or what is wrong.
pub fn asked(args: &str) -> Option<Result<Run, String>> {
    let mut words = args.split(|c: char| c.is_whitespace() || c == ',').filter(|w| !w.is_empty());
    if words.next() != Some("reef") { return None; }
    let mut run = Run { seconds: SECONDS.0, lines: String::new() };
    for (i, word) in words.enumerate() {
        match word.split_once('=') {
            Some((key, value)) if !key.is_empty() => { run.lines.push_str(key); run.lines.push_str(" = "); run.lines.push_str(value); run.lines.push('\n'); }
            None if i == 0 => match word.parse::<u32>().ok().filter(|s| (1..=SECONDS.1).contains(s)) {
                Some(s) => run.seconds = s,
                None => return Some(Err(format!("wm reef: {} is not 1 to {} seconds", word, SECONDS.1))),
            },
            _ => return Some(Err(format!("wm reef: {} is not key=value (data/wm.conf's keys, such as aquarium-seed=2026)", word))),
        }
    }
    Some(Ok(run))
}

/// The settings a run uses: `config` with the run's keys over it and the aquarium as the background whatever they
/// say; each key not understood is named with why.
pub fn over(config: &Config, run: &Run) -> (Config, Vec<String>) {
    let base = config.format();
    let skip = base.lines().count();
    let (used, problems) = Config::parse(&format!("{}{}background = aquarium\n", base, run.lines));
    let keys: Vec<&str> = run.lines.lines().collect();
    let named = problems.into_iter().map(|p| match p.strip_prefix("line ").and_then(|r| r.split_once(": ")).and_then(|(n, why)| Some((n.parse::<usize>().ok()?, why))) {
        Some((n, why)) if n > skip && n - skip <= keys.len() => format!("wm reef: {}: {}", keys[n - skip - 1], why),
        _ => p,
    }).collect();
    (used, named)
}

/// What the run counts, since its start and since its last line: frames, their ms and the most, fish and points.
#[derive(Clone, Copy, Debug, Default)]
struct Span { frames: usize, ms: usize, worst: usize, points: usize, fish: usize, since: usize }

/// A run's frames as they come, from its start.
#[derive(Debug)]
pub struct Tally { seconds: u32, all: Span, part: Span }

impl Tally {
    /// The run starting at `now` (ms since boot).
    pub fn new(run: &Run, now: usize) -> Self { Self { seconds: run.seconds, all: Span { since: now, ..Span::default() }, part: Span { since: now, ..Span::default() } } }

    /// A frame of `ms` ending at `now`: the line due every `EVERY_S` seconds, if this frame ends one.
    pub fn add(&mut self, ms: usize, now: usize, scene: &Aquarium) -> Option<String> {
        let fish = scene.world().fish.len();
        for s in [&mut self.all, &mut self.part] {
            (s.frames, s.ms, s.worst, s.points, s.fish) = (s.frames + 1, s.ms + ms, s.worst.max(ms), s.points + scene.drawn, s.fish.max(fish));
        }
        if now < self.part.since + EVERY_S * 1000 && !self.done(now) { return None; }
        self.rest(now, scene)
    }

    /// The line for the frames since the last one, if any: at the run's end, which may come between frames.
    pub fn rest(&mut self, now: usize, scene: &Aquarium) -> Option<String> {
        if self.part.frames == 0 { return None; }
        let line = format!("[WM] REEF {} S: {}; {}", now.saturating_sub(self.all.since) / 1000, span_line(&self.part, now), brain_line(scene));
        self.part = Span { since: now, ..Span::default() };
        Some(line)
    }

    /// Whether the run's time is up at `now`.
    pub fn done(&self, now: usize) -> bool { now >= self.all.since + self.seconds as usize * 1000 }

    /// The run in sum, at `now`.
    pub fn summary(&self, now: usize, scene: &Aquarium) -> String {
        format!("[WM] REEF RUN DONE: {} FRAMES IN {} S; {}; {}, {} MS DROPPED", self.all.frames, now.saturating_sub(self.all.since) / 1000, span_line(&self.all, now), brain_line(scene),
                scene.dropped_ms)
    }
}

// A span's frames a second (two decimals), a frame's cost on average and at most, the fish and the points a frame.
fn span_line(s: &Span, now: usize) -> String {
    let fps100 = s.frames * 100_000 / now.saturating_sub(s.since).max(1);
    format!("{}.{:02} FRAMES A SECOND, {} MS A FRAME ON AVERAGE, {} MS AT MOST, {} FISH AT MOST, {} POINTS A FRAME FOR THEM", fps100 / 100, fps100 % 100,
            s.ms / s.frames.max(1), s.worst, s.fish, s.points / s.frames.max(1))
}

// The intelligence's part: its backend and decisions while on; off or refused, the rules.
fn brain_line(scene: &Aquarium) -> String {
    match scene.mind() {
        Some(Ok(backend)) => { let b = &scene.brain; format!("{}: {} DECISIONS, {} PUT OFF, {} US A STEP ON AVERAGE", backend.name().to_uppercase(), b.made, b.put_off, b.spent_us / b.steps.max(1)) }
        _ => String::from("NO DECISIONS: THE FISH STEER BY THEIR RULES"),
    }
}
