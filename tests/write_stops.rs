//! Tab stops (258-APP-0361): how they are said, where the words stand that a tab leads to them, the key Tab, their dialog and
//! their signs on the ruler, for tests/write_screen_host.rs.
use super::*;
use crate::desk::ruler::{Grip, HIGH};
use crate::pages::POINT;
use crate::ruled::{down, drag, go, on_ruler, pages, ruled, up};
use crate::stops::{point, sound, takes, typed as read_typed, written, Lead, Side, Stop};

const LEFT: Stop = Stop { at: 250, side: Side::Left, lead: Lead::None };

fn of(s: &Screen, nth: usize) -> String { stops::told(stops::of(&s.editor.document.paragraphs[nth])) }
/// Where a cursor before these words of a paragraph stands, in tenths of a millimetre from the text's left edge.
fn at(s: &mut Screen, paragraph: usize, words: &str) -> i32 {
    let at = s.editor.document.paragraphs[paragraph].text().find(words).unwrap_or_else(|| panic!("no {words}"));
    place(s, Place { paragraph, at })
}
fn after(s: &mut Screen, paragraph: usize, words: &str) -> i32 {
    let at = s.editor.document.paragraphs[paragraph].text().find(words).unwrap() + words.len();
    place(s, Place { paragraph, at })
}
fn place(s: &mut Screen, place: Place) -> i32 {
    s.desk.as_mut().unwrap().with(&s.editor.document, |desk, set| {
        let (page, nth) = desk.main.find(place, set, &mut desk.fonts).unwrap();
        let x = desk.main.leaf(page, set, &mut desk.fonts).unwrap().spots[nth].caret(place.at, &mut desk.fonts).x;
        (x as i64 * 254 * 2 / (72 * i64::from(POINT)) + 1).div_euclid(2) as i32 - i32::from(set.document.paper.margins[3])
    })
}
fn near(got: i32, wanted: i32, what: &str) { assert!((got - wanted).abs() <= 1, "{what}: at {got}, not {wanted}"); }
/// A document of ours with these lines.
fn ours(text: &str) -> Screen { pages(&format!("---\nwrite: 2\n---\n\n{text}")) }

#[test]
fn they_are_typed_and_told() {
    let all = read_typed("160 right dots, 25 80,5 MIDDLE;120mm decimal _").unwrap();
    assert_eq!(stops::told(all.as_deref().unwrap()), "25, 80.5 middle, 120 decimal line, 160 right dots");
    assert_eq!(written(all.as_deref().unwrap()), "25mm,80.5mm:center,120mm:decimal:line,160mm:right:dots");
    assert_eq!(stops::read(&written(all.as_deref().unwrap())), Some(all.clone()));
    for text in ["25, 80 middle", "10 dashes", "1 right middots, 2 line"] { assert_eq!(stops::told(read_typed(text).unwrap().as_deref().unwrap()), text); }
    assert_eq!((read_typed(""), read_typed(" , ")), (Ok(None), Ok(None)));
    // The last one of two at a place, and none that no page has room for.
    assert_eq!(sound(vec![LEFT, Stop { side: Side::Right, ..LEFT }, Stop { at: 0, ..LEFT }, Stop { at: 5001, ..LEFT }]), Some(std::rc::Rc::new(vec![Stop { side: Side::Right, ..LEFT }])));
    for text in ["middle", "25 up", "0", "501", "-5", "1.2.3"] { assert!(read_typed(text).is_err(), "{text}"); }
    assert!(read_typed(&(1..70).map(|n| format!("{n} ")).collect::<String>()).is_err());
    for text in ["", "25", "25mm:up", "0mm", "600mm", "25mm;30mm", "25mm:middle"] { assert_eq!(stops::read(text), None, "{text}"); }
}

#[test]
fn a_number_stands_by_its_point() {
    for (text, before) in [("12,50", "12"), ("3.14 or so", "3"), ("1 234,5", "1 234"), ("1.234,56", "1.234"), ("1,234,567", "1,234,567"), ("1'000.5", "1'000"), ("€ 12", "€ 12"), ("7 pcs", "7"), ("none", "none"), ("", ""), ("5.", "5"), ("12 34", "12"), ("1 2345", "1")] {
        let letters: Vec<char> = text.chars().collect();
        assert_eq!(letters[..point(&letters)].iter().collect::<String>(), before, "{text}");
    }
}

