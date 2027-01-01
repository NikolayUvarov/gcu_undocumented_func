//! Letters and sizes that words have of their own (258-APP-0357), for tests/write_screen_host.rs: what files say of them, their
//! dialog and keys, and what is made of them on pages.
use super::looks::{are_same, made, opened, part, with, KINDS};
use super::restyled::one_of;
use super::*;
use crate::faces::{Face, Fonts};
use crate::pages::flow::What;
use crate::pages::paging::Pager;
use crate::pages::{Setting, Style};
use crate::styles::{next_size, sort, Font, Styles, BODY};

fn of(words: &str) -> Document { files::read(words.as_bytes()).unwrap().0 }
/// The words of a document with the letters and sizes they have: `S` serif, `A` sans.
fn said(document: &Document) -> String {
    let look = |range: &core::ops::Range<usize>, look: Look| match (look.font, look.size) { (None, None) => String::from(if range.start > 0 { "<>" } else { "" }), (font, size) => format!("<{}{}>", match font { None => "", Some(Font::Serif) => "S", Some(Font::Sans) => "A", Some(Font::Mono) => "?" }, size.map_or(String::new(), crate::styles::points)) };
    document.paragraphs.iter().map(|p| p.rich.spans().map(|(range, of)| look(&range, of) + &p.rich.text[range]).collect::<String>()).collect::<Vec<_>>().join("|")
}
/// What is seen of each word: its letters and size, whether it or its kind says so. Notes and code follow their kind.
fn seen(document: &Document) -> Vec<(String, Font, u16)> {
    let mut all = Vec::new();
    for p in document.paragraphs.iter().filter(|p| !p.raw() && !usual::noted(p)) {
        let kind = document.styles.of(sort(p));
        for (range, look) in p.rich.spans().filter(|(_, look)| look.marks & CODE == 0 && look.object == 0) { for word in p.rich.text[range].split_whitespace() { all.push((word.into(), look.font.unwrap_or(kind.font), look.size.unwrap_or(kind.size))); } }
    }
    all
}

#[test]
fn braces_say_them() {
    let text = "---\nwrite: 2\n---\n\none [two]{font=sans} [three]{color=#c00000 size=14.5pt} **[four]{font=serif size=200pt}**\n";
    let mut document = of(text);
    assert_eq!(said(&document), "one <A>two<> <14.5>three<> <S200>four");
    assert_eq!(writing::write(&document).text, text);
    assert!(settled::own(&document));
    // What the kind has anyway is not said once the paragraph is written anew.
    document.paragraphs[0].rich.push("!", Look::default());
    assert_eq!(writing::write(&document).text, "---\nwrite: 2\n---\n\none [two]{font=sans} [three]{color=#c00000 size=14.5pt} [**four**]{size=200pt}!\n");
    // Letters of one width are code; and what no page has is a text.
    for odd in ["font=mono", "font=Arial", "size=14", "size=1pt", "size=201pt", "size=pt", "font"] { let text = format!("---\nwrite: 2\n---\n\n[a]{{{odd}}}\n"); assert_eq!(said(&of(&text)), format!("[a]{{{odd}}}")); }
    // A text of another program has no such braces.
    assert_eq!(said(&of("[a]{size=14pt}\n")), "[a]{size=14pt}");
}

