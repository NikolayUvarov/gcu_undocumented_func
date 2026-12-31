//! Boxes with words of their own (000-APP-0383), for tests/write_screen_host.rs: how one is put in, asked for, moved and drawn out, and
//! what becomes of it when its text is changed. What any document with boxes comes to is tested by the dice of tests/write_random.rs.
use super::*;
use crate::boxes;

fn says(s: &Screen) -> String { let all = text(s); all.split_once("[^box-1]{").map_or(String::new(), |(_, rest)| rest.split_once('}').unwrap().0.into()) }
/// Changes fields of the dialog that is open: a text, or so many steps of a choice; what comes of it.
fn answer(s: &mut Screen, answers: &[(usize, Result<&str, i32>)]) {
    let mut at = 0;
    for &(field, answer) in answers {
        while at < field { press(s, KEY_DOWN); at += 1; }
        match answer {
            Ok(words) => { press(s, KEY_END); for _ in 0..24 { press(s, KEY_BACKSPACE); } typed(s, words); }
            Err(steps) => for _ in 0..steps.abs() { press(s, if steps > 0 { KEY_RIGHT } else { KEY_LEFT }); }
        }
    }
    press(s, KEY_ENTER);
}

#[test]
fn a_box_is_put_in_and_typed() {
    let mut s = open("one two\n\nthree\n");
    for _ in 0..3 { press(&mut s, KEY_RIGHT); }
    menu(&mut s, "Insert", "Text box");
    let rows = draw(&mut s, 80, 25).0.join("\n");
    for words in ["Text box", "It stands", "At the right", "How far down", "Its width, in mm", "Its height", "Words stand", "Ground", "OK"] { assert!(rows.contains(words), "{words}:\n{rows}"); }
    press(&mut s, KEY_ENTER);
    assert!(s.status().contains(", in box box-1") && s.status().contains("PARAGRAPH=3/3"), "{}", s.status());
    typed(&mut s, "aside\nand more");
    let all = text(&s);
    assert!(all.contains("one[^box-1]{align=right width=60mm} two\n\nthree\n") && all.ends_with("[^box-1]: aside\n\n    and more\n"), "{all}");
    assert!(open(&all).editor.document.same(&s.editor.document));
    // F11 leads to its sign and back into it.
    press(&mut s, f(11));
    assert_eq!(s.editor.cursor().paragraph, 0);
    press(&mut s, f(11));
    assert_eq!(s.editor.cursor(), Place { paragraph: 2, at: 0 });
    // In a box, a note or a head there is no place for another one, and one goes with its sign.
    typed(&mut s, "x");
    let steps = s.editor.steps().0;
    assert!(s.editor.put_box(boxes::Boxed::usual()).is_err() && s.editor.steps().0 == steps);
    s.editor.go(Place { paragraph: 0, at: 3 }, false);
    press(&mut s, KEY_DELETE);
    assert_eq!(text(&s), "one two\n\nthree\n");
    s.key(letter('u', MOD_CTRL));
    assert!(text(&s).contains("[^box-1]: xaside\n"), "{}", text(&s));
    // So do they all with the text.
    s.editor.select_all();
    press(&mut s, KEY_DELETE);
    assert_eq!((text(&s).trim(), s.editor.document.paragraphs.len()), ("", 1));
}

#[test]
fn a_box_is_what_its_dialog_says() {
    let mut s = open("---\nwrite: 2\n---\n\nwords[^box-1]{align=right width=60mm} more\n\n[^box-1]: aside\n");
    for (inside, answers, stands) in [
        (false, &[(0, Err(-1)), (5, Ok("45.5"))][..], "align=left width=45.5mm"),
        (true, &[(0, Err(3)), (1, Ok("30")), (2, Ok("-12.5 mm"))], "from-left=30mm lower=-12.5mm width=45.5mm"),
        (true, &[(2, Ok("100")), (3, Err(1)), (4, Err(4)), (6, Ok("exactly 40")), (7, Err(1))], "from-left=30mm from-top=100mm wrap=over width=45.5mm stands=middle height=exactly-40mm"),
        (false, &[(6, Ok("20")), (7, Err(-1)), (8, Err(1)), (9, Err(1)), (10, Err(-3)), (11, Err(3)), (12, Ok("2 3"))], "from-left=30mm from-top=100mm wrap=over width=45.5mm lines=1pt,#000000 background=#fff2cc height=20mm room=2,3,2,3mm"),
        (true, &[(8, Err(1)), (9, Err(6)), (11, Err(-3)), (6, Ok(""))], "from-left=30mm from-top=100mm wrap=over width=45.5mm lines=none room=2,3,2,3mm"),
    ] {
        let mut answers = answers.to_vec();
        answers.sort_by_key(|one| one.0);
        s.editor.go(if inside { Place { paragraph: 1, at: 2 } } else { Place { paragraph: 0, at: 5 } }, false);
        let (steps, cursor) = (s.editor.steps().0, s.editor.cursor());
        menu(&mut s, "Insert", "Text box");
        answer(&mut s, &answers);
        assert_eq!(says(&s), stands, "{}", s.status());
        assert!(s.editor.steps().0 == steps + 1 && s.editor.cursor() == cursor && open(&text(&s)).editor.document.same(&s.editor.document));
    }
    // What was not changed is no step, and what is no number is told.
    let steps = s.editor.steps().0;
    menu(&mut s, "Insert", "Text box");
    press(&mut s, KEY_ENTER);
    assert_eq!(s.editor.steps().0, steps);
    for (field, wrong, why) in [(1, "a", "how far from the left"), (2, "12000", "how far down"), (5, "", "the width is"), (5, "4", "the width is"), (6, "exactly", "the height is"), (9, "", "which of the lines"), (12, "1 2 3", "room is")] {
        menu(&mut s, "Insert", "Text box");
        answer(&mut s, &[(field, if field == 9 { Err(1) } else { Ok(wrong) })]);
        let rows = draw(&mut s, 80, 25).0.join("\n");
        assert!(s.status().contains("DIALOG=FORM") && rows.contains(why), "{field}: {}\n{rows}", s.status());
        press(&mut s, KEY_ESC);
        assert_eq!(s.editor.steps().0, steps);
    }
    // One called by a note is none that pages show, and a note calls no new one.
    let mut s = open("word[^1]\n\n[^1]: note\n");
    s.editor.go(Place { paragraph: 1, at: 2 }, false);
    menu(&mut s, "Insert", "Text box");
    assert!(s.status().contains("WRONG=Notes, boxes, heads and feet") && !s.status().contains("DIALOG="), "{}", s.status());
}

