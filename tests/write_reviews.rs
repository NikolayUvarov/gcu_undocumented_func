//! Changes that are kept with their hands on `write`'s screen (258-APP-0347), for tests/write_screen_host.rs: how they look, the
//! steps between them, what is accepted and taken back, and what is told of them.
use super::*;
use crate::changes::{accepted, HUES};
use crate::rows::INKS;
use crate::tui::Style;

const NOW: files::When = Some(((2026, 12, 26), 10 * 3600));
const TEXT: &str = "---\nwrite: 2\n---\n\nThe [first ]{.insertion author=\"Ann\" date=\"2026-12-26T09:07:00Z\"}line is[ not]{.deletion author=\"Bob\" date=\"2026-12-24T10:00:00Z\"} long.\n\nIt [goes[ quite]{.deletion author=\"Bob\"}]{.insertion author=\"Ann\"} on.[]{.paragraph-deletion author=\"Bob\"}\n\nAnd ends here.\n";

fn begun() -> Screen { let mut s = open(TEXT); s.now = NOW; s }
fn alt(s: &mut Screen, c: char) -> Outcome { s.key(letter(c, MOD_ALT)) }
fn words(s: &Screen) -> Vec<String> { s.editor.document.paragraphs.iter().map(|p| p.text().to_string()).collect() }
/// What is selected in one paragraph, taken out or not.
fn taken(s: &Screen) -> String { s.editor.selection().filter(|(from, to)| from.paragraph == to.paragraph).map_or(String::new(), |(from, to)| s.editor.document.paragraphs[from.paragraph].text()[from.at..to.at].into()) }
/// How the first letter of some words looks, and the row they are on.
fn look(s: &mut Screen, words: &str) -> (Style, String) {
    let (rows, cells, _) = draw(s, 80, 25);
    let (y, x) = rows.iter().enumerate().skip(1).find_map(|(y, row)| Some((y, row[..row.find(words)?].chars().count()))).unwrap_or_else(|| panic!("no {words}: {rows:#?}"));
    (cells[y * 80 + x].style, rows[y].trim().to_string())
}

#[test]
fn changes_are_seen() {
    let mut s = begun();
    let inks = &INKS[0];
    assert_eq!(look(&mut s, "first"), (Style::new(HUES[0], inks.came), "The first line is not long.".into()));
    assert_eq!(look(&mut s, "line").0, Style::new(inks.text, inks.paper));
    assert_eq!(look(&mut s, " not").0, Style::new(inks.away, inks.gone));
    assert_eq!([look(&mut s, "goes").0, look(&mut s, " quite").0], [Style::new(HUES[0], inks.came), Style::new(inks.away, inks.gone)]);
    // The end that was taken out is a sign of its own, and the cursor stands before it.
    assert_eq!(look(&mut s, "¶"), (Style::new(inks.away, inks.gone), "It goes quite on.¶".into()));
    s.editor.go(Place { paragraph: 1, at: 0 }, false);
    press(&mut s, KEY_END);
    let (rows, _, cursor) = draw(&mut s, 80, 25);
    let (x, y) = cursor.unwrap();
    assert_eq!(rows[y].chars().nth(x), Some('¶'));
    assert_eq!(s.editor.cursor(), Place { paragraph: 1, at: "It goes quite on.".len() });
    // At night they can be told as well.
    menu(&mut s, "View", "Paper / night");
    s.notice = None;
    assert_eq!([look(&mut s, "first").0.bg, look(&mut s, " not").0.bg], [INKS[1].came, INKS[1].gone]);
}

