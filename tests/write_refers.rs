//! References in the text (000-APP-0377): what they say of headings and captions, how they follow these, how files have them, and
//! where they are seen, for tests/write_screen_host.rs.
use super::*;
use crate::captioned::{body, read, with, BOTH};
use crate::contents;
use crate::editing::{Done, Editor};
use crate::refers;
use crate::ruled::pages;
use crate::{hypertext, pdf};

const FRONT: &str = "---\nwrite: 2\nwrite-heading-1: number=\"Chapter %1.\"\nwrite-heading-2: number=\"%1.%2.\"\n---\n\n";
fn text(s: &Screen) -> String { let text = super::text(s); text.strip_prefix(FRONT).map_or(text.clone(), Into::into) }
fn own(text: &str) -> Document { files::read(format!("{FRONT}{text}").as_bytes()).unwrap().0 }
fn refer(to: &str, by: &str) -> String { format!("[#]{{.reference to=\"{to}\" by={by}}}") }
/// The words of those paragraphs that have references, as they are seen.
fn told(document: &Document) -> Vec<String> {
    let has = |p: &&Paragraph| p.rich.runs.iter().any(|run| matches!(document.get(run.look.object), Some(Thing::Refer { .. })));
    document.paragraphs.iter().filter(has).map(|p| clip::words(document, p)).collect()
}
/// A document with a heading `one`, one under it `two`, and a caption `three`; and a paragraph with everything that can be said of each.
fn all() -> String {
    let every = |name: &str, ways: &[&str]| ways.iter().map(|by| refer(name, by)).collect::<Vec<_>>().join("|");
    format!("{{#one}}\n# One *more*\n\n{{#two}}\n## Two\n\n{{#three .caption}}\nFigure [#]{{.number of=\"Figure\"}}. A bridge\n\n{}\n\n{}\n\n{}\n", every("one", &["number", "words", "page"]), every("two", &["number", "words", "page"]), every("three", &["number", "digits", "words", "rest", "page"]))
}

#[test]
fn references_say_what_is_there() {
    let document = own(&all());
    assert_eq!(told(&document), ["Chapter 1|One more|[page]", "1.1|Two|[page]", "Figure 1|1|Figure 1. A bridge|A bridge|[page]"]);
    assert_eq!(writing::write(&document).text, format!("{FRONT}{}", all()));
    // Those that lead nowhere, and those that ask for what is not there.
    let lost = |text: &str| told(&own(text)).join(" ");
    assert_eq!(lost(&format!("{} {}\n", refer("no", "number"), refer("no", "page"))), "?? ??");
    assert_eq!(lost(&format!("{{#a}}\n### Without a number\n\n{} {}\n\n", refer("a", "number"), refer("a", "digits"))), "?? ??");
    assert_eq!(lost(&format!("{{#a}}\nText\n\n{} {}\n", refer("a", "words"), refer("a", "rest"))), "Text ??");
    // Of two with one name the first is meant.
    assert_eq!(lost(&format!("{{#a}}\nText\n\n{{#a}}\nOther\n\n{}\n", refer("a", "words"))), "Text");
    // A heading that says another's number, and words that say themselves.
    let document = own(&format!("{{#a}}\n# A\n\n{{#b}}\n# As in {}, {}\n\n{} {}\n", refer("a", "number"), refer("b", "words"), refer("b", "words"), refer("a", "words")));
    assert_eq!(told(&document), ["As in Chapter 1, As in Chapter 1,", "As in Chapter 1, A"]);
    // Neither notes nor pictures, and one line.
    assert_eq!(lost(&format!("{{#a}}\nA[^n] ![x](x.png) b\\\nc\n\n{}\n\n[^n]:\n    Note\n", refer("a", "words"))), "A b c");
    // What is no name, or not all of it, stays as the words it is; so does all in a text that is not ours.
    for odd in ["[#]{.reference to=\"a b\" by=number}", "[#]{.reference to=\"a\" by=colour}", "[#]{.reference by=number}", "[#]{to=\"a\" by=number}"] { assert!(told(&own(&format!("{odd}\n"))).is_empty(), "{odd}"); }
    assert!(told(&files::read(b"[#]{.reference to=\"a\" by=number}\n").unwrap().0).is_empty());
    assert!(refers::sound("fig:a-1.2_Б") && !refers::sound("-a") && !refers::sound("") && !refers::sound("a b") && !refers::sound(&"a".repeat(65)));
    for (from, to) in [("a b", "a_b"), ("-a", "_-a"), ("", "_"), ("Глава 1", "Глава_1")] { assert_eq!(refers::named(from), to); assert!(refers::sound(to)); }
    let long = refers::named(&"é ".repeat(200));
    assert!(refers::sound(&long) && long.chars().count() == refers::LONGEST);
    // In a cell the signs of a table are said otherwise.
    let table = format!("{{#a}}\n# A\n\n| {} | b |\n| --- | --- |\n| c | d |\n", refer("a", "words"));
    assert_eq!((told(&own(&table)), writing::write(&own(&table)).text), (vec!["A".to_string()], format!("{FRONT}{table}")));
}

