//! The numbers of headings (000-APP-0376): how they are said, what is counted, and where they are seen, for
//! tests/write_screen_host.rs.
use super::*;
use crate::contents;
use crate::headings::{self, Gap, Rule, Rules, Short, FIGURES, WAYS};
use crate::pages::flow::What;
use crate::ruled::pages;
use crate::styles::{Styles, HEADING};
use mind::numbers::Form;

const LAWS: &str = "---\nwrite: 2\nwrite-heading-1: number=\"Chapter %1.\" figures=roman gap=tab\nwrite-heading-2: number=\"%2)\" figures=lower-letters\n---\n\n";
fn text(s: &Screen) -> String { let text = super::text(s); text.strip_prefix(LAWS).map_or(text.clone(), Into::into) }
fn own(text: &str) -> Document { files::read(format!("{LAWS}{text}").as_bytes()).unwrap().0 }
/// The headings with their numbers, as people read them.
fn told(document: &Document) -> Vec<String> { contents::heads(document).iter().map(contents::Head::line).collect() }
fn rule(text: &str, form: Form) -> Option<Rule> { Rule::new(text, form) }

#[test]
fn rules_are_said_in_words() {
    let document = own("# a\n");
    let numbers = document.styles.numbers;
    assert_eq!(numbers[0], Some(Rule { text: Short::of("Chapter %1.").unwrap(), form: Form::Roman, start: 1, gap: Gap::Tab, through: false }));
    assert_eq!((numbers[1], &numbers[2..]), (rule("%2)", Form::LowerLetter), &[None; 4][..]));
    assert_eq!(writing::write(&document).text, format!("{LAWS}# a\n"));
    // What the first lines of a file would take for something else, and an empty text, beside other words of the same line.
    let mut styles = Styles::default();
    styles.all[HEADING].size = Some(400);
    styles.numbers[0] = Some(Rule { start: 3, through: true, ..rule("a: \"%1\" #&amp;", Form::Decimal).unwrap() });
    styles.numbers[5] = rule("", Form::Nothing);
    let said = styles.said();
    assert_eq!(said, [("heading-1", String::from("size=20pt number=\"a&#58; \\\"%1\\\" &#35;&amp;amp;\" from=3 goes-on=yes")), ("heading-6", "number=\"\" figures=none".into())]);
    let mut again = Styles::default();
    for (name, words) in &said { again.takes(name, words).unwrap(); }
    assert_eq!(again, styles);
    for seed in 0..random::rounds(3000) {
        let styles = Styles { numbers: random::numbered(seed), ..Styles::default() };
        let mut document = own("# a\n");
        document.styles = styles;
        let (again, _) = files::read(writing::write(&document).text.as_bytes()).unwrap();
        assert_eq!(again.styles, styles, "seed {seed}: {:?}", styles.said());
    }
    // What cannot be: other figures, a number that is none, that of a level under it, more than there is room for, or for what is no heading.
    let takes = |name: &str, words: &str| Styles::default().takes(name, words);
    assert!(takes("heading-2", "number=\"%1.%2\"").is_some() && takes("heading-2", &format!("number=\"{}\"", "a".repeat(63))).is_some());
    for odd in ["number=\"%3\"", "number=\"%2\" figures=greek", "number=\"%2\" from=-1", "number=\"%2\" from=+1", "number=\"%2\" from=65536", "number=\"%2\" gap=wide", "number=\"%2\" goes-on=maybe", "figures=roman", &format!("number=\"{}\"", "a".repeat(64))] { assert_eq!(takes("heading-2", odd), None, "{odd}"); }
    for name in ["body", "title", "quote", "caption"] { assert_eq!(takes(name, "number=\"%1\""), None, "{name}"); }
    // A level without a rule is always at its beginning.
    let rules: Rules = [None, rule("%1.%2 100%", Form::Decimal), None, None, None, None];
    assert_eq!(headings::plain(&rules)[1], rule("1.%2 100%", Form::Decimal));
    assert_eq!((headings::astray(&rules), headings::astray(&[rule("%2", Form::Decimal), None, None, None, None, None])), (None, Some(0)));
}