/// The spaces of a line that is spread are made narrower for one more word, behind a tab as elsewhere.
#[test]
fn spread_lines_with_tabs_end_at_the_edge() {
    let edge = 2100 - 250 - 200;
    for n in 0..40 {
        let mut dice = random::Dice(n + 1);
        let words: String = (0..40).map(|_| "seventeenhundred"[..1 + dice.roll(15)].to_string() + " ").collect();
        let mut s = ours(&format!("{{align=justify left=9mm first=-9mm}}\n(b)\t{}\n", words.trim_end()));
        let ends = s.desk.as_mut().unwrap().with(&s.editor.document, |desk, set| {
            let leaf = desk.main.leaf(0, set, &mut desk.fonts).unwrap();
            let at = |(text, nth): &(std::rc::Rc<crate::pages::text::Text>, usize), x: i32| { let set = *text.glyphs(&text.lines[*nth], &mut mind::faces::Fonts::new()).1.last().unwrap(); x + set.x + set.advance };
            leaf.spots.iter().map(|spot| at(spot.line.as_ref().unwrap(), spot.x)).collect::<Vec<i32>>()
        });
        assert!(ends.len() > 2);
        for (line, end) in ends.iter().enumerate() { let end = (*end as i64 * 254 / (72 * i64::from(POINT))) as i32 - 250; assert!(end <= edge + 1, "{n}: line {line} ends at {end}, not {edge}: {words}"); }
    }
}

#[test]
fn words_stand_where_they_say() {
    let mut s = ours("{tabs=30mm,70mm:center,110mm:decimal,150mm:right:dots}\na\tleft\tmiddle\t1234.5\tright\n");
    near(at(&mut s, 0, "left"), 300, "left");
    let (from, to) = (at(&mut s, 0, "middle"), after(&mut s, 0, "middle"));
    near((from + to) / 2, 700, "middle");
    near(at(&mut s, 0, ".5"), 1100, "decimal");
    near(after(&mut s, 0, "right"), 1500, "right");
    // Behind the last one, and where a paragraph has none, at equal distances from where the text begins.
    let mut s = ours("{tabs=20mm}\na\tb\tc\n\none\ttwo\n\n- item\tmore\n\n> quoted\tmore\n");
    near(at(&mut s, 0, "b"), 200, "own");
    near(at(&mut s, 0, "c"), 250, "behind it");
    near(at(&mut s, 1, "two"), 125, "none of its own");
    let (item, quote) = (at(&mut s, 2, "item"), at(&mut s, 3, "quoted"));
    assert!(item > 20 && quote > 20, "{item} {quote}");
    near(at(&mut s, 2, "more"), item + 125, "in an item");
    near((at(&mut s, 3, "more") - quote) % 125, 0, "in a quote");
    // Another distance for the document.
    let mut s = pages("---\nwrite: 2\nwrite-tabs: every=20mm\n---\n\none\ttwo\n");
    assert_eq!(s.editor.document.styles.step, 200);
    near(at(&mut s, 0, "two"), 200, "every 20 mm");
    // Where the others begin a first line that stands out has a stop.
    let mut s = ours("{left=30mm first=-30mm}\nA term\tand what is said of it, in words that go on for more than one line of the page, so that the second one is seen too.\n");
    near(at(&mut s, 0, "and what"), 300, "a hanging line");
    // Words that have no room before a right stop go to the next line, or are led to it by no less than a space.
    let mut s = ours("{tabs=160mm:right}\nA chapter whose name is so long that it does not fit on one line of the page and goes on to the next one of them\t12\n");
    near(after(&mut s, 0, "\t12"), 1600, "on the second line");
    // The spaces of a justified line grow behind its last tab only.
    let words = "a\tb c d e f g h i j k l m n o p q r s t u v w x y z and a lot of other words that go on to the end of the line and farther, and on.";
    let (mut s, mut plain) = (ours(&format!("{{align=justify}}\n{words}\n")), ours(words));
    near(at(&mut s, 0, "b c"), 125, "justified");
    assert!(at(&mut s, 0, "z and") > at(&mut plain, 0, "z and") + 5);
}