#[test]
fn a_reference_is_put_in() {
    let mut s = open(&format!("{FRONT}# One\n\nSee \n\n{{.caption}}\nFigure [#]{{.number of=\"Figure\"}}. A bridge\n"));
    s.editor.put_cursor(1, 3);
    typed(&mut s, " ");
    menu(&mut s, "Insert", "Reference");
    assert!(said(&mut s).contains("DIALOG=TARGETS"), "{}", said(&mut s));
    for row in ["Chapter 1. One", "Figure 1. A bridge"] { assert!(page(&mut s, 90, 40).iter().any(|line| line.contains(row)), "{row}"); }
    // The next one after the cursor is chosen.
    press(&mut s, KEY_ENTER);
    assert!(page(&mut s, 90, 40).iter().any(|line| line.contains("Its word and number: Figure 1")), "{:#?}", page(&mut s, 90, 40));
    press(&mut s, KEY_ENTER);
    let caption = "{#ref-1 .caption}\nFigure [#]{.number of=\"Figure\"}. A bridge\n";
    assert_eq!(text(&s), format!("# One\n\nSee {}\n\n{caption}", refer("ref-1", "number")));
    assert!(said(&mut s).contains("LOOK=reference number"), "{}", said(&mut s));
    assert!(page(&mut s, 80, 30).iter().any(|row| row.contains("See Figure 1")));
    // Another one at its place: the list is at what it leads to, and the form at what it says.
    menu(&mut s, "Insert", "Reference");
    press(&mut s, KEY_ENTER);
    typed(&mut s, "\t");
    press(&mut s, KEY_ENTER);
    assert_eq!(text(&s), format!("# One\n\nSee {}\n\n{caption}", refer("ref-1", "number")));
    // It leads there.
    press(&mut s, f(11));
    assert_eq!(s.editor.cursor().paragraph, 2);
    // One step back takes the reference and the name.
    assert!(s.editor.undo(false));
    assert!(s.editor.undo(false));
    assert_eq!(text(&s), "# One\n\nSee\\ \n\n{.caption}\nFigure [#]{.number of=\"Figure\"}. A bridge\n".replace("\\ ", "&#32;"));
    // Nowhere to lead to; in code; and where what it leads to would go with what is selected.
    let mut s = open("a\n");
    menu(&mut s, "Insert", "Reference");
    assert!(said(&mut s).contains("WRONG="), "{}", said(&mut s));
    let mut e = Editor::new(own("# A\n\n```\ncode\n```\n\nb\n"));
    e.put_cursor(1, 0);
    assert!(e.refer(0, By::Words).is_err());
    e.put_cursor(2, 1);
    assert!(e.refer(1, By::Words).is_err() && e.refer(9, By::Words).is_err());
    assert_eq!(e.refer(0, By::Words), Ok::<(), &str>(()) as Done);
    assert_eq!(told(&e.document), ["bA"]);
}

