//! Comments on `write`'s screen (258-APP-0346), for tests/write_screen_host.rs: their cards, the dialogs, keys and the mouse.
use super::*;
use crate::cards::{card, date, stacked, stamp, whole, Said};
use crate::form::{wrapped, Form, Told};
use crate::rows::INKS;

const NOW: files::When = Some(((2026, 12, 26), 10 * 3600 + 5 * 60));
const WORDS: &str = "The first paragraph has some words.\n\nThe second one goes on after it, and says more than the first.\n\n- a list\n- of two\n\nThe end.\n";

fn begun() -> Screen { let mut s = open(WORDS); s.now = NOW; s }
/// Goes to some words, from their first letter on.
fn to(s: &mut Screen, words: &str) {
    let (paragraph, at) = s.editor.document.paragraphs.iter().enumerate().find_map(|(nth, p)| Some((nth, p.text().find(words)?))).unwrap_or_else(|| panic!("no {words}"));
    s.editor.go(Place { paragraph, at }, false);
    s.notice = None;
}
fn over(s: &mut Screen, words: &str) { to(s, words); for _ in words.chars() { s.key(key(KEY_RIGHT, MOD_SHIFT)); } }
fn alt(s: &mut Screen, c: char) -> Outcome { s.key(letter(c, MOD_ALT)) }
/// Says something on the words, under a name.
fn says(s: &mut Screen, on: &str, words: &str, name: &str) {
    over(s, on);
    alt(s, 'k');
    assert!(s.status().contains("DIALOG=FORM"), "{}", s.status());
    for (nth, line) in words.split('\n').enumerate() { if nth > 0 { s.key(key(KEY_ENTER, MOD_SHIFT)); } typed(s, line); }
    named_as(s, name);
}
fn named_as(s: &mut Screen, name: &str) { press(s, KEY_TAB); for _ in 0..20 { press(s, KEY_BACKSPACE); } typed(s, name); press(s, KEY_ENTER); }
fn lines(s: &mut Screen, cols: usize, rows: usize) -> String { draw(s, cols, rows).0.join("\n") }
fn all(s: &mut Screen) -> Vec<(String, Vec<(String, String)>, bool)> {
    let ids: Vec<Id> = s.talks().iter().map(|one| one.0).collect();
    ids.iter().map(|id| { let of = on(s, *id); let comment = &s.editor.document.comments[id]; (of, comment.said.iter().map(|one| (one.who.clone(), one.words.clone())).collect(), comment.done) }).collect()
}
fn on(s: &mut Screen, id: Id) -> String {
    let extent = s.talks().iter().find(|one| one.0 == id).unwrap().1;
    s.editor.document.paragraphs[extent.from.paragraph].text()[extent.from.at..].chars().take(if extent.from.paragraph == extent.to.paragraph { extent.to.at - extent.from.at } else { 5 }).collect()
}