#[test]
fn a_line_does_not_grow_for_a_tab() {
    let high = |text: &str| {
        let mut s = ours(text);
        let first = Place { paragraph: 1, at: 0 };
        s.desk.as_mut().unwrap().with(&s.editor.document, |desk, set| { let (page, nth) = desk.main.find(first, set, &mut desk.fonts).unwrap(); desk.main.leaf(page, set, &mut desk.fonts).unwrap().spots[nth].y })
    };
    assert_eq!(high("a[\t]{size=40pt}b\n\nnext\n"), high("a\tb\n\nnext\n"));
    assert!(high("a[x]{size=40pt}b\n\nnext\n") > high("a\tb\n\nnext\n"));
}

#[test]
fn the_key_types_one_or_moves_paragraphs() {
    let mut s = ours("one\n\ntwo\n\n- item\n\n| a | b |\n|---|---|\n| c | d |\n");
    let tab = |s: &mut Screen, mods: u8| { s.key(key(KEY_TAB, mods)); sheets(s, 120, 40); };
    let left = |s: &Screen, nth: usize| s.editor.document.paragraphs[nth].own.left;
    tab(&mut s, 0);
    assert_eq!((s.editor.document.paragraphs[0].text(), left(&s, 0), s.editor.steps().0), ("\tone", None, 1));
    // It takes the place of what is selected in one paragraph.
    s.editor.go(Place { paragraph: 0, at: 1 }, false);
    s.editor.go(Place { paragraph: 0, at: 3 }, true);
    tab(&mut s, 0);
    assert_eq!(s.editor.document.paragraphs[0].text(), "\t\te");
    // Backwards the paragraph stands less far in; several of them go farther in, all at once.
    s.editor.go(Place { paragraph: 1, at: 1 }, true);
    let steps = s.editor.steps().0;
    tab(&mut s, 0);
    assert!(left(&s, 0).is_some() && left(&s, 0) == left(&s, 1) && s.editor.steps().0 == steps + 1, "{:?}", (left(&s, 0), left(&s, 1)));
    tab(&mut s, MOD_SHIFT);
    assert_eq!((left(&s, 0).unwrap_or(0), left(&s, 1).unwrap_or(0), s.editor.document.paragraphs[0].text()), (0, 0, "\t\te"));
    // An item goes under the one before it, a cell to the next one; with Ctrl it is a tab there too.
    go(&mut s, 3);
    tab(&mut s, 0);
    assert_eq!((s.editor.cursor().paragraph, s.editor.document.paragraphs[3].text()), (4, "a"));
    go(&mut s, 3);
    tab(&mut s, MOD_CTRL);
    assert_eq!((s.editor.cursor().paragraph, s.editor.document.paragraphs[3].text()), (3, "\ta"));
    go(&mut s, 2);
    tab(&mut s, MOD_CTRL);
    assert_eq!(s.editor.document.paragraphs[2].text(), "\titem");
    // And by the menu Insert.
    go(&mut s, 1);
    s.key(key(KEY_F1 + 8, 0));
    press(&mut s, KEY_RIGHT);
    press(&mut s, KEY_RIGHT);
    for _ in 0..7 { press(&mut s, KEY_DOWN); }
    press(&mut s, KEY_ENTER);
    let said = s.status();
    assert_eq!(s.editor.document.paragraphs[1].text(), "\ttwo", "{said}");
}

/// Asks for the stops by the menu Paragraph; the form's words.
fn asks(s: &mut Screen) -> String {
    s.key(key(KEY_F1 + 8, 0));
    for _ in 0..4 { press(s, KEY_RIGHT); }
    for _ in 0..16 { press(s, KEY_DOWN); }
    press(s, KEY_ENTER);
    draw(s, 120, 40).0.join("\n")
}
/// Another text in the field the form is at.
fn field(s: &mut Screen, words: &str) { press(s, KEY_END); for _ in 0..90 { press(s, KEY_BACKSPACE); } typed(s, words); }