#[test]
fn references_follow_what_is_done() {
    let mut e = Editor::new(own(&all()));
    let was = told(&e.document);
    // Another heading before all, and another word in one.
    e.put_cursor(0, 0);
    e.enter().unwrap();
    e.put_cursor(0, 0);
    for c in "New".chars() { e.typed(c).unwrap(); }
    e.kind(Kind::Heading(1)).unwrap();
    assert_eq!(e.document.paragraphs[1].name.as_str(), "one");
    assert!(e.document.paragraphs[0].name.is_empty());
    assert_eq!(told(&e.document)[..2], ["Chapter 2|One more|[page]", "2.1|Two|[page]"]);
    e.put_cursor(2, 3);
    for c in " and".chars() { e.typed(c).unwrap(); }
    assert_eq!(told(&e.document)[1], "2.1|Two and|[page]");
    // The first half of a heading keeps its name.
    e.put_cursor(2, 3);
    e.enter().unwrap();
    assert_eq!((told(&e.document)[1].as_str(), e.document.paragraphs[2].name.as_str(), e.document.paragraphs[3].name.as_str()), ("2.1|Two|[page]", "two", ""));
    // Gone with its paragraph, back with a step back.
    let steps = e.steps().0;
    e.go(Place { paragraph: 2, at: 0 }, false);
    e.go(Place { paragraph: 4, at: 0 }, true);
    e.step(|e| e.erase_selected().map(|_| ())).unwrap();
    assert_eq!(told(&e.document)[1], "??|??|??");
    for _ in 0..steps { e.undo(false); }
    while e.undo(false) {}
    assert_eq!(told(&e.document), was);
    while e.undo(true) {}
    assert_eq!(told(&e.document)[1], "??|??|??");
}

#[test]
fn copies_have_names_of_their_own() {
    let mut e = Editor::new(own(&all()));
    let last = e.document.paragraphs.len() - 1;
    // All of it once more: the copy leads to itself.
    e.select_all();
    let taken = e.taken().unwrap();
    e.go(Place { paragraph: last, at: e.document.paragraphs[last].text().len() }, false);
    e.enter().unwrap();
    e.paste(&taken).unwrap();
    let names: Vec<&str> = e.document.paragraphs.iter().map(|p| p.name.as_str()).filter(|name| !name.is_empty()).collect();
    assert_eq!(names, ["one", "two", "three", "ref-1", "ref-2", "ref-3"]);
    assert_eq!(told(&e.document)[3..], ["Chapter 2|One more|[page]", "2.1|Two|[page]", "Figure 2|2|Figure 2. A bridge|A bridge|[page]"]);
    // A heading alone comes without its name; one that was cut has it where it is put in.
    let mut e = Editor::new(own(&all()));
    e.go(Place { paragraph: 0, at: 0 }, false);
    e.go(Place { paragraph: 1, at: 0 }, true);
    let taken = e.taken().unwrap();
    e.go(Place { paragraph: 1, at: 0 }, false);
    e.paste(&taken).unwrap();
    // The heading that the selection ended in came along, empty.
    assert_eq!(told(&e.document)[1], "2.2|Two|[page]");
    assert_eq!(e.document.paragraphs.iter().filter(|p| p.name.as_str() == "one").count(), 1);
    let mut e = Editor::new(own(&all()));
    e.go(Place { paragraph: 0, at: 0 }, false);
    e.go(Place { paragraph: 1, at: 0 }, true);
    let taken = e.taken().unwrap();
    e.step(|e| e.erase_selected().map(|_| ())).unwrap();
    assert_eq!(told(&e.document)[0], "??|??|??");
    let last = e.document.paragraphs.len() - 1;
    e.go(Place { paragraph: last, at: e.document.paragraphs[last].text().len() }, false);
    e.enter().unwrap();
    e.paste(&taken).unwrap();
    // The heading under it stands first now, and counts as one of a chapter.
    assert_eq!(told(&e.document)[0], "Chapter 2|One more|[page]");
}

/// The lines of a page, once all pages are made.
fn words(s: &mut Screen, page: usize) -> Vec<String> {
    said(s);
    while s.works().is_some() {}
    s.desk.as_mut().unwrap().with(&s.editor.document, |desk, set| desk.leaf(page, set).unwrap().spots.iter().filter_map(|spot| spot.line.as_ref()).map(|(text, nth)| { let line = &text.lines[*nth]; text.chars[line.from..line.to].iter().collect::<String>().trim_end().to_string() }).collect())
}

