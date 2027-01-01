//! Host tests of comments in `write`'s documents (write/src/comments.rs, 258-APP-0346): read out of files and written into
//! them with nothing else changed, kept on their words while those are edited, answered, settled and taken out.
//! Run: rustc --edition=2021 -O -C debug-assertions=on --test tests/write_comments_host.rs -o <out> && <out>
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

use doc::*;
use editing::{Editor, Place};
use random::*;

fn read(text: &str) -> Document { blocks::read(text).unwrap() }

const HEAD: &str = "---\nwrite: 2\n---\n\n";
fn own(text: &str) -> Document { read(&format!("{HEAD}{text}")) }

/// A document with its comments among the words: `<1 … 1>`, and `<1>` for a place, by their order.
fn shown_as(document: &Document) -> String {
    let all = comments::standing(document);
    let mut out = Vec::new();
    for (nth, p) in document.paragraphs.iter().enumerate() {
        let mut text = String::new();
        for (at, c) in p.text().char_indices().map(|(at, c)| (at, Some(c))).chain([(p.text().len(), None)]) {
            for (n, (_, extent)) in all.iter().enumerate().rev() { if extent.to == (Place { paragraph: nth, at }) { text += &format!("{}>", n + 1); } }
            for (n, (_, extent)) in all.iter().enumerate() { if extent.from == (Place { paragraph: nth, at }) { text += &format!("<{}", n + 1); } }
            if let Some(c) = c { if !c.is_control() && c != '\u{FFFC}' { text.push(c); } }
        }
        out.push(text);
    }
    out.join("/")
}
fn talk(document: &Document) -> Vec<String> {
    comments::standing(document).iter().map(|(id, _)| { let of = &document.comments[id]; format!("{}{}", if of.done { "done " } else { "" }, of.said.iter().map(|one| format!("{}@{}: {}", one.who, one.when, one.words)).collect::<Vec<_>>().join(" | ")) }).collect()
}

const TEXT: &str = "One [is it *so*\\\nor not?]{.comment-start id=\"1\" author=\"Ann \\\"A\\\"\" date=\"2026-12-26T10:00:00Z\"}[yes]{.comment-start id=\"5\" parent=\"1\" author=\"Bob\"}**two** three[]{.comment-end id=\"1\"}[]{.comment-end id=\"5\"} four.\n\nA [here]{.comment-start .done id=\"7\" author=\"C\"}word[]{.comment-end id=\"7\"}.\n\n> [over]{.comment-start id=\"9\"}all\n\n- of\n- it[]{.comment-end id=\"9\"}\n";

#[test]
fn marks_are_read_as_comments() {
    let document = own(TEXT);
    assert_eq!(shown_as(&document), "/One <1two three1> four./A <2word2>./<3all/of/it3>".trim_start_matches('/'));
    assert_eq!(talk(&document), ["Ann \"A\"@2026-12-26T10:00:00: is it so\nor not? | Bob@: yes", "done C@: here", "@: over"]);
    // Nothing changed: the file is as it was.
    assert_eq!(writing::write(&document).text, format!("{HEAD}{TEXT}"));
    // In a text that is not of our own they are text.
    assert!(read(TEXT).comments.is_empty() && read(TEXT).paragraphs[0].text().contains("{.comment-start"));
}