#[test]
fn a_dialog_asks_for_them() {
    let mut s = ours("{tabs=25mm,160mm:right:dots}\none\ttwo\n\nother\n\n```\ncode\n```\n");
    let form = asks(&mut s);
    assert!(form.contains("Tab stops") && form.contains("25, 160 right dots") && form.contains("12.5"), "{form}");
    // Nothing changed, nothing done.
    press(&mut s, KEY_ENTER);
    assert!(!s.editor.modified() && !s.status().contains("DIALOG"), "{}", s.status());
    // For all that are selected, with the distance of the document, in one step.
    s.editor.go(Place { paragraph: 0, at: 0 }, false);
    s.editor.go(Place { paragraph: 1, at: 1 }, true);
    asks(&mut s);
    field(&mut s, "40 middle, 90");
    press(&mut s, KEY_DOWN);
    field(&mut s, "20");
    press(&mut s, KEY_ENTER);
    assert_eq!((of(&s, 0), of(&s, 1), s.editor.document.styles.step, s.editor.steps().0), ("40 middle, 90".into(), "40 middle, 90".into(), 200, 1), "{}", s.status());
    assert!(s.status().contains(", stops 40 middle, 90"), "{}", s.status());
    s.key(letter('u', MOD_CTRL));
    assert_eq!((of(&s, 0), of(&s, 1), s.editor.document.styles.step), ("25, 160 right dots".into(), String::new(), 125));
    // What is wrong is said, and the form stays.
    go(&mut s, 0);
    asks(&mut s);
    field(&mut s, "40 up");
    press(&mut s, KEY_ENTER);
    assert!(s.status().contains("DIALOG=FORM") && draw(&mut s, 120, 40).0.join("\n").contains("Such as: 25, 80 middle"), "{}", s.status());
    // None at all.
    field(&mut s, "");
    press(&mut s, KEY_ENTER);
    assert_eq!((of(&s, 0), s.editor.document.paragraphs[0].stops.is_none()), (String::new(), true), "{}", s.status());
    // Code has none.
    let code = s.editor.document.paragraphs.iter().position(|p| !takes(p)).unwrap();
    go(&mut s, code);
    asks(&mut s);
    assert!(s.status().contains("WRONG=There are no tab stops in code"), "{}", s.status());
}

