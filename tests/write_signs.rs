//! What the items of lists begin with (000-APP-0424), for tests/write_screen_host.rs: what is said of it, what office files have,
//! where it is seen, and the dialog.
use super::looks::{are_same, made, opened, part, with, KINDS};
use super::papers::saves;
use super::*;
use crate::containers::Numbers;
use crate::editing::Editor;
use crate::pages::flow::Sign;
use crate::ruled::pages;
use crate::signs::{self, Signs, WAYS};
use mind::numbers::Form;

/// A document of our own format.
fn ours(words: &str) -> String { format!("---\nwrite: 2\n---\n\n{words}") }
fn of(words: &str) -> Document { files::read(ours(words).as_bytes()).unwrap().0 }
/// The paragraphs of a document, those of lists with what the innermost item begins with; the usual bullets and boxes as `-`.
fn told(document: &Document) -> Vec<String> {
    let numbers = Numbers::new(document);
    document.paragraphs.iter().map(|p| match p.within.iter().rev().find_map(|frame| if let Frame::Item(item) = frame { Some(item) } else { None }) { Some(item) => format!("{} {}", numbers.said(item).unwrap_or("-".into()), p.text()), None => p.text().into() }).collect()
}
fn signs(text: &str, form: Form) -> Option<Signs> { Signs::new(text, form) }

const LAW: &str = "1. One\n\n   {.list sign=\"(%n)\" figures=lower-letters}\n   1. a\n   2. b\n\n      {.list sign=\"%1.%2.%n\" figures=lower-roman}\n      1. i\n\n2. Two\n\n   {.list sign=\"–\"}\n   - dash\n";

#[test]
fn they_are_said_in_words() {
    let document = of(LAW);
    assert_eq!(told(&document), ["1. One", "(a) a", "(b) b", "1.b.i i", "2. Two", "– dash"]);
    assert_eq!(writing::write(&document).text, ours(LAW));
    // A list goes on though the words stand right above it; boxes and lists that are as usual have none.
    assert_eq!(told(&of("words\n{.list sign=\"%n)\"}\n1. a\n")), ["words", "1) a"]);
    assert_eq!(told(&of("{.list sign=\"(%n)\"}\n1. [ ] a\n2. b\n")), ["- a", "(2) b"]);
    for usual in ["{.list sign=\"%n.\"}\n1. a\n", "{.list sign=\"•\"}\n- a\n", "- a\n\n  {.list sign=\"○\"}\n  - b\n"] { assert!(of(usual).paragraphs.iter().all(|p| p.within.iter().all(|frame| !matches!(frame, Frame::Item(item) if item.signs != 0))), "{usual}"); }
    // What a list cannot have is left out: a number for bullets, none for a numbered one. The number of an item that is not there is not seen.
    assert_eq!(told(&of("{.list sign=\"(%n)\"}\n- a\n")), ["- a"]);
    assert_eq!(told(&of("{.list sign=\"*\"}\n1. a\n")), ["1. a"]);
    assert_eq!(told(&of("{.list sign=\"%1.%2.%n\"}\n3. a\n")), ["3 a"]);
    // What is no such line is words like all others.
    for odd in ["{.list}", "{.list sign=\"\"}", "{.list sign=\"%n\" figures=greek}", "{.list sign=\"%n\" figures=none}", "{.list sign=\"%n\" from=3}", &format!("{{.list sign=\"{}\"}}", "a".repeat(64))] { let document = of(&format!("{odd}\n1. a\n")); assert_eq!(told(&document), [odd, "1. a"]); }
    // Words that look like a number of an item are none.
    let mut document = of("1. a\n");
    let id = document.signed(signs::taken("100%n %1", 0, Form::Decimal, |_| String::new(), |_| None), true, 0);
    for p in &mut document.paragraphs { for frame in &mut p.within { if let Frame::Item(item) = frame { item.signs = id; } } }
    assert_eq!(told(&document), ["100%\u{2060}n 1 a"]);
    assert_eq!(told(&files::read(writing::write(&document).text.as_bytes()).unwrap().0), told(&document));
}