#[test]
fn headings_are_counted() {
    let document = own("# One\n\n## Two\n\n## Three\n\n### Not counted\n\n# Four\n\n> ## Quoted\n\n- # In a list\n\nx[^n]\n\n[^n]:\n    # In a note\n");
    assert_eq!(told(&document), ["Chapter I. One", "a) Two", "b) Three", "Not counted", "Chapter II. Four", "a) Quoted", "Chapter III. In a list"]);
    // One that says so has none, and those after it are counted as if it was not there.
    let document = own("# One\n\n{number=no}\n# Two\n\n# Three\n\n{number=no}\n### Any\n");
    assert_eq!(told(&document), ["Chapter I. One", "Two", "Chapter II. Three", "Any"]);
    assert_eq!(writing::write(&document).text, format!("{LAWS}# One\n\n{{number=no}}\n# Two\n\n# Three\n\n{{number=no}}\n### Any\n"));
    // Nor has one that was taken out as a whole.
    let document = own("# [One]{.deletion author=\"B\"}\n\n# [Two]{.insertion author=\"B\"}\n\n# T[hree]{.deletion author=\"B\"}\n");
    assert_eq!(headings::numbers(&document).into_values().collect::<Vec<_>>(), ["Chapter I.", "Chapter II."]);
    // The upper number of one that stands before all such is where its level begins; one that goes on does so over all above it.
    let mut document = own("## a\n\n# b\n\n## c\n");
    document.styles.numbers = [Some(Rule { start: 4, ..rule("%1", Form::Decimal).unwrap() }), Some(Rule { through: true, ..rule("%1-%2", Form::Decimal).unwrap() }), None, None, None, None];
    assert_eq!(told(&document), ["4-1 a", "5 b", "5-2 c"]);
    assert_eq!([headings::told(&document.styles.numbers, 1), headings::told(&document.styles.numbers, 0), headings::told(&WAYS[2].rules(), 2)], ["4-1, 4-2", "4, 5", "1., 2."]);
    // What is empty shows nothing and is counted.
    document.styles.numbers = [rule("", Form::Decimal), rule("%1.%2", Form::Decimal), None, None, None, None];
    assert_eq!(told(&document), ["1.1 a", "b", "2.1 c"]);
    for way in &WAYS { assert!(headings::astray(&way.rules()).is_none() && way.rules().iter().flatten().all(Rule::sound), "{}", way.name); }
    for (form, says, _) in FIGURES { if form != Form::Nothing { assert_eq!((1..=if form == Form::Dashes { 2 } else { 3 }).map(|n| form.write(n)).collect::<Vec<_>>().join(", "), says); } }
}

#[test]
fn the_text_shows_them() {
    let mut s = open(&format!("{LAWS}# One\n\n## Two of a few words that go on for more than a line of the text\n\n{{number=no}}\n## Three\n"));
    let rows = page(&mut s, 40, 20);
    assert!(rows.iter().any(|row| row.contains("Chapter I.  One")) && rows.iter().any(|row| row.contains("a) Two of")) && rows.iter().any(|row| row.ends_with(" Three")), "{rows:#?}");
    // The cursor is in the words: at their beginning it stands behind the number, and a press on the number is one there.
    s.editor.put_cursor(0, 0);
    let (rows, _, cursor) = draw(&mut s, 40, 20);
    let (x, y) = cursor.unwrap();
    let at = rows[y].chars().collect::<Vec<_>>()[..x].iter().collect::<String>();
    assert!(at.ends_with("Chapter I.  "), "{at:?}");
    s.pointer(x - 6, y, POINTER_LEFT, 0);
    s.pointer(x - 6, y, 0, 0);
    assert_eq!(s.editor.cursor(), Place { paragraph: 0, at: 0 });
    typed(&mut s, "x");
    assert!(text(&s).starts_with("# xOne\n"), "{}", text(&s));
    press(&mut s, KEY_END);
    press(&mut s, KEY_HOME);
    assert_eq!(s.editor.cursor(), Place { paragraph: 0, at: 0 });
    // The list of all headings has them, and so has what is taken as a plain text.
    press(&mut s, f(5));
    let rows = draw(&mut s, 80, 25).0.join("\n");
    assert!(rows.contains("Chapter I. xOne") && rows.contains("a) Two of"), "{rows}");
}

