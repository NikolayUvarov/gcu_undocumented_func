//! The desktop of `wm` (issue 088): windows on the 8×16 cell grid — a frame with the title, a close mark and a resize
//! corner — stacked bottom to top with the top one focused; moving and resizing by keys and by the mouse; snapping to
//! halves, quarters and the whole screen; what each cell of the screen shows. No system calls: tests/wm_host.rs.
use crate::keys::{Code, Key};
use crate::background::{hours, Config, Power};
use crate::charge::{Battery, Warning};
use crate::keyboard::{self, Keyboard};
use crate::launcher::{self, Edge, Gesture, Launcher};
use crate::menu::{self, Menu};
use crate::shortcuts;
use crate::screens::{self, Layout, Side};
use crate::settings::{Outcome, Settings};
use crate::tui::widgets::{buttons_key, message, Edit, History, InputLine};
use crate::tui::{Cell, Grid, Line, Rect, Style, Theme};
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

/// What a window shows: cells the program wrote, or pixels drawn over the cells.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Content { Text, Pixels }

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Win {
    pub id: u32,
    pub owner: u64,
    pub content: Content,
    /// The content's size: cells (text) or pixels.
    pub size: (usize, usize),
    pub title: String,
    /// The frame on the screen, border included.
    pub rect: Rect,
    /// The frame it had before it was maximized or snapped to a half or a quarter (issue u002): `[⇕]` and a drag of
    /// the title give it back.
    pub restore: Option<Rect>,
    /// The frame Alt+Enter maximized it from (a snapped one too): Alt+Enter again goes back there.
    pub before_max: Option<Rect>,
    /// A program wm lent a lease of it to is recording it (issue u014): "● REC" on its frame.
    pub recording: bool,
    /// Alt+F (211-APP-0014): in front, its content covers the whole screen, without the frame or the bars; its frame
    /// stays as it was, for when it ends.
    pub full: bool,
    /// The content's size when `wm` took the window: Alt+0 gives the frame back to it (211-APP-0046).
    pub first: (usize, usize),
}

impl Win {
    pub fn new(id: u32, owner: u64, content: Content, size: (usize, usize), title: &str) -> Self {
        Self { id, owner, content, size, title: String::from(title), rect: Rect::default(), restore: None, before_max: None, recording: false, full: false, first: size }
    }
    /// The frame that shows all of the content.
    pub fn natural(&self) -> (usize, usize) { self.frame_of(self.size) }
    /// The frame that shows the content at the size it had when `wm` took the window.
    pub fn fitted(&self) -> (usize, usize) { self.frame_of(self.first) }
    fn frame_of(&self, size: (usize, usize)) -> (usize, usize) {
        match self.content { Content::Text => (size.0 + 2, size.1 + 2), Content::Pixels => (size.0.div_ceil(8) + 2, size.1.div_ceil(16) + 2) }
    }
}

/// How long a new window may stay without its program's title.
pub const UNSET_MS: usize = 1000;
/// Whether a new window, seen first `since` ms ago, waits for its program (000-APP-0302, 000-APP-0334): the broker makes it
/// as large as its memory and without a title, and the program writes its size and then its title a moment later.
pub fn is_unset(title: &str, since: usize) -> bool { title.is_empty() && since < UNSET_MS }

/// What is under a cell of the screen.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Hit { Desktop, Title(u32), Close(u32), Zoom(u32), Corner(u32), Border(u32), Content(u32) }

/// The cell under a pixel window's content: what is still this cell after everything is drawn shows the pixels.
pub const PIXELS: Cell = Cell { ch: ' ', style: Style { fg: 0, bg: 0 } };

/// A cell of the desktop that shows the background's pixels (000-APP-0047): what is still this cell after everything is
/// drawn gets them.
pub const BACKGROUND: Cell = Cell { ch: ' ', style: Style { fg: 0x10_1A_24, bg: 0x10_1A_24 } };

/// Smallest frame, and how near an edge a moved window sticks to it (cells).
pub const MIN: (usize, usize) = (16, 4);
pub const SNAP: usize = 2;

pub struct Desk {
    pub cols: usize,
    pub rows: usize,
    /// Bottom to top: the last one is in front and has the focus.
    pub windows: Vec<Win>,
    changed: Vec<u32>,
    /// The desktop shows the background's pixels rather than the `░` cells (000-APP-0047).
    pub background: bool,
    /// The window the pointer holds by its title or corner: drawn marked until the button is released (211-APP-0037).
    pub held: Option<u32>,
    /// The screens the desk lies over (177-APP-0094), the first with the bars; one screen of `cols` × `rows` until
    /// the compositor offers a second.
    pub screens: Layout,
    /// The rows at the foot of the first screen left to the on-screen keyboard (100005-APP-0197), its status line
    /// included; 0 while it is hidden.
    pub kept: usize,
    /// The rows there that touch mode's icons take, the status line included (100005-APP-0401); 0 without them.
    pub foot: usize,
    // The frames the keyboard changed: the window, its frame before, and the one the keyboard gave it.
    kept_from: Vec<(u32, Rect, Rect)>,
    /// The pixel window granted a whole screen (100005-APP-0213) and that screen's cells, its safe area's margins
    /// included: it covers them, over every frame, bar and key there.
    pub whole: Option<(u32, Rect)>,
}

impl Desk {
    pub fn new(cols: usize, rows: usize) -> Self { Self { cols, rows, windows: Vec::new(), changed: Vec::new(), background: false, held: None, screens: screens::layout((cols, rows), &[]), kept: 0, foot: 0, kept_from: Vec::new(), whole: None } }

    /// Where windows go on the first screen: below the top bar, above the status line and touch mode's icons.
    pub fn area(&self) -> Rect { self.screen_area(0) }
    /// Where windows go on screen `s` (177-APP-0094): the first's area, or another screen whole; the first's above the
    /// on-screen keyboard while it shows.
    pub fn screen_area(&self, s: usize) -> Rect { area_above(&self.screens, s, self.kept.max(self.foot)) }
    /// The first screen between its bars, or between the top one and the on-screen keyboard: where touch mode's icons and shortcuts go.
    pub fn between(&self) -> Rect { area_above(&self.screens, 0, self.kept) }
    /// The screen a frame is on: the one under its middle, or the nearest.
    pub fn screen_of(&self, r: Rect) -> usize { self.screens.screen_of(r.x + r.w / 2, r.y + r.h / 2) }
    /// The area of the screen window `id` is on.
    pub fn area_of(&self, id: u32) -> Rect { self.get(id).map_or(self.area(), |w| self.screen_area(self.screen_of(w.rect))) }

    /// One screen of `cols` × `rows` after wm's scale changed (000-APP-0061), as `arrange` lays them out.
    pub fn rescale(&mut self, cols: usize, rows: usize) { self.arrange(screens::layout((cols, rows), &[])); }

    /// The screens laid out anew (177-APP-0094), or their cells changed with the scale: each frame keeps its screen
    /// (the first when its own is gone), its place and its share of it, within the new area; one maximized there stays
    /// maximized. Every frame counts as changed.
    pub fn arrange(&mut self, layout: Layout) {
        let old = core::mem::replace(&mut self.screens, layout);
        (self.cols, self.rows) = (self.screens.cols, self.screens.rows);
        let frames: Vec<(u32, Rect)> = self.windows.iter().map(|w| (w.id, w.rect)).collect();
        for (id, r) in frames {
            let s = old.screen_of(r.x + r.w / 2, r.y + r.h / 2);
            let to = if s < self.screens.screens.len() { s } else { 0 };
            let (from, dest) = (old.screens[s], self.screens.screens[to]);
            let rect = if r == area_above(&old, s, self.kept.max(self.foot)) { self.screen_area(to) } else {
                let along = |at: usize, start: usize, len: usize, to_start: usize, to_len: usize| to_start + at.saturating_sub(start) * to_len / len.max(1);
                Rect::new(along(r.x, from.x, from.w, dest.x, dest.w), along(r.y, from.y, from.h, dest.y, dest.h), (r.w * dest.w / from.w.max(1)).max(MIN.0), (r.h * dest.h / from.h.max(1)).max(MIN.1))
            };
            let rect = self.fit(rect);
            if let Some(w) = self.windows.iter_mut().find(|w| w.id == id) { w.rect = rect; }
            if !self.changed.contains(&id) { self.changed.push(id); }
        }
        // The frames before the keyboard were on the old screens: the keyboard hidden leaves each where it is now.
        self.kept_from.clear();
    }

    /// The on-screen keyboard now keeps `rows` at the first screen's foot (100005-APP-0197), 0 when hidden. The
    /// windows on the first screen keep above it: one that fills the area fills it still, another is moved up or made
    /// shorter, and each gets its frame back when the keyboard hides, unless it was changed meanwhile.
    pub fn keep(&mut self, rows: usize) {
        if rows == self.kept { return; }
        let old = self.area();
        self.kept = rows;
        let new = self.area();
        let before = core::mem::take(&mut self.kept_from);
        let frames: Vec<(u32, Rect)> = self.windows.iter().filter(|w| self.screen_of(w.rect) == 0).map(|w| (w.id, w.rect)).collect();
        for (id, r) in frames {
            let from = before.iter().find(|b| b.0 == id && b.2 == r).map(|b| b.1);
            let rect = if r == old { new } else if rows == 0 { from.map_or(r, |f| self.fit(f)) } else { self.fit(r) };
            if rect != r {
                if let Some(w) = self.windows.iter_mut().find(|w| w.id == id) { w.rect = rect; }
                if !self.changed.contains(&id) { self.changed.push(id); }
            }
            if rows > 0 && (rect != r || from.is_some()) { self.kept_from.push((id, from.unwrap_or(r), rect)); }
        }
        // A full-screen window on the first screen keeps above the keyboard too.
        if let Some(id) = self.full_screen().filter(|&id| self.get(id).is_some_and(|w| self.screen_of(w.rect) == 0)) {
            if !self.changed.contains(&id) { self.changed.push(id); }
        }
    }

    /// Touch mode's icons take `rows` at the first screen's foot from now on (100005-APP-0401): a window that fills the
    /// area fills what is left of it, or all of it again; one with a frame of its own stays.
    pub fn stand(&mut self, rows: usize) {
        if rows == self.foot { return; }
        let old = self.area();
        self.foot = rows;
        let new = self.area();
        for w in self.windows.iter_mut().filter(|w| w.rect == old && old != new) {
            w.rect = new;
            if !self.changed.contains(&w.id) { self.changed.push(w.id); }
        }
        for frames in &mut self.kept_from { if frames.1 == old { frames.1 = new; } }
    }
    pub fn index(&self, id: u32) -> Option<usize> { self.windows.iter().position(|w| w.id == id) }
    pub fn get(&self, id: u32) -> Option<&Win> { self.windows.iter().find(|w| w.id == id) }
    /// The window in front, which gets the keys.
    pub fn focused(&self) -> Option<&Win> { self.windows.last() }
    pub fn focus(&self) -> Option<u32> { self.focused().map(|w| w.id) }
    /// The window on the whole screen: the one in front, if it is full screen.
    pub fn full_screen(&self) -> Option<u32> { self.focused().filter(|w| w.full).map(|w| w.id) }
    /// Where a window's content is drawn: inside its frame, or the whole of its screen.
    pub fn content(&self, id: u32) -> Rect {
        if let Some((_, r)) = self.whole.filter(|&(w, _)| w == id) { return r; }
        if self.full_screen() == Some(id) {
            let Some(w) = self.get(id) else { return Rect::default() };
            let s = self.screen_of(w.rect);
            let r = self.screens.screens[s];
            return if s == 0 { Rect::new(r.x, r.y, r.w, r.h.saturating_sub(self.kept).max(1)) } else { r };
        }
        self.get(id).map_or(Rect::default(), |w| w.rect.inner())
    }

    /// Alt+F: full screen for a window, or its frame back.
    pub fn toggle_full(&mut self, id: u32) {
        let Some(index) = self.index(id) else { return };
        self.windows[index].full = !self.windows[index].full;
        if !self.changed.contains(&id) { self.changed.push(id); }
    }
    // A window moved, resized or snapped leaves full screen first.
    fn leave_full(&mut self, id: u32) { if self.get(id).is_some_and(|w| w.full) { self.toggle_full(id); } }

    /// Whether every cell of window `index`'s frame is under the frames of windows in front of it.
    pub fn covered(&self, index: usize) -> bool {
        let Some(w) = self.windows.get(index) else { return false };
        let above = &self.windows[index + 1..];
        if self.whole.is_some_and(|(id, r)| id != w.id && r.contains(w.rect.x + w.rect.w / 2, w.rect.y + w.rect.h / 2)) { return true; }
        if above.iter().any(|a| a.full && a.id == self.focus().unwrap_or(u32::MAX) && self.screen_of(a.rect) == self.screen_of(w.rect)) { return true; }
        let r = w.rect;
        (r.y..r.bottom()).all(|y| (r.x..r.right()).all(|x| above.iter().any(|a| x >= a.rect.x && x < a.rect.right() && y >= a.rect.y && y < a.rect.bottom())))
    }

    /// The windows as the list shows them (211-APP-0014): in the order they opened, each with its state.
    pub fn listing(&self) -> Vec<(u32, String)> {
        let mut ids: Vec<u32> = self.windows.iter().map(|w| w.id).collect();
        ids.sort_unstable();
        ids.iter().map(|&id| {
            let index = self.index(id).unwrap_or(0);
            let w = &self.windows[index];
            let mut state = Vec::new();
            state.push(if Some(id) == self.focus() { "in front" } else if self.covered(index) { "hidden" } else { "behind" });
            if w.full { state.push("full screen"); }
            if w.rect == self.screen_area(self.screen_of(w.rect)) { state.push("maximized"); }
            (id, state.join(", "))
        }).collect()
    }

    /// Windows whose frame changed since the last call: their place is saved, text programs get the new size.
    pub fn take_changed(&mut self) -> Vec<u32> { core::mem::take(&mut self.changed) }

    fn set(&mut self, id: u32, rect: Rect) {
        let rect = self.fit(rect);
        if let Some(w) = self.windows.iter_mut().find(|w| w.id == id) {
            if w.rect != rect { w.rect = rect; if !self.changed.contains(&id) { self.changed.push(id); } }
        }
    }

    // Before a window is maximized or snapped: the frame it has now is the one to give back, unless one is kept already.
    fn keep_restore(&mut self, id: u32) {
        if let Some(index) = self.index(id) { let w = &mut self.windows[index]; if w.restore.is_none() { w.restore = Some(w.rect); } }
    }
    /// A window moved or resized by hand is no longer snapped.
    pub fn forget_restore(&mut self, id: u32) { self.set_restore(id, None); }
    pub fn set_restore(&mut self, id: u32, restore: Option<Rect>) {
        if let Some(index) = self.index(id) { let w = &mut self.windows[index]; w.restore = restore; w.before_max = None; }
    }

    /// `rect` made at least `MIN` and at most the area of its screen; left where it is when every cell of it is on a
    /// screen's area (a window across two screens, 177-APP-0094), else moved inside the area of its screen.
    pub fn fit(&self, rect: Rect) -> Rect {
        let area = self.screen_area(self.screen_of(rect));
        let (w, h) = (rect.w.clamp(MIN.0.min(area.w), area.w.max(1)), rect.h.clamp(MIN.1.min(area.h), area.h.max(1)));
        if self.screens.screens.len() > 1 && self.on_screens(Rect::new(rect.x, rect.y, w, h)) { return Rect::new(rect.x, rect.y, w, h); }
        let x = rect.x.clamp(area.x, area.right().saturating_sub(w).max(area.x));
        let y = rect.y.clamp(area.y, area.bottom().saturating_sub(h).max(area.y));
        Rect::new(x, y, w, h)
    }

    // Whether every cell of `r` is on some screen's area: each row walked through the areas that hold it.
    fn on_screens(&self, r: Rect) -> bool {
        let count = self.screens.screens.len();
        (r.y..r.bottom()).all(|y| {
            let mut x = r.x;
            for _ in 0..count {
                for a in (0..count).map(|s| self.screen_area(s)) { if a.contains(x, y) { x = a.right(); } }
            }
            x >= r.right()
        })
    }

    /// The first four windows take the quarters in turn, text ones filling them; later ones cascade from the top left.
    pub fn place_new(&self, win: &Win) -> Rect {
        let area = self.area();
        let natural = win.natural();
        let n = self.windows.len();
        if n < 4 {
            let quarter = self.quarter_rect(n + 1);
            return match win.content { Content::Text => quarter, Content::Pixels => Rect::new(quarter.x, quarter.y, natural.0.min(quarter.w), natural.1.min(quarter.h)) };
        }
        let step = 2 * (n - 4) % area.h.max(1).min(area.w.max(1));
        let size = match win.content { Content::Text => (82.min(area.w), 27.min(area.h)), Content::Pixels => natural };
        self.fit(Rect::new(area.x + step, area.y + step, size.0, size.1))
    }

