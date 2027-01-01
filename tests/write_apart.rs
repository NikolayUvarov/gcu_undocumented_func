//! Letters farther apart than their font has them, or closer (000-APP-0422), for tests/write_screen_host.rs: what files say of it, the
//! dialogs, and what is made of it on pages.
use super::looks::{are_same, made, opened, part, with, KINDS};
use super::restyled::restyled;
use super::*;
use crate::faces::Fonts;
use crate::pages::flow::What;
use crate::pages::paging::Pager;
use crate::pages::{Setting, POINT};
use crate::styles::{between, from_between, Styles, BODY, HEADING};

fn of(words: &str) -> Document { files::read(words.as_bytes()).unwrap().0 }
/// How far apart the words of a paragraph are as they are shown, whether they or their kind say so.
fn seen(document: &Document, at: usize) -> Vec<(String, i16)> {
    let (paragraph, kind) = (&document.paragraphs[at], document.styles.manner(&document.paragraphs[at]).apart);
    let mut all: Vec<(String, i16)> = Vec::new();
    for (range, look) in paragraph.rich.spans() {
        let (words, apart) = (&paragraph.rich.text[range], look.apart.unwrap_or(kind));
        match all.last_mut() { Some(last) if last.1 == apart => last.0 += words, _ => all.push((words.into(), apart)) }
    }
    all
}
/// What the words of a paragraph say of it themselves.
fn own(document: &Document, at: usize) -> Vec<(&str, Option<i16>)> { let rich = &document.paragraphs[at].rich; rich.spans().map(|(range, look)| (&rich.text[range], look.apart)).collect() }

/// A file with a heading of these words and a paragraph of the text: what the style of headings says of them, and they themselves.
fn file(format: Format, heading: Option<i16>, words: &[(Option<i16>, &str)]) -> Vec<u8> {
    let bytes = made(&of("# Head\n\nthe text, which has more words than those\n"), format).bytes;
    let between = |text: &str, from: &str, to: &str| { let at = text.find(from).unwrap(); at..at + text[at..].find(to).unwrap() + to.len() };
    if format == Format::Docx {
        let says = |apart: Option<i16>| apart.map_or(String::new(), |apart| format!("<w:spacing w:val=\"{apart}\"/>"));
        let runs: String = words.iter().map(|(apart, words)| format!("<w:r><w:rPr>{}</w:rPr><w:t>{words}</w:t></w:r>", says(*apart))).collect();
        let (mut body, mut styles) = (part(&bytes, "word/document.xml"), part(&bytes, "word/styles.xml"));
        let (begins, style) = (body.find("<w:p>").unwrap(), between(&styles, "<w:style w:type=\"paragraph\" w:styleId=\"Heading1\"", "</w:style>"));
        let ends = begins + body[begins..].find("</w:p>").unwrap() + 6;
        body.replace_range(begins..ends, &format!("<w:p><w:pPr><w:pStyle w:val=\"Heading1\"/></w:pPr>{runs}</w:p>"));
        styles.replace_range(style, &format!("<w:style w:type=\"paragraph\" w:styleId=\"Heading1\"><w:name w:val=\"heading 1\"/><w:basedOn w:val=\"Normal\"/><w:rPr>{}</w:rPr></w:style>", says(heading)));
        return with(&bytes, &[("word/document.xml", &body), ("word/styles.xml", &styles)]);
    }
    let says = |apart: Option<i16>| apart.map_or(String::new(), |apart| format!(" fo:letter-spacing=\"{}\"", if apart == 0 { "normal".into() } else { crate::styles::between(apart) + "pt" }));
    let spans: String = words.iter().enumerate().map(|(nth, (_, words))| format!("<text:span text:style-name=\"W{nth}\">{words}</text:span>")).collect();
    let all: String = words.iter().enumerate().map(|(nth, (apart, _))| format!("<style:style style:name=\"W{nth}\" style:family=\"text\"><style:text-properties{}/></style:style>", says(*apart))).collect();
    let (mut body, mut styles) = (part(&bytes, "content.xml"), part(&bytes, "styles.xml"));
    let (head, style) = (between(&body, "<text:h ", "</text:h>"), between(&styles, "<style:style style:name=\"Heading_20_1\"", "</style:style>"));
    body.replace_range(head, &format!("<text:h text:style-name=\"Heading_20_1\" text:outline-level=\"1\">{spans}</text:h>"));
    let body = body.replace("<office:automatic-styles/>", "<office:automatic-styles></office:automatic-styles>").replacen("<office:automatic-styles>", &(String::from("<office:automatic-styles>") + &all), 1);
    styles.replace_range(style, &format!("<style:style style:name=\"Heading_20_1\" style:display-name=\"Heading 1\" style:family=\"paragraph\" style:parent-style-name=\"Standard\" style:default-outline-level=\"1\"><style:text-properties{}/></style:style>", says(heading)));
    with(&bytes, &[("content.xml", &body), ("styles.xml", &styles)])
}
const PARTS: [&str; 4] = ["word/document.xml", "word/styles.xml", "content.xml", "styles.xml"];
fn parts(format: Format) -> &'static [&'static str] { if format == Format::Docx { &PARTS[..2] } else { &PARTS[2..] } }

