#![no_std]
#![no_main]
// read: a reader of texts (266-APP-0274). It shows a text a page at a time, its lines joined into paragraphs, in the
// encoding it finds, and keeps the place and the marks of each text it was given. FB2 books show their titles, emphasis,
// verse, notes, contents (266-APP-0275) and pictures (266-APP-0276), and so do EPUB books (266-APP-0278), DOCX
// documents (266-APP-0279) and those of Word 97 to 2003 (266-APP-0280). Its pages are set in fonts (266-APP-0325). Those of
// PDF files are drawn as the file has them (266-APP-0331), and their text is looked through and set anew (266-APP-0332).
extern crate alloc;

mod archive;
mod book;
#[path = "../../play/src/buttons.rs"]
mod buttons;
// Its bars of large buttons are the gallery's.
#[allow(dead_code)]
#[path = "../../gallery/src/canvas.rs"]
mod canvas;
mod compound;
mod css;
mod doc;
mod documents;
mod docx;
mod embedded;
mod epub;
mod fb2;
mod find;
mod flow;
mod fonts;
mod formats;
mod hyphen;
mod inputs;
mod keep;
mod layout;
mod leafing;
mod letters;
mod looks;
mod making;
mod numbers;
mod page;
mod pages;
mod pdf;
mod pictures;
mod reflow;
mod sheets;
mod text;
mod typeset;
mod view;
mod xhtml;

use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;
use book::{Book, Lines, Place, Target};
use inputs::Inputs;
use keep::{Kept, Mark};
use looks::Looks;
use mind::abi::BootInfo;
use mind::charset;
use mind::fs::{own, File};
use mind::input::KeyOrPointer;
use pages::Pager;
use view::{Act, Leaves, Reading, View};

// A screen of its own, and its own directory for what it keeps of each text; it only reads the user's files.
mind::request!(REQUEST_OWN, memory: 320);

/// The largest text taken: it is held whole.
const LARGEST: usize = 32 << 20;
/// The largest PDF file: scanned books are large, and nothing of one is held twice.
const LARGEST_PDF: usize = 128 << 20;
/// The place is kept when no key came for so long after a page was turned.
const KEEP_MS: usize = 2000;
/// A record of a text, at most.
const RECORD: usize = 64 * 1024;
/// Words of a mark's row.
const WORDS: usize = 48;
/// How often it is told how far a search is.
const TELL_MS: u64 = 500;
/// Places gone from, to come back to.
const CAME: usize = 100;

/// What was opened, and why nothing was.
pub enum Opened { Text(Reading), Leaves(Leaves) }
/// How a text was left.
pub enum Left { Closed, /** For the texts read before. */ Shelf, /** To be shown as another thing. */ As(Opened) }
pub enum Trouble { /** It wants a password, or another one. */ Locked, Said(String) }
impl From<String> for Trouble { fn from(why: String) -> Self { Trouble::Said(why) } }

/// A text's name without the directories.
pub fn title(path: &str) -> &str { path.rsplit(['/', ':']).next().unwrap_or(path) }

