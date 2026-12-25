//! Reading a PDF file (266-APP-0331): it is opened, its pages are shown, and what the keys and the pointer ask for is done.
use crate::book::Place;
use crate::inputs::Inputs;
use crate::keep::{self, Kept, Mark};
use crate::page;
use crate::pdf::file::Refused;
use crate::pdf::pages::{Document, Target};
use crate::sheets::{titled, Sheets, Zoom, LINE};
use crate::view::{Act, Leaves, View};
use crate::{first, keep_looks, record_kept, thousandths, Trouble, CAME, KEEP_MS, WORDS};
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;
use mind::fs::own;
use mind::input::KeyOrPointer;

/// The file's pages, as they were last shown.
pub fn open(bytes: Vec<u8>, path: &str, password: &str, mut kept: Kept) -> Result<Leaves, Trouble> {
    let size = bytes.len();
    let started = mind::time::monotonic_ns();
    let book = Document::open(bytes, password.as_bytes()).map_err(|why| match why {
        Refused::Locked => Trouble::Locked,
        Refused::Damaged => Trouble::Said(String::from("a PDF file with no page that can be read")),
        Refused::Unknown(way) => Trouble::Said(format!("protected in a way that is not known here ({})", way)),
    })?;
    let (count, locked) = (book.pages.len(), if book.file.is_protected() { ", LOCKED" } else { "" });
    kept.name = titled(&book.told("Title"));
    let mut sheets = Sheets::new(book, Zoom::named(&kept.zoom).unwrap_or_default(), kept.turn);
    sheets.resize((1, 1));
    mind::println!("[READ] OPEN {}: {} BYTES, PDF, {} PAGES{}, {} IN THE CONTENTS, {} MARKS, IN {} MS", path, size, count, locked, sheets.contents.len(), kept.marks.len(), (mind::time::monotonic_ns() - started) / 1_000_000);
    let title = if kept.name.is_empty() { String::from(crate::title(path)) } else { kept.name.clone() };
    Ok(Leaves { title, sheets, kept, missing: Vec::new() })
}

// Whether the file is worth a record.
fn keeps(leaves: &Leaves) -> bool { own::given() && (!leaves.kept.marks.is_empty() || leaves.sheets.count() > 1) }

fn store(leaves: &mut Leaves, name: &str) {
    if !keeps(leaves) { return; }
    let Leaves { sheets, kept, .. } = leaves;
    (kept.place, kept.thousandths, kept.zoom, kept.turn) = (sheets.place(), sheets.thousandths(), sheets.zoom().name(), sheets.turn());
    record_kept(kept, name);
}

/// The file is read until it is closed (true), or the texts read before are asked for.
pub fn read(view: &mut View, mut leaves: Leaves, name: &str) -> bool {
    view.title(&format!("read {}", leaves.title));
    view.leaf();
    view.said.clear();
    let mut inputs = Inputs::default();
    let (mut came, mut shown, mut unkept) = (Vec::new(), None, false);
    let mut place = Some(leaves.kept.place);
    loop {
        view.fit(&mut leaves);
        // Where it was left is gone to once the size of the screen is known.
        if let Some(place) = place.take() { leaves.sheets.go(place); if keeps(&leaves) { first(&mut leaves.kept, name); } }
        view.draw_leaves(&mut leaves, &mut inputs);
        let still = !inputs.come(&mut || view.settle());
        let now = leaves.sheets.place();
        if still && shown != Some(now) {
            unkept |= shown.is_some();
            shown = Some(now);
            let far = leaves.sheets.thousandths();
            mind::println!("[READ] AT PAGE {}:{}, {}.{} %", now.chapter + 1, now.at, far / 10, far % 10);
        }
        // What is below the screen is drawn while nothing else is to be done.
        if still { view.draw_ahead(&mut leaves, &mut inputs); }
        let Some(input) = inputs.next(if unkept { KEEP_MS } else { usize::MAX }, &mut || view.settle()) else {
            if unkept { store(&mut leaves, name); unkept = false; }
            continue;
        };
        // All that came while a page was drawn is done before the next is.
        let mut next = Some(input);
        while let Some(input) = next {
            let act = match input { KeyOrPointer::Key(key) => { view.said.clear(); view.key(key) } KeyOrPointer::Pointer(p) => view.pointer(p) };
            if let Some(act) = act {
                if !matches!(act, Act::Pan(..) | Act::Slide(_)) { view.said.clear(); }
                if matches!(act, Act::Quit | Act::Shelf) { store(&mut leaves, name); view.title("read"); return act == Act::Quit; }
                view.said = asked(view, &mut leaves, act, &mut came);
                if matches!(act, Act::Typed | Act::Mark | Act::Remove(_) | Act::Take(_) | Act::Larger | Act::Smaller | Act::Whole | Act::Turn) { store(&mut leaves, name); }
            }
            next = inputs.pop();
        }
    }
}