#[test]
fn pages_tell_where_things_are() {
    let line = |names: &[&str]| names.iter().map(|to| refer(to, "page")).collect::<Vec<_>>().join(" ");
    let text = format!("{}\n\n{{#here}}\n# Here\n\n{{#far page-break}}\n# Far\n\n{}\n\n{{#image .caption page-break}}\nFigure [#]{{.number of=\"Figure\"}}. End\n\n[^page-foot]:\n    See {}\n", line(&["far", "here", "image", "no"]), line(&["far"]), line(&["image"]));
    let document = own(&text);
    let contents = contents::Contents::new(&document);
    assert!(contents.paged() && !contents.any());
    assert_eq!(writing::write(&document).text, format!("{FRONT}{text}"));
    let mut s = pages(&format!("{FRONT}{text}"));
    assert_eq!([0, 1, 2].map(|page| words(&mut s, page).join("; ")), ["2 1 3 ??; Chapter 1. Here; See 3", "Chapter 2. Far; 2; See 3", "Figure 1. End; See 3"]);
    // Another page before them.
    s.editor.put_cursor(1, 0);
    assert_eq!(s.editor.new_page(), Ok(()));
    assert_eq!([0, 1, 2, 3].map(|page| words(&mut s, page).join("; ")), ["3 2 4 ??; See 4", "Chapter 1. Here; See 4", "Chapter 2. Far; 3; See 4", "Figure 1. End; See 4"]);
    // The same in a file of its own, and among the words that are copied.
    assert_eq!(pdf::pages(&s.editor.document, &|_, _| None), [2, 3, 4].map(|nth| Some(crate::ends::Folio::of(nth))));
    assert_eq!(told(&s.editor.document)[0], "[page] [page] [page] ??");
    // Beside a list of contents, whose lines are the headings only.
    let mut s = pages(&format!("{FRONT}{{.contents levels=1}}\nContents\n\n{text}"));
    assert_eq!(words(&mut s, 0), ["Contents", "2 1 3 ??", "Chapter 1. Here", "See 3"]);
    let leaf = s.desk.as_mut().unwrap().with(&s.editor.document, |desk, set| desk.leaf(0, set)).unwrap();
    assert_eq!(leaf.listed.iter().map(|one| (one.head, one.line)).collect::<Vec<_>>(), [(0, 0), (1, 0)]);
}

#[test]
fn a_web_page_has_them_as_links() {
    let document = own(&all());
    let html = |document: &Document| hypertext::page(document, "a", &|from| from.into(), &|_| None, hypertext::BARE);
    let page = html(&document);
    for part in ["<h1 id=\"one\" data-write=\"#one\">", "<a href=\"#one\" data-reference=\"one number\">Chapter 1</a>|<a href=\"#one\" data-reference=\"one words\">One more</a>|</p>", "<p class=\"caption\" id=\"three\"", "data-reference=\"three rest\">A bridge</a>"] { assert!(page.text.contains(part), "{part}\n{}", page.text); }
    assert!(page.left.iter().any(|(what, _)| what.contains("numbers of pages")), "{:?}", page.left);
    // Read again it is the same but for the pages, which it has not.
    let again = files::read_named(page.text.as_bytes(), files::Named::Page).unwrap().0;
    let paged = |text: String| ["one", "two", "three"].iter().fold(text, |text, name| text.replace(&refer(name, "page"), ""));
    assert_eq!(writing::write(&again).text, paged(format!("{FRONT}{}", all())));
    // A place that something else has gets another name.
    let page = html(&own(&format!("# One\n\n{{#one}}\n# Two\n\n[a](#one) {}\n", refer("one", "words"))));
    assert!(page.text.contains("<h1 id=\"one\">") && page.text.contains("<h1 id=\"one-1\" data-write=\"#one\">") && page.text.contains("<a href=\"#one-1\" data-reference=\"one words\">Two</a>"), "{}", page.text);
}

/// A file of a document, in which nothing is lost; and what is told of it.
fn made(document: &Document, format: Format) -> (Vec<u8>, Vec<String>) {
    let written = files::written(document, format, None, &|_, _| None, &|document| pdf::pages(document, &|_, _| None)).unwrap();
    assert!(written.lost.is_none(), "{:?}", written.left);
    (written.bytes, written.left.iter().map(|(what, _)| what.clone()).collect())
}
/// The names of paragraphs are the first ones that are free, whatever a file called them.
fn renamed(document: &Document) -> String {
    let mut document = document.clone();
    let names: std::collections::BTreeMap<String, String> = document.paragraphs.iter().filter(|p| !p.name.is_empty()).enumerate().map(|(nth, p)| (p.name.text(), format!("n{}", nth + 1))).collect();
    for p in &mut document.paragraphs { if let Some(name) = names.get(p.name.as_str()) { p.name = name.clone().into(); } }
    for thing in &mut document.things { if let Thing::Refer { to, .. } = thing { *to = names[to].clone(); } }
    let text = writing::write(&document.loosened(false)).text;
    text[text.rfind("\n---\n\n").map_or(0, |at| at + 6)..].into()
}