/// A press in a box puts the cursor there; one on its edge takes it: then it goes with the hand, gets as wide as a handle is drawn, and
/// one more press asks for its numbers.
#[test]
fn a_box_goes_with_the_mouse() {
    let mut s = Screen::new(Document::default());
    (s.canvas, s.window, s.root) = (true, true, "ram:".into());
    opens(&mut s, format!("---\nwrite: 2\n---\n\n[^box-1]{{from-left=40mm lower=10mm width=50mm}}{}\n\n[^box-1]: aside of it\n", "words of it ".repeat(60)).as_bytes(), "ram:a.md");
    sheets(&mut s, 100, 50);
    assert!(s.status().contains("ZOOM=100 "), "{}", s.status());
    let (_, top, wide, _) = s.area_dots();
    let top = top + s.ruler();
    // Its upper left corner, as the first dot that takes it.
    let at = |s: &mut Screen| { let desk = s.desk.as_mut().unwrap(); (0..600).step_by(2).flat_map(|y| (0..wide as i32).step_by(2).map(move |x| (x, y))).find(|&(x, y)| desk.picture_at(&s.editor, x, y).is_some()).unwrap() };
    let mouse = |s: &mut Screen, (x, y): (i32, i32), buttons: u8, modifiers| { s.modifiers = modifiers; s.pointer_dot((x as usize, y as usize + top), buttons, 0, 0); };
    let (x, y) = at(&mut s);
    // 50 mm are 189 dots. Within it the cursor goes among its words.
    mouse(&mut s, (x + 60, y + 14), POINTER_LEFT, 0);
    mouse(&mut s, (x + 60, y + 14), 0, 0);
    assert!(s.editor.cursor().paragraph == 1 && s.status().contains("in box box-1"), "{}", s.status());
    sheets(&mut s, 100, 50);
    let (steps, was) = (s.editor.steps().0, says(&s));
    mouse(&mut s, (x + 60, y + 3), POINTER_LEFT, 0);
    mouse(&mut s, (x + 60, y + 3), 0, 0);
    let chosen = s.desk.as_mut().unwrap().chosen(&s.editor).unwrap();
    assert!(chosen.boxed && !s.status().contains("DIALOG=FORM") && s.editor.steps().0 == steps && says(&s) == was, "{}", s.status());
    // 10 mm are 37.8 dots.
    sheets(&mut s, 100, 50);
    mouse(&mut s, (x + 60, y + 3), POINTER_LEFT, 0);
    mouse(&mut s, (x + 98, y + 41), POINTER_LEFT, 0);
    assert!(s.editor.steps().0 == steps && s.status().contains("SAID=50.") && sheets(&mut s, 100, 50).2, "{}", s.status());
    mouse(&mut s, (x + 98, y + 41), 0, 0);
    assert!(s.editor.steps().0 == steps + 1 && says(&s).starts_with("from-left=50.") && says(&s).contains(" lower=20.") && says(&s).ends_with(" width=50mm"), "{}", says(&s));
    sheets(&mut s, 100, 50);
    let now = at(&mut s);
    assert!((now.0 - x - 38).abs() <= 2 && (now.1 - y - 38).abs() <= 2, "{:?} {now:?}", (x, y));
    // Its lower right handle: 20 mm more.
    let [_, _, wide, high] = s.desk.as_mut().unwrap().chosen(&s.editor).unwrap().frame.map(|n| n * 96 / 72 / crate::pages::POINT);
    let (cx, cy) = (now.0 + 3 + wide, now.1 + 3 + high);
    mouse(&mut s, (cx, cy), POINTER_LEFT, 0);
    mouse(&mut s, (cx + 76, cy), POINTER_LEFT, 0);
    assert!(s.status().contains("SAID=70 mm wide"), "{}", s.status());
    mouse(&mut s, (cx + 76, cy), 0, 0);
    assert!(s.editor.steps().0 == steps + 2 && says(&s).ends_with(" width=70mm"), "{}", says(&s));
    sheets(&mut s, 100, 50);
    // It is still the one that is taken: one more press asks.
    mouse(&mut s, (now.0 + 60, now.1 + 3), POINTER_LEFT, 0);
    mouse(&mut s, (now.0 + 60, now.1 + 3), 0, 0);
    assert!(s.status().contains("DIALOG=FORM") && draw(&mut s, 100, 50).0.join("\n").contains("Text box"), "{}", s.status());
}