#[test]
fn they_are_put_moved_and_taken_on_the_ruler() {
    let mut s = ours("one\ttwo\tthree\n\nother\n");
    let zero = on_ruler(&mut s, Grip::Left).unwrap().0;
    let x = |tenths: i32| (zero as i32 + tenths * 96 / 254) as usize;
    let y = s.area_dots().1 + HIGH - 5;
    // A press where nothing is puts one there, at a whole millimetre.
    down(&mut s, (x(402), y));
    assert!(s.status().contains("SAID=A stop at 40 mm") && !s.editor.modified(), "{}", s.status());
    up(&mut s, (x(402), y));
    assert_eq!((of(&s, 0), of(&s, 1), s.editor.steps().0, s.status().contains("DIALOG")), ("40".into(), String::new(), 1, false));
    sheets(&mut s, 120, 40);
    near(at(&mut s, 0, "two"), 400, "at the new one");
    // It is held at once: one more comes to be and goes on.
    assert_eq!(drag(&mut s, (x(600), y), 38), "A stop at 70 mm");
    assert_eq!(of(&s, 0), "40, 70");
    // One that has a side and a way keeps them.
    s.editor.tabs(Some(read_typed("40, 90 right dots").unwrap()), None).unwrap();
    sheets(&mut s, 120, 40);
    let steps = s.editor.steps().0;
    assert_eq!(ruled(&mut s, Grip::Stop(900), 76), "A stop at 110 mm, right dots");
    assert_eq!((of(&s, 0), s.editor.steps().0), ("40, 110 right dots".into(), steps + 1));
    // No farther than the text goes, and with Shift by tenths.
    ruled(&mut s, Grip::Stop(1100), 600);
    assert_eq!(of(&s, 0), "40, 165 right dots");
    s.modifiers = MOD_SHIFT;
    ruled(&mut s, Grip::Stop(400), 5);
    s.modifiers = 0;
    assert_eq!(of(&s, 0), "41.3, 165 right dots");
    // One over another takes its place.
    ruled(&mut s, Grip::Stop(413), 700);
    assert_eq!(of(&s, 0), "165");
    s.key(letter('u', MOD_CTRL));
    sheets(&mut s, 120, 40);
    // Off the ruler it is gone; and back it is there again, as long as it is held.
    let from = on_ruler(&mut s, Grip::Stop(413)).unwrap();
    down(&mut s, from);
    down(&mut s, (from.0, from.1 + 60));
    assert!(s.status().contains("SAID=The stop is taken off"), "{}", s.status());
    down(&mut s, from);
    up(&mut s, from);
    assert_eq!(of(&s, 0), "41.3, 165 right dots");
    sheets(&mut s, 120, 40);
    down(&mut s, from);
    down(&mut s, (from.0, from.1 + 60));
    up(&mut s, (from.0, from.1 + 60));
    assert_eq!(of(&s, 0), "165 right dots");
    // A new one that is drawn away has never been.
    sheets(&mut s, 120, 40);
    let steps = s.editor.steps().0;
    down(&mut s, (x(600), y));
    down(&mut s, (x(600), y + 60));
    up(&mut s, (x(600), y + 60));
    assert_eq!((of(&s, 0), s.editor.steps().0), ("165 right dots".into(), steps));
    // A key gives it up, too.
    down(&mut s, (x(600), y));
    press(&mut s, KEY_ESC);
    up(&mut s, (x(600), y));
    assert_eq!((of(&s, 0), s.editor.steps().0), ("165 right dots".into(), steps), "{}", s.status());
    // A press alone on one there is asks for them all.
    sheets(&mut s, 120, 40);
    ruled(&mut s, Grip::Stop(1650), -300);
    let from = on_ruler(&mut s, Grip::Stop(856)).or_else(|| on_ruler(&mut s, Grip::Stop(860))).unwrap();
    down(&mut s, from);
    up(&mut s, from);
    assert!(s.status().contains("DIALOG=FORM") && draw(&mut s, 120, 40).0.join("\n").contains("Tab stops"), "{}", s.status());
    press(&mut s, KEY_ESC);
    // All of the paragraphs selected; and it is no change that would be recorded.
    s.key(letter('a', MOD_CTRL));
    s.key(letter('a', MOD_CTRL));
    s.editor.record(true).unwrap();
    sheets(&mut s, 120, 40);
    down(&mut s, (x(300), y));
    up(&mut s, (x(300), y));
    assert!(of(&s, 0).starts_with("30, ") && of(&s, 1) == "30" && s.status().contains("SAID=Not recorded as a change. A stop at 30 mm"), "{}", s.status());
}

/// In an item, a quote and a cell they are counted from where its text begins.
#[test]
fn they_are_counted_from_where_the_text_begins() {
    let mut s = ours("first\n\n- item\tmore\n\n{columns=60,60mm}\n| a | b |\n|---|---|\n| c\td | e |\n");
    let y = s.area_dots().1 + HIGH - 5;
    let zero = on_ruler(&mut s, Grip::Left).unwrap().0 as i32;
    for (nth, words) in [(1, "more"), (4, "d")] {
        go(&mut s, nth);
        let begins = place(&mut s, Place { paragraph: nth, at: 0 });
        let x = (zero + (begins + 300) * 96 / 254) as usize;
        down(&mut s, (x, y));
        up(&mut s, (x, y));
        sheets(&mut s, 120, 40);
        assert_eq!(of(&s, nth), "30", "{words}: {}", s.status());
        near(at(&mut s, nth, words), begins + 300, words);
    }
}