mind::entry!(main);
fn main(boot: &'static BootInfo) {
    mind::about!("read — a reader of texts and books.\nUsage: read [FILE]\nIt shows a plain text, an FB2 book (.fb2, .fb2.zip), an EPUB book without protection (.epub), a DOCX document (.docx, .docm, .dotx), one of Word 97 to 2003 (.doc, .dot) or a PDF file (.pdf) a page at a time, and next time opens it where it was left. Alone it lists the texts read before. The encoding (UTF-8, UTF-16, Windows-1251, KOI8-R, CP866) is found from the text; E chooses another. Lines the file broke at a column are joined into paragraphs; W shows them as they are.\nSpace, PgDn or → turns the page, PgUp or ← turns it back, ↑ and ↓ move by a line, Home and End go to the start and the end. / finds words, N the next and P the ones before, G goes to a part of the way in %, M marks the page, L lists the marks, C shows the contents of a book, O opens the notes, links and pictures of the page (a press on one does too), B goes back to where such a jump was made from. + and - make the letters larger and smaller, T changes the paper (cream, white, night), V shows the text in the screen's cells and back. The fonts an EPUB book brings are used, also packed as WOFF and hidden by the book's name; F sets it in the reader's own and back. S lists the texts read, Q or Esc closes.\nA PDF file shows its pages as they are, one under another: ↑ and ↓ and the wheel move them, a finger or the mouse drags them, + and - change their size, W shows them as wide as the screen, whole, or at a size to read, R turns them, ← and → turn a page or move along one wider than the screen, and G takes a page, or how far through with %. A locked file asks for its password. / finds words on its pages, scanned ones with a text beneath them too, and V sets the text of the pages anew, in letters as large as you like, and shows the pages again.\nTab, or a press on Menu or in the middle of the page, shows these as buttons; a press on the right or the left of the page turns it, one on the bar goes there.");
    let mut path = String::from(mind::process::args_str().trim());
    let windowed = mind::windowed::requested();
    let mut opened = (!path.is_empty()).then(|| open(&path, ""));
    if matches!(opened, Some(Err(Trouble::Said(_)))) && !windowed { mind::process::exit_with(1); }
    let Some(mut view) = View::open(boot, looks()) else { mind::println!("[READ] NO SCREEN"); return };
    let mut tried = false;
    loop {
        match opened.take() {
            Some(Ok((what, name))) => match match what { Opened::Text(reading) => read(&mut view, (reading, &name)), Opened::Leaves(leaves) => leafing::read(&mut view, leaves, &name) } {
                Left::Closed => break,
                Left::Shelf => {}
                Left::As(what) => { opened = Some(Ok((what, name))); continue; }
            },
            Some(Err(Trouble::Locked)) => {
                if let Some(password) = view.password(title(&path), if tried { "that is not its password" } else { "" }, &mut || next(usize::MAX)) {
                    (opened, tried) = (Some(open(&path, &password)), true);
                    continue;
                }
            }
            Some(Err(Trouble::Said(why))) => view.said = format!("{}: {}", title(&path), why),
            None => {}
        }
        let Some(chosen) = shelf(&mut view) else { break };
        (opened, path, tried) = (Some(open(&chosen, "")), chosen, false);
    }
    mind::input::pointer(false);
    mind::println!("[READ] DONE");
}

fn bytes(path: &str) -> Result<Vec<u8>, String> {
    let failed = |error| match error { mind::fs::Error::NotFound => String::from("no such file"), error => format!("cannot be read: {:?}", error) };
    let file = File::open(path).map_err(failed)?;
    let mut head = [0u8; 1024];
    let begun = file.read_at(0, &mut head).map_err(failed)?;
    let most = if pdf::file::File::is(&head[..begun]) { LARGEST_PDF } else { LARGEST };
    if file.size() > most { return Err(format!("larger than {} MB{}", most >> 20, if most == LARGEST { "; view shows it" } else { "" })); }
    let mut bytes = alloc::vec![0u8; file.size()];
    let mut done = 0;
    while done < bytes.len() {
        let got = file.read_at(done, &mut bytes[done..]).map_err(failed)?;
        if got == 0 { return Err(String::from("ends before its size")); }
        done += got;
    }
    Ok(bytes)
}

// Opens a text or a PDF file, which may want a password; what it is not opened for is said in the log.
fn open(path: &str, password: &str) -> Result<(Opened, String), Trouble> {
    let opened = opened(path, password);
    match &opened { Ok(_) => {} Err(Trouble::Locked) => mind::println!("[READ] {}: LOCKED, {}", path, if password.is_empty() { "A PASSWORD IS ASKED FOR" } else { "NOT WITH THIS PASSWORD" }), Err(Trouble::Said(why)) => mind::println!("[READ] {}: {}", path, why.to_uppercase()) }
    opened
}

fn opened(path: &str, password: &str) -> Result<(Opened, String), Trouble> {
    let bytes = bytes(path)?;
    let (size, name) = (bytes.len(), keep::name(&bytes));
    let mut kept = record(&name).unwrap_or_default();
    kept.path = String::from(path);
    if pdf::file::File::is(&bytes) { return Ok((Opened::Leaves(leafing::open(bytes, path, password, kept)?), name)); }
    let book = formats::book(bytes, kept.charset, kept.as_is, LARGEST)?;
    kept.name = book.name();
    let mut pager = Pager::new();
    pager.go(&*book, kept.place);
    let how = match book.lines() { Lines::Nothing => format!("{}, {} CHAPTERS, {} IN THE CONTENTS", book.format(), book.chapters(), book.contents().len()), lines => String::from(said_of(lines)) };
    mind::println!("[READ] OPEN {}: {} BYTES, {}, {}, {} MARKS", path, size, book.charset().name(), how, kept.marks.len());
    if book.damaged() > 0 { mind::println!("[READ] {} PLACES OF IT ARE NOT WELL FORMED", book.damaged()); }
    if !book.remark().is_empty() { mind::println!("[READ] {}", book.remark().to_uppercase()); }
    Ok((Opened::Text(Reading { title: if kept.name.is_empty() { String::from(title(path)) } else { kept.name.clone() }, book, pager, kept, hit: None, words: String::new(), flows: None }), name))
}

