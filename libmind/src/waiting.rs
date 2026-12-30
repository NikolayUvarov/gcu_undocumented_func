//! What is seen while a worker reads a file for `calc` or `write` (259-APP-0335, 258-APP-0341): which one, for how long, and
//! how to stop it. No system calls: tested on the host by tests/calc_screen_host.rs.
use crate::keys::{Code, Key};
use crate::tui::widgets::{message, Buttons};
use crate::tui::{Grid, Theme};
use alloc::format;
use alloc::string::String;

/// How long nothing is said: most files are read by then.
pub const LATE_MS: usize = 500;
const LONGEST: usize = 48;

#[derive(Default)]
pub struct Waiting { foot: Buttons }

impl Waiting {
    /// Over what is on the screen of the program `title`.
    pub fn draw(&mut self, grid: &mut Grid, title: &str, name: &str, seconds: usize, theme: &Theme) {
        // The end of a long name says more: it has the kind.
        let long = name.chars().count();
        let name = if long > LONGEST { format!("…{}", name.chars().skip(long + 1 - LONGEST).collect::<String>()) } else { String::from(name) };
        self.foot = message(grid, title, &[&format!("{} is being read", name), &format!("{} s", seconds)], &["Esc: stop"], 0, theme);
    }
    /// Whether this key stops it.
    pub fn key(&self, key: Key) -> bool { key.code() == Code::Esc }
    /// Whether a press here does.
    pub fn press(&self, x: usize, y: usize) -> bool { self.foot.answer(x, y).is_some() }
}
