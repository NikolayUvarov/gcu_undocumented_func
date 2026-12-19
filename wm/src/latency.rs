//! Where an input's time goes in `wm` (205-APP-0193). For each pass of wm's loop that read input: the longest the input
//! can have waited before wm read it, the time from the read to its frame, the frame up to its pixels handed on, and the
//! three together; each minute the median, the 95th percentile and the worst of each, the events read and the most in one
//! pass, and the passes that had a background frame in them or just before; and the sleeps that ended late, as an input
//! that came during one waited too. No keys and no contents are kept. No system calls: tests/wm_host.rs.
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

/// The stages as the log names them, in their order.
pub const STAGES: [&str; 4] = ["WAITING AT MOST", "TO ITS FRAME", "ITS FRAME", "IN ALL"];

/// The samples kept of a stage in a span; more are thinned evenly, the worst and the count kept exactly.
pub const KEPT: usize = 1024;

/// A span's length before its line is due (ns).
pub const SPAN_NS: u64 = 60_000_000_000;

/// How far past the time asked a sleep ends before it counts as late (ns): the waiting stage leaves a sleep out, as an
/// input ends it at once, so a wake that came late is counted apart.
pub const LATE_NS: u64 = 10_000_000;

/// One stage's times (ns): at most `KEPT` of them, every `stride`th of those seen, and the worst of all.
#[derive(Clone, Debug, Default)]
pub struct Samples { kept: Vec<u64>, stride: u64, seen: u64, worst: u64 }

impl Samples {
    /// A time; when `KEPT` are held, every other one goes and the stride doubles.
    pub fn add(&mut self, ns: u64) {
        self.worst = self.worst.max(ns);
        let stride = self.stride.max(1);
        if self.seen % stride == 0 {
            if self.kept.len() >= KEPT {
                let mut at = 0;
                self.kept.retain(|_| { at += 1; at % 2 == 1 });
                self.stride = stride * 2;
            }
            if self.seen % self.stride.max(1) == 0 { self.kept.push(ns); }
        }
        self.seen += 1;
    }

    /// The times seen.
    pub fn seen(&self) -> u64 { self.seen }

    /// The times held.
    pub fn held(&self) -> usize { self.kept.len() }

    /// The worst time seen.
    pub fn worst(&self) -> u64 { self.worst }

    /// The `p`th percentile of the times held (nearest rank), None without one.
    pub fn percentile(&self, p: u64) -> Option<u64> {
        if self.kept.is_empty() { return None; }
        let mut sorted = self.kept.clone();
        sorted.sort_unstable();
        let rank = (p.min(100) * sorted.len() as u64).div_ceil(100).max(1);
        Some(sorted[rank as usize - 1])
    }

    // `p50/p95/worst` in ms with one decimal.
    fn text(&self) -> String {
        let ms = |ns: u64| { let t = ns / 100_000; format!("{}.{}", t / 10, t % 10) };
        format!("{}/{}/{}", ms(self.percentile(50).unwrap_or(0)), ms(self.percentile(95).unwrap_or(0)), ms(self.worst))
    }
}

/// One pass that read input: its stages (ns), its events, and whether a background frame was drawn in it or in the pass
/// before (the input may have come while that one was drawn).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Pass { pub waiting: u64, pub to_frame: u64, pub frame: u64, pub events: u32, pub background: bool }

/// The loop's stamps the trace needs (ns): when it last found no input, how long it slept since, and whether it drew a
/// background frame in its last pass.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Stamps { pub emptied: Option<u64>, pub slept: u64, pub background: bool }

impl Stamps {
    /// The longest an input read at `read` can have waited in wm: the time wm was awake since it last found no input, as
    /// an input ends its sleep at once; 0 before the first read.
    pub fn waiting(&self, read: u64) -> u64 { self.emptied.map_or(0, |e| read.saturating_sub(e).saturating_sub(self.slept)) }

