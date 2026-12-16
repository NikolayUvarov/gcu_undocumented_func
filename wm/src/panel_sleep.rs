//! Hold the reef on a dark single panel. An absent answer preserves the last known state.

#[derive(Default)]
pub struct Sleep { held: bool, next: usize }

#[derive(Debug, Eq, PartialEq)]
pub enum Change { Hold, Resume, Same }

impl Sleep {
    pub fn held(&self) -> bool { self.held }

    pub fn update(&mut self, now: usize, eligible: bool, read: impl FnOnce() -> Option<bool>) -> Change {
        let before = self.held;
        if !eligible {
            *self = Self::default();
        } else if now >= self.next {
            if let Some(lit) = read() { self.held = !lit; }
            self.next = now.saturating_add(100);
        }
        match (before, self.held) {
            (false, true) => Change::Hold,
            (true, false) => Change::Resume,
            _ => Change::Same,
        }
    }
}

// Keep a missing compositor or sensor from costing one IPC timeout per frame.
#[derive(Default)]
pub struct GravityPoll { retry_at: usize }

impl GravityPoll {
    pub fn read<T>(&mut self, now: usize, sample: impl FnOnce() -> Option<T>) -> Option<T> {
        if now < self.retry_at { return None; }
        let value = sample();
        if value.is_none() { self.retry_at = now.saturating_add(1000); }
        value
    }
}