#[test]
fn ready_ways_are_what_they_say() {
    for (nth, (name, ..)) in WAYS.iter().enumerate() {
        let (text, form) = signs::way(nth, 1);
        let own = signs(&text, form).unwrap();
        let shown: Vec<String> = (1..=3).map(|n| own.said(n, |_| Some("1".into()))).collect();
        assert!(if own.counts() { name.starts_with(&shown.join(" ")) } else { name.starts_with(&shown[0]) && shown[0] == shown[2] }, "{name}: {shown:?}");
    }
    assert_eq!([signs::way(3, 0).0, signs::way(3, 2).0, signs::way(3, 12).0], ["%n", "%1.%2.%n", "%1.%2.%3.%4.%5.%6.%7.%8.%9.%n"]);
}

#[test]
fn the_text_shows_them() {
    let mut s = open(&ours("{.list sign=\"(%n)\" figures=lower-roman}\n1. one\n2. two of a few words that go on for more than a line of the text\n3. three\n\n{.list sign=\"✓\"}\n- done\n"));
    let rows = page(&mut s, 40, 20);
    // The words of all of them begin in the same column.
    for words in ["(i)   one", "(ii)  two of", "      for more", "(iii) three", "✓ done"] { assert!(rows.iter().any(|row| row.trim_start().starts_with(words.trim_start()) && row.contains(words)), "{words}\n{rows:#?}"); }
    s.editor.put_cursor(2, 0);
    draw(&mut s, 40, 20);
    assert!(s.status().contains("KIND=Text, item (iii) "), "{}", s.status());
    // What is taken as plain text has them as they are seen.
    s.key(letter('a', MOD_CTRL));
    let plain = chosen(&s);
    for words in ["(i) one\n", "(ii) two", "(iii) three\n", "✓ done"] { assert!(plain.contains(words), "{words}: {plain}"); }
}

/// What stands before the lines of a page, and how far from its left edge that and the words begin, in dots.
fn seen(s: &mut Screen) -> Vec<(String, i32, i32)> {
    said(s);
    while s.works().is_some() {}
    said(s);
    s.desk.as_mut().unwrap().with(&s.editor.document, |desk, set| desk.leaf(0, set).unwrap().page.pieces.iter().flat_map(|put| {
        let words = match &put.piece.what { crate::pages::flow::What::Line { text, .. } => text.stand.x, _ => 0 };
        put.piece.signs.iter().map(move |signed| (match &signed.sign { Sign::Number(text) => text.clone(), Sign::Bullet(c) => c.to_string(), other => format!("{other:?}") }, signed.x / crate::pages::POINT, words / crate::pages::POINT)).collect::<Vec<_>>()
    }).collect())
}

#[test]
fn the_pages_show_them() {
    let mut s = pages(&ours(&format!("{LAW}\n{{.list sign=\"Clause %n:\"}}\n9. long\n10. longer\n\n- as usual\n")));
    let all = seen(&mut s);
    assert_eq!(all.iter().map(|one| one.0.as_str()).collect::<Vec<_>>(), ["1.", "(a)", "(b)", "1.b.i", "2.", "–", "Clause 9:", "Clause 10:", "•"]);
    // The words of a list stand one below the other, and a long sign has the room it needs.
    assert!(all[1].2 == all[2].2 && all[6].2 == all[7].2 && all[6].1 == all[7].1, "{all:?}");
    assert!(all[7].2 - all[7].1 > 60 && all[8].2 - all[8].1 < 30, "{all:?}");
}

