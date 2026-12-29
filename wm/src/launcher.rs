//! The touch launcher of `wm` (100005-APP-0197 item 7, 100005-MOB-0071): one large icon opens wm's catalogue
//! (`menu::catalogue`, `with_shell`) as a tree on targets about 7 mm high whatever the text's scale. A tap on a group
//! enters it, a tap on a program starts it once, holding a program pins it to the desk (100005-APP-0203), a drag
//! scrolls. No system calls: tests/wm_host.rs.
use crate::keys::{Code, Key};
use crate::menu::Item;
use crate::tui::{Grid, Rect, Style};
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

/// A target's least size in pixels: about 7 mm on the POCO C40's 268 ppi panel (the maintainer's report on release 21).
pub const TARGET_PX: usize = 72;
/// How long a press kept still on a program pins it instead of starting it.
pub const HOLD_MS: usize = 500;
/// How far, in pixels, a finger may wander before its press is a drag.
pub const SLOP_PX: usize = 16;

/// How near an edge of the screen, in pixels, a finger must come down for a swipe in from it (100005-APP-0197 item 4).
pub const EDGE_PX: usize = 24;
/// How far in from its edge, in pixels, a finger must move for a swipe.
pub const SWIPE_PX: usize = 64;

/// The edges a swipe comes in from (100005-APP-0197 item 4): the left one opens the launcher, the bottom one the list
/// of windows, the top one what waits for the user.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Edge { Left, Bottom, Top }

/// The edges near cell (x, y) of a screen of `size` cells, cells of `cell` pixels: the cell's middle within `EDGE_PX`.
pub fn edges(x: usize, y: usize, size: (usize, usize), cell: (usize, usize)) -> Vec<Edge> {
    let (mx, my) = (x * cell.0 + cell.0 / 2, y * cell.1 + cell.1 / 2);
    let bottom = (size.1 * cell.1).saturating_sub(my);
    [(Edge::Left, mx < EDGE_PX), (Edge::Bottom, bottom < EDGE_PX), (Edge::Top, my < EDGE_PX)].into_iter().filter(|e| e.1).map(|e| e.0).collect()
}

/// What a finger down at cell `from` and now at cell `to` is, near `edges` (100005-APP-0197 item 4): a swipe once it has
/// come `SWIPE_PX` in from one of them, mostly straight; a press like any other once it has gone `SLOP_PX` any other
/// way; still undecided before.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Gesture { Undecided, Swipe(Edge), Press }

pub fn gesture(edges: &[Edge], from: (usize, usize), to: (usize, usize), cell: (usize, usize)) -> Gesture {
    let (dx, dy) = ((to.0 as isize - from.0 as isize) * cell.0 as isize, (to.1 as isize - from.1 as isize) * cell.1 as isize);
    for &edge in edges {
        let (inward, across) = match edge { Edge::Left => (dx, dy), Edge::Bottom => (-dy, dx), Edge::Top => (dy, dx) };
        if inward > 0 && inward >= 2 * across.abs() {
            if inward as usize >= SWIPE_PX { return Gesture::Swipe(edge); }
            return Gesture::Undecided;
        }
    }
    if dx.unsigned_abs() > SLOP_PX || dy.unsigned_abs() > SLOP_PX { Gesture::Press } else { Gesture::Undecided }
}

/// Touch mode (100005-APP-0197): `auto` is on when the screen's own panel stands upright, as a phone's does. The input
/// cannot tell: QEMU's tablet and a touchpad give absolute places as a touch panel does, and the ABI names no finger.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Touch { Auto, On, Off }
pub const TOUCHES: [(&str, Touch); 3] = [("auto", Touch::Auto), ("on", Touch::On), ("off", Touch::Off)];

/// Whether touch mode is on for `touch` on a native panel of `native` pixels (BootInfo's, unturned).
pub fn touch_on(touch: Touch, native: (usize, usize)) -> bool { match touch { Touch::On => true, Touch::Off => false, Touch::Auto => native.1 > native.0 } }

