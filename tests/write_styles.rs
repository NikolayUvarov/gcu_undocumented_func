//! How the kinds of paragraphs of a document look (258-APP-0355), for tests/write_screen_host.rs: what files say of it, its
//! dialogs, and what is made of it in the text, on pages and in every kind of file.
use super::*;
use crate::faces::{Face, Fonts};
use crate::pages::flow::{Piece, What};
use crate::pages::paging::Pager;
use crate::pages::{lead, Setting, Sheet, Style, INK, POINT};
use crate::paper::Paper;
use crate::styles::{from_line, from_points, Font, Line, Says, Styles, BODY, CODE, HEADING, QUOTE, SORTS, TITLE};

fn takes(name: &str, words: &str) -> Option<Styles> { let mut styles = Styles::default(); styles.takes(name, words).map(|()| styles) }

#[test]
fn looks_are_said_in_words() {
    assert!(Styles::default().said().is_empty() && Styles::default().sound().is_some());
    let mut styles = Styles::default();
    styles.all[HEADING] = Says { colour: Some([0x80, 0, 0]), size: Some(405), bold: None, ..styles.all[HEADING] };
    styles.all[QUOTE] = Says { italic: Some(true), left: Some(125), first: Some(-50), line: Some(Line::Least(280)), page: Some(false), ..Says::default() };
    styles.all[BODY] = Says { font: Some(Font::Sans), align: Some(Align::Both), line: Some(Line::Part(150)), ..styles.all[BODY] };
    assert_eq!(styles.said(), [("body", String::from("font=sans align=justify line=150%")), ("heading-1", "size=20.25pt bold=body color=#800000".into()), ("quote", "italic=yes line=14pt+ left=12.5mm first=-5mm new-page=no".into())]);
    // Any of them comes back out of its words, and whatever a word is, only what can be is taken.
    let mut dice = random::Dice(7);
    for seed in 0..random::rounds(4000) {
        let (styles, mut again) = (random::looked(seed), Styles::default());
        for (name, words) in styles.said() {
            again.takes(name, &words).unwrap_or_else(|| panic!("seed {seed}: {words}"));
            let broken = random::broken(&mut dice, &words);
            if let Some(odd) = takes(name, &broken) { assert!(odd.sound().is_some(), "{broken}"); for (name, words) in odd.said() { assert_eq!(takes(name, &words), Some(odd), "{broken}"); } }
        }
        assert_eq!(again, styles, "seed {seed}");
    }
    for odd in ["size=1pt", "size=201pt", "size=12", "size=pt", "size=-3pt", "font=Arial", "bold", "bold=on", "color=red", "align=own", "above=501pt", "line=49%", "line=501%", "line=0pt", "line=1.5", "left=-1mm", "left=301mm", "first=101mm", "width=3", "=", "size=1,2.3pt"] { assert_eq!(takes("quote", odd), None, "{odd}"); }
    // The body has all of it, and is no page for each paragraph.
    for odd in ["size=body", "font=body", "new-page=yes", "new-page=body"] { assert_eq!(takes("body", odd), None, "{odd}"); }
    assert!(takes("body", "color=body").is_some() && takes("head", "size=12pt").is_none() && takes("title", "font=mono size=body").is_some());
    let told = |styles: &Styles, sort| styles.of(sort).told(|_| "red".into());
    assert_eq!([told(&styles, BODY), told(&styles, HEADING), told(&styles, QUOTE)], ["Sans 11, edge to edge, room 0 and 8, line 150 %", "Sans 20.25, red, room 18 and 6, line 150 %", "Sans 11, italic, edge to edge, room 0 and 8, line 14 pt+, in 12.5, 0, -5"]);
    assert_eq!(told(&styles, CODE), "Mono 9.5, room 0 and 8, line 120 %");
    assert_eq!([from_line(" 14,5 pt + "), from_line("14 pt"), from_line("120%"), from_line("120"), from_line("1.5 %")], [Some(Line::Least(290)), Some(Line::Exact(280)), Some(Line::Part(120)), None, None]);
    assert_eq!([from_points("10.5"), from_points("10,05"), from_points("0.05"), from_points("1e3"), from_points("99999")], [Some(210), Some(201), Some(1), None, None]);
}

