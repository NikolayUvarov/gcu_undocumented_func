//! Reading a PDF file (266-APP-0331): it is opened, its pages are shown, and what the keys and the pointer ask for is done;
//! and the way from its pages to their text set anew and back (266-APP-0332).
use crate::book::Place;
use crate::find;
use crate::inputs::Inputs;
use crate::keep::{self, Kept, Mark};
use crate::page;
use crate::pages::Pager;
use crate::pdf::file::Refused;
use crate::pdf::pages::{Document, Target};
use crate::reflow::{Reflowed, Whole};
use crate::sheets::{titled, Sheets, Zoom, LINE};
use crate::view::{Act, Leaves, Reading, View};
use crate::{first, gone_round, keep_looks, looks_on, record_kept, thousandths, Left, Opened, Trouble, CAME, KEEP_MS, WORDS};
use alloc::boxed::Box;
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;
use mind::fs::own;
use mind::input::KeyOrPointer;

/// The pages whose text is read, and places of the text with those of the pages they were made from.
pub struct Flows { leaves: Leaves, pairs: Vec<(Place, Place)> }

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
    Ok(Leaves { title, sheets, kept, missing: Vec::new(), words: String::new(), hit: None })
}

// Whether the file is worth a record.
fn keeps(leaves: &Leaves) -> bool { own::given() && (!leaves.kept.marks.is_empty() || leaves.sheets.count() > 1) }

fn store(leaves: &mut Leaves, name: &str) {
    if !keeps(leaves) { return; }
    let Leaves { sheets, kept, .. } = leaves;
    (kept.place, kept.thousandths, kept.zoom, kept.turn) = (sheets.place(), sheets.thousandths(), sheets.zoom().name(), sheets.turn());
    record_kept(kept, name);
}

// The text of the pages set anew, from what is on the screen on; the pages and why, if there is none.
fn anew(view: &mut View, inputs: &mut Inputs, mut leaves: Leaves) -> Result<Reading, (Leaves, String)> {
    let texts = leaves.sheets.texts.clone();
    leaves.kept.anew = false;
    let ((from, _), count) = (leaves.sheets.below(), leaves.sheets.count());
    let mut told = mind::time::monotonic_ns() / 1_000_000;
    // Pages before and after a text may be pictures alone.
    let mut found = None;
    for page in (from..count).chain((0..from).rev()) {
        if !looks_on(view, inputs, &mut told, page, count) { return Err((leaves, String::from("stopped"))); }
        if texts.has(page) { found = Some(page); break; }
    }
    let Some(page) = found else { mind::println!("[READ] NO PAGE HAS A TEXT"); return Err((leaves, String::from("no page has a text: they are pictures alone"))) };
    let place = if page == from { let (page, below) = leaves.sheets.below(); texts.anew(page, &below) } else { texts.anew(page, &|_| true) };
    let mut pairs = alloc::vec![(place, leaves.sheets.place())];
    let mut kept = leaves.kept.clone();
    for mark in &mut kept.marks { let was = mark.place; mark.place = texts.anew(was.chapter, &|area| leaves.sheets.is_below(was, area)); pairs.push((mark.place, was)); }
    kept.marks.sort_by_key(|mark| mark.place);
    let book = Reflowed::new(texts, &leaves.sheets.contents);
    let mut pager = Pager::new();
    pager.go(&book, place);
    mind::println!("[READ] THE TEXT OF THE PAGES SET ANEW, FROM PAGE {} ON", place.chapter + 1);
    Ok(Reading { title: leaves.title.clone(), book: Box::new(book), pager, kept, hit: None, words: leaves.words.clone(), flows: Some(Box::new(Flows { leaves, pairs })) })
}

// The pages are where the text of them is read, and have its marks.
fn settle(reading: &mut Reading) {
    let Some(flows) = &mut reading.flows else { return };
    let Flows { leaves, pairs } = &mut **flows;
    let sheets = &mut leaves.sheets;
    let of = |sheets: &crate::sheets::Sheets, place: Place| pairs.iter().find(|pair| pair.0 == place).map_or_else(|| { let (page, area) = sheets.texts.stands(place); sheets.place_of(page, area) }, |pair| pair.1);
    let place = of(sheets, reading.pager.place());
    leaves.kept.marks = reading.kept.marks.iter().map(|mark| Mark { place: of(sheets, mark.place), words: mark.words.clone() }).collect();
    leaves.kept.marks.sort_by_key(|mark| mark.place);
    sheets.go(place);
    (leaves.kept.anew, leaves.words) = (true, reading.words.clone());
}

/// What is kept of the file is written while its text is read.
pub fn store_anew(reading: &mut Reading, name: &str) { settle(reading); if let Some(flows) = &mut reading.flows { store(&mut flows.leaves, name); } }

/// The pages of the text that was read, where it was.
pub fn paged(mut reading: Reading) -> Result<Leaves, Reading> {
    settle(&mut reading);
    let Some(flows) = reading.flows.take() else { return Err(reading) };
    let mut leaves = flows.leaves;
    (leaves.kept.anew, leaves.kept.place) = (false, leaves.sheets.place());
    mind::println!("[READ] THE PAGES AGAIN");
    Ok(leaves)
}