#[test]
fn only_what_is_changed_is_written_anew() {
    let one = |change: &dyn Fn(&mut Editor)| { let mut editor = Editor::new(own(TEXT)); change(&mut editor); let written = writing::write(&editor.document); assert_eq!(written.lost, None); written.text.strip_prefix(HEAD).unwrap().to_string() };
    let first = |editor: &Editor| comments::standing(&editor.document)[0].0;
    // Words within a comment, and beside those of others.
    assert_eq!(one(&|e| { e.go(Place { paragraph: 1, at: 4 }, false); e.typed('x').unwrap(); }), TEXT.replace("word", "woxrd"));
    assert_eq!(one(&|e| { e.go(Place { paragraph: 3, at: 1 }, false); e.typed('x').unwrap(); }), TEXT.replace("- of", "- oxf"));
    assert_eq!(one(&|e| { e.go(Place { paragraph: 0, at: 5 }, false); e.typed('x').unwrap(); }), TEXT.replace("**two**", "**txwo**"));
    // Settled: only its mark is another one, its words stay as they were.
    assert_eq!(one(&|e| { let id = first(e); e.settle(id, true).unwrap(); }), TEXT.replace("{.comment-start id=\"1\" author=\"Ann \\\"A\\\"\" date=\"2026-12-26T10:00:00Z\"}", "{.comment-start .done id=\"1\" author=\"Ann \\\"A\\\"\" date=\"2026-12-26T10:00:00\"}"));
    // An answer goes beside its first one; an answer that stood elsewhere stays there.
    let answered = one(&|e| { let id = first(e); e.answer(id, Remark::new("D", "", "and *me*")).unwrap(); });
    assert!(answered.contains("[and \\*me\\*]{.comment-start id=\"10\" parent=\"1\" author=\"D\"}"), "{answered}");
    assert_eq!(talk(&own(&answered))[0], "Ann \"A\"@2026-12-26T10:00:00: is it so\nor not? | Bob@: yes | D@: and *me*");
    // One that the file has somewhere else stays there, until the words there are others.
    let far = TEXT.replace("[yes]{.comment-start id=\"5\" parent=\"1\" author=\"Bob\"}", "").replace("[]{.comment-end id=\"5\"}", "").replace("A ", "A [yes]{.comment-start id=\"5\" parent=\"1\" author=\"Bob\"}");
    let mut editor = Editor::new(own(&far));
    assert_eq!(talk(&editor.document)[0], "Ann \"A\"@2026-12-26T10:00:00: is it so\nor not? | Bob@: yes");
    editor.go(Place { paragraph: 2, at: 1 }, false);
    editor.typed('x').unwrap();
    assert_eq!(writing::write(&editor.document).text, format!("{HEAD}{}", far.replace("all", "axll")));
    editor.go(Place { paragraph: 1, at: 1 }, false);
    editor.typed('x').unwrap();
    assert_eq!(writing::write(&editor.document).text, format!("{HEAD}{}", TEXT.replace("A ", "Ax ").replace("all", "axll")));
    // Taken out with its answer; the others stay.
    let less = one(&|e| { let id = first(e); assert_eq!(e.uncomment(Some(id)), 1); });
    assert_eq!(less, "One **two** three four.\n\nA [here]{.comment-start .done id=\"7\" author=\"C\"}word[]{.comment-end id=\"7\"}.\n\n> [over]{.comment-start id=\"9\"}all\n\n- of\n- it[]{.comment-end id=\"9\"}\n");
    assert_eq!(one(&|e| { assert_eq!(e.uncomment(None), 3); }), "One **two** three four.\n\nA word.\n\n> all\n\n- of\n- it\n");
}

/// Documents of dice with comments of dice: written, read again, and written the same way.
#[test]
fn any_comments_are_written_and_read_again() {
    let (mut bad, mut met) = (0, 0);
    for seed in 1..=rounds(1500) {
        let mut document = any(seed);
        document.own = true;
        met += comments::standing(&document).len();
        let written = writing::write(&document);
        if let Some(nth) = written.lost {
            bad += 1;
            let less = least(document, |document| writing::write(document).lost.is_some());
            let written = writing::write(&less);
            if bad <= 3 { println!("SEED {seed} paragraph {nth}\n{}\n{:?}\nWANT {:?} {:?}\nGOT  {:?} {:?}\n", written.text, less.paragraphs, shown_as(&settled::settled(&less)), talk(&settled::settled(&less)), shown_as(&read(&written.text)), talk(&read(&written.text))); }
            continue;
        }
        assert_eq!(writing::write(&read(&written.text)).text, written.text, "seed {seed}");
    }
    assert_eq!(bad, 0);
    assert!(met > 1000 || rounds(1500) < 1500, "{met}");
}