/// A kind can have a line under its words, and have them in capitals (000-APP-0412); those that are in both are in all capitals.
#[test]
fn a_kind_is_underlined_and_in_capitals() {
    let of = |words: &str| takes("heading-2", words).unwrap().of(HEADING + 1);
    let marks = |words: &str| of(words).marks() & !STRONG;
    assert_eq!([marks(""), marks("underlined=yes"), marks("capitals=yes"), marks("small-capitals=yes"), marks("capitals=yes small-capitals=yes")], [0, UNDERLINE, CAPITALS, SMALL, CAPITALS]);
    assert_eq!(takes("heading-2", "capitals=yes small-capitals=yes").unwrap().sound().unwrap().said()[0].1, "capitals=yes");
    let told = |words: &str| of(words).told(|_| "red".into());
    assert_eq!([told("underlined=yes capitals=yes"), told("small-capitals=yes")].map(|told| String::from(told.split(", room").next().unwrap())), ["Serif 15, bold, underlined, capitals", "Serif 15, bold, small capitals"]);
    // Small ones of the body are large in a kind that says so, and none are left where it says that.
    let mut styles = takes("body", "small-capitals=yes").unwrap();
    styles.takes("title", "capitals=yes").unwrap();
    styles.takes("quote", "small-capitals=no").unwrap();
    assert_eq!([styles.of(BODY).marks(), styles.of(TITLE).marks(), styles.of(QUOTE).marks()], [SMALL, CAPITALS, 0]);
    for odd in ["underlined", "underlined=double", "capitals=small", "small-capitals="] { assert_eq!(takes("title", odd), None, "{odd}"); }

    // A heading whose words have it not, and words that have one of their own.
    let text = "---\nwrite: 2\nwrite-heading-1: underlined=yes capitals=yes\n---\n\n# one [two]{.smallcaps}\n\n{underlined=no capitals=no}\n# three [four]{.smallcaps}\n";
    let mut s = open(text);
    assert_eq!(writing::write(&s.editor.document).text, text);
    let marks = |document: &Document, at: usize| -> Vec<Marks> { let of = document.styles.manner(&document.paragraphs[at]).marks(); document.paragraphs[at].rich.spans().map(|(_, look)| cased(look.marks | of) & !STRONG).collect() };
    assert_eq!([marks(&s.editor.document, 0), marks(&s.editor.document, 1)], [vec![UNDERLINE | CAPITALS; 2], vec![0, SMALL]]);
    let rows = draw(&mut s, 60, 25).0.join("\n");
    assert!(rows.contains("ONE TWO") && rows.contains("three four"), "{rows}");
    // The dialog sets them: one choice for both sorts of capitals.
    restyled(&mut s, HEADING, &[(5, " "), (6, ">")]);
    assert_eq!(s.editor.document.styles.said()[0].1, "underlined=no capitals=no small-capitals=yes");
    assert!(s.status().ends_with("SAID=Heading 1: Serif 18, bold, small capitals, room 18 and 6, line 120 %"), "{}", s.status());
    restyled(&mut s, HEADING, &[(6, "<<")]);
    assert_eq!(s.editor.document.styles.of(HEADING).marks(), STRONG);
    restyled(&mut s, BODY, &[(5, " "), (6, ">")]);
    assert_eq!([marks(&s.editor.document, 0), vec![s.editor.document.styles.of(QUOTE).marks()]], [vec![0, SMALL], vec![UNDERLINE | CAPITALS]]);
}