#[test]
fn files_have_references() {
    let document = own(&all());
    let own_names = all().replace("one", "n1").replace("two", "n2").replace("three", "n3");
    for format in BOTH {
        let (file, left) = made(&document, format);
        assert!(left.is_empty(), "{left:?}");
        let text = body(&file);
        let wanted: &[&str] = if format == Format::Docx {
            &[" REF one \\n \\h ", " REF one \\h ", " PAGEREF one \\h ", " REF two \\n \\h ", " REF _Ref100000001 \\h ", "<w:bookmarkStart w:id=\"1\" w:name=\"one\"/>", ">Figure 1. A bridge<", ">1.1<"]
        } else {
            &["<text:bookmark-start text:name=\"one\"/>", "<text:bookmark-ref text:reference-format=\"number-no-superior\" text:ref-name=\"two\">1.1</text:bookmark-ref>", "<text:bookmark-ref text:reference-format=\"text\" text:ref-name=\"one\">One more</text:bookmark-ref>", "<text:sequence-ref text:reference-format=\"category-and-value\" text:ref-name=\"refFigure0\">Figure 1</text:sequence-ref>", "<text:sequence-ref text:reference-format=\"page\" text:ref-name=\"refFigure0\">1</text:sequence-ref>", "text:reference-format=\"caption\" text:ref-name=\"refFigure0\">A bridge<"]
        };
        for one in wanted { assert!(text.contains(one), "{one}\n{text}"); }
        let mut again = read(&file);
        assert_eq!((told(&again), renamed(&again)), (told(&document), own_names.clone()));
        assert!(again.source.beside.is_empty(), "{:?}", again.source.beside);
        // Nobody changed it: it is the same file; and with another heading each says what is there now.
        assert_eq!(body(&made(&again, format).0), body(&file));
        let mut e = Editor::new(again);
        e.put_cursor(0, 0);
        e.enter().unwrap();
        e.put_cursor(0, 0);
        for c in "New".chars() { e.typed(c).unwrap(); }
        e.kind(Kind::Heading(1)).unwrap();
        let at = e.document.paragraphs[2].rich.text.find("Two").unwrap() + 3;
        e.put_cursor(2, at);
        for c in " and".chars() { e.typed(c).unwrap(); }
        let now = ["Chapter 2|One more|[page]", "2.1|Two and|[page]", "Figure 1|1|Figure 1. A bridge|A bridge|[page]"];
        assert_eq!(told(&e.document), now);
        let (file, left) = made(&e.document, format);
        assert!(left.is_empty(), "{left:?}");
        again = read(&file);
        assert_eq!(told(&again), now);
        assert!(again.source.beside.is_empty(), "{:?}", again.source.beside);
        let text = body(&file);
        for one in [">Chapter 2<", ">2.1<", ">Two and<"] { assert!(text.contains(one), "{one}\n{text}"); }
        // From one kind of file to the other, and to our own.
        let (file, left) = made(&again, if format == Format::Docx { Format::Odt } else { Format::Docx });
        assert!(left.is_empty(), "{left:?}");
        assert_eq!((told(&read(&file)), renamed(&read(&file))), (told(&again), renamed(&again)));
        assert_eq!(told(&files::read(writing::write(&again).text.as_bytes()).unwrap().0), now);
    }
}

#[test]
fn what_leads_nowhere_becomes_its_words() {
    let document = own(&format!("{{#a}}\n### No number\n\n{} {} {} {}\n", refer("no", "number"), refer("no", "page"), refer("a", "number"), refer("a", "words")));
    for format in BOTH {
        let (file, left) = made(&document, format);
        assert_eq!(left, ["references that lead nowhere, which become their words"]);
        let again = read(&file);
        assert_eq!(told(&again), ["?? ?? ?? No number"]);
        assert_eq!(again.paragraphs[1].rich.runs.iter().filter(|run| run.look.object != 0).count(), 1);
    }
    // One whose heading goes says nothing, and says it again when that is back.
    for format in BOTH {
        let again = read(&made(&own(&all()), format).0);
        let mut e = Editor::new(again);
        e.go(Place { paragraph: 1, at: 0 }, false);
        e.go(Place { paragraph: 2, at: 0 }, true);
        e.step(|e| e.erase_selected().map(|_| ())).unwrap();
        let (file, left) = made(&e.document, format);
        assert_eq!(left, ["references that lead nowhere, which become their words"]);
        assert!(body(&file).contains("??|??|??"));
        assert_eq!(told(&read(&file)), ["Chapter 1|One more|[page]", "Figure 1|1|Figure 1. A bridge|A bridge|[page]"]);
        assert!(e.undo(false));
        let (file, left) = made(&e.document, format);
        assert!(left.is_empty(), "{left:?}");
        assert_eq!(told(&read(&file)), told(&own(&all())));
    }
}