// What is kept of a text; a program run by its path has no directory for it.
fn record(name: &str) -> Option<Kept> {
    if !own::given() { return None; }
    let mut text = alloc::vec![0u8; RECORD];
    let size = own::read(name, &mut text).ok()?;
    match Kept::read(&text[..size]) { Ok(kept) => Some(kept), Err(_) => { mind::println!("[READ] {} IS DAMAGED AND LEFT OUT", name); None } }
}

fn records() -> Vec<(String, Kept)> {
    let mut names = Vec::new();
    let _ = own::list(|entry| if !entry.is_dir && entry.name_str().ends_with(".json") { names.push(String::from(entry.name_str())); });
    let mut all: Vec<(String, Kept)> = names.into_iter().filter_map(|name| record(&name).map(|kept| (name, kept))).collect();
    all.sort_by(|a, b| b.1.seen.cmp(&a.1.seen));
    all
}

// How pages look, as they were last set.
fn looks() -> Looks {
    let mut text = [0u8; 512];
    if !own::given() { return Looks::default(); }
    let Ok(size) = own::read(looks::FILE, &mut text) else { return Looks::default() };
    Looks::read(&text[..size]).unwrap_or_else(|_| { mind::println!("[READ] {} IS DAMAGED AND LEFT OUT", looks::FILE); Looks::default() })
}

// Whether the text is worth a record: more than a page, or marked.
fn keeps(reading: &mut Reading) -> bool {
    own::given() && (!reading.kept.marks.is_empty() || reading.pager.place() != Place::default() || reading.pager.page(&*reading.book).next.is_some())
}

fn store(reading: &mut Reading, name: &str) {
    if reading.flows.is_some() { return leafing::store_anew(reading, name); }
    if !keeps(reading) { return; }
    reading.kept.place = reading.pager.place();
    reading.kept.thousandths = reading.pager.thousandths(&*reading.book);
    record_kept(&reading.kept, name);
}

/// A text's record is written.
pub fn record_kept(kept: &Kept, name: &str) { if let Err(error) = own::write(name, kept.text().as_bytes()) { mind::println!("[READ] THE PLACE IS NOT KEPT: {:?}", error); } }

/// When a text is opened its record becomes the latest, and the oldest are left out past the most there may be.
pub fn first(kept: &mut Kept, name: &str) {
    let all = records();
    let latest = all.iter().map(|one| one.1.seen).max().unwrap_or(0);
    kept.seen = mind::rtc::unix_time().unwrap_or(0).max(latest + 1);
    for (old, _) in all.iter().filter(|one| one.0 != name).skip(keep::TEXTS - 1) { let _ = own::remove(old); }
    record_kept(kept, name);
}

/// How pages look is kept.
pub fn keep_looks(looks: &Looks) { if own::given() { if let Err(error) = own::write(looks::FILE, looks.text().as_bytes()) { mind::println!("[READ] HOW PAGES LOOK IS NOT KEPT: {:?}", error); } } }