/// The words of each paragraph on a page as they are seen, a tab for a tab, with how many of them are its number.
fn seen(s: &mut Screen, page: usize) -> Vec<(String, usize)> {
    s.desk.as_mut().unwrap().with(&s.editor.document, |desk, set| desk.leaf(page, set).unwrap().page.pieces.iter().filter_map(|(_, piece)| match &piece.what { What::Line { text, nth: 0, .. } => Some((text.chars.iter().map(|&c| if c == '\u{2003}' { '\t' } else { c }).collect(), text.lead)), _ => None }).collect())
}

#[test]
fn the_pages_show_them() {
    let mut s = pages(&format!("{LAWS}{{.contents levels=2}}\nAll\n\n# One\n\n## Two\n\n{{number=no}}\n## Three\n\nwords\n"));
    said(&mut s);
    while s.works().is_some() {}
    said(&mut s);
    let all = seen(&mut s, 0);
    let lines: Vec<&str> = all.iter().map(|line| line.0.trim_end_matches('\n')).collect();
    assert_eq!(lines, ["All", "Chapter I. One\t1", "a) Two\t1", "Three\t1", "Chapter I.\tOne", "a) Two", "Three", "words"]);
    assert_eq!(all.iter().map(|line| line.1).collect::<Vec<_>>(), [0, 0, 0, 0, 11, 3, 0, 0]);
    // The cursor at the beginning of the words stands behind the number, and so does one that a press on the number puts there.
    s.editor.put_cursor(1, 0);
    let (x, y) = caret(&mut s).unwrap();
    s.editor.put_cursor(4, 0);
    let (left, _) = caret(&mut s).unwrap();
    assert!(x > left + 80, "{x} {left}");
    let top = 16 + s.ruler();
    for (at, wanted) in [(left + 20, 0), (x, 0), (x + 200, 3)] {
        s.editor.put_cursor(4, 2);
        s.key(key(KEY_END, 0));
        s.pointer_dot((at, y + top), POINTER_LEFT, 0, 0);
        s.pointer_dot((at, y + top), 0, 0, 0);
        assert_eq!(s.editor.cursor(), Place { paragraph: 1, at: wanted }, "{at}");
    }
    // Home goes to the beginning of the words, and what is typed there stands behind the number.
    press(&mut s, KEY_HOME);
    assert_eq!(s.editor.cursor(), Place { paragraph: 1, at: 0 });
    typed(&mut s, "x");
    said(&mut s);
    assert_eq!(seen(&mut s, 0)[4].0.trim_end(), "Chapter I.\txOne");
    // A heading before it: its number and the lines of the list are others at once.
    press(&mut s, KEY_HOME);
    press(&mut s, KEY_ENTER);
    s.editor.put_cursor(1, 0);
    s.editor.kind(Kind::Heading(1)).unwrap();
    typed(&mut s, "New");
    said(&mut s);
    while s.works().is_some() {}
    said(&mut s);
    let lines: Vec<String> = seen(&mut s, 0).into_iter().map(|line| line.0.trim_end().to_string()).collect();
    assert_eq!(lines[..7], ["All", "Chapter I. New\t1", "Chapter II. xOne\t1", "a) Two\t1", "Three\t1", "Chapter I.\tNew", "Chapter II.\txOne"], "{lines:?}");
}

