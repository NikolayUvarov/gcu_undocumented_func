//! `write`'s screen while the document is seen as its pages (258-APP-0344): the desk is drawn into dots that the program
//! gives, under the menus and the dialogs, which stay cells. No system calls: tested on the host by tests/write_screen_host.rs.
use crate::boxes::Boxed;
use crate::desk::drawing::{Paper, DAY, NIGHT};
use crate::desk::ruler::{Grip, Moved, Pull, HIGH};
use crate::desk::{Chosen, Desk, Edge, Talks, Zoom};
use crate::pose::Pose;
use crate::doc::*;
use crate::editing::Place;
use crate::ends::{self, End};
use crate::screen::{Asked, Outcome, Screen};
use crate::site::Site;
use alloc::string::String;
use alloc::vec::Vec;
use mind::abi::{MOD_CTRL, MOD_SHIFT};
use mind::chooser::parent;
use mind::faces::Dots;
use mind::tui::{Cell, Grid, Rect, Style};

/// The size of a cell in dots.
pub const CELL: (usize, usize) = (8, 16);
// Marks the cells where the pages are seen: no text has this colour.
const MARK: u32 = 0x5A00_0000;

/// Whether the pages are seen where this cell is.
pub fn clear(cell: Cell) -> bool { cell.ch == ' ' && cell.style.fg == MARK }

/// What the mouse holds, and where it took it.
pub(crate) enum Held {
    /** A handle of a picture or a box: whether it is one at its left, and how wide it is made, as `Desk::sized` has it. */ Picture { chosen: Chosen, left: bool, from: i32, width: u16 },
    /** A side of a picture alone: where it was taken, how wide and how high it was, and how it is made. */ Stretched { chosen: Chosen, edge: Edge, from: (i32, i32), was: (u8, Pose), now: (u8, Pose) },
    /** A picture that is none of the words, or a box: where it was taken, where it would stand, and whether that press selected it. */ Moved { chosen: Chosen, from: (i32, i32), site: Option<Site>, fresh: bool },
    /** What is moved across the page, taken at a dot of the pages or, with none, on the ruler; whether it went anywhere, and what it makes of the document. */ Pull { pull: Pull, from: i32, page: Option<(i32, i32)>, went: bool, moved: Option<Moved> },
}
/// So many dots from the ruler what is held is no longer on it.
const OFF: i32 = 24;
/// Fewer rows of pages have no ruler above them.
const ROWS: usize = 6;

impl Screen {
    /// Whether the document is seen as its pages now.
    pub fn pages(&self) -> bool { self.canvas && self.settings.pages.unwrap_or(self.window) }
    fn paper(&self) -> Paper { if self.settings.night { NIGHT } else { DAY } }

    /// The colour beside the sheets.
    pub fn ground(&self) -> u32 { self.paper().ground }

    /// How many dots of the pages the ruler takes.
    pub fn ruler(&self) -> usize { if self.settings.ruler && self.area.h >= ROWS { HIGH } else { 0 } }

    // The desk for the document as it is now, in so many dots.
    fn lays(&mut self, size: (usize, usize)) {
        let dir = parent(&self.file.path);
        if self.desk.as_ref().is_none_or(|desk| desk.shelf.dir != dir) {
            let mut desk = Desk::new(&self.editor, self.load, String::from(dir));
            desk.zoom = self.zoom;
            self.desk = Some(desk);
        }
        if let Some(desk) = &mut self.desk { desk.fit(&self.editor, size); }
    }