/// The file is read until it is closed, or the texts read before are asked for, or its text set anew.
pub fn read(view: &mut View, mut leaves: Leaves, name: &str) -> Left {
    view.title(&format!("read {}", leaves.title));
    view.leaf();
    view.said.clear();
    let mut inputs = Inputs::default();
    let (mut came, mut shown, mut unkept) = (Vec::new(), None, false);
    let mut place = Some(leaves.kept.place);
    loop {
        view.fit(&mut leaves);
        // Where it was left is gone to once the size of the screen is known.
        if let Some(place) = place.take() {
            leaves.sheets.go(place);
            if keeps(&leaves) { first(&mut leaves.kept, name); }
            if leaves.kept.anew { match anew(view, &mut inputs, leaves) { Ok(reading) => return Left::As(Opened::Text(reading)), Err((back, why)) => (leaves, view.said) = (back, why) } }
        }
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
                if matches!(act, Act::Quit | Act::Shelf) { store(&mut leaves, name); view.title("read"); return if act == Act::Quit { Left::Closed } else { Left::Shelf }; }
                if act == Act::Cells {
                    match anew(view, &mut inputs, leaves) { Ok(reading) => return Left::As(Opened::Text(reading)), Err((back, why)) => (leaves, view.said) = (back, why) }
                } else { view.said = asked(view, &mut leaves, act, &mut inputs, &mut came); }
                if matches!(act, Act::Typed | Act::Mark | Act::Remove(_) | Act::Take(_) | Act::Larger | Act::Smaller | Act::Whole | Act::Turn) { store(&mut leaves, name); }
            }
            next = inputs.pop();
        }
    }
}

// What a key or a press asks for is done; what is said of it.
fn asked(view: &mut View, leaves: &mut Leaves, act: Act, inputs: &mut Inputs, came: &mut Vec<Place>) -> String {
    let from = leaves.sheets.place();
    let typed = if act == Act::Typed { view.done() } else { None };
    if let Some((Act::Find, words)) = &typed { leaves.words = words.clone(); }
    let looks = matches!(act, Act::Again | Act::Before) && !leaves.words.is_empty();
    let sought = (looks || matches!(typed, Some((Act::Find, _)))).then(|| found(view, leaves, inputs, looks, act == Act::Before));
    let Leaves { sheets, kept, .. } = leaves;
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
        _ if sought.is_some() => said = sought.unwrap_or_default(),
        Act::Find | Act::Again | Act::Before => view.ask(Act::Find, &leaves.words),
        Act::Typed => if let Some((_, typed)) = typed {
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
                let (page, below) = sheets.below();
                let mut words = sheets.texts.words(sheets.texts.place(page, &below), WORDS);
                if words.is_empty() { words = sheets.titled(from).chars().take(WORDS).collect(); }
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
        Act::Quit | Act::Shelf | Act::Cells | Act::Fonts | Act::Charsets | Act::Lines | Act::There | Act::Password => {}
    }
    // A jump can be gone back from.
    if sheets.place() != from && matches!(act, Act::Home | Act::End | Act::Go(_) | Act::Typed | Act::Again | Act::Before | Act::Take(_) | Act::Links | Act::Follow(_)) {
        if came.len() == CAME { came.remove(0); }
        came.push(from);
    }
    said
}

// Looks for the words on from what was found, if that is still on the screen and `on`, or from what is on it.
fn found(view: &mut View, leaves: &mut Leaves, inputs: &mut Inputs, on: bool, back: bool) -> String {
    let (texts, count) = (leaves.sheets.texts.clone(), leaves.sheets.count());
    let last = leaves.hit.filter(|_| on && leaves.sheets.hit.as_ref().is_some_and(|(page, areas)| leaves.sheets.sees(*page, areas)));
    let from = match last {
        Some(place) => if back { place } else { Place { at: place.at + 1, ..place } },
        None => { let (page, below) = leaves.sheets.below(); texts.place(page, &below) }
    };
    let mut told = mind::time::monotonic_ns() / 1_000_000;
    let (hit, round) = match find::find_while(&Whole(&texts), &leaves.words, from, back, &mut |page| looks_on(view, inputs, &mut told, page, count)) {
        Ok(Some(found)) => found,
        Err(_) => return String::from("stopped"),
        Ok(None) => {
            (leaves.hit, leaves.sheets.hit) = (None, None);
            mind::println!("[READ] NOT FOUND");
            return if leaves.words.trim().is_empty() { String::new() } else if texts.is_none() { String::from("no page has a text: they are pictures alone") } else { format!("not found: {}", leaves.words.trim()) };
        }
    };
    let (page, areas) = (hit.place.chapter, texts.boxes(hit.place.chapter, hit.block, hit.from, hit.to));
    leaves.sheets.show(page, &areas);
    (leaves.hit, leaves.sheets.hit) = (Some(hit.place), Some((page, areas)));
    mind::println!("[READ] FOUND ON PAGE {}:{}{}", page + 1, hit.place.at, if round { ", ROUND THE END" } else { "" });
    String::from(gone_round(round, back))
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
