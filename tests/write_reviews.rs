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
    let page = hypertext::page(&s.editor.document, "a");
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
