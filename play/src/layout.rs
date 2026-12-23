//! Where things are on `play`'s screen, for drawing it and for the mouse (268-APP-0259). No system calls: tested on the
//! host by tests/play_host.rs.

/// What a key or a press on the screen asks for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Act { Pause, Back, On, Previous, Next, Quit, Repeat, Shuffle, Seek { cell: usize, of: usize }, File(usize) }

/// The bottom line's words, each a button: with a finger or a mouse alone everything is reached.
pub const BUTTONS: [(&str, Act); 8] = [("Space pause", Act::Pause), ("← 10 s", Act::Back), ("→ 10 s", Act::On), ("P previous", Act::Previous),
    ("N next", Act::Next), ("Q stop", Act::Quit), ("R repeat", Act::Repeat), ("S shuffle", Act::Shuffle)];
/// Cells between two buttons, and before the first.
const GAP: usize = 2;

/// The column each button starts at, for as many as fit whole in `cols`.
pub fn buttons(cols: usize) -> impl Iterator<Item = (usize, &'static str, Act)> {
    BUTTONS.iter().scan(1, |at, &(text, act)| { let x = *at; *at += text.chars().count() + GAP; Some((x, text, act)) })
        .take_while(move |(x, text, _)| x + text.chars().count() <= cols)
}

/// The button as last seen, so that one press asks once however long it is held.
#[derive(Default)]
pub struct Press { held: bool }

impl Press {
    /// Whether the button just went down.
    pub fn down(&mut self, down: bool) -> bool { let was = core::mem::replace(&mut self.held, down); down && !was }
}

/// The screen's parts in cells: the time played on the left of `line`, the bar, and the list's rows.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Layout { pub cols: usize, pub rows: usize, pub x: usize, pub width: usize, pub line: usize, pub bar: usize, pub bar_width: usize, pub top: usize, pub room: usize, pub first: usize, pub files: usize }

impl Layout {
    /// `left` and `right`: the cells of the times beside the bar. `scroll`: the list's first row, None to keep file
    /// `current` in view.
    pub fn new(cols: usize, rows: usize, left: usize, right: usize, files: usize, current: usize, scroll: Option<usize>) -> Self {
        let (x, width) = (2, cols.saturating_sub(4));
        let (line, top) = (5, 7);
        let room = rows.saturating_sub(2).saturating_sub(top);
        let last = files.saturating_sub(room);
        let first = scroll.unwrap_or(current.saturating_sub(room / 2)).min(last);
        Self { cols, rows, x, width, line, bar: x + left, bar_width: width.saturating_sub(left + right), top, room, first, files }
    }

    /// Whether the frame has room for the line with the times and the bar.
    pub fn has_line(&self) -> bool { self.line + 2 < self.rows }

    /// What a press at a cell asks for.
    pub fn at(&self, x: usize, y: usize) -> Option<Act> {
        if y + 1 == self.rows { return buttons(self.cols).find(|(at, text, _)| (*at..at + text.chars().count()).contains(&x)).map(|(_, _, act)| act); }
        if !(self.x..self.x + self.width).contains(&x) { return None; }
        if self.has_line() && y == self.line {
            if x < self.bar { return Some(Act::Pause); }
            return (x < self.bar + self.bar_width).then(|| Act::Seek { cell: x - self.bar, of: self.bar_width });
        }
        let index = self.first + y.checked_sub(self.top)?;
        (y < self.top + self.room && index < self.files).then_some(Act::File(index))
    }

    /// The list's first row after `steps` of the wheel, three rows each.
    pub fn scrolled(&self, steps: i32) -> usize { self.first.saturating_add_signed(steps as isize * 3).min(self.files.saturating_sub(self.room)) }
}