// The text is read until it is closed, or the texts read before are asked for, or the pages it is the text of.
fn read(view: &mut View, (mut reading, name): (Reading, &str)) -> Left {
    view.title(&format!("read {}", reading.title));
    view.said = match reading.book.damaged() { 0 => String::from(reading.book.remark()), count => format!("{} places of the file are damaged: something may be missing", count) };
    view.flows = reading.flows.is_some();
    view.begin();
    let mut inputs = Inputs::default();
    let (mut came, mut shown, mut unkept) = (Vec::new(), None, false);
    view.draw(&mut reading);
    if reading.flows.is_none() && keeps(&mut reading) { first(&mut reading.kept, name); }
    loop {
        for font in reading.pager.said() { mind::println!("[READ] {}", font); }
        let place = reading.pager.place();
        if shown != Some(place) {
            unkept |= shown.is_some();
            shown = Some(place);
            let far = reading.pager.thousandths(&*reading.book);
            mind::println!("[READ] AT {}:{}, {}.{} %", place.chapter, place.at, far / 10, far % 10);
        }
        let Some(input) = inputs.next(if unkept { KEEP_MS } else { usize::MAX }, &mut || view.settle()) else {
            if unkept { store(&mut reading, name); unkept = false; } else { view.draw(&mut reading); }
            continue;
        };
        let act = match input { KeyOrPointer::Key(key) => { view.said.clear(); view.key(key) } KeyOrPointer::Pointer(p) => view.pointer(p) };
        let Some(act) = act else { if matches!(input, KeyOrPointer::Pointer(p) if p.buttons == 0 && p.wheel == 0) { view.settle(); } else { view.draw(&mut reading); } continue };
        view.said.clear();
        match act {
            Act::Quit | Act::Shelf => { store(&mut reading, name); view.title("read"); return if act == Act::Quit { Left::Closed } else { Left::Shelf }; }
            Act::Cells if reading.flows.is_some() => match leafing::paged(reading) { Ok(leaves) => return Left::As(Opened::Leaves(leaves)), Err(back) => reading = back },
            Act::Cells | Act::Larger | Act::Smaller | Act::Paper | Act::Fonts => { view.said = looked(view, act, !reading.book.fonts().is_empty()); view.begin(); }
            _ => view.said = asked(view, &mut reading, act, &mut inputs, &mut came),
        }
        if matches!(act, Act::Typed | Act::Mark | Act::Remove(_) | Act::Take(_) | Act::Lines) { store(&mut reading, name); }
        view.draw(&mut reading);
    }
}

// The page is set another way, and the next text too; what is said of it. `own`: the text brings fonts.
fn looked(view: &mut View, act: Act, own: bool) -> String {
    let looks = &mut view.looks;
    // A size or a paper is of fonts: they are shown first.
    let said = match act {
        Act::Cells => { looks.page = !looks.page; String::from(if looks.page { "set in fonts" } else { "in the screen's cells" }) }
        Act::Fonts if !own => return String::from("this text brings no fonts of its own"),
        _ if !looks.page => { looks.page = true; String::from("set in fonts") }
        Act::Fonts => { looks.own = !looks.own; String::from(if looks.own { "in the book's own fonts" } else { "in the reader's fonts" }) }
        Act::Paper => { looks.paper = (looks.paper + 1) % page::PAPERS.len(); format!("paper: {}", looks.colours().name) }
        _ => if looks.step(act == Act::Larger) { format!("letters of {} pixels", looks.size) } else { String::from(if act == Act::Larger { "there are no larger letters" } else { "there are no smaller letters" }) },
    };
    mind::println!("[READ] {}", said.to_uppercase());
    keep_looks(looks);
    said
}

// The next key or pointer event; None after `ms` without one, or when the window has another size.
fn next(ms: usize) -> Option<KeyOrPointer> {
    let until = (mind::time::monotonic_ns() / 1_000_000).saturating_add(ms as u64);
    loop {
        while let Some(input) = mind::input::read_input() {
            match input {
                mind::input::Input::Key(event) => if let Some(key) = mind::keys::Key::from_event(event.to_word()) { return Some(KeyOrPointer::Key(key)); },
                mind::input::Input::Pointer(pointer) => return Some(KeyOrPointer::Pointer(pointer)),
            }
        }
        if mind::windowed::resize_pending() || mind::time::monotonic_ns() / 1_000_000 >= until { return None; }
        mind::time::sleep(1000);
    }
}