#[test]
fn braces_and_kinds_say_it() {
    let text = "---\nwrite: 2\nwrite-heading-1: spacing=1.5pt\n---\n\n# Head\n\none [two]{spacing=-0.5pt} [three]{size=14.5pt spacing=2pt} four\n";
    let mut document = of(text);
    assert_eq!(own(&document, 1), [("one ", None), ("two", Some(-10)), (" ", None), ("three", Some(40)), (" four", None)]);
    assert_eq!((seen(&document, 0), document.styles.said()), (vec![("Head".into(), 30)], vec![("heading-1", String::from("spacing=1.5pt"))]));
    assert_eq!(writing::write(&document).text, text);
    for paragraph in &mut document.paragraphs { paragraph.origin = None; }
    assert_eq!(writing::write(&document).text, text);
    for odd in ["spacing=1", "spacing=101pt", "spacing=-21pt", "spacing=pt", "spacing=--1pt", "spacing=normal", "spacing"] {
        let text = format!("---\nwrite: 2\n---\n\n[a]{{{odd}}}\n");
        assert_eq!(own(&of(&text), 0), [(&*format!("[a]{{{odd}}}"), None)]);
        let text = format!("---\nwrite: 2\nwrite-body: {odd}\n---\n\na\n");
        assert!(!of(&text).own, "{odd}");
    }
    // A text of another program has no such braces.
    assert_eq!(own(&of("[a]{spacing=1pt}\n"), 0), [("[a]{spacing=1pt}", None)]);
    for (text, want) in [("1,5", Some(30)), (" -0.5 ", Some(-10)), ("−2", Some(-40)), ("0", Some(0)), ("-0", Some(0)), ("", None), ("-", None), ("- 1", None), ("1 2", None), ("9999", None)] { assert_eq!(from_between(text).filter(|n| crate::styles::APART.contains(n)), want, "{text:?}"); }
    for n in crate::styles::APART { assert_eq!(from_between(&between(n)), Some(n)); }
}

/// As far apart as most words of a kind are the kind's are, and none is seen otherwise for that.
#[test]
fn a_kind_is_as_most_of_its_words() {
    let mut document = of("---\nwrite: 2\n---\n\n# [Head]{spacing=1pt}\n\n[Most of the words here are so,]{spacing=-0.5pt} few not.\n");
    document.source = Source { format: Format::Docx, ..Source::default() };
    assert_eq!(writing::write(&document).text, "---\nwrite: 2\nwrite-body: spacing=-0.5pt\nwrite-heading-1: spacing=1pt\n---\n\n# Head\n\nMost of the words here are so,[ few not.]{spacing=0pt}\n");
    for seed in 0..random::rounds(600) {
        let mut document = random::any(seed);
        if seed % 2 == 0 { for run in document.paragraphs.iter_mut().filter(|p| !p.raw()).flat_map(|p| &mut p.rich.runs) { if run.look.apart.is_none() && run.look.marks & CODE == 0 { run.look.apart = Some(20); } } }
        document.source = Source { format: Format::Docx, ..Source::default() };
        let all = |document: &Document| (0..document.paragraphs.len()).filter(|nth| !document.paragraphs[*nth].raw() && !usual::noted(&document.paragraphs[*nth])).map(|nth| {
            let words = |rich: &Rich| rich.spans().filter(|(_, look)| look.marks & CODE == 0 && look.object == 0).flat_map(|(range, look)| rich.text[range].split_whitespace().map(move |word| (String::from(word), look.apart)).collect::<Vec<_>>()).collect::<Vec<_>>();
            let kind = document.styles.manner(&document.paragraphs[nth]).apart;
            words(&document.paragraphs[nth].rich).into_iter().map(|(word, apart)| (word, apart.unwrap_or(kind))).collect::<Vec<_>>()
        }).collect::<Vec<_>>();
        let was = all(&document);
        let mut paragraphs = document.paragraphs.clone();
        document.styles = usual::led(&document.styles, &mut paragraphs);
        document.paragraphs = paragraphs;
        assert_eq!(all(&document), was, "seed {seed}");
    }
}

