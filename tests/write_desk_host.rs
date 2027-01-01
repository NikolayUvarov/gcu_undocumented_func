//! Host tests of `write`'s sheets on the screen (write/src/desk, 258-APP-0344): the pages are those of the PDF file however
//! they are asked for and whatever was changed, a cursor stands where a press finds it, and moves go over all of the text.
//! Run: rustc --edition=2021 -O -C debug-assertions=on --test tests/write_desk_host.rs -o <out> && <out>
#![allow(dead_code)]
extern crate alloc;
extern crate self as mind;

#[path = "../common/font16.rs"]
mod font16;
#[path = "../libmind/src/mime.rs"]
mod mime;
#[path = "../libmind/src/bmp.rs"]
mod bmp;
#[allow(dead_code)]
#[path = "../libmind/src/gif.rs"]
mod gif;
#[path = "../libmind/src/webp.rs"]
mod webp;
#[path = "../libmind/src/vp8.rs"]
mod vp8;
#[path = "../libmind/src/vp8_tables.rs"]
mod vp8_tables;
#[path = "../libmind/src/vp8l.rs"]
mod vp8l;
#[path = "../libmind/src/breaking.rs"]
mod breaking;
#[path = "../libmind/src/cff.rs"]
mod cff;
#[path = "../libmind/src/charset.rs"]
mod charset;
#[path = "../libmind/src/css.rs"]
mod css;
#[path = "../libmind/src/deflate.rs"]
mod deflate;
#[path = "../libmind/src/exif.rs"]
mod exif;
#[path = "../libmind/src/faces.rs"]
mod faces;
#[path = "../libmind/src/html.rs"]
mod html;
#[path = "../libmind/src/hyphen.rs"]
mod hyphen;
#[path = "../libmind/src/inflate.rs"]
mod inflate;
#[path = "../libmind/src/jpeg.rs"]
mod jpeg;
#[path = "../libmind/src/jpegdec.rs"]
mod jpegdec;
#[path = "../libmind/src/letters.rs"]
mod letters;
#[path = "../libmind/src/md5.rs"]
mod md5;
#[path = "../libmind/src/numbers.rs"]
mod numbers;
#[path = "../libmind/src/metafile/mod.rs"]
mod metafile;
#[path = "metafile_files.rs"]
mod metafile_files;
#[path = "../libmind/src/opentype.rs"]
mod opentype;
#[path = "../libmind/src/outline.rs"]
mod outline;
#[path = "../libmind/src/package.rs"]
mod package;
#[path = "../libmind/src/path.rs"]
mod path;
#[path = "../libmind/src/picture.rs"]
mod picture;
#[path = "../libmind/src/png.rs"]
mod png;
#[path = "../libmind/src/raster.rs"]
mod raster;
#[path = "../libmind/src/sha256.rs"]
mod sha256;
#[path = "../libmind/src/shape.rs"]
mod shape;
#[path = "../libmind/src/spell.rs"]
mod spell;
#[path = "../libmind/src/xml.rs"]
mod xml;
#[path = "../libmind/src/zip.rs"]
mod zip;
#[path = "../libmind/src/voice"]
mod voice { pub mod math; }
#[path = "../write/src/attributes.rs"]
mod attributes;
#[path = "../write/src/blocks.rs"]
mod blocks;
#[path = "../write/src/changes.rs"]
mod changes;
#[path = "../write/src/recording.rs"]
mod recording;
#[path = "../write/src/clip.rs"]
mod clip;
#[path = "../write/src/comments.rs"]
mod comments;
#[path = "../write/src/containers.rs"]
mod containers;
#[path = "../write/src/paper.rs"]
mod paper;
#[path = "../write/src/contents.rs"]
mod contents;
#[path = "../write/src/series.rs"]
mod series;
#[path = "../write/src/ends.rs"]
mod ends;
#[path = "../write/src/stops.rs"]
mod stops;
#[path = "../write/src/styles.rs"]
mod styles;
#[path = "../write/src/usual.rs"]
mod usual;
#[path = "../write/src/doc.rs"]
mod doc;
#[path = "../write/src/dots.rs"]
mod dots;
#[path = "../write/src/pictures.rs"]
mod pictures;
#[path = "../write/src/editing.rs"]
mod editing;
#[path = "../write/src/elsewhere.rs"]
mod elsewhere;
#[path = "../write/src/files.rs"]
mod files;
#[path = "../write/src/web/mod.rs"]
mod web;
#[path = "../write/src/headings.rs"]
mod headings;
#[path = "../write/src/signs.rs"]
mod signs;
#[path = "../write/src/refers.rs"]
mod refers;
#[path = "../write/src/hypertext.rs"]
mod hypertext;
#[path = "../write/src/inline.rs"]
mod inline;
#[path = "../write/src/layers.rs"]
mod layers;
#[path = "../write/src/packed.rs"]
mod packed;
#[path = "../write/src/settled.rs"]
mod settled;
#[path = "../write/src/pose.rs"]
mod pose;
#[path = "../write/src/site.rs"]
mod site;
#[path = "../write/src/spelling.rs"]
mod spelling;
#[path = "../write/src/tables.rs"]
mod tables;
#[path = "../write/src/boxes.rs"]
mod boxes;
#[path = "../write/src/figure.rs"]
mod figure;
#[path = "../write/src/sheets.rs"]
mod sheets;
#[path = "../write/src/walls.rs"]
mod walls;
#[path = "../write/src/wire.rs"]
mod wire;
#[path = "../write/src/writing.rs"]
mod writing;
#[path = "../write/src/desk/mod.rs"]
mod desk;
#[path = "../write/src/docx/mod.rs"]
mod docx;
#[path = "../write/src/odt/mod.rs"]
mod odt;
#[path = "../write/src/office/mod.rs"]
mod office;
#[path = "../write/src/pages/mod.rs"]
mod pages;
#[path = "../write/src/pdf/mod.rs"]
mod pdf;
#[path = "write_acts.rs"]
mod acts;
#[path = "write_random.rs"]
mod random;

use std::collections::BTreeMap;
use desk::spots::Part;
use desk::drawing::{DAY, NIGHT};
use desk::{Desk, Zoom};
use editing::{Editor, Place};
use pages::flow::{Piece, What};
use pages::paging::{Page, Pager};
use pages::{Setting, Sheet, POINT};
use doc::Document;
use paper::Paper;
use random::Dice;
use mind::faces::Dots;

fn nothing(_: &str, _: usize) -> Option<Vec<u8>> { None }
/// So many random documents, those of MIND_ROUNDS, or those of MIND_SEED: one, or from one to another, such as 5-90.
fn seeds(usual: u64) -> std::ops::RangeInclusive<u64> {
    let Ok(seed) = std::env::var("MIND_SEED") else { return 1..=random::rounds(usual) };
    let (from, to) = seed.split_once('-').unwrap_or((&seed, &seed));
    from.parse().unwrap()..=to.parse().unwrap()
}
fn read(from: &str, most: usize) -> Option<Vec<u8>> { std::fs::read(from).ok().map(|mut bytes| { bytes.truncate(most); bytes }) }

/// The dots of a desk of this size.
fn drawn(desk: &mut Desk, editor: &Editor, size: (usize, usize), paper: desk::drawing::Paper) -> Vec<u32> { marked(desk, editor, size, paper, None) }
fn marked(desk: &mut Desk, editor: &Editor, (width, height): (usize, usize), paper: desk::drawing::Paper, words: Option<&mut spelling::Spelling>) -> Vec<u32> {
    let mut dots = vec![0; width * height];
    desk.fit(editor, (width, height));
    desk.draw(editor, &mut Dots { dots: &mut dots, width, height }, paper, true, words, &desk::Talks::default());
    dots
}
fn saved(path: &str, dots: &[u32], width: usize) {
    let mut out = format!("P6\n{width} {}\n255\n", dots.len() / width).into_bytes();
    for dot in dots { out.extend_from_slice(&dot.to_be_bytes()[1..]); }
    std::fs::write(path, out).unwrap();
}

/// A picture of a document: MIND_FILE, MIND_TO, MIND_SIZE=1024x768, MIND_ZOOM, MIND_PART=0..100, MIND_AT=paragraph,at,
/// MIND_TOO=paragraph,at (selected from there), MIND_NIGHT.
#[test]
#[ignore]
fn shown() {
    let var = |name: &str| std::env::var(name).ok();
    let path = var("MIND_FILE").unwrap();
    let bytes = std::fs::read(&path).unwrap();
    let (mut document, _) = files::read(&bytes).unwrap();
    if package::is(&bytes) { document.source.package = bytes; }
    let two = |text: String, by: char| { let (a, b) = text.split_once(by).unwrap(); (a.parse::<usize>().unwrap(), b.parse::<usize>().unwrap()) };
    let size = two(var("MIND_SIZE").unwrap_or("1024x768".into()), 'x');
    let mut editor = Editor::new(document);
    let dir = path.rsplit_once('/').map_or("", |(dir, _)| dir);
    let mut desk = Desk::new(&editor, read, dir.into());
    match var("MIND_ZOOM").as_deref() { None => {} Some("wide") => desk.zoom = Zoom::Wide, Some("whole") => desk.zoom = Zoom::Whole, Some(of) => desk.zoom = Zoom::Of(of.parse().unwrap()) }
    if let Some(at) = var("MIND_AT") { let (paragraph, at) = two(at, ','); editor.go(Place { paragraph, at }, false); }
    if let Some(at) = var("MIND_TOO") { let (paragraph, at) = two(at, ','); editor.go(Place { paragraph, at }, true); }
    desk.fit(&editor, size);
    if let Some(part) = var("MIND_PART") { desk.part(&editor, part.parse().unwrap(), 100); }
    let start = std::time::Instant::now();
    let dots = marked(&mut desk, &editor, size, if var("MIND_NIGHT").is_some() { NIGHT } else { DAY }, Some(&mut spelling::Spelling::default()));
    println!("{}%, page {:?}, drawn in {:?}", desk.percent(), desk.number(&editor), start.elapsed());
    saved(&var("MIND_TO").unwrap(), &dots, size.0);
}