#[test]
fn other_references_stay_fields() {
    // Those of a head as well, which stay with it when the file is read once more.
    let document = own(&format!("{}\n[^page-head]: Head {}\n", all(), refer("one", "words")));
    let kept = |document: &Document| document.paragraphs.iter().flat_map(|p| p.rich.spans()).filter(|(_, look)| matches!(document.get(look.object), Some(Thing::Kept(kept)) if kept.what == "field")).count();
    // Of a .docx file: the ways that are ways here, and those that are not.
    let file = made(&document, Format::Docx).0;
    for (says, by, other) in [("REF two \\h", By::Words, "Two"), ("REF two", By::Words, "Two"), ("REF two \\r \\h", By::Number, "1.1"), ("REF two \\w \\h \\* MERGEFORMAT", By::Number, "1.1"), ("PAGEREF two", By::Page, "[page]"), ("pageref two \\* arabic", By::Page, "[page]")] {
        let changed = read(&with(&file, &|text| text.replace(" REF two \\n \\h ", &format!(" {says} "))));
        assert_eq!((told(&changed)[1].split('|').next(), kept(&changed)), (Some(other), 0), "{says}");
        let has = |p: &Paragraph| p.rich.runs.iter().any(|run| matches!(changed.get(run.look.object), Some(Thing::Refer { by: way, .. }) if *way == by));
        assert!(changed.paragraphs.iter().any(has), "{says}");
        // It keeps what it says when its paragraph is written again.
        let mut e = Editor::new(changed);
        let nth = e.document.paragraphs.iter().position(|p| p.name.is_empty() && p.rich.runs.iter().any(|run| matches!(e.document.get(run.look.object), Some(Thing::Refer { .. })))).unwrap() + 1;
        e.put_cursor(nth, 0);
        e.typed('x').unwrap();
        assert!(body(&made(&e.document, Format::Docx).0).contains(says), "{says}");
    }
    for says in ["REF two \\p \\h", "REF two \\f \\h", "REF two \\t \\n", "REF three \\n \\h", "REF no \\h", "PAGEREF no \\h", "PAGEREF two \\* ROMAN", "REF two \\d - \\h", "NOTEREF two \\h"] {
        let changed = with(&file, &|text| text.replace(" REF two \\n \\h ", &format!(" {says} ")));
        let document = read(&changed);
        assert_eq!((kept(&document), told(&document)[1].as_str()), (1, "1.1|Two|[page]"), "{says}");
        assert_eq!(body(&made(&document, Format::Docx).0), body(&changed));
        let mut e = Editor::new(document);
        e.put_cursor(4, 0);
        e.typed('x').unwrap();
        let written = made(&e.document, Format::Docx).0;
        assert!(body(&written).contains(says), "{says}");
        assert_eq!(told(&read(&written)), told(&e.document));
    }
    // A number without those that it stands under is no whole one.
    let short = files::read(format!("---\nwrite: 2\nwrite-heading-1: number=\"%1.\"\nwrite-heading-2: number=\"(%2)\"\n---\n\n# One\n\n{{#two}}\n## Two\n\n{}\n", refer("two", "number")).as_bytes()).unwrap().0;
    let file = made(&short, Format::Docx).0;
    assert_eq!((told(&read(&file)), kept(&read(&file))), (vec!["(1)".to_string()], 0));
    let changed = read(&with(&file, &|text| text.replace("\\n \\h", "\\w \\h")));
    assert_eq!((told(&changed), kept(&changed)), (Vec::new(), 1));
    // Of an .odt file.
    let file = made(&document, Format::Odt).0;
    for (format, count) in [("number", 0), ("number-all-superior", 0), ("page", 0), ("text", 0), ("direction", 1), ("chapter", 1), ("number-and-other", 1)] {
        let changed = with(&file, &|text| text.replacen("number-no-superior\" text:ref-name=\"two", &format!("{format}\" text:ref-name=\"two"), 1));
        let document = read(&changed);
        assert_eq!(kept(&document), count, "{format}");
        assert_eq!(body(&made(&document, Format::Odt).0), body(&changed), "{format}");
    }
    // What it says there is another thing than what is there: it is told, and stays so until something is changed.
    for format in BOTH {
        let changed = with(&made(&own(&all()), format).0, &|text| text.replace(">1.1<", ">3.4<"));
        let document = read(&changed);
        assert_eq!(told(&document)[1], "1.1|Two|[page]");
        assert!(document.source.beside.iter().any(|(what, count)| what.starts_with("references that say something else there") && *count == 1), "{:?}", document.source.beside);
        assert_eq!(body(&made(&document, format).0), body(&changed));
        let mut e = Editor::new(document);
        e.put_cursor(0, 0);
        e.typed('x').unwrap();
        let text = body(&made(&e.document, format).0);
        assert!(text.contains(">1.1<") && !text.contains(">3.4<"));
    }
}