// What a key or a press asks for is done; what is said of it.
fn asked(view: &mut View, leaves: &mut Leaves, act: Act, came: &mut Vec<Place>) -> String {
    let Leaves { sheets, kept, .. } = leaves;
    let from = sheets.place();
    let mut said = String::new();
    match act {
        Act::Next => { if !sheets.next() { said = String::from("this is the end"); } }
        Act::Previous => { sheets.previous(); }
        // What is wider than the screen is moved, and at its side the next page is turned to.
        Act::Side(way) => if !(sheets.is_wide() && sheets.aside(way as i64 * sheets.wide_step())) { if way > 0 { if !sheets.next() { said = String::from("this is the end"); } } else { sheets.previous(); } },
        Act::Scroll(lines) => { sheets.scroll((lines * LINE) as i64); }
        Act::Pan(x, y) => { sheets.aside(x as i64); sheets.scroll(y as i64); }
        Act::Home => sheets.go(Place::default()),
        Act::End => sheets.go_thousandths(1000),
        Act::Go(far) | Act::Slide(far) => sheets.go_thousandths(far),
        Act::Percent => view.ask(act, ""),
        Act::Typed => if let Some((_, typed)) = view.done() {
            let typed = typed.trim();
            match typed.parse::<usize>() {
                Ok(page) if (1..=sheets.count()).contains(&page) => sheets.go(Place { chapter: page - 1, at: 0 }),
                _ => match thousandths(typed).filter(|_| typed.ends_with('%')) { Some(to) => sheets.go_thousandths(to), None => said = format!("a page from 1 to {} is wanted, or a number with %", sheets.count()) },
            }
        },
        Act::Larger | Act::Smaller => said = if sheets.step(act == Act::Larger) { sized(sheets) } else { String::from(if act == Act::Larger { "pages are shown no larger" } else { "pages are shown no smaller" }) },
        Act::Whole => { sheets.set(match sheets.zoom() { Zoom::Auto => Zoom::Whole, Zoom::Whole => Zoom::Width, _ => Zoom::Auto }, sheets.turn()); said = sized(sheets); }
        Act::Turn => { sheets.set(sheets.zoom(), sheets.turn() + 1); said = sized(sheets); }
        Act::Paper => {
            view.looks.sheet = (view.looks.sheet + 1) % page::PAPERS.len();
            said = format!("paper: {}", view.looks.sheet().name);
            mind::println!("[READ] {}", said.to_uppercase());
            keep_looks(&view.looks);
        }
        Act::Mark => {
            let before = kept.marks.len();
            kept.marks.retain(|mark| !sheets.is_seen(mark.place));
            if kept.marks.len() < before { said = String::from("the mark is removed"); }
            else if before == keep::MARKS { said = format!("a file has {} marks at most", keep::MARKS); }
            else {
                let words = sheets.titled(from).chars().take(WORDS).collect();
                kept.marks.insert(kept.marks.partition_point(|other| other.place < from), Mark { place: from, words });
                said = format!("marked: {}", kept.marks.len());
            }
            mind::println!("[READ] {}", said.to_uppercase());
        }
        Act::Marks if kept.marks.is_empty() => said = String::from("no marks yet: M makes one"),
        Act::Marks => view.list(act, rows(kept), kept.marks.partition_point(|mark| mark.place < from)),
        Act::Contents if sheets.contents.is_empty() => said = String::from("the file has no contents of its own"),
        Act::Contents => {
            let rows = sheets.contents.iter().map(|entry| format!("{:>5}  {:3$}{}", entry.place.map_or(String::new(), |spot| format!("{}", spot.page + 1)), "", entry.title, entry.depth.min(8) * 2)).collect();
            view.list(act, rows, sheets.nearest(from).unwrap_or(0));
        }
        Act::Links => match view.links() {
            links if links.is_empty() => said = String::from("no links on this page"),
            links if links.len() == 1 => said = follow(sheets, links[0].0),
            links => view.list(act, links.into_iter().map(|one| one.1).collect(), 0),
        },
        Act::Follow(link) => said = follow(sheets, link),
        Act::Remove(row) => {
            if row < kept.marks.len() { kept.marks.remove(row); }
            if kept.marks.is_empty() { view.done(); } else { view.list(Act::Marks, rows(kept), row); }
        }
        Act::Take(row) => match view.done() {
            Some((Act::Marks, _)) => if let Some(mark) = kept.marks.get(row) { sheets.go(mark.place); },
            Some((Act::Contents, _)) => match sheets.contents.get(row).map(|entry| entry.place) { Some(Some(spot)) => sheets.go_to(spot), _ => said = String::from("leads to no page of this file") },
            Some((Act::Links, _)) => if let Some(&(link, _)) = view.links().get(row) { said = follow(sheets, link); },
            _ => {}
        },
        Act::Back => match came.pop() { Some(place) => sheets.go(place), None => said = String::from("no jump to go back from") },
        Act::Find | Act::Again | Act::Before => said = String::from("words are not looked for in PDF files yet"),
        Act::Quit | Act::Shelf | Act::Cells | Act::Fonts | Act::Charsets | Act::Lines | Act::There | Act::Password => {}
    }
    // A jump can be gone back from.
    if sheets.place() != from && matches!(act, Act::Home | Act::End | Act::Go(_) | Act::Typed | Act::Take(_) | Act::Links | Act::Follow(_)) {
        if came.len() == CAME { came.remove(0); }
        came.push(from);
    }
    said
}

// How the pages are shown now, for the foot and the log.
fn sized(sheets: &Sheets) -> String {
    let how = match sheets.zoom() { Zoom::Auto => "a size to read, ", Zoom::Width => "as wide as the screen, ", Zoom::Whole => "whole pages, ", Zoom::Percent(_) => "" };
    let said = format!("{}{} %", how, sheets.percent());
    mind::println!("[READ] PAGES: {}, TURNED BY {}", said.to_uppercase(), sheets.turn() as u32 * 90);
    said
}

fn follow(sheets: &mut Sheets, link: usize) -> String {
    match sheets.follow(link).cloned() {
        Some(Target::Spot(spot)) => { sheets.go_to(spot); String::new() }
        Some(Target::Outside(address)) => format!("leads outside the file: {}", address),
        None => String::from("leads nowhere in this file"),
    }
}

fn rows(kept: &Kept) -> Vec<String> { kept.marks.iter().map(|mark| format!("page {:>4}  {}", mark.place.chapter + 1, mark.words)).collect() }