    /// A window goes on top with the focus; one without a place gets one.
    pub fn add(&mut self, mut win: Win) {
        if win.rect.w == 0 || win.rect.h == 0 { win.rect = self.place_new(&win); }
        win.rect = self.fit(win.rect);
        let id = win.id;
        self.windows.retain(|w| w.id != id);
        self.windows.push(win);
        if !self.changed.contains(&id) { self.changed.push(id); }
    }

    pub fn remove(&mut self, id: u32) -> Option<Win> {
        let index = self.index(id)?;
        self.changed.retain(|&c| c != id);
        if self.whole.is_some_and(|(w, _)| w == id) { self.whole = None; }
        Some(self.windows.remove(index))
    }

    /// Puts a window in front with the focus.
    pub fn raise(&mut self, id: u32) { if let Some(index) = self.index(id) { let w = self.windows.remove(index); self.windows.push(w); } }

    /// Alt+Tab: the window at the bottom comes to the front; Alt+Shift+Tab: the front one goes to the bottom.
    pub fn cycle(&mut self, back: bool) {
        if self.windows.len() < 2 { return; }
        if back { let w = self.windows.pop().unwrap(); self.windows.insert(0, w); } else { let w = self.windows.remove(0); self.windows.push(w); }
    }

    pub fn move_by(&mut self, id: u32, dx: isize, dy: isize) {
        self.leave_full(id);
        self.forget_restore(id);
        let Some(w) = self.get(id) else { return };
        let r = w.rect;
        self.set(id, Rect::new(r.x.saturating_add_signed(dx), r.y.saturating_add_signed(dy), r.w, r.h));
    }
    pub fn resize_by(&mut self, id: u32, dw: isize, dh: isize) {
        self.leave_full(id);
        self.forget_restore(id);
        let Some(w) = self.get(id) else { return };
        let r = w.rect;
        let area = self.area_of(id);
        let (width, height) = (r.w.saturating_add_signed(dw).min(area.right().saturating_sub(r.x)), r.h.saturating_add_signed(dh).min(area.bottom().saturating_sub(r.y)));
        self.set(id, Rect::new(r.x, r.y, width, height));
    }
    /// Moves a window's frame to `rect` (kept inside the area), as a hand does: it is no longer snapped.
    pub fn place(&mut self, id: u32, rect: Rect) { self.leave_full(id); self.forget_restore(id); self.set(id, rect); }

    /// Half the first screen's area: 0 left, 1 right, 2 top, 3 bottom.
    pub fn half_rect(&self, side: usize) -> Rect { half_of(self.area(), side) }
    /// A quarter of the first screen's area: 1 top left, 2 top right, 3 bottom left, 4 bottom right.
    pub fn quarter_rect(&self, n: usize) -> Rect { quarter_of(self.area(), n) }
    /// Alt+arrow: half the area of the window's screen.
    pub fn half(&mut self, id: u32, side: usize) { let r = half_of(self.area_of(id), side); self.leave_full(id); self.keep_restore(id); self.set(id, r); }
    /// Alt+1…4: a quarter of the area of the window's screen.
    pub fn quarter(&mut self, id: u32, n: usize) { let r = quarter_of(self.area_of(id), n); self.leave_full(id); self.keep_restore(id); self.set(id, r); }

    /// Alt+Shift+arrow (177-APP-0094): window `id` to the screen on `side` of its own, at the same place there in
    /// proportion, its size kept as far as that screen holds it; one that fills a half, a quarter or the whole of its
    /// area fills the same share there, and a full-screen one stays full screen. The frame `[⇕]` gives back goes with
    /// it. False when no screen lies on that side.
    pub fn to_screen(&mut self, id: u32, side: Side) -> bool {
        let Some(w) = self.get(id) else { return false };
        let from = self.screen_of(w.rect);
        let Some(to) = self.screens.beside(from, side) else { return false };
        let (a, b, r) = (self.screen_area(from), self.screen_area(to), w.rect);
        let filled = r == a || (0..4).any(|side| r == half_of(a, side)) || (1..=4).any(|n| r == quarter_of(a, n));
        let rect = if filled { screens::scaled(r, a, b) } else { screens::carried(r, a, b) };
        if let Some(index) = self.index(id) {
            let w = &mut self.windows[index];
            (w.restore, w.before_max) = (w.restore.map(|r| screens::carried(r, a, b)), w.before_max.map(|r| screens::carried(r, a, b)));
        }
        self.set(id, rect);
        true
    }

    /// Alt+Enter: the whole area of its screen, or back to where it was maximized from.
    pub fn maximize(&mut self, id: u32) {
        self.leave_full(id);
        let area = self.area_of(id);
        let Some(index) = self.index(id) else { return };
        let w = &mut self.windows[index];
        if w.rect == area {
            let Some(back) = w.before_max.take().or(w.restore) else { return };
            if w.restore == Some(back) { w.restore = None; } // back where it floated
            self.set(id, back);
        } else {
            w.before_max = Some(w.rect);
            self.keep_restore(id);
            self.set(id, area);
        }
    }

    /// Alt+0 or a double click on the title (211-APP-0046): the frame back to the content's first size, where it stands
    /// (moved only to stay on the screen); the program is asked to draw at that size, as for any frame. A camera's
    /// picture is then pixel for pixel again.
    /// False when the frame is that size already.
    pub fn fit_content(&mut self, id: u32) -> bool {
        let Some(w) = self.get(id) else { return false };
        let ((width, height), r, full) = (w.fitted(), w.rect, w.full);
        if (r.w, r.h) == (width, height) && !full { return false; }
        self.leave_full(id);
        self.forget_restore(id);
        self.set(id, Rect::new(r.x, r.y, width, height));
        true
    }

    /// `[⇕]`: back to the frame before it was maximized or snapped (issue u002).
    pub fn restore(&mut self, id: u32) {
        let Some(index) = self.index(id) else { return };
        let w = &mut self.windows[index];
        w.before_max = None;
        if let Some(old) = w.restore.take() { self.set(id, old); }
    }

    /// `[▲]` maximizes a window, `[⇕]` gives a maximized or snapped one its frame back.
    pub fn zoom(&mut self, id: u32) {
        if self.get(id).is_some_and(|w| w.restore.is_some()) { self.restore(id); } else { self.maximize(id); }
    }

    /// After a move: a window within `SNAP` cells of an edge of its screen's area sticks to it — a corner takes that
    /// quarter, a side half the area, the top the whole area. An edge another screen lies beyond is crossed, not stuck
    /// to (177-APP-0094).
    pub fn snap(&mut self, id: u32) {
        let Some(w) = self.get(id) else { return };
        let (r, s) = (w.rect, self.screen_of(w.rect));
        let a = self.screen_area(s);
        let open = |side: Side| self.screens.beside(s, side).is_none();
        let (left, right) = (open(Side::Left) && r.x <= a.x + SNAP, open(Side::Right) && r.right() + SNAP >= a.right());
        let (top, bottom) = (open(Side::Above) && r.y <= a.y + SNAP, open(Side::Below) && r.bottom() + SNAP >= a.bottom());
        let target = match (left, right, top, bottom) {
            (true, true, ..) | (_, _, true, true) => return, // it already spans the area that way
            (true, false, true, false) => quarter_of(a, 1),
            (false, true, true, false) => quarter_of(a, 2),
            (true, false, false, true) => quarter_of(a, 3),
            (false, true, false, true) => quarter_of(a, 4),
            (true, false, false, false) => half_of(a, 0),
            (false, true, false, false) => half_of(a, 1),
            (false, false, true, false) => { if let Some(index) = self.index(id) { self.windows[index].before_max = Some(r); } a }
            (false, false, false, true) => half_of(a, 3),
            (false, false, false, false) => return,
        };
        self.keep_restore(id);
        self.set(id, target);
    }

    /// What is at cell (x, y): the front-most window there decides.
    pub fn hit(&self, x: usize, y: usize) -> Hit {
        if let Some((id, _)) = self.whole.filter(|(_, r)| r.contains(x, y)) { return Hit::Content(id); }
        if let Some(id) = self.full_screen() {
            if self.content(id).contains(x, y) || self.screens.screens.len() == 1 { return Hit::Content(id); }
        }
        for w in self.windows.iter().rev() {
            if w.full && self.full_screen() == Some(w.id) { continue; }
            let r = w.rect;
            if x < r.x || x >= r.right() || y < r.y || y >= r.bottom() { continue; }
            return if y == r.y {
                if r.w >= 8 && x + 5 >= r.right() && x + 2 < r.right() { Hit::Close(w.id) }
                else if r.w >= 11 && x + 8 >= r.right() && x + 5 < r.right() { Hit::Zoom(w.id) }
                else { Hit::Title(w.id) }
            } else if x + 1 == r.right() && y + 1 == r.bottom() { Hit::Corner(w.id) }
            else if x == r.x || x + 1 == r.right() || y + 1 == r.bottom() { Hit::Border(w.id) }
            else { Hit::Content(w.id) };
        }
        Hit::Desktop
    }

    /// Draws the desktop and the windows into `grid` (the screen's size). Text content comes from `cell` (window,
    /// column, row → character and colours); pixel content is drawn over the cells afterwards. Returns which window's
    /// content each cell shows (index + 1, 0: none), for the pixels.
    pub fn draw(&self, grid: &mut Grid, theme: &Theme, cell: &mut dyn FnMut(u32, usize, usize) -> Option<(char, u32, u32)>) -> Vec<u16> {
        let mut owner = self.draw_windows(grid, theme, cell);
        // A whole screen's window over all of its screen, without a frame (100005-APP-0213).
        if let Some((id, r)) = self.whole { self.draw_full(id, r, grid, theme, cell, &mut owner); }
        owner
    }

    fn draw_windows(&self, grid: &mut Grid, theme: &Theme, cell: &mut dyn FnMut(u32, usize, usize) -> Option<(char, u32, u32)>) -> Vec<u16> {
        let (cols, rows) = (self.cols.min(grid.cols), self.rows.min(grid.rows));
        let mut owner = alloc::vec![0u16; cols * rows];
        let full = self.full_screen();
        // What lies outside the screens, or in the margins the safe area leaves (100005-APP-0198): the wallpaper, or the
        // plain desk.
        if self.screens.screens.first().is_some_and(|&first| first != Rect::new(0, 0, cols, rows)) {
            if self.background { grid.fill(Rect::new(0, 0, cols, rows), BACKGROUND.ch, BACKGROUND.style); } else { grid.fill(Rect::new(0, 0, cols, rows), '░', Style::new(0x30485C, 0x182430)); }
        }
        // On one screen a full-screen window is all there is, inside the safe area; on two, the other screen keeps the
        // desk (177-APP-0094).
        if let (Some(id), 1) = (full, self.screens.screens.len()) { self.draw_full(id, self.screens.screens[0], grid, theme, cell, &mut owner); return owner; }
        for s in 0..self.screens.screens.len() {
            let area = self.screen_area(s);
            if self.background { grid.fill(area, BACKGROUND.ch, BACKGROUND.style); } else { grid.fill(area, '░', Style::new(0x30485C, 0x182430)); }
        }
        let top = self.windows.len().saturating_sub(1);
        for (index, w) in self.windows.iter().enumerate() {
            let r = w.rect;
            if r.w < 2 || r.h < 2 || full == Some(w.id) { continue; }
            let focused = index == top;
            // A window being dragged or resized: its frame in the accent colour and its title inverted (211-APP-0037).
            let held = self.held == Some(w.id);
            let frame = if held { Style::new(theme.accent.fg, theme.panel.bg) } else if focused { Style::new(0xFFFFFF, theme.panel.bg) } else { theme.frame };
            let title_style = if held { theme.selected.inverse() } else if focused { theme.selected } else { theme.frame };
            grid.frame_titled(r, if focused { Line::Double } else { Line::Single }, &w.title, frame, title_style);
            if r.w >= 8 { grid.text(r.right() - 5, r.y, "[×]", if focused { Style::new(0xFFFFFF, 0xA03030) } else { frame }); }
            if r.w >= 11 { grid.text(r.right() - 8, r.y, if w.restore.is_some() { "[⇕]" } else { "[▲]" }, frame); }
            grid.put(r.right() - 1, r.bottom() - 1, '◆', if focused { theme.accent } else { frame });
            if w.recording && r.w >= 24 { grid.text(r.x + 1, r.y, " ● REC ", Style::new(0xFFFFFF, 0xC02020)); }
            let inner = r.inner();
            for y in inner.y..inner.bottom().min(rows) {
                for x in inner.x..inner.right().min(cols) {
                    let (cx, cy) = (x - inner.x, y - inner.y);
                    match w.content {
                        Content::Text => {
                            let (ch, fg, bg) = if cx < w.size.0 && cy < w.size.1 { cell(w.id, cx, cy).unwrap_or((' ', 0, 0)) } else { (' ', theme.panel.fg, 0) };
                            grid.put(x, y, ch, Style::new(fg, bg));
                            owner[y * cols + x] = 0;
                        }
                        Content::Pixels => { grid.put(x, y, PIXELS.ch, PIXELS.style); owner[y * cols + x] = index as u16 + 1; }
                    }
                }
            }
            // The frame covers what is below it.
            for y in r.y..r.bottom().min(rows) {
                for x in r.x..r.right().min(cols) { if x < inner.x || x >= inner.right() || y < inner.y || y >= inner.bottom() { owner[y * cols + x] = 0; } }
            }
        }
        if let Some(id) = full { let screen = self.content(id); self.draw_full(id, screen, grid, theme, cell, &mut owner); }
        owner
    }

    // A full-screen window over `area`, its content from the area's corner; while it is placed, its frame over it.
    fn draw_full(&self, id: u32, area: Rect, grid: &mut Grid, theme: &Theme, cell: &mut dyn FnMut(u32, usize, usize) -> Option<(char, u32, u32)>, owner: &mut [u16]) {
        let (cols, rows) = (self.cols.min(grid.cols), self.rows.min(grid.rows));
        let (Some(index), Some(w)) = (self.index(id), self.get(id)) else { return };
        let visible = if self.held == Some(id) {
            // Placement overlays the frame while full-screen content keeps its size and coordinates.
            grid.frame_titled(area, Line::Double, &w.title, Style::new(theme.accent.fg, theme.panel.bg), theme.selected.inverse());
            area.inner()
        } else { area };
        for y in area.y..area.bottom().min(rows) {
            for x in area.x..area.right().min(cols) {
                if !visible.contains(x, y) { continue; }
                let (cx, cy) = (x - area.x, y - area.y);
                match w.content {
                    Content::Text => {
                        let (ch, fg, bg) = if cx < w.size.0 && cy < w.size.1 { cell(id, cx, cy).unwrap_or((' ', 0, 0)) } else { (' ', theme.panel.fg, 0) };
                        grid.put(x, y, ch, Style::new(fg, bg));
                        owner[y * cols + x] = 0;
                    }
                    Content::Pixels => { grid.put(x, y, PIXELS.ch, PIXELS.style); owner[y * cols + x] = index as u16 + 1; }
                }
            }
        }
    }

    /// One line of state for the log (tests follow it): the windows bottom to top as `id@x,y,wxh`.
    pub fn status(&self) -> String {
        let windows: Vec<String> = self.windows.iter().map(|w| format!("{}@{},{},{}x{}", w.id, w.rect.x, w.rect.y, w.rect.w, w.rect.h)).collect();
        let full = self.full_screen().map_or(String::new(), |id| format!(" FULL={}", id));
        let held = self.held.map_or(String::new(), |id| format!(" DRAG={}", id));
        let full = format!("{}{}", full, self.whole.map_or(String::new(), |(id, _)| format!(" WHOLE={}", id)));
        let screens = if self.screens.screens.len() > 1 { format!(" SCREENS={}", self.screens.screens.len()) } else { String::new() };
        format!("FOCUS={} WINDOWS={}{}{}{}", self.focus().map_or(String::from("-"), |id| format!("{}", id)), windows.join(" "), full, held, screens)
    }
}

/// The pixel of a pixel window's content under pixel `at` of the grid (205-KRN-0394): the content has 8 × 16 pixels a
/// cell of `inner`, each cell shown over `cell` pixels of the grid (wm's scale) as `blit` draws it; outside `inner`, its
/// nearest pixel.
pub fn content_pixel(at: (usize, usize), cell: (usize, usize), inner: Rect) -> (usize, usize) {
    let (cw, ch) = (cell.0.max(1), cell.1.max(1));
    let (left, top) = (inner.x * cw, inner.y * ch);
    let x = at.0.clamp(left, left + (inner.w * cw).max(1) - 1) - left;
    let y = at.1.clamp(top, top + (inner.h * ch).max(1) - 1) - top;
    (x * 8 / cw, y * 16 / ch)
}