/// The letters most words of a kind have are the kind's in Markdown, and no word looks otherwise for that.
#[test]
fn a_kind_looks_as_most_of_its_words() {
    let mut document = of("---\nwrite: 2\n---\n\n# [Head]{font=sans}\n\n[Most of the words here are so,]{font=sans size=12pt} few not.\n\n> [A quote, all of it]{font=sans size=12pt}\n\n`[code]`[: and more]{size=12pt}\n\n```\nx\n```\n");
    let was = seen(&document);
    let text = writing::write(&document).text;
    assert!(text.contains("{font=sans size=12pt} few not."), "a Markdown file stays as it is: {text}");
    document.source = Source { format: Format::Docx, ..Source::default() };
    let text = writing::write(&document).text;
    assert_eq!(text, "---\nwrite: 2\nwrite-body: font=sans size=12pt\n---\n\n# Head\n\nMost of the words here are so,[ few not.]{font=serif size=11pt}\n\n> A quote, all of it\n\n`[code]`[: and more]{font=serif}\n\n```\nx\n```\n");
    assert_eq!(seen(&of(&text)), was);
    // Words that stand otherwise in another kind keep it by their kind: a heading says its own letters.
    let mut document = of("---\nwrite: 2\n---\n\n# Head\n\n[Words]{font=sans size=9pt}\n\n> Quoted\n");
    document.source.format = Format::Odt;
    let text = writing::write(&document).text;
    assert_eq!(text, "---\nwrite: 2\nwrite-body: font=sans size=9pt\nwrite-heading-1: font=serif\nwrite-quote: font=serif size=11pt\n---\n\n# Head\n\nWords\n\n> Quoted\n");
    let page = hypertext::page(&document, "a", &|to| to.into(), &|_| None, hypertext::BARE).text;
    assert!(!page.contains("<span") && page.contains("content=\"font=sans size=9pt\""), "{page}");
    let mut any = 0;
    for seed in 0..random::rounds(3000) {
        let mut document = random::any(seed);
        // Most words of some of them are of one size.
        if seed % 2 == 0 { for run in document.paragraphs.iter_mut().filter(|p| !p.raw()).flat_map(|p| &mut p.rich.runs) { if run.look.size.is_none() && run.look.marks & CODE == 0 { run.look.size = Some(240); } } }
        document.source = Source { format: Format::Docx, ..Source::default() };
        let (was, styles) = (seen(&document), document.styles);
        let mut paragraphs = document.paragraphs.clone();
        document.styles = usual::led(&styles, &mut paragraphs);
        document.paragraphs = paragraphs;
        any += usize::from(document.styles != styles);
        assert_eq!(seen(&document), was, "seed {seed}");
        assert!(document.styles.sound().is_some());
        // Once more there is nothing to do.
        let mut again = document.paragraphs.clone();
        assert!(usual::led(&document.styles, &mut again) == document.styles && again == document.paragraphs, "seed {seed}");
    }
    assert!(any > random::rounds(3000) as usize / 3, "{any}");
}

/// The body of a `.docx` file with these runs in its only paragraph, and with this style of words.
fn word(runs: &str) -> Vec<u8> {
    let bytes = made(&of("a\n"), Format::Docx).bytes;
    let document = part(&bytes, "word/document.xml");
    let (from, to) = (document.find("<w:p>").or(document.find("<w:p ")).unwrap(), document.rfind("</w:p>").unwrap() + 6);
    let styles = part(&bytes, "word/styles.xml").replace("</w:styles>", "<w:style w:type=\"character\" w:styleId=\"Big\"><w:name w:val=\"Big\"/><w:rPr><w:rFonts w:ascii=\"Arial\" w:hAnsi=\"Arial\"/><w:sz w:val=\"40\"/></w:rPr></w:style></w:styles>");
    with(&bytes, &[("word/styles.xml", &styles), ("word/document.xml", &format!("{}<w:p>{runs}</w:p>{}", &document[..from], &document[to..]))])
}

