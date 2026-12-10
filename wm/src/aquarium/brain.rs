//! The fish's intelligence (000-APP-0174): a setting of its own, apart from the camera modes and off by default, so
//! that its cost is the user's choice. Off, the fish steer by their rules (fish.rs, world.rs) and nothing here runs.
//! On, a steering model (steering.rs) decides for each fish at most four times a second the way it swims, its rules
//! still choosing where to (food, home, a place in the reef or by its school): at most `PER_STEP` decisions a step,
//! and none once `BUDGET_US` of the step's time is spent; a decision that does not fit waits in a line as long as the
//! pool of fish, each fish in it once, and is counted as put off. The model runs on a backend chosen apart: `cpu`, or
//! `npu`, named and refused while MIND Core has no accelerator for it, never replaced by another in silence.
use super::math::V3;
use super::world::{World, MAX_FISH};

/// Where a steering model runs.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Backend { Cpu, Npu }

pub const BACKENDS: [(&str, Backend); 2] = [("cpu", Backend::Cpu), ("npu", Backend::Npu)];

impl Backend {
    /// Whether MIND Core can run a model there: the CPU only, so far.
    pub fn available(self) -> bool { self == Backend::Cpu }
    pub fn name(self) -> &'static str { BACKENDS.iter().find(|b| b.1 == self).map_or("cpu", |b| b.0) }
}

/// A fish decides at most once in this many steps (four times a second).
pub const DECIDE_EVERY: u64 = 5;
/// At most this many decisions a step, within this much of its time (µs).
pub const PER_STEP: usize = 8;
pub const BUDGET_US: u64 = 2_000;

/// A steering model: for fish `i` of `world`, the way it wants to swim (a direction in the world, its length how
/// much), or None to leave it to its rules; and the memory it holds.
pub trait Steer {
    fn decide(&mut self, world: &World, i: usize) -> Option<V3>;
    fn bytes(&self) -> usize { 0 }
}

/// Why `on` is not: the backend chosen is not available, or the model's memory was refused.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refusal { Backend(Backend), Memory }

/// The line of fish waiting for a decision and what the brain did: decisions made, put off (a fish due while it still
/// waited, or left when the step's count or time ran out), the steps it ran and the time it took (µs) in all and in
/// its longest step.
#[derive(Clone, Debug, Default)]
pub struct Brain { line: [u64; MAX_FISH], len: usize, pub made: u64, pub put_off: u64, pub steps: u64, pub spent_us: u64, pub worst_us: u64 }

impl Brain {
    /// How many fish wait for a decision.
    pub fn waiting(&self) -> usize { self.len }

    /// The fish waiting, by id, the next first.
    pub fn line(&self) -> &[u64] { &self.line[..self.len] }

    /// The line emptied: the intelligence went off, or another reef began. The counts stay.
    pub fn forget(&mut self) { self.len = 0; }

    /// The fish due this step join the end of the line, each once; one already in it is put off. A fish no longer in
    /// the reef leaves the line.
    pub fn due(&mut self, world: &World) {
        let mut kept = 0;
        for k in 0..self.len {
            let id = self.line[k];
            if world.fish.iter().any(|f| f.id == id) { self.line[kept] = id; kept += 1; }
        }
        self.len = kept;
        for f in &world.fish {
            if (world.steps % DECIDE_EVERY + f.id % DECIDE_EVERY) % DECIDE_EVERY != 0 { continue; }
            if self.line[..self.len].contains(&f.id) { self.put_off += 1; continue; }
            if self.len < MAX_FISH { self.line[self.len] = f.id; self.len += 1; } else { self.put_off += 1; }
        }
    }

    /// Decisions from the head of the line, at most `PER_STEP` and while the step's time (`now`, µs) is within
    /// `BUDGET_US`; the rest wait for the next step, counted as put off. The decisions made.
    pub fn think(&mut self, world: &mut World, model: &mut dyn Steer, now: &mut dyn FnMut() -> u64) -> usize {
        let start = now();
        let mut done = 0;
        while done < self.len && done < PER_STEP && now().saturating_sub(start) < BUDGET_US {
            let id = self.line[done];
            done += 1;
            let Some(i) = world.fish.iter().position(|f| f.id == id) else { continue };
            world.fish[i].steer = model.decide(world, i);
            self.made += 1;
        }
        self.line.copy_within(done..self.len, 0);
        self.len -= done;
        self.put_off += self.len as u64;
        let took = now().saturating_sub(start);
        (self.steps, self.spent_us, self.worst_us) = (self.steps + 1, self.spent_us + took, self.worst_us.max(took));
        done
    }
}