/// The cells a target takes across and down with cells of `cell` pixels: `TARGET_PX` whatever the scale.
pub fn target(cell: (usize, usize)) -> (usize, usize) { (TARGET_PX.div_ceil(cell.0.max(1)), TARGET_PX.div_ceil(cell.1.max(1))) }

/// The launcher's icon in `area` (the first screen between its bars): one target at its bottom-left corner.
pub fn icon(area: Rect, cell: (usize, usize)) -> Rect {
    let (w, h) = target(cell);
    let (w, h) = (w.max(3).min(area.w), h.min(area.h));
    Rect::new(area.x, area.bottom() - h, w, h)
}

/// Draws the icon: `≡` in the middle of a lit square.
pub fn draw_icon(grid: &mut Grid, r: Rect) {
    let style = Style::new(0xFFFFFF, 0x2F6FA0);
    grid.fill(r, ' ', style);
    grid.put(r.x + r.w / 2, r.y + r.h / 2, '≡', style);
}

/// What the launcher did with an event.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Outcome { Stay, Close, Run(String), Background(crate::background::Preset), Say(String), Pin(Item), Keys }

/// What a cell is in the launcher.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Target { Back, Close, Keys, Item(usize), List, Head, Outside }

/// The launcher's parts in its area: the head (back, title, the on-screen keyboard's button while it is hidden, close)
/// a target high, then the list, a target an entry.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Layout { pub area: Rect, pub cell: (usize, usize), pub row: usize, pub back: Option<Rect>, pub title: Rect, pub keys: Option<Rect>, pub close: Rect, pub list: Rect }

/// A finger down: where and when, what it pressed and the scroll then; whether it moved (a drag) or was held.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Press { x: usize, y: usize, at: usize, on: Target, scroll: usize, moved: bool, held: bool }

/// An open launcher: the groups entered (each with the scroll it left behind), the scroll of the level shown in cells,
/// the entry the keys chose, and the finger down.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Launcher { pub path: Vec<(usize, usize)>, pub scroll: usize, pub chosen: Option<usize>, press: Option<Press> }

impl Launcher {
    pub fn new() -> Self { Self::default() }