#[test]
fn word_files_say_them() {
    let run = |says: &str, words: &str| format!("<w:r><w:rPr>{says}</w:rPr><w:t xml:space=\"preserve\">{words}</w:t></w:r>");
    let runs = [run("<w:rFonts w:ascii=\"Verdana\" w:hAnsi=\"Verdana\" w:eastAsia=\"SimSun\"/><w:sz w:val=\"29\"/><w:szCs w:val=\"29\"/>", "one "), run("<w:rStyle w:val=\"Big\"/>", "two "), run("<w:rFonts w:ascii=\"Consolas\" w:hAnsi=\"Consolas\"/><w:sz w:val=\"20\"/>", "three "), run("<w:rFonts w:ascii=\"Cambria\" w:hAnsi=\"Cambria\"/>", "four "), run("<w:rFonts w:eastAsia=\"SimSun\"/><w:szCs w:val=\"40\"/>", "five")].concat();
    let bytes = word(&runs);
    let mut document = opened(&bytes, Format::Docx);
    assert_eq!(said(&document), "<A14.5>one <A20>two <10>three <S>four <>five");
    assert_eq!(document.paragraphs[0].rich.spans().nth(2).unwrap().1.marks, CODE);
    // Nothing is touched: nothing of the text is another one.
    are_same(&part(&made(&document, Format::Docx).bytes, "word/document.xml"), &part(&bytes, "word/document.xml"), "as it was");
    // Other words get what is asked for, and what the file says beside that stays.
    document.paragraphs[0].origin = None;
    for run in &mut document.paragraphs[0].rich.runs { run.look.size = match run.look.size { Some(290) => None, Some(400) => Some(240), Some(_) => Some(205), None => Some(360) }; }
    let written = made(&document, Format::Docx);
    let xml = part(&written.bytes, "word/document.xml");
    assert!(xml.contains("<w:rPr><w:rFonts w:ascii=\"Verdana\" w:hAnsi=\"Verdana\" w:eastAsia=\"SimSun\"/></w:rPr>") && xml.contains("<w:rStyle w:val=\"Big\"/><w:sz w:val=\"24\"/>") && xml.contains("<w:sz w:val=\"21\"/>"), "{xml}");
    assert!(xml.contains("<w:rFonts w:eastAsia=\"SimSun\"/><w:sz w:val=\"36\"/><w:szCs w:val=\"36\"/>"), "{xml}");
    assert!(written.left.iter().any(|(what, _)| what.contains("half a point")), "{:?}", written.left);
    assert_eq!(said(&opened(&written.bytes, Format::Docx)), "<A>one <A12>two <10.5>three <S18>four <18>five");
    // Words that say nothing any more have no style that says it for them.
    let mut document = opened(&bytes, Format::Docx);
    document.paragraphs[0].origin = None;
    for run in &mut document.paragraphs[0].rich.runs { (run.look.font, run.look.size, run.look.marks) = (None, None, 0); }
    let xml = part(&made(&document, Format::Docx).bytes, "word/document.xml");
    assert!(!xml.contains("w:sz ") && !xml.contains("Big") && !xml.contains("Verdana") && !xml.contains("Consolas") && xml.contains("SimSun"), "{xml}");
}

#[test]
fn open_document_files_say_them() {
    let bytes = made(&of("---\nwrite: 2\n---\n\none [two]{font=sans size=14.55pt} [three]{size=20pt} `four`\n"), Format::Odt).bytes;
    let xml = part(&bytes, "content.xml");
    assert!(xml.contains("fo:font-size=\"14.55pt\""), "{xml}");
    let document = opened(&bytes, Format::Odt);
    assert_eq!(said(&document), "one <A14.55>two<> <20>three<> <>four");
    // The style of a paragraph itself says it of all its words, and one word may say otherwise.
    let styles = "<office:automatic-styles><style:style style:name=\"P9\" style:family=\"paragraph\" style:parent-style-name=\"Standard\"><style:text-properties style:font-name=\"Liberation Sans\" fo:font-family=\"'Liberation Sans'\" fo:font-size=\"16pt\"/></style:style><style:style style:name=\"T9\" style:family=\"text\"><style:text-properties fo:font-size=\"50%\"/></style:style><style:style style:name=\"T8\" style:family=\"text\"><style:text-properties fo:font-size=\"8pt\"/></style:style>";
    let from = xml.find("<text:p ").unwrap();
    let to = xml.find("</text:p>").unwrap() + 9;
    let name = xml.find("<office:automatic-styles>").unwrap();
    let text = format!("{}{styles}{}<text:p text:style-name=\"P9\">five <text:span text:style-name=\"T8\">six</text:span> <text:span text:style-name=\"T9\">seven</text:span></text:p>{}", &xml[..name], &xml[name + 25..from], &xml[to..]);
    let bytes = with(&bytes, &[("content.xml", &text)]);
    let mut document = opened(&bytes, Format::Odt);
    assert_eq!(said(&document), "<A16>five <A8>six<A16> <A16>seven", "a share of a size is not looked at");
    are_same(&part(&made(&document, Format::Odt).bytes, "content.xml"), &text, "as it was");
    // A word that says nothing of it needs a paragraph that does not either.
    let mut rich = document.paragraphs[0].rich.part(0..5);
    for (range, look) in document.paragraphs[0].rich.part(5..14).spans() { rich.push(&"six seven"[range], Look { font: None, size: None, ..look }); }
    (document.paragraphs[0].rich, document.paragraphs[0].origin) = (rich, None);
    let written = made(&document, Format::Odt);
    assert!(written.lost.is_none());
    assert_eq!(said(&opened(&written.bytes, Format::Odt)), "<A16>five <>six <>seven");
}

