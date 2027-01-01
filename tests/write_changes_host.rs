//! Host tests of what was done to a text and is not settled (write/src/changes.rs, 258-APP-0347): accepted and taken back, with
//! paragraphs joined, rows and notes gone, and undone; written into Markdown and read again.
//! Run: rustc --edition=2021 -O -C debug-assertions=on --test tests/write_changes_host.rs -o <out> && <out>
#![allow(dead_code)]
extern crate alloc;
extern crate self as mind;

#[path = "../libmind/src/numbers.rs"]
mod numbers;
#[path = "../libmind/src/path.rs"]
mod path;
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
#[path = "../libmind/src/exif.rs"]
mod exif;
#[path = "../libmind/src/jpeg.rs"]
mod jpeg;
#[path = "../libmind/src/jpegdec.rs"]
mod jpegdec;
#[path = "../libmind/src/mime.rs"]
mod mime;
#[path = "../libmind/src/package.rs"]
mod package;
#[path = "../libmind/src/picture.rs"]
mod picture;
#[path = "../libmind/src/png.rs"]
mod png;
#[allow(dead_code)]
#[path = "../common/font16.rs"]
mod font16;
#[allow(dead_code)]
#[path = "../libmind/src/charset.rs"]
mod charset;
#[allow(dead_code)]
#[path = "../libmind/src/faces.rs"]
mod faces;
#[allow(dead_code)]
#[path = "../libmind/src/letters.rs"]
mod letters;
#[allow(dead_code)]
#[path = "../libmind/src/metafile/mod.rs"]
mod metafile;
#[path = "../libmind/src/xml.rs"]
mod xml;
#[path = "../libmind/src/zip.rs"]
mod zip;
#[path = "../libmind/src/html.rs"]
mod html;
#[path = "../libmind/src/inflate.rs"]
mod inflate;
#[path = "../libmind/src/opentype.rs"]
mod opentype;
#[path = "../libmind/src/outline.rs"]
mod outline;
#[path = "../libmind/src/raster.rs"]
mod raster;
#[path = "../libmind/src/voice"]
mod voice { pub mod math; }
#[path = "../libmind/src/cff.rs"]
mod cff;
#[path = "../libmind/src/shape.rs"]
mod shape;
#[path = "../libmind/src/json.rs"]
mod json;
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
#[allow(dead_code)]
#[path = "../libmind/src/deflate.rs"]
mod deflate;
#[path = "../write/src/dots.rs"]
mod dots;
#[path = "../write/src/pictures.rs"]
mod pictures;
#[path = "../write/src/editing.rs"]
mod editing;
#[path = "../write/src/elsewhere.rs"]
mod elsewhere;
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
#[path = "write_acts.rs"]
mod acts;
#[path = "write_random.rs"]
mod random;
#[path = "../write/src/settled.rs"]
mod settled;
#[path = "../write/src/pose.rs"]
mod pose;
#[path = "../write/src/site.rs"]
mod site;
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
#[path = "../write/src/writing.rs"]
mod writing;

#[path = "write_recorded.rs"]
mod recorded;

use changes::*;
use doc::*;
use editing::{Editor, Place};
use random::*;

fn read(text: &str) -> Document { blocks::read(text).unwrap() }

const HEAD: &str = "---\nwrite: 2\n---\n\n";
fn own(text: &str) -> Document { read(&format!("{HEAD}{text}")) }
fn ann() -> Hand { Hand { who: "Ann".into(), when: "2026-12-26T10:00:00".into(), moved: false } }