#[test]
fn changes_are_gone_through() {
    let mut s = begun();
    assert!(s.status().contains(" CHANGES=5") && !s.status().contains("CHANGE="), "{}", s.status());
    alt(&mut s, 'g');
    assert!(taken(&s) == "first " && s.status().contains("CHANGES=5 CHANGE=1 IN") && s.status().contains("SAID=Ann put this in, 09:07"), "{}", s.status());
    alt(&mut s, 'g');
    // There is nothing of it to be copied.
    assert!(s.key(letter('c', MOD_CTRL)) == Outcome::Redraw && s.status().contains("WRONG=What is selected was taken out"), "{}", s.status());
    s.key(letter('g', MOD_ALT | MOD_SHIFT));
    alt(&mut s, 'g');
    assert!(taken(&s) == " not" && s.status().contains("CHANGE=2 OUT") && s.status().contains("SAID=Bob took this out, 24 Dec 2026"), "{}", s.status());
    // Accepted, and on to the next one.
    alt(&mut s, 'y');
    assert_eq!(words(&s), ["The first line is long.", "It goes quite on.", "And ends here."]);
    assert!(taken(&s) == "goes" && s.status().contains("CHANGES=4 CHANGE=2 IN") && s.status().contains("SAID=Accepted. Ann put this in"), "{}", s.status());
    alt(&mut s, 'g');
    assert!(s.status().contains("CHANGE=3 IN+OUT SAID=") || s.status().contains("CHANGE=3 IN+OUT"), "{}", s.status());
    assert!(s.status().contains("SAID=Ann put this in; Bob took this out"), "{}", s.status());
    // Taken back it is words that were put in.
    alt(&mut s, 'z');
    assert_eq!(words(&s)[1], "It goes quite on.");
    assert!(s.status().contains("CHANGES=3 "), "{}", s.status());
    // The end of a paragraph is a change too: once it is accepted there is one paragraph.
    alt(&mut s, 'g');
    let mut steps = 0;
    while !s.status().contains(" OUT") { alt(&mut s, 'g'); steps += 1; assert!(steps < 9, "{}", s.status()); }
    alt(&mut s, 'y');
    assert_eq!(words(&s), ["The first line is long.", "It goes quite on.And ends here."]);
    // The last step begins again, and the one before goes round too.
    assert!(s.status().contains("From the beginning on: Ann"), "{}", s.status());
    s.key(letter('g', MOD_ALT | MOD_SHIFT));
    assert!(s.status().contains("From the end on: Ann"), "{}", s.status());
    s.key(letter('u', MOD_CTRL));
    s.key(letter('u', MOD_CTRL));
    s.key(letter('u', MOD_CTRL));
    assert_eq!(words(&s), ["The first line is not long.", "It goes quite on.", "And ends here."]);
    assert!(s.status().contains("CHANGES=5") && !s.status().contains(" CHANGED"), "{}", s.status());
}

#[test]
fn changes_are_settled_together() {
    let mut s = begun();
    // Those among what is selected.
    s.key(key(KEY_END, MOD_SHIFT));
    alt(&mut s, 'z');
    assert!(words(&s)[0] == "The line is not long." && s.status().contains("SAID=2 changes are taken back. Ctrl+U brings them back") && s.status().contains("CHANGES=3"), "{}", s.status());
    menu(&mut s, "Review", "Accept all");
    assert_eq!(words(&s), ["The line is not long.", "It goes on.And ends here."]);
    assert!(s.status().contains("SAID=3 changes are accepted. Ctrl+U brings them back") && !s.status().contains("CHANGES="), "{}", s.status());
    for c in ['g', 'y', 'z'] { s.notice = None; alt(&mut s, c); assert!(s.status().contains(if c == 'g' { "WRONG=There are no changes" } else { "WRONG=There is no change here" }), "{}", s.status()); }
    menu(&mut s, "Review", "Take all changes");
    assert!(s.status().contains("WRONG=There are no changes"), "{}", s.status());
    s.key(letter('u', MOD_CTRL));
    s.key(letter('u', MOD_CTRL));
    menu(&mut s, "Review", "Take all changes");
    assert_eq!(words(&s), ["The line is not long.", "It  on.", "And ends here."]);
    // What is said at the cursor, where nothing else is.
    let mut s = begun();
    s.editor.go(Place { paragraph: 0, at: 6 }, false);
    let rows = draw(&mut s, 80, 25).0;
    assert!(rows[23].contains("Ann put this in, 09:07"), "{rows:#?}");
}