/// A page with one of each thing there is, on the desk that `write` has on a screen of 1280 by 800; its picture is beside it in the
/// tree, and `write_desk_check` compares the screen with that too (258-APP-0374).
fn page_of_everything() -> Vec<u32> {
    let dir = "tests/data/write";
    let editor = Editor::new(files::read(&std::fs::read(format!("{dir}/page.md")).unwrap()).unwrap().0);
    let mut desk = Desk::new(&editor, read, dir.into());
    desk.fit(&editor, PAGE);
    while desk.works(&editor).is_some() {}
    let dots = marked(&mut desk, &editor, PAGE, DAY, Some(&mut spelling::Spelling::default()));
    assert_eq!((desk.percent(), desk.number(&editor)), (100, (Some(1), Some(1))));
    dots
}
const PAGE: (usize, usize) = (1272, 736);
#[test]
fn a_page_is_as_its_picture() {
    let (mut kept, dots) = (Vec::new(), page_of_everything());
    let size = png::decode(&std::fs::read("tests/data/write/page.png").unwrap(), 0, 1 << 20, &mut |_, row| kept.extend(row.iter().map(|dot| dot & 0xff_ff_ff))).unwrap();
    assert_eq!(size, PAGE);
    let others: Vec<(usize, usize)> = (0..dots.len()).filter(|&at| dots[at] != kept[at]).map(|at| (at % PAGE.0, at / PAGE.0)).collect();
    let side = |of: fn(&(usize, usize)) -> usize| (others.iter().map(of).min().unwrap_or(0), others.iter().map(of).max().unwrap_or(0));
    assert!(others.is_empty(), "{} dots are others, x {:?}, y {:?}. If that is meant: `page_drawn_anew` with MIND_TO, a look at it, and in its place", others.len(), side(|dot| dot.0), side(|dot| dot.1));
}
/// That picture made anew: MIND_TO.
#[test]
#[ignore]
fn page_drawn_anew() {
    let mut rows = Vec::new();
    for (y, row) in page_of_everything().chunks(PAGE.0).enumerate() { rows.push(0); for dot in row { rows.extend_from_slice(&dot.to_be_bytes()[1..]); } assert_eq!(rows.len(), (y + 1) * (PAGE.0 * 3 + 1)); }
    let (mut packed, mut file) = (vec![0x78, 0x9c], b"\x89PNG\r\n\x1a\n".to_vec());
    let mut deflate = deflate::Deflate::new();
    deflate.write(&rows, &mut packed);
    deflate.finish(&mut packed);
    let (low, high) = rows.iter().fold((1u32, 0u32), |(low, high), &byte| { let low = (low + byte as u32) % 65_521; (low, (high + low) % 65_521) });
    packed.extend_from_slice(&(high << 16 | low).to_be_bytes());
    let head = [&(PAGE.0 as u32).to_be_bytes()[..], &(PAGE.1 as u32).to_be_bytes(), &[8, 2, 0, 0, 0]].concat();
    for (kind, data) in [(b"IHDR", &head), (b"IDAT", &packed), (b"IEND", &Vec::new())] {
        file.extend_from_slice(&(data.len() as u32).to_be_bytes());
        let named = [&kind[..], data].concat();
        file.extend_from_slice(&named);
        file.extend_from_slice(&zip::crc32_update(0, &named).to_be_bytes());
    }
    std::fs::write(std::env::var("MIND_TO").unwrap(), file).unwrap();
}

/// Paper so small that a few words take several sheets.
const SMALL: Paper = Paper { wide: 917, high: 600, margins: [85, 88, 85, 106], ends: crate::paper::ENDS };

/// All that is on a page, in words.
fn said(page: &Page) -> String {
    fn of(out: &mut String, (y, piece): &(i32, Piece), depth: usize) {
        out.push_str(&format!("\n{:depth$}{y}+{} {:?} {:?}", "", piece.high, piece.sides, piece.signs));
        if let Some(round) = &piece.round { out.push_str(&format!(" {round:?}")); }
        match &piece.what {
            What::Space | What::Page | What::Column => {}
            What::Edge(above) => out.push_str(if *above { " edge above" } else { " edge below" }),
            What::Rule { nth, x, wide } => out.push_str(&format!(" rule {nth} {x} {wide}")),
            What::Line { text, nth, x } => { let line = &text.lines[*nth]; out.push_str(&format!(" {} {x}+{} {} {} {:?}", text.paragraph, line.x, line.wide, line.up, text.chars[line.from..line.to].iter().collect::<String>())); }
            What::Rows(band) => for cell in &band.cells { out.push_str(&format!("\n{:depth$} cell {:?} {} {}", "", band.span(cell), cell.x, cell.wide)); for (y, piece) in cell.placed() { one(out, y, piece, depth + 2); } },
        }
    }
    fn one(out: &mut String, y: i32, piece: &Piece, depth: usize) { of(out, &(y, piece.clone()), depth) }
    let mut out = format!("page {} {:?} {:?}", page.number, page.strips, page.bars);
    for (what, puts) in [("", &page.pieces), ("\nnotes", &page.notes)] { out.push_str(what); for put in puts { out.push_str(&format!("\n{} {} {}", put.strip, put.x, put.again)); one(&mut out, put.y, &put.piece, 1); } }
    for (y, piece) in &page.ends { one(&mut out, *y, piece, 1); }
    out
}
/// The head and the foot of a page.
fn ends_said(page: &Page) -> String { said(&Page { ends: page.ends.clone(), ..Page::default() }) }
fn editor(seed: u64) -> Editor { on_small(random::any(seed)) }
fn on_small(mut document: Document) -> Editor { document.paper = SMALL; Editor::new(document) }
/// The sheet of a page by its number.
fn sheet(desk: &mut Desk, editor: &Editor, page: usize) -> Sheet { desk.with(&editor.document, |desk, set| desk.leaf(page, set).unwrap().page.sheet) }

fn desk(editor: &Editor) -> Desk { Desk::new(editor, nothing, String::new()) }

/// The pages made in one go, as the PDF file has them.
fn pages_of(editor: &Editor) -> Vec<(String, String)> {
    let none = |_: &str| None;
    let mut fonts = faces::Fonts::new();
    let set = Setting::new(&editor.document, &none).roomed(&mut fonts);
    let (mut pager, mut all) = (Pager::new(&set), Vec::new());
    while let Some(page) = pager.next(&set, &mut fonts) { all.push(page); }
    let count = all.len();
    let begins: Vec<Vec<pages::paging::Begins>> = all.iter().map(|page| page.begins(&set)).collect();
    let folios: Vec<Option<ends::Folio>> = all.iter().map(|page| page.known()).collect();
    let set = Setting { leads: pages::paging::leads(&set, begins.iter().zip(folios)), ..set };
    all.into_iter().map(|page| { let page = page.dressed(&set, Some(count), &mut fonts); (said(&page), ends_said(&page)) }).collect()
}

/// However the document was changed and whichever pages were asked for before, they are those made in one go.
#[test]
fn pages_after_changes_are_those_made_anew() {
    for seed in seeds(300) {
        let mut dice = Dice(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1);
        let mut editor = editor(seed);
        let mut desk = desk(&editor);
        let (mut clip, mut log) = (None, Vec::new());
        for step in 0..14 {
            match dice.roll(8) { 0 => { editor.undo(false); log.push("undo"); } 1 => { editor.undo(true); log.push("redo"); } _ => log.push(acts::acts(&mut dice, &mut editor, &mut clip)) }
            // Some changes come between two looks at it.
            if dice.roll(3) == 0 { continue; }
            desk.follow = dice.roll(2) == 0;
            desk.fit(&editor, (300, 100 + dice.roll(400)));
            for _ in 0..dice.roll(4) { desk.works(&editor); }
            for _ in 0..dice.roll(3) { let nth = dice.roll(desk.main.count() + 2); desk.with(&editor.document, |desk, set| desk.leaf(nth, set).is_some()); }
            if dice.roll(3) > 0 { continue; }
            let wanted = pages_of(&editor);
            let mut nths: Vec<usize> = (0..wanted.len() + 1).collect();
            for at in 0..nths.len() { let other = dice.roll(nths.len()); nths.swap(at, other); }
            // How many pages there are is said in the text itself once they are counted.
            let (counts, lists) = (ends::Ends::new(&editor.document), contents::Contents::new(&editor.document).any());
            for nth in nths {
                let found = desk.with(&editor.document, |desk, set| desk.main.leaf(nth, set, &mut desk.fonts).map(|leaf| said(&leaf.page)));
                if counts.within && counts.counts || lists || !refers::paged(&editor.document).is_empty() { assert_eq!(found.is_some(), nth < wanted.len()); } else { assert_eq!(found.as_ref(), wanted.get(nth).map(|page| &page.0), "seed {seed}, step {step}, page {nth}: {log:?}"); }
            }
            assert!(desk.main.complete && desk.main.count() == wanted.len());
            // Now that they are counted the heads and feet are as they stay.
            for (nth, page) in wanted.iter().enumerate() { assert_eq!(desk.with(&editor.document, |desk, set| { let leaf = desk.main.leaf(nth, set, &mut desk.fonts).unwrap(); (said(&leaf.page), ends_said(&leaf.page)) }), *page, "seed {seed}, step {step}, page {nth}: {log:?}"); }
        }
    }
}