/// A text of paragraphs between `/` as a document: `<…>` was put in, `[…]` taken out, `¦` the cursor and `‹` where the
/// selection began. The end of a paragraph is of what is open there.
fn editor(text: &str) -> Editor {
    let mut document = Document { own: true, ..Document::default() };
    let mut changes = Changes::default();
    let (mut came, mut gone, mut cursor, mut anchor) = (false, false, Place { paragraph: 0, at: 0 }, None);
    let mut p = Paragraph::default();
    for c in text.chars() {
        let here = Place { paragraph: document.paragraphs.len(), at: p.rich.text.len() };
        let change = changes.id(&mut document, Change { came: came.then(ann), gone: gone.then(ann) });
        match c {
            '¦' => cursor = here,
            '‹' => anchor = Some(here),
            '<' | '>' => came = c == '<',
            '[' | ']' => gone = c == '[',
            '/' => { p.end = change; document.paragraphs.push(std::mem::take(&mut p)); }
            '#' => p.kind = Kind::Heading(1),
            c => p.rich.push(c.encode_utf8(&mut [0; 4]), Look { change, ..Look::default() }),
        }
    }
    document.paragraphs.push(p);
    let mut editor = Editor::new(document);
    if let Some(anchor) = anchor { editor.go(anchor, false); }
    editor.go(cursor, anchor.is_some());
    editor
}
/// The document the same way, without the selection.
fn seen(editor: &Editor) -> String { let mut text = shown_as(&editor.document, Some(editor.cursor())); if text.ends_with('/') { text.pop(); } text }
fn shown_as(document: &Document, cursor: Option<Place>) -> String {
    let (mut out, mut was) = (String::new(), (false, false));
    let mut turn = |out: &mut String, id: Id| {
        let now = document.change(id).map_or((false, false), |change| (change.came.is_some(), change.gone.is_some()));
        if was.1 && !(now.1 && now.0 == was.0) { out.push(']'); was.1 = false; }
        if was.0 && !now.0 { out.push('>'); }
        if now.0 && !was.0 { out.push('<'); }
        if now.1 && !was.1 { out.push('['); }
        was = now;
    };
    for (paragraph, p) in document.paragraphs.iter().enumerate() {
        if matches!(p.kind, Kind::Heading(_)) { out.push('#'); }
        for (at, c) in p.text().char_indices() {
            if cursor == Some(Place { paragraph, at }) { out.push('¦'); }
            turn(&mut out, p.rich.look(at).change);
            out.push(c);
        }
        if cursor == Some(Place { paragraph, at: p.text().len() }) { out.push('¦'); }
        turn(&mut out, p.end);
        out.push('/');
    }
    turn(&mut out, 0);
    out
}
#[track_caller]
fn turns(before: &str, what: impl FnOnce(&mut Editor), after: &str) {
    let mut one = editor(before);
    let was = one.document.paragraphs.clone();
    what(&mut one);
    assert_eq!(seen(&one), after, "{before:?}");
    let text = writing::write(&one.document);
    assert!(text.lost.is_none(), "{}", text.text);
    while one.undo(false) {}
    assert_eq!(one.document.paragraphs, was);
}
fn yes(e: &mut Editor) { assert_eq!(e.settle_change(true).err(), None); }
fn no(e: &mut Editor) { assert!(e.settle_change(false).is_ok()); }

#[test]
fn a_change_is_accepted_or_taken_back() {
    turns("a <b¦c> d", yes, "a b¦c d");
    turns("a <b¦c> d", no, "a ¦ d");
    turns("a [b¦c] d", yes, "a ¦ d");
    turns("a [b¦c] d", no, "a b¦c d");
    turns("a <bc>¦ d", yes, "a bc¦ d");
    // Put in and taken out again: taken back, it is only put in.
    turns("a <b[c¦d]e> f", no, "a <bc¦de> f");
    turns("a <b[c¦d]e> f", yes, "a <b¦e> f");
    turns("a <b[cd]¦e> f", yes, "a <b[cd¦]>e f");
    // Ends of paragraphs: put in and taken back, or taken out and accepted, those around are one again.
    turns("a <b¦/c>d", no, "a ¦d");
    turns("a <b¦/c>d", yes, "a b¦/cd");
    turns("a [b¦/c]d", yes, "a ¦d");
    turns("a [b¦/c]d", no, "a b¦/cd");
    turns("a [b/c/d¦]e/f", yes, "a ¦e/f");
    turns("a <b¦/>c", no, "a ¦c");
    turns("#a[/b¦] c", yes, "#a¦ c");
    // One of which nothing is left leaves the place to what comes.
    turns("[#a¦/]b", yes, "¦b");
    turns("[a¦/]#b", yes, "#¦b");
    turns("a/<b¦/>c", no, "a/¦c");
    assert!(editor("a ¦<bc> d").settle_change(true).is_ok() && editor("a¦ <bc> d").settle_change(true).is_err());
}