/// Whatever is said comes back from either kind of file, and once more after it was changed there.
#[test]
fn files_have_any_of_them() {
    let sizes = [None, Some(180), Some(210), Some(330), Some(4000)];
    for seed in 0..random::rounds(300) {
        for format in KINDS {
            let mut dice = random::Dice(seed + 5);
            let mut change = |document: &mut Document| for run in document.paragraphs.iter_mut().filter(|p| !p.raw()).flat_map(|p| { p.origin = None; &mut p.rich.runs }) { if dice.roll(3) == 0 && run.look.object == 0 { run.look.size = *dice.one(&sizes); if run.look.marks & CODE == 0 { run.look.font = *dice.one(&[None, Some(Font::Serif), Some(Font::Sans)]); } } };
            let mut document = random::any(seed);
            change(&mut document);
            let written = made(&document, format);
            let mut again = opened(&written.bytes, format);
            let left = made(&again, format);
            are_same(&part(&left.bytes, "content.xml".strip_prefix(if format == Format::Odt { "" } else { "content.xml" }).filter(|name| !name.is_empty()).unwrap_or("word/document.xml")), &part(&written.bytes, if format == Format::Odt { "content.xml" } else { "word/document.xml" }), &format!("seed {seed} {format:?}"));
            change(&mut again);
            let twice = made(&again, format);
            assert!(twice.lost.is_none() || written.lost.is_some(), "seed {seed} {format:?} {:?}", twice.lost);
        }
    }
}

#[test]
fn a_web_page_says_them() {
    let document = of("---\nwrite: 2\n---\n\none [two]{font=sans size=14.5pt} [three]{font=serif}\n\n# [four]{font=sans}\n");
    let page = hypertext::page(&document, "a", &|to| to.into(), &|_| None, hypertext::BARE).text;
    assert!(page.contains("font-size:14.5pt") && page.contains("sans-serif"), "{page}");
    let (again, _) = files::read(page.as_bytes()).unwrap();
    assert_eq!(said(&again), "one <A14.5>two<> <S>three|<A>four");
}