const LEVELS: [&str; 2] = [
    "<w:lvl w:ilvl=\"0\"><w:start w:val=\"1\"/><w:numFmt w:val=\"decimal\"/><w:lvlText w:val=\"%1.\"/><w:lvlJc w:val=\"left\"/></w:lvl><w:lvl w:ilvl=\"1\"><w:start w:val=\"1\"/><w:numFmt w:val=\"lowerLetter\"/><w:lvlText w:val=\"(%2)\"/><w:lvlJc w:val=\"left\"/></w:lvl><w:lvl w:ilvl=\"2\"><w:start w:val=\"1\"/><w:numFmt w:val=\"lowerRoman\"/><w:lvlText w:val=\"%1.%2-%3\"/><w:lvlJc w:val=\"left\"/></w:lvl>",
    "<w:lvl w:ilvl=\"0\"><w:start w:val=\"1\"/><w:numFmt w:val=\"bullet\"/><w:lvlText w:val=\"\u{F0FC}\"/><w:lvlJc w:val=\"left\"/><w:rPr><w:rFonts w:ascii=\"Wingdings\" w:hAnsi=\"Wingdings\" w:hint=\"default\"/></w:rPr></w:lvl><w:lvl w:ilvl=\"1\"><w:start w:val=\"1\"/><w:numFmt w:val=\"bullet\"/><w:lvlText w:val=\"-\"/><w:lvlJc w:val=\"left\"/></w:lvl>",
];
const RANKS: [&str; 2] = [
    "<text:list-level-style-number text:level=\"1\" style:num-suffix=\".\" style:num-format=\"1\"/><text:list-level-style-number text:level=\"2\" style:num-prefix=\"(\" style:num-suffix=\")\" style:num-format=\"a\"/><text:list-level-style-number text:level=\"3\" style:num-format=\"i\" loext:num-list-format=\"%1%.%2%-%3%\" text:display-levels=\"3\"/>",
    "<text:list-level-style-bullet text:level=\"1\" text:bullet-char=\"✓\"/><text:list-level-style-bullet text:level=\"2\" text:bullet-char=\"-\"/>",
];
/// A file of an office suite with two lists whose levels are as above.
fn file(format: Format) -> Vec<u8> {
    let bytes = made(&of("1. x\n\n- y\n\nthe end\n"), format).bytes;
    let items = [(0, 0, "One"), (0, 1, "a"), (0, 1, "b"), (0, 2, "i"), (0, 0, "Two"), (0, 1, "c"), (1, 0, "done"), (1, 1, "and so")];
    if format == Format::Docx {
        let mut body = part(&bytes, "word/document.xml");
        let all: String = items.iter().map(|(list, level, words)| format!("<w:p><w:pPr><w:numPr><w:ilvl w:val=\"{level}\"/><w:numId w:val=\"{}\"/></w:numPr></w:pPr><w:r><w:t>{words}</w:t></w:r></w:p>", list + 1)).collect();
        let (from, to) = (body.find("<w:p>").unwrap(), body.rfind("<w:p>").unwrap());
        body.replace_range(from..to, &all);
        let mut lists = part(&bytes, "word/numbering.xml");
        let at = lists.find("<w:abstractNum ").unwrap();
        let named: String = (0..2).map(|list| format!("<w:abstractNum w:abstractNumId=\"{list}\"><w:multiLevelType w:val=\"multilevel\"/>{}</w:abstractNum>", LEVELS[list])).chain((0..2).map(|list| format!("<w:num w:numId=\"{}\"><w:abstractNumId w:val=\"{list}\"/></w:num>", list + 1))).collect();
        lists.replace_range(at..lists.find("</w:numbering>").unwrap(), &named);
        return with(&bytes, &[("word/document.xml", &body), ("word/numbering.xml", &lists)]);
    }
    let mut body = part(&bytes, "content.xml");
    let (mut all, mut open) = (String::new(), 0);
    for (nth, (list, level, words)) in items.iter().enumerate() {
        let fresh = nth == 0 || items[nth - 1].0 != *list;
        if fresh { while open > 0 { all += "</text:list-item></text:list>"; open -= 1; } }
        while open > level + 1 { all += "</text:list-item></text:list>"; open -= 1; }
        if open == level + 1 { all += "</text:list-item><text:list-item>"; }
        while open < level + 1 { all += &format!("<text:list{}><text:list-item>", if open == 0 { format!(" text:style-name=\"LX{list}\"") } else { String::new() }); open += 1; }
        all += &format!("<text:p>{words}</text:p>");
    }
    while open > 0 { all += "</text:list-item></text:list>"; open -= 1; }
    let (from, to) = (body.find("<text:list ").unwrap(), body.rfind("<text:p").unwrap());
    body.replace_range(from..to, &all);
    let styles: String = (0..2).map(|list| format!("<text:list-style style:name=\"LX{list}\">{}</text:list-style>", RANKS[list])).collect();
    let body = body.replace("</office:automatic-styles>", &format!("{styles}</office:automatic-styles>")).replacen(" xmlns:text=", " xmlns:loext=\"urn:org:documentfoundation:names:experimental:office:xmlns:loext:1.0\" xmlns:text=", 1);
    with(&bytes, &[("content.xml", &body)])
}
const SEEN: [&str; 9] = ["1. One", "(a) a", "(b) b", "1.b-i i", "2. Two", "(a) c", "✓ done", "- and so", "the end"];