/// Pages after changes are those of the same document opened anew: also those far from the change whose numbers it made others.
#[test]
fn pages_far_from_a_change_have_its_numbers() {
    let body: String = (0..12).map(|n| format!("# Part {n}\n\n{}", "A line of the part.\n\n".repeat(40))).collect();
    let mut s = pages(&format!("{LAWS}{body}"));
    let settle = |s: &mut Screen| { said(s); while s.works().is_some() {} s.desk.as_ref().unwrap().main.count() };
    let all = |s: &mut Screen| { let count = settle(s); (0..count).flat_map(|page| seen(s, page)).filter(|line| line.1 > 0).map(|line| line.0).collect::<Vec<_>>() };
    assert_eq!(all(&mut s).last().unwrap(), "Chapter XII.\tPart 11");
    for act in 0..4 {
        match act {
            0 => { s.editor.put_cursor(0, 0); s.editor.kind(Kind::Body).unwrap(); }
            1 => { s.editor.undo(false); }
            2 => { s.editor.document.styles.numbers[0].as_mut().unwrap().start = 5; s.desk = None; }
            _ => { s.editor.put_cursor(41, 0); s.editor.kind(Kind::Heading(2)).unwrap(); }
        }
        let mut fresh = pages(&writing::write(&s.editor.document).text);
        assert_eq!(all(&mut s), all(&mut fresh), "{act}");
    }
}

#[test]
fn web_pages_have_them() {
    let document = own("# One *a*\n\n## \\<Two>\n\n{number=no}\n## Three\n");
    let page = hypertext::page(&document, "a", &|from| from.into(), &|_| None, hypertext::BARE).text;
    assert!(page.contains("<span data-heading=\"\">Chapter I.\u{2003}</span>One") && page.contains("<span data-heading=\"\">a) </span>&lt;Two&gt;"), "{page}");
    // They are no words of the page when it is read again.
    let again = web::read(&page).unwrap();
    assert_eq!((again.differs(&document), again.styles), (None, document.styles), "{page}");
    assert_eq!(told(&again), ["Chapter I. One a", "a) <Two>", "Three"]);
    // Nor of what is taken: another document counts them itself.
    let mut s = open(&format!("{LAWS}# One\n\n## Two\n"));
    s.key(letter('a', MOD_CTRL));
    assert_eq!(chosen(&s), "One\nTwo");
}

#[test]
fn nothing_of_them_is_lost_on_the_way() {
    for seed in 0..random::rounds(600) {
        let document = random::any(seed * 6 + 5);
        let back = packed::unpack(&packed::pack(&document, Place::default())).unwrap().0;
        assert_eq!((back.differs(&document), back.styles), (None, document.styles), "seed {seed}");
        let page = web::read(&hypertext::page(&document, "a", &|from| from.into(), &|_| None, hypertext::BARE).text).unwrap();
        assert_eq!(page.styles, document.styles, "seed {seed}");
        let (again, _) = files::read(writing::write(&document).text.as_bytes()).unwrap();
        assert_eq!((told(&again), again.styles), (told(&document), document.styles), "seed {seed}");
    }
}

/// Opens the dialog and goes through its fields: a text is typed instead of the one there, `>` and `<` choose, a space ticks.
fn asked(s: &mut Screen, answers: &[(usize, &str)]) -> Outcome {
    menu(s, "Paragraph", "Numbers of headings");
    assert!(s.status().contains(" DIALOG=FORM"), "{}", s.status());
    let mut at = 0;
    for &(field, answer) in answers {
        while at < field { press(s, KEY_DOWN); at += 1; }
        if answer.starts_with(['>', '<']) { for c in answer.chars() { press(s, if c == '>' { KEY_RIGHT } else { KEY_LEFT }); } } else if answer == " " { typed(s, answer); } else { for _ in 0..70 { press(s, KEY_BACKSPACE); } typed(s, answer); }
    }
    press(s, KEY_ENTER)
}