#[test]
fn the_words_of_a_caption_begin_after_its_sign() {
    let caption = format!("{{#a .caption}}\nFigure [#]{{.number of=\"Figure\"}}: A bridge\n\n{}\n", refer("a", "rest"));
    let file = made(&own(&caption), Format::Docx).0;
    assert!(body(&file).contains(">A bridge</w:t></w:r><w:bookmarkEnd"));
    // Another place of the file ends between the number and the sign; and one that begins with the sign is not what is meant.
    let ends = "</w:instrText></w:r><w:r><w:fldChar w:fldCharType=\"separate\"/></w:r><w:r><w:t>1</w:t></w:r><w:r><w:fldChar w:fldCharType=\"end\"/></w:r>";
    assert!(body(&file).contains(ends), "{}", body(&file));
    for other in ["<w:bookmarkStart w:id=\"90\" w:name=\"_Other\"/><w:bookmarkEnd w:id=\"90\"/>", "<w:bookmarkStart w:id=\"90\" w:name=\"_Ref7\"/>"] {
        let to = format!("{ends}{other}");
        let mut file = with(&file, &|text| text.replace(ends, &to));
        if other.contains("_Ref7") { file = with(&file, &|text| text.replace("A bridge</w:t></w:r>", "A bridge</w:t></w:r><w:bookmarkEnd w:id=\"90\"/>")); }
        let mut e = Editor::new(read(&file));
        let (last, caption) = (e.document.paragraphs.len() - 1, e.document.paragraphs.iter().position(|p| number(&e.document, p)).unwrap());
        e.go(Place { paragraph: last, at: 0 }, false);
        e.refer(caption, By::Rest).unwrap();
        // A step that makes the places of the caption anew.
        e.go(Place { paragraph: caption, at: e.document.paragraphs[caption].rich.text.len() }, false);
        e.typed('s').unwrap();
        let file = made(&e.document, Format::Docx).0;
        assert!(!body(&file).contains("REF _Ref7") && body(&file).contains(">A bridges</w:t>"), "{}", body(&file));
        assert_eq!(told(&read(&file)), told(&e.document));
    }
}
fn number(document: &Document, paragraph: &Paragraph) -> bool { refers::number(document, paragraph).is_some() }

#[test]
fn places_of_files_are_used_again() {
    for format in BOTH {
        let count = |file: &[u8]| body(file).matches(if format == Format::Docx { "<w:bookmarkStart " } else { "<text:bookmark-start " }).count();
        let file = made(&own(&all()), format).0;
        let (first, mut e) = (count(&file), Editor::new(read(&file)));
        // Another reference to the same heading, one step after another.
        let last = e.document.paragraphs.len() - 1;
        for by in [By::Words, By::Number, By::Page] { e.go(Place { paragraph: last, at: 0 }, false); e.refer(1, by).unwrap(); }
        let file = made(&e.document, format).0;
        assert_eq!(count(&file), first);
        // One that is no more around the whole heading serves its number and its page, and not its words.
        e.go(Place { paragraph: 1, at: e.document.paragraphs[1].rich.text.len() }, false);
        for c in " two".chars() { e.typed(c).unwrap(); }
        let file = made(&e.document, format).0;
        assert_eq!(count(&file), first + 1);
        assert_eq!(told(&read(&file)), told(&e.document));
        assert!(told(&e.document)[1].contains("Two two"));
    }
}