#[test]
fn dates_and_rows_of_cards() {
    assert_eq!(stamp(NOW), "2026-12-26T10:05:00");
    assert_eq!((stamp(None), date("", NOW, true), date("no date at all", NOW, true)), (String::new(), String::new(), String::new()));
    assert_eq!([date("2026-12-26T09:07:00", NOW, false), date("2026-12-25T09:07:00Z", NOW, false), date("2026-12-26T09:07:00", NOW, true), date("2026-02-01T00:00:00", None, false)], ["09:07", "25 Dec 2026", "26 Dec 2026, 09:07", "1 Feb 2026"]);
    assert_eq!(date("2026-99-01T00:00:00", NOW, false), "1 ? 2026");
    let of = |text: &str, width| wrapped(text, width).iter().map(|&(from, to)| text[from..to].to_string()).collect::<Vec<_>>();
    assert_eq!(of("", 5), [""]);
    assert_eq!(of("one two three", 5), ["one ", "two ", "three"]);
    assert_eq!(of("one two\n\nx\n", 20), ["one two", "", "x", ""]);
    assert_eq!(of("abcdefghij kl", 4), ["abcd", "efgh", "ij ", "kl"]);
    assert_eq!(of("four five", 4), ["four ", "five"]);
    assert_eq!(of("жёлтый лес", 6), ["жёлтый ", "лес"]);
    // Nothing is lost, and no row is wider but by its spaces.
    let mut dice = Dice(7);
    for _ in 0..2000 {
        let text: String = (0..dice.roll(40)).map(|_| *dice.one(&['a', 'b', ' ', 'я', '\n', '-'])).collect();
        let width = 1 + dice.roll(9);
        let rows = wrapped(&text, width);
        let (mut at, mut joined) = (0, String::new());
        for (nth, &(from, to)) in rows.iter().enumerate() { if nth > 0 && from > at { joined.push('\n'); } joined += &text[from..to]; at = to; assert!(text[from..to].trim_end_matches(' ').chars().count() <= width, "{text:?} {width} {rows:?}"); }
        assert_eq!(joined, text);
    }
    // Cards: all of the open one, a beginning of the others, a line of those that are settled.
    let mut comment = Comment { said: vec![Remark::new("Ann", "2026-12-26T09:00:00", "Is it so? I do not think that it is."), Remark::new("", "", "Yes.")], done: false };
    let rows = |comment: &Comment, most, open| card(comment, 16, most, open, NOW).into_iter().map(|row| row.2).collect::<Vec<_>>();
    assert_eq!(rows(&comment, 20, true), ["Ann, 09:00", "Is it so? I do", "not think that", "it is.", "Without a name", "Yes."]);
    assert_eq!(rows(&comment, 6, false), ["Ann, 09:00", "Is it so? I do", "not think that", "it is.", ": Yes."]);
    assert_eq!(rows(&comment, 3, false), ["Ann, 09:00", "Is it so? I do", "…"]);
    assert_eq!(rows(&comment, 3, true).last().unwrap(), "… Alt+K: all of it");
    comment.done = true;
    assert_eq!(rows(&comment, 6, false), ["✓ Ann: Is it so…"]);
    assert_eq!(rows(&comment, 20, true)[0], "✓ settled");
    assert_eq!(whole(&comment, 60, NOW).iter().map(|row| (row.0, row.1)).collect::<Vec<_>>(), [(0, Said::Head), (0, Said::Words), (1, Said::More), (1, Said::Head), (1, Said::Words)]);
}

#[test]
fn cards_do_not_cover_one_another() {
    assert_eq!(stacked(&[(0, 3), (1, 3), (20, 2)], None, 1, 30), [0, 4, 20]);
    assert_eq!(stacked(&[(0, 3), (1, 3), (20, 2)], Some(1), 1, 30), [-3, 1, 20]);
    assert_eq!(stacked(&[(5, 3), (6, 3), (7, 2)], Some(1), 1, 30), [2, 6, 10]);
    // The open one is seen whole.
    assert_eq!(stacked(&[(28, 1), (29, 5)], Some(1), 1, 30), [23, 25]);
    assert_eq!(stacked(&[], None, 1, 30), Vec::<i32>::new());
    let mut dice = Dice(5);
    for _ in 0..5000 {
        let mut wants: Vec<(i32, i32)> = (0..1 + dice.roll(8)).map(|_| (dice.roll(30) as i32, 1 + dice.roll(8) as i32)).collect();
        wants.sort();
        let open = (dice.roll(3) > 0).then(|| dice.roll(wants.len()));
        let places = stacked(&wants, open, 1, 30);
        for nth in 1..wants.len() { assert!(places[nth - 1] + wants[nth - 1].1 < places[nth], "{wants:?} {open:?} {places:?}"); }
        if let Some(open) = open { assert!(places[open] >= 0 && places[open] + wants[open].1 <= 30 && (places[open] == wants[open].0 || wants[open].0 + wants[open].1 > 30), "{wants:?} {open:?} {places:?}"); }
    }
}