/// An editor of paragraphs between `/`: `<…>` words with a comment, `<>` a place, `¦` the cursor and `‹` where the selection began.
fn editor(text: &str) -> Editor {
    let mut document = Document { own: true, ..Document::default() };
    let (mut open, mut cursor, mut anchor): (Vec<Id>, _, _) = (Vec::new(), Place { paragraph: 0, at: 0 }, None);
    for (paragraph, words) in text.split('/').enumerate() {
        let mut rich = Rich::default();
        let mut chars = words.chars().peekable();
        while let Some(c) = chars.next() {
            let here = Place { paragraph, at: rich.text.len() };
            match c {
                '¦' => cursor = here,
                '‹' => anchor = Some(here),
                '>' => { open.pop().unwrap(); }
                '<' => {
                    let id = document.number();
                    document.comments.insert(id, Comment { said: vec![Remark::new("Ann", "", &format!("no. {id}"))], done: false });
                    if chars.next_if_eq(&'>').is_none() { open.push(id); continue; }
                    let mut ids = open.clone();
                    ids.push(id);
                    let (object, said) = (document.thing(Thing::Spot(id)), document.say(ids));
                    rich.push("\u{FFFC}", Look { object, said, ..Look::default() });
                }
                c => { let said = document.say(open.clone()); rich.push(c.encode_utf8(&mut [0; 4]), Look { said, ..Look::default() }); }
            }
        }
        document.paragraphs.push(Paragraph { rich, ..Paragraph::default() });
    }
    let mut editor = Editor::new(document);
    if let Some(anchor) = anchor { editor.go(anchor, false); }
    editor.go(cursor, anchor.is_some());
    editor
}
/// The document the same way, without the selection.
fn seen(editor: &Editor) -> String {
    let (all, document) = (comments::standing(&editor.document), &editor.document);
    let mut out = Vec::new();
    for (paragraph, p) in document.paragraphs.iter().enumerate() {
        let mut text = String::new();
        for (at, c) in p.text().char_indices().map(|(at, c)| (at, Some(c))).chain([(p.text().len(), None)]) {
            let here = Place { paragraph, at };
            for _ in all.iter().filter(|(_, extent)| extent.to == here) { text.push('>'); }
            if editor.cursor() == here { text.push('¦'); }
            for _ in all.iter().filter(|(_, extent)| extent.from == here) { text.push('<'); }
            if let Some(c) = c.filter(|&c| c != '\u{FFFC}') { text.push(c); }
        }
        out.push(text);
    }
    out.join("/")
}
#[track_caller]
fn turns(before: &str, what: impl FnOnce(&mut Editor), after: &str) {
    let mut one = editor(before);
    let (was, said) = (one.document.paragraphs.clone(), one.document.comments.clone());
    what(&mut one);
    assert_eq!(seen(&one), after, "{before:?}");
    let text = writing::write(&one.document);
    assert!(text.lost.is_none(), "{}", text.text);
    while one.undo(false) {}
    assert_eq!((&one.document.paragraphs, comments::standing(&one.document).iter().all(|(id, _)| said.get(id) == one.document.comments.get(id))), (&was, true));
}
fn types(editor: &mut Editor, text: &str) { for c in text.chars() { if c == '\n' { editor.enter().unwrap(); } else { editor.typed(c).unwrap(); } } }
fn ann(words: &str) -> Remark { Remark::new("Ann", "2026-12-26T10:00:00", words) }

#[test]
fn comments_stay_on_their_words() {
    // Typed within, before and after.
    turns("a <b¦c> d", |e| types(e, "x"), "a <bx¦c> d");
    turns("a <bc>¦ d", |e| types(e, "x"), "a <bc>x¦ d");
    turns("a ¦<bc> d", |e| types(e, "x"), "a x¦<bc> d");
    turns("a <b¦c> d", |e| types(e, "\n"), "a <b/¦c> d");
    turns("a <b<c¦d>e> f", |e| types(e, "x"), "a <b<cx¦d>e> f");
    turns("a <b<cd>¦e> f", |e| types(e, "x"), "a <b<cd>x¦e> f");
    turns("a <b/¦/c> d", |e| types(e, "x"), "a <b/x¦/c> d");
    // Taken away: a part of its words, and all of them with it.
    turns("a <bc¦> d", |e| e.erase(true, false).unwrap(), "a <b>¦ d");
    turns("a ‹<bc>¦ d", |e| e.erase(true, false).unwrap(), "a ¦ d");
    turns("a‹ <b¦c> d", |e| types(e, "x"), "ax¦<c> d");
    turns("a <>¦ d", |e| e.erase(true, false).unwrap(), "a ¦ d");
    turns("a <b/¦c> d", |e| e.erase(true, false).unwrap(), "a <b¦c> d");
}