#[test]
fn markdown_says_them_after_its_first_line() {
    let of = |text: &str| { let (document, _) = files::read(text.as_bytes()).unwrap(); let said = writing::write(&document).text; assert_eq!(said, text); document };
    let one = of("---\nwrite: 2\nwrite-heading-1: color=#800000\nwrite-body: size=12pt\n---\n\n# a\n");
    assert_eq!((one.styles.all[HEADING].colour, one.styles.of(HEADING + 4).size, one.paragraphs.len()), (Some([0x80, 0, 0]), 240, 1));
    // Before the line that says what the file is, and among those of others.
    let two = of("---\nauthor: A\nwrite-body: size=12pt\nwrite: 2 recording\n---\n*  a\n");
    assert_eq!((two.styles.of(BODY).size, two.recording, two.paragraphs[0].text()), (240, true, "---\nauthor: A\n---"));
    // What is not understood makes a text of another edition, whose first lines stay; and so do those of a file that is not ours.
    for odd in ["write-body: size=1pt", "write-footer: size=12pt", "write-quote: shade=yes"] { let text = format!("---\nwrite: 2\n{odd}\n---\n\na\n"); let document = of(&text); assert!(!document.own && document.styles == Styles::default() && document.paragraphs[0].text().contains(odd), "{odd}"); }
    assert!(of("---\nwrite-body: size=12pt\n---\n\na\n").styles == Styles::default());
    // Other looks change those lines and nothing else.
    let mut document = of("---\nwrite: 2 paper=Letter margins=25.4\nauthor: A\n---\n\n*  a\n");
    document.styles = one.styles;
    let text = writing::write(&document).text;
    assert_eq!(text, "---\nwrite: 2 paper=Letter margins=25.4\nwrite-body: size=12pt\nwrite-heading-1: color=#800000\nauthor: A\n---\n\n*  a\n");
    let mut document = of(&text);
    document.styles = Styles::default();
    assert_eq!(writing::write(&document).text, "---\nwrite: 2 paper=Letter margins=25.4\nauthor: A\n---\n\n*  a\n");
    let mut document = of("*  a\n");
    document.styles = one.styles;
    assert!(settled::own(&document));
    assert_eq!(writing::write(&document).text, "---\nwrite: 2\nwrite-body: size=12pt\nwrite-heading-1: color=#800000\n---\n\n*  a\n");
}

/// Opens the dialog of a kind and goes through its fields: a text is typed instead of the one there, `>` and `<` choose.
pub fn restyled(s: &mut Screen, sort: usize, answers: &[(usize, &str)]) -> Outcome {
    s.key(key(f(2), MOD_SHIFT));
    assert!(s.status().contains(" DIALOG=STYLES"), "{}", s.status());
    press(s, KEY_HOME);
    for _ in 0..sort { press(s, KEY_DOWN); }
    press(s, KEY_ENTER);
    assert!(s.status().contains(" DIALOG=FORM"), "{}", s.status());
    let mut at = 0;
    for &(field, answer) in answers {
        while at < field { press(s, KEY_DOWN); at += 1; }
        if answer.starts_with(['>', '<']) { for c in answer.chars() { press(s, if c == '>' { KEY_RIGHT } else { KEY_LEFT }); } } else if (3..6).contains(&field) || (11..13 + usize::from(sort != BODY)).contains(&field) { typed(s, answer); } else { for _ in 0..40 { press(s, KEY_BACKSPACE); } typed(s, answer); }
    }
    press(s, KEY_ENTER)
}