// What a key or a press asks for is done; what is said of it.
fn asked(view: &mut View, reading: &mut Reading, act: Act, inputs: &mut Inputs, came: &mut Vec<Place>) -> String {
    let Reading { book, pager, kept, hit, words, flows, .. } = reading;
    let text = &mut **book;
    let from = pager.place();
    let mut said = String::new();
    match act {
        Act::Next => { if !pager.next(text) { said = String::from("this is the end"); } }
        Act::Previous => { pager.previous(text); }
        Act::Scroll(lines) => { pager.scroll(text, lines); }
        Act::Home => pager.go(text, Place::default()),
        Act::End => pager.end(text),
        Act::Go(thousandths) => pager.go_thousandths(text, thousandths),
        Act::Find => view.ask(act, words),
        Act::Percent => view.ask(act, ""),
        Act::Typed => match view.done() {
            Some((Act::Find, typed)) => { *words = typed; said = found((view, inputs), text, pager, hit, words, from, false); }
            Some((_, typed)) if flows.is_some() && !typed.trim().ends_with('%') => match typed.trim().parse::<usize>() {
                Ok(page) if (1..=text.chapters()).contains(&page) => pager.go(text, Place { chapter: page - 1, at: 0 }),
                _ => said = format!("a page from 1 to {} is wanted, or a number with %", text.chapters()),
            },
            Some((_, typed)) => match thousandths(&typed) { Some(to) => pager.go_thousandths(text, to), None => said = String::from("a number from 0 to 100 is wanted") },
            None => {}
        },
        Act::Again | Act::Before if words.is_empty() => view.ask(Act::Find, ""),
        Act::Again | Act::Before => {
            let back = act == Act::Before;
            // On from what was found, if it is still on the screen.
            let at = hit.filter(|hit| pager.shows(text, hit.place)).map_or(from, |hit| if back { hit.place } else { Place { at: hit.place.at + 1, ..hit.place } });
            said = found((view, inputs), text, pager, hit, words, at, back);
        }
        Act::Mark => {
            let page = pager.page(text);
            let (first, after) = (from, page.next.map(|next| Place { chapter: next.chapter, at: pager.line(text, next).map_or(0, |line| line.at) }));
            let before = kept.marks.len();
            kept.marks.retain(|mark| mark.place < first || after.is_some_and(|after| mark.place >= after));
            if kept.marks.len() < before { said = String::from("the mark is removed"); }
            else if before == keep::MARKS { said = format!("a text has {} marks at most", keep::MARKS); }
            else {
                let mark = Mark { place: from, words: first_words(text, pager) };
                kept.marks.insert(kept.marks.partition_point(|other| other.place < from), mark);
                said = format!("marked: {}", kept.marks.len());
            }
            mind::println!("[READ] {}", said.to_uppercase());
        }
        Act::Marks if kept.marks.is_empty() => said = String::from("no marks yet: M makes one"),
        Act::Marks => { let rows = rows(text, pager, kept); view.list(act, rows, kept.marks.partition_point(|mark| mark.place < from)); }
        Act::Charsets => view.list(act, charset::ALL.iter().map(|charset| String::from(charset.name())).collect(), charset::ALL.iter().position(|&charset| charset == text.charset()).unwrap_or(0)),
        Act::Contents if text.contents().is_empty() => said = String::from(if text.lines() == Lines::Nothing { "the book has no contents" } else { "a plain text has no contents" }),
        Act::Contents => view.list(act, contents(text), text.contents().partition_point(|entry| entry.place <= from).saturating_sub(1)),
        Act::Links => match view.links() {
            links if links.is_empty() => said = String::from("no notes or links on this page"),
            links if links.len() == 1 => said = follow(view, text, pager, links[0].0),
            links => {
                let rows = links.iter().map(|(link, words)| {
                    let Target::Note(blocks, _) = text.follow(*link) else { return words.clone() };
                    // The note may begin with its number too.
                    let note = blocks.iter().map(|block| block.text.as_str()).collect::<Vec<_>>().join(" ");
                    format!("{}  {}", words, note.strip_prefix(words.as_str()).unwrap_or(&note).trim_start().chars().take(WORDS).collect::<String>())
                }).collect();
                view.list(act, rows, 0);
            }
        },
        Act::Follow(link) => said = follow(view, text, pager, link),
        Act::There => if let Some(place) = view.noted() { pager.go(text, place); },
        Act::Remove(row) => {
            if row < kept.marks.len() { kept.marks.remove(row); }
            if kept.marks.is_empty() { view.done(); } else { let rows = rows(text, pager, kept); view.list(Act::Marks, rows, row); }
        }
        Act::Take(row) => match view.done() {
            Some((Act::Marks, _)) => if let Some(mark) = kept.marks.get(row) { pager.go(text, mark.place); },
            Some((Act::Contents, _)) => match text.entry(row) { Some(place) => pager.go(text, place), None => said = String::from("leads to no page of this file") },
            Some((Act::Links, _)) => if let Some(&(link, _)) = view.links().get(row) { said = follow(view, text, pager, link); },
            Some(_) => { kept.charset = charset::ALL.get(row).copied(); again(text, pager, kept, hit); said = format!("read as {}", text.charset().name()); }
            None => {}
        },
        Act::Lines if text.lines() == Lines::Nothing => said = String::from("a book has paragraphs of its own"),
        Act::Lines => {
            kept.as_is = !kept.as_is;
            again(text, pager, kept, hit);
            said = String::from(match text.lines() { Lines::AsIs => "lines as the file has them", Lines::Joined => "lines joined into paragraphs", _ => "the file has a paragraph a line" });
        }
        Act::Back => match came.pop() { Some(place) => pager.go(text, place), None => said = String::from("no jump to go back from") },
        // The last ones are of PDF files.
        Act::Quit | Act::Shelf | Act::Cells | Act::Larger | Act::Smaller | Act::Paper | Act::Fonts | Act::Password | Act::Whole | Act::Turn | Act::Side(_) | Act::Pan(..) | Act::Slide(_) => {}
    }
    // A jump can be gone back from.
    if pager.place() != from && matches!(act, Act::Home | Act::End | Act::Go(_) | Act::Typed | Act::Again | Act::Before | Act::Take(_) | Act::Links | Act::Follow(_) | Act::There) {
        if came.len() == CAME { came.remove(0); }
        came.push(from);
    }
    said
}