#[test]
fn every_kind_of_file_has_them() {
    let s = pages("---\nwrite: 2\nwrite-tabs: every=20mm\n---\n\n{tabs=25mm,80.5mm:center,120mm:decimal:dashes,160mm:right:dots}\none\ttwo\n\n- {tabs=30mm:left:line}\n  item\tmore\n");
    let document = &s.editor.document;
    let all = |document: &Document| (document.paragraphs.iter().map(|p| written(stops::of(p))).collect::<Vec<_>>(), document.styles.step);
    let wanted = all(document);
    assert_eq!(wanted, (vec!["25mm,80.5mm:center,120mm:decimal:dashes,160mm:right:dots".to_string(), "30mm:line".into()], 200));
    let text = writing::write(document).text;
    assert!(text.contains("\nwrite-tabs: every=20mm\n"), "{text}");
    assert_eq!(all(&blocks::read(&text).unwrap()), wanted, "{text}");
    for format in [Format::Odt, Format::Docx] {
        let written = files::written(document, format, None, &|_, _| None, NOWHERE).unwrap();
        assert_eq!(all(&files::read_named(&written.bytes, files::Named::of(files::end(format))).unwrap().0), wanted, "{format:?}");
    }
    let page = hypertext::page(document, "a", &|from| from.into(), &|_| None, hypertext::BARE).text;
    assert_eq!(all(&web::read(&page).unwrap()), wanted, "{page}");
}

/// Whatever stops a paragraph has, the words behind each tab stand at the one it leads to: at the first behind the words before
/// it that is said, or at an equal distance; unless they would come over those words.
#[test]
fn any_words_stand_at_the_stops_they_are_led_to() {
    let mut seen = std::collections::BTreeMap::new();
    for seed in 0..random::rounds(400) {
        let mut dice = random::Dice(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1);
        let mut s = ours("x\n");
        s.editor.document.styles.step = [100, 125, 127, 333][dice.roll(4)];
        let words: Vec<&str> = (0..2 + dice.roll(4)).map(|_| *dice.one(&["one", "a few words", "1234,5", "€ 7", "12.75 kg", "", "Слово"])).collect();
        let paragraph = &mut s.editor.document.paragraphs[0];
        paragraph.rich.text = words.join("\t");
        paragraph.rich.runs = vec![Run { len: paragraph.rich.text.len() as u32, look: Look::default() }];
        if dice.roll(5) > 0 { paragraph.stops = random::stopped(&mut dice); }
        if dice.roll(4) == 0 { paragraph.own.left = Some(100); }
        s.editor = editing::Editor::new(s.editor.document.clone());
        s.desk = None;
        sheets(&mut s, 120, 40);
        let (stops, step) = (stops::of(&s.editor.document.paragraphs[0]).to_vec(), i32::from(s.editor.document.styles.step));
        let y = |s: &mut Screen, at: usize| s.desk.as_mut().unwrap().with(&s.editor.document, |desk, set| desk.main.find(Place { paragraph: 0, at }, set, &mut desk.fonts).unwrap());
        let mut from = 0;
        for pair in words.windows(2) {
            let tab = from + pair[0].len();
            from = tab + 1;
            let end = from + pair[1].len();
            // Those of the next line have no tab before them that leads there.
            if y(&mut s, tab) != y(&mut s, end) || y(&mut s, 0) != y(&mut s, end) { break; }
            let put = |s: &mut Screen, at: usize| place(s, Place { paragraph: 0, at });
            let (left, right, before) = (put(&mut s, from), put(&mut s, end), put(&mut s, tab));
            let (at, side) = stops.iter().find(|stop| i32::from(stop.at) > before).map_or(((before / step + 1) * step, Side::Left), |stop| (i32::from(stop.at), stop.side));
            // At the very edge of a stop a tenth of a millimetre says which one is next.
            if stops.iter().any(|stop| (i32::from(stop.at) - before).abs() <= 1) || (before % step).min(step - before % step) <= 1 { continue; }
            let is = match side { Side::Left => left, Side::Right => right, Side::Middle => (left + right) / 2, Side::Point => { let letters: Vec<char> = pair[1].chars().collect(); let nth = point(&letters); put(&mut s, from + letters[..nth].iter().collect::<String>().len()) } };
            // Words with no room before the stop are a space away from those before them.
            let narrow = left - before <= 13 && is > at;
            // And those with none behind it end where the text does.
            let full = right >= 1649 && is < at;
            assert!((is - at).abs() <= 1 || narrow || full, "seed {seed}: {words:?} with {} every {step}: {:?} is {side:?} at {is}, not {at}; {before} {left} {right}", stops::told(&stops), pair[1]);
            *seen.entry(format!("{side:?}{}", if narrow { ", no room" } else if full { ", at the edge" } else { "" })).or_insert(0) += 1;
        }
    }
    println!("{seen:?}");
    for side in ["Left", "Right", "Middle", "Point"] { assert!(seen.get(side).is_some_and(|count| *count > 20), "{seen:?}"); }
}

