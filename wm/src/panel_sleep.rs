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