#[test]
fn pages_show_them() {
    let lines = |text: &str| {
        let document = of(&format!("---\nwrite: 2\n---\n\n{text}\n"));
        let none = |_: &str| None;
        let set = Setting::new(&document, &none);
        let (mut pager, mut fonts, mut all) = (Pager::new(&set), Fonts::new(), Vec::new());
        while let Some(page) = pager.next(&set, &mut fonts) { for piece in page.pieces.into_iter().map(|put| put.piece) { if let What::Line { text, nth, .. } = piece.what { let line = &text.lines[nth]; all.push((line.up, line.down, (line.from..line.to).map(|at| { let dress = text.dress(at); (dress.way.face, dress.way.size, dress.up) }).collect::<Vec<_>>())); } } }
        all
    };
    let style = |size: u16, font: Font| { let mut styles = Styles::default(); (styles.all[BODY].size, styles.all[BODY].font) = (Some(size), Some(font)); let style = Style::of(&styles, &one_of(BODY), false); (style.up, style.down) };
    // A line is as high as the largest letters in it need, in the font they are of.
    let all = lines("small\n\n[large]{size=30pt} small\n\n[sans]{font=sans} serif");
    let (usual, sans) = (style(220, Font::Serif), style(220, Font::Sans));
    assert_eq!([(all[0].0, all[0].1), (all[1].0, all[1].1), (all[2].0, all[2].1)], [usual, style(600, Font::Serif), (usual.0.max(sans.0), usual.1.max(sans.1))]);
    assert_eq!((all[1].2[0], all[1].2[8], all[2].2[0], all[2].2[8]), ((Face::Plain, 480, 0), (Face::Plain, 176, 0), (Face::Sans, 176, 0), (Face::Plain, 176, 0)));
    // The lines below it are as they were, and the last one that ends with a break is no higher than its letters.
    let long = "words ".repeat(60);
    let all = lines(&format!("[large]{{size=30pt}} {long}"));
    assert!(all.len() > 2 && (all[0].0, all[0].1) == style(600, Font::Serif) && all[1..].iter().all(|line| (line.0, line.1) == usual), "{all:?}");
    // Bold and slanted letters are so in any font, and a heading's are bold; raised ones stand by their own size.
    let all = lines("# [a]{font=sans}*b*\n\n**[c]{font=sans}** `d` [`e`]{size=20pt} [f]{.super size=20pt} [g]{.super}");
    assert_eq!((all[0].2[0].0, all[0].2[1].0), (Face::SansBold, Face::BoldItalic));
    let of = |at: usize| all[1].2[at];
    assert_eq!((of(0).0, of(2), of(4)), (Face::SansBold, (Face::Mono, 154, 0), (Face::Mono, 320, 0)));
    assert_eq!((of(6).1, of(6).2, of(8).1), (200, 320 * crate::pages::POINT / 16 * 33 / 100, 110));
    // Spaces make a line of words no higher.
    let all = lines("one[ ]{size=72pt}two [three ]{size=12pt}");
    assert!((all[0].0, all[0].1) == style(240, Font::Serif) && all[0].2[3].1 == 1152, "{all:?}");
}

#[test]
fn signs_of_items_are_as_their_words() {
    let document = of("---\nwrite: 2\n---\n\n1. [One]{font=sans size=20pt} two\n2. two\n3. [`a`]{size=40pt}\n4. [Four]{size=60pt}\n");
    let none = |_: &str| None;
    let set = Setting::new(&document, &none);
    let (mut pager, mut fonts, mut all) = (Pager::new(&set), Fonts::new(), Vec::new());
    while let Some(page) = pager.next(&set, &mut fonts) { for piece in page.pieces.into_iter().map(|put| put.piece) { for sign in piece.signs { all.push((sign.way.face, sign.way.size, sign.x)); } } }
    assert_eq!(all.iter().map(|sign| (sign.0, sign.1)).collect::<Vec<_>>(), [(Face::Sans, 320), (Face::Plain, 176), (Face::Plain, 176), (Face::Plain, all[3].1)]);
    // One that needs more room begins earlier, and is smaller if there is too little for it.
    assert!(all[0].2 <= all[1].2 && all[1].2 == all[2].2 && all[3].2 < all[0].2 && (320..960).contains(&all[3].1), "{all:?}");
}