#[test]
fn what_is_selected_is_settled() {
    let mut e = editor("a ‹<b> c [d]¦ <e>");
    assert_eq!(e.settle_change(true), Ok(2));
    assert_eq!(seen(&e), "a b c ¦ <e>");
    turns("<a‹b/c¦d>", no, "<a¦d>");
    turns("<a‹b/c¦d>", yes, "<a>b/c¦<d>");
    assert!(editor("a ‹b¦ <c>").settle_change(true).is_err());
}

#[test]
fn all_is_settled() {
    let all = |text: &str, accept: bool| { let mut e = editor(text); let count = e.settle_all(accept); let now = seen(&e); while e.undo(false) {} assert_eq!(shown_as(&e.document, None), shown_as(&editor(text).document, None)); (count, now) };
    let text = "¦a <b/c> [d/e] <f[g]h>/<i/>j";
    assert_eq!(all(text, true), (Ok(6), "¦a b/c  fh/i/j".into()));
    assert_eq!(all(text, false), (Ok(6), "¦a  d/e /j".into()));
    assert_eq!(all("¦<a>", false), (Ok(1), "¦".into()));
    assert_eq!(all("[a/b¦]", true), (Ok(1), "¦".into()));
    assert!(editor("a/b").settle_all(true).is_err());
    assert_eq!(shown_as(&accepted(editor(text).document), None), "a b/c  fh/i/j/");
}

#[test]
fn one_after_another() {
    let mut e = editor("¦a <b> c [d/e] <f>");
    let mut met = Vec::new();
    for back in [false, false, false, false, true, true, true] {
        let (one, around) = e.change_beside(back).unwrap();
        e.go(one.from, false);
        e.go(e.placed(one.to), true);
        met.push((one.from.paragraph, one.from.at, around));
    }
    assert_eq!(met, [(0, 2, false), (0, 6, false), (1, 2, false), (0, 2, true), (1, 2, true), (0, 6, false), (0, 2, false)]);
    // Settled, the next one is that after it.
    yes(&mut e);
    assert_eq!(seen(&e), "a b¦ c [d/e] <f>");
}

const TEXT: &str = "One [two *three*]{.insertion author=\"Ann \\\"A\\\"\" date=\"2026-12-26T10:00:00Z\"} four[five]{.deletion}.[]{.paragraph-deletion author=\"Bob\"}\n\n[a[b]{.deletion author=\"Bob\"}c]{.insertion author=\"Ann\"}\n\n# Head []{.paragraph-insertion author=\"Ann\"}\n\n| [x]{.insertion} | y[]{.paragraph-insertion} |\n| --- | --- |\n| 1 | 2 |\n";