#[test]
fn other_things_are_told_as_if_all_was_accepted() {
    let mut s = begun();
    menu(&mut s, "Edit", "Count words");
    has(&mut s, "The document: 11 words, 48 characters, 2 paragraphs");
    let mut s = open("---\nwrite: 2\n---\n\n# The [old]{.deletion author=\"Bob\"}[new]{.insertion author=\"Ann\"} head\n\nText\n");
    press(&mut s, f(5));
    has(&mut s, "The new head");
    let page = hypertext::page(&s.editor.document, "a", &|from| from.into(), &|_| None, hypertext::BARE).text;
    assert!(page.contains("<title>The new head</title>") && page.contains(">The new head</h1>") && !page.contains("old"), "{page}");
    // A copy has none of them.
    s.key(key(KEY_ESC, 0));
    s.key(letter('a', MOD_CTRL)); s.key(letter('a', MOD_CTRL));
    assert!(matches!(s.key(letter('c', MOD_CTRL)), Outcome::Copy(text) if text.starts_with("The new head")) || clip::plain(&s.editor.taken().unwrap()).starts_with("The new head"));
    assert_eq!(accepted(s.editor.document.clone()).paragraphs[0].text(), "The new head");
}

/// Files without a place for changes get the text as if all was accepted; Markdown keeps them with their hands.
#[test]
fn copies_in_other_files_have_what_was_accepted() {
    let of = |s: &mut Screen, name: &str| {
        named(s, name);
        if s.status().contains("DIALOG=") { press(s, KEY_ENTER); }
        let mut out = Vec::new();
        let result = s.write(&mut |part| { out.extend_from_slice(part); Ok(()) });
        s.saved(result);
        out
    };
    let mut with = begun();
    let mut without = begun();
    menu(&mut without, "Review", "Accept all");
    let (one, other) = (of(&mut with, "b.pdf"), of(&mut without, "b.pdf"));
    assert!(one.starts_with(b"%PDF-"), "{:?}", String::from_utf8_lossy(&one[..40.min(one.len())]));
    assert!(one == other, "{} and {}", one.len(), other.len());
    assert!(with.status().contains(" bytes, as if all changes were accepted") && !without.status().contains("as if"), "{}", with.status());
    let mut with = begun();
    let text = String::from_utf8(of(&mut with, "b.md")).unwrap();
    assert_eq!(text, TEXT);
}

#[test]
fn words_beside_what_was_taken_out_are_spelled() {
    let of = |text: &str| { let mut s = open(&format!("---\nwrite: 2\n---\n\n{text}\n")); wrong(&mut s, 80, 25) };
    assert_eq!(of("A [wrrong]{.deletion author=\"Bob\"} word and anothher one, qwertz."), ["anothher", "qwertz"]);
    // Words that stand at another without a space between them, and one that is halved.
    assert_eq!(of("Some [blaack]{.deletion author=\"Bob\"}[white]{.insertion author=\"Ann\"} [whitte]{.insertion author=\"Ann\"}[black]{.deletion author=\"Bob\"} paper"), ["whitte"]);
    assert_eq!(of("A wo[r]{.deletion author=\"Bob\"}rd in two halves and qwertz"), ["qwertz"]);
}

// --- What is recorded (258-APP-0348) ---

/// A name typed into the form that is open.
fn called(s: &mut Screen, name: &str) { typed(s, name); press(s, KEY_ENTER); }
/// Who put in and took out the words of a paragraph.
fn hands(s: &Screen, nth: usize) -> Vec<String> {
    let of = &s.editor.document;
    of.paragraphs[nth].rich.spans().map(|(range, look)| {
        let (text, change) = (&of.paragraphs[nth].text()[range], of.change(look.change).cloned().unwrap_or_default());
        format!("{text}{}{}", change.came.map_or(String::new(), |hand| format!(" +{} {}", hand.who, hand.when)), change.gone.map_or(String::new(), |hand| format!(" -{} {}", hand.who, hand.when)))
    }).collect()
}