// The text taken apart again, in another encoding or with its lines another way; what was found has moved.
fn again(text: &mut dyn Book, pager: &mut Pager, kept: &Kept, hit: &mut Option<find::Hit>) {
    text.again(kept.charset, kept.as_is);
    *hit = None;
    pager.set(text, pager.setting());
    mind::println!("[READ] AGAIN: {}, {}", text.charset().name(), said_of(text.lines()));
}

// What became of a file's lines, for the log.
fn said_of(lines: Lines) -> &'static str { match lines { Lines::Joined => "LINES JOINED", Lines::Nothing => "A BOOK", _ => "LINES AS THEY ARE" } }

// A link of the page is followed: a note is shown over it, a place gone to; what is outside the book is only named.
fn follow(view: &mut View, text: &dyn Book, pager: &mut Pager, link: usize) -> String {
    match text.follow(link) {
        Target::Note(blocks, place) => { mind::println!("[READ] A NOTE AT {}:{}", place.chapter, place.at); view.note(blocks, place); String::new() }
        Target::Place(place) => { pager.go(text, place); String::new() }
        Target::Outside(address) => format!("leads outside the book: {}", address),
        Target::Picture => match text.picture(link).as_deref().and_then(mind::picture::size) { Some((_, size)) if size.0 > 0 && size.1 > 0 => { view.look(link, size); String::new() } _ => String::from("the picture is neither a JPEG, a PNG nor a BMP") },
        Target::Nowhere => String::from("leads nowhere in this book"),
    }
}

// The contents' rows: how far through the book each begins, its chapter's start being near enough, and its title.
fn contents(text: &dyn Book) -> Vec<String> {
    let mut far: Vec<u64> = (0..text.chapters()).scan(0u64, |sum, chapter| { let before = *sum; *sum += text.weight(chapter) as u64; Some(before) }).collect();
    let total = far.last().map_or(0, |last| last + text.weight(text.chapters() - 1) as u64).max(1);
    for one in &mut far { *one = *one * 1000 / total; }
    text.contents().iter().map(|entry| {
        let far = far.get(entry.place.chapter).copied().unwrap_or(1000);
        format!("{}  {:3$}{}", text.called(entry.place, far as usize), "", entry.title, entry.depth.min(8) * 2)
    }).collect()
}

/// Tells how far a search is, twice a second, and whether it is to go on: Esc or a press stops it.
pub fn looks_on(view: &mut View, inputs: &mut Inputs, told: &mut u64, chapter: usize, count: usize) -> bool {
    if inputs.stopped(&mut || view.settle()) { mind::println!("[READ] STOPPED AT {} OF {}", chapter + 1, count); return false; }
    let now = mind::time::monotonic_ns() / 1_000_000;
    if now >= *told + TELL_MS { view.tell(&format!("looking: {} of {}. Esc or a press stops it", chapter + 1, count)); *told = now; }
    true
}

