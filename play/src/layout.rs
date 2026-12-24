//! Where things are on `play`'s screen, for drawing it and for the mouse (268-APP-0259). No system calls: tested on the
//! host by tests/play_host.rs.

/// What a key or a press on the screen asks for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Act {
    Pause, Back, On, Previous, Next, Quit, Repeat, Shuffle, Levels, Seek { cell: usize, of: usize }, Row(usize),
    /// The name to keep the list under is asked; the kept lists are shown; either is left again (268-APP-0260).
    Name, Lists, Leave,
    /// The list is kept under the name typed; the list picked is played, or removed.
    Keep, Load, Remove,
}

/// Words at the foot of the screen, each a button: with a finger or a mouse alone everything is reached.
pub type Buttons = &'static [(&'static str, Act)];
pub const PLAYING: Buttons = &[("Space pause", Act::Pause), ("← 10 s", Act::Back), ("→ 10 s", Act::On), ("P previous", Act::Previous), ("N next", Act::Next),
    ("Q stop", Act::Quit), ("R repeat", Act::Repeat), ("S shuffle", Act::Shuffle), ("K keep the list", Act::Name), ("L lists", Act::Lists), ("G levels", Act::Levels)];
pub const NAMING: Buttons = &[("Enter keep the list", Act::Keep), ("Esc back", Act::Leave)];
pub const LISTS: Buttons = &[("Enter play", Act::Load), ("Del remove", Act::Remove), ("Esc back", Act::Leave)];
/// With nothing to play (268-APP-0269): a kept list may be picked; without an audio device there is only the way out.
pub const NOTHING: Buttons = &[("L lists", Act::Lists), ("Q close", Act::Quit)];
pub const CLOSE: Buttons = &[("Q close", Act::Quit)];
/// Cells between two buttons, and before the first.
const GAP: usize = 2;

/// Where each button is in `cols` cells, over as many lines as they need: the column, the line and the button. One
/// wider than the screen has a line of its own.
pub fn place(buttons: Buttons, cols: usize) -> impl Iterator<Item = (usize, usize, &'static str, Act)> {
    buttons.iter().scan((1, 0), move |(x, line), &(text, act)| {
        let width = text.chars().count();
        if *x > 1 && *x + width > cols { (*x, *line) = (1, *line + 1); }
        let at = (*x, *line, text, act);
        *x += width + GAP;
        Some(at)
    })
}

/// The lines the buttons take.
pub fn lines(buttons: Buttons, cols: usize) -> usize { place(buttons, cols).last().map_or(0, |(_, line, _, _)| line + 1) }

/// The button as last seen, so that one press asks once however long it is held.
#[derive(Default)]
pub struct Press { held: bool }

impl Press {
    /// Whether the button just went down.
    pub fn down(&mut self, down: bool) -> bool { let was = core::mem::replace(&mut self.held, down); down && !was }
}

/// The cells beside a cover that the list keeps, and the rows under one.
const BESIDE: usize = 40;
const UNDER: usize = 5;
/// The rows of the least cover worth showing, and of the largest.
const COVER: core::ops::RangeInclusive<usize> = 6..=24;

/// The screen's parts in cells: the frame above the buttons; in it the time played on the left of `line`, the bar, and
/// the rows of the files or of the kept lists; the cover to the right of them all, or between the bar and the rows
/// where the screen is narrow and tall (268-APP-0264): its column, row, width and height, none where it has no room.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Layout {
    pub cols: usize, pub rows: usize, pub frame: usize, pub buttons: Buttons, pub x: usize, pub width: usize, pub line: usize, pub bar: usize, pub bar_width: usize,
    pub top: usize, pub room: usize, pub first: usize, pub count: usize, pub cover: Option<(usize, usize, usize, usize)>,
}

impl Layout {
    /// `left` and `right`: the cells of the times beside the bar. `count`: the rows there are to show. `scroll`: the
    /// first one shown, None to keep row `current` in view. `fit`: the cells a cover takes in at most so many columns
    /// and rows, when there is one.
    #[allow(clippy::too_many_arguments)]
    pub fn new(cols: usize, rows: usize, buttons: Buttons, left: usize, right: usize, count: usize, current: usize, scroll: Option<usize>, fit: Option<&dyn Fn(usize, usize) -> (usize, usize)>) -> Self {
        let (x, mut width) = (2, cols.saturating_sub(4));
        let (line, mut top) = (5, 7);
        // The buttons give way to the frame on a screen too low for both.
        let frame = rows.saturating_sub(lines(buttons, cols)).max(rows.min(3));
        let mut cover = None;
        if let Some(fit) = fit {
            let most = |rows: usize| rows.min(*COVER.end());
            let beside = fit(width.saturating_sub(BESIDE + GAP), most(frame.saturating_sub(2)));
            let under = fit(width, most(frame.saturating_sub(top + UNDER + 2)));
            if beside.1 >= under.1 && beside.1 >= *COVER.start() {
                cover = Some((x + width - beside.0, 1, beside.0, beside.1));
                width -= beside.0 + GAP;
            } else if under.1 >= *COVER.start() {
                cover = Some((x, top, under.0, under.1));
                top += under.1 + 1;
            }
        }
        let room = frame.saturating_sub(1).saturating_sub(top);
        let last = count.saturating_sub(room);
        let first = scroll.unwrap_or(current.saturating_sub(room / 2)).min(last);
        Self { cols, rows, frame, buttons, x, width, line, bar: x + left, bar_width: width.saturating_sub(left + right), top, room, first, count, cover }
    }

    /// Whether the frame has room for the line with the times and the bar.
    pub fn has_line(&self) -> bool { self.line + 1 < self.frame }

    /// What a press at a cell asks for.
    pub fn at(&self, x: usize, y: usize) -> Option<Act> {
        if y >= self.rows { return None; }
        if y >= self.frame {
            return place(self.buttons, self.cols).find(|(at, line, text, _)| self.frame + line == y && (*at..at + text.chars().count()).contains(&x)).map(|(_, _, _, act)| act);
        }
        if !(self.x..self.x + self.width).contains(&x) { return None; }
        if self.has_line() && y == self.line {
            if x < self.bar { return Some(Act::Pause); }
            return (x < self.bar + self.bar_width).then(|| Act::Seek { cell: x - self.bar, of: self.bar_width });
        }
        let index = self.first + y.checked_sub(self.top)?;
        (y < self.top + self.room && index < self.count).then_some(Act::Row(index))
    }

    /// The first row shown after `steps` of the wheel, three rows each.
    pub fn scrolled(&self, steps: i32) -> usize { self.first.saturating_add_signed(steps as isize * 3).min(self.count.saturating_sub(self.room)) }
}