#[test]
fn a_dialog_changes_a_kind_everywhere() {
    let mut s = open("# one\n\ntwo\n\n> three\n\n# four\n");
    assert!(!s.status().contains("STYLES="));
    // The list has the cursor's kind chosen, and says how each looks.
    menu(&mut s, "Paragraph", "How each kind");
    let rows = draw(&mut s, 100, 40).0.join("\n");
    assert!(rows.contains("  Body       Serif 11, room 0 and 8, line 120 %") && rows.contains("  Heading 1  Serif 18, bold, room 18 and 6, line 120 %") && rows.contains("  Heading 6  Serif 11, italic, room 8 and 3") && rows.contains("  Code       Mono 9.5"), "{rows}");
    press(&mut s, KEY_ENTER);
    assert!(draw(&mut s, 100, 40).0.join("\n").contains("All of the kind: Heading 1"));
    press(&mut s, KEY_ENTER);
    assert!(!s.editor.modified() && s.dialog.is_none(), "{}", s.status());
    // Only what was touched is said: the letters stay those of the body.
    restyled(&mut s, HEADING, &[(1, ">>>"), (7, "20,5"), (9, "24 3")]);
    assert!(s.status().contains("UNDO=1/0 CHANGED") && s.status().ends_with(" STYLES=1 FILE=ram:a.md SAID=Heading 1: Serif 20.5, bold, red, room 24 and 3, line 120 %"), "{}", s.status());
    assert_eq!(s.editor.document.styles.said(), [("heading-1", String::from("size=20.5pt color=#c00000 above=24pt below=3pt"))]);
    restyled(&mut s, BODY, &[(0, ">"), (2, ">>>"), (8, "150 %"), (10, "0, 0, 12,5")]);
    assert_eq!((s.editor.document.styles.of(HEADING).font, s.editor.document.styles.of(QUOTE).first, s.editor.document.styles.of(HEADING).first), (Font::Sans, 125, 0));
    assert_eq!(s.editor.document.styles.said()[0].1, "font=sans align=justify line=150% first=12.5mm");
    restyled(&mut s, QUOTE, &[(0, ">"), (4, " "), (12, " ")]);
    assert_eq!(s.editor.document.styles.said()[2].1, "font=serif italic=yes new-page=yes");
    restyled(&mut s, QUOTE, &[(0, "<"), (7, "")]);
    assert_eq!(s.editor.document.styles.said()[2].1, "italic=yes new-page=yes");
    assert!(s.status().contains(" STYLES=3 ") && s.status().contains("UNDO=4/0"), "{}", s.status());
    // An emptied field of the body is as in a new document, one of another kind as the body has it.
    restyled(&mut s, BODY, &[(8, ""), (10, "")]);
    assert_eq!(s.editor.document.styles.said()[0].1, "font=sans align=justify");
    restyled(&mut s, HEADING, &[(7, ""), (9, "")]);
    assert_eq!(s.editor.document.styles.said()[1].1, "size=body color=#c00000 above=body below=body");
    restyled(&mut s, HEADING, &[(11, " ")]);
    assert_eq!(s.editor.document.styles.changed().collect::<Vec<_>>(), [BODY, QUOTE]);
    // What cannot be is said, and nothing is changed.
    let was = s.editor.document.styles;
    for (field, typed_, why) in [(7, "big", "a number of points"), (7, "1", "2 to 200 pt"), (8, "1.5", "a line is as 120 %"), (8, "900 %", "lines 50 to 500 %"), (9, "6", "two numbers"), (9, "600, 1", "room to 500 pt"), (10, "10 0", "three numbers"), (10, "400, 0, 0", "300 mm")] {
        restyled(&mut s, HEADING + 1, &[(field, typed_)]);
        let rows = draw(&mut s, 100, 40).0.join("\n");
        assert!(s.status().contains("DIALOG=FORM") && rows.contains(why), "{typed_}\n{rows}");
        press(&mut s, KEY_ESC);
        assert_eq!(s.editor.document.styles, was);
    }
    let steps = 7;
    for _ in 0..steps { assert!(s.editor.undo(false)); }
    assert!(s.editor.document.styles == Styles::default() && !s.editor.modified() && !s.editor.undo(false));
    for _ in 0..steps { assert!(s.editor.undo(true)); }
    assert_eq!(s.editor.document.styles, was);
    // The place says it; and it is no change that is recorded.
    menu(&mut s, "View", "About");
    let rows = draw(&mut s, 100, 40).0.join("\n");
    assert!(rows.contains("Heading 1: Sans 18, bold, room 18 and 6, line 120 %"), "{rows}");
    press(&mut s, KEY_ESC);
    s.settings.name = "Eve".into();
    menu(&mut s, "Review", "Changes: recorded");
    restyled(&mut s, TITLE, &[(2, ">>")]);
    assert!(s.status().contains(" STYLES=3 ") && s.status().contains("SAID=Not recorded as a change. Title: Sans 28, "), "{}", s.status());
}

#[test]
fn a_press_chooses_a_kind() {
    let mut s = open("one\n");
    s.key(key(f(2), MOD_SHIFT));
    let rows = draw(&mut s, 100, 40).0;
    let y = rows.iter().position(|row| row.contains("  Quote ")).unwrap();
    s.pointer(20, y, 1, 0);
    assert!(draw(&mut s, 100, 40).0.join("\n").contains("All of the kind: Quote"), "{}", s.status());
    // On a small screen all of the form is there too.
    let rows = draw(&mut s, 80, 25).0.join("\n");
    assert!(rows.contains("Each begins a page") && rows.contains("[ OK ]") | rows.contains(" OK "), "{rows}");
}