    /// Leaves the cells of the page to the pages.
    pub(crate) fn draw_sheets(&mut self, grid: &mut Grid, page: Rect) {
        let inks = self.view.inks;
        let (strip, bar) = (self.strip(page.w), page.right().saturating_sub(1));
        let page = Rect::new(page.x, page.y, page.w.saturating_sub(1 + strip).max(1), page.h);
        self.area = page;
        let ruler = self.ruler();
        self.lays((page.w * CELL.0, page.h * CELL.1 - ruler));
        grid.fill(page, ' ', Style::new(MARK, self.ground()));
        let all = self.talks().to_vec();
        let lines = self.desk.as_mut().map_or(Vec::new(), |desk| if strip > 0 { desk.lines_of(&self.editor, &all) } else { Vec::new() });
        let seen: Vec<(Id, usize)> = lines.iter().map(|(id, y)| (*id, (*y as usize + ruler) / CELL.1)).collect();
        let thread = self.draw_cards(grid, Rect::new(page.right(), page.y, strip, page.h), &seen, Style::new(inks.signs, self.ground())).map(|(row, hue)| (((row - page.y) * CELL.1 + CELL.1 / 2).saturating_sub(ruler), hue));
        self.sheet_talks = Talks { tints: self.tints(), thread };
        let Some(desk) = &mut self.desk else { return };
        // How far one is, in the last column.
        let (count, (first, last)) = (self.editor.document.paragraphs.len(), desk.shown(&self.editor));
        let (from, to) = (page.h * first / count, (page.h * last).div_ceil(count));
        for y in 0..page.h { grid.put(bar, page.y + y, ' ', Style::new(inks.signs, if last - first < count && (from..to.max(from + 1)).contains(&y) { inks.signs } else { inks.desk })); }
    }

    /// Where the pages are, in dots from the screen's first cell: its corner and its size.
    pub fn area_dots(&self) -> (usize, usize, usize, usize) { let page = self.area; (page.x * CELL.0, page.y * CELL.1, page.w * CELL.0, page.h * CELL.1) }

    /// Draws the pages, if they are others than those drawn last or are to be drawn `anew`; whether it did.
    pub fn paint(&mut self, to: &mut Dots, anew: bool) -> bool {
        let (night, caret, paper, ruler) = (self.settings.night, !self.asks(), self.paper(), self.ruler());
        let Some(desk) = &mut self.desk else { return false };
        let mut words = if self.settings.spelling { Some(&mut self.spelling) } else { None };
        let changed = desk.changed(&self.editor, night, caret, words.as_deref(), &self.sheet_talks);
        if changed || anew {
            let (above, pages) = to.dots.split_at_mut(ruler * to.width);
            desk.draw(&self.editor, &mut Dots { dots: pages, width: to.width, height: to.height - ruler }, paper, caret, words.as_deref_mut(), &self.sheet_talks);
            if ruler > 0 { desk.rule(&self.editor, &mut Dots { dots: above, width: to.width, height: ruler }, paper); }
        }
        changed || anew
    }

    /// Makes one more page while nothing else is to be done. None: all are made; whether something is to be drawn again.
    pub fn works(&mut self) -> Option<bool> {
        if !self.pages() { return None; }
        let desk = self.desk.as_mut()?;
        let whole = desk.main.complete;
        // Once all are made their number is seen.
        desk.works(&self.editor).or(if desk.main.complete && !whole { Some(true) } else { None })
    }

    /// Which head or foot the page has that the cursor is on; where no pages are, one of its section.
    pub(crate) fn end(&mut self, foot: bool) -> Option<End> {
        if self.pages() { return self.desk.as_mut()?.end(&self.editor, foot); }
        let ends = crate::docx::ends::known(&self.editor.document);
        ends.on(&ends::Stands { section: ends.section(self.editor.cursor().paragraph), ..Default::default() }, foot)
    }
    /// The page the cursor is on and how many there are, for a person or for the log.
    pub(crate) fn page_in_words(&mut self, log: bool) -> String {
        let Some(desk) = &mut self.desk else { return String::from(if log { "VIEW=PAGES" } else { "" }) };
        let known = |number: Option<usize>| number.map_or(String::from("?"), |number| alloc::format!("{number}"));
        match (desk.number(&self.editor), log) {
            ((page, count), true) => alloc::format!("VIEW=PAGES ZOOM={} PAGE={}/{}", desk.percent(), known(page), known(count)),
            ((Some(page), Some(count)), _) => alloc::format!("page {page} of {count} "),
            ((Some(page), None), _) => alloc::format!("page {page} "),
            _ => String::new(),
        }
    }