fn found((view, inputs): (&mut View, &mut Inputs), text: &dyn Book, pager: &mut Pager, hit: &mut Option<find::Hit>, words: &str, from: Place, back: bool) -> String {
    let mut told = mind::time::monotonic_ns() / 1_000_000;
    let (new, round) = match find::find_while(text, words, from, back, &mut |chapter| looks_on(view, inputs, &mut told, chapter, text.chapters())) {
        Ok(Some(found)) => found,
        Err(_) => return String::from("stopped"),
        Ok(None) => {
            *hit = None;
            mind::println!("[READ] NOT FOUND");
            return if words.trim().is_empty() { String::new() } else { format!("not found: {}", words.trim()) };
        }
    };
    *hit = Some(new);
    pager.show(text, new.place);
    mind::println!("[READ] FOUND AT {}:{}{}", new.place.chapter, new.place.at, if round { ", ROUND THE END" } else { "" });
    String::from(gone_round(round, back))
}
pub fn gone_round(round: bool, back: bool) -> &'static str { match (round, back) { (false, _) => "", (true, false) => "found from the beginning on", (true, true) => "found from the end back" } }

/// A number of percent, with a tenth or without, in thousandths.
pub fn thousandths(text: &str) -> Option<usize> {
    let text = text.trim().trim_end_matches('%').trim_end();
    let (whole, tenth) = text.split_once(['.', ',']).unwrap_or((text, "0"));
    let part: usize = if tenth.len() == 1 { tenth.parse().ok()? } else { return None };
    whole.parse::<usize>().ok().map(|whole| whole.saturating_mul(10).saturating_add(part)).filter(|&to| to <= 1000)
}

// What the page begins with, for a mark.
fn first_words(text: &dyn Book, pager: &mut Pager) -> String {
    let page = pager.page(text);
    let mut words = String::new();
    for &spot in page.columns.iter().flatten().take(3) {
        let Some(line) = pager.line(text, spot) else { break };
        if !words.is_empty() && !words.ends_with(' ') && !line.hyphen { words.push(' '); }
        words.extend(pager.chapter(text, spot.chapter).shown(&line).map(|(_, ch)| ch));
        if words.chars().count() >= WORDS { break; }
    }
    if words.trim().is_empty() { words = String::from("a picture"); }
    words.chars().take(WORDS).collect()
}

fn rows(text: &dyn Book, pager: &mut Pager, kept: &Kept) -> Vec<String> {
    kept.marks.iter().map(|mark| {
        let length = if mark.place.chapter < text.chapters() { pager.chapter(text, mark.place.chapter).length } else { 0 };
        let far = book::thousandths(text, mark.place, length);
        format!("{}  {}", text.called(mark.place, far), mark.words)
    }).collect()
}

// The texts read before; the one to read, or none when it is closed.
fn shelf(view: &mut View) -> Option<String> {
    view.title("read");
    let mut all = records();
    mind::println!("[READ] {} TEXTS READ BEFORE", all.len());
    loop {
        let kept: Vec<Kept> = all.iter().map(|one| one.1.clone()).collect();
        view.draw_shelf(&kept);
        let act = loop {
            match next(usize::MAX) {
                Some(KeyOrPointer::Key(key)) => { let act = view.shelf_key(key, kept.len()); if act.is_none() { view.draw_shelf(&kept); } else { break act; } }
                Some(KeyOrPointer::Pointer(p)) => { let act = view.shelf_pointer(p, kept.len()); if act.is_some() { break act; } if p.wheel != 0 { view.draw_shelf(&kept); } else { view.settle(); } }
                None => view.draw_shelf(&kept),
            }
        };
        view.said.clear();
        match act {
            Some(Act::Take(row)) => return all.get(row).map(|one| one.1.path.clone()),
            Some(Act::Remove(row)) if row < all.len() => {
                let (name, one) = all.remove(row);
                match own::remove(&name) { Ok(()) => mind::println!("[READ] FORGOTTEN: {}", one.path), Err(error) => view.said = format!("not removed: {:?}", error) }
            }
            _ => return None,
        }
    }
}