#[test]
fn a_text_of_several_lines_is_typed_in_a_form() {
    let mut form = Form::new("Words").lines("Say:", "", 3).text("Name:", "Ann");
    let mut cells = vec![Shown::BLANK; 60 * 20];
    let mut at = |form: &mut Form| { let mut grid = Grid::new(&mut cells, 60, 20); let at = form.draw(&mut grid, &CLASSIC); (at, cells.chunks(60).map(|row| row.iter().map(|cell| cell.ch).collect::<String>()).collect::<Vec<_>>()) };
    at(&mut form);
    for c in "one two three four five six seven eight nine ten eleven twelve thirteen".chars() { assert!(matches!(form.key(letter(c, 0)), Told::Nothing)); }
    form.key(key(KEY_ENTER, MOD_SHIFT));
    for c in "next".chars() { form.key(letter(c, 0)); }
    assert_eq!(form.typed(0), "one two three four five six seven eight nine ten eleven twelve thirteen\nnext");
    let (cursor, shown) = at(&mut form);
    let (x, y) = cursor.0.unwrap();
    assert!(shown[y].contains("next") && shown[y - 1].contains("thirteen") && shown[y].chars().nth(x - 1) == Some('t'), "{}", shown.join("\n"));
    // Up and down go along its rows, and from the last one to the next field.
    form.key(key(KEY_UP, 0));
    form.key(letter('X', 0));
    assert!(form.typed(0).contains("tX") || form.typed(0).contains('X'), "{}", form.typed(0));
    form.key(key(KEY_BACKSPACE, 0));
    form.key(key(KEY_DOWN, 0));
    form.key(key(KEY_END, 0));
    form.key(key(KEY_DOWN, 0));
    form.key(letter('!', 0));
    assert_eq!((form.typed(0).lines().last().unwrap(), form.typed(1)), ("next", "Ann!"));
    form.key(key(KEY_UP, 0));
    form.key(key(KEY_HOME, MOD_CTRL));
    form.key(key(KEY_DELETE, 0));
    form.key(key(KEY_RIGHT, MOD_CTRL));
    form.key(letter('_', 0));
    assert!(form.typed(0).starts_with("ne _two"), "{}", form.typed(0));
    form.key(key(KEY_END, MOD_CTRL));
    form.key(key(KEY_LEFT, MOD_CTRL));
    form.key(letter('_', 0));
    assert!(form.typed(0).ends_with("\n_next"));
    assert!(matches!(form.key(key(KEY_ENTER, 0)), Told::Go));
    // A press puts the cursor where it is.
    let (_, shown) = at(&mut form);
    let y = shown.iter().position(|row| row.contains("_next")).unwrap();
    let x = shown[y].chars().position(|c| c == '_').unwrap();
    form.press(x + 2, y);
    form.key(letter('|', 0));
    assert!(form.typed(0).ends_with("\n_n|ext"), "{}", form.typed(0));
}

#[test]
fn a_comment_stands_beside_its_words() {
    let mut s = begun();
    assert!(!s.status().contains("COMMENT"));
    says(&mut s, "some words", "Which ones? There are many.", "Ann");
    assert!(s.status().contains(" COMMENTS=1 COMMENT=1 REMARKS=1"), "{}", s.status());
    assert_eq!(all(&mut s), [("some words".into(), vec![("Ann".into(), "Which ones? There are many.".into())], false)]);
    assert_eq!(s.settings.name, "Ann");
    // On a wide screen its card is beside them, a line from the one to the other; their ground is another one.
    let (rows, cells, _) = draw(&mut s, 120, 30);
    let y = rows.iter().position(|row| row.contains("some words")).unwrap();
    assert!(rows[y].contains("─  Ann, 10:05") && rows[y + 1].contains("Which ones? There are") && rows[y + 2].contains("many."), "{}", rows.join("\n"));
    let x = rows[y].chars().collect::<Vec<_>>().windows(4).position(|four| four.iter().collect::<String>() == "some").unwrap();
    assert_eq!([cells[y * 120 + x - 2].style.bg, cells[y * 120 + x].style.bg, cells[y * 120 + x + 9].style.bg, cells[y * 120 + x + 10].style.bg], [INKS[0].paper, INKS[0].saying, INKS[0].saying, INKS[0].paper]);
    // Away from it the ground is a paler one.
    to(&mut s, "The end");
    let (rows, cells, _) = draw(&mut s, 120, 30);
    assert_eq!(cells[y * 120 + x].style.bg, INKS[0].said);
    assert!(rows[y].contains("Ann, 10:05") && !rows[y].contains('─'), "{}", rows.join("\n"));
    assert!(s.status().contains(" COMMENTS=1") && !s.status().contains("COMMENT="), "{}", s.status());
    // On a narrow one it is said in the line above the keys while the cursor is there.
    to(&mut s, "words");
    let rows = draw(&mut s, 80, 25).0;
    assert!(rows[23].contains("Ann: Which ones?") && !rows[y].contains("Ann"), "{}", rows.join("\n"));
    to(&mut s, "The end");
    assert!(!lines(&mut s, 80, 25).contains("Which ones"));
    // Without a selection it is on the word; on no word it is on the place.
    to(&mut s, "second");
    alt(&mut s, 'k');
    assert!(lines(&mut s, 80, 25).contains("On: second"));
    typed(&mut s, "Third?\n");
    s.editor.document.paragraphs.iter().position(|p| p.text() == "The end.").map(|paragraph| s.editor.go(Place { paragraph, at: 8 }, false));
    alt(&mut s, 'k');
    assert!(lines(&mut s, 80, 25).contains("On this place"), "{}", lines(&mut s, 80, 25));
    typed(&mut s, "\n");
    assert!(lines(&mut s, 80, 25).contains("what is to be said?"));
    typed(&mut s, "Is it?\n");
    assert_eq!(all(&mut s).iter().map(|one| one.1[0].1.as_str()).collect::<Vec<_>>(), ["Which ones? There are many.", "Third?", "Is it?"]);
    assert!(lines(&mut s, 120, 30).contains("The end.◄"), "{}", lines(&mut s, 120, 30));
    // Shown no longer, they are there.
    menu(&mut s, "Review", "Beside the text");
    let (rows, cells, _) = draw(&mut s, 120, 30);
    assert!(!rows.join("\n").contains("Which ones") && cells.iter().all(|cell| cell.style.bg != INKS[0].said && cell.style.bg != INKS[0].saying) && s.status().contains("COMMENTS=3"));
    menu(&mut s, "Review", "Beside the text");
    assert!(lines(&mut s, 120, 30).contains("Which ones"));
    // Two of one row stand as their words do, whichever was there first.
    says(&mut s, "first", "Before it.", "Ann");
    let shown = lines(&mut s, 120, 30);
    assert!(shown.find("Before it.") < shown.find("Which ones"), "{shown}");
    s.key(letter('u', MOD_CTRL));
    // Each is one step back.
    for left in [2, 1, 0] { s.key(letter('u', MOD_CTRL)); assert_eq!(all(&mut s).len(), left); }
    assert!(!s.editor.modified());
}