#[test]
fn office_files_say_it_by_words_and_by_kinds() {
    for format in KINDS {
        let bytes = file(format, Some(30), &[(None, "one"), (Some(0), "two"), (Some(-10), "three"), (Some(30), "four")]);
        let mut document = opened(&bytes, format);
        assert!(document.styles.said().iter().any(|(name, says)| *name == "heading-1" && says.split(' ').any(|one| one == "spacing=1.5pt")), "{:?}", document.styles.said());
        assert_eq!(own(&document, 0)[..3], [("one", None), ("two", Some(0)), ("three", Some(-10))]);
        assert_eq!(seen(&document, 0), [("one".into(), 30), ("two".into(), 0), ("three".into(), -10), ("four".into(), 30)]);
        assert_eq!(files::in_words(&files::unshown(&document)), [] as [&str; 0]);
        // Nothing is touched: nothing of it is another one.
        let same = made(&document, format);
        for name in parts(format) { are_same(&part(&same.bytes, name), &part(&bytes, name), "as it was"); }
        // Words that say nothing any more are as their kind is.
        document.paragraphs[0].origin = None;
        document.paragraphs[0].rich.dress(0..15, |look| look.apart = None);
        let written = made(&document, format);
        assert!(written.lost.is_none() && written.left.is_empty(), "{:?}", written.left);
        let again = opened(&written.bytes, format);
        // A run that says what its kind has keeps it.
        assert!(seen(&again, 0).iter().all(|(_, apart)| *apart == 30) && own(&again, 0).iter().all(|(words, apart)| apart.is_none() || *words == "four"), "{:?}", own(&again, 0));
    }
}

/// Whatever a kind says in a file, here or of its words, what is set is what is read again.
#[test]
fn office_files_are_written_with_it() {
    for format in KINDS { for was in [None, Some(30)] { for run in [None, Some(0), Some(30)] { for now in ["", "spacing=0pt", "spacing=1.5pt", "spacing=-1pt"] { for body in ["", "spacing=0.5pt"] { for mark in [None, Some(0), Some(30), Some(-7)] {
        let mut document = opened(&file(format, was, &[(run, "one"), (None, "two")]), format);
        document.styles = Styles::default();
        if !now.is_empty() { document.styles.takes("heading-1", now).unwrap(); }
        if !body.is_empty() { document.styles.takes("body", body).unwrap(); }
        let p = &mut document.paragraphs[0];
        p.rich.dress(0..3, |look| look.apart = mark);
        p.rich.dress(3..6, |look| look.apart = None);
        p.origin = None;
        let want = seen(&document, 0);
        let written = made(&document, format);
        let case = format!("{format:?} {was:?} {run:?} {now} {body} {mark:?}: {}", { let text = part(&written.bytes, parts(format)[0]); text[text.find("one").unwrap().saturating_sub(300)..][..320].to_string() });
        assert!(written.left.is_empty(), "{:?} {case}", written.left);
        let again = opened(&written.bytes, format);
        assert_eq!((seen(&again, 0), seen(&again, 1)), (want, seen(&document, 1)), "{case}");
        assert!(crate::office::looks::same(&again.styles, &document.styles), "{:?} {case}", again.styles.said());
    } } } } } }
}

/// What no document here has is as much as it can be, and what says nothing that is a length is as usual.
#[test]
fn office_files_say_what_cannot_be() {
    let bytes = file(Format::Docx, None, &[(Some(32_000), "one"), (Some(-32_000), "two")]);
    assert_eq!(seen(&opened(&bytes, Format::Docx), 0), [("one".into(), 2000), ("two".into(), -400)]);
    let of = |value: &str| {
        let bytes = file(Format::Odt, None, &[(Some(7), "one")]);
        let body = part(&bytes, "content.xml").replace("fo:letter-spacing=\"0.35pt\"", &format!("fo:letter-spacing=\"{value}\""));
        opened(&with(&bytes, &[("content.xml", &body)]), Format::Odt).paragraphs[0].rich.look(0).apart
    };
    assert_eq!(["0.35pt", "0.5mm", "-0.0071in", "normal", "50%", "", "x", "900cm", "-90cm"].map(of), [Some(7), Some(28), Some(-10), Some(0), None, Some(0), Some(0), Some(2000), Some(-400)]);
}