/// Each line of the text and of the notes is on the pages once, in its place among those of its paragraph. The head of a
/// table that only lacked the room below its words was put on two of them, and the notes it names were too (seed 150450).
#[test]
fn each_line_is_on_the_pages_once() {
    for seed in seeds(1500).chain([150450]) {
        let editor = editor(seed);
        let mut desk = desk(&editor);
        let mut lines: std::collections::BTreeMap<usize, (usize, usize)> = Default::default();
        desk.with(&editor.document, |desk, set| {
            let mut nth = 0;
            while let Some(leaf) = desk.main.leaf(nth, set, &mut desk.fonts) {
                for spot in leaf.spots.iter().filter(|spot| !spot.part.end()) {
                    let (line, of) = spot.line.as_ref().map_or((0, 1), |(text, line)| (*line, text.lines.len()));
                    let next = lines.entry(spot.paragraph).or_insert((0, of));
                    assert_eq!((line, of), *next, "seed {seed}, page {nth}: a line of the paragraph {}", spot.paragraph);
                    next.0 += 1;
                }
                nth += 1;
            }
        });
        for (paragraph, (seen, of)) in lines { assert_eq!(seen, of, "seed {seed}: lines of the paragraph {paragraph}"); }
        for place in places(&editor) { assert!(desk.with(&editor.document, |desk, set| desk.caret(set, place)).is_some(), "seed {seed}: {place:?} is on no page"); }
    }
}

/// The places of the text that are on pages, in their order.
fn places(editor: &Editor) -> Vec<Place> {
    let none = |_: &str| None;
    let set = Setting::new(&editor.document, &none);
    let shown = |nth: usize| !pages::flow::unseen(&editor.document.paragraphs[nth]) && !set.is_note(nth) && ends::of(&editor.document.paragraphs[nth]).is_none();
    (0..editor.document.paragraphs.len()).filter(|&nth| shown(nth)).flat_map(|paragraph| {
        let text = editor.document.paragraphs[paragraph].text();
        let mut at = Some(0);
        std::iter::from_fn(move || { let now = at?; at = (now < text.len()).then(|| editing::after(text, now)); Some(Place { paragraph, at: now }) })
    }).collect()
}

/// A press where the cursor stands puts it there again, and it goes along its line as the text does.
#[test]
fn a_cursor_is_where_a_press_puts_it() {
    for seed in seeds(400) {
        let editor = editor(seed);
        let mut desk = desk(&editor);
        desk.with(&editor.document, |desk, set| {
            let mut last: Option<(Place, usize, usize, i32)> = None;
            for place in places(&editor) {
                let of = || format!("seed {seed}, {place:?} of {:?}", editor.document.paragraphs[place.paragraph].text());
                let (page, nth) = desk.reach(set, place).unwrap_or_else(|| panic!("no line: {}", of()));
                let leaf = desk.main.leaf(page, set, &mut desk.fonts).unwrap();
                let spot = &leaf.spots[nth];
                assert_eq!((spot.paragraph, spot.covers(place.at)), (place.paragraph, true), "{}", of());
                let caret = spot.caret(place.at, &mut desk.fonts);
                assert!(caret.x >= spot.x && caret.top < caret.bottom, "{caret:?}: {}", of());
                // There, or where nothing is between them: at a line's end, among signs that are drawn over one another.
                let found = spot.place(caret.x, &mut desk.fonts);
                assert!(found == place || spot.covers(found.at) && (spot.caret(found.at, &mut desk.fonts).x - caret.x).abs() <= 8 || found == spot.last(), "{found:?} for {caret:?}: {}", of());
                if let Some((before, _, _, x)) = last.filter(|last| (last.0.paragraph, last.1, last.2) == (place.paragraph, page, nth)) { assert!(caret.x >= x, "{} after {before:?}: {}", caret.x, of()); }
                last = Some((place, page, nth, caret.x));
                // The ends of its line are on it.
                let ends = (spot.first(), spot.last());
                assert!(ends.0 <= place && ends.0 <= ends.1 && spot.covers(ends.0.at) && spot.covers(ends.1.at), "{ends:?}: {}", of());
            }
        });
    }
}

/// Moves by lines and by screens go over all of the document and come back, and the cursor stays on the screen.
#[test]
fn moves_go_over_all_lines() {
    for seed in seeds(400).chain([182242, 192657]) {
        let mut editor = editor(seed);
        let mut desk = desk(&editor);
        let all = places(&editor);
        let (Some(&first), Some(&last)) = (all.first(), all.last()) else { continue };
        let size = (320, 60 + seed as usize % 300);
        let lines = desk.with(&editor.document, |desk, set| { while desk.main.more(set, &mut desk.fonts) {} (0..desk.main.count()).map(|nth| desk.leaf(nth, set).unwrap().spots.len()).sum::<usize>() });
        for by_screens in [false, true] {
            editor.go(first, false);
            for down in [true, false] {
                let mut steps = 0;
                loop {
                    desk.follow = true;
                    desk.fit(&editor, size);
                    let cursor = editor.cursor();
                    // The middle of it, or its top if it is as high as most of the screen.
                    // What is outside its sheet, in a cell higher than a page or a box there, comes as near as the pages go.
                    let seen = desk.with(&editor.document, |desk, set| desk.caret(set, cursor)).map(|(page, caret)| {
                        if caret.top >= sheet(&mut desk, &editor, page).height { return 0; }
                        let [top, bottom] = [caret.top, caret.bottom].map(|y| desk.down(page) as i32 + desk.scale.px(y));
                        if bottom - top > size.1 as i32 / 2 { top } else { (top + bottom) / 2 }
                    });
                    assert!(seen.is_some_and(|y| (0..size.1 as i32).contains(&y)), "seed {seed}: {cursor:?} is seen at {seen:?}");
                    let next = if by_screens { desk.turned(&editor, down) } else { desk.along(&editor, down) };
                    if next == cursor { break; }
                    editor.go(next, false);
                    steps += 1;
                    assert!(steps <= lines + 2, "seed {seed}: {steps} steps over {lines} lines, down {down}, now at {next:?}");
                }
                // On the first or the last line, notes being after all.
                let (cursor, end) = (editor.cursor(), if down { last } else { first });
                let same = desk.with(&editor.document, |desk, set| { if set.is_note(cursor.paragraph) { return down; } let (a, b) = (desk.reach(set, cursor), desk.reach(set, end)); let page = |at: Option<(usize, usize)>| at.map(|at| at.0); if down { page(a) >= page(b) } else { page(a) <= page(b) } });
                assert!(same, "seed {seed}: ended at {cursor:?}, not {end:?}, down {down}, by screens {by_screens}");
            }
        }
    }
}

/// What a random document is: MIND_SEED.
#[test]
#[ignore]
fn seeded() {
    let editor = editor(std::env::var("MIND_SEED").unwrap().parse().unwrap());
    println!("{}", random::all(&editor.document).join("\n"));
    println!("{}", pages_of(&editor).into_iter().map(|page| page.0 + &page.1).collect::<Vec<_>>().join("\n"));
}

/// Where the boxes and the lines of a random document's pages stand: MIND_SEED.
#[test]
#[ignore]
fn framed() {
    let editor = editor(std::env::var("MIND_SEED").unwrap().parse().unwrap());
    let mut desk = desk(&editor);
    desk.with(&editor.document, |desk, set| {
        for (id, one) in set.boxes.iter() { println!("box {id} {one:?}"); }
        for nth in 0.. {
            let Some(leaf) = desk.main.leaf(nth, set, &mut desk.fonts) else { break };
            for one in &leaf.framed { println!("page {nth} box {} at {:?} {:?}", one.thing, one.place, one.frame); }
            for spot in &leaf.spots { println!("page {nth} line of {} {:?} x {} y {} from {} to {}", spot.paragraph, spot.part, spot.x, spot.y, spot.from, spot.to); }
        }
    });
}

/// The way down over a random document and up again: MIND_SEED, MIND_SCREENS.
#[test]
#[ignore]
fn walked() {
    let mut editor = editor(std::env::var("MIND_SEED").unwrap().parse().unwrap());
    let mut desk = desk(&editor);
    editor.go(places(&editor)[0], false);
    for down in [true, false] {
        for _ in 0..200 {
            desk.follow = true;
            desk.fit(&editor, (320, 60 + std::env::var("MIND_SEED").unwrap().parse::<usize>().unwrap() % 300));
            let cursor = editor.cursor();
            let line = desk.with(&editor.document, |desk, set| { let (page, nth) = desk.reach(set, cursor)?; let leaf = desk.leaf(page, set)?; let spot = &leaf.spots[nth]; Some(format!("page {page} spot {nth} y {} x {}..{} {:?} {:?}..{:?}", spot.y, spot.from, spot.to, spot.part, spot.first(), spot.last())) });
            println!("{cursor:?} {line:?} {:?}", desk.top);
            let next = if std::env::var("MIND_SCREENS").is_ok() { desk.turned(&editor, down) } else { desk.along(&editor, down) };
            if next == cursor { println!("ended"); break; }
            editor.go(next, false);
        }
    }
}