/// The text view shows how lines stand and their colour; what the words have themselves comes first.
#[test]
fn the_text_shows_them() {
    let mut s = open("---\nwrite: 2\nwrite-body: align=right color=#40a0ff\nwrite-title: align=center\n---\n\ntwo **three**\n\n{align=left}\nleft\n\n| a | b |\n| - | :-: |\n| wide enough | c |\n");
    let (rows, cells, _) = draw(&mut s, 60, 25);
    let at = |word: &str| rows.iter().enumerate().find_map(|(y, row)| row.find(word).map(|x| (y, row[..x].chars().count()))).unwrap_or_else(|| panic!("no {word}: {rows:#?}"));
    let ((y, x), (left, first)) = (at("two three"), at("left"));
    assert!(x > first + 30, "{rows:#?}");
    assert!(cells[y * 60 + x].style.fg == 0x40_A0FF && cells[y * 60 + x + 4].style.fg != 0x40_A0FF && cells[left * 60 + first].style.fg == 0x40_A0FF);
}

pub fn paged(document: &Document) -> Vec<Vec<(i32, Piece)>> {
    let none = |_: &str| None;
    let set = Setting::new(document, &none);
    let (mut pager, mut fonts, mut all) = (Pager::new(&set), Fonts::new(), Vec::new());
    while let Some(page) = pager.next(&set, &mut fonts) { all.push(page.pieces.into_iter().map(|put| (put.y, put.piece)).collect()); }
    all
}

/// A paragraph of a kind that says nothing itself.
pub fn one_of(sort: usize) -> Paragraph {
    let kind = match sort { TITLE => Kind::Title, CODE => Kind::Code, _ if (HEADING..QUOTE).contains(&sort) => Kind::Heading((sort - HEADING + 1) as u8), _ => Kind::Body };
    Paragraph { kind, within: if sort == QUOTE { vec![Frame::Quote(1)] } else { Vec::new() }, ..Paragraph::default() }
}