#[test]
fn changes_are_recorded_from_the_screen() {
    let mut s = open("One two.\n");
    s.now = NOW;
    s.settings.name.clear();
    typed(&mut s, "a");
    assert!(!s.status().contains("RECORDING") && !draw(&mut s, 80, 25).0[0].contains("recorded"));
    // The first time it is asked who makes them.
    alt(&mut s, 'e');
    assert!(s.status().contains(" RECORDING ") && s.status().contains("DIALOG=FORM SAID=What you do from now on is recorded as changes"), "{}", s.status());
    called(&mut s, " Eve ");
    assert!(s.settings.name == "Eve" && s.status().ends_with("SAID=Your changes and comments are Eve's from now on"), "{}", s.status());
    assert!(draw(&mut s, 80, 25).0[0].contains(" * · changes recorded"), "{}", draw(&mut s, 80, 25).0[0]);
    typed(&mut s, "b");
    press(&mut s, KEY_DELETE);
    assert_eq!(hands(&s, 0), ["a", "b +Eve 2026-12-26T10:00:00", "O -Eve 2026-12-26T10:00:00", "ne two."]);
    assert!(s.status().contains(" CHANGES=2 ") && !s.status().contains("SAID"), "{}", s.status());
    // How words look is not recorded, and that is said; with nothing done nothing is.
    s.key(key(KEY_END, MOD_SHIFT));
    s.key(letter('b', MOD_CTRL));
    assert!(s.status().ends_with("SAID=Not recorded as a change"), "{}", s.status());
    press(&mut s, KEY_LEFT);
    assert!(!s.status().contains("SAID"), "{}", s.status());
    // Words of the clipboard are recorded as well.
    s.pasted(Some("xyz"));
    assert!(hands(&s, 0).iter().any(|one| one == "xyz +Eve 2026-12-26T10:00:00") && !s.status().contains("Not recorded"), "{:?} {}", hands(&s, 0), s.status());
    // It is a step as any other, and once more nobody is asked.
    menu(&mut s, "Review", "Changes: recorded / not");
    assert!(!s.status().contains("RECORDING") && s.status().ends_with("SAID=Changes are no longer recorded. Those that were stay"), "{}", s.status());
    typed(&mut s, "!");
    assert!(hands(&s, 0).iter().any(|one| one.contains('!') && !one.contains('+')) || hands(&s, 0).iter().any(|one| one == "!"), "{:?}", hands(&s, 0));
    s.key(letter('u', MOD_CTRL));
    s.key(letter('u', MOD_CTRL));
    assert!(s.status().contains("RECORDING"), "{}", s.status());
    alt(&mut s, 'e');
    alt(&mut s, 'e');
    assert!(s.dialog.is_none() && s.status().contains("RECORDING"));
    // Another name.
    menu(&mut s, "Review", "Your name");
    for _ in 0..3 { press(&mut s, KEY_BACKSPACE); }
    called(&mut s, "Tom");
    press(&mut s, KEY_END);
    typed(&mut s, "?");
    assert!(hands(&s, 0).iter().any(|one| one == "? +Tom 2026-12-26T10:00:00"), "{:?}", hands(&s, 0));
}

#[test]
fn a_file_says_that_changes_are_recorded() {
    let mut s = open("One.\n");
    s.now = NOW;
    let recording = |text: &str| blocks::read(text).unwrap();
    let ours = "---\nwrite: 2 recording\n---\n\nOne[ two]{.insertion author=\"Ann\"}.\n";
    let file = || File { path: "/data/a.md".into(), ..File::default() };
    // Who makes them is asked only if it is not known, and nothing can be done to a file that is only read.
    for (name, read_only, asked) in [("Eve", false, false), ("", true, false), ("", false, true)] {
        s.settings.name = name.into();
        let document = recording(ours);
        let said = files::told(&document, None);
        assert_eq!(said, "A change was recorded in it: Alt+G shows it. What you do is recorded as changes");
        s.opened(document, File { read_only, ..file() }, said);
        assert!(s.dialog.is_none());
        assert_eq!((s.asks_name(), s.dialog.is_some(), s.asks_name()), (asked, asked, false), "{name} {read_only}");
        assert!(s.status().contains("CHANGES=1 RECORDING"), "{}", s.status());
    }
    // Without a name it goes on too.
    press(&mut s, KEY_ENTER);
    assert!(s.status().ends_with("SAID=Your changes and comments have no name"), "{}", s.status());
    typed(&mut s, "ab");
    press(&mut s, KEY_BACKSPACE);
    assert_eq!(hands(&s, 0), ["a + 2026-12-26T10:00:00", "One", " two +Ann ", "."]);
}