#[test]
fn what_is_said_is_answered_changed_and_settled() {
    let mut s = begun();
    says(&mut s, "some words", "Which ones?", "Ann");
    alt(&mut s, 'a');
    assert!(lines(&mut s, 80, 25).contains("Ann: Which ones?"));
    typed(&mut s, "These.");
    named_as(&mut s, "Bob");
    alt(&mut s, 'a');
    typed(&mut s, "Good.");
    s.key(key(KEY_ENTER, MOD_SHIFT));
    typed(&mut s, "Thank you.");
    named_as(&mut s, "Ann");
    // All of it in a dialog.
    alt(&mut s, 'k');
    assert!(s.status().contains("REMARKS=3") && s.status().contains("DIALOG=COMMENT"), "{}", s.status());
    let shown = lines(&mut s, 80, 30);
    for words in ["Comment 1 of 1", "On: some words", "Ann, 26 Dec 2026, 10:05", "Which ones?", "Bob, 26 Dec 2026, 10:05", "These.", "Good.", "Thank you.", "[ Answer ]", "[ Settled ]", "[ Take out ]"] { assert!(shown.contains(words), "{words}\n{shown}"); }
    // The second remark is said in other words.
    press(&mut s, KEY_DOWN);
    assert!(s.status().contains("REMARK=2"), "{}", s.status());
    for _ in 0..2 { press(&mut s, KEY_RIGHT); }
    press(&mut s, KEY_ENTER);
    assert!(s.status().contains("DIALOG=FORM"), "{}", s.status());
    typed(&mut s, " All.\n");
    assert_eq!(all(&mut s)[0].1.iter().map(|one| one.1.as_str()).collect::<Vec<_>>(), ["Which ones?", "These. All.", "Good.\nThank you."]);
    // An answer is taken out alone.
    menu(&mut s, "Review", "Change its words");
    assert!(s.status().contains("REMARK=3"), "{}", s.status());
    draw(&mut s, 80, 30);
    press(&mut s, KEY_RIGHT);
    press(&mut s, KEY_ENTER);
    assert!(s.status().contains("DIALOG=COMMENT") && s.status().contains("REMARKS=2 REMARK=2"), "{}", s.status());
    // Settled: a line is left of its card, and its words are as the others.
    draw(&mut s, 80, 30);
    press(&mut s, KEY_RIGHT);
    press(&mut s, KEY_ENTER);
    assert!(s.status().contains("SETTLED"), "{}", s.status());
    assert!(lines(&mut s, 80, 30).contains("[ Open again ]"));
    press(&mut s, KEY_ESC);
    to(&mut s, "The end");
    let (rows, cells, _) = draw(&mut s, 120, 30);
    assert!(rows.join("\n").contains("✓ Ann: Which ones?") && !rows.join("\n").contains("These.") && cells.iter().all(|cell| cell.style.bg != INKS[0].said), "{}", rows.join("\n"));
    to(&mut s, "words");
    alt(&mut s, 'd');
    assert!(!all(&mut s)[0].2);
    // The comment is taken out with all of it.
    menu(&mut s, "Review", "Take it out");
    assert!(all(&mut s).is_empty());
    for c in ['a', 'd'] { alt(&mut s, c); assert!(s.status().contains("WRONG=There is no comment here"), "{}", s.status()); }
    s.key(letter('u', MOD_CTRL));
    assert_eq!(all(&mut s)[0].1.len(), 2);
}