    /// The entries of the level shown.
    pub fn items<'a>(&self, root: &'a [Item]) -> &'a [Item] {
        let mut items = root;
        for &(index, _) in &self.path { items = items.get(index).map_or(&[][..], |item| &item.children[..]); }
        items
    }

    /// The groups entered, `Programs › Files`.
    pub fn title(&self, root: &[Item]) -> String {
        let mut items = root;
        let mut title = String::from("Programs");
        for &(index, _) in &self.path {
            let Some(item) = items.get(index) else { break };
            title = format!("{} › {}", title, item.label);
            items = &item.children;
        }
        title
    }

    /// The parts in `area` with cells of `cell` pixels; the back button only inside a group.
    pub fn layout(&self, area: Rect, cell: (usize, usize)) -> Layout { self.layout_keys(area, cell, false) }

    /// As `layout`, with the button that shows the on-screen keyboard left of close where `keys` (100005-APP-0212).
    pub fn layout_keys(&self, area: Rect, cell: (usize, usize), keys: bool) -> Layout {
        let (tw, th) = target(cell);
        let row = th.min(area.h / 3).max(1);
        let back_w = tw.max(8).min(area.w / 3);
        let close_w = tw.max(3).min(area.w / 4);
        let back = (!self.path.is_empty()).then(|| Rect::new(area.x, area.y, back_w, row));
        let left = back.map_or(area.x, |b| b.right() + 1);
        let close = Rect::new(area.right() - close_w, area.y, close_w, row);
        let keys = (keys && close.x >= left + 2 * close_w + 2).then(|| Rect::new(close.x - 1 - close_w, area.y, close_w, row));
        let end = keys.map_or(close.x, |k| k.x);
        let title = Rect::new(left, area.y, end.saturating_sub(left + 1), row);
        let list = Rect::new(area.x, area.y + row, area.w, area.h - row);
        Layout { area, cell, row, back, title, keys, close, list }
    }

    /// The most the level shown scrolls, in cells.
    pub fn most(&self, root: &[Item], layout: &Layout) -> usize { (self.items(root).len() * layout.row).saturating_sub(layout.list.h) }

    /// Entry `index`'s rows on the screen, cut to the list; none when scrolled away.
    pub fn entry(&self, layout: &Layout, index: usize) -> Option<Rect> {
        let top = (index * layout.row) as isize - self.scroll as isize;
        let (from, to) = (top.max(0) as usize, ((top + layout.row as isize).max(0) as usize).min(layout.list.h));
        (from < to).then(|| Rect::new(layout.list.x, layout.list.y + from, layout.list.w, to - from))
    }

    /// What is at cell (x, y).
    pub fn hit(&self, root: &[Item], layout: &Layout, x: usize, y: usize) -> Target {
        if !layout.area.contains(x, y) { return Target::Outside; }
        if layout.back.is_some_and(|b| b.contains(x, y)) { return Target::Back; }
        if layout.close.contains(x, y) { return Target::Close; }
        if layout.keys.is_some_and(|k| k.contains(x, y)) { return Target::Keys; }
        if !layout.list.contains(x, y) { return Target::Head; }
        let index = (y - layout.list.y + self.scroll) / layout.row;
        if index < self.items(root).len() { Target::Item(index) } else { Target::List }
    }

    /// A finger down at (x, y) at `now` ms.
    pub fn press(&mut self, root: &[Item], layout: &Layout, x: usize, y: usize, now: usize) {
        let on = self.hit(root, layout, x, y);
        self.press = Some(Press { x, y, at: now, on, scroll: self.scroll, moved: false, held: false });
    }

    /// The finger at (x, y): past `SLOP_PX` it is a drag, which scrolls the list and ends any hold.
    pub fn drag(&mut self, root: &[Item], layout: &Layout, x: usize, y: usize) {
        let most = self.most(root, layout);
        let Some(p) = self.press.as_mut() else { return };
        let (dx, dy) = (x.abs_diff(p.x) * layout.cell.0, y.abs_diff(p.y) * layout.cell.1);
        if dx > SLOP_PX || dy > SLOP_PX { p.moved = true; p.held = false; }
        if p.moved && matches!(p.on, Target::Item(_) | Target::List) {
            self.scroll = (p.scroll as isize + p.y as isize - y as isize).clamp(0, most as isize) as usize;
        }
    }

    /// Time passing with the finger still down: a program pressed `HOLD_MS` is held, to be pinned when the finger lifts.
    /// Whether that changed what is drawn.
    pub fn tick(&mut self, root: &[Item], now: usize) -> bool {
        let pinnable = |on: Target| matches!(on, Target::Item(i) if self.items(root).get(i).is_some_and(|item| item.command.is_some() || item.preset.is_some()));
        match self.press {
            Some(p) if !p.moved && !p.held && now.saturating_sub(p.at) >= HOLD_MS && pinnable(p.on) => { self.press = Some(Press { held: true, ..p }); true }
            _ => false,
        }
    }

    /// The program the finger holds, to be pinned when it lifts.
    pub fn held(&self) -> Option<usize> { self.press.filter(|p| p.held).and_then(|p| if let Target::Item(i) = p.on { Some(i) } else { None }) }
    /// The entry the finger is on, not yet a drag.
    pub fn pressed(&self) -> Option<usize> { self.press.filter(|p| !p.moved).and_then(|p| if let Target::Item(i) = p.on { Some(i) } else { None }) }

    /// The finger lifted at (x, y) at `now`: a hold pins the program, a tap where it pressed does what that is (a group
    /// entered, a program started, back, close), a drag only scrolled.
    pub fn release(&mut self, root: &[Item], layout: &Layout, x: usize, y: usize, now: usize) -> Outcome {
        self.tick(root, now);
        let Some(p) = self.press.take() else { return Outcome::Stay };
        if p.moved { return Outcome::Stay; }
        if p.held { return match p.on { Target::Item(i) => self.items(root).get(i).map_or(Outcome::Stay, |item| Outcome::Pin(item.clone())), _ => Outcome::Stay }; }
        if self.hit(root, layout, x, y) != p.on { return Outcome::Stay; }
        self.tap(root, p.on)
    }

    /// The finger's press is forgotten: the screen turned, or the launcher was laid out again.
    pub fn cancel(&mut self) { self.press = None; }

    /// The wheel `steps` down (up when negative): a target a step, as a drag would.
    pub fn wheel(&mut self, root: &[Item], layout: &Layout, steps: i32) {
        let most = self.most(root, layout) as isize;
        self.scroll = (self.scroll as isize + steps as isize * layout.row as isize).clamp(0, most) as usize;
        if let Some(p) = self.press.as_mut() { p.moved = true; p.held = false; }
    }

    // What a tap on `on` does.
    fn tap(&mut self, root: &[Item], on: Target) -> Outcome {
        match on {
            Target::Back => { self.back(); Outcome::Stay }
            Target::Close | Target::Outside => Outcome::Close,
            Target::Keys => Outcome::Keys,
            Target::Item(index) => self.open(root, index),
            Target::List | Target::Head => Outcome::Stay,
        }
    }

    // Entry `index`: a group is entered at its top, a program started, a note said.
    fn open(&mut self, root: &[Item], index: usize) -> Outcome {
        let Some(item) = self.items(root).get(index) else { return Outcome::Stay };
        if !item.children.is_empty() {
            self.path.push((index, self.scroll));
            (self.scroll, self.chosen) = (0, None);
            return Outcome::Stay;
        }
        if let Some(preset) = item.preset { return Outcome::Background(preset); }
        match &item.command {
            Some(command) => Outcome::Run(command.clone()),
            None => Outcome::Say(item.why.clone().unwrap_or_else(|| format!("\"{}\" starts nothing", item.label))),
        }
    }

    // Back to the group above, at the scroll it had.
    fn back(&mut self) {
        if let Some((index, scroll)) = self.path.pop() { (self.scroll, self.chosen) = (scroll, Some(index)); }
    }

    /// ↑ ↓ choose, Enter or → opens, ← or Backspace goes back, Esc closes; PgUp and PgDn scroll a list's height.
    pub fn key(&mut self, root: &[Item], layout: &Layout, key: Key) -> Outcome {
        let count = self.items(root).len();
        match key.code() {
            Code::Up | Code::Down if count > 0 => {
                let next = match (self.chosen, key.code()) { (None, Code::Up) => count - 1, (None, _) => 0, (Some(i), Code::Up) => (i + count - 1) % count, (Some(i), _) => (i + 1) % count };
                self.chosen = Some(next);
                self.show(root, layout, next);
            }
            Code::PageUp | Code::PageDown => {
                let page = (layout.list.h / layout.row).max(1) as i32;
                self.wheel(root, layout, if key.code() == Code::PageUp { -page } else { page });
            }
            Code::Enter | Code::Right => if let Some(index) = self.chosen { return self.open(root, index) },
            Code::Left | Code::Backspace => { if self.path.is_empty() { return Outcome::Close; } self.back(); if let Some(i) = self.chosen { self.show(root, layout, i); } }
            Code::Esc => return Outcome::Close,
            _ => {}
        }
        Outcome::Stay
    }

    /// The level shown laid out anew (the on-screen keyboard shown or hidden, the screen turned): the entry the keys
    /// chose kept in the list, the scroll within the list's reach.
    pub fn keep(&mut self, root: &[Item], layout: &Layout) {
        match self.chosen { Some(index) => self.show(root, layout, index), None => self.scroll = self.scroll.min(self.most(root, layout)) }
    }

    // Scrolls entry `index` into the list.
    fn show(&mut self, root: &[Item], layout: &Layout, index: usize) {
        let (top, bottom) = (index * layout.row, (index + 1) * layout.row);
        if top < self.scroll { self.scroll = top; } else if bottom > self.scroll + layout.list.h { self.scroll = bottom - layout.list.h; }
        self.scroll = self.scroll.min(self.most(root, layout));
    }

    /// Draws the launcher over its area.
    pub fn draw(&self, root: &[Item], layout: &Layout, grid: &mut Grid) {
        let ground = Style::new(0xE8EEF4, 0x14202C);
        let head = Style::new(0xFFFFFF, 0x22384C);
        let button = Style::new(0xFFFFFF, 0x305070);
        let rule = Style::new(0x3A5068, 0x14202C);
        let a = layout.area;
        grid.fill(a, ' ', ground);
        grid.fill(Rect::new(a.x, a.y, a.w, layout.row), ' ', head);
        let middle = |r: Rect| r.y + r.h.saturating_sub(1) / 2;
        if let Some(b) = layout.back {
            grid.fill(b, ' ', button);
            grid.text_max(b.x + 1, middle(b), "‹ Back", b.w.saturating_sub(1), button);
        }
        let close = Style::new(0xFFFFFF, 0xA03030);
        if let Some(k) = layout.keys { crate::keyboard::draw_icon(grid, k); }
        grid.fill(layout.close, ' ', close);
        grid.put(layout.close.x + layout.close.w / 2, middle(layout.close), '×', close);
        let title = self.title(root);
        // The last groups when the whole path does not fit: its end is what matters.
        let shown: String = { let n = title.chars().count(); if n > layout.title.w { format!("…{}", title.chars().skip(n + 1 - layout.title.w).collect::<String>()) } else { title } };
        grid.text_max(layout.title.x, middle(layout.title), &shown, layout.title.w, head);
        let items = self.items(root);
        if items.is_empty() { grid.text_max(layout.list.x + 2, layout.list.y + 1, "Nothing here", layout.list.w.saturating_sub(2), ground); }
        for (index, item) in items.iter().enumerate() {
            let Some(r) = self.entry(layout, index) else { continue };
            let lit = if self.held() == Some(index) { Style::new(0x000000, 0xE0C040) } else if self.pressed() == Some(index) || self.chosen == Some(index) { button } else { ground };
            grid.fill(r, ' ', lit);
            let top = (index * layout.row) as isize - self.scroll as isize;
            let label_y = top + (layout.row as isize - 1) / 2;
            let dim = item.why.is_some();
            let style = if dim && lit == ground { Style::new(0x8090A0, ground.bg) } else { lit };
            if label_y >= 0 && (label_y as usize) < layout.list.h {
                let y = layout.list.y + label_y as usize;
                grid.text_max(r.x + 2, y, &item.label, r.w.saturating_sub(6), style);
                if !item.children.is_empty() { grid.put(r.right().saturating_sub(3), y, '›', style); }
            }
            // A rule under each entry tall enough for one.
            let last = top + layout.row as isize - 1;
            if layout.row >= 3 && last >= 0 && (last as usize) < layout.list.h { grid.fill(Rect::new(r.x + 1, layout.list.y + last as usize, r.w.saturating_sub(2), 1), '─', if lit == ground { rule } else { lit }); }
        }
        // More above or below.
        if self.scroll > 0 { grid.put(layout.list.right() - 1, layout.list.y, '▲', head); }
        if self.scroll < self.most(root, layout) { grid.put(layout.list.right() - 1, layout.list.bottom() - 1, '▼', head); }
    }

    /// The groups entered and the scroll, `Files SCROLL=3` (`top` at the catalogue's top), for the log.
    pub fn status(&self, root: &[Item]) -> String {
        let mut items = root;
        let mut path = Vec::new();
        for &(index, _) in &self.path {
            let Some(item) = items.get(index) else { break };
            path.push(item.label.as_str());
            items = &item.children;
        }
        format!("{} SCROLL={}", if path.is_empty() { String::from("top") } else { path.join(">") }, self.scroll)
    }
}
