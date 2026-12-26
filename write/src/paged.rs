//! `write`'s screen while the document is seen as its pages (258-APP-0344): the desk is drawn into dots that the program
//! gives, under the menus and the dialogs, which stay cells. No system calls: tested on the host by tests/write_screen_host.rs.
use crate::desk::drawing::{Paper, DAY, NIGHT};
use crate::desk::{Chosen, Desk, Talks, Zoom};
use crate::doc::*;
use crate::editing::Place;
use crate::screen::{Asked, Outcome, Screen};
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

/// A picture whose handle is held: the picture, whether it is a handle at its left, and where it was taken.
#[derive(Clone, Copy)]
pub(crate) struct Held { chosen: Chosen, left: bool, from: i32, width: u8 }

impl Screen {
    /// Whether the document is seen as its pages now.
    pub fn pages(&self) -> bool { self.canvas && self.settings.pages.unwrap_or(self.window) }
    fn paper(&self) -> Paper { if self.settings.night { NIGHT } else { DAY } }

    /// The colour beside the sheets.
    pub fn ground(&self) -> u32 { self.paper().ground }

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
        self.lays((page.w * CELL.0, page.h * CELL.1));
        grid.fill(page, ' ', Style::new(MARK, self.ground()));
        let all = self.talks().to_vec();
        let lines = self.desk.as_mut().map_or(Vec::new(), |desk| if strip > 0 { desk.lines_of(&self.editor, &all) } else { Vec::new() });
        let seen: Vec<(Id, usize)> = lines.iter().map(|(id, y)| (*id, *y as usize / CELL.1)).collect();
        let thread = self.draw_cards(grid, Rect::new(page.right(), page.y, strip, page.h), &seen, Style::new(inks.signs, self.ground())).map(|(row, hue)| ((row - page.y) * CELL.1 + CELL.1 / 2, hue));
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
        let (night, caret, paper) = (self.settings.night, !self.asks(), self.paper());
        let Some(desk) = &mut self.desk else { return false };
        let mut words = if self.settings.spelling { Some(&mut self.spelling) } else { None };
        let changed = desk.changed(&self.editor, night, caret, words.as_deref(), &self.sheet_talks);
        if changed || anew { desk.draw(&self.editor, to, paper, caret, words.as_deref_mut(), &self.sheet_talks); }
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
    // The dot on the pages.
    fn on_sheets(&self) -> (i32, i32) { let (x, y, ..) = self.area_dots(); (self.dot.0 as i32 - x as i32, self.dot.1 as i32 - y as i32) }

    pub(crate) fn wheels(&mut self, wheel: i32, across: i32) -> Outcome {
        if wheel != 0 && self.modifiers & MOD_CTRL != 0 { return self.zooms(if wheel < 0 { Size::Larger } else { Size::Smaller }); }
        let Some(desk) = &mut self.desk else { return Outcome::Ignored };
        let (down, aside) = if self.modifiers & MOD_SHIFT != 0 { (0, wheel + across) } else { (wheel, across) };
        let step = 3 * desk.line();
        let moved = down != 0 && desk.scroll(&self.editor, down * step);
        if moved | (aside != 0 && desk.across(aside * step)) { Outcome::Redraw } else { Outcome::Ignored }
    }

    /// The place under the mouse.
    pub(crate) fn sheet_place(&mut self) -> Option<Place> { let (x, y) = self.on_sheets(); self.desk.as_mut()?.place(&self.editor, x, y) }

    /// A press on something else than the text: a handle of a picture, an item's box, or a picture.
    pub(crate) fn press_sheet(&mut self) -> Option<Outcome> {
        let (x, y) = self.on_sheets();
        let desk = self.desk.as_mut()?;
        if let Some((chosen, left)) = desk.handle(&self.editor, x, y) {
            let width = desk.sized(&chosen, 0, left);
            self.held = Some(Held { chosen, left, from: x, width });
            return Some(Outcome::Ignored);
        }
        if let Some(paragraph) = desk.box_at(&self.editor, x, y) { return self.editor.tick_of(paragraph).ok().map(|()| Outcome::Redraw); }
        let place = desk.picture_at(&self.editor, x, y)?;
        if self.modifiers & (MOD_SHIFT | MOD_CTRL) != 0 { return None; }
        // One more press on it asks what it is to be.
        let end = Place { at: place.at + OBJECT.len_utf8(), ..place };
        if self.editor.selection() == Some((place, end)) { return Some(self.ask(Asked::Image)); }
        self.editor.select(place, end);
        self.follows(false);
        Some(Outcome::Redraw)
    }

    /// The mouse goes on with a handle that is held.
    pub(crate) fn draws_handle(&mut self) -> Outcome {
        let (x, _) = self.on_sheets();
        let (Some(held), Some(desk)) = (&mut self.held, &mut self.desk) else { return Outcome::Ignored };
        let width = desk.sized(&held.chosen, x - held.from, held.left);
        if width == held.width { return Outcome::Ignored; }
        held.width = width;
        desk.sizing = Some(desk.wide_of(width));
        self.say(true, alloc::format!("{width}% of the text's width"));
        Outcome::Redraw
    }
    /// It is let go: the picture gets the size it was drawn to; or it stays as it was.
    pub(crate) fn leaves_handle(&mut self, takes: bool) -> Option<Outcome> {
        let held = self.held.take()?;
        let sized = self.desk.as_mut().and_then(|desk| desk.sizing.take());
        self.notice = None;
        if !takes || sized.is_none() { return Some(Outcome::Redraw); }
        let Some(Thing::Image { from, words, title, .. }) = self.editor.document.get(held.chosen.thing).cloned() else { return Some(Outcome::Redraw) };
        let done = self.editor.set_image(Thing::Image { from, words, title, width: held.width });
        Some(self.told(done))
    }
}

/// Another size for the pages.
#[derive(Clone, Copy)]
pub(crate) enum Size { Larger, Smaller, Of(Zoom) }