    /// What a step that takes out what is selected, or what is beside the cursor, would take that no page shows. The text
    /// shows it.
    pub(crate) fn unseen_beside(&self, back: Option<bool>, word: bool) -> Option<String> {
        // Where changes are recorded it stays.
        if !self.pages() || self.editor.document.recording { return None; }
        let (editor, cursor) = (&self.editor, self.editor.cursor());
        let (from, to) = editor.selection().or_else(|| back.map(|back| editor.beside(cursor, back, word)).filter(|to| to.paragraph == cursor.paragraph).map(|to| (cursor.min(to), cursor.max(to))))?;
        let mut all: Vec<&str> = Vec::new();
        for nth in from.paragraph..=to.paragraph {
            let paragraph = &editor.document.paragraphs[nth];
            let (first, last) = (if nth == from.paragraph { from.at } else { 0 }, if nth == to.paragraph { to.at } else { paragraph.text().len() });
            if first >= last { continue; }
            if matches!(paragraph.kind, Kind::Html | Kind::Matter) { all.push(if paragraph.kind == Kind::Html { "HTML" } else { "what the file says of itself" }); }
            for (range, look) in paragraph.rich.spans() {
                if range.start >= last || range.end <= first { continue; }
                match editor.document.get(look.object) {
                    Some(Thing::Kept(kept)) if kept.stands != Stands::Words => all.push(&kept.what),
                    Some(Thing::Tag(_)) => all.push("HTML"),
                    _ => {}
                }
            }
        }
        all.sort_unstable();
        all.dedup();
        let more = all.len().saturating_sub(3);
        all.truncate(3);
        if all.is_empty() { None } else { Some(alloc::format!("Taken out too, though no page shows it: {}{}. Ctrl+U brings it back", all.join(", "), if more > 0 { " and more" } else { "" })) }
    }

    // --- What the menu and the keys do with them ---

    pub(crate) fn turns_view(&mut self) -> Outcome {
        if !self.canvas { self.say(false, "There is no room in memory to draw pages"); return Outcome::Redraw; }
        let pages = !self.pages();
        self.setting(|settings| settings.pages = Some(pages));
        self.follows(true);
        Outcome::Redraw
    }
    /// The pages are seen in another size; that is seen in the text too.
    pub(crate) fn zooms(&mut self, how: Size) -> Outcome {
        if !self.pages() { if !self.canvas { return self.turns_view(); } self.setting(|settings| settings.pages = Some(true)); }
        if let Some(desk) = &mut self.desk {
            match how { Size::Larger => desk.zoomed(true), Size::Smaller => desk.zoomed(false), Size::Of(zoom) => desk.zoom = zoom }
            self.zoom = desk.zoom;
        } else if let Size::Of(zoom) = how { self.zoom = zoom; }
        Outcome::Redraw
    }

    // --- The mouse ---

    /// The mouse at a dot of the screen, and how far its wheel turned and what lies across it.
    pub fn pointer_dot(&mut self, dot: (usize, usize), buttons: u8, wheel: i32, across: i32) -> Outcome {
        self.dot = dot;
        self.points(dot.0 / CELL.0, dot.1 / CELL.1, buttons, wheel, across)
    }
    // The dot on the pages; one above them is on the ruler.
    pub(crate) fn on_sheets(&self) -> (i32, i32) { let (x, y, ..) = self.area_dots(); (self.dot.0 as i32 - x as i32, self.dot.1 as i32 - (y + self.ruler()) as i32) }

    pub(crate) fn wheels(&mut self, wheel: i32, across: i32) -> Outcome {
        if wheel != 0 && self.modifiers & MOD_CTRL != 0 { return self.zooms(if wheel < 0 { Size::Larger } else { Size::Smaller }); }
        let Some(desk) = &mut self.desk else { return Outcome::Ignored };
        let (down, aside) = if self.modifiers & MOD_SHIFT != 0 { (0, wheel + across) } else { (wheel, across) };
        let step = 3 * desk.line();
        let moved = down != 0 && desk.scroll(&self.editor, down * step);
        if moved | (aside != 0 && desk.across(aside * step)) { Outcome::Redraw } else { Outcome::Ignored }
    }

    /// The place under the mouse.
    pub(crate) fn sheet_place(&mut self, selects: bool) -> Option<Place> { let (x, y) = self.on_sheets(); let from = selects.then(|| self.editor.anchor()); self.desk.as_mut()?.place(&self.editor, x, y, from) }