/// A document of so many paragraphs, with a table, a list, notes and headings here and there.
fn long(count: usize) -> doc::Document {
    let mut text = String::new();
    for nth in 0..count {
        text.push_str(&match nth % 40 {
            7 => format!("# Part {nth}\n\n"),
            13 => format!("| Name | Price |\n|---|---|\n{}\n", (0..12).map(|row| format!("| Thing {row} | {nth} |\n")).collect::<String>()),
            21 => format!("1. one of {nth}\n2. two\n3. three\n\n"),
            30 => format!("Named here[^n{nth}] once.\n\n[^n{nth}]: The note of {nth}, of some words.\n\n"),
            _ => format!("Paragraph {nth} has some words, so that it takes a line or two of a page.\n\n"),
        });
    }
    files::read(text.as_bytes()).unwrap().0
}
/// The first line that is seen, and how far down it is.
fn top_line(desk: &mut Desk, editor: &Editor) -> (Place, i32) { let (desk::Held::Place(place), y) = desk.with(&editor.document, |desk, set| desk.held(set).unwrap()) else { panic!("a line of a list") }; (place, y) }

/// A far place is seen before the pages up to it are made, and stays where it is on the screen once they are.
#[test]
fn far_places_are_seen_at_once() {
    let mut editor = on_small(long(3000));
    let mut desk = desk(&editor);
    let size = (360, 300);
    let all = pages_of(&editor).len();
    assert!(all > 800, "{all}");
    desk.fit(&editor, size);
    assert_eq!(desk.number(&editor), (Some(1), None));
    let made = desk.main.count();
    // The document's end, some way up and down, and a change there.
    for (nth, place) in [editor.end(), Place { paragraph: editor.document.paragraphs.len() / 2, at: 3 }].into_iter().enumerate() {
        editor.go(place, false);
        desk.follow = true;
        desk.fit(&editor, size);
        assert!(desk.near.is_some() && desk.main.count() <= made + 80, "{}", desk.main.count());
        assert_eq!(desk.number(&editor), (None, None));
        for _ in 0..200 { let was = editor.cursor(); let next = desk.along(&editor, nth == 1); assert_ne!(next, was); editor.go(next, false); desk.fit(&editor, size); }
        acts::types(&mut editor, "New words").unwrap();
        desk.fit(&editor, size);
        // Up over the first of the pages begun there.
        let origin = desk.near.as_ref().unwrap().origin;
        let mut steps = 0;
        while desk.near.as_ref().is_some_and(|near| near.origin == origin) { assert!(desk.scroll(&editor, -200)); steps += 1; assert!(steps < 2000); }
        let (before, y) = top_line(&mut desk, &editor);
        assert!(before.paragraph <= origin && (0..size.1 as i32).contains(&y), "{before:?} at {y}, {origin}");
    }
    // While pages are made the screen stands.
    let was = top_line(&mut desk, &editor);
    let dots = drawn(&mut desk, &editor, size, DAY);
    let mut steps = 0;
    while let Some(other) = desk.works(&editor) {
        steps += 1;
        if other { let now = top_line(&mut desk, &editor); assert_eq!(now, was); assert!(desk.near.is_none()); }
        assert!(steps < 2 * all);
    }
    assert!(desk.near.is_none() && desk.main.complete);
    let count = pages_of(&editor).len();
    assert_eq!(desk.number(&editor).1, Some(count));
    // The pages may be parted elsewhere now; the line that was first is where it was.
    assert_eq!(top_line(&mut desk, &editor), was);
    assert_ne!(dots, vec![0; dots.len()]);
    // So many states are kept, and any page is made from one of them.
    for nth in [count - 1, 0, count / 2, count / 3] { let set = pages_of(&editor)[nth].0.clone(); assert_eq!(desk.with(&editor.document, |desk, own| said(&desk.leaf(nth, own).unwrap().page)), set); }
}

/// Any size, zoom, wheel, press and change: the screen is drawn, the cursor is on it when it is followed, and a press on a
/// letter is that letter's place.
#[test]
fn anything_is_done_to_a_desk() {
    for seed in seeds(300) {
        let mut dice = Dice(seed.wrapping_mul(0xA24B_AED4_963E_E407) | 1);
        let mut editor = if dice.roll(3) == 0 { on_small(long(60 + dice.roll(600))) } else { editor(seed) };
        if dice.roll(4) == 0 { editor.document.paper = Paper::default(); }
        let mut desk = desk(&editor);
        let (mut clip, mut size, mut words) = (None, (400, 300), spelling::Spelling::default());
        for step in 0..12 {
            match dice.roll(9) {
                0 => size = (1 + dice.roll(900), 1 + dice.roll(500)),
                1 => desk.zoom = *dice.one(&[Zoom::Text, Zoom::Wide, Zoom::Whole, Zoom::Of(25), Zoom::Of(170), Zoom::Of(400)]),
                2 => desk.zoomed(dice.roll(2) == 0),
                3 => { let by = dice.roll(4000) as i32 - 2000; desk.scroll(&editor, by); }
                4 => desk.part(&editor, dice.roll(101), 100),
                5 => { let (x, y) = (dice.roll(size.0 + 40) as i32 - 20, dice.roll(size.1 + 40) as i32 - 20); if let Some(place) = desk.place(&editor, x, y, None) { editor.go(place, dice.roll(2) == 0); desk.follow = true; } desk.box_at(&editor, x, y); desk.picture_at(&editor, x, y); }
                6 => { let next = match dice.roll(4) { 0 => desk.along(&editor, true), 1 => desk.along(&editor, false), 2 => desk.turned(&editor, dice.roll(2) == 0), _ => desk.edge(&editor, dice.roll(2) == 0) }; editor.go(next, dice.roll(2) == 0); desk.follow = true; }
                7 => { for _ in 0..dice.roll(40) { if desk.works(&editor).is_none() { break; } } }
                _ => { acts::acts(&mut dice, &mut editor, &mut clip); desk.follow = true; }
            }
            let dots = marked(&mut desk, &editor, size, if seed % 2 == 0 { NIGHT } else { DAY }, (seed % 4 != 0).then_some(&mut words));
            assert_eq!(dots.len(), size.0 * size.1);
            if !desk.follow || size.0 < 60 || size.1 < 60 { continue; }
            let cursor = editor.cursor();
            // A column can be narrower than what is before the text in it: that is over the next one then.
            let shown = desk.with(&editor.document, |desk, set| {
                let (page, caret) = desk.caret(set, Desk::seen_place(set.document, cursor))?; let seen = desk.seen(set).into_iter().find(|seen| seen.nth == page)?; Some((seen.x + desk.scale.px(caret.x), seen.y + desk.scale.px((caret.top + caret.bottom) / 2), caret, !seen.leaf.spots.iter().any(|spot| spot.paragraph == cursor.paragraph && spot.covers(cursor.at) && caret.x >= spot.to), (0..seen.leaf.page.sheet.height).contains(&((caret.top + caret.bottom) / 2)) && seen.leaf.framed_at(caret.x, (caret.top + caret.bottom) / 2).map(|one| one.thing) == boxes::of(&set.document.paragraphs[cursor.paragraph]), seen.leaf.page.sheet))
            });
            // Where a box lies over the place, or the place is outside its own one or outside the sheet, a press finds the other.
            // Between a letter and its mark a press puts it before both.
            let within = editor.document.paragraphs[cursor.paragraph].text()[cursor.at..].chars().next().is_some_and(shape::mark);
            let Some((x, y, caret, held, clear, own)) = shown else {
                // A note that nothing names is on no page, and what goes over the end of its sheet is not seen.
                assert!(desk.with(&editor.document, |desk, set| desk.caret(set, Desk::seen_place(set.document, cursor)).is_none_or(|(page, caret)| caret.top >= desk.leaf(page, set).unwrap().page.sheet.height)), "seed {seed} step {step}: the cursor is not seen");
                continue;
            };
            let high = desk.scale.px(caret.bottom - caret.top);
            let on = (0..=own.width).contains(&caret.x) && caret.top < own.height;
            assert!(!on || (-1..=size.0 as i32).contains(&x) && (0..size.1 as i32).contains(&y) || high > size.1 as i32 / 2, "seed {seed} step {step}: the cursor at {x}, {y} of {size:?}");
            let place = desk.place(&editor, x, y, None).unwrap();
            let other = desk.with(&editor.document, |desk, set| desk.caret(set, place)).unwrap();
            assert!(!clear || (desk.scale.px(other.1.x) - desk.scale.px(caret.x)).abs() <= 1 + desk.scale.px(2 * POINT) || !held || within || !(0..size.1 as i32).contains(&y), "seed {seed} step {step}: {place:?} pressed for {cursor:?} at {x}, {y} of {size:?}, {:?} and {caret:?}, {:?}, {} %", other.1, desk.top, desk.percent());
        }
    }
}

/// A picture of 200 × 100 dots, all of one colour, but the first eighth of its lines.
fn plain(from: &str, most: usize) -> Option<Vec<u8>> {
    if from != "docs/p.bmp" { return None; }
    let (width, height) = (200u32, 100u32);
    let mut out = b"BM".to_vec();
    for part in [54 + width * height * 3, 0, 54, 40, width, height] { out.extend_from_slice(&part.to_le_bytes()); }
    out.extend_from_slice(&[1, 0, 24, 0]);
    out.extend_from_slice(&[0; 24]);
    // Lines go from the last to the first, colours blue, green, red.
    for row in (0..height).rev() { for _ in 0..width { out.extend_from_slice(if row < 13 { &[0, 160, 0] } else { &[30, 20, 200] }); } }
    out.truncate(most);
    Some(out)
}