/// MIND_FILES: a list of files by other programs. Tabs of each lead elsewhere, by its place in the list; MIND_TO: where those are
/// written.
#[test]
#[ignore]
fn files_take_other_stops() {
    let (mut all, mut good, mut changed) = (0, 0, 0);
    for (nth, path) in std::fs::read_to_string(std::env::var("MIND_FILES").unwrap()).unwrap().lines().enumerate() {
        let format = if path.ends_with(".docx") { Format::Docx } else { Format::Odt };
        let Ok(bytes) = std::fs::read(path) else { continue };
        let read = |bytes: &[u8]| if format == Format::Odt { odt::read(bytes) } else { docx::read(bytes) };
        let Ok(Ok(mut document)) = std::panic::catch_unwind(|| read(&bytes)) else { continue };
        document.source.package = bytes.clone();
        let done = std::panic::catch_unwind(|| {
            let write = |document: &Document| if format == Format::Odt { odt::write(document, None, &|_, _| None, NOWHERE) } else { docx::write(document, None, &|_, _| None, NOWHERE) };
            let left = write(&document).map_err(String::from)?;
            let (mut editor, mut dice, mut count) = (editing::Editor::new(document.clone()), random::Dice(nth as u64 * 2 + 1), 0);
            for nth in 0..editor.document.paragraphs.len() {
                let p = &editor.document.paragraphs[nth];
                if !takes(p) || dice.roll(if p.text().contains('\t') { 2 } else { 12 }) > 0 { continue; }
                let stops = if dice.roll(4) == 0 { None } else { random::stopped(&mut dice) };
                if stops == p.stops { continue; }
                editor.go(Place { paragraph: nth, at: 0 }, false);
                editor.tabs(Some(stops), None).map_err(String::from)?;
                count += 1;
            }
            let step = [100, 150, 200][dice.roll(3)];
            if dice.roll(3) == 0 && step != editor.document.styles.step { editor.tabs(None, Some(step)).map_err(String::from)?; count += 1; }
            if count == 0 { return Ok(0); }
            let written = write(&editor.document).map_err(String::from)?;
            if let Ok(to) = std::env::var("MIND_TO") { std::fs::write(format!("{to}/{nth:04}.{}", if format == Format::Odt { "odt" } else { "docx" }), &written.bytes).unwrap(); }
            if let (Some(nth), None) = (written.lost, left.lost) { return Err(format!("paragraph {nth} of it is not as it was: {} | {}", random::said(&editor.document, nth), read(&written.bytes).map_or(String::new(), |again| random::said(&again, nth)))); }
            let again = read(&written.bytes)?;
            if again.styles.step != editor.document.styles.step { return Err(format!("every {}, not {}", again.styles.step, editor.document.styles.step)); }
            // A paragraph may have to stand behind a table, so one more is not counted.
            let of = |document: &Document| document.paragraphs.iter().filter(|p| takes(p) && !p.text().is_empty()).map(|p| (p.text().to_string(), p.text().contains('\t') || p.stops.is_some(), stops::told(stops::of(p)))).collect::<Vec<_>>();
            let (is, was) = (of(&again), of(&editor.document));
            if is.len() != was.len() { return Err(format!("{} paragraphs of {}", is.len(), was.len())); }
            if let Some((a, b)) = is.iter().zip(&was).find(|(a, b)| a.2 != b.2 && b.1) { return Err(format!("{a:?}, not {b:?}")); }
            Ok(count)
        }).unwrap_or(Err("PANIC".into()));
        match done { Ok(0) => {} Ok(count) => { all += 1; good += 1; changed += count; } Err(why) => { all += 1; println!("{path}: {}", why.chars().take(300_000).collect::<String>()); } }
    }
    println!("{good} of {all} files have {changed} paragraphs whose tabs lead elsewhere");
}