    /// A press on something else than the text: the ruler, a handle of a picture or a box, an item's box to tick, a picture, the edge of
    /// a box, or a line between a table's columns.
    pub(crate) fn press_sheet(&mut self) -> Option<Outcome> {
        let (x, y) = self.on_sheets();
        let ruler = self.ruler() as i32;
        let desk = self.desk.as_mut()?;
        if y < 0 {
            let Some(pull) = desk.grip(&self.editor, x, y + ruler) else { self.held = None; return Some(Outcome::Ignored) };
            // A new stop is there as soon as it is pressed.
            let moved = if pull.fresh { desk.pulls(&pull, 0, false, self.modifiers & MOD_SHIFT != 0) } else { None };
            let words = moved.as_ref().map(|moved| pull.told(Some(moved)));
            self.held = Some(Held::Pull { from: x, page: None, went: pull.fresh, moved, pull });
            let Some(words) = words else { return Some(Outcome::Ignored) };
            self.say(true, words);
            return Some(Outcome::Redraw);
        }
        if let Some((chosen, left)) = desk.handle(&self.editor, x, y) {
            let width = desk.sized(&chosen, 0, left);
            self.held = Some(Held::Picture { chosen, left, from: x, width });
            return Some(Outcome::Ignored);
        }
        if let Some((chosen, edge)) = desk.side(&self.editor, x, y) {
            if let Some(Thing::Image { width, pose, .. }) = self.editor.document.get(chosen.thing) { self.held = Some(Held::Stretched { chosen, edge, from: (x, y), was: (*width, *pose), now: (*width, *pose) }); }
            return Some(Outcome::Ignored);
        }
        if let Some(paragraph) = desk.box_at(&self.editor, x, y) { return self.editor.tick_of(paragraph).ok().map(|()| Outcome::Redraw); }
        if let Some(pull) = desk.edge_at(&self.editor, x, y) { self.held = Some(Held::Pull { pull, from: x, page: Some((x, y)), went: false, moved: None }); return Some(Outcome::Ignored); }
        let place = desk.picture_at(&self.editor, x, y)?;
        if self.modifiers & (MOD_SHIFT | MOD_CTRL) != 0 { return None; }
        // One more press on it asks what it is to be.
        let end = Place { at: place.at + OBJECT.len_utf8(), ..place };
        let fresh = self.editor.selection() != Some((place, end));
        if fresh { self.editor.select(place, end); }
        // One that stands anywhere goes with the hand.
        if let Some(chosen) = self.desk.as_mut().and_then(|desk| desk.chosen(&self.editor)).filter(|chosen| chosen.site.is_some() && !chosen.fixed) { self.held = Some(Held::Moved { chosen, from: (x, y), site: None, fresh }); }
        else if !fresh && self.editor.document.figure(self.editor.here().rich.look(place.at).object).is_none() { return Some(self.asks_chosen()); }
        self.follows(false);
        Some(Outcome::Redraw)
    }

    // What the picture or the box that is selected is to be.
    fn asks_chosen(&mut self) -> Outcome { self.ask(if self.editor.box_here().is_some() { Asked::Box } else { Asked::Image }) }