    /// The input read to its end at `emptied`; the sleep counted from there.
    pub fn read(&mut self, emptied: u64) { (self.emptied, self.slept) = (Some(emptied), 0); }

    /// A sleep of `ns`.
    pub fn sleep(&mut self, ns: u64) { self.slept += ns; }
}

/// A span from `since` (ns): its passes with input, their events and the most in one, each stage's times, the total of
/// those with a background frame, and the sleeps that ended late with the most past the time asked (ns).
#[derive(Clone, Debug, Default)]
pub struct Latency { pub since: u64, pub passes: u64, pub events: u64, pub most: u32, stages: [Samples; 4], background: Samples, pub late: u64, pub late_worst: u64 }

impl Latency {
    /// A span starting at `now` (ns).
    pub fn new(now: u64) -> Self { Self { since: now, ..Self::default() } }

    /// A pass that read input.
    pub fn add(&mut self, pass: Pass) {
        let total = pass.waiting + pass.to_frame + pass.frame;
        for (stage, ns) in self.stages.iter_mut().zip([pass.waiting, pass.to_frame, pass.frame, total]) { stage.add(ns); }
        if pass.background { self.background.add(total); }
        (self.passes, self.events, self.most) = (self.passes + 1, self.events + pass.events as u64, self.most.max(pass.events));
    }

    /// A sleep of `asked` that took `slept` (ns): late when it ended more than `LATE_NS` past the time asked.
    pub fn slept(&mut self, asked: u64, slept: u64) {
        let past = slept.saturating_sub(asked);
        if past > LATE_NS { (self.late, self.late_worst) = (self.late + 1, self.late_worst.max(past)); }
    }

    /// A stage's times: 0 to 3 as in `STAGES`.
    pub fn stage(&self, i: usize) -> &Samples { &self.stages[i] }

    /// Whether the span has run its length at `now` (ns).
    pub fn due(&self, now: u64) -> bool { now.saturating_sub(self.since) >= SPAN_NS }

    /// The span up to `now` (ns); None without a pass.
    /// `812 PASSES WITH 1430 EVENTS, AT MOST 9 IN ONE, IN 60.0 S; MS AS P50/P95/WORST: WAITING AT MOST 0.4/12.1/31.0, TO ITS FRAME
    /// 0.1/0.3/2.0, ITS FRAME 0.8/3.2/9.9, IN ALL 1.6/15.0/38.2; 120 WITH A BACKGROUND FRAME IN OR JUST BEFORE THEM, IN ALL 9.0/16.1/38.2;
    /// 3 SLEEPS ENDED OVER 10 MS LATE, AT MOST 412.0 MS`
    pub fn line(&self, now: u64) -> Option<String> {
        if self.passes == 0 { return None; }
        let wall = now.saturating_sub(self.since) / 100_000_000;
        let mut line = format!("{} PASSES WITH {} EVENTS, AT MOST {} IN ONE, IN {}.{} S; MS AS P50/P95/WORST:", self.passes, self.events, self.most, wall / 10, wall % 10);
        for (i, name) in STAGES.iter().enumerate() { line.push_str(&format!(" {} {}{}", name, self.stages[i].text(), if i + 1 == STAGES.len() { ";" } else { "," })); }
        match self.background.seen() {
            0 => line.push_str(" NONE WITH A BACKGROUND FRAME IN OR JUST BEFORE THEM"),
            n => line.push_str(&format!(" {} WITH A BACKGROUND FRAME IN OR JUST BEFORE THEM, IN ALL {}", n, self.background.text())),
        }
        let (ms, t) = (LATE_NS / 1_000_000, self.late_worst / 100_000);
        match self.late {
            0 => line.push_str(&format!("; NO SLEEP ENDED OVER {} MS LATE", ms)),
            n => line.push_str(&format!("; {} SLEEP{} ENDED OVER {} MS LATE, AT MOST {}.{} MS", n, if n == 1 { "" } else { "S" }, ms, t / 10, t % 10)),
        }
        Some(line)
    }
}