/// A picture is drawn, selected by a press on it and given another size by one of its corners.
#[test]
fn pictures_are_drawn_and_sized() {
    let (red, green) = (0xC8141E, 0x00A000);
    let document = files::read(b"---\nwrite: 2\n---\n\nBefore.\n\n![words](p.bmp){width=50%}\n\nAfter it. ![none](q.bmp)\n").unwrap().0;
    let mut editor = Editor::new(document);
    let mut desk = Desk::new(&editor, plain, "docs".into());
    let size = (900, 700);
    for zoom in [Zoom::Of(100), Zoom::Of(50), Zoom::Of(200), Zoom::Wide] {
        desk.zoom = zoom;
        editor.go(Place { paragraph: 0, at: 0 }, false);
        desk.follow = true;
        let dots = drawn(&mut desk, &editor, size, DAY);
        let of = |colour: u32| dots.iter().enumerate().filter(|(_, dot)| **dot == colour).map(|(nth, _)| (nth % size.0, nth / size.0)).collect::<Vec<_>>();
        let (body, head) = (of(red), of(green));
        assert!(!body.is_empty() && !head.is_empty(), "{zoom:?}");
        let (left, right) = (body.iter().map(|at| at.0).min().unwrap(), body.iter().map(|at| at.0).max().unwrap());
        let (top, bottom) = (head.iter().map(|at| at.1).min().unwrap(), body.iter().map(|at| at.1).max().unwrap());
        // Half as wide as the text, half as high as that.
        let wide = desk.scale.px(Sheet::of(&editor.document.paper).wide()) as usize / 2;
        assert!((right - left + 1).abs_diff(wide) <= 2 && (bottom - top + 1).abs_diff(wide / 2) <= 2, "{zoom:?}: {left}..{right} {top}..{bottom} for {wide}");
        // A press on it.
        assert_eq!(desk.picture_at(&editor, left as i32 - 4, top as i32 + 4), None);
        let place = desk.picture_at(&editor, (left + right) as i32 / 2, (top + bottom) as i32 / 2).unwrap();
        assert_eq!(place, Place { paragraph: 1, at: 0 });
        assert_eq!(desk.handle(&editor, right as i32, bottom as i32).map(|_| ()), None);
        editor.go(place, false);
        editor.go(Place { at: 3, ..place }, true);
        assert!(desk.chosen(&editor).is_some());
        assert_eq!(desk.handle(&editor, (left + right) as i32 / 2, bottom as i32).map(|_| ()), None);
        for (x, y, first) in [(left, top, true), (left, bottom, true), (right, top, false), (right, bottom, false)] {
            let (chosen, left) = desk.handle(&editor, x as i32 + 3, y as i32 - 3).unwrap();
            assert_eq!(left, first);
            assert_eq!(desk.sized(&chosen, 0, left), 50);
            // A fifth of the text's width to the outside, and far to each side.
            let by = desk.scale.px(Sheet::of(&editor.document.paper).wide()) / 5 * if left { -1 } else { 1 };
            assert!(desk.sized(&chosen, by, left).abs_diff(70) <= 1);
            assert_eq!((desk.sized(&chosen, by * 90, left), desk.sized(&chosen, -by * 90, left)), (100, 1));
        }
        // The handles are seen, and a frame of the size it is being given.
        let before = dots;
        let after = drawn(&mut desk, &editor, size, DAY);
        assert_ne!(before[top * size.0 + left - 4], after[top * size.0 + left - 4]);
        desk.sizing = Some([desk.scale.back(wide as i32 / 2), desk.scale.back((bottom - top) as i32 / 2)]);
        assert_ne!(after, drawn(&mut desk, &editor, size, DAY));
        desk.sizing = None;
        assert_eq!(after, drawn(&mut desk, &editor, size, DAY));
    }
    // Of a picture that is not there its words are seen, and it is one place.
    let after = editor.document.paragraphs[2].text().len();
    editor.go(Place { paragraph: 2, at: after - 3 }, false);
    editor.go(Place { paragraph: 2, at: after }, true);
    assert!(desk.chosen(&editor).is_none());
}

/// The pages of a document with what is on them, its pictures 200 dots wide and `high`.
fn leaves(document: &Document, high: u32, fonts: &mut faces::Fonts) -> Vec<desk::spots::Leaf> {
    let size = |_: &str| Some((200, high));
    let set = Setting::new(document, &size).roomed(fonts);
    let (mut pager, mut all) = (Pager::new(&set), Vec::new());
    while let Some(page) = pager.next(&set, fonts) { all.push(desk::spots::Leaf::new(&set, page.dressed(&set, None, fonts))); }
    all
}
/// Where the words of a line are and what they are, from the sheet's corner on, if it has some.
fn words_at(spot: &desk::spots::Spot, fonts: &mut faces::Fonts) -> Option<([i32; 4], String)> {
    let (text, nth) = spot.line.as_ref()?;
    let line = &text.lines[*nth];
    let words: String = text.chars[line.from..line.to].iter().collect();
    let (y, high) = spot.ground();
    let (from, to) = (Place { paragraph: spot.paragraph, at: spot.first().at }, Place { paragraph: spot.paragraph, at: usize::MAX });
    let (left, right) = spot.selected(from, to, fonts)?;
    (!words.trim().is_empty()).then_some(([left, y, right - left, high], words))
}
/// Which of a page's pictures and boxes take room from the words, where they are, whether at an edge or in the middle, and among what.
fn aside_at(leaf: &desk::spots::Leaf, fonts: &mut faces::Fonts) -> Vec<([i32; 4], bool, Part)> {
    leaf.spots.iter().flat_map(|spot| {
        spot.pictures(fonts).into_iter().filter(|(shown, _, _)| shown.takes()).map(|(shown, _, place)| (place, !matches!(shown.site, Some(site::Site { across: site::Across::At(_), .. } | site::Site { down: site::Down::Lower(..0), .. })), spot.part)).collect::<Vec<_>>()
    }).collect()
}

/// A metafile is drawn as large as it is shown: its edges are as sharp in any size.
#[test]
fn metafiles_are_sharp_in_any_size() {
    let (red, green) = (0xC8_141E, 0x00_A000);
    fn load(from: &str, most: usize) -> Option<Vec<u8>> {
        let mut all = metafile_files::Wmf::new();
        if from == "docs/q.wmf" { all.pen(0, 0, 100, 0).say(0x214, &[500, 0]).say(0x213, &[500, 2000]); } else { all.pen(0, 5, 0, 0).brush(1, 0xC8_141E).say(0x41B, &[1000, 2000, 0, 0]).brush(2, 0x00_A000).say(0x418, &[900, 1900, 100, 100]); }
        ["docs/p.wmf", "docs/q.wmf"].contains(&from).then(|| { let mut file = all.file(); file.truncate(most); file })
    }
    let mut editor = Editor::new(files::read(b"---\nwrite: 2\n---\n\nBefore.\n\n![words](p.wmf){width=50%}\n").unwrap().0);
    let mut desk = Desk::new(&editor, load, "docs".into());
    let size = (900, 700);
    for zoom in [Zoom::Of(50), Zoom::Of(100), Zoom::Of(200)] {
        desk.zoom = zoom;
        editor.go(Place { paragraph: 0, at: 0 }, false);
        desk.follow = true;
        let dots = drawn(&mut desk, &editor, size, DAY);
        let count = |of: &dyn Fn(u32) -> bool| dots.iter().filter(|dot| of(**dot)).count();
        let wide = (desk.scale.px(Sheet::of(&editor.document.paper).wide()) / 2) as usize;
        let (red, green) = (count(&|dot| dot == red), count(&|dot| dot == green));
        // An ellipse of nine tenths of its width and eight of its height; the dots at its edge are of both, and few.
        let whole = wide * wide / 2;
        assert!((green * 1000 / whole).abs_diff(565) < 25 && (red * 1000 / whole).abs_diff(435) < 25, "{zoom:?}: {red} {green} of {whole}");
        assert!(whole - red - green < wide * 5, "{zoom:?}: {red} {green} of {whole}");
    }
    // Black lines are for white paper: it is there at night too, a tenth of it under the line.
    let editor = Editor::new(files::read(b"---\nwrite: 2\n---\n\n![a line](q.wmf){width=50%}\n").unwrap().0);
    let mut desk = Desk::new(&editor, load, "docs".into());
    let dots = drawn(&mut desk, &editor, size, NIGHT);
    let whole = (desk.scale.px(Sheet::of(&editor.document.paper).wide()) / 2).pow(2) as usize / 2;
    let (white, black) = (dots.iter().filter(|dot| **dot == 0xFF_FFFF).count(), dots.iter().filter(|dot| **dot == 0).count());
    assert!((white * 100 / whole).abs_diff(90) < 3 && (black * 100 / whole).abs_diff(10) < 3, "{white} {black} of {whole}");
}

