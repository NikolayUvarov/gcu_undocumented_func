//! Shortcuts on the desk (100005-APP-0203): programs pinned by holding them in the touch launcher, kept in
//! data/wm.conf as one line, `shortcuts = fm: fm, top: console top`, each found again in wm's catalogue when it is
//! drawn or started, so a program that moved to another group keeps its shortcut. No system calls: tests/wm_host.rs.
use crate::background::Preset;
use crate::launcher::target;
use crate::menu::Item;
use crate::tui::{Cell, Grid, Rect, Style};
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

/// The compositor substitutes live colours for this idle tile surface.
pub const GLASS: Cell = Cell { ch: ' ', style: Style { fg: 0x89_DF_EA, bg: 0x24_40_5C } };

/// Mix the original frame with the tile colour in each channel, without accumulating previous frames.
pub fn tint(rgb: u32, transparency: u8) -> u32 {
    let a = transparency.min(100) as u32;
    let channel = |s: u32| ((((rgb >> s) & 255) * a + ((GLASS.style.bg >> s) & 255) * (100 - a) + 50) / 100) << s;
    channel(16) | channel(8) | channel(0)
}

/// The most shortcuts kept.
pub const MOST: usize = 24;

/// A program or a background pinned by its stable catalogue key.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Shortcut { pub label: String, pub command: String }

/// Whether `text` fits in the kept line: something, with no separator of it or of the file.
fn fits(text: &str) -> bool { !text.is_empty() && text == text.trim() && !text.chars().any(|c| c.is_control() || matches!(c, ',' | ':' | ';' | '#' | '=')) }

/// `shortcuts = `'s value: `label: command, …`, or `none`.
pub fn format(list: &[Shortcut]) -> String {
    if list.is_empty() { return String::from("none"); }
    list.iter().map(|s| format!("{}: {}", s.label, s.command)).collect::<Vec<_>>().join(", ")
}

/// `shortcuts = `'s value read back; what is wrong with it otherwise.
pub fn parse(value: &str) -> Result<Vec<Shortcut>, String> {
    if value == "none" { return Ok(Vec::new()); }
    let mut list: Vec<Shortcut> = Vec::new();
    for part in value.split(',').map(str::trim) {
        let Some((label, command)) = part.split_once(':') else { return Err(format!("shortcuts: \"{}\" is not label: command", part)) };
        let (label, command) = (label.trim(), command.trim());
        if !fits(label) || !fits(command) { return Err(format!("shortcuts: \"{}\" is not label: command", part)); }
        if list.iter().any(|s| s.command == command) { return Err(format!("shortcuts: {} twice", command)); }
        if list.len() == MOST { return Err(format!("shortcuts: at most {}", MOST)); }
        list.push(Shortcut { label: String::from(label), command: String::from(command) });
    }
    Ok(list)
}

// Stable keys keep a preset separate from a program even when their display labels match.
fn tile(preset: Preset) -> (&'static str, &'static str) {
    match preset {
        Preset::Aquarium => ("Aqua+tilt", "@background/aquarium"),
        Preset::Text => ("Text", "@background/text"),
        Preset::Blobs => ("Blobs", "@background/blobs"),
    }
}

/// Pin a program or a background at the end of the list.
pub fn pin(list: &mut Vec<Shortcut>, item: &Item) -> Result<(), String> {
    let (label, command) = if let Some(preset) = item.preset { tile(preset) }
        else if let Some(command) = &item.command { (item.label.as_str(), command.as_str()) }
        else { return Err(format!("\"{}\" is no program to pin", item.label)) };
    if list.iter().any(|s| s.command == command) { return Err(format!("{} is on the desk already", item.label)); }
    if !fits(label) || !fits(command) { return Err(format!("{} cannot be kept in data/wm.conf: its name has , : ; # or =", item.label)); }
    if list.len() >= MOST { return Err(format!("The desk holds {} shortcuts: remove one first", MOST)); }
    list.push(Shortcut { label: String::from(label), command: String::from(command) });
    Ok(())
}

/// The program a shortcut starts in `root` as it is now: the same command anywhere in the tree, else a program of the
/// same name whose command changed (a console program that got a window); none when it is gone.
pub fn find<'a>(root: &'a [Item], s: &Shortcut) -> Option<&'a Item> {
    fn walk<'a>(items: &'a [Item], hit: &dyn Fn(&Item) -> bool) -> Option<&'a Item> {
        items.iter().find_map(|item| if hit(item) { Some(item) } else { walk(&item.children, hit) })
    }
    if s.command.starts_with("@background/") {
        return walk(root, &|item| item.preset.is_some_and(|p| tile(p).1 == s.command));
    }
    walk(root, &|item| item.command.as_deref() == Some(s.command.as_str())).or_else(|| walk(root, &|item| item.command.is_some() && item.label == s.label))
}