/// Half of area `a`: 0 left, 1 right, 2 top, 3 bottom.
pub fn half_of(a: Rect, side: usize) -> Rect {
    match side { 0 => Rect::new(a.x, a.y, a.w / 2, a.h), 1 => Rect::new(a.x + a.w / 2, a.y, a.w - a.w / 2, a.h), 2 => Rect::new(a.x, a.y, a.w, a.h / 2), _ => Rect::new(a.x, a.y + a.h / 2, a.w, a.h - a.h / 2) }
}

/// A quarter of area `a`: 1 top left, 2 top right, 3 bottom left, 4 bottom right.
pub fn quarter_of(a: Rect, n: usize) -> Rect {
    let (w, h) = (a.w / 2, a.h / 2);
    let (right, bottom) = (n == 2 || n == 4, n >= 3);
    Rect::new(if right { a.x + w } else { a.x }, if bottom { a.y + h } else { a.y }, if right { a.w - w } else { w }, if bottom { a.h - h } else { h })
}

/// What the window manager does after a key or a mouse event.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Action {
    /// Not for `wm`: the focused window's program gets it.
    Forward,
    /// Handled; draw again.
    Redraw,
    /// Close a window: its program is asked to end.
    Close(u32),
    /// Start a program in a new window.
    Run(String),
    /// MIND Hub's window, which the shell starts in its window (shell.wit 1.13, 100003-APP-0163).
    HubWindow,
    /// The update the updater found, shown and asked about in the shell's window (351-APP-0201).
    UpdateWindow,
    /// Leave: the programs keep running, their windows hidden, until the next `wm`.
    Detach,
    /// Ask every program to end, then leave.
    CloseAll,
    /// A mouse event for the program of window `id` (issue u001): at cell (x, y) of its content, with the buttons
    /// held and the wheel's steps.
    Pointer { id: u32, x: usize, y: usize, buttons: u8, wheel: i32, across: i32 },
    /// Settings changed the desktop background (000-APP-0048): use it and keep it.
    Settings(crate::background::Config),
    /// A key of the on-screen keyboard (100005-APP-0197): its event word, to go where a keyboard's key would go.
    Typed(usize),
    /// The desk's shortcuts changed (100005-APP-0203): keep the configuration; the line for the status line.
    Pinned(crate::background::Config, String),
    /// Settings asks for the clock to be set (000-APP-0055): through the shell, which asks the user in its window.
    SetClock { date: u32, seconds: u32 },
    /// The time zone through the shell (shell.wit 1.9, 000-APP-0099).
    SetZone { west: bool, minutes: u32 },
    /// The keyboard page's layout and switch, set through the shell (shell.wit 1.10, 000-APP-0048).
    SetKeymap { layout: usize, switch: usize },
    /// The machine's name, set through the shell (shell.wit 1.11, 000-APP-0123).
    SetHostname(String),
    /// A level of the sound page, through the shell's `volume` or `mic` (000-APP-0076, 000-APP-0077).
    Level(String),
    /// A line of the screen page for the shell: a screen's place, `screen place` (177-APP-0094), or the first screen's
    /// mode at the next start, `screen mode` (000-APP-0111).
    Screen(String),
}

/// What wm tells a program about its ask for a whole screen (100005-APP-0213): the grant, a refusal, or the grant's
/// end and why; the desk, the keys and the pointer are wm's again after a refusal or an end.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WholeNews { Granted { id: u32, screen: usize, listed: bool }, Refused { id: u32 }, Ended { id: u32, why: &'static str } }

impl core::fmt::Display for WholeNews {
    fn fmt(&self, f: &mut core::fmt::Formatter) -> core::fmt::Result {
        match self {
            WholeNews::Granted { id, screen, listed } => write!(f, "WHOLE {} GRANTED, SCREEN {}{}", id, screen, if *listed { ", ON THE OWNER'S LIST" } else { "" }),
            WholeNews::Refused { id } => write!(f, "WHOLE {} REFUSED", id),
            WholeNews::Ended { id, why } => write!(f, "WHOLE {} ENDED: {}", id, why),
        }
    }
}

/// The question that grants a whole screen (100005-APP-0213): its width and height in cells, the most its lines take.
const GRANT_SIZE: (usize, usize) = (42, 9);