#[test]
fn comments_are_gone_through() {
    let mut s = begun();
    for (on, words) in [("first paragraph", "one"), ("second", "two"), ("list", "three")] { says(&mut s, on, words, "Ann"); }
    s.editor.go(Place { paragraph: 0, at: 0 }, false);
    let here = |s: &mut Screen| s.status().split(" COMMENT=").nth(1).map(|rest| rest.split(' ').next().unwrap().to_string());
    for wanted in ["1", "2", "3", "1"] { alt(&mut s, 'j'); assert_eq!(here(&mut s).as_deref(), Some(wanted), "{}", s.status()); }
    assert!(s.status().contains("SAID=From the beginning on"));
    s.key(letter('j', MOD_ALT | MOD_SHIFT));
    assert_eq!(here(&mut s).as_deref(), Some("3"));
    // The list, from which one is gone to.
    s.key(key(f(5), MOD_SHIFT));
    assert!(s.status().contains("DIALOG=COMMENTS"));
    let shown = lines(&mut s, 80, 25);
    assert!(shown.contains("Ann, 10:05: one") && shown.contains("Ann, 10:05: three"), "{shown}");
    press(&mut s, KEY_UP);
    press(&mut s, KEY_ENTER);
    assert_eq!(here(&mut s).as_deref(), Some("2"));
    // From one to the next with the dialog open.
    alt(&mut s, 'k');
    draw(&mut s, 80, 25);
    for _ in 0..4 { press(&mut s, KEY_RIGHT); }
    press(&mut s, KEY_ENTER);
    assert!(here(&mut s).as_deref() == Some("3") && s.status().contains("DIALOG=COMMENT"), "{}", s.status());
    press(&mut s, KEY_ESC);
    // All of them out, and back.
    menu(&mut s, "Review", "Take all out");
    assert!(all(&mut s).is_empty() && s.status().contains("3 comments are taken out"), "{}", s.status());
    s.key(letter('u', MOD_CTRL));
    assert_eq!(all(&mut s).len(), 3);
    // Two that begin at one place: both are come to.
    let mut s = begun();
    says(&mut s, "some words", "long", "Ann");
    says(&mut s, "some", "short", "Ann");
    s.editor.go(Place { paragraph: 0, at: 0 }, false);
    for wanted in ["1", "2", "1", "2"] { alt(&mut s, 'j'); assert_eq!(here(&mut s).as_deref(), Some(wanted), "{}", s.status()); }
}

#[test]
fn a_press_on_a_card_goes_to_its_words() {
    let mut s = begun();
    says(&mut s, "some words", "one of them", "Ann");
    says(&mut s, "list", "another", "Bob");
    s.editor.go(Place { paragraph: 0, at: 0 }, false);
    // The dialogs lie over the text, before the cards.
    let at = |s: &mut Screen, words: &str| { let rows = draw(s, if s.waits() { 80 } else { 130 }, 30).0; let y = rows.iter().position(|row| row.contains(words)).unwrap(); (rows[y][..rows[y].find(words).unwrap()].chars().count(), y) };
    let click = |s: &mut Screen, (x, y): (usize, usize)| { s.pointer(x, y, 1, 0); s.pointer(x, y, 0, 0) };
    let place = at(&mut s, "another");
    click(&mut s, place);
    assert!(s.status().contains("COMMENT=2 ") && !s.status().contains("DIALOG"), "{}", s.status());
    let place = at(&mut s, "another");
    click(&mut s, place);
    assert!(s.status().contains("DIALOG=COMMENT"), "{}", s.status());
    // A press on another remark's words chooses it, one on a button is that button.
    let place = at(&mut s, "[ Answer ]");
    click(&mut s, place);
    assert!(s.status().contains("DIALOG=FORM"));
    typed(&mut s, "no other");
    let place = at(&mut s, "[ OK ]");
    click(&mut s, place);
    alt(&mut s, 'k');
    let place = at(&mut s, " no other");
    click(&mut s, place);
    assert!(s.status().contains("REMARKS=2 REMARK=2"), "{}", s.status());
    let place = at(&mut s, "[ Close ]");
    click(&mut s, place);
    assert!(!s.waits());
    // Beside the cards nothing is pressed.
    let was = s.editor.cursor();
    click(&mut s, (126, 25));
    assert!(!s.waits() && s.editor.cursor() == was || !s.status().contains("DIALOG"));
}