#[test]
fn changes_are_read_and_written_as_pandoc_has_them() {
    let document = own(TEXT);
    assert_eq!(shown_as(&document, None), "One <two three> four[five].[/]<a[b]c>/#Head </x>/y</>1/2/");
    let hands: Vec<_> = document.things.iter().filter_map(|thing| if let Thing::Change(change) = thing { Some([&change.came, &change.gone].map(|hand| hand.as_ref().map(|hand| (hand.who.as_str(), hand.when.as_str())))) } else { None }).collect();
    assert!(hands.contains(&[Some(("Ann \"A\"", "2026-12-26T10:00:00")), None]) && hands.contains(&[Some(("Ann", "")), Some(("Bob", ""))]), "{hands:?}");
    assert_eq!(writing::write(&document).text, format!("{HEAD}{TEXT}"));
    // Only the paragraph that was changed is written anew.
    let mut e = Editor::new(own(TEXT));
    e.go(Place { paragraph: 1, at: 0 }, false);
    e.typed('x').unwrap();
    let written = writing::write(&e.document);
    assert_eq!((written.lost, written.text), (None, format!("{HEAD}{}", TEXT.replace("[a[b]{.deletion author=\"Bob\"}c]{.insertion author=\"Ann\"}", "x[a]{.insertion author=\"Ann\"}[[b]{.deletion author=\"Bob\"}]{.insertion author=\"Ann\"}[c]{.insertion author=\"Ann\"}"))));
    // In a text that is not of our own they are text, and so is what is said of an end in the middle.
    assert!(read(TEXT).paragraphs[0].text().contains("{.insertion"));
    assert_eq!(own("a[]{.paragraph-insertion} b\n").paragraphs[0].text(), "a[]{.paragraph-insertion} b");
}

/// Documents of dice with changes of dice: written, read again, and written the same way; settled and undone.
#[test]
fn any_changes_are_written_and_settled() {
    let (mut bad, mut met) = (0, 0);
    for seed in 1..=rounds(1500) {
        let mut document = random::any(seed);
        document.own = true;
        tracked(&mut Dice(seed * 7919 + 1), &mut document, seed % 2 == 0);
        refers::followed(&mut document);
        met += stretches(&document).len();
        let written = writing::write(&document);
        if let Some(nth) = written.lost {
            bad += 1;
            let less = least(document, |document| writing::write(document).lost.is_some());
            let written = writing::write(&less);
            if bad <= 3 { println!("SEED {seed} paragraph {nth}\n{}\n{:?}\n{:?}\nWANT {:?}\nGOT  {:?}\n", written.text, less.paragraphs, less.things, shown_as(&settled::settled(&less), None), shown_as(&read(&written.text), None)); }
            continue;
        }
        let again = writing::write(&read(&written.text)).text;
        if again != written.text { println!("{}\nAGAIN\n{again}", written.text); panic!("seed {seed}: written otherwise"); }
        for accept in [true, false] {
            let mut e = Editor::new(document.clone());
            let was = e.document.paragraphs.clone();
            if e.settle_all(accept).is_err() { continue; }
            assert!(!changes::any(&e.document), "seed {seed}");
            if accept { let mut other = accepted(document.clone()); refers::followed(&mut other); if let Some(nth) = e.document.differs(&other) { panic!("seed {seed}: {nth} {:?}\nOR {:?}\nOF {} {}", e.document.paragraphs.get(nth), other.paragraphs.get(nth), document.paragraphs.len(), shown_as(&document, None)); } }
            let mut other = e.document.clone();
            containers::mended(&mut other.paragraphs, &mut other.last, &mut other.containers);
            assert!(other.same(&e.document), "seed {seed}: frames {accept}\n  {}\nWAS\n  {}\nNOW\n  {}", all(&document).join("\n  "), all(&e.document).join("\n  "), all(&other).join("\n  "));
            while e.undo(false) {}
            assert!(e.document.paragraphs == was, "seed {seed}: undone");
            // One after another, from both ends.
            let mut e = Editor::new(document.clone());
            for nth in 0.. {
                let Some((one, _)) = e.change_beside(nth % 2 == 1) else { break };
                e.go(one.from, false);
                e.go(e.placed(one.to), true);
                if accept || nth % 3 == 0 { yes(&mut e); } else { no(&mut e); }
                assert!(nth < 5000, "seed {seed}: no end");
            }
            assert!(!changes::any(&e.document), "seed {seed}");
        }
    }
    assert_eq!(bad, 0);
    assert!(met > 1000 || rounds(1500) < 1500, "{met}");
}