#[test]
fn a_web_page_says_it() {
    let text = "---\nwrite: 2\nwrite-body: spacing=0.5pt\nwrite-heading-1: spacing=0pt\n---\n\n# Head\n\none [two]{spacing=-0.5pt} [three]{size=14.5pt spacing=2pt} four\n";
    let document = of(text);
    let page = hypertext::page(&document, "a", &|to| to.into(), &|_| None, hypertext::BARE).text;
    assert!(page.contains("<span style=\"letter-spacing:-0.5pt\">two</span>") && page.contains("letter-spacing:2pt") && page.contains(";letter-spacing:0.5pt") && page.contains(";letter-spacing:normal"), "{page}");
    let (again, _) = files::read(page.as_bytes()).unwrap();
    assert_eq!((own(&again, 1), &again.styles), (own(&document, 1), &document.styles));
    // A document that says nothing of it has no word of it in its page.
    assert!(!hypertext::page(&of("# a\n\nb\n"), "a", &|to| to.into(), &|_| None, hypertext::BARE).text.contains("letter-spacing"));
}

/// The lines of a document: each glyph with its first character, where it begins and how much of the line it takes.
fn lines(text: &str) -> Vec<Vec<(char, i32, i32)>> {
    let document = of(&format!("---\nwrite: 2\n---\n\n{text}\n"));
    let none = |_: &str| None;
    let set = Setting::new(&document, &none);
    let (mut pager, mut fonts, mut all) = (Pager::new(&set), Fonts::new(), Vec::new());
    while let Some(page) = pager.next(&set, &mut fonts) { for piece in page.pieces.into_iter().map(|put| put.piece) { if let What::Line { text, nth, .. } = piece.what {
        let (chars, sets) = text.glyphs(&text.lines[nth], &mut fonts);
        all.push(sets.iter().map(|set| (chars[set.at], set.x, set.advance)).collect());
    } } }
    all
}

#[test]
fn pages_show_it() {
    let (plain, wide) = (&lines("word end")[0], &lines("[word]{spacing=2pt} end")[0]);
    for (nth, (a, b)) in plain.iter().zip(wide).enumerate() { assert_eq!((b.0, b.1 - a.1), (a.0, nth.min(4) as i32 * 2 * POINT), "{plain:?}\n{wide:?}"); }
    assert_eq!(wide.len(), plain.len());
    let close = &lines("[word]{spacing=-0.5pt} end")[0];
    assert!(close.iter().zip(plain).enumerate().all(|(nth, (a, b))| b.1 - a.1 == nth.min(4) as i32 * POINT / 2), "{close:?}");
    // Letters that are one sign together are not when they are apart, and a sign above a letter stays there.
    let (one, apart) = (&lines("office")[0], &lines("[office]{spacing=1pt}")[0]);
    assert!(one.len() < 6 && apart.iter().map(|glyph| glyph.0).eq("office".chars()), "{one:?}\n{apart:?}");
    let (one, apart) = (&lines("xe\u{323}\u{301}x")[0], &lines("[xe\u{323}\u{301}x]{spacing=1pt}")[0]);
    assert_eq!(one.len(), apart.len());
    for (nth, (a, b)) in one.iter().zip(apart).enumerate() { assert_eq!(b.1 - a.1, if nth == 0 { 0 } else if nth + 1 < one.len() { POINT } else { 2 * POINT }, "{one:?}\n{apart:?}"); }
    // None goes back behind the one before it.
    let back = &lines("[iiiWi]{spacing=-20pt}")[0];
    assert!(back.iter().all(|glyph| glyph.1 == 0 && glyph.2 == 0), "{back:?}");
    // Lines are as full as they can be: fewer words go into one, and the dots a tab leads to stay.
    let long = "words of a long line ".repeat(12);
    assert!(lines(&format!("[{}]{{spacing=3pt}}", long.trim())).len() > lines(long.trim()).len());
    let at = |line: &[(char, i32, i32)]| line.last().unwrap().1;
    assert_eq!(at(&lines("a\tb")[0]), at(&lines("[a]{spacing=2pt}\tb")[0]));
    // The lines are as long as the paper leaves room for.
    for line in lines(&format!("{{align=justify}}\n[{}]{{spacing=3pt}}", long.trim())).iter().rev().skip(1) { let (_, x, wide) = line.iter().rev().find(|glyph| glyph.0 != ' ').unwrap(); assert!((x + wide - crate::pages::long(1650)).abs() < 4 * POINT, "{}", x + wide); }
    // A program's text keeps its columns.
    let code = |kind: &str| { let document = of(&format!("---\nwrite: 2\n{kind}---\n\n```\nab\n```\n")); let none = |_: &str| None; let set = Setting::new(&document, &none); let (mut pager, mut fonts) = (Pager::new(&set), Fonts::new()); let page = pager.next(&set, &mut fonts).unwrap(); page.pieces.into_iter().find_map(|put| match put.piece.what { What::Line { text, nth, .. } => Some(text.glyphs(&text.lines[nth], &mut fonts).1[1].x), _ => None }).unwrap() };
    assert_eq!(code(""), code("write-code: spacing=3pt\n"));
}