/// Words, pictures, boxes and the lines of tables are nowhere over a picture or a box at an edge of the text, and none of those is
/// outside the text; the same holds among the words of a box.
#[test]
fn nothing_lies_over_a_picture_at_an_edge() {
    let mut fonts = faces::Fonts::new();
    let (mut seen, mut beside) = (0, 0);
    for seed in seeds(400) {
        let mut document = random::any(seed);
        // On a sheet of the usual size the heads and feet have pictures as well.
        document.paper = if seed / 3 % 2 == 0 { SMALL } else { paper::Paper { wide: 2159, high: 2794, margins: [214; 4], ends: [125; 2] } };
        for leaf in leaves(&document, [40, 100, 300][seed as usize % 3], &mut fonts) {
            let sheet = leaf.page.sheet;
            // The pictures of one paragraph may be more than a page has room for.
            if leaf.page.pieces.iter().chain(&leaf.page.notes).any(|put| put.piece.needs() > leaf.page.high) { continue; }
            // One is 12 points wide at least, in a cell that is narrower as well.
            let all: Vec<_> = aside_at(&leaf, &mut fonts).into_iter().filter(|(place, ..)| place[2] > 12 * POINT).collect();
            let among = |a: Part, b: Part| a == b || !a.boxed() && !b.boxed();
            // One whose place somebody chose may reach into the margin, where a head is.
            let beyond = |held: bool, a: Part, b: Part| !held && a.end() != b.end();
            let over = |a: &[i32; 4], b: &[i32; 4], by: i32| a[0] + by < b[0] + b[2] && b[0] + by < a[0] + a[2] && a[1] + by < b[1] + b[3] && b[1] + by < a[1] + a[3];
            for (nth, (one, held, part)) in all.iter().enumerate() {
                seen += 1;
                // Tables may be set out of the text by themselves, and a picture may be wider than the text.
                let cell = leaf.spots.iter().any(|spot| document.paragraphs[spot.paragraph].within.iter().any(|frame| matches!(frame, doc::Frame::Cell(_))) && spot.pictures(&mut fonts).iter().any(|(_, _, place)| place == one));
                assert!(cell || !held || part.boxed() || one[2] > sheet.wide() || one[0] >= sheet.left && one[0] + one[2] <= sheet.width - sheet.right, "seed {seed}: {one:?} is outside");
                assert!(all[..nth].iter().all(|(other, too, its)| !among(*part, *its) || beyond(*held && *too, *part, *its) || !over(one, other, 0)), "seed {seed}: {all:?}");
                // In a cell without any room it begins at the line itself.
                for border in leaf.borders.iter().filter(|border| among(*part, border.part) && !beyond(*held, *part, border.part)) { assert!(border.x == one[0] || !over(one, &[border.x, border.y, 1, border.high], 0), "seed {seed}: {one:?} on the line of a table at {}, {}+{}", border.x, border.y, border.high); }
            }
            for spot in &leaf.spots {
                // What an italic letter leans over its room is no fault.
                let Some((words, text)) = words_at(spot, &mut fonts) else { continue };
                for (one, _, _) in all.iter().filter(|(_, held, part)| among(*part, spot.part) && !beyond(*held, *part, spot.part)) {
                    assert!(!over(&words, one, POINT), "seed {seed}: {text:?} at {words:?} over {one:?}");
                    beside += usize::from(words[1] < one[1] + one[3] && one[1] < words[1] + words[3]);
                }
            }
        }
    }
    assert!(seen > 100 && beside > 100, "{seen} pictures, {beside} lines beside them");
}

/// Where words, pictures and tables go when a picture stands at an edge (258-APP-0371).
#[test]
fn words_stand_beside_a_picture() {
    let mut fonts = faces::Fonts::new();
    let many = "words of a text that goes on ".repeat(12);
    let of = |body: &str| { let mut document = files::read(format!("---\nwrite: 2\n---\n\n{body}\n").as_bytes()).unwrap().0; document.paper = Paper { wide: 1800, high: 2400, margins: [200; 4], ends: crate::paper::ENDS }; document };
    // Each line of the first page: whose, from where to where, how far down; and its pictures.
    let mut lines = |body: &str, high: u32| {
        let document = of(body);
        let leaf = leaves(&document, high, &mut fonts).remove(0);
        let all: Vec<(usize, [i32; 4])> = leaf.spots.iter().filter_map(|spot| words_at(spot, &mut fonts).map(|(place, _)| (spot.paragraph, place))).collect();
        (all, aside_at(&leaf, &mut fonts).into_iter().map(|(place, ..)| place).collect::<Vec<_>>(), leaf.borders.iter().map(|border| border.y).min())
    };
    let sheet = Sheet::of(&of("a").paper);
    let (left, wide) = (sheet.left, sheet.wide());
    let right = left + wide;
    for side in ["left", "right"] {
        // 40 hundredths wide, half as high: its lines and the next paragraph's are beside it, and below it have all the room.
        let (all, pictures, _) = lines(&format!("![a](p.png){{width=40% align={side}}}{}\n\n{many}\n\n{many}", "a few words first ".repeat(8)), 100);
        let [x, y, w, h] = pictures[0];
        assert_eq!((pictures.len(), w, h), (1, wide * 40 / 100, wide * 40 / 100 / 2));
        assert_eq!((x, y), (if side == "left" { left } else { right - w }, sheet.top));
        type Lines = Vec<(usize, [i32; 4])>;
        let (beside, below): (Lines, Lines) = all.iter().copied().partition(|(_, place)| place[1] < y + h);
        assert!(beside.iter().any(|line| line.0 == all[0].0 + 1) && below.len() > 3, "{all:?}");
        for (_, place) in &beside { if side == "left" { assert_eq!(place[0], x + w + pages::text::GAP); } else { assert!(place[0] == left && place[0] + place[2] <= x - pages::text::GAP + POINT, "{place:?}"); } }
        assert!(below.iter().all(|(_, place)| place[0] == left) && below.iter().any(|(_, place)| place[2] > wide * 8 / 10));
        // Words spread over their lines are beside it as others, though their spaces are narrower there than written (258-APP-0374).
        for first in 1..12 {
            let (all, pictures, _) = lines(&format!("{{align=justify}}\n![a](p.png){{width=40% align={side}}}{}{many}", "a bit ".repeat(first)), 100);
            let within: Vec<_> = all.iter().filter(|(_, place)| place[1] < pictures[0][1] + pictures[0][3]).collect();
            assert!(all[0].1[1] < pictures[0][1] + POINT * 4 && within.len() > 3 && within.iter().all(|(_, place)| place[2] <= wide - w - pages::text::GAP + POINT), "{first} at the {side}: {all:?} {pictures:?}");
        }
    }
    // The first line is as high as the picture's top, one that is too wide for words beside it has them below, and so has one whose
    // rest is too narrow.
    let (all, pictures, _) = lines(&format!("![a](p.png){{width=90% align=left}}{many}"), 20);
    assert!(all[0].1[1] >= pictures[0][1] + pictures[0][3] && all[0].1[0] == left, "{all:?} {pictures:?}");
    // Two at both edges have the words between them, two at one stand one below the other.
    let (all, pictures, _) = lines(&format!("![a](p.png){{width=25% align=left}}![b](p.png){{width=25% align=right}}{many}"), 100);
    assert!(pictures[0][1] == pictures[1][1] && all[0].1[0] == left + pictures[0][2] + pages::text::GAP && all[0].1[0] + all[0].1[2] <= pictures[1][0]);
    let (_, pictures, _) = lines(&format!("![a](p.png){{width=25% align=left}}![b](p.png){{width=30% align=left}}{many}"), 100);
    assert_eq!((pictures[0][0], pictures[1][0], pictures[1][1]), (left, left, pictures[0][1] + pictures[0][3] + pages::text::BELOW));
    // A table, a line across, code and a page's end are below it, however short its own words are.
    for (what, begins) in [("a | b\n--|--\n1 | 2", "table"), ("***\n\nafter", "rule"), ("```\ncode\n```", "code"), ("{page-break}\nnext", "page")] {
        let (all, pictures, table) = lines(&format!("![a](p.png){{width=50% align=left}}Short.\n\n{what}"), 100);
        let bottom = pictures[0][1] + pictures[0][3];
        match begins {
            "table" => assert!(table.unwrap() >= bottom, "{table:?} {bottom}"),
            "page" => assert_eq!(all.len(), 1),
            _ => assert!(all[1].1[1] >= bottom && all[1].1[0] < left + pictures[0][2], "{begins}: {all:?} {bottom}"),
        }
    }
    // The words of a list beside it go on in it, and an item of which it is goes to its side with its sign.
    let (all, pictures, _) = lines(&format!("![a](p.png){{width=40% align=left}}{}\n\n- one\n- two", "word ".repeat(10)), 100);
    let last = all.last().unwrap().1;
    assert!(last[1] < pictures[0][1] + pictures[0][3] && last[0] > left + pictures[0][2] + pages::text::GAP, "{all:?} {pictures:?}");
    let (all, pictures, _) = lines(&format!("- ![a](p.png){{width=40% align=left}}{}\n- two", "word ".repeat(10)), 100);
    assert!(pictures[0][0] == left && all[0].1[0] > left + pictures[0][2] + pages::text::GAP && all.last().unwrap().1[0] == all[0].1[0], "{all:?} {pictures:?}");
}