#[test]
fn a_dialog_and_keys_change_them() {
    let mut s = open("one two\n\n# head\n\n```\ncode\n```\n");
    let words = |s: &Screen| said(&s.editor.document);
    // A word is selected, and gets letters and a size.
    s.key(key(KEY_RIGHT, MOD_CTRL | MOD_SHIFT));
    press(&mut s, f(2));
    let rows = draw(&mut s, 100, 40).0.join("\n");
    assert!(rows.contains("Letters") && rows.contains("Their size, in points; empty: as usual"), "{rows}");
    for _ in 0..11 { press(&mut s, KEY_DOWN); }
    for _ in 0..2 { press(&mut s, KEY_RIGHT); }
    press(&mut s, KEY_DOWN);
    typed(&mut s, "14,5\n");
    assert_eq!(words(&s), "<A14.5>one <>two|head|code");
    assert!(s.status().contains("LOOK=sans,_14.5_pt") || s.status().contains("LOOK=sans, 14.5 pt") || s.status().contains("LOOK=sans"), "{}", s.status());
    // What cannot be is said.
    press(&mut s, f(2));
    for _ in 0..12 { press(&mut s, KEY_DOWN); }
    for _ in 0..5 { press(&mut s, KEY_BACKSPACE); }
    typed(&mut s, "0\n");
    assert!(s.status().contains("DIALOG=FORM") && draw(&mut s, 100, 40).0.join("\n").contains("the size is a number of points, 2 to 200"), "{}", s.status());
    press(&mut s, KEY_ESC);
    // Larger and smaller by keys, by the sizes that programs offer; as usual again, nothing is said.
    s.key(letter('.', MOD_ALT));
    assert_eq!(words(&s), "<A16>one <>two|head|code");
    assert!(s.status().ends_with("SAID=The size of the letters: 16 pt"), "{}", s.status());
    for _ in 0..3 { s.key(letter(',', MOD_ALT)); }
    assert_eq!(words(&s), "<A>one <>two|head|code");
    menu(&mut s, "Words", "Smaller");
    assert_eq!(words(&s), "<A10>one <>two|head|code");
    // Code has letters of its own; other letters are asked for, and it is no code.
    s.key(letter('c', MOD_ALT));
    assert_eq!((words(&s), s.editor.marked(CODE)), (String::from("<10>one <>two|head|code"), true));
    press(&mut s, f(2));
    for _ in 0..11 { press(&mut s, KEY_DOWN); }
    press(&mut s, KEY_RIGHT);
    press(&mut s, KEY_ENTER);
    assert_eq!((words(&s), s.editor.marked(CODE)), (String::from("<S10>one <>two|head|code"), false));
    s.key(letter(' ', MOD_CTRL));
    assert_eq!(words(&s), "one two|head|code");
    // All of the text: each kind from its own size, and code as a program has it stays.
    s.key(letter('a', MOD_CTRL));
    s.key(letter('.', MOD_ALT));
    assert_eq!(words(&s), "<12>one two|<20>head|code");
    while s.editor.undo(false) {}
    assert!(words(&s) == "one two|head|code" && !s.editor.modified());
    // What is typed next has it too.
    s.key(key(KEY_END, MOD_CTRL));
    s.key(key(KEY_HOME, MOD_CTRL));
    s.key(letter('.', MOD_ALT));
    typed(&mut s, "ab");
    assert_eq!(words(&s), "<12>ab<>one two|head|code");
}

#[test]
fn sizes_go_by_steps() {
    let steps = |from: u16, larger: bool| { let (mut all, mut size) = (Vec::new(), from); for _ in 0..40 { let next = next_size(size, larger); if next == size { break; } all.push(crate::styles::points(next)); size = next; } all.join(" ") };
    assert_eq!(steps(200, true), "11 12 14 16 18 20 22 24 26 28 36 48 72 80 90 100 110 120 130 140 150 160 170 180 190 200");
    assert_eq!(steps(4000, false), "190 180 170 160 150 140 130 120 110 100 90 80 72 48 36 28 26 24 22 20 18 16 14 12 11 10 9 8 7 6 5 4 3 2");
    assert_eq!([next_size(290, true), next_size(290, false), next_size(41, false), next_size(155, true), next_size(1450, false)], [320, 280, 40, 160, 1440]);
}

