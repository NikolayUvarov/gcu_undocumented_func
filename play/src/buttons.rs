//! Words at the foot of a screen, each a button, so that a finger or a mouse alone reaches everything: `play`'s, and
//! `rec`'s through `#[path]` (269-APP-0270). No system calls: tested on the host by tests/play_host.rs.

/// The words of each button and what it asks for.
pub type Buttons<A> = &'static [(&'static str, A)];
/// Cells between two buttons, and before the first.
pub const GAP: usize = 2;

/// Where each button is in `cols` cells, over as many lines as they need: the column, the line and the button. One
/// wider than the screen has a line of its own.
pub fn place<A: Copy>(buttons: Buttons<A>, cols: usize) -> impl Iterator<Item = (usize, usize, &'static str, A)> {
    buttons.iter().scan((1, 0), move |(x, line), &(text, act)| {
        let width = text.chars().count();
        if *x > 1 && *x + width > cols { (*x, *line) = (1, *line + 1); }
        let at = (*x, *line, text, act);
        *x += width + GAP;
        Some(at)
    })
}

/// The lines the buttons take.
pub fn lines<A: Copy>(buttons: Buttons<A>, cols: usize) -> usize { place(buttons, cols).last().map_or(0, |(_, line, _, _)| line + 1) }

/// The button at column `x` of line `line`.
pub fn at<A: Copy>(buttons: Buttons<A>, cols: usize, x: usize, line: usize) -> Option<A> {
    place(buttons, cols).find(|(from, on, text, _)| *on == line && (*from..from + text.chars().count()).contains(&x)).map(|(_, _, _, act)| act)
}

/// The pointer's button as last seen, so that one press asks once however long it is held.
#[derive(Default)]
pub struct Press { held: bool }

impl Press {
    /// Whether the button just went down.
    pub fn down(&mut self, down: bool) -> bool { let was = core::mem::replace(&mut self.held, down); down && !was }
}
