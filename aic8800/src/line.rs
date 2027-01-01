//! When the radio's service listens to the chip's interrupt, and when it asks by itself (205-DRV-0192). The line is a level:
//! the chip holds it while it has something to read, so an interrupt let through again after the reads comes at once if any
//! is left. A line that rings with nothing to read would keep the service busy for nothing: after EMPTY_RUN such in a row it
//! is not listened to for one period.

/// The period with the interrupt, for what the driver times itself (a scan's and a join's end); without it, how often the chip is asked.
pub const SLOW_MS: u32 = 50;
pub const POLL_MS: u32 = 10;
/// Interrupts in a row with nothing to read before one period without the line.
pub const EMPTY_RUN: u32 = 8;

/// What ended a wait.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Woken { Rang, Asked, Period }

#[derive(Debug)]
pub struct Line {
    has: bool,
    run: u32,
    pub rang: u64,
    pub empty: u64,
    /// The period found something the line had not told of.
    pub missed: u64,
    pub deaf: u64,
}

impl Line {
    pub const fn new(has: bool) -> Self { Self { has, run: 0, rang: 0, empty: 0, missed: 0, deaf: 0 } }

    pub fn listening(&self) -> bool { self.has && self.run < EMPTY_RUN }

    pub fn wait_ms(&self) -> u32 { if self.listening() { SLOW_MS } else { POLL_MS } }

    /// A wait ended, and `read` reads of the chip brought something after it.
    pub fn after(&mut self, woken: Woken, read: usize) {
        if !self.has { return; }
        let listened = self.listening();
        if woken == Woken::Rang { self.rang += 1; }
        if read > 0 {
            self.run = 0;
            if listened && woken == Woken::Period { self.missed += 1; }
        } else if woken == Woken::Rang {
            self.empty += 1;
            self.run += 1;
            if self.run == EMPTY_RUN { self.deaf += 1; }
        } else if !listened && woken == Woken::Period {
            self.run = 0;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_line_that_rings_for_nothing_is_left_for_one_period() {
        let mut line = Line::new(true);
        assert_eq!((line.listening(), line.wait_ms()), (true, SLOW_MS));
        for n in 1..=EMPTY_RUN { assert!(line.listening(), "{n}"); line.after(Woken::Rang, 0); }
        assert_eq!((line.listening(), line.wait_ms(), line.deaf, line.empty), (false, POLL_MS, 1, EMPTY_RUN as u64));
        // A request meanwhile does not bring it back, the period does.
        line.after(Woken::Asked, 0);
        assert!(!line.listening());
        line.after(Woken::Period, 0);
        assert!(line.listening());
        // What was read ends the run too, and so does an interrupt that brought something.
        for _ in 1..EMPTY_RUN { line.after(Woken::Rang, 0); }
        line.after(Woken::Rang, 3);
        for _ in 1..EMPTY_RUN { line.after(Woken::Rang, 0); }
        assert!(line.listening());
        line.after(Woken::Rang, 0);
        line.after(Woken::Asked, 1);
        assert_eq!((line.listening(), line.deaf), (true, 2));
        assert_eq!(line.missed, 0);
    }

    #[test]
    fn what_the_period_finds_beside_a_quiet_line_is_counted() {
        let mut line = Line::new(true);
        line.after(Woken::Period, 0);
        line.after(Woken::Period, 1);
        line.after(Woken::Asked, 1);
        assert_eq!((line.missed, line.rang), (1, 0));
        // Not listened to: the period's own finds are what it is for.
        for _ in 0..EMPTY_RUN { line.after(Woken::Rang, 0); }
        line.after(Woken::Period, 1);
        assert_eq!((line.missed, line.listening()), (1, true));
    }

    #[test]
    fn without_a_line_the_chip_is_asked_every_10_ms() {
        let mut line = Line::new(false);
        for woken in [Woken::Period, Woken::Asked, Woken::Rang] { line.after(woken, 1); line.after(woken, 0); }
        assert_eq!((line.listening(), line.wait_ms(), line.rang, line.empty, line.missed), (false, POLL_MS, 0, 0, 0));
    }
}