/// In a new document all is as it was before there was a choice; and what a kind says is seen on its pages.
#[test]
fn pages_show_them() {
    let new = Styles::default();
    let of = |sort: usize, small| { let style = Style::of(&new, &one_of(sort), small); (style.size, style.face, style.before, style.after) };
    let pt = |n: i32| n * POINT;
    assert_eq!([of(BODY, false), of(TITLE, false), of(HEADING, false), of(HEADING + 1, false), of(HEADING + 2, false), of(HEADING + 3, false), of(HEADING + 4, false), of(HEADING + 5, false), of(QUOTE, false), of(CODE, false)],
        [(176, Face::Plain, 0, pt(8)), (448, Face::Plain, 0, pt(8)), (288, Face::Bold, pt(18), pt(6)), (240, Face::Bold, pt(14), pt(5)), (208, Face::Bold, pt(12), pt(4)), (192, Face::BoldItalic, pt(10), pt(3)), (176, Face::Bold, pt(8), pt(3)), (176, Face::Italic, pt(8), pt(3)), (176, Face::Plain, 0, pt(8)), (152, Face::Mono, 0, pt(8))]);
    assert_eq!(of(BODY, true), (144, Face::Plain, 0, pt(2)));
    for sort in 0..SORTS.len() { for small in [false, true] { let style = Style::of(&new, &one_of(sort), small); assert_eq!(((style.up, style.down), style.ink, style.page), (lead(style.size), INK, false), "{sort}"); } }

    let long = "words of a paragraph that goes on for more than one line of the page, as most of them do in a text that is read; ".repeat(2);
    let text = format!("# Head\n\n{long}\n\n> {long}\n\n- {long}\n\n# Next\n\nend\n");
    let mut document = files::read(text.as_bytes()).unwrap().0;
    let lines = |document: &Document| -> Vec<Vec<(i32, i32, i32, i32, usize)>> { paged(document).iter().map(|page| page.iter().filter_map(|(y, piece)| match &piece.what { What::Line { text, nth, x } => { let line = &text.lines[*nth]; Some((*y, piece.high, x + line.x, line.wide, text.paragraph)) } _ => None }).collect()).collect() };
    let was = lines(&document);
    assert_eq!(was.len(), 1);
    let line = |all: &[Vec<(i32, i32, i32, i32, usize)>], paragraph: usize, nth: usize| *all.iter().flatten().filter(|line| line.4 == paragraph).nth(nth).unwrap();
    // The body's room: a line of 20 pt, 30 pt between paragraphs, 10 mm to the left, the first line 5 mm more.
    document.styles.takes("body", "line=20pt above=30pt left=10mm first=5mm").unwrap();
    let now = lines(&document);
    let mm = |n: i64| (n * 720 * i64::from(POINT) / 254) as i32;
    assert_eq!((line(&now, 1, 0).1, line(&now, 1, 1).0 - line(&now, 1, 0).0), (pt(20), pt(20)));
    assert_eq!((line(&now, 1, 0).2, line(&now, 1, 1).2), (mm(10) + mm(5), mm(10)));
    assert_eq!((line(&now, 2, 0).2, line(&now, 2, 1).2), (pt(14) + mm(10) + mm(5), pt(14) + mm(10)));
    // An item has a place of its own, and a heading is not set in with the text.
    assert_eq!((line(&now, 3, 0).2, line(&now, 3, 1).2, line(&now, 0, 0).2), (line(&was, 3, 0).2, line(&was, 3, 1).2, 0));
    let second = line(&now, 1, 0).0 - line(&now, 0, 0).0 - line(&now, 0, 0).1;
    assert_eq!(second, pt(30), "the larger of the two rooms");
    // Every heading begins a page, but there is none before the first one; and the words stand elsewhere.
    document.styles = Styles::default();
    document.styles.takes("heading-1", "new-page=yes align=center").unwrap();
    let now = lines(&document);
    assert_eq!((now.len(), now[1][0].4), (2, 4));
    let sheet = Sheet::of(&document.paper);
    let head = line(&now, 0, 0);
    assert!((sheet.wide() / 2 - pt(26)..sheet.wide() / 2 - pt(18)).contains(&head.2), "{head:?}");
    // Letters without serifs have lines of their own height, larger ones larger lines and a wider step to an item's words.
    document.styles = Styles::default();
    document.styles.takes("body", "font=sans size=22pt").unwrap();
    let style = Style::of(&document.styles, &one_of(BODY), false);
    assert_eq!((style.face, style.size, style.up + style.down), (Face::Sans, 352, 22 * 64 * 16 * 1013 / 900 + 22 * 64 * 16 * 229 / 900));
    let now = lines(&document);
    assert_eq!((line(&now, 3, 0).2, line(&was, 3, 0).2), (pt(2 * 19), pt(24)));
    // A line may be lower than its letters, and no lower than it says.
    let high = |words: &str| { let style = Style::of(&takes("body", words).unwrap(), &one_of(BODY), false); style.up + style.down };
    assert_eq!((high("line=5pt"), high("line=5pt+"), high("line=40pt+")), (pt(5), high("line=100%"), pt(40)));
    assert!((high("line=216%") - 2 * high("line=108%")).abs() <= 1);
}

/// Letters that are higher than a page: a row of a table gives each page one line of them, and nothing stands below a page.
#[test]
fn large_letters_in_a_table_go_over_pages() {
    let mut document = files::read("one two three\n\n| a b c | d |\n|---|---|\n| e f g | h[^1] |\n\n[^1]: i j k\n".as_bytes()).unwrap().0;
    document.styles.takes("body", "size=200pt line=300%").unwrap();
    let room = Sheet::of(&document.paper).high();
    let all = paged(&document);
    let mut words = 0;
    for page in &all {
        let seen: Vec<_> = page.iter().filter(|(_, piece)| !matches!(piece.what, What::Space)).collect();
        // Of what is higher than the page there is one line, that of the head of a table's page beside it.
        assert!(seen.iter().filter(|(y, piece)| y + piece.high > room).count() <= 1, "{:?}", seen.iter().map(|(y, piece)| (*y, piece.high)).collect::<Vec<_>>());
        assert!(seen.iter().all(|(y, _)| *y < room));
        words += seen.len();
    }
    assert!(all.len() >= 8 && words >= 8, "{} pages, {words}", all.len());
}