#[test]
fn comments_stay_on_words_that_are_taken_out() {
    let mut s = open("---\nwrite: 2 recording\n---\n\nOne [two]{.comment-start id=\"1\" author=\"Ann\"}more[]{.comment-end id=\"1\"} end.\n");
    s.now = NOW;
    s.settings.name = "Eve".into();
    let over = |s: &mut Screen| { s.editor.go(Place { paragraph: 0, at: 4 }, false); for _ in 0..4 { s.key(key(KEY_RIGHT, MOD_SHIFT)); } };
    over(&mut s);
    press(&mut s, KEY_DELETE);
    assert!(s.status().contains(" COMMENTS=1 ") && hands(&s, 0) == ["One ", "more -Eve 2026-12-26T10:00:00", " end."] && !s.status().contains("SAID"), "{} {:?}", s.status(), hands(&s, 0));
    // But not on those that Eve had put in.
    s.editor.go(Place::default(), false);
    typed(&mut s, "abcd");
    s.editor.select(Place::default(), Place { paragraph: 0, at: 4 });
    alt(&mut s, 'k');
    called(&mut s, "why");
    assert!(s.status().contains(" COMMENTS=2 "), "{}", s.status());
    s.editor.select(Place::default(), Place { paragraph: 0, at: 4 });
    press(&mut s, KEY_DELETE);
    assert!(s.status().contains(" COMMENTS=1 ") && s.status().ends_with("SAID=Its comment is taken out too. Ctrl+U brings it back"), "{}", s.status());
    s.key(letter('u', MOD_CTRL));
    assert!(s.status().contains(" COMMENTS=2 ") && !s.status().contains("SAID"), "{}", s.status());
    s.key(letter('y', MOD_CTRL));
    assert!(s.status().contains(" COMMENTS=1 ") && !s.status().contains("SAID"), "{}", s.status());
}

/// Whose changes are recorded is asked once the settings were read, and after what else is asked.
#[test]
fn a_name_said_once_is_known() {
    let mut own = Disk::default();
    let ours = "---\nwrite: 2 recording\n---\n\nOne.\n";
    let mut s = run(ours, "/data/a.md", 1);
    assert!(s.dialog.is_none() && keep(&mut s, 0, &mut own).shown && s.status().contains("DIALOG=FORM"), "{}", s.status());
    typed(&mut s, "Eve");
    press(&mut s, KEY_ENTER);
    s.now = NOW;
    typed(&mut s, "x");
    for now in [60_000, 62_000] { keep(&mut s, now, &mut own); }
    assert_eq!(own.records().len(), 1);
    // Another run knows it, and has only the record to ask about.
    let mut s = run(ours, "/data/a.md", 2);
    assert!(keep(&mut s, 0, &mut own).shown && s.status().contains("DIALOG=KEPT"), "{}", s.status());
    press(&mut s, KEY_ENTER);
    keep(&mut s, 1000, &mut own);
    assert!(s.dialog.is_none() && s.editor.document.recording && s.settings.name == "Eve", "{}", s.status());
    assert_eq!(hands(&s, 0), ["x +Eve 2026-12-26T10:00:00", "One."]);
    // Without the settings both are asked, one after the other.
    own.files.retain(|name, _| name.ends_with(".kept"));
    let mut s = run(ours, "/data/a.md", 3);
    keep(&mut s, 0, &mut own);
    if s.status().contains("DIALOG=KEPT") { press(&mut s, KEY_ENTER); assert!(keep(&mut s, 1000, &mut own).shown); }
    assert!(s.status().contains("DIALOG=FORM"), "{}", s.status());
}