    /// The mouse goes on with what is held.
    pub(crate) fn draws_handle(&mut self) -> Outcome {
        let (x, y) = self.on_sheets();
        let fine = self.modifiers & MOD_SHIFT != 0;
        // A stop goes away with a hand that leaves the ruler for good.
        let off = !(-(self.ruler() as i32) - OFF..OFF).contains(&y);
        let (Some(held), Some(desk)) = (&mut self.held, &mut self.desk) else { return Outcome::Ignored };
        let words = match held {
            Held::Picture { chosen, left, from, width } => {
                let now = desk.sized(chosen, x - *from, *left);
                if now == *width { return Outcome::Ignored; }
                *width = now;
                desk.sizing = Some(desk.sides_of(chosen, now));
                if chosen.boxed { alloc::format!("{} mm wide", crate::paper::millimetres(now)) } else { alloc::format!("{now}% of the text's width") }
            }
            Held::Stretched { chosen, edge, from, was, now } => {
                let to = desk.stretched(chosen, *edge, if matches!(edge, Edge::Left | Edge::Right) { x - from.0 } else { y - from.1 }, *was);
                if to == *now { return Outcome::Ignored; }
                *now = to;
                desk.sizing = Some(desk.frame_of(chosen, &was.1, to, *edge));
                alloc::format!("{}{}% high", if to.0 > 0 { alloc::format!("{}% of the text's width, ", to.0) } else { String::new() }, crate::pose::tenths(to.1.high.into()))
            }
            Held::Moved { chosen, from, site, .. } => {
                let by = (x - from.0, y - from.1);
                if site.is_none() && by.0.abs() < 3 && by.1.abs() < 3 { return Outcome::Ignored; }
                let now = desk.moved(chosen, by, fine);
                if now == *site { return Outcome::Ignored; }
                *site = now;
                now.map_or(String::new(), |site| String::from(site.told().trim_start()))
            }
            Held::Pull { pull, from, went, moved, .. } => {
                // A hand that only presses moves a little too.
                if !*went && (x - *from).abs() < 2 && !(off && matches!(pull.grip, Grip::Stop(_))) { return Outcome::Ignored; }
                let was = (core::mem::replace(went, true), desk.guide);
                *moved = desk.pulls(pull, x - *from, off, fine);
                if was == (true, desk.guide) { return Outcome::Ignored; }
                pull.told(moved.as_ref())
            }
        };
        self.say(true, words);
        Outcome::Redraw
    }
    /// It is let go: the document gets what was made of it; or it stays as it was.
    pub(crate) fn leaves_handle(&mut self, takes: bool) -> Option<Outcome> {
        let held = self.held.take()?;
        let sized = self.desk.as_mut().and_then(|desk| { (desk.guide, desk.moving) = (None, None); desk.sizing.take() });
        self.notice = None;
        match held {
            _ if !takes => Some(Outcome::Redraw),
            Held::Picture { chosen, width, .. } => {
                if sized.is_none() { return Some(Outcome::Redraw); }
                let done = match self.editor.document.get(chosen.thing).cloned() {
                    Some(Thing::Image { from, words, title, site, pose, .. }) => self.editor.set_image(Thing::Image { from, words, title, width: width.min(255) as u8, site, pose }),
                    Some(Thing::Box(own)) => self.editor.set_box(Boxed { wide: width, ..own }),
                    _ => return Some(Outcome::Redraw),
                };
                Some(self.told(done))
            }
            Held::Stretched { chosen, was, now: (width, pose), .. } => {
                if (width, pose) == was { return Some(Outcome::Redraw); }
                let Some(Thing::Image { from, words, title, site, .. }) = self.editor.document.get(chosen.thing).cloned() else { return Some(Outcome::Redraw) };
                let done = self.editor.set_image(Thing::Image { from, words, title, width, site, pose });
                Some(self.told(done))
            }
            Held::Moved { chosen, site: Some(now), .. } => {
                if chosen.site == Some(now) { return Some(Outcome::Redraw); }
                let done = match self.editor.document.get(chosen.thing).cloned() {
                    Some(Thing::Image { from, words, title, width, pose, .. }) => self.editor.set_image(Thing::Image { from, words, title, width, site: Some(now), pose }),
                    Some(Thing::Box(own)) => self.editor.set_box(Boxed { site: now, ..own }),
                    _ => return Some(Outcome::Redraw),
                };
                Some(self.told(done))
            }
            // A press alone on one that was selected.
            Held::Moved { fresh: false, .. } => Some(self.asks_chosen()),
            Held::Moved { .. } => Some(Outcome::Redraw),
            Held::Pull { moved: Some(moved), pull, .. } => {
                let words = pull.told(Some(&moved));
                let done = match moved { Moved::Paper(part, paper) => self.editor.papered(paper, crate::sheets::For::Part(part)), Moved::Stand(stand) => self.editor.stand(stand), Moved::Stop(was, now) => self.editor.stop(was, now), Moved::Spread(nth, depth, spread) => self.editor.spread_at(nth, depth, spread) };
                if done.is_ok() { self.say(true, words); }
                Some(self.told(done))
            }
            Held::Pull { went: true, .. } => Some(Outcome::Redraw),
            // A press alone: beside a line of a table the cursor goes there, on the ruler the numbers are asked for.
            Held::Pull { page: Some((x, y)), .. } => {
                let selects = self.modifiers & MOD_SHIFT != 0;
                let from = selects.then(|| self.editor.anchor());
                if let Some(place) = self.desk.as_mut().and_then(|desk| desk.place(&self.editor, x, y, from)) { self.editor.go(place, selects); }
                self.follows(false);
                Some(Outcome::Redraw)
            }
            Held::Pull { pull, .. } => Some(self.ask(match pull.grip { Grip::Margin(_) => Asked::Sheet, Grip::Edge(_) => Asked::Spread, Grip::Stop(_) => Asked::Stops, _ => Asked::Stand })),
        }
    }
}

/// Another size for the pages.
#[derive(Clone, Copy)]
pub(crate) enum Size { Larger, Smaller, Of(Zoom) }