/// What a paragraph's own words, its kind and its number are made of is one: the number of a heading is as far apart as it is.
#[test]
fn numbers_of_headings_have_it_too() {
    let line = |kind: &str| { let document = of(&format!("---\nwrite: 2\nwrite-heading-1: {kind}number=\"Part %1\"\n---\n\n# Ab\n")); let none = |_: &str| None; let set = Setting::new(&document, &none); let (mut pager, mut fonts) = (Pager::new(&set), Fonts::new()); let page = pager.next(&set, &mut fonts).unwrap(); page.pieces.into_iter().find_map(|put| match put.piece.what { What::Line { text, nth, .. } => Some(text.glyphs(&text.lines[nth], &mut fonts).1), _ => None }).unwrap() };
    let (plain, wide) = (line(""), line("spacing=1pt "));
    assert_eq!((wide[1].x - plain[1].x, wide[3].x - plain[3].x), (POINT, 3 * POINT));
}

#[test]
fn dialogs_change_it() {
    let mut s = open("one two\n\n# head\n");
    let words = |s: &Screen| own(&s.editor.document, 0).iter().map(|(words, apart)| format!("{words}:{}", apart.map_or("-".into(), between))).collect::<Vec<_>>().join("|");
    s.key(key(KEY_RIGHT, MOD_CTRL | MOD_SHIFT));
    let ask = |s: &mut Screen, answer: &str| { press(s, f(2)); for _ in 0..13 { press(s, KEY_DOWN); } for _ in 0..6 { press(s, KEY_BACKSPACE); } typed(s, answer); };
    ask(&mut s, "1,5\n");
    assert_eq!(words(&s), "one :1.5|two:-");
    assert!(s.status().contains("LOOK=letters 1.5 pt apart") || s.status().contains("letters_1.5_pt_apart"), "{}", s.status());
    for wrong in ["101\n", "-21\n", "x\n"] { ask(&mut s, wrong); assert!(s.status().contains("DIALOG=FORM") && draw(&mut s, 100, 40).0.join("\n").contains("letters are -20 to 100 points farther apart"), "{}", s.status()); press(&mut s, KEY_ESC); }
    ask(&mut s, "-0.5\n");
    assert_eq!(words(&s), "one :-0.5|two:-");
    ask(&mut s, "\n");
    assert_eq!(words(&s), "one two:-");
    // A kind, and the body after all others that say nothing of it.
    restyled(&mut s, HEADING, &[(14, "1.5")]);
    assert_eq!(s.editor.document.styles.said(), [("heading-1", String::from("spacing=1.5pt"))]);
    assert!(s.status().contains("Heading 1: Serif 18, letters 1.5 pt apart, bold"), "{}", s.status());
    restyled(&mut s, BODY, &[(13, "-0,5")]);
    assert_eq!((s.editor.document.styles.of(HEADING).apart, s.editor.document.styles.of(HEADING + 1).apart), (30, -10));
    restyled(&mut s, HEADING, &[(14, "")]);
    assert_eq!(s.editor.document.styles.of(HEADING).apart, -10);
    restyled(&mut s, BODY, &[(13, "")]);
    assert!(s.editor.document.styles == Styles::default());
    for (answer, why) in [("wide", "how far apart is a number of points, as 1 or -0.5"), ("200", "letters are -20 to 100 points farther apart")] {
        restyled(&mut s, HEADING, &[(14, answer)]);
        let rows = draw(&mut s, 100, 40).0.join("\n");
        assert!(s.status().contains("DIALOG=FORM") && rows.contains(why), "{answer}\n{rows}");
        press(&mut s, KEY_ESC);
    }
    while s.editor.undo(false) {}
    assert!(words(&s) == "one two:-" && !s.editor.modified());
}