/// MIND_FILES: a list of files. What references each has, and what stands beside them.
#[test]
#[ignore]
fn references_of_files() {
    for (nth, path) in std::fs::read_to_string(std::env::var("MIND_FILES").unwrap()).unwrap().lines().enumerate() {
        let Ok((document, ..)) = files::read_named(&std::fs::read(path).unwrap(), files::Named::of(path)) else { continue };
        let used = |object| document.paragraphs.iter().any(|p| p.rich.runs.iter().any(|run| run.look.object == object));
        let mut ways = std::collections::BTreeMap::<String, usize>::new();
        for (_, thing) in document.things.iter().enumerate().filter(|(at, _)| used(*at as crate::doc::Id + 1)) {
            let one = match thing {
                Thing::Refer { by, to, .. } => format!("{by:?}{}", if to.is_empty() { " nowhere" } else { "" }),
                Thing::Kept(kept) if ["REF ", "PAGEREF ", "-ref "].iter().any(|word| kept.file.contains(word)) => format!("raw {}", kept.words.chars().take(20).collect::<String>()),
                _ => continue,
            };
            *ways.entry(one).or_default() += 1;
        }
        let beside: Vec<_> = document.source.beside.iter().filter(|(what, _)| what.contains("refer")).collect();
        if !ways.is_empty() || !beside.is_empty() { println!("{:04} {ways:?} {beside:?}", nth + 1); }
    }
}

/// MIND_FILES: a list of files. Each has references put into it to its first headings and captions, and is read again; its first
/// heading has another word then. MIND_TO: where they are written, and what the references say.
#[test]
#[ignore]
fn files_refer_otherwise() {
    let (mut all, mut good, mut without) = (0, 0, [0; 3]);
    for path in std::fs::read_to_string(std::env::var("MIND_FILES").unwrap()).unwrap().lines() {
        let bytes = std::fs::read(path).unwrap();
        let format = if path.ends_with(".odt") { Format::Odt } else { Format::Docx };
        let Ok((mut document, ..)) = files::read_named(&bytes, files::Named::of(path)) else { continue };
        document.source.package = bytes.into();
        let Some(last) = document.paragraphs.iter().rposition(|p| p.kind == Kind::Body && p.within.is_empty()) else { without[0] += 1; continue };
        let targets: Vec<usize> = refers::targets(&document).iter().map(|one| one.paragraph).filter(|&at| at != last).take(4).collect();
        let Some(&first) = targets.first() else { without[1] += 1; continue };
        let mut e = Editor::new(document);
        let mut put = 0;
        for at in targets { for (by, _) in refers::ways(&e.document, at) {
            e.go(Place { paragraph: last, at: e.document.paragraphs[last].rich.text.len() }, false);
            if e.typed(' ').is_ok() && e.refer(at, by).is_ok() { put += 1; }
        } }
        if put == 0 { without[2] += 1; continue; }
        e.go(Place { paragraph: first, at: e.document.paragraphs[first].rich.text.len() }, false);
        let _ = e.typed('Z');
        all += 1;
        let written = files::written(&e.document, format, None, &|_, _| None, NOWHERE).unwrap();
        let again = files::read_named(&written.bytes, files::Named::of(path)).unwrap().0;
        let bare = |document: &Document| told(document).into_iter().map(|one| one.replace(crate::doc::OBJECT, "")).collect::<Vec<_>>();
        let (want, got) = (bare(&e.document), bare(&again));
        let bad = written.lost.is_some() || written.left.iter().any(|(what, _)| what.contains("refer")) || want != got;
        if bad { println!("{path}: {:?} {:?}", written.lost, written.left); for (a, b) in want.iter().zip(&got).filter(|(a, b)| a != b).take(3) { println!("    {}\n    {}", a.chars().take(300).collect::<String>(), b.chars().take(300).collect::<String>()); } }
        good += usize::from(!bad);
        if let Ok(to) = std::env::var("MIND_TO") {
            let name = path.rsplit('/').next().unwrap();
            std::fs::write(format!("{to}/{name}"), &written.bytes).unwrap();
            std::fs::write(format!("{to}/{name}.told"), clip::words(&e.document, &e.document.paragraphs[last])).unwrap();
        }
    }
    println!("{good} of {all} refer otherwise; {without:?} without a paragraph for that, a heading or a caption, or where they can be put");
}