/// MIND_FILES: how many of the words of each file have letters or a size of their own, and how many still do in Markdown.
#[test]
#[ignore]
fn files_say() {
    for path in std::fs::read_to_string(std::env::var("MIND_FILES").unwrap()).unwrap().lines() {
        let Ok(bytes) = std::fs::read(path) else { continue };
        let document = if path.ends_with(".odt") || path.ends_with(".ott") { odt::read(&bytes) } else { docx::read(&bytes) };
        let Ok(document) = document else { continue };
        let of = |document: &Document| document.paragraphs.iter().flat_map(|p| p.rich.spans().map(|(range, look)| (range.len(), look.font.is_some(), look.size.is_some()))).fold([0; 4], |all, (len, font, size)| [all[0] + len, all[1] + len * usize::from(font), all[2] + len * usize::from(size), all[3] + usize::from(font || size)]);
        let words = writing::write(&document).text;
        println!("{:?} {:?} {} {} {path}", of(&document), of(&settled::settled(&document)), words.len(), words.matches("size=").count() + words.matches("font=").count());
    }
}

/// MIND_FILES[, MIND_TO]: words of each file get other letters and sizes; all else of it is as it was.
#[test]
#[ignore]
fn files_are_dressed() {
    let (mut all, mut good, mut words) = (0, 0, 0);
    for (nth, path) in std::fs::read_to_string(std::env::var("MIND_FILES").unwrap()).unwrap().lines().enumerate() {
        let Ok(bytes) = std::fs::read(path) else { continue };
        let format = if path.ends_with(".docx") { Format::Docx } else { Format::Odt };
        let read = if format == Format::Odt { odt::read(&bytes) } else { docx::read(&bytes) };
        let Ok(mut document) = read else { continue };
        document.source.package = bytes;
        let mut dice = random::Dice(nth as u64 + 1);
        all += 1;
        for p in document.paragraphs.iter_mut().filter(|p| !p.raw() && p.kind != Kind::Kept && !p.text().is_empty()) {
            if dice.roll(3) > 0 { continue; }
            let ends: Vec<usize> = p.text().char_indices().map(|(at, _)| at).chain([p.text().len()]).collect();
            let (a, b) = (*dice.one(&ends), *dice.one(&ends));
            let (font, size) = (*dice.one(&[None, Some(Font::Serif), Some(Font::Sans)]), *dice.one(&[None, Some(180), Some(210), Some(400)]));
            p.rich.dress(a.min(b)..a.max(b), |look| { look.size = size; if look.marks & CODE == 0 { look.font = font; } });
            p.origin = None;
            words += usize::from(a != b);
        }
        let written = match if format == Format::Odt { odt::write(&document, None, &|_, _| None, NOWHERE) } else { docx::write(&document, None, &|_, _| None, NOWHERE) } { Ok(written) => written, Err(why) => { println!("{path}: {why}"); continue } };
        if let Some(at) = written.lost {
            let wanted = crate::office::fitted(&document, format).wanted();
            println!("{path}: paragraph {at} is lost\n  WANT {:?}\n  GOT  {:?}", wanted.paragraphs.get(at), opened(&written.bytes, format).paragraphs.get(at));
            for run in wanted.paragraphs.get(at).iter().flat_map(|p| &p.rich.runs) { if let Some(thing) = wanted.get(run.look.object) { println!("  {:.300}", format!("{thing:?}")); } }
        } else { good += 1; }
        if let Ok(to) = std::env::var("MIND_TO") { std::fs::write(format!("{to}/{nth:04}.{}", if format == Format::Odt { "odt" } else { "docx" }), &written.bytes).unwrap(); }
    }
    println!("{good} of {all} say what was asked for; {words} stretches of words");
}