/// Opens the dialog and goes through its fields: a text is typed instead of the one there, `>` and `<` choose, a space ticks.
fn asked(s: &mut Screen, answers: &[(usize, &str)]) -> Outcome {
    menu(s, "Paragraph", "What a list");
    assert!(s.status().contains(" DIALOG=FORM"), "{}", s.status());
    let mut at = 0;
    for &(field, answer) in answers {
        while at < field { press(s, KEY_DOWN); at += 1; }
        if answer.starts_with(['>', '<']) { for c in answer.chars() { press(s, if c == '>' { KEY_RIGHT } else { KEY_LEFT }); } } else if answer == " " { typed(s, answer); } else { for _ in 0..70 { press(s, KEY_BACKSPACE); } typed(s, answer); }
    }
    press(s, KEY_ENTER)
}

#[test]
fn office_files_have_them() {
    for format in KINDS {
        let lists = if format == Format::Odt { "content.xml" } else { "word/numbering.xml" };
        let bytes = file(format);
        let document = opened(&bytes, format);
        assert_eq!(told(&document), SEEN, "{format:?}");
        // Words typed in the file leave its lists as they are.
        let mut s = Screen::new(Document::default());
        opens(&mut s, &bytes, if format == Format::Odt { "ram:a.odt" } else { "ram:a.docx" });
        draw(&mut s, 100, 40);
        s.editor.put_cursor(1, 1);
        typed(&mut s, "x");
        let saved = saves(&mut s);
        if format == Format::Docx { are_same(&part(&saved, lists), &part(&bytes, lists), "words typed"); }
        let mut seen = SEEN.map(String::from);
        seen[1] = "(a) ax".into();
        assert_eq!(told(&opened(&saved, format)), seen, "{format:?}");
        // Another sign for the inner lists is there when the file is opened again, and the other list has its own still.
        asked(&mut s, &[(0, ">>>>>>")]);
        assert!(s.status().contains("SAID=The item here begins with a)"), "{}", s.status());
        for (at, words) in [(1, "a) ax"), (2, "b) b"), (5, "a) c")] { seen[at] = words.into(); }
        assert_eq!(told(&s.editor.document), seen, "{format:?}");
        let saved = saves(&mut s);
        assert_eq!(told(&opened(&saved, format)), seen, "{format:?}\n{}", part(&saved, lists));
        // As it was made here it says the same in a file of every kind.
        for other in KINDS { assert_eq!(told(&opened(&made(&document.clone().loosened(false), other).bytes, other)), SEEN, "{format:?} as {other:?}"); }
        let page = hypertext::page(&document, "a", &|from| from.into(), &|_| None, hypertext::BARE).text;
        assert!(page.contains("<li style=\"list-style-type:'(b) '\">") || page.contains("(b) "), "{page}");
        assert_eq!(told(&web::read(&page).unwrap()), SEEN, "{page}");
    }
}