#[test]
fn a_dialog_numbers_them() {
    let mut s = open("# One\n\n## Two\n\ntext\n\n### Three\n");
    let all = |s: &Screen| told(&s.editor.document);
    menu(&mut s, "Paragraph", "Numbers of headings");
    let rows = draw(&mut s, 80, 25).0.join("\n");
    for words in ["Below: level 1, now without numbers", "All levels", "As they are", "Its figures", "1, 2, 3", "[ ] This heading has no number"] { assert!(rows.contains(words), "{words}\n{rows}"); }
    press(&mut s, KEY_ENTER);
    assert!(!s.editor.modified() && s.dialog.is_none(), "{}", s.status());
    // A way of all levels at once.
    asked(&mut s, &[(0, ">>")]);
    assert_eq!(all(&s), ["1 One", "1.1 Two", "1.1.1 Three"]);
    assert!(s.status().contains("KIND=Heading 1 NUMBER=1 UNDO=1/0") && s.status().contains("SAID=Headings: 1, 2; 1.1, 1.2; 1.1.1, 1.1.2;"), "{}", s.status());
    // One level: its text, its figures, where it begins and what is behind it.
    s.editor.put_cursor(1, 0);
    menu(&mut s, "Paragraph", "Numbers of headings");
    assert!(draw(&mut s, 80, 25).0.join("\n").contains("Below: level 2, now 1.1, 1.2"));
    press(&mut s, KEY_ESC);
    asked(&mut s, &[(1, "Part %1-%2:"), (2, ">>"), (3, "4"), (4, ">")]);
    assert_eq!(s.editor.document.styles.numbers[1], Some(Rule { text: Short::of("Part %1-%2:").unwrap(), form: Form::Roman, start: 4, gap: Gap::Tab, through: false }));
    assert_eq!(all(&s), ["1 One", "Part 1-IV: Two", "1.IV.1 Three"]);
    assert_eq!(super::text(&s).lines().take(6).collect::<Vec<_>>().join("\n"), "---\nwrite: 2\nwrite-heading-1: number=\"%1\"\nwrite-heading-2: number=\"Part %1-%2:\" figures=roman from=4 gap=tab\nwrite-heading-3: number=\"%1.%2.%3\"\nwrite-heading-4: number=\"%1.%2.%3.%4\"");
    // A heading without one; where there is no heading that is not asked.
    asked(&mut s, &[(6, " ")]);
    assert_eq!(all(&s), ["1 One", "Two", "1.IV.1 Three"]);
    assert!(s.status().contains("KIND=Heading 2, without a number UNDO=3/0"), "{}", s.status());
    asked(&mut s, &[(6, " ")]);
    assert_eq!(all(&s)[1], "Part 1-IV: Two");
    s.editor.put_cursor(2, 0);
    menu(&mut s, "Paragraph", "Numbers of headings");
    let rows = draw(&mut s, 80, 25).0.join("\n");
    assert!(rows.contains("Below: level 1") && !rows.contains("This heading"), "{rows}");
    press(&mut s, KEY_ESC);
    // The kinds in their list say it too.
    menu(&mut s, "Paragraph", "How each kind");
    let rows = draw(&mut s, 100, 40).0.join("\n");
    assert!(rows.contains("• Heading 2") && rows.contains(", numbers 1-IV") || rows.contains(", numbers Part 1-IV"), "{rows}");
    press(&mut s, KEY_ESC);
    // What cannot be is said, and nothing is changed.
    let was = s.editor.document.styles;
    for (field, words, why) in [(1, "%2", "level 1 can have the numbers up to %1 only"), (3, "x", "from 0 to 65535"), (3, "70000", "from 0 to 65535")] {
        asked(&mut s, &[(field, words)]);
        let rows = draw(&mut s, 100, 40).0.join("\n");
        assert!(s.status().contains("DIALOG=FORM") && rows.contains(why), "{words}\n{rows}");
        press(&mut s, KEY_ESC);
        assert_eq!(s.editor.document.styles, was);
    }
    // A level whose text is taken out is not counted; and all of them are as before.
    asked(&mut s, &[(1, "")]);
    assert_eq!(all(&s)[0], "One");
    asked(&mut s, &[(0, ">")]);
    assert_eq!(all(&s), ["One", "Two", "Three"]);
    assert!(s.status().contains("SAID=The headings have no numbers") && !s.status().contains("NUMBER="), "{}", s.status());
    while s.editor.undo(false) {}
    assert!(!s.editor.modified() && s.editor.document.styles == Styles::default());
}