/// Pictures stand where they are told to, and the words where these leave them room (000-APP-0381).
#[test]
fn pictures_stand_where_they_are_told() {
    let mut fonts = faces::Fonts::new();
    let many = "words of a text that goes on ".repeat(14);
    let paper = Paper { wide: 1800, high: 2400, margins: [200; 4], ends: crate::paper::ENDS };
    // The lines of the first page, each with its parts from the left, and its pictures.
    let mut lines = |body: &str| {
        let mut document = files::read(format!("---\nwrite: 2\n---\n\n{body}\n").as_bytes()).unwrap().0;
        document.paper = paper;
        let leaf = leaves(&document, 100, &mut fonts).remove(0);
        let mut all: BTreeMap<i32, Vec<[i32; 2]>> = BTreeMap::new();
        for spot in &leaf.spots { if let Some((place, _)) = words_at(spot, &mut fonts) { all.entry(place[1]).or_default().push([place[0], place[0] + place[2]]); } }
        let pictures: Vec<[i32; 4]> = leaf.spots.iter().flat_map(|spot| spot.pictures(&mut fonts).into_iter().map(|(_, _, place)| place).collect::<Vec<_>>()).collect();
        (all, pictures)
    };
    let sheet = Sheet::of(&paper);
    let (left, wide, long) = (sheet.left, sheet.wide(), pages::long);
    let (plain, _) = lines(&many);
    let picture = |words: &str| format!("![a](p.png){{width=30% {words}}}");
    // Beside those lines that it reaches there are words at both its sides, in the others from edge to edge.
    let (all, at) = lines(&format!("{}{many}", picture("from-left=45mm lower=12mm")));
    assert_eq!(at, [[left + long(450), sheet.top + long(120), wide * 30 / 100, wide * 30 / 100 / 2]]);
    let [x, y, w, h] = at[0];
    let beside: Vec<_> = all.iter().filter(|(top, _)| **top < y + h && y < **top + POINT * 11).collect();
    assert!(beside.len() > 4 && beside.iter().all(|(_, parts)| parts.len() == 2 && parts[0][0] == left && parts[0][1] <= x - pages::text::GAP + POINT && parts[1][0] == x + w + pages::text::GAP && parts[1][1] <= left + wide + POINT), "{all:?} {at:?}");
    assert!(all.iter().filter(|(top, _)| **top + POINT * 16 < y || **top > y + h + pages::text::BELOW).all(|(_, parts)| parts.len() == 1 && parts[0][0] == left) && all.len() > plain.len(), "{all:?}");
    // At one side, or at none.
    for (wrap, count) in [("left", 1), ("right", 1), ("apart", 0)] {
        let (all, at) = lines(&format!("{}{many}", picture(&format!("from-left=45mm lower=12mm wrap={wrap}"))));
        let beside: Vec<_> = all.iter().filter(|(top, _)| **top < y + h && y < **top + POINT * 11).map(|(_, parts)| parts).collect();
        assert!(at[0] == [x, y, w, h] && (beside.is_empty() == (count == 0)) && beside.iter().all(|parts| parts.len() == 1 && (parts[0][0] == left) == (wrap == "left")), "{wrap}: {all:?}");
    }
    // Over the words and behind them it takes nothing from them.
    for wrap in ["over", "behind"] {
        let (all, at) = lines(&format!("{}{many}", picture(&format!("from-left=-10mm lower=-5mm wrap={wrap}"))));
        assert_eq!((all, at[0]), (plain.clone(), [left - long(100), sheet.top - long(50), w, h]), "{wrap}");
    }
    // By the sheet's edge: in the margin if nothing is above it, below what is there already, and anywhere if words do not go around it.
    for (words, wrap, top) in [("", "both", long(50)), ("", "over", long(50)), ("Above it.\n\n", "over", long(50)), ("Above it.\n\n", "behind", long(1000))] {
        let of = |tenths: i32| format!("from-left=45mm from-top={}mm wrap={wrap}", tenths / 10);
        let (_, at) = lines(&format!("{words}{}{many}", picture(&of(if top == long(1000) { 1000 } else { 50 }))));
        assert_eq!(at, [[x, top, w, h]], "{words:?} {wrap}");
    }
    let (_, at) = lines(&format!("Above it.\n\n{}{many}", picture("from-left=45mm from-top=60mm")));
    assert_eq!(at, [[x, long(600), w, h]]);
    let (all, at) = lines(&format!("Above it.\n\n{}{many}", picture("from-left=45mm from-top=5mm")));
    assert!(at[0][1] > *all.first_key_value().unwrap().0 && at[0][1] < sheet.top + long(150), "{at:?}");
    // A little above the first line of a page it is in the margin, and no higher than the sheet; above another paragraph it is at that.
    for (words, lower, top) in [("", -8, sheet.top - long(80)), ("", -90, 0), ("Above it.\n\n", -8, i32::MAX)] {
        let (all, at) = lines(&format!("{words}{}{many}", picture(&format!("from-left=45mm lower={lower}mm"))));
        assert!(at[0][1] == top || top == i32::MAX && at[0][1] > *all.first_key_value().unwrap().0, "{lower}: {at:?} {all:?}");
    }
    // In a foot it has its place on the sheet and takes nothing from the words, in a head as well, but these stand beside it.
    let (bare, _) = lines("Text.\n\n[^page-foot]: Foot\n");
    for wrap in ["both", "apart", "over", "behind"] {
        let (all, at) = lines(&format!("Text.\n\n[^page-foot]: {}Foot\n", picture(&format!("from-left=45mm from-top=200mm wrap={wrap}"))));
        assert_eq!((all, &at[..]), (bare.clone(), &[[x, long(2000), w, h]][..]), "{wrap}");
    }
    let (_, at) = lines(&format!("Text.\n\n[^page-head]: {}Head\n", picture("from-left=45mm lower=-4mm").replace("30%", "10%")));
    assert_eq!(at[0][..2], [x, long(crate::paper::ENDS[0].into()) - long(40)]);
    // In the middle there are words at both sides as well, and two of them side by side leave three parts.
    let (_, at) = lines(&format!("{}{many}", picture("align=center wrap=both")));
    assert_eq!(at[0][0], left + (wide - w) / 2);
    let (all, _) = lines(&format!("![a](p.png){{width=15% from-left=30mm}}![b](p.png){{width=15% from-left=85mm}}{many}"));
    assert_eq!(all.first_key_value().unwrap().1.len(), 3, "{all:?}");
}

/// The words are seen over a picture that is behind them, and nothing of them under one that is over them (000-APP-0381).
#[test]
fn a_picture_is_behind_the_words_or_over_them() {
    let red = 0xC8141E;
    for (wrap, seen) in [("behind", true), ("over", false)] {
        let mut editor = Editor::new(files::read(format!("---\nwrite: 2\n---\n\n![words](p.bmp){{from-left=10mm lower=3mm wrap={wrap} width=40%}}{}\n", "Words that go on. ".repeat(60)).as_bytes()).unwrap().0);
        let mut desk = Desk::new(&editor, plain, "docs".into());
        let size = (900, 700);
        desk.zoom = Zoom::Of(100);
        editor.go(Place { paragraph: 0, at: 3 }, false);
        desk.follow = true;
        let dots = drawn(&mut desk, &editor, size, DAY);
        let body: Vec<(usize, usize)> = dots.iter().enumerate().filter(|(_, dot)| **dot == red).map(|(nth, _)| (nth % size.0, nth / size.0)).collect();
        let (left, right) = (body.iter().map(|at| at.0).min().unwrap(), body.iter().map(|at| at.0).max().unwrap());
        let (top, bottom) = (body.iter().map(|at| at.1).min().unwrap(), body.iter().map(|at| at.1).max().unwrap());
        let whole = (right - left + 1) * (bottom - top + 1);
        assert!(if seen { body.len() < whole * 95 / 100 && body.len() > whole / 2 } else { body.len() == whole }, "{wrap}: {} of {whole}, {left}..{right} {top}..{bottom}", body.len());
        // One that is over the words is what a press there takes; one behind them is taken where there are none of them.
        let (x, y) = ((left + right) as i32 / 2, (top + bottom) as i32 / 2);
        let taken = (left as i32..right as i32).step_by(3).flat_map(|x| (top as i32..bottom as i32).step_by(3).map(move |y| (x, y))).filter(|&(x, y)| desk.picture_at(&editor, x, y).is_some()).count();
        let all = (right - left).div_ceil(3) * (bottom - top).div_ceil(3);
        assert!(if seen { taken < all / 2 } else { taken > all * 97 / 100 && desk.picture_at(&editor, x, y) == Some(Place { paragraph: 0, at: 0 }) }, "{wrap}: {taken} of {all}");
    }
}

/// A picture at an edge is taken by a press on it and sized by a corner, and the words beside it are pressed where they stand.
#[test]
fn a_picture_at_an_edge_is_taken_and_sized() {
    let (red, green) = (0xC8141E, 0x00A000);
    for align in ["left", "right"] {
        let mut editor = Editor::new(files::read(format!("---\nwrite: 2\n---\n\nBefore.\n\n{}![words](p.bmp){{width=40% align={align}}}{}\n", "It is within words. ", "More of them stand beside it. ".repeat(20)).as_bytes()).unwrap().0);
        let mut desk = Desk::new(&editor, plain, "docs".into());
        let size = (900, 700);
        desk.zoom = Zoom::Of(100);
        editor.go(Place { paragraph: 0, at: 0 }, false);
        desk.follow = true;
        let dots = drawn(&mut desk, &editor, size, DAY);
        let of = |colour: u32| dots.iter().enumerate().filter(|(_, dot)| **dot == colour).map(|(nth, _)| ((nth % size.0) as i32, (nth / size.0) as i32)).collect::<Vec<_>>();
        let (body, head) = (of(red), of(green));
        let (left, right) = (body.iter().map(|at| at.0).min().unwrap(), body.iter().map(|at| at.0).max().unwrap());
        let (top, bottom) = (head.iter().map(|at| at.1).min().unwrap(), body.iter().map(|at| at.1).max().unwrap());
        let wide = desk.scale.px(Sheet::of(&editor.document.paper).wide()) * 2 / 5;
        assert!((right - left + 1 - wide).abs() <= 2 && (bottom - top + 1 - wide / 2).abs() <= 2, "{align}: {left}..{right} {top}..{bottom} for {wide}");
        // It is the thing in the middle of the paragraph's words.
        let at = editor.document.paragraphs[1].text().find('\u{FFFC}').unwrap();
        for (x, y) in [(left + 3, top + 3), (right - 3, bottom - 3), ((left + right) / 2, (top + bottom) / 2)] { assert_eq!(desk.picture_at(&editor, x, y), Some(Place { paragraph: 1, at }), "{align}"); }
        let x = if align == "left" { right + 30 } else { left - 200 };
        assert_eq!(desk.picture_at(&editor, x, top + 20), None);
        // A press beside it is one on the words there, and the cursor is seen at that place.
        for y in (top + 4..bottom).step_by(9) {
            let mut at = |x: i32| { let place = desk.place(&editor, x, y, None).unwrap(); assert_eq!(place.paragraph, 1); let caret = desk.with(&editor.document, |desk, set| desk.caret(set, place)).unwrap().1; desk.scale.px(caret.x) };
            let (one, two) = (at(x), at(x + 50));
            assert!((two - one - 50).abs() <= 16, "{align}: {one} and {two} at {y}");
        }
        editor.go(Place { paragraph: 1, at }, false);
        editor.go(Place { paragraph: 1, at: at + 3 }, true);
        assert!(desk.chosen(&editor).is_some());
        let (chosen, first) = desk.handle(&editor, right + 3, bottom + 3).unwrap();
        assert!(!first && desk.sized(&chosen, 0, false) == 40 && desk.sized(&chosen, desk.scale.px(Sheet::of(&editor.document.paper).wide()) / 5, false).abs_diff(60) <= 1);
        assert!(desk.handle(&editor, left - 3, top - 3).is_some_and(|(_, first)| first));
    }
}