/// The rows of a table go as a whole: those that stay have the numbers they have then, and a cell over several rows is over fewer.
#[test]
fn rows_go_and_the_others_close_up() {
    // Four rows; the first cell of the second row goes on in the third.
    let mut document = own("One\n\n| a | b |\n|---|---|\n| c | d |\n| e | f |\n| g | h |\n\nEnd\n");
    let mut changes = Changes::default();
    let gone = changes.id(&mut document, Change { came: None, gone: Some(ann()) });
    let place = |p: &Paragraph| p.within.iter().find_map(|frame| if let Frame::Cell(cell) = frame { Some((cell.row, cell.column, cell.down)) } else { None });
    document.paragraphs.retain(|p| p.text() != "e");
    for p in &mut document.paragraphs {
        if p.text() == "c" { for frame in &mut p.within { if let Frame::Cell(cell) = frame { cell.down = 2; } } }
        // The third row was taken out, all that is its own.
        if p.text() == "f" { let text = p.text().to_string(); p.rich = Rich::default(); p.rich.push(&text, Look { change: gone, ..Look::default() }); p.end = gone; }
    }
    let cells = |document: &Document| document.paragraphs.iter().map(|p| (p.text().to_string(), place(p))).collect::<Vec<_>>();
    let row = |text: &str, at| (text.to_string(), at);
    let before = cells(&document);
    assert_eq!(before, [row("One", None), row("a", Some((0, 0, 1))), row("b", Some((0, 1, 1))), row("c", Some((1, 0, 2))), row("d", Some((1, 1, 1))), row("f", Some((2, 1, 1))), row("g", Some((3, 0, 1))), row("h", Some((3, 1, 1))), row("End", None)]);
    let after = [row("One", None), row("a", Some((0, 0, 1))), row("b", Some((0, 1, 1))), row("c", Some((1, 0, 1))), row("d", Some((1, 1, 1))), row("g", Some((2, 0, 1))), row("h", Some((2, 1, 1))), row("End", None)];
    assert_eq!(cells(&accepted(document.clone())), after);
    // The same at the cursor, and all of it comes back; taken back nothing goes.
    let mut e = Editor::new(document);
    let (one, _) = e.change_beside(false).unwrap();
    e.go(one.from, false);
    yes(&mut e);
    assert_eq!(cells(&e.document), after);
    assert!(writing::write(&e.document).lost.is_none());
    assert!(e.undo(false));
    assert_eq!(cells(&e.document), before);
    no(&mut e);
    assert_eq!(cells(&e.document), before);
    assert!(!changes::any(&e.document));
    // All rows of a table: the table goes, and the text around it stays.
    let mut document = own("One\n\n| a | b |\n|---|---|\n| c | d |\n\nEnd\n");
    let gone = Changes::default().id(&mut document, Change { came: None, gone: Some(ann()) });
    for p in &mut document.paragraphs { if place(p).is_some() { let text = p.text().to_string(); p.rich = Rich::default(); p.rich.push(&text, Look { change: gone, ..Look::default() }); p.end = gone; } }
    assert_eq!(cells(&accepted(document)), [row("One", None), row("End", None)]);
}

/// A program's text has no changes: what was taken out does not come back in it as if it were there.
#[test]
fn what_was_taken_out_does_not_become_code() {
    let code = |text: &str| { let mut e = editor(text); e.code().unwrap(); let p = &e.document.paragraphs[0]; assert!(p.kind == Kind::Code && p.end == 0 && !changes::any(&e.document)); (p.text().to_string(), e.document.paragraphs.len()) };
    assert_eq!(code("a <b> [c] <d[e]f>¦"), ("a b  df".into(), 1));
    assert_eq!(code("‹a[/]b</>c¦"), ("ab\nc".into(), 1));
    // The same when it is joined to a program's text.
    let mut e = editor("a¦/x <b> [c]d");
    e.code().unwrap();
    e.go(Place { paragraph: 1, at: 1 }, false);
    e.go(Place { paragraph: 0, at: 1 }, true);
    e.erase(true, false).unwrap();
    assert_eq!((e.document.paragraphs.len(), e.document.paragraphs[0].text()), (1, "a b d"));
}