#[test]
fn a_comment_is_put_on_what_is_selected() {
    let say = |e: &mut Editor| { e.comment(ann("why?")).unwrap(); };
    turns("a ‹b c¦ d", say, "a <b c>¦ d");
    turns("a‹ b c ¦d", say, "a <b c> ¦d");
    turns("a ‹b/c/d¦ e", say, "a <b/c/d>¦ e");
    // The word at the cursor, or the place alone.
    turns("one tw¦o three", say, "one <tw¦o> three");
    turns("one . ¦ three", say, "one . <>¦ three");
    turns("¦", say, "<>¦");
    turns("a <b ‹c¦ d> e", say, "a <b <c>¦ d> e");
    // Not in what is no text.
    let mut one = Editor::new(read("```\ncode\n```\n"));
    assert!(one.comment(ann("?")).is_err() && one.document.comments.is_empty());
}

#[test]
fn comments_are_answered_changed_and_taken_out() {
    let mut e = editor("a <b<c>¦d> <e>");
    let all: Vec<Id> = comments::standing(&e.document).iter().map(|(id, _)| *id).collect();
    // The shorter one first; both words beside the cursor count.
    assert_eq!(e.comments_here(), [all[1], all[0]]);
    e.answer(all[1], ann("since")).unwrap();
    e.settle(all[1], true).unwrap();
    e.reword(all[0], 0, "else", "2026-12-27T00:00:00").unwrap();
    assert_eq!(talk(&e.document), ["Ann@2026-12-27T00:00:00: else", "done Ann@: no. 2 | Ann@2026-12-26T10:00:00: since", "Ann@: no. 3"]);
    e.reword(all[1], 1, "", "").unwrap();
    assert_eq!(talk(&e.document)[1], "done Ann@: no. 2");
    assert_eq!(e.uncomment(Some(all[0])), 1);
    assert_eq!(seen(&e), "a b<c>¦d <e>");
    while e.undo(false) {}
    assert_eq!((seen(&e).as_str(), talk(&e.document)[1].as_str()), ("a <b<c>¦d> <e>", "Ann@: no. 2"));
    while e.undo(true) {}
    assert_eq!(seen(&e), "a b<c>¦d <e>");
    assert_eq!(e.uncomment(None), 2);
    assert_eq!(e.uncomment(None), 0);
    assert_eq!(seen(&e), "a bc¦d e");
    // One after another, and around.
    let mut e = editor("¦a <b> c <d<>> e");
    let mut at = None;
    for (back, want, around) in [(false, 3, false), (false, 7, false), (false, 8, false), (false, 3, true), (true, 8, true), (true, 7, false), (true, 3, false)] {
        let (id, extent, first) = e.comment_beside(at, back).unwrap();
        e.go(extent.from, false);
        at = Some(id);
        assert_eq!((extent.from.at + 1, first), (want, around), "{back}");
    }
}

#[test]
fn comments_go_with_words_that_are_cut() {
    // Words cut and put elsewhere have theirs; a part of them, or a copy, has not.
    let moved = |e: &mut Editor, to: usize| { let taken = e.taken().unwrap(); e.erase(true, false).unwrap(); e.go(Place { paragraph: 0, at: to }, false); e.paste(&taken).unwrap(); };
    turns("a ‹<bc>¦ d", |e| moved(e, 4), "a  d<bc>¦");
    turns("a <b‹c>¦ d", |e| moved(e, 5), "a <b> dc¦");
    turns("a ‹<bc>¦ d", |e| { let mut taken = e.taken().unwrap(); taken.comments.clear(); e.go(Place { paragraph: 0, at: 0 }, false); e.paste(&taken).unwrap(); }, "bc¦a <bc> d");
    // Put into words that have one.
    turns("<ab> ‹c¦", |e| moved(e, 1), "<ac¦b> ");
}