/// Letters higher than the sheet, and lines that are, end somewhere all the same.
#[test]
fn any_looks_have_pages() {
    for seed in 0..random::rounds(300) {
        let mut document = random::any(seed);
        document.styles = random::looked(seed);
        document.paper = Paper { wide: 700, high: 500, margins: [50; 4], ends: crate::paper::ENDS };
        let count: usize = paged(&document).iter().map(Vec::len).sum();
        assert!(count > 0 || document.paragraphs.iter().all(|p| p.text().is_empty() || p.raw() || matches!(p.within.first(), Some(Frame::Note(_)))), "seed {seed}");
    }
    let mut document = files::read("# one\n\ntwo three\n\n- four\n".as_bytes()).unwrap().0;
    document.paper = Paper { wide: 300, high: 300, margins: [0; 4], ends: crate::paper::ENDS };
    document.styles.takes("body", "size=200pt line=500pt above=500pt below=500pt left=300mm right=300mm first=-100mm").unwrap();
    assert!((3..200).contains(&paged(&document).len()));
}

#[test]
fn every_kind_of_file_has_them_or_tells() {
    let mut s = open("# one\n\n> two\n");
    restyled(&mut s, HEADING, &[(1, ">>>"), (8, "14 pt+")]);
    restyled(&mut s, QUOTE, &[(0, ">>"), (12, " ")]);
    let styles = s.editor.document.styles;
    let page = hypertext::page(&s.editor.document, "a", &|from| from.into(), &|_| None, hypertext::BARE).text;
    assert!(page.contains("<meta name=\"write-heading-1\" content=\"color=#c00000 line=14pt+\" />\n<meta name=\"write-quote\" content=\"font=sans new-page=yes\" />\n<style>body{"), "{page}");
    assert!(page.contains("h1{font-family:\"PT Serif\",serif;font-size:18pt;font-weight:bold;font-style:normal;line-height:1.145;color:#c00000;text-align:left;margin:18pt 0mm 6pt 0mm;text-indent:0mm}") && page.contains("blockquote p{font-family:Arimo,Arial,sans-serif;font-size:11pt;font-weight:normal;font-style:normal;line-height:1.380;text-align:left;margin:0pt 0mm 8pt 0mm;text-indent:0mm;break-before:page}"), "{page}");
    let again = web::read(&page).unwrap();
    assert!(again.styles == styles && again.paragraphs[0].rich.runs.iter().all(|run| run.look == Look::default()), "{:?}", again.paragraphs[0]);
    assert_eq!(web::read(&page.replace("MIND Core", "Other")).unwrap().styles, Styles::default());
    assert_eq!(web::read(&page.replace("line=14pt+", "line=0pt")).unwrap().styles.changed().collect::<Vec<_>>(), [QUOTE]);
    // What the styles of a file cannot say is told of: letters of a part of half a point.
    let mut s = open("# one\n\n> two\n");
    restyled(&mut s, HEADING, &[(7, "14.25")]);
    named(&mut s, "ram:b.docx");
    assert!(s.status().contains("DIALOG=LEFT") && draw(&mut s, 100, 40).0.join("\n").contains("how its kinds of paragraphs look"), "{}", s.status());
    press(&mut s, KEY_ESC);
    named(&mut s, "ram:b.odt");
    assert!(!s.status().contains("DIALOG=LEFT"), "{}", s.status());
    for seed in 0..random::rounds(400) {
        let (mut document, styles) = (random::any(seed), random::looked(seed + 77));
        document.styles = styles;
        let text = writing::write(&document).text;
        assert_eq!(blocks::read(&text).unwrap().styles, styles, "seed {seed}: {text}");
        assert_eq!(web::read(&hypertext::page(&document, "a", &|from| from.into(), &|_| None, hypertext::BARE).text).unwrap().styles, styles, "seed {seed}");
        assert_eq!(packed::unpack(&packed::pack(&document, Place::default())).unwrap().0.styles, styles, "seed {seed}");
    }
}
