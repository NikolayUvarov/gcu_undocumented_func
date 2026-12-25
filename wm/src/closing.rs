//! A window that is being closed (000-APP-0323): its program may ask its user first (window.wit 2.2, 000-KRN-0447), which
//! the surface's state tells; wm brings it to the front and says so. A program writes its state itself, so it is believed
//! only after wm's own close, and never keeps the user from leaving.

use crate::window::{STATE_ASKS, STATE_CLOSE};

/// A program that takes its close and ends reads as one that asks until it has ended: it asks when it still does after
/// so long.
pub const TAKEN_MS: usize = 250;

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Closing { #[default] No, /** Told that its window is closed. */ Told, /** It took the close then. */ Took(usize), /** It asks its user. */ Asks }

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Turn { Asks, Stays }

impl Closing {
    /// What the state read in the surface at `now` makes of it, its program still running or not, and what has changed.
    pub fn step(&mut self, state: u32, now: usize, runs: bool) -> Option<Turn> {
        let (next, turn) = match (*self, state) {
            (Self::No, _) => (Self::No, None),
            (Self::Told, STATE_ASKS) => (Self::Took(now), None),
            (Self::Took(at), STATE_ASKS) if runs && now.saturating_sub(at) >= TAKEN_MS => (Self::Asks, Some(Turn::Asks)),
            (_, STATE_ASKS | STATE_CLOSE) => (*self, None),
            _ => (Self::No, Some(Turn::Stays)),
        };
        *self = next;
        turn
    }
}