#[test]
fn they_are_typed() {
    for (words, wanted) in [("1) a\nb", ["1) a", "2) b"]), ("(4) a\nb", ["(4) a", "(5) b"]), ("a) a\nb", ["a) a", "b) b"]), ("(а) a\nb", ["(а) a", "(б) b"]), ("i) a\nb", ["i) a", "ii) b"]), ("7. a\nb", ["7. a", "8. b"]), ("- a\nb", ["- a", "- b"]), ("b) a\nb", ["b) a", "b"]), ("(2024) a\nb", ["(2024) a", "b"])] {
        let mut s = open(&ours(""));
        typed(&mut s, words);
        assert_eq!(told(&s.editor.document), wanted, "{words}");
    }
    // Another list right after one goes on with it only if its items begin alike; a step takes that back and leaves the words.
    let mut s = open(&ours("1. one\n\nx\n"));
    s.editor.put_cursor(1, 0);
    typed(&mut s, "a) ");
    assert_eq!(told(&s.editor.document), ["1. one", "a) x"]);
    s.editor.undo(false);
    assert_eq!(told(&s.editor.document), ["1. one", "a) x"].map(|words| words.trim_start_matches("- ")));
    assert!(s.editor.document.paragraphs[1].within.is_empty());
    let mut s = open(&ours("1. one\n\nx\n"));
    s.editor.put_cursor(1, 0);
    typed(&mut s, "5. ");
    assert_eq!(told(&s.editor.document), ["1. one", "2. x"]);
}

#[test]
fn inner_lists_are_like_those_before_them() {
    let mut s = open(&ours(LAW));
    // An item put under the one before it: as the lists do that are as deep there.
    s.editor.put_cursor(4, 3);
    press(&mut s, KEY_ENTER);
    typed(&mut s, "Three\nFour");
    press(&mut s, KEY_TAB);
    assert_eq!(told(&s.editor.document), ["1. One", "(a) a", "(b) b", "1.b.i i", "2. Two", "3. Three", "(a) Four", "– dash"]);
    s.key(key(KEY_TAB, MOD_SHIFT));
    assert_eq!(told(&s.editor.document)[5..7], ["3. Three", "4. Four"]);
    // Numbers that name those around them do so after each step in and out.
    let mut s = open(&ours("{.list sign=\"%n\"}\n1. a\n2. b\n\n   {.list sign=\"%1.%n\"}\n   1. c\n   2. d\n"));
    s.editor.put_cursor(3, 0);
    press(&mut s, KEY_TAB);
    assert_eq!(told(&s.editor.document), ["1 a", "2 b", "2.1 c", "2.1.1 d"]);
    s.key(key(KEY_TAB, MOD_SHIFT));
    assert_eq!(told(&s.editor.document), ["1 a", "2 b", "2.1 c", "2.2 d"]);
}