#[test]
fn a_long_thread_is_seen_whole() {
    let mut s = begun();
    let long: String = (0..60).map(|nth| format!("word{nth} ")).collect::<String>().repeat(4);
    says(&mut s, "some words", &long, "Ann");
    for nth in 0..12 { alt(&mut s, 'a'); typed(&mut s, &format!("answer {nth}\n")); }
    alt(&mut s, 'k');
    let mut seen = std::collections::BTreeSet::new();
    for _ in 0..200 { for row in draw(&mut s, 80, 25).0 { for word in row.split_whitespace() { seen.insert(word.to_string()); } if row.contains("answer 11") { seen.insert("last".into()); } } press(&mut s, KEY_DOWN); }
    for nth in 0..60 { assert!(seen.contains(&format!("word{nth}")), "word{nth}"); }
    assert!(seen.contains("last") && s.status().contains("REMARK=13"), "{}", s.status());
    for _ in 0..200 { press(&mut s, KEY_UP); draw(&mut s, 80, 25); }
    assert!(s.status().contains("REMARK=1 ") && lines(&mut s, 80, 25).contains("word0 "), "{}", s.status());
    let begins = lines(&mut s, 80, 25);
    press(&mut s, KEY_PAGE_DOWN);
    assert!(lines(&mut s, 80, 25) != begins);
    press(&mut s, KEY_PAGE_UP);
    assert_eq!(lines(&mut s, 80, 25), begins);
    // Its card has no more rows than there are, and none of a small screen is missed.
    press(&mut s, KEY_ESC);
    for (cols, rows) in [(120, 30), (92, 4), (140, 3), (93, 7), (20, 5), (1, 1)] { draw(&mut s, cols, rows); alt(&mut s, 'k'); draw(&mut s, cols, rows); press(&mut s, KEY_ESC); }
    assert!(lines(&mut s, 120, 30).contains("… Alt+K: all of it"));
}

#[test]
fn comments_beside_the_pages() {
    let mut s = begun();
    (s.canvas, s.window) = (true, true);
    says(&mut s, "some words", "Which ones?", "Ann");
    says(&mut s, "list", "Of what?", "Bob");
    to(&mut s, "The end");
    let width = |s: &mut Screen| { draw(s, 140, 45); s.area_dots() };
    let area = width(&mut s);
    let count = |dots: &[u32], colour: u32| dots.iter().filter(|&&dot| dot & 0xFF_FFFF == colour).count();
    let (dots, _, drawn) = sheets(&mut s, 140, 45);
    let day = desk::drawing::DAY;
    assert!(drawn && count(&dots, day.said) > 200 && count(&dots, day.saying) == 0, "{} {}", count(&dots, day.said), count(&dots, day.saying));
    let rows = draw(&mut s, 140, 45).0;
    assert!(rows.iter().any(|row| row.contains("Ann, 10:05")) && rows.iter().any(|row| row.contains("Of what?")), "{}", rows.join("\n"));
    // The one the cursor is at has another ground, and a line to its card.
    to(&mut s, "words");
    let (dots, w, drawn) = sheets(&mut s, 140, 45);
    assert!(drawn && count(&dots, day.saying) > 100);
    let line = (0..dots.len() / w).position(|y| dots[y * w + w - 1] & 0xFF_FFFF == INKS[0].hues[0]).expect("a line to its card");
    let rows = draw(&mut s, 140, 45).0;
    let y = rows.iter().position(|row| row.contains("Ann, 10:05")).unwrap();
    assert_eq!(line / 16 + area.1 / 16, y);
    // Nothing has changed: it is not drawn again.
    assert!(!sheets(&mut s, 140, 45).2);
    // Without the cards the pages take all of the screen.
    menu(&mut s, "Review", "Beside the text");
    let wide = width(&mut s);
    assert!(wide.2 > area.2, "{area:?} {wide:?}");
    let (dots, _, _) = sheets(&mut s, 140, 45);
    assert_eq!((count(&dots, day.said), count(&dots, day.saying)), (0, 0));
    menu(&mut s, "Review", "Beside the text");
    // A place without words has a sign.
    let paragraph = s.editor.document.paragraphs.iter().position(|p| p.text() == "The end.").unwrap();
    s.editor.go(Place { paragraph, at: 8 }, false);
    alt(&mut s, 'k');
    typed(&mut s, "Is it?\n");
    let (dots, _, _) = sheets(&mut s, 140, 45);
    assert!(count(&dots, day.spot) >= 20, "{}", count(&dots, day.spot));
}