/// The tiles of `count` shortcuts in `area` from its top-left corner, a target high and wide enough for the longest of
/// `labels`, in rows that leave the launcher's icon at the bottom free; those that do not fit are not shown.
pub fn tiles(area: Rect, cell: (usize, usize), labels: &[&str]) -> Vec<Rect> {
    let (tw, th) = target(cell);
    let longest = labels.iter().map(|l| l.chars().count()).max().unwrap_or(0);
    let w = (longest + 4).max(tw * 2).min(area.w.saturating_sub(2)).max(1);
    let h = th.max(1);
    let columns = (area.w.saturating_sub(1) / (w + 1)).max(1);
    let rows = area.h.saturating_sub(h + 1) / (h + 1);
    (0..labels.len().min(columns * rows)).map(|i| Rect::new(area.x + 1 + (i % columns) * (w + 1), area.y + 1 + (i / columns) * (h + 1), w, h)).collect()
}

/// Draws `list` on `tiles`, a missing program's dimmed and marked, the one `lit` lit (yellow while held).
pub fn draw(grid: &mut Grid, root: &[Item], list: &[Shortcut], tiles: &[Rect], lit: Option<(usize, bool)>) {
    for (index, (s, r)) in list.iter().zip(tiles).enumerate() {
        let missing = find(root, s).is_none();
        let style = match lit {
            Some((i, true)) if i == index => Style::new(0x000000, 0xE0C040),
            Some((i, false)) if i == index => Style::new(0xFFFFFF, 0x4A7AA8),
            _ if missing => Style::new(0x8090A0, 0x1C2A38),
            _ => Style::new(0xFFFFFF, 0x24405C),
        };
        grid.fill(*r, ' ', style);
        let label = if missing { format!("{} (missing)", s.label) } else { s.label.clone() };
        let n = label.chars().count().min(r.w);
        grid.text_max(r.x + (r.w - n) / 2, r.y + r.h.saturating_sub(1) / 2, &label, r.w, style);
    }
}

/// The offer to remove a shortcut, `area` centred: the box, and its Remove and Keep buttons, each a target.
pub fn offer_rects(area: Rect, cell: (usize, usize)) -> (Rect, Rect, Rect) {
    let (tw, th) = target(cell);
    let button = (tw * 2).max(10);
    let w = (button * 2 + 5).max(30).min(area.w);
    let h = (th + 5).min(area.h);
    let r = Rect::new(area.x + (area.w - w) / 2, area.y + (area.h - h) / 2, w, h);
    let y = r.bottom().saturating_sub(th + 1);
    let button = button.min((w.saturating_sub(5)) / 2);
    (r, Rect::new(r.x + 2, y, button, th), Rect::new(r.right() - 2 - button, y, button, th))
}

/// Draws the offer to remove `label`'s shortcut; `selected` is the button the keys chose (0 Remove, 1 Keep).
pub fn draw_offer(grid: &mut Grid, area: Rect, cell: (usize, usize), label: &str, selected: usize) {
    let (r, remove, keep) = offer_rects(area, cell);
    let ground = Style::new(0xE8EEF4, 0x22384C);
    grid.fill(r, ' ', ground);
    grid.text_max(r.x + 2, r.y + 1, &format!("Remove {} from the desk?", label), r.w.saturating_sub(4), ground);
    for (index, (b, text, colour)) in [(remove, "Remove", 0xA03030), (keep, "Keep", 0x305070)].into_iter().enumerate() {
        let style = if index == selected { Style::new(0x000000, 0xE0C040) } else { Style::new(0xFFFFFF, colour) };
        grid.fill(b, ' ', style);
        let n = text.chars().count().min(b.w);
        grid.text_max(b.x + (b.w - n) / 2, b.y + b.h.saturating_sub(1) / 2, text, b.w, style);
    }
}

/// The status line's words for a change of the shortcuts: as they are when data/wm.conf kept it; else, the first time
/// (`warned` not yet set), that they last for this session only (a live boot's `data/` cannot be written).
pub fn said(line: &str, saved: bool, warned: &mut bool) -> String {
    if saved || *warned { return String::from(line); }
    *warned = true;
    format!("{}; for this session only: data/wm.conf cannot be written", line)
}