/// Where the question for a whole screen is on a screen of `w` × `h` cells: its frame, and its Allow and Refuse buttons
/// on its last row.
pub fn grant_rects(w: usize, h: usize) -> (Rect, Rect, Rect) {
    let frame = Rect::new(0, 0, w, h).centered(GRANT_SIZE.0.min(w), GRANT_SIZE.1.min(h));
    let inner = frame.inner();
    let (y, both) = (inner.bottom().saturating_sub(1), "[ Allow ]".len() + 2 + "[ Refuse ]".len());
    let x = inner.x + inner.w.saturating_sub(both) / 2;
    (frame, Rect::new(x, y, 9, 1), Rect::new(x + 11, y, 10, 1))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Drag {
    /// The title held at (dx, dy) of the frame, pressed at `from` until the mouse first moves; a maximized or snapped
    /// window gets its frame back then.
    Move { id: u32, dx: usize, dy: usize, from: Option<(usize, usize)>, unsnap: bool },
    Resize { id: u32 },
}

/// `List`: the window list (211-APP-0014), the selected window and its place in the list (kept when it closes).
/// `Settings`: one window for what can be configured (000-APP-0048).
pub enum Mode { Normal, Move { id: u32, before: Rect, restore: Option<Rect>, full: bool }, Run(InputLine), Help, Menu(Menu), List { id: Option<u32>, at: usize }, Settings(Settings),
    /// `more ▼`'s menu under the top bar (000-APP-0061): the items moved there, the chosen one, and its column.
    More { items: Vec<Bar>, row: usize, at: usize },
    /// The touch launcher over the first screen (100005-APP-0197).
    Launcher(Launcher),
    /// The offer to remove shortcut `index` from the desk (100005-APP-0203), `selected` the button the keys chose.
    Unpin { index: usize, selected: usize },
    /// Window `id`'s ask for all of `screen` (100005-APP-0213), on that screen: `selected` 0 allows, 1 refuses.
    Grant { id: u32, screen: usize, selected: usize } }

/// A press on a shortcut of the desk (100005-APP-0203): which, where and when; whether it moved away or was held.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Tap { index: usize, x: usize, y: usize, at: usize, moved: bool, held: bool }

/// A finger down in touch mode that wm holds back until it knows what it is (100005-APP-0197 item 4): where and when it
/// came down, the first screen's edges near it, whether it was held still (the second button at its lift) and whether
/// it became wm's (a swipe, or the menu a hold on the desktop opened), the rest of it then wm's until it lifts.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Finger { x: usize, y: usize, at: usize, edges: Vec<Edge>, held: bool, taken: bool }

pub const HELP: [&str; 21] = [
    "Alt+Tab, Alt+Shift+Tab — the next window, the previous one",
    "Alt+← → ↑ ↓ — half the screen (Shift: to the screen on that side); Alt+1…4 — a quarter; Alt+Enter — maximize or restore",
    "Alt+F — full screen for the window in front, without the frame or the bars; Alt+F again: its frame back",
    "Alt+0 or a double click on the title — the frame back to its content's first size (a camera's picture pixel for pixel)",
    "Alt+L — the list of windows: arrows and Enter or a click bring one to the front, Alt+W closes it",
    "Alt+M — move and resize: arrows move, Shift+arrows resize, Enter ends (at an edge it snaps), Esc goes back",
    "Alt+W or Alt+F4 — close the window (its program ends, or asks first about what is not saved)",
    "Alt+R — run a program in a new window: fm, top, clock, dzen-clock, edit <file>, …",
    "Alt+P or a right click on the desktop — the programs by category: a click or Enter starts one",
    "Alt+Q — leave wm: the programs keep running, the next wm shows them where they were",
    "Alt+X — close every window and leave",
    "A finger in touch mode: in from the left edge — the programs, the bottom — the windows, the top — MIND Hub; held — a right click",
    "Alt+S — Settings: the desktop background (none, a moving pattern, an image; the time, the date, the CPU, the memory)",
    "The items of the top bar can be clicked instead of their keys (\"wm\": the programs; those with no room: in more ▼)",
    "Mouse: a click brings a window to the front and goes to its program, as the wheel does;",
    "  drag the title to move a window (it snaps at the edges; a snapped one gets its size back),",
    "  the ◆ corner to resize it; [▲] maximizes, [⇕] gives the size back; [×] closes",
    "Every other key goes to the window in front only.",
    "Programs started here get only what wm holds and they ask for: the user's files,",
    "  system information, a window; nothing else.",
    "",
];

/// What a click on an item of the top bar does (issue u008): the same as its key — for a host that keeps Alt+Tab and
/// the like for itself. "wm" at the left opens the programs, as Alt+P does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Bar { Programs, Next, Run, Move, Close, Help, Leave, List, Full, Settings, Fit, More }

pub const BAR: [(&str, Bar); 11] = [("Alt+Tab next", Bar::Next), ("Alt+P programs", Bar::Programs), ("Alt+R run", Bar::Run), ("Alt+M move", Bar::Move),
                                    ("Alt+W close", Bar::Close), ("Alt+H help", Bar::Help), ("Alt+Q leave", Bar::Leave), ("Alt+L windows", Bar::List),
                                    ("Alt+F full", Bar::Full), ("Alt+0 fit", Bar::Fit), ("Alt+S settings", Bar::Settings)];

/// The bar's last item when not every item fits; its menu holds the rest (000-APP-0061).
pub const MORE: &str = "more ▼";
/// The most cells the title of the window in front takes at the bar's right.
pub const TITLE_MAX: usize = 24;

/// An item's label: its key and word (`Alt+S settings`), or `more ▼`.
pub fn bar_label(item: Bar) -> &'static str { if item == Bar::More { MORE } else { BAR.iter().find(|b| b.1 == item).map_or("", |b| b.0) } }

/// The top bar on a screen `cols` wide, `title` cells kept at its right for the window in front's title: the cells
/// each item covers (x, width) and what it does, "wm" first and then `│ label ` for each item; and the items moved
/// into `more ▼`'s menu (000-APP-0061). When every item fits, all are on the bar; when not, the items with a key leave
/// first, from the right, until the rest and `more ▼` fit. `Alt+S settings` leaves last and stays at the bar's end, with
/// `more ▼` left of it (the maintainer's word, 2026-10-14).
pub fn bar_layout(cols: usize, title: usize) -> (Vec<(usize, usize, Bar)>, Vec<Bar>) {
    let width = |label: &str| label.chars().count() + 3;
    let room = cols.saturating_sub(title);
    let mut used = 4 + BAR.iter().map(|b| width(b.0)).sum::<usize>();
    let mut moved = Vec::new();
    let settings = BAR.iter().position(|b| b.1 == Bar::Settings);
    if used > room {
        used += width(MORE);
        let keyed = |i: &usize| BAR[*i].0.starts_with("Alt+");
        let other = |i: &usize| Some(*i) != settings;
        let order: Vec<usize> = (0..BAR.len()).rev().filter(|i| keyed(i) && other(i)).chain((0..BAR.len()).rev().filter(|i| !keyed(i) && other(i))).chain(settings).collect();
        for i in order {
            if used <= room { break; }
            used -= width(BAR[i].0);
            moved.push(i);
        }
        moved.sort();
    }
    let mut items = alloc::vec![(0, 3.min(cols), Bar::Programs)];
    let mut x = 4;
    let stays = |i: &usize| !moved.contains(i);
    let shown = (0..BAR.len()).filter(|i| stays(i) && Some(*i) != settings).map(|i| BAR[i].1).chain((!moved.is_empty()).then_some(Bar::More))
        .chain(settings.filter(stays).map(|i| BAR[i].1));
    for bar in shown {
        let w = width(bar_label(bar)) - 1;
        if x + 1 + w > cols { break; }
        items.push((x + 1, w, bar));
        x += 1 + w;
    }
    (items, moved.iter().map(|&i| BAR[i].1).collect())
}

/// The top bar's items on a screen `cols` wide with no title at its right (`bar_layout`).
pub fn bar_items(cols: usize) -> Vec<(usize, usize, Bar)> { bar_layout(cols, 0).0 }

/// The battery's item at the top bar's right end (211-APP-0070): ` ⚡ 87% ` on the mains, ` ▮ 87% ` on the battery, or
/// once clicked the minutes (` ▮ 2:41 ` left, ` ⚡ 0:45 ` to full, `-:--` when the battery gives none); none without
/// a battery.
pub fn battery_chip(power: Option<&Power>, minutes: bool) -> Option<String> {
    let p = power?;
    let mark = if p.on_ac { "⚡" } else { "▮" };
    Some(if minutes { format!(" {} {} ", mark, hours(p.minutes())) } else { format!(" {} {}% ", mark, p.percent) })
}

/// The window manager's state over the desk: modes, the drag of the mouse, the notice on the status line.
pub struct Wm {
    pub desk: Desk,
    pub mode: Mode,
    pub notice: Option<String>,
    /// A notice that offers a command, and the command: a click on the status line runs it while the notice shows
    /// (000-APP-0086: the safe start's opens the shell's window).
    pub offer: Option<(String, String)>,
    drag: Option<Drag>,
    /// The mouse in cells, once it moved.
    pub pointer: Option<(usize, usize)>,
    buttons: u8,
    /// The window whose content got a button's press: it gets the mouse until every button is up.
    grab: Option<u32>,
    /// The desktop menu's programs by category (issue u003), from the boot disk.
    pub programs: Vec<menu::Item>,
    /// The desktop background's configuration, as Settings shows and changes it (000-APP-0048).
    pub background: Config,
    /// `wm` holds the shell's commands (`SLOT_SHELL`): Settings can set the clock through the shell (000-APP-0055).
    pub shell: bool,
    /// How Settings read a directory when browsing for the picture (000-APP-0072).
    pub lister: crate::settings::Lister,
    /// The battery as last read (211-APP-0070; `battery_read`), and the warning that it is nearly empty (100005-APP-0369).
    pub battery: Battery, pub low: Warning,
    // A press that put the warning away: its rest, until every button is up, is nobody's.
    low_press: bool,
    /// The aquarium's fish followed and every live fish's number (000-APP-0172), and whether a tilt sensor spoke
    /// (100005-APP-0206), for the Settings page.
    pub fish: (Option<u32>, Vec<u32>), pub tilt: bool,
    /// The battery's item shows the minutes in place of the charge.
    pub battery_minutes: bool,
    /// MIND Hub's requests that wait for the user, as `improve` last saw them (100003-APP-0153): a mark left of the battery.
    pub hub: Vec<u64>,
    /// The update the updater found, as the shell last saw it (351-APP-0201): a mark left of the hub's.
    pub update: crate::found::Found,
    /// The lines entered in the Run window, ↑ and ↓ bringing them back (000-APP-0154), and whether one came since they were
    /// last kept (`RUNS_FILE`).
    pub runs: alloc::boxed::Box<History<RUNS>>,
    pub runs_changed: bool,
    /// The time in ms, as the caller last gave it: two presses on a title within `DOUBLE_MS` are a double click.
    pub now: usize,
    /// The screen in pixels and wm's scale in percent, which Settings' screen page shows and changes (000-APP-0061).
    pub pixels: (usize, usize),
    pub scale: u16,
    /// The desk's screens by name and place in pixels, as last laid out (177-APP-0094), for the screen page's places.
    pub screens: Vec<crate::settings::DeskScreen>,
    /// The screen's safe area in force (100005-APP-0198): the board's or data/wm.conf's, None when off or none given;
    /// the first screen is laid out inside it (`screens::inset`).
    pub safe: Option<screens::Edges>,
    // The desk's screens as last laid out, before the safe area.
    laid: Layout,
    /// The first screen's modes and the one at the next start (000-APP-0111), for Settings' screen page.
    pub modes: crate::settings::ScreenModes,
    // The last press on a title: the window, the cell and when.
    title_press: Option<(u32, usize, usize, usize)>,
    // The screen the desktop menu was opened on (177-APP-0094).
    menu_screen: usize,
    /// Touch mode (100005-APP-0197), as `launcher::touch_on` decided it, and the screen's own panel it decided from.
    pub touch: bool,
    pub native: (usize, usize),
    // A press on a shortcut of the desk.
    tap: Option<Tap>,
    // A finger held back in touch mode (100005-APP-0197 item 4), and whether its press is being given late.
    finger: Option<Finger>,
    giving: bool,
    /// Pointer events owed to windows by a finger given late (100005-APP-0197 item 4): the caller sends them, oldest
    /// first, before the action that came with them.
    pub owed: Vec<Action>,
    /// The on-screen keyboard (100005-APP-0197), in touch mode; whether a field opened it (Run's line), to hide it
    /// when the field goes.
    pub keyboard: Keyboard,
    keyboard_asked: bool,
    /// The window in front whose field with a caret has the focus (window.wit 2.1, 100005-KRN-0412), as last told.
    text_field: Option<u32>,
    /// What the programs are to hear about their asks for a whole screen (100005-APP-0213), oldest first; the caller
    /// takes them.
    pub whole_news: Vec<WholeNews>,
}

/// Cell (x, y) of the desk within `r`; just past its far corner, where no dialog inside it is, when outside it
/// (177-APP-0094).
fn local(r: Rect, x: usize, y: usize) -> (usize, usize) { if r.contains(x, y) { (x - r.x, y - r.y) } else { (r.w, r.h) } }

/// Where windows go on screen `s` of `layout` (`screens::area`), the first's above the `kept` rows at its foot.
fn area_above(layout: &Layout, s: usize, kept: usize) -> Rect {
    let r = screens::area(layout, s);
    if s > 0 || kept == 0 { return r; }
    let foot = layout.screens[0].bottom().saturating_sub(kept).clamp(r.y + 1, r.bottom().max(r.y + 1));
    Rect::new(r.x, r.y, r.w, foot - r.y)
}

/// The warning that the battery is nearly empty (100005-APP-0369): its width in cells, its colours, and its lines.
const LOW_WIDTH: usize = 34;
const LOW: Style = Style::new(0xFFFFFF, 0xB02020);
fn low_lines(charge: u8, step: u8) -> Vec<String> {
    let left = format!("{}% of the battery is left.", charge);
    if step > 3 { return Vec::from([left, String::from("Plug the charger in.")]); }
    Vec::from([left, String::from("Plug the charger in now: the"), String::from("machine may turn itself off.")])
}

/// The Run dialog's size in cells: its prompt, the line typed, a blank row and its buttons, in a frame.
const RUN_SIZE: (usize, usize) = (60, 6);

/// Where the Run dialog is on a screen of `w` × `h` cells (100005-APP-0209): its frame, its Run and Cancel buttons on
/// its last row, and its × on the frame's top right, three cells wide.
pub fn run_rects(w: usize, h: usize) -> (Rect, Rect, Rect, Rect) {
    let frame = Rect::new(0, 0, w, h).centered(RUN_SIZE.0, RUN_SIZE.1);
    let inner = frame.inner();
    let (y, both) = (inner.bottom().saturating_sub(1), "[ Run ]".len() + 2 + "[ Cancel ]".len());
    let x = inner.x + inner.w.saturating_sub(both) / 2;
    (frame, Rect::new(x, y, 7, 1), Rect::new(x + 9, y, 10, 1), Rect::new(frame.right().saturating_sub(5), frame.y, 3, 1))
}

/// `draw` in a grid of `r`'s cells, copied from `grid` and back: what is drawn there keeps within that screen.
fn within<T>(grid: &mut Grid, r: Rect, draw: impl FnOnce(&mut Grid) -> T) -> T {
    if r == grid.area() { return draw(grid); }
    let (w, h) = (r.w.min(grid.cols.saturating_sub(r.x)), r.h.min(grid.rows.saturating_sub(r.y)));
    let mut cells: Vec<Cell> = (0..w * h).map(|i| grid.get(r.x + i % w.max(1), r.y + i / w.max(1))).collect();
    if cells.is_empty() { cells.push(Cell::BLANK); }
    let out = draw(&mut Grid::new(&mut cells, w, h));
    for (i, c) in cells.iter().enumerate().take(w * h) { grid.put(r.x + i % w, r.y + i / w, c.ch, c.style); }
    out
}

/// Two presses on the same cell of a title within this many ms are a double click.
pub const DOUBLE_MS: usize = 400;

/// The Run window's lines kept (000-APP-0154): the file, and how many.
pub const RUNS_FILE: &str = "data/wm-run.txt";
pub const RUNS: usize = 16;

/// The Run window's lines as `RUNS_FILE` keeps them: a comment, then one a line, the oldest first.
pub fn runs_text(runs: &History<RUNS>) -> String {
    let mut out = String::from("# wm's Run window (Alt+R): the lines entered, the oldest first (000-APP-0154)\n");
    for age in (0..runs.len()).rev() { if let Some(line) = runs.get(age) { out.push_str(line); out.push('\n'); } }
    out
}

/// `RUNS_FILE`'s lines into `runs`, the newest last; a comment, an empty line and a control character are left out.
pub fn runs_read(text: &str, runs: &mut History<RUNS>) {
    for line in text.lines().map(str::trim).filter(|l| !l.is_empty() && !l.starts_with('#') && !l.chars().any(char::is_control)) { runs.push(line); }
}

impl Wm {
    pub fn new(cols: usize, rows: usize) -> Self { Self { desk: Desk::new(cols, rows), mode: Mode::Normal, notice: None, offer: None, drag: None, pointer: None, buttons: 0, grab: None, programs: Vec::new(), background: Config::default(), shell: false, lister: crate::settings::no_files, battery: Battery::Unread, low: Warning::default(), low_press: false, fish: (None, Vec::new()), tilt: false, battery_minutes: false, hub: Vec::new(), update: crate::found::Found::default(), runs: alloc::boxed::Box::new(History::new()), runs_changed: false, now: 0, pixels: (cols * 8, rows * 16), scale: 100, screens: Vec::new(), modes: crate::settings::ScreenModes::default(), title_press: None, menu_screen: 0, touch: false, native: (cols * 8, rows * 16), tap: None, finger: None, giving: false, owed: Vec::new(), keyboard: Keyboard::new(), keyboard_asked: false, text_field: None, safe: None, laid: screens::layout((cols, rows), &[]), whole_news: Vec::new() } }

    /// wm's scale became `scale`, its grid `cols` × `rows` (000-APP-0061): the frames follow, an open Settings
    /// window too; the pointer is placed again by the next mouse event.
    pub fn rescale(&mut self, cols: usize, rows: usize, scale: u16) { self.relayout(screens::layout((cols, rows), &[]), scale); }

    /// The desk's screens laid out anew, in cells at wm's scale `scale` (177-APP-0094): the frames follow (`arrange`), and
    /// an open Settings window takes the first screen's size.
    pub fn relayout(&mut self, layout: Layout, scale: u16) {
        // A whole screen, or the question for one, is for the screens as they were (100005-APP-0213).
        self.end_whole("the screens changed");
        if let Mode::Grant { id, .. } = self.mode { self.mode = Mode::Normal; self.whole_news.push(WholeNews::Refused { id }); }
        self.laid = layout.clone();
        let mut layout = layout;
        if let Some(edges) = self.safe { screens::inset(&mut layout, crate::scale::cell(scale), edges); }
        self.desk.arrange(layout);
        self.scale = scale;
        (self.pointer, self.drag, self.tap) = (None, None, None);
        let first = self.first();
        if let Mode::Settings(settings) = &mut self.mode { settings.resize((first.w, first.h), scale); }
        // A finger's press does not survive a turn of the screen (100005-APP-0203).
        if let Mode::Launcher(open) = &mut self.mode { open.cancel(); }
        self.keyboard.cancel();
        self.sync_keyboard();
        self.keep_chosen();
    }

    /// The safe area in force became `edges` (100005-APP-0198): the screens laid out again, the first inside it.
    pub fn set_safe(&mut self, edges: Option<screens::Edges>) {
        let edges = edges.filter(|e| e.iter().any(|&v| v > 0));
        if edges == self.safe { return; }
        self.safe = edges;
        self.relayout(self.laid.clone(), self.scale);
    }

    /// The pointer's input went elsewhere for a while, its releases with it (MOB's full-screen panel check, started by
    /// Run's button on its press, 100005-MOB-0077): the buttons held, a drag, a tap, a grab and a press on the keys or
    /// in the launcher are forgotten, so that the next press is one (100005-APP-0209).
    pub fn let_go(&mut self) {
        (self.buttons, self.drag, self.tap, self.grab, self.desk.held) = (0, None, None, None, None);
        self.keyboard.cancel();
        if let Mode::Launcher(open) = &mut self.mode { open.cancel(); }
    }

    /// Pixel window `id`, of the program whose task is named `program`, asks for all of screen `screen`
    /// (100005-APP-0213): wm asks the user on that screen, or grants it at once to a program on the owner's list
    /// (`whole-screen` in data/wm.conf, by the task's name, never the window's title). Whether it was granted at once (or
    /// held already); why not, when the ask cannot be taken now.
    pub fn ask_whole(&mut self, id: u32, screen: usize, program: Option<&str>) -> Result<bool, &'static str> {
        let Some(w) = self.desk.get(id) else { return Err("no such window") };
        if w.content != Content::Pixels { return Err("only a pixel window can have a whole screen") };
        if screen >= self.laid.screens.len() { return Err("no such screen") };
        match self.desk.whole {
            Some((held, _)) if held == id && self.laid.screens[screen] == self.desk.content(id) => return Ok(true),
            Some(_) => return Err("another window has a whole screen"),
            None => {}
        }
        if !matches!(self.mode, Mode::Normal) { return Err("wm is asking something else") }
        if program.is_some_and(|name| self.background.whole_listed(name)) {
            self.give_whole(id, screen, true);
            return Ok(true);
        }
        self.mode = Mode::Grant { id, screen, selected: 1 };
        Ok(false)
    }

    // Screen `screen` given whole to window `id`, in front over all of it. Given without a question, a press or a drag
    // under way is forgotten: it was not made on the window.
    fn give_whole(&mut self, id: u32, screen: usize, listed: bool) {
        let Some(&area) = self.laid.screens.get(screen) else { return };
        self.desk.raise(id);
        self.desk.whole = Some((id, area));
        if listed { self.let_go(); }
        self.whole_news.push(WholeNews::Granted { id, screen, listed });
    }

    // The user's answer to the question for a whole screen: Allow puts the window in front over all of the screen.
    fn grant(&mut self, allow: bool) -> Action {
        let Mode::Grant { id, screen, .. } = core::mem::replace(&mut self.mode, Mode::Normal) else { return Action::Redraw };
        if allow && screen < self.laid.screens.len() && self.desk.get(id).is_some() { self.give_whole(id, screen, false); }
        else { self.whole_news.push(WholeNews::Refused { id }); }
        Action::Redraw
    }

    /// The whole screen given back (100005-APP-0213), `why` for its program: the desk, the bars and the keys show again
    /// and the pointer's next press is one. Whether one was granted.
    pub fn end_whole(&mut self, why: &'static str) -> bool {
        let Some((id, _)) = self.desk.whole.take() else { return false };
        self.whole_news.push(WholeNews::Ended { id, why });
        self.let_go();
        self.sync_keyboard();
        true
    }

    /// The window granted a whole screen and that screen's index (100005-APP-0213), from wm's own state.
    pub fn whole(&self) -> Option<(u32, usize)> {
        let (id, area) = self.desk.whole?;
        self.laid.screens.iter().position(|&s| s == area).map(|screen| (id, screen))
    }

    /// Window `id`'s program ended its ask or its grant (window.wit 2.1): the question for it closes, the screen comes back.
    pub fn drop_whole(&mut self, id: u32) {
        if self.desk.whole.is_some_and(|(w, _)| w == id) { self.end_whole("the program ended it"); }
        if matches!(self.mode, Mode::Grant { id: asked, .. } if asked == id) { self.mode = Mode::Normal; self.whole_news.push(WholeNews::Refused { id }); }
    }

    /// Window `id` gone with its program: a whole screen it had, or the question for one, ends with it.
    pub fn remove(&mut self, id: u32) -> Option<Win> {
        if self.desk.whole.is_some_and(|(w, _)| w == id) { self.end_whole("the window closed"); }
        if matches!(self.mode, Mode::Grant { id: asked, .. } if asked == id) { self.mode = Mode::Normal; self.whole_news.push(WholeNews::Refused { id }); }
        self.desk.remove(id)
    }

    // Whether a whole screen's window covers the first screen, its bars and its keys.
    fn whole_first(&self) -> bool { self.desk.whole.is_some_and(|(_, r)| r.contains(self.first().x, self.first().y)) }

    /// A cell's size in pixels at wm's scale.
    pub fn cell(&self) -> (usize, usize) { crate::scale::cell(self.scale) }

    /// The launcher's area within the first screen: between its bars (100005-APP-0197), or between the top bar and the
    /// on-screen keyboard while it shows (100005-APP-0212).
    pub fn launcher_area(&self) -> Rect {
        let (view, first) = (self.dialog_view(), self.first());
        Rect::new(0, 1, view.w, view.h.saturating_sub(if view.h < first.h { 1 } else { 2 }))
    }

    // The open launcher's parts, with the keyboard's button while the keyboard can show and is hidden.
    fn launcher_layout(&self, open: &Launcher) -> launcher::Layout { open.layout_keys(self.launcher_area(), self.cell(), self.touch && !self.keyboard.open) }

    // The entry the launcher's keys chose kept in sight after its list was laid out anew (100005-APP-0212).
    fn keep_chosen(&mut self) {
        let Mode::Launcher(open) = &self.mode else { return };
        let layout = self.launcher_layout(open);
        if let Mode::Launcher(open) = &mut self.mode { open.keep(&self.programs, &layout); }
    }

    /// The launcher's icon on the desk, in touch mode while the first screen shows its bars and the on-screen keyboard
    /// is hidden (open, it leaves the line being edited clear).
    pub fn icon(&self) -> Option<Rect> { (self.touch && !self.full_first() && !self.keyboard.open).then(|| launcher::icon(self.desk.between(), self.cell())) }

    // The rows at the first screen's foot that touch mode's icons and the status line take (100005-APP-0401), so that no window's last
    // lines are under them; none on a screen so low that they are over a third of what is between the bars.
    fn foot(&self) -> usize {
        let all = screens::area(&self.desk.screens, 0);
        let rows = launcher::target(self.cell()).1;
        if self.touch && 3 * rows <= all.h { rows + 1 } else { 0 }
    }

    /// The on-screen keyboard's keys on the first screen, while it shows (100005-APP-0197).
    pub fn keyboard_panel(&self) -> Option<Rect> { (self.touch && self.keyboard.open && !self.whole_first()).then(|| keyboard::panel(self.first(), self.cell())) }

    /// The keyboard's icon right of the launcher's, while the keyboard is hidden.
    pub fn keyboard_icon(&self) -> Option<Rect> { self.icon().map(|launcher| keyboard::icon(self.desk.between(), launcher)) }

    /// The on-screen keyboard shown, by its icon or by a field that asks for text (`asked`): no window loses the focus
    /// or its text, the windows of the first screen keep above it.
    pub fn show_keyboard(&mut self, asked: bool) {
        if !self.touch || self.keyboard.open { return; }
        (self.keyboard.open, self.keyboard_asked) = (true, asked);
        self.keyboard.cancel();
        self.sync_keyboard();
    }

    /// Window `id` in front says a field of its own with a caret has the focus, or None that none has (window.wit 2.1,
    /// 100005-KRN-0412): the keys open when the mark comes and hide when it goes, unless the user hid them for that field,
    /// which keeps them hidden until the mark comes again. A window behind, or one under a dialog of wm, cannot open them.
    /// Whether the window that wants text changed.
    pub fn text_wanted(&mut self, id: Option<u32>) -> bool {
        let id = id.filter(|&id| self.desk.focus() == Some(id) && matches!(self.mode, Mode::Normal));
        if id == self.text_field { return false; }
        self.text_field = id;
        if id.is_some() { self.show_keyboard(true) } else { self.sync_keyboard() }
        true
    }

    /// The on-screen keyboard hidden: by its ▼, or because its field went.
    pub fn hide_keyboard(&mut self) {
        (self.keyboard.open, self.keyboard_asked) = (false, false);
        self.keyboard.cancel();
        self.sync_keyboard();
    }

    /// The desk's rows kept for the on-screen keyboard brought to what it shows now; it hides with touch mode and with
    /// the field that asked for it (a dismissal by its ▼ is the user's and stays while that field is edited).
    pub fn sync_keyboard(&mut self) {
        if self.keyboard.open && (!self.touch || (self.keyboard_asked && !matches!(self.mode, Mode::Run(_)) && self.text_field.is_none())) {
            (self.keyboard.open, self.keyboard_asked) = (false, false);
            self.keyboard.cancel();
        }
        self.desk.stand(self.foot());
        let rows = self.keyboard_panel().map_or(0, |p| self.first().bottom().saturating_sub(p.y));
        if rows == self.desk.kept { return; }
        self.desk.keep(rows);
        self.keep_chosen();
    }

    // Where the open dialog is drawn: Run, the menu, the launcher and its offer above the on-screen keyboard, so that
    // Run's line and the item chosen stay in sight (100005-APP-0212).
    fn dialog_view(&self) -> Rect {
        let view = self.view();
        let above = matches!(self.mode, Mode::Run(_) | Mode::Menu(_) | Mode::Launcher(_) | Mode::Unpin { .. } | Mode::Grant { .. });
        match self.keyboard_panel() {
            Some(p) if above && p.y > view.y && view.contains(p.x, p.y) => Rect::new(view.x, view.y, view.w, (p.y - view.y).min(view.h)),
            _ => view,
        }
    }

    // Whether the open menu covers cell (x, y).
    fn menu_covers(&self, x: usize, y: usize) -> bool {
        let Mode::Menu(open) = &self.mode else { return false };
        let view = self.dialog_view();
        let (lx, ly) = local(view, x, y);
        view.contains(x, y) && open.rects(&self.programs, view.w, view.h).iter().any(|r| r.contains(lx, ly))
    }

    // A pointer event while the keyboard shows, over its keys or with a finger down on them: the keys take it, no
    // window, dialog or bar sees it.
    fn keyboard_pointer(&mut self, panel: Rect, x: usize, y: usize, buttons: u8, pressed: bool, released: bool) -> Action {
        let now = self.now;
        if pressed { self.keyboard.press(panel, x, y, now); return Action::Redraw; }
        if released {
            return match self.keyboard.release(panel, x, y, now) {
                keyboard::Outcome::Stay => Action::Redraw,
                keyboard::Outcome::Hide => { self.hide_keyboard(); Action::Redraw }
                keyboard::Outcome::Type(word) => Action::Typed(word),
            };
        }
        if buttons & 1 != 0 { self.keyboard.drag(panel, x, y); }
        Action::Redraw
    }

    /// The shortcuts' tiles on the desk (100005-APP-0203), the first `n` of them where only `n` fit.
    pub fn tiles(&self) -> Vec<Rect> {
        let labels: Vec<&str> = self.background.shortcuts.iter().map(|s| s.label.as_str()).collect();
        shortcuts::tiles(self.desk.between(), self.cell(), &labels)
    }

    /// The shortcut at cell (x, y) of the desk, where nothing covers it.
    fn tile_at(&self, x: usize, y: usize) -> Option<usize> {
        if self.desk.hit(x, y) != Hit::Desktop { return None; }
        self.tiles().iter().position(|r| r.contains(x, y))
    }

    /// The touch launcher opened at the top of the catalogue, over the first screen: above the on-screen keyboard where
    /// it shows (100005-APP-0212), which stays unless Run's line asked for it.
    pub fn open_launcher(&mut self) { self.mode = Mode::Launcher(Launcher::new()); self.sync_keyboard(); }

    /// The catalogue read from the loader in the place of the one shown; false: not now, as it would move entries under the
    /// pointer or the finger. An open menu or launcher takes it only for its note "Looking for programs…" at its first
    /// level: what stands before that stays where it is, and what is after it goes down (100005-APP-0382).
    pub fn programs_read(&mut self, programs: &[menu::Item]) -> bool {
        let noted = |old: &[menu::Item]| old.iter().position(|item| item.command.is_none() && item.children.is_empty()).is_some_and(|note| programs.starts_with(&old[..note]));
        let fits = match &self.mode {
            Mode::Menu(open) => {
                let view = self.dialog_view();
                let corner = |items: &[menu::Item]| open.rects(items, view.w, view.h).first().map(|r| (r.x, r.y));
                open.levels.len() == 1 && noted(&self.programs) && corner(&self.programs) == corner(programs)
            }
            Mode::Launcher(open) => open.path.is_empty() && noted(&self.programs),
            _ => true,
        };
        if !fits { return false; }
        self.programs = programs.to_vec();
        // A finger that came down on the note opens nothing of what is there now.
        if let Mode::Launcher(open) = &mut self.mode { open.cancel(); }
        self.keep_chosen();
        true
    }

    /// Time passing (`now` ms set by the caller): a press held still on a program in the launcher or on a shortcut
    /// becomes a hold. Whether that changed what is drawn.
    pub fn tick(&mut self) -> bool {
        // A finger held still in touch mode: the second button, or the menu on the desktop (100005-APP-0197 item 4).
        if let Some(mut finger) = self.finger.take() {
            let was = (finger.held, finger.taken);
            self.hold(&mut finger);
            let changed = (finger.held, finger.taken) != was;
            self.finger = Some(finger);
            if changed { return true; }
        }
        let now = self.now;
        if let Mode::Launcher(open) = &mut self.mode { return open.tick(&self.programs, now); }
        match &mut self.tap {
            Some(t) if !t.moved && !t.held && now.saturating_sub(t.at) >= launcher::HOLD_MS => { t.held = true; true }
            _ => false,
        }
    }

    // What the launcher's outcome does: a program pinned closes it, so that the desk shows the new shortcut.
    fn launched(&mut self, outcome: launcher::Outcome) -> Action {
        match outcome {
            launcher::Outcome::Stay => Action::Redraw,
            launcher::Outcome::Close => { self.mode = Mode::Normal; Action::Redraw }
            launcher::Outcome::Run(command) => { self.mode = Mode::Normal; Action::Run(command) }
            launcher::Outcome::Say(text) => { self.notice = Some(text); Action::Redraw }
            launcher::Outcome::Keys => { self.show_keyboard(false); Action::Redraw }
            launcher::Outcome::Pin(item) => {
                let mut config = self.background.clone();
                match shortcuts::pin(&mut config.shortcuts, &item) {
                    Ok(()) => { self.mode = Mode::Normal; self.background = config.clone(); Action::Pinned(config, format!("{} is on the desk: a tap starts it, holding it offers to remove it", item.label)) }
                    Err(why) => { self.notice = Some(why); Action::Redraw }
                }
            }
        }
    }

    // Shortcut `index` started: the program as the catalogue has it now, or why it is not there.
    fn start_shortcut(&mut self, index: usize) -> Action {
        let Some(s) = self.background.shortcuts.get(index) else { return Action::Redraw };
        match shortcuts::find(&self.programs, s).and_then(|item| item.command.clone()) {
            Some(command) => Action::Run(command),
            None => { self.notice = Some(format!("{} is not among the programs now: hold its shortcut to remove it", s.label)); Action::Redraw }
        }
    }

    // The offer's answer: Remove takes shortcut `index` off the desk; anything else keeps it.
    fn unpin(&mut self, index: usize, remove: bool) -> Action {
        self.mode = Mode::Normal;
        if !remove || index >= self.background.shortcuts.len() { return Action::Redraw; }
        let mut config = self.background.clone();
        let gone = config.shortcuts.remove(index);
        self.background = config.clone();
        Action::Pinned(config, format!("{} is off the desk", gone.label))
    }

    /// The desk's screens by name and place, the first first (177-APP-0094): an open screen page shows them.
    pub fn set_screens(&mut self, screens: Vec<crate::settings::DeskScreen>) {
        if screens == self.screens { return; }
        self.screens = screens;
        if let Mode::Settings(settings) = &mut self.mode { settings.set_desk(self.screens.clone()); }
    }

    /// Where the bars are, and the dialogs: the first screen (177-APP-0094); with one screen, the whole grid.
    pub fn first(&self) -> Rect { self.desk.screens.screens.first().copied().unwrap_or(Rect::new(0, 0, self.desk.cols, self.desk.rows)) }

    /// Where the open dialog or menu is: the desktop menu on the screen it was opened on, the rest on the first.
    pub fn view(&self) -> Rect {
        match self.mode {
            Mode::Menu(_) => self.desk.screens.screens.get(self.menu_screen).copied().unwrap_or_else(|| self.first()),
            Mode::Grant { screen, .. } => self.desk.screens.screens.get(screen).copied().unwrap_or_else(|| self.first()),
            _ => self.first(),
        }
    }

    // A full-screen window on the first screen, which then has no bars.
    fn full_first(&self) -> bool { self.whole_first() || self.desk.full_screen().and_then(|id| self.desk.get(id)).is_some_and(|w| self.desk.screen_of(w.rect) == 0) }

    /// A key press (`wm` keys are Alt combinations; others go to the focused window).
    pub fn key(&mut self, key: Key) -> Action {
        // While the warning of a low battery shows, its key puts it away (100005-APP-0369).
        if self.low.shown().is_some() && key.alt() && key.letter() == Some('b') { self.low.put_away(); return Action::Redraw; }
        let action = self.key_event(key);
        self.sync_keyboard();
        action
    }

    fn key_event(&mut self, key: Key) -> Action {
        let launcher_layout = if let Mode::Launcher(open) = &self.mode { Some(self.launcher_layout(open)) } else { None };
        match &mut self.mode {
            Mode::Help => { if matches!(key.code(), Code::Esc | Code::Enter | Code::F(1) | Code::F(10)) || key.alt() { self.mode = Mode::Normal; } return Action::Redraw; }
            Mode::Run(line) => {
                // ↑ and ↓: the lines entered before, the one being typed kept (000-APP-0154).
                if self.runs.key(key, line) { return Action::Redraw; }
                return match line.key(key) {
                    Edit::Submit => self.run_line(),
                    Edit::Cancel => { self.mode = Mode::Normal; Action::Redraw }
                    _ => Action::Redraw,
                };
            }
            Mode::Menu(open) => {
                return match open.key(&self.programs, key) {
                    menu::Outcome::Stay => Action::Redraw,
                    menu::Outcome::Close => { self.mode = Mode::Normal; Action::Redraw }
                    menu::Outcome::Run(command) => { self.mode = Mode::Normal; Action::Run(command) }
                    menu::Outcome::Say(text) => { self.mode = Mode::Normal; self.notice = Some(text); Action::Redraw }
                };
            }
            Mode::Move { id, before, restore, full } => {
                let (id, before, restore, full) = (*id, *before, *restore, *full);
                let step = if key.ctrl() { 8 } else { 1 };
                match (key.code(), key.shift()) {
                    (Code::Left, false) => self.desk.move_by(id, -step, 0),
                    (Code::Right, false) => self.desk.move_by(id, step, 0),
                    (Code::Up, false) => self.desk.move_by(id, 0, -step),
                    (Code::Down, false) => self.desk.move_by(id, 0, step),
                    (Code::Left, true) => self.desk.resize_by(id, -step, 0),
                    (Code::Right, true) => self.desk.resize_by(id, step, 0),
                    (Code::Up, true) => self.desk.resize_by(id, 0, -step),
                    (Code::Down, true) => self.desk.resize_by(id, 0, step),
                    (Code::Enter, _) => { if self.desk.full_screen() != Some(id) { self.desk.snap(id); } self.mode = Mode::Normal; }
                    (Code::Esc, _) => {
                        if self.desk.full_screen() != Some(id) {
                            self.desk.place(id, before); self.desk.set_restore(id, restore);
                            if full { self.desk.toggle_full(id); }
                        }
                        self.mode = Mode::Normal;
                    }
                    _ => {}
                }
                return Action::Redraw;
            }
            Mode::List { .. } => return self.list_key(key),
            Mode::More { items, row, at } => {
                let (count, at) = (items.len(), *at);
                // ↑↓ choose, Enter does it, an Alt key closes the menu and does its own, any other closes it.
                match key.code() {
                    Code::Up => { *row = row.saturating_sub(1); return Action::Redraw; }
                    Code::Down => { *row = (*row + 1).min(count.saturating_sub(1)); return Action::Redraw; }
                    Code::Enter => { let item = items[*row]; self.mode = Mode::Normal; return self.bar(item, at); }
                    _ => { self.mode = Mode::Normal; if !key.alt() { return Action::Redraw; } }
                }
            }
            Mode::Launcher(open) => {
                let Some(layout) = launcher_layout else { return Action::Redraw };
                let outcome = open.key(&self.programs, &layout, key);
                return self.launched(outcome);
            }
            Mode::Unpin { index, selected } => {
                let index = *index;
                return match crate::tui::widgets::buttons_key(key, selected, 2) { Some(choice) => self.unpin(index, choice == Some(0)), None => Action::Redraw };
            }
            Mode::Settings(settings) => {
                return match settings.key(key, &self.background) {
                    Outcome::Stay => Action::Redraw,
                    Outcome::Close => { self.mode = Mode::Normal; Action::Redraw }
                    Outcome::Changed(config) => { self.background = config.clone(); Action::Settings(config) }
                    // The shell sets the clock at once (000-APP-0060): Settings stay open and show the outcome.
                    Outcome::SetClock { date, seconds } => Action::SetClock { date, seconds },
                    Outcome::SetZone { west, minutes } => Action::SetZone { west, minutes },
                    Outcome::SetKeymap { layout, switch } => Action::SetKeymap { layout, switch },
                    Outcome::SetHostname(name) => Action::SetHostname(name),
                    Outcome::Level(line) => Action::Level(line),
                    Outcome::Screen(line) => Action::Screen(line),
                    // The network page's row (550-APP-0033): its program in a window, in front of the closed Settings.
                    Outcome::Run(command) => { self.mode = Mode::Normal; Action::Run(command) }
                };
            }
            Mode::Grant { selected, .. } => {
                return match buttons_key(key, selected, 2) {
                    Some(Some(0)) => self.grant(true),
                    Some(_) => self.grant(false),
                    None => Action::Redraw,
                };
            }
            Mode::Normal => {}
        }
        // Any key of wm gives a whole screen back first (100005-APP-0213); Alt+F does nothing else. A device's menu key
        // (a phone's Power held) is the way out a program never receives while it has the screen.
        if key.alt() && self.end_whole("a key of wm") && key.letter() == Some('f') { return Action::Redraw; }
        if key.code() == Code::Menu && self.end_whole("the menu key") { return Action::Redraw; }
        let focus = self.desk.focus();
        if !key.alt() {
            if focus.is_some() { return Action::Forward; }
            // An empty desktop: Enter runs a program, F1 shows the keys.
            return match key.code() {
                Code::Enter => { self.open_run() }
                Code::F(1) => { self.mode = Mode::Help; Action::Redraw }
                _ => Action::Redraw,
            };
        }
        let letter = key.letter();
        match (key.code(), letter) {
            (Code::Tab, _) => { self.next(key.shift()); Action::Redraw }
            (Code::Left | Code::Right | Code::Up | Code::Down, _) if key.shift() => {
                let side = match key.code() { Code::Left => Side::Left, Code::Right => Side::Right, Code::Up => Side::Above, _ => Side::Below };
                if let Some(id) = self.window_for("To another screen") {
                    if !self.desk.to_screen(id, side) { self.notice = Some(format!("To another screen: no screen is {} this one", side.words())); }
                }
                Action::Redraw
            }
            (Code::Left | Code::Right | Code::Up | Code::Down, _) => {
                let side = match key.code() { Code::Left => 0, Code::Right => 1, Code::Up => 2, _ => 3 };
                if let Some(id) = self.window_for("Half the screen") { self.desk.half(id, side); }
                Action::Redraw
            }
            (Code::Enter, _) => { if let Some(id) = self.window_for("Maximize") { self.desk.maximize(id); } Action::Redraw }
            (_, Some('f')) => { if let Some(id) = self.window_for("Full screen") { self.desk.toggle_full(id); } Action::Redraw }
            (_, Some('l')) => { self.open_list(); Action::Redraw }
            (_, Some('s')) => { self.open_settings(); Action::Redraw }
            (Code::F(4), _) | (_, Some('w')) => self.window_for("Close").map_or(Action::Redraw, Action::Close),
            // Not Alt+F1: fm chooses the left panel's volume with it.
            (_, Some('h')) => { self.mode = Mode::Help; Action::Redraw }
            (_, Some('m')) => { self.start_move(); Action::Redraw }
            (_, Some('r')) => { self.open_run() }
            (_, Some('p')) => { self.menu_screen = 0; self.mode = Mode::Menu(Menu::new(0, 1)); Action::Redraw }
            (_, Some('q')) => Action::Detach,
            (_, Some('x')) => Action::CloseAll,
            (_, Some(n @ '1'..='4')) => { if let Some(id) = self.window_for("A quarter of the screen") { self.desk.quarter(id, n as usize - '0' as usize); } Action::Redraw }
            (_, Some('0')) => { self.fit(); Action::Redraw }
            _ => Action::Forward,
        }
    }

    // The window in front for `what`; with none, the status line says so (000-APP-0056: nothing is silent).
    fn window_for(&mut self, what: &str) -> Option<u32> {
        let focus = self.desk.focus();
        if focus.is_none() { self.notice = Some(format!("{}: there is no window. Alt+P or a right click on the desktop starts a program", what)); }
        focus
    }

    // Alt+Tab: the next window, or why there is none.
    fn next(&mut self, back: bool) {
        match self.desk.windows.len() {
            0 => self.notice = Some(String::from("Next window: there is no window. Alt+P or a right click on the desktop starts a program")),
            1 => self.notice = Some(format!("Next window: \"{}\" is the only one", self.desk.windows[0].title)),
            _ => self.desk.cycle(back),
        }
    }

    // Alt+0: the window in front back to its content's first size, or why it stays.
    fn fit(&mut self) {
        let Some(id) = self.window_for("Fit to content") else { return };
        if !self.desk.fit_content(id) {
            let title = self.desk.get(id).map_or(String::new(), |w| w.title.clone());
            self.notice = Some(format!("Fit to content: \"{}\" has its content's first size already", title));
        }
    }

    // Alt+M: moving the window in front.
    fn start_move(&mut self) {
        if self.window_for("Move").is_none() { return; }
        if let Some(w) = self.desk.focused() { self.mode = Mode::Move { id: w.id, before: w.rect, restore: w.restore, full: w.full }; }
    }

    /// The mouse went to cell (x, y) with `buttons` held (bit 0: left) and the wheel turned `wheel` steps. A press on
    /// a window's content brings it to the front and goes to its program, which then gets the mouse until every
    /// button is up; the wheel goes to the window under the mouse. Moves with no button held are not passed on.
    pub fn pointer(&mut self, x: usize, y: usize, buttons: u8, wheel: i32) -> Action { self.pointer_scroll(x, y, buttons, wheel, 0) }

    /// As `pointer`, with `across` horizontal wheel steps (211-APP-0090: a trackpad's swipe), which go where the wheel
    /// goes.
    pub fn pointer_scroll(&mut self, x: usize, y: usize, buttons: u8, wheel: i32, across: i32) -> Action {
        let action = self.pointer_event(x, y, buttons, wheel, across);
        self.sync_keyboard();
        // The window the drag holds is marked while it lasts (211-APP-0037).
        self.desk.held = match self.drag { Some(Drag::Move { id, .. }) | Some(Drag::Resize { id }) => Some(id), None => None };
        action
    }

    fn pointer_event(&mut self, x: usize, y: usize, buttons: u8, wheel: i32, across: i32) -> Action {
        let (x, y) = (x.min(self.desk.cols.saturating_sub(1)), y.min(self.desk.rows.saturating_sub(1)));
        let pressed = buttons & 1 != 0 && self.buttons & 1 == 0;
        let released = buttons & 1 == 0 && self.buttons & 1 != 0;
        let other_pressed = buttons & !1 & !self.buttons != 0;
        self.buttons = buttons;
        self.pointer = Some((x, y));
        if let Some(finger) = self.finger.take() { return self.finger_moved(finger, x, y, buttons, wheel, across); }
        if let Some(id) = self.grab {
            if buttons == 0 { self.grab = None; }
            return self.to_window(id, x, y, buttons, wheel, across).unwrap_or(Action::Redraw);
        }
        // The warning of a low battery (100005-APP-0369) over everything: a press on it puts it away, and what is under it
        // gets nothing of that; a button already held stays with what it was pressed on.
        if self.low_press { self.low_press = buttons != 0; return Action::Redraw; }
        if self.low_area().is_some_and(|r| r.contains(x, y)) && (pressed || other_pressed || (buttons == 0 && !released)) {
            if pressed || other_pressed { self.low.put_away(); self.low_press = true; }
            return Action::Redraw;
        }
        // The on-screen keyboard (100005-APP-0197) over everything: its keys take a press and the finger until it lifts;
        // its icon opens it, over the desk or beside Run.
        if let Some(panel) = self.keyboard_panel() {
            if self.keyboard.pressing() || (panel.contains(x, y) && self.drag.is_none() && self.tap.is_none()) { return self.keyboard_pointer(panel, x, y, buttons, pressed, released); }
        }
        // In the menu too, where the menu leaves it uncovered (100005-APP-0212).
        if pressed && matches!(self.mode, Mode::Normal | Mode::Run(_) | Mode::Menu(_)) && self.keyboard_icon().is_some_and(|r| r.contains(x, y)) && !self.menu_covers(x, y) { self.show_keyboard(false); return Action::Redraw; }
        // In touch mode a finger on the desk is held back until it is a swipe in from an edge, a hold or a press like any
        // other (100005-APP-0197 item 4); the launcher's icon and the shortcuts keep their own taps and holds.
        if pressed && buttons == 1 && self.touch && !self.giving && matches!(self.mode, Mode::Normal) && self.whole().is_none() && self.drag.is_none()
            && self.tap.is_none() && !self.icon().is_some_and(|r| r.contains(x, y)) && self.tile_at(x, y).is_none() {
            let first = self.first();
            let edges = if first.contains(x, y) { launcher::edges(x - first.x, y - first.y, (first.w, first.h), self.cell()) } else { Vec::new() };
            self.finger = Some(Finger { x, y, at: self.now, edges, held: false, taken: false });
            return Action::Redraw;
        }
        // The bars are the first screen's, a dialog the screen it is on (177-APP-0094): the cell within each, the
        // dialog's above the on-screen keyboard.
        let (first, view) = (self.first(), self.dialog_view());
        let ((bx, by), (lx, ly)) = (local(first, x, y), local(view, x, y));
        if pressed && by == 0 && !self.full_first() {
            // The battery's item: a click shows the minutes, or the charge again (211-APP-0070).
            if self.chip().is_some_and(|chip| bx + chip.chars().count() >= first.w) { self.battery_minutes = !self.battery_minutes; return Action::Redraw; }
            // The hub's mark (100003-APP-0153): a click opens MIND Hub's window, where what waits is answered (100003-APP-0163).
            let (battery, hub, update) = self.right_chips();
            if hub > 0 && bx + battery < first.w && bx + battery + hub >= first.w { return Action::HubWindow; }
            // The update's mark (351-APP-0201), left of it.
            if update > 0 && bx + battery + hub < first.w && bx + battery + hub + update >= first.w { return Action::UpdateWindow; }
            if let Some(&(at, _, item)) = self.top_bar().0.iter().find(|&&(at, width, _)| bx >= at && bx < at + width) { return self.bar(item, at); }
        }
        // The status line's notice offers a command: a click on it runs that.
        if pressed && by + 1 == first.h && matches!(self.mode, Mode::Normal) && !self.full_first() {
            if let Some((_, command)) = self.offer.take_if(|(text, _)| self.notice.as_deref() == Some(text.as_str())) { self.notice = None; return Action::Run(command); }
        }
        // `more ▼`'s menu: a click on an item does it, elsewhere closes the menu; the mouse over one chooses it.
        if let (Some(area), Mode::More { items, row, at }) = (self.more_area(), &mut self.mode) {
            let inner = area.inner();
            let over = (lx >= inner.x && lx < inner.right() && ly >= inner.y && ly < inner.bottom()).then(|| ly - inner.y);
            if let Some(index) = over { *row = index; }
            if pressed || other_pressed {
                let (item, at) = (over.map(|i| items[i]), *at);
                self.mode = Mode::Normal;
                if let Some(item) = item.filter(|_| pressed) { return self.bar(item, at); }
            }
            return Action::Redraw;
        }
        // The keys' help closes on a click too.
        if pressed && matches!(self.mode, Mode::Help) { self.mode = Mode::Normal; return Action::Redraw; }
        // Settings take the clicks while they are open (000-APP-0048): from the press to the release, a click or a swipe
        // along a row (100005-APP-0208).
        if let Mode::Settings(settings) = &mut self.mode {
            if pressed { settings.press(lx, ly); }
            if !released { return Action::Redraw; }
            return match settings.release(lx, ly, &self.background) {
                Outcome::Stay => Action::Redraw,
                Outcome::Close => { self.mode = Mode::Normal; Action::Redraw }
                Outcome::Changed(config) => { self.background = config.clone(); Action::Settings(config) }
                Outcome::SetClock { date, seconds } => Action::SetClock { date, seconds },
                    Outcome::SetZone { west, minutes } => Action::SetZone { west, minutes },
                Outcome::SetKeymap { layout, switch } => Action::SetKeymap { layout, switch },
                Outcome::SetHostname(name) => Action::SetHostname(name),
                Outcome::Level(line) => Action::Level(line),
                    Outcome::Screen(line) => Action::Screen(line),
                Outcome::Run(command) => { self.mode = Mode::Normal; Action::Run(command) }
            };
        }
        // A click on an entry of the window list brings that window to the front; elsewhere it closes the list.
        if let Mode::List { .. } = self.mode {
            if pressed || other_pressed {
                let (inner, list, row) = (self.list_area(), self.desk.listing(), self.list_row());
                if let Some((id, _)) = (ly >= inner.y && lx >= inner.x && lx < inner.right()).then(|| list.get((ly - inner.y) / row)).flatten() { self.desk.raise(*id); }
                self.mode = Mode::Normal;
            }
            return Action::Redraw;
        }
        if let Mode::Menu(open) = &mut self.mode {
            return match open.pointer(&self.programs, view.w, view.h, lx, ly, pressed || other_pressed) {
                menu::Outcome::Stay => Action::Redraw,
                menu::Outcome::Close => { self.mode = Mode::Normal; Action::Redraw }
                menu::Outcome::Run(command) => { self.mode = Mode::Normal; Action::Run(command) }
                menu::Outcome::Say(text) => { self.mode = Mode::Normal; self.notice = Some(text); Action::Redraw }
            };
        }
        // The touch launcher (100005-APP-0197): a press, the finger's moves, its lift and the wheel.
        let (area, cell, now, keys) = (self.launcher_area(), self.cell(), self.now, self.touch && !self.keyboard.open);
        if let Mode::Launcher(open) = &mut self.mode {
            let layout = open.layout_keys(area, cell, keys);
            let outcome = if pressed { open.press(&self.programs, &layout, lx, ly, now); launcher::Outcome::Stay }
                else if released { open.release(&self.programs, &layout, lx, ly, now) }
                else if buttons & 1 != 0 { open.drag(&self.programs, &layout, lx, ly); launcher::Outcome::Stay }
                else if wheel != 0 { open.wheel(&self.programs, &layout, wheel); launcher::Outcome::Stay }
                else { launcher::Outcome::Stay };
            return self.launched(outcome);
        }
        // The offer to remove a shortcut (100005-APP-0203): Remove takes it off, a press anywhere else keeps it.
        if let Mode::Unpin { index, .. } = self.mode {
            if !pressed { return Action::Redraw; }
            let (_, remove, _) = shortcuts::offer_rects(area, cell);
            return self.unpin(index, remove.contains(lx, ly));
        }
        // The question for a whole screen (100005-APP-0213): Allow grants it; Refuse or a press elsewhere does not.
        if let Mode::Grant { .. } = self.mode {
            if !pressed { return Action::Redraw; }
            let (_, allow, _) = grant_rects(view.w, view.h);
            return self.grant(allow.contains(lx, ly));
        }
        // The Run dialog (100005-APP-0209): its Run button starts the line, Cancel, its × or a press outside it close
        // it, as Esc does, so that a finger alone can leave it.
        if let Mode::Run(_) = self.mode {
            if !pressed { return Action::Redraw; }
            let (frame, run, cancel, close) = run_rects(view.w, self.dialog_view().h);
            if run.contains(lx, ly) { return self.run_line(); }
            if cancel.contains(lx, ly) || close.contains(lx, ly) || !frame.contains(lx, ly) { self.mode = Mode::Normal; }
            return Action::Redraw;
        }
        if (pressed || other_pressed || wheel != 0 || across != 0) && !matches!(self.mode, Mode::Normal) { return Action::Redraw; }
        // The launcher's icon (100005-APP-0197) and the desk's shortcuts (100005-APP-0203): a tap opens the launcher or
        // starts the program, a hold offers to remove the shortcut, a move away lets it go.
        if pressed && matches!(self.mode, Mode::Normal) {
            if self.icon().is_some_and(|r| r.contains(x, y)) { self.open_launcher(); return Action::Redraw; }
            if let Some(index) = self.tile_at(x, y) { self.tap = Some(Tap { index, x, y, at: now, moved: false, held: false }); return Action::Redraw; }
        }
        if let Some(mut t) = self.tap {
            if x.abs_diff(t.x) * cell.0 > launcher::SLOP_PX || y.abs_diff(t.y) * cell.1 > launcher::SLOP_PX { (t.moved, t.held) = (true, false); }
            if !t.moved && now.saturating_sub(t.at) >= launcher::HOLD_MS { t.held = true; }
            self.tap = Some(t);
            if buttons & 1 != 0 { return Action::Redraw; }
            self.tap = None;
            if t.held { self.mode = Mode::Unpin { index: t.index, selected: 1 }; return Action::Redraw; }
            if !t.moved && self.tile_at(x, y) == Some(t.index) { return self.start_shortcut(t.index); }
            return Action::Redraw;
        }
        if pressed || (other_pressed && self.drag.is_none()) {
            return match self.desk.hit(x, y) {
                Hit::Close(id) if pressed => Action::Close(id),
                Hit::Zoom(id) if pressed => { self.desk.raise(id); self.desk.zoom(id); Action::Redraw }
                Hit::Title(id) if pressed => {
                    self.desk.raise(id);
                    // A double click: the frame back to the content's first size (211-APP-0046).
                    let double = self.title_press.is_some_and(|(w, px, py, at)| (w, px, py) == (id, x, y) && self.now.saturating_sub(at) <= DOUBLE_MS);
                    self.title_press = if double { None } else { Some((id, x, y, self.now)) };
                    if double { self.fit(); return Action::Redraw; }
                    let w = self.desk.get(id).unwrap();
                    self.drag = Some(Drag::Move { id, dx: x - w.rect.x, dy: y - w.rect.y, from: Some((x, y)), unsnap: w.restore.is_some() });
                    Action::Redraw
                }
                Hit::Corner(id) if pressed => { self.desk.raise(id); self.desk.forget_restore(id); self.drag = Some(Drag::Resize { id }); Action::Redraw }
                Hit::Content(id) => { self.desk.raise(id); self.grab = Some(id); self.to_window(id, x, y, buttons, wheel, across).unwrap_or(Action::Redraw) }
                Hit::Border(id) | Hit::Title(id) | Hit::Corner(id) | Hit::Close(id) | Hit::Zoom(id) => { self.desk.raise(id); Action::Redraw }
                // A right click on the desktop: the programs (issue u003).
                Hit::Desktop if buttons & 2 != 0 => { self.open_menu_at(x, y); Action::Redraw }
                Hit::Desktop => Action::Redraw,
            };
        }
        match self.drag {
            Some(Drag::Move { id, mut dx, dy, from, unsnap }) => {
                // A click on the title, the mouse not moved: nothing changes.
                if from == Some((x, y)) { if released { self.drag = None; } return Action::Redraw; }
                // A maximized or snapped window dragged by its title leaves the edge with the frame it had before,
                // held at the same share of its width (issue u002).
                if let (true, Some(w)) = (unsnap, self.desk.get(id)) {
                    let (now, old) = (w.rect, w.restore.unwrap_or(w.rect));
                    dx = (dx * old.w / now.w.max(1)).min(old.w.saturating_sub(1));
                    self.desk.place(id, Rect::new(now.x, now.y, old.w, old.h));
                }
                self.drag = Some(Drag::Move { id, dx, dy, from: None, unsnap: false });
                if let Some(w) = self.desk.get(id) { let r = w.rect; self.desk.place(id, Rect::new(x.saturating_sub(dx), y.saturating_sub(dy), r.w, r.h)); }
                if released { self.desk.snap(id); self.drag = None; }
                Action::Redraw
            }
            Some(Drag::Resize { id }) => {
                if let Some(w) = self.desk.get(id) { let r = w.rect; self.desk.place(id, Rect::new(r.x, r.y, (x + 1).saturating_sub(r.x), (y + 1).saturating_sub(r.y))); }
                if released { self.drag = None; }
                Action::Redraw
            }
            None => match self.desk.hit(x, y) {
                Hit::Content(id) if wheel != 0 || across != 0 => self.to_window(id, x, y, buttons, wheel, across).unwrap_or(Action::Redraw),
                _ => Action::Redraw,
            },
        }
    }

    // The desktop menu opened at cell (x, y) of the desk, on the screen there (issue u003, 177-APP-0094).
    fn open_menu_at(&mut self, x: usize, y: usize) {
        self.menu_screen = self.desk.screens.screen_of(x, y);
        let (mx, my) = local(self.desk.screens.screens.get(self.menu_screen).copied().unwrap_or(self.first()), x, y);
        self.mode = Mode::Menu(Menu::new(mx, my));
    }

    // A finger held back (100005-APP-0197 item 4) moved, lifted or held: still undecided, a swipe in from an edge, the
    // second button where it was held, or its press given late from where it came down, then this event.
    fn finger_moved(&mut self, mut finger: Finger, x: usize, y: usize, buttons: u8, wheel: i32, across: i32) -> Action {
        let down = buttons & 1 != 0;
        self.hold(&mut finger);
        // A held finger slid past the slop lets the hold go: nothing is given, as a key slid off types nothing.
        let (cell, slop) = (self.cell(), launcher::SLOP_PX);
        if finger.held && (x.abs_diff(finger.x) * cell.0 > slop || y.abs_diff(finger.y) * cell.1 > slop) { (finger.held, finger.taken) = (false, true); }
        if finger.taken || finger.held {
            if down { self.finger = Some(finger); return Action::Redraw; }
            return if finger.taken { Action::Redraw } else { self.second_button(&finger) };
        }
        if down && buttons == 1 && wheel == 0 && across == 0 {
            match launcher::gesture(&finger.edges, (finger.x, finger.y), (x, y), self.cell()) {
                Gesture::Undecided => { self.finger = Some(finger); return Action::Redraw; }
                Gesture::Swipe(edge) => { finger.taken = true; self.finger = Some(finger); return self.swiped(edge); }
                Gesture::Press => {}
            }
        }
        // The press as it came, then this event; a window's press is owed to it before what this event does.
        self.buttons = 0;
        self.giving = true;
        let first = self.pointer_event(finger.x, finger.y, 1, 0, 0);
        let then = self.pointer_event(x, y, buttons, wheel, across);
        self.giving = false;
        match (first, then) {
            (first @ Action::Pointer { .. }, then) => { self.owed.push(first); then }
            (first, Action::Redraw) => first,
            (_, then) => then,
        }
    }

    // A finger kept within `SLOP_PX` for `HOLD_MS`: on a window's content the second button at its lift; on the desktop,
    // the menu at once, as a right click opens it. Elsewhere (a title, a frame, a bar) a hold is a press like any other.
    fn hold(&mut self, finger: &mut Finger) {
        if finger.held || finger.taken || self.now.saturating_sub(finger.at) < launcher::HOLD_MS { return; }
        let first = self.first();
        let bars = !self.full_first() && first.contains(finger.x, finger.y) && (finger.y == first.y || finger.y + 1 == first.bottom());
        if bars || !matches!(self.mode, Mode::Normal) { return; }
        match self.desk.hit(finger.x, finger.y) {
            Hit::Content(_) => finger.held = true,
            Hit::Desktop => { self.open_menu_at(finger.x, finger.y); finger.taken = true; }
            _ => {}
        }
    }

    // The second button's press and release, both owed, where a finger was held on a window's content (100005-APP-0197
    // item 4).
    fn second_button(&mut self, finger: &Finger) -> Action {
        let Hit::Content(id) = self.desk.hit(finger.x, finger.y) else { return Action::Redraw };
        self.desk.raise(id);
        for buttons in [2, 0] { if let Some(event) = self.to_window(id, finger.x, finger.y, buttons, 0, 0) { self.owed.push(event); } }
        Action::Redraw
    }

    // A swipe in from an edge of the first screen (100005-APP-0197 item 4): from the left the launcher, from the bottom
    // the list of windows, from the top what waits for the user (MIND Hub's window, as the hub's mark opens it).
    fn swiped(&mut self, edge: Edge) -> Action {
        match edge {
            Edge::Left => { self.open_launcher(); Action::Redraw }
            Edge::Bottom => { self.open_list(); Action::Redraw }
            Edge::Top => Action::HubWindow,
        }
    }

    /// Whether a finger is held back (100005-APP-0197 item 4): the caller keeps the pixel it came down on for what is owed.
    pub fn finger_down(&self) -> bool { self.finger.is_some() }

    /// A window comes: in touch mode it fills its screen's area between the bars (100005-APP-0197 item 3), Alt+Enter or
    /// `[⇕]` giving it its own frame back.
    pub fn adopt(&mut self, win: Win) {
        let id = win.id;
        self.desk.add(win);
        if self.touch && self.desk.get(id).is_some_and(|w| w.rect != self.desk.area_of(id)) { self.desk.maximize(id); }
    }

    /// A click on item `item` of the top bar, at column `at`: what its key does. It leaves a dialog or mode of wm first;
    /// the programs item or help clicked again closes them.
    pub fn bar(&mut self, item: Bar, at: usize) -> Action {
        let before = core::mem::replace(&mut self.mode, Mode::Normal);
        if let Mode::Grant { id, .. } = before { self.whole_news.push(WholeNews::Refused { id }); }
        match item {
            Bar::Programs => { if !matches!(before, Mode::Menu(_)) { self.menu_screen = 0; self.mode = Mode::Menu(Menu::new(at, 1)); } Action::Redraw }
            Bar::Next => { self.next(false); Action::Redraw }
            Bar::Run => { self.open_run() }
            Bar::Move => { self.start_move(); Action::Redraw }
            Bar::Close => self.window_for("Close").map_or(Action::Redraw, Action::Close),
            Bar::Help => { if !matches!(before, Mode::Help) { self.mode = Mode::Help; } Action::Redraw }
            Bar::Leave => Action::Detach,
            Bar::List => { if !matches!(before, Mode::List { .. }) { self.open_list(); } Action::Redraw }
            Bar::Full => { if let Some(id) = self.window_for("Full screen") { self.desk.toggle_full(id); } Action::Redraw }
            Bar::Settings => { if !matches!(before, Mode::Settings(_)) { self.open_settings(); } Action::Redraw }
            Bar::Fit => { self.fit(); Action::Redraw }
            Bar::More => { if !matches!(before, Mode::More { .. }) { self.mode = Mode::More { items: self.top_bar().1, row: 0, at }; } Action::Redraw }
        }
    }

    /// The title of the window in front as the top bar shows it, at most `TITLE_MAX` cells (000-APP-0061).
    pub fn title_chip(&self) -> Option<String> {
        let w = self.desk.focused()?;
        let title: String = w.title.chars().take(TITLE_MAX - 2).collect();
        Some(format!(" {}{} ", title, if w.title.chars().count() > TITLE_MAX - 2 { "…" } else { "" }).chars().take(TITLE_MAX).collect())
    }

    /// The battery's item now (`battery_chip`).
    pub fn chip(&self) -> Option<String> { battery_chip(self.battery.power(), self.battery_minutes) }

    /// The battery read anew (100005-APP-0369); whether something wm shows of it changed.
    pub fn battery_read(&mut self, battery: Battery) -> bool {
        let warned = self.low.read(&battery);
        core::mem::replace(&mut self.battery, battery) != battery || warned
    }

    /// Where the warning that the battery is nearly empty shows, over everything on the first screen: inside its safe
    /// area, under the top bar and the compositor's marks, which end 24 pixels down, and above the on-screen keyboard.
    pub fn low_area(&self) -> Option<Rect> {
        let (charge, step) = self.low.shown()?;
        let (first, rows) = (self.first(), low_lines(charge, step).len() + 3);
        let foot = self.keyboard_panel().map_or(first.bottom(), |p| p.y);
        let (w, h) = (LOW_WIDTH.min(first.w), rows.min(foot.saturating_sub(first.y)));
        Some(Rect::new(first.x + (first.w - w) / 2, (first.y + 2).min(foot.saturating_sub(h)), w, h))
    }

    // The warning's box, in the colours of a low battery's item, and the text cursor unless it is under the box.
    fn draw_low(&self, grid: &mut Grid, cursor: Option<(usize, usize)>) -> Option<(usize, usize)> {
        let (Some(area), Some((charge, step))) = (self.low_area(), self.low.shown()) else { return cursor };
        grid.fill(area, ' ', LOW);
        grid.frame(area, Line::Single, LOW);
        let inner = area.inner();
        for (row, line) in low_lines(charge, step).iter().enumerate() { grid.text_centered(inner, inner.y + row, line, LOW); }
        let (ok, key) = ("[ OK ]", if self.touch { "" } else { " Alt+B" });
        let x = inner.x + inner.w.saturating_sub(ok.len() + key.len()) / 2;
        grid.text(x, inner.bottom().saturating_sub(1), ok, Style::new(0x000000, 0xFFFFFF));
        grid.text(x + ok.len(), inner.bottom().saturating_sub(1), key, LOW);
        cursor.filter(|&(x, y)| !area.contains(x, y))
    }

    /// MIND Hub's mark now, left of the battery (100003-APP-0153).
    pub fn hub_chip(&self) -> Option<String> { crate::waiting::mark(&self.hub) }

    // The cells the battery's item, the hub's mark and the update's take at the bar's right end.
    fn right_chips(&self) -> (usize, usize, usize) {
        (self.chip().map_or(0, |c| c.chars().count()), self.hub_chip().map_or(0, |c| c.chars().count()), crate::found::mark(&self.update).map_or(0, str::len))
    }

    /// The top bar now: its items and those in `more ▼`'s menu, the title and the battery kept at its right
    /// (`bar_layout`).
    pub fn top_bar(&self) -> (Vec<(usize, usize, Bar)>, Vec<Bar>) {
        let (battery, hub, update) = self.right_chips();
        let right = self.title_chip().map_or(0, |t| t.chars().count()) + battery + hub + update;
        bar_layout(self.first().w, right)
    }

    /// `more ▼`'s menu on the screen: its frame, under the bar's item and inside the screen.
    pub fn more_area(&self) -> Option<Rect> {
        let Mode::More { items, at, .. } = &self.mode else { return None };
        let w = items.iter().map(|&i| bar_label(i).chars().count()).max().unwrap_or(0) + 4;
        Some(Rect::new((*at).min(self.first().w.saturating_sub(w)), 1, w, items.len() + 2))
    }

    // Alt+L: the list, with the window in front selected.
    fn open_list(&mut self) {
        let id = self.desk.focus();
        let at = id.and_then(|id| self.desk.listing().iter().position(|(w, _)| *w == id)).unwrap_or(0);
        self.mode = Mode::List { id, at };
    }

    /// The selected entry of the window list: the window chosen, or the one now at its place when it closed.
    pub fn list_selected(&self) -> Option<(usize, u32)> {
        let Mode::List { id, at } = self.mode else { return None };
        let list = self.desk.listing();
        let at = id.and_then(|id| list.iter().position(|(w, _)| *w == id)).unwrap_or(at.min(list.len().saturating_sub(1)));
        list.get(at).map(|(w, _)| (at, *w))
    }

    // Keys in the window list: arrows choose, Enter brings to the front, Alt+W closes, Esc or Alt+L leaves.
    fn list_key(&mut self, key: Key) -> Action {
        let count = self.desk.listing().len();
        let Some((at, id)) = self.list_selected() else {
            if matches!(key.code(), Code::Esc | Code::Enter) || key.letter() == Some('l') { self.mode = Mode::Normal; }
            return Action::Redraw;
        };
        let select = |wm: &mut Wm, at: usize| { let id = wm.desk.listing().get(at).map(|(w, _)| *w); wm.mode = Mode::List { id, at }; };
        match (key.code(), key.letter()) {
            (Code::Up, _) => select(self, at.saturating_sub(1)),
            (Code::Down, _) => select(self, (at + 1).min(count - 1)),
            (Code::Home, _) => select(self, 0),
            (Code::End, _) => select(self, count - 1),
            (Code::Enter, _) => { self.desk.raise(id); self.mode = Mode::Normal; }
            (Code::Esc, _) => self.mode = Mode::Normal,
            (Code::F(4), _) | (_, Some('w')) if key.alt() => { self.mode = Mode::List { id: None, at }; return Action::Close(id); }
            (_, Some('l')) if key.alt() => self.mode = Mode::Normal,
            _ => {}
        }
        Action::Redraw
    }

    // The window list's lines, and the dialog's width.
    fn list_lines(&self) -> (Vec<String>, usize) {
        let lines: Vec<String> = self.desk.listing().iter().map(|(id, state)| {
            let w = self.desk.get(*id).unwrap();
            let title: String = w.title.chars().take(32).collect();
            format!(" {:<32} PID {:<6} {} ", title, w.owner, state)
        }).collect();
        let width = lines.iter().map(|l| l.chars().count()).max().unwrap_or(0).max(48).min(self.view().w.saturating_sub(2));
        (lines, width)
    }

    /// Where the window list's entries are, within its screen (`view`): the first row, x, width and height (`list_row`
    /// rows an entry).
    pub fn list_area(&self) -> Rect {
        let (lines, width) = self.list_lines();
        let (view, row) = (self.view(), self.list_row());
        let area = Rect::new(0, 0, view.w, view.h).centered(width + 2, lines.len().max(1) * row + 4);
        Rect::new(area.x + 1, area.y + 1, width, lines.len() * row)
    }

    /// The rows an entry of the window list takes: in touch mode a target high, a strip a finger reaches, where every
    /// entry fits so (100005-APP-0197 item 3); one row else.
    pub fn list_row(&self) -> usize {
        let (row, count) = (launcher::target(self.cell()).1.max(1), self.desk.listing().len().max(1));
        if self.touch && count * row + 4 <= self.view().h { row } else { 1 }
    }

    // The event for window `id` at screen cell (x, y), as a cell of its content (the nearest one when outside it).
    fn to_window(&self, id: u32, x: usize, y: usize, buttons: u8, wheel: i32, across: i32) -> Option<Action> {
        self.desk.get(id)?;
        let inner = self.desk.content(id);
        if inner.w == 0 || inner.h == 0 { return None; }
        let (x, y) = (x.clamp(inner.x, inner.right() - 1) - inner.x, y.clamp(inner.y, inner.bottom() - 1) - inner.y);
        Some(Action::Pointer { id, x, y, buttons, wheel, across })
    }

    // Alt+R, Enter on the desk or the bar's item: the Run window, empty, its history from the newest again.
    fn open_run(&mut self) -> Action { self.runs.reset(); self.mode = Mode::Run(InputLine::new()); self.show_keyboard(true); Action::Redraw }

    // The Run dialog's line started in a window, kept first among the earlier ones (000-APP-0154); nothing typed: closed.
    fn run_line(&mut self) -> Action {
        let Mode::Run(line) = &self.mode else { return Action::Redraw };
        let command = String::from(line.as_str().trim());
        self.mode = Mode::Normal;
        if command.is_empty() { return Action::Redraw; }
        if self.runs.get(0) != Some(command.as_str()) { self.runs.push(&command); self.runs_changed = true; }
        self.runs.reset();
        Action::Run(command)
    }

    fn mode_name(&self) -> &'static str { match self.mode { Mode::Normal => "NORMAL", Mode::Move { .. } => "MOVE", Mode::Run(_) => "RUN", Mode::Help => "HELP", Mode::Menu(_) => "MENU", Mode::List { .. } => "LIST", Mode::Settings(_) => "SETTINGS", Mode::More { .. } => "MORE", Mode::Launcher(_) => "LAUNCHER", Mode::Unpin { .. } => "UNPIN", Mode::Grant { .. } => "GRANT" } }

    /// Settings (000-APP-0048), at the page of the background.
    pub fn open_settings(&mut self) {
        let first = self.first();
        let mut settings = Settings::new(&self.background, (first.w, first.h));
        (settings.shell, settings.lister) = (self.shell, self.lister);
        (settings.pixels, settings.scale, settings.fish, settings.tilt) = (self.pixels, self.scale, self.fish.clone(), self.tilt);
        settings.set_desk(self.screens.clone());
        settings.modes = self.modes.clone();
        settings.native = self.native;
        self.mode = Mode::Settings(settings);
    }

    /// Draws everything; returns which window's pixels each cell shows (as `Desk::draw`, without the cells a dialog
    /// covers) and the text cursor (of the run line, or the focused text window's from `cursor`).
    pub fn draw(&mut self, grid: &mut Grid, theme: &Theme, cell: &mut dyn FnMut(u32, usize, usize) -> Option<(char, u32, u32)>, cursor: Option<(usize, usize)>) -> (Vec<u16>, Option<(usize, usize)>) {
        // Keyboard placement has the same frame feedback as a pointer drag, without changing drag state.
        let held = self.desk.held;
        if let Mode::Move { id, .. } = self.mode { self.desk.held = Some(id); }
        let mut owner = self.desk.draw(grid, theme, cell);
        self.desk.held = held;
        let cols = grid.cols;
        let view = self.dialog_view();
        // The dialog's cursor, within its screen, on the desk; the on-screen keyboard over all (100005-APP-0197).
        let dialogs = |wm: &mut Self, grid: &mut Grid, shown: &mut Option<(usize, usize)>| {
            if let Some(at) = within(grid, view, |g| wm.dialogs(g, theme)) { *shown = at.map(|(x, y)| (view.x + x, view.y + y)); }
            if let Some(panel) = wm.keyboard_panel() {
                wm.keyboard.draw(grid, panel);
                // With no status line under it, its row is the keyboard's too.
                if wm.full_first() { grid.fill(Rect::new(panel.x, panel.bottom(), panel.w, 1), ' ', Style::new(0xE8EEF4, 0x101820)); }
            }
        };
        if let Some(id) = self.desk.full_screen() {
            let inner = self.desk.content(id);
            let mut shown = match self.desk.focused() { Some(w) if w.content == Content::Text => cursor.filter(|&(x, y)| x < inner.w && y < inner.h).map(|(x, y)| (inner.x + x, inner.y + y)), _ => None };
            if matches!(self.mode, Mode::Move { id: target, .. } if target == id) {
                shown = shown.filter(|&(x, y)| inner.inner().contains(x, y));
            }
            // On another screen than the first, it leaves the first its bars (177-APP-0094).
            if self.full_first() {
                dialogs(self, grid, &mut shown);
                shown = self.draw_low(grid, shown);
                for (index, tag) in owner.iter_mut().enumerate() { if *tag != 0 && grid.get(index % cols, index / cols) != PIXELS { *tag = 0; } }
                return (owner, shown);
            }
            self.bars(grid);
            self.draw_touch(grid);
            dialogs(self, grid, &mut shown);
            shown = self.draw_low(grid, shown);
            for (index, tag) in owner.iter_mut().enumerate() { if *tag != 0 && grid.get(index % cols, index / cols) != PIXELS { *tag = 0; } }
            return (owner, shown);
        }
        if !self.whole_first() { self.bars(grid); self.draw_touch(grid); }
        let mut shown = match self.desk.focused() { Some(w) if w.content == Content::Text => cursor.map(|(x, y)| (w.rect.x + 1 + x, w.rect.y + 1 + y)).filter(|&(x, y)| x + 1 < w.rect.right() && y + 1 < w.rect.bottom()), _ => None };
        dialogs(self, grid, &mut shown);
        shown = self.draw_low(grid, shown);
        // A dialog over a pixel window: its cells are no longer the window's.
        for (index, tag) in owner.iter_mut().enumerate() {
            if *tag != 0 && grid.get(index % cols, index / cols) != PIXELS { *tag = 0; }
        }
        (owner, shown)
    }

    // The shortcuts where the desk shows (100005-APP-0203), and the launcher's icon over the windows (100005-APP-0197).
    fn draw_touch(&self, grid: &mut Grid) {
        let lit = self.tap.filter(|t| !t.moved).map(|t| (t.index, t.held));
        for (index, r) in self.tiles().into_iter().enumerate() {
            let mut cells = alloc::vec![Cell::BLANK; r.w * r.h];
            let mut tile = Grid::new(&mut cells, r.w, r.h);
            shortcuts::draw(&mut tile, &self.programs, &self.background.shortcuts[index..=index], &[Rect::new(0, 0, r.w, r.h)], lit.filter(|l| l.0 == index).map(|l| (0, l.1)));
            for (i, c) in cells.iter().enumerate() {
                let (x, y) = (r.x + i % r.w, r.y + i / r.w);
                if self.desk.hit(x, y) == Hit::Desktop { grid.put(x, y, c.ch, c.style); }
            }
        }
        if let Some(r) = self.icon() { launcher::draw_icon(grid, r); }
        if let Some(r) = self.keyboard_icon() { keyboard::draw_icon(grid, r); }
    }

    // The top bar and the status line, on the first screen (177-APP-0094).
    fn bars(&self, grid: &mut Grid) {
        let first = self.first();
        let pointer = self.pointer.map(|(x, y)| local(first, x, y));
        within(grid, first, |grid| self.bars_in(grid, pointer));
    }

    // The bars in a grid of the first screen, the pointer's cell within it.
    fn bars_in(&self, grid: &mut Grid, pointer: Option<(usize, usize)>) {
        let cols = grid.cols;
        let bar = Style::new(0x101820, 0x80A0C0);
        grid.fill(Rect::new(0, 0, cols, 1), ' ', bar);
        // The items can be clicked (issue u008); the one under the mouse is lit.
        let lit = Style::new(0xFFFFFF, 0x305070);
        let title = self.title_chip();
        for (index, &(at, width, item)) in self.top_bar().0.iter().enumerate() {
            let hovered = pointer.is_some_and(|(x, y)| y == 0 && x >= at && x < at + width);
            if index == 0 {
                grid.fill(Rect::new(at, 0, width, 1), ' ', if hovered { lit } else { bar });
                grid.text(1, 0, "wm", if hovered { lit } else { Style::new(0x000000, 0x80A0C0) });
            } else {
                grid.put(at - 1, 0, '│', bar);
                grid.text_max(at, 0, &format!(" {} ", bar_label(item)), width, if hovered || (item == Bar::More && matches!(self.mode, Mode::More { .. })) { lit } else { bar });
            }
        }
        // The battery at the right end, marked when low; the title left of it.
        let chip = self.chip();
        let chip_w = chip.as_ref().map_or(0, |c| c.chars().count());
        if let Some(chip) = &chip {
            let low = self.battery.power().is_some_and(|p| p.low());
            let hovered = pointer.is_some_and(|(x, y)| y == 0 && x + chip_w >= cols);
            grid.text_right(cols, 0, chip, if low { Style::new(0xFFFFFF, 0xB02020) } else if hovered { lit } else { Style::new(0xFFFFFF, 0x203848) });
        }
        // MIND Hub's mark left of the battery (100003-APP-0153).
        let hub = self.hub_chip();
        let hub_w = hub.as_ref().map_or(0, |c| c.chars().count());
        if let Some(hub) = &hub {
            let hovered = pointer.is_some_and(|(x, y)| y == 0 && x + chip_w < cols && x + chip_w + hub_w >= cols);
            grid.text_right(cols.saturating_sub(chip_w), 0, hub, if hovered { lit } else { Style::new(0x000000, 0xE0C040) });
        }
        // The update's mark left of that (351-APP-0201).
        let update_w = self.right_chips().2;
        if let Some(mark) = crate::found::mark(&self.update) {
            let hovered = pointer.is_some_and(|(x, y)| y == 0 && x + chip_w + hub_w < cols && x + chip_w + hub_w + update_w >= cols);
            grid.text_right(cols.saturating_sub(chip_w + hub_w), 0, mark, if hovered { lit } else { Style::new(0x000000, 0x80D080) });
        }
        if let Some(title) = title { grid.text_right(cols.saturating_sub(chip_w + hub_w + update_w), 0, &title, Style::new(0xFFFFFF, 0x305070)); }
        let status_y = grid.rows.saturating_sub(1);
        let status = match (&self.mode, &self.notice) {
            (Mode::Move { .. }, _) => String::from("MOVE: arrows move (Ctrl: 8 cells), Shift+arrows resize; Enter: done (snaps at the edges); Esc: back"),
            (Mode::Menu(_), _) => String::from("PROGRAMS: a click or Enter starts one in a window; arrows move; Esc or a click elsewhere: close"),
            (Mode::List { .. }, _) => String::from("WINDOWS: arrows and Enter or a click bring one to the front; Alt+W closes it; Esc: back"),
            (Mode::Settings(_), _) => String::from("SETTINGS: changes show at once and are kept in data/wm.conf; Esc or Alt+S: close"),
            (Mode::More { .. }, _) => String::from("MORE: what the top bar has no room for; a click or Enter does it, as its key does; Esc: close"),
            (Mode::Launcher(_), Some(notice)) => notice.clone(),
            (Mode::Launcher(_), _) => String::from("PROGRAMS: a tap opens a group or starts a program; hold one to pin it to the desk; drag to scroll; ×: close"),
            (Mode::Unpin { .. }, _) => String::from("SHORTCUT: Remove takes it off the desk; Keep, Esc or a tap elsewhere leaves it"),
            (Mode::Run(_), _) => String::from("RUN: Enter or Run starts the program in a window; Esc, Cancel, × or a tap elsewhere: close"),
            (_, Some(notice)) => notice.clone(),
            _ if self.desk.windows.is_empty() => String::from("No windows. Enter or Alt+R: run a program in a window; F1 or Alt+H: keys; Alt+Q: leave"),
            _ => format!("{} windows; keys go to \"{}\"", self.desk.windows.len(), self.desk.focused().map_or("", |w| w.title.as_str())),
        };
        grid.text_padded(0, status_y, &status, cols, Style::new(0xE0E0E0, 0x000000));
    }

    // The keys' help, the run line, the programs or the window list over the windows, in a grid of their screen
    // (`view`); the text cursor within it when a dialog sets it (None hides it).
    fn dialogs(&mut self, grid: &mut Grid, theme: &Theme) -> Option<Option<(usize, usize)>> {
        if let Mode::List { .. } = self.mode {
            let (selected, (lines, width), area, rows) = (self.list_selected(), self.list_lines(), self.list_area(), self.list_row());
            let inner = crate::tui::widgets::dialog(grid, "Windows", width + 2, lines.len().max(1) * rows + 4, theme);
            if lines.is_empty() { grid.text(inner.x + 1, inner.y, "No windows", theme.dialog); }
            for (index, line) in lines.iter().enumerate() {
                let style = if selected.is_some_and(|(at, _)| at == index) { theme.selected } else { theme.dialog };
                // An entry `rows` high, its line in the middle (100005-APP-0197 item 3).
                for r in 0..rows { grid.text_padded(area.x, area.y + index * rows + r, if r == rows / 2 { line } else { "" }, area.w, style); }
            }
            let hint = if self.touch { "A tap: to the front · elsewhere: back" } else { "Enter: to the front · Alt+W: close · Esc: back" };
            grid.text(inner.x + 1, inner.bottom() - 1, hint, theme.dialog);
            return Some(None);
        }
        let (launcher_layout, launcher_area) = (if let Mode::Launcher(open) = &self.mode { Some(self.launcher_layout(open)) } else { None }, self.launcher_area());
        match &mut self.mode {
            Mode::Help => { message(grid, "wm — keys", &HELP[..HELP.len() - 1], &["OK"], 0, theme); Some(None) }
            Mode::Run(line) => {
                // The prompt, the line typed, and its buttons and × for the mouse and a finger (100005-APP-0209).
                let (frame, run, cancel, close) = run_rects(grid.cols, grid.rows);
                let inner = crate::tui::widgets::dialog(grid, "Run in a window", frame.w, frame.h, theme);
                grid.text(inner.x + 1, inner.y, if self.runs.is_empty() { "Program and arguments:" } else { "Program and arguments (↑ ↓: earlier ones):" }, theme.dialog);
                let column = line.draw(grid, inner.x + 1, inner.y + 1, inner.w.saturating_sub(2), theme.input);
                grid.text(run.x, run.y, "[ Run ]", theme.selected);
                grid.text(cancel.x, cancel.y, "[ Cancel ]", theme.dialog);
                grid.text(close.x, close.y, " × ", theme.dialog_frame);
                Some(Some((column, inner.y + 1)))
            }
            Mode::Menu(open) => { open.draw(&self.programs, grid, theme); Some(None) }
            Mode::Launcher(open) => {
                if let Some(layout) = launcher_layout { open.draw(&self.programs, &layout, grid); }
                Some(None)
            }
            Mode::Unpin { index, selected } => {
                let label = self.background.shortcuts.get(*index).map_or("", |s| s.label.as_str());
                shortcuts::draw_offer(grid, launcher_area, crate::scale::cell(self.scale), label, *selected);
                Some(None)
            }
            Mode::Grant { id, screen, selected } => {
                let (frame, allow, refuse) = grant_rects(grid.cols, grid.rows);
                let inner = crate::tui::widgets::dialog(grid, "Whole screen", frame.w, frame.h, theme);
                let title: String = self.desk.get(*id).map_or(String::from("?"), |w| w.title.chars().take(16).collect());
                let (name, size) = match self.screens.get(*screen) {
                    Some(s) => (s.name.clone(), (s.width, s.height)),
                    None => (format!("{}", *screen + 1), self.pixels),
                };
                let lines = [format!("\"{}\" asks for all", title), format!("of screen {}, {} × {} px:", name, size.0, size.1),
                             String::from("no frame, bars or keys there."), String::from("Any Alt key or its end"), String::from("gives the desk back.")];
                for (row, line) in lines.iter().enumerate() { grid.text_centered(inner, inner.y + row, line, theme.dialog); }
                grid.text(allow.x, allow.y, "[ Allow ]", if *selected == 0 { theme.selected } else { theme.dialog });
                grid.text(refuse.x, refuse.y, "[ Refuse ]", if *selected == 1 { theme.selected } else { theme.dialog });
                Some(None)
            }
            Mode::Settings(settings) => Some(settings.draw(grid, theme, &self.background)),
            Mode::More { .. } => {
                let (Some(area), Mode::More { items, row, .. }) = (self.more_area(), &self.mode) else { return None };
                grid.fill(area, ' ', theme.dialog);
                grid.frame(area, Line::Single, theme.dialog);
                let inner = area.inner();
                for (index, &item) in items.iter().enumerate() {
                    grid.text_padded(inner.x, inner.y + index, &format!(" {}", bar_label(item)), inner.w, if index == *row { theme.selected } else { theme.dialog });
                }
                Some(None)
            }
            _ => None,
        }
    }

    /// Whether the pointer's move from cell `was` to where it is now changed nothing drawn but the pointer
    /// (215-PRT-0018): in no menu, dialog, drag or placement, and over no item of the top bar, which lights under it.
    pub fn moved_alone(&self, was: Option<(usize, usize)>) -> bool {
        matches!(self.mode, Mode::Normal) && self.drag.is_none() && self.desk.held.is_none() && self.tap.is_none()
            && was.is_some_and(|(x, y)| local(self.first(), x, y).1 != 0) && self.pointer.is_some_and(|(x, y)| local(self.first(), x, y).1 != 0)
    }

    /// The state line after each event.
    pub fn status(&self) -> String {
        let pointer = self.pointer.map_or(String::new(), |(x, y)| format!(" POINTER={},{}", x, y));
        let menu = match &self.mode {
            Mode::Menu(open) => format!(" MENU={}", open.path(&self.programs)),
            Mode::List { .. } => format!(" LIST={}", self.list_selected().map_or(String::from("-"), |(_, id)| format!("{}", id))),
            Mode::More { items, row, .. } => format!(" MORE={}", items.get(*row).map_or("-", |&i| bar_label(i))),
            Mode::Launcher(open) => format!(" LAUNCHER={}", open.status(&self.programs)),
            Mode::Unpin { index, .. } => format!(" UNPIN={}", self.background.shortcuts.get(*index).map_or("-", |s| s.label.as_str())),
            Mode::Grant { id, screen, .. } => format!(" GRANT={}@{}", id, screen),
            Mode::Settings(s) if s.browser.is_some() => { let b = s.browser.as_ref().unwrap(); format!(" SETTINGS=Background:Image file BROWSE={}:{}", b.dir, b.entries.get(b.selected).map_or("-", |e| e.0.as_str())) }
            Mode::Settings(s) => format!(" SETTINGS={}{}", crate::settings::PAGES[s.page], if s.on_pages { String::new() } else if s.page == crate::settings::DATE { format!(":{}", crate::settings::CLOCK_ROWS[s.clock_row]) } else if s.page == crate::settings::SCREEN { format!(":{}", s.screen_row_name()) } else if s.page == crate::settings::NETWORK { format!(":{}", crate::settings::NETWORK_ROWS.get(s.net_row).map_or("Name", |r| r.0)) } else if s.page == crate::settings::KEYBOARD { format!(":{}", crate::settings::KEYBOARD_ROWS[s.key_row]) } else if s.page == crate::settings::SOUND { format!(":{}", crate::settings::SOUND_ROWS[s.sound_row]) } else { format!(":{}", crate::settings::row_name(&self.background, s.row)) }),
            _ => String::new(),
        };
        let mut battery = self.chip().map_or(String::new(), |c| format!(" BATTERY={}", c.trim()));
        if let Some((charge, step)) = self.low.shown() { battery.push_str(&format!(" LOW={}/{}", charge, step)); }
        let mut hub = if self.hub.is_empty() { String::new() } else { format!(" HUB={}", self.hub.len()) };
        if self.update.any() { hub.push_str(&format!(" UPDATE={}/{}", self.update.offered, self.update.staged)); }
        // Touch mode and the shortcuts, when there are (100005-APP-0197, 100005-APP-0203).
        let touch = if self.touch { " TOUCH=ON" } else { "" };
        let pinned = if self.background.shortcuts.is_empty() { String::new() } else { format!(" SHORTCUTS={}", self.background.shortcuts.iter().map(|s| s.label.as_str()).collect::<Vec<_>>().join(",")) };
        // The on-screen keyboard's keys shown, while it shows (100005-APP-0197); never what was typed.
        let keys = if self.keyboard_panel().is_some() { format!(" KEYBOARD={}", self.keyboard.name()) } else { String::new() };
        // A finger wm holds back (100005-APP-0197 item 4): down, held still, or a gesture of wm's.
        let finger = match &self.finger { Some(f) if f.taken => " FINGER=WM", Some(f) if f.held => " FINGER=HELD", Some(_) => " FINGER=DOWN", None => "" };
        format!("MODE={} {}{}{}{}{}{}{}{}{}", self.mode_name(), self.desk.status(), pointer, menu, battery, hub, touch, pinned, keys, finger)
    }
}