/// Under each word that is in no dictionary goes a line, as wide as the word; it is part of what makes a picture another one.
#[test]
fn unknown_words_have_a_line_under_them() {
    let text = "one wrod and many words that go on to the next line of the text, where another wrod and teh stand.\n\n| a tabel | b |\n|---|---|\n| good | baad |\n\n`codee` слвоо[^1]\n\n[^1]: A noet.\n";
    let size = (1600, 2100);
    for zoom in [50, 100, 175] {
        let mut e = Editor::new(files::read(text.as_bytes()).unwrap().0);
        let mut words = spelling::Spelling::default();
        let mut desk = Desk::new(&e, nothing, String::new());
        desk.zoom = Zoom::Of(zoom);
        for paper in [DAY, NIGHT] {
            let without = drawn(&mut desk, &e, size, paper);
            let with = marked(&mut desk, &e, size, paper, Some(&mut words));
            let red: Vec<(usize, usize)> = (0..with.len()).filter(|&at| with[at] != without[at]).map(|at| (at % size.0, at / size.0)).collect();
            assert!(red.iter().all(|&(x, y)| with[y * size.0 + x] == paper.wrong));
            // Parted by what is between the words.
            let mut lines: Vec<(usize, usize, usize, usize)> = Vec::new();
            for &(x, y) in &red {
                match lines.iter_mut().find(|line| x + 6 > line.0 && x < line.1 + 6 && y < line.3 + 4) { Some(line) => *line = (line.0.min(x), line.1.max(x), line.2, y), None => lines.push((x, x, y, y)) }
            }
            // Where the desk itself has these words.
            let mut wanted: Vec<(usize, usize)> = Vec::new();
            for (nth, word) in (0..e.document.paragraphs.len()).flat_map(|nth| spelling::Spelling::default().marked(&e, nth, 0, usize::MAX).into_iter().map(move |word| (nth, word))).collect::<Vec<_>>() {
                e.go(Place { paragraph: nth, at: word.start }, false);
                e.go(Place { paragraph: nth, at: word.end }, true);
                let chosen = drawn(&mut desk, &e, size, paper);
                let columns: Vec<usize> = (0..chosen.len()).filter(|&at| chosen[at] == paper.selected).map(|at| at % size.0).collect();
                wanted.push((*columns.iter().min().unwrap(), *columns.iter().max().unwrap()));
            }
            assert_eq!((lines.len(), wanted.len()), (7, 7), "{zoom}: {lines:?}");
            for wanted in wanted { assert!(lines.iter().any(|line| line.0.abs_diff(wanted.0) <= 2 && line.1.abs_diff(wanted.1) <= 3 && line.3 - line.2 == 3 * (zoom as usize / 100).max(1) - 1), "{zoom}: {wanted:?} of {lines:?}"); }
            e.go(Place::default(), false);
        }
        // The picture is another one when a word is known, and when one that is typed is left.
        desk.fit(&e, size);
        let none = desk::Talks::default();
        desk.changed(&e, false, true, Some(&words), &none);
        assert!(!desk.changed(&e, false, true, Some(&words), &none));
        assert!(desk.changed(&e, false, true, None, &none) && desk.changed(&e, false, true, Some(&words), &none));
        words.own(&["wrod".to_string()]);
        assert!(desk.changed(&e, false, true, Some(&words), &none));
        assert_eq!(words.marked(&e, 0, 0, usize::MAX).len(), 1);
        e.typed('x').unwrap();
        assert!(desk.changed(&e, false, true, Some(&words), &none));
        assert_eq!(words.marked(&e, 0, 0, usize::MAX).len(), 1);
        e.go(Place { paragraph: 0, at: 9 }, false);
        assert!(desk.changed(&e, false, true, Some(&words), &none));
        assert_eq!(words.marked(&e, 0, 0, usize::MAX).len(), 2);
    }
}

/// Words that were put in have a line under them and words that were taken out one through them, both in the colour of whose
/// change it is; the end of a paragraph that is changed has its sign after the text. The places are those of a text without all that.
#[test]
fn changes_are_seen_on_pages() {
    let own = |text: &str| Editor::new(files::read(format!("---\nwrite: 2\n---\n\n{text}\n").as_bytes()).unwrap().0);
    let text = "Some words[ xxx]{.insertion author=\"Ann\"} between[ xxx]{.deletion author=\"Bob\"} them[ xxx[ yyy]{.deletion author=\"Bob\"}]{.insertion author=\"Ann\"} stand here.[]{.paragraph-deletion author=\"Bob\"}\n\nAnother one.";
    let mut e = own(text);
    let mut same = own("Some words xxx between xxx them xxx yyy stand here.\n\nAnother one.");
    let (mut desk, mut other) = (Desk::new(&e, nothing, String::new()), Desk::new(&same, nothing, String::new()));
    let size = (1200, 600);
    let (with, without) = (drawn(&mut desk, &e, size, DAY), drawn(&mut other, &same, size, DAY));
    let hues = |from: usize, to: usize, dots: &[u32]| {
        let mut found: Vec<u32> = (0..dots.len()).filter(|&at| (from..to).contains(&(at % size.0)) && with[at] != without[at]).map(|at| dots[at] & 0xffffff).filter(|dot| changes::HUES.contains(dot)).collect();
        found.sort(); found.dedup(); found
    };
    let caret = |desk: &mut Desk, editor: &Editor, at: usize| desk.with(&editor.document, |desk, set| {
        let place = Place { paragraph: 0, at };
        let (page, nth) = desk.main.find(place, set, &mut desk.fonts).unwrap();
        let caret = desk.main.leaf(page, set, &mut desk.fonts).unwrap().spots[nth].caret(place.at, &mut desk.fonts);
        (caret.x, caret.top, caret.bottom)
    });
    let words = e.document.paragraphs[0].text().to_string();
    for at in 0..=words.len() { assert_eq!(caret(&mut desk, &e, at), caret(&mut other, &same, at), "{at}"); }
    // Where the words are on the screen, and what is drawn there.
    let mut columns = |from: usize, to: usize| {
        e.go(Place { paragraph: 0, at: from }, false);
        e.go(Place { paragraph: 0, at: to }, true);
        let chosen = drawn(&mut desk, &e, size, DAY);
        let columns: Vec<usize> = (0..chosen.len()).filter(|&at| chosen[at] == DAY.selected).map(|at| at % size.0).collect();
        (*columns.iter().min().unwrap(), *columns.iter().max().unwrap() + 1)
    };
    let starts: Vec<usize> = words.match_indices(" xxx").map(|found| found.0).collect();
    let (bob, ann) = (changes::HUES[1], changes::HUES[0]);
    let rows = |from: usize, to: usize, hue: u32| {
        // The rows that are of one colour from one end to the other.
        (0..size.1).filter(|y| (from + 1..to - 1).all(|x| with[y * size.0 + x] & 0xffffff == hue)).count()
    };
    let mut lines = Vec::new();
    for (start, long, hue, count) in [(starts[0], 4, ann, 1), (starts[1], 4, bob, 1), (starts[2], 4, ann, 1), (starts[2] + 4, 4, bob, 2)] {
        let (from, to) = columns(start, start + long);
        assert_eq!(hues(from, to, &with), [hue], "{start}");
        lines.push((rows(from, to, hue), count));
    }
    assert!(lines.iter().all(|&(rows, count)| rows == lines[0].0 * count), "{lines:?}");
    // Nothing else is another colour, but for the sign after the last word, which is Bob's.
    let end = columns(words.len() - 1, words.len()).1;
    assert_eq!((hues(end, size.0, &with), hues(0, size.0, &without)), (vec![bob], vec![]));
    let plain = columns(0, starts[0]);
    assert!((0..with.len()).filter(|at| (plain.0..plain.1).contains(&(at % size.0))).all(|at| with[at] == without[at]));
    // A press on the sign, and beside it, is the end of the paragraph.
    same.go(Place { paragraph: 0, at: words.len() }, false);
    e.go(Place { paragraph: 0, at: words.len() }, false);
    let (_, y, _, high) = { let dots = drawn(&mut desk, &e, size, DAY); let own: Vec<usize> = (0..dots.len()).filter(|&at| at % size.0 > end && dots[at] & 0xffffff == bob).collect(); (0, own[0] / size.0, 0, own[own.len() - 1] / size.0) };
    for x in [end + 2, end + 5, end + 100] { assert_eq!(desk.place(&e, x as i32, (y + high) as i32 / 2, None), Some(Place { paragraph: 0, at: words.len() })); }
}