#[test]
fn a_dialog_changes_them() {
    let mut s = open(&ours("1. one\n\n   1. a\n   2. b\n\n2. two\n\n   1. c\n\n      - deep\n\ntext\n"));
    let all = |s: &Screen| told(&s.editor.document);
    let was = all(&s);
    s.editor.put_cursor(2, 0);
    menu(&mut s, "Paragraph", "What a list");
    let rows = draw(&mut s, 100, 40).0.join("\n");
    for words in ["The one at the cursor: 2.", "All items", "As they are", "%1 the outermost one's", "%n.", "Its figures", "1, 2, 3", "Its first number:", "[x] Also lists as deep in the same one that are alike"] { assert!(rows.contains(words), "{words}\n{rows}"); }
    press(&mut s, KEY_ENTER);
    assert!(!s.editor.modified() && s.dialog.is_none(), "{}", s.status());
    // All lists as deep as this one; then this one alone; then from another number.
    asked(&mut s, &[(0, ">>>>>>>")]);
    assert_eq!(all(&s), ["1. one", "(a) a", "(b) b", "2. two", "(a) c", "- deep", "text"]);
    asked(&mut s, &[(0, ">>>>"), (4, " ")]);
    assert_eq!(all(&s), ["1. one", "1.1 a", "1.2 b", "2. two", "(a) c", "- deep", "text"]);
    asked(&mut s, &[(1, "§ %1/%n"), (2, ">>"), (3, "4")]);
    assert_eq!(all(&s)[1..5], ["§ 1/IV a", "§ 1/V b", "2. two", "(a) c"]);
    // A sign instead of numbers, and figures instead of a sign.
    asked(&mut s, &[(0, &">".repeat(WAYS.len()))]);
    assert_eq!(all(&s)[1..3], ["✓ a", "✓ b"]);
    asked(&mut s, &[(2, ">>>>>")]);
    assert_eq!(all(&s)[1..3], ["a. a", "b. b"]);
    // What cannot be is said, and nothing is changed.
    let now = all(&s);
    for (field, words, why) in [(1, "%2.%n", "only the numbers up to %1"), (1, "", "begins with something"), (1, &*"z".repeat(64), "no more than 63"), (3, "x", "from 0 to 999999999"), (3, "1000000000", "from 0 to 999999999")] {
        asked(&mut s, &[(field, words)]);
        let rows = draw(&mut s, 100, 40).0.join("\n");
        assert!(s.status().contains("DIALOG=FORM") && rows.contains(why), "{words}\n{rows}");
        press(&mut s, KEY_ESC);
        assert_eq!(all(&s), now);
    }
    s.editor.put_cursor(5, 0);
    asked(&mut s, &[(3, "4")]);
    assert!(draw(&mut s, 100, 40).0.join("\n").contains("without numbers has no first one"));
    press(&mut s, KEY_ESC);
    s.editor.put_cursor(0, 0);
    asked(&mut s, &[(1, "%1.%n")]);
    assert!(draw(&mut s, 100, 40).0.join("\n").contains("no items around these"));
    press(&mut s, KEY_ESC);
    // No list, no dialog.
    s.editor.put_cursor(6, 0);
    menu(&mut s, "Paragraph", "What a list");
    assert!(s.status().contains("WRONG=The cursor is in no list") && s.dialog.is_none(), "{}", s.status());
    // A list with boxes becomes one with numbers.
    while s.editor.undo(false) {}
    assert_eq!(all(&s), was);
    let mut s = open(&ours("- [x] one\n- [ ] two\n"));
    asked(&mut s, &[(0, ">>")]);
    assert_eq!(all(&s), ["1) one", "2) two"]);
}

/// Whatever is asked of any list, all files of it say the same again.
#[test]
fn any_list_takes_any_signs() {
    for seed in 0..random::rounds(300) {
        let mut dice = random::Dice(seed * 77 + 5);
        // As a file of it is read: what none can say is gone then.
        let first = files::read(writing::write(&random::any(seed * 6 + 5)).text.as_bytes()).unwrap().0;
        let mut editor = Editor::new(first.clone());
        let places: Vec<usize> = (0..editor.document.paragraphs.len()).filter(|&at| editor.document.paragraphs[at].within.iter().any(|frame| matches!(frame, Frame::Item(_)))).collect();
        for _ in 0..3 {
            if places.is_empty() { break; }
            editor.put_cursor(places[dice.roll(places.len())], 0);
            let Some((item, depth)) = editor.innermost() else { continue };
            let (text, form) = signs::way(dice.roll(WAYS.len()), depth);
            let own = signs(&text, form).unwrap();
            let numbered = own.counts();
            if editor.sign(signs::Wish { signs: signs::unusual(Some(own), numbered, depth), numbered, from: numbered.then(|| dice.roll(30) as u32), alike: dice.roll(2) == 0 }).is_err() { continue; }
            let (now, _) = editor.innermost().unwrap();
            assert!(now.from.is_some() == numbered && now.ticked.is_none() && now.list == item.list, "seed {seed}");
        }
        let document = &editor.document;
        assert!(crate::containers::sound(document), "seed {seed}");
        let (again, _) = files::read(writing::write(document).text.as_bytes()).unwrap();
        assert_eq!(told(&again), told(document), "seed {seed}");
        while editor.undo(false) {}
        assert_eq!(editor.document.differs(&first), None, "seed {seed}");
    }
}