#[test]
fn a_copy_has_no_comments_and_what_is_cut_has() {
    let mut s = begun();
    says(&mut s, "some words", "Which?", "Ann");
    over(&mut s, "paragraph has some words.");
    s.key(letter('c', MOD_CTRL));
    s.key(key(KEY_END, MOD_CTRL));
    s.key(letter('v', MOD_CTRL));
    assert!(text(&s).trim_end().ends_with("The end.paragraph has some words.") && all(&mut s).len() == 1, "{}", text(&s));
    s.key(letter('u', MOD_CTRL));
    over(&mut s, "paragraph has some words.");
    s.key(letter('x', MOD_CTRL));
    assert!(all(&mut s).is_empty());
    s.key(key(KEY_END, MOD_CTRL));
    s.key(letter('v', MOD_CTRL));
    assert_eq!(all(&mut s), [("some words".into(), vec![("Ann".into(), "Which?".into())], false)]);
    // Put there once more they are words alone.
    s.key(letter('v', MOD_CTRL));
    assert_eq!(all(&mut s).len(), 1);
    // Looks taken from the words leave what is said of them.
    over(&mut s, "some words");
    menu(&mut s, "Words", "Plain");
    assert_eq!(all(&mut s).len(), 1);
    // What takes all of its words out says that it goes with them.
    press(&mut s, KEY_DELETE);
    assert!(all(&mut s).is_empty() && s.status().contains("Its comment is taken out too"), "{}", s.status());
    // A letter of them does not.
    s.key(letter('u', MOD_CTRL));
    to(&mut s, "some words");
    press(&mut s, KEY_DELETE);
    assert!(all(&mut s).len() == 1 && !s.status().contains("taken out"), "{}", s.status());
}

#[test]
fn comments_go_into_files_and_come_back() {
    for name in ["b.md", "b.odt", "b.docx"] {
        let mut s = begun();
        says(&mut s, "some words", "Which ones?\nThose?", "Ann \"A\" Б");
        alt(&mut s, 'a');
        typed(&mut s, "These.");
        named_as(&mut s, "Bob");
        alt(&mut s, 'd');
        says(&mut s, "list", "Of what?", "Bob");
        let wanted = all(&mut s);
        assert!(wanted[0].2 && wanted[0].1.len() == 2);
        assert!(matches!(super::named(&mut s, name), Outcome::Save { .. }), "{name}: {}", lines(&mut s, 100, 30));
        let bytes = s.bytes().to_vec();
        let mut other = Screen::new(Document::default());
        opens(&mut other, &bytes, &format!("ram:{name}"));
        assert_eq!(all(&mut other), wanted, "{name}");
    }
}

#[test]
fn a_web_page_and_a_pdf_have_no_comments() {
    let mut s = open("Some `code that goes on` here.\n");
    s.now = NOW;
    says(&mut s, "that", "Why?", "Ann");
    s.key(key(KEY_END, 0));
    alt(&mut s, 'k');
    typed(&mut s, "Here too?\n");
    menu(&mut s, "File", "A copy as a web page");
    assert_eq!(press(&mut s, KEY_ENTER), Outcome::Save { path: "ram:a.html".into(), sure: false });
    let page = String::from_utf8(s.bytes().to_vec()).unwrap();
    assert!(page.contains("<p>Some <code>code that goes on</code> here.</p>") && !page.contains("Why?"), "{page}");
    s.saved(Ok(page.len()));
    assert!(s.status().contains("bytes, without the comments"), "{}", s.status());
}
