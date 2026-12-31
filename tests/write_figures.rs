//! What a file has drawn on the pages of the screen (000-APP-0406), for tests/write_screen_host.rs: its dots, what a press takes, and what
//! is kept of it.
use super::*;
use crate::desk::figures;
use crate::figure::{Figure, Line, Part, Step, Tint, POINT};
use crate::site::{Across, Down, Site, Wrap};
use std::rc::Rc;

const RED: [u8; 3] = [0xE0, 0x10, 0x10];
const BLUE: [u8; 3] = [0x10, 0x10, 0xE0];
fn at(x: i32, y: i32) -> [i32; 2] { [x * POINT, y * POINT] }
fn through(points: &[(i32, i32)], closed: bool) -> Vec<Step> { points.iter().enumerate().map(|(nth, &(x, y))| if nth == 0 { Step::Move(at(x, y)) } else { Step::Line(at(x, y)) }).chain(closed.then_some(Step::Close)).collect() }
fn line(ink: [u8; 3], thick: i32) -> Option<Line> { Some(Line { tint: Tint::whole(ink), thick: thick * POINT, dash: 0, round: false, sharp: true }) }
/// Of 60 by 30 points: a red ground on its left half, and a blue frame around it all.
fn sample(site: Option<Site>) -> Figure {
    let parts = vec![Part { steps: through(&[(0, 0), (30, 0), (30, 30), (0, 30)], true), ground: Some(Tint::whole(RED)), line: None }, Part { steps: through(&[(0, 0), (60, 0), (60, 30), (0, 30)], true), ground: None, line: line(BLUE, 3) }];
    Figure { wide: 60 * POINT, high: 30 * POINT, site, parts, whole: true }
}
fn kept(figure: Figure) -> Thing { Thing::Kept(Kept { what: "shape".into(), words: String::new(), file: "<w:pict/>".into(), stands: Stands::Object, drawn: Some(Rc::new(figure)) }) }
/// The words of a text with it in place of each `@`.
fn with(text: &str, figure: Figure) -> Screen {
    let mut s = Screen::new(Document::default());
    (s.canvas, s.window) = (true, true);
    opens(&mut s, format!("---\nwrite: 2\n---\n\n{text}\n").as_bytes(), "ram:a.md");
    let object = s.editor.document.thing(kept(figure));
    for paragraph in &mut s.editor.document.paragraphs {
        while let Some(at) = paragraph.rich.text.find('@') {
            let rest = paragraph.rich.part(at + 1..paragraph.rich.text.len());
            paragraph.rich = paragraph.rich.part(0..at);
            paragraph.rich.push(&OBJECT.to_string(), Look { object, ..Look::default() });
            paragraph.rich.append(&rest);
        }
    }
    s
}
fn ink([r, g, b]: [u8; 3]) -> u32 { u32::from_be_bytes([0, r, g, b]) }

/// A figure as dots: where it is told to be, as large as it is told, its lines as sharp as they can be.
#[test]
fn a_figure_is_drawn_as_dots() {
    const WHITE: u32 = 0xFF_FFFF;
    let drawn = |figure: &Figure, scale: f64| { let mut dots = vec![WHITE; 100 * 60]; figures::draw(&mut faces::Dots { dots: &mut dots, width: 100, height: 60 }, figure, (10, 10), scale / f64::from(POINT), &|own| ink(own)); dots };
    let dots = drawn(&sample(None), 1.0);
    let dot = |x: usize, y: usize| dots[y * 100 + x];
    // A line of three dots is a dot and a half to each side of where it goes: on whole ones.
    assert_eq!([dot(8, 25), dot(9, 25), dot(10, 25), dot(11, 25), dot(12, 25), dot(38, 25), dot(41, 25)], [WHITE, ink(BLUE), ink(BLUE), ink(BLUE), ink(RED), ink(RED), WHITE]);
    assert_eq!([dot(30, 8), dot(30, 9), dot(30, 11), dot(30, 12), dot(30, 39), dot(30, 41), dot(30, 42)], [WHITE, ink(BLUE), ink(BLUE), ink(RED), ink(BLUE), ink(BLUE), WHITE]);
    // Each of its dots is of one colour but where the ground ends.
    assert!(dots.iter().all(|dot| [WHITE, ink(RED), ink(BLUE)].contains(dot)));
    // However thin a line is, it is seen.
    let thin = Figure { parts: vec![Part { steps: through(&[(0, 7), (60, 7)], false), ground: None, line: Some(Line { thick: 100, ..line(BLUE, 1).unwrap() }) }], ..sample(None) };
    let dots = drawn(&thin, 1.0);
    assert_eq!(dots.iter().filter(|&&dot| dot == ink(BLUE)).count(), 60);
    assert!(dots.iter().all(|dot| [WHITE, ink(BLUE)].contains(dot)));
    // Half of what is under it is seen through one, twice where two are over each other.
    let clear = Tint { ink: [0; 3], there: 128 };
    let two = Figure { parts: vec![Part { steps: through(&[(0, 0), (20, 0), (20, 20), (0, 20)], true), ground: Some(clear), line: None }, Part { steps: through(&[(10, 0), (30, 0), (30, 20), (10, 20)], true), ground: Some(clear), line: None }], ..sample(None) };
    let dots = drawn(&two, 1.0);
    let grey = |x: usize| dots[20 * 100 + 10 + x] & 0xFF;
    assert!(grey(5).abs_diff(127) < 3 && grey(15).abs_diff(63) < 3 && grey(25).abs_diff(127) < 3, "{} {} {}", grey(5), grey(15), grey(25));
    // Dashes of four and gaps of three of its thickness.
    let dashed = Figure { parts: vec![Part { steps: through(&[(0, 10), (60, 10)], false), ground: None, line: Some(Line { dash: 2, ..line(BLUE, 2).unwrap() }) }], ..sample(None) };
    let dots = drawn(&dashed, 1.0);
    let row: String = (0..60).map(|x| if dots[20 * 100 + 10 + x] == ink(BLUE) { '#' } else { ' ' }).collect();
    assert_eq!(row, format!("{:14}", "########").repeat(5)[..60]);
    // What is off the dots there are is no harm.
    for place in [(-1000, -1000), (90, 50), (5000, 0), (-30, 40)] { let mut dots = vec![WHITE; 100 * 60]; figures::draw(&mut faces::Dots { dots: &mut dots, width: 100, height: 60 }, &sample(None), place, 7.0 / f64::from(POINT), &|own| ink(own)); }
}

/// On the page it stands in the line of words, or where it is told; the words go around it.
#[test]
fn a_figure_is_on_its_page() {
    let places = |s: &mut Screen, colour: [u8; 3]| { let (dots, wide, _) = sheets(s, 100, 50); let on: Vec<(usize, usize)> = (0..dots.len()).filter(|at| dots[*at] == ink(colour)).map(|at| (at % wide, at / wide)).collect(); let of = |by: &dyn Fn(&(usize, usize)) -> usize| (on.iter().map(by).min().unwrap(), on.iter().map(by).max().unwrap()); let ((left, right), (top, low)) = (of(&|at| at.0), of(&|at| at.1)); [left, top, right - left + 1, low - top + 1] };
    let mut s = with("one @ two", sample(None));
    // At 96 dots an inch 60 by 30 points are 80 by 40, and the line around it is 4 dots thick.
    let [left, top, wide, high] = places(&mut s, BLUE);
    assert!(s.status().contains("ZOOM=100 "), "{}", s.status());
    assert_eq!((wide, high), (84, 44));
    let mut s = with("@ two", sample(Some(Site { across: Across::At(200), down: Down::Lower(100), wrap: Wrap::Both })));
    let [far, low, wide, high] = places(&mut s, BLUE);
    assert_eq!((wide, high), (84, 44));
    // 20 mm to the right of where the text begins, 10 mm under where its paragraph does.
    let begun = with("@ two", sample(Some(Site { across: Across::At(0), down: Down::Lower(0), wrap: Wrap::Both })));
    let [x, y, ..] = places(&mut { begun }, BLUE);
    assert!((far - x).abs_diff(76) <= 1 && (low - y).abs_diff(38) <= 1 && left > x && top + 2 >= y, "{far} {low} {x} {y} {left} {top}");
    // At night lines alone are as the words are; what has a ground stays as it is.
    let night = |figure: Figure| { let mut s = with("@ two", figure); s.settings.night = true; let (dots, ..) = sheets(&mut s, 100, 50); [RED, BLUE].map(|own| dots.contains(&ink(own))) };
    assert_eq!(night(sample(None)), [true, true]);
    let bare = Figure { parts: sample(None).parts.split_off(1), ..sample(None) };
    assert_eq!(night(bare), [false, false]);
}

/// A press takes it where something of it is, and nothing makes it larger, moves it or asks what it is to be; it goes with a key.
#[test]
fn a_figure_is_taken_by_a_press() {
    let site = Some(Site { across: Across::At(300), down: Down::Lower(200), wrap: Wrap::Over });
    let level = Figure { wide: 60 * POINT, high: 0, site, parts: vec![Part { steps: through(&[(0, 0), (60, 0)], false), ground: None, line: line(BLUE, 1) }], whole: true };
    for (figure, on, off) in [(sample(site), vec![(10, 20), (0, 20), (78, 20), (60, 39)], vec![(60, 20), (90, 20), (20, 60)]), (level, vec![(5, 0), (70, 3), (40, -3)], vec![(40, 12), (100, 0)])] {
        let mut s = with(&format!("@{}", "words of it ".repeat(60)), figure);
        let (dots, wide, _) = sheets(&mut s, 100, 50);
        let (_, top, _, _) = s.area_dots();
        let top = top + s.ruler();
        let first = dots.iter().position(|dot| *dot == ink(BLUE)).unwrap();
        let (x, y) = ((first % wide) as i32 + 2, (first / wide - s.ruler()) as i32 + 1);
        for (a, b) in on { assert!(s.desk.as_mut().unwrap().picture_at(&s.editor, x + a, y + b).is_some(), "{a} {b}"); }
        for (a, b) in off { assert_eq!(s.desk.as_mut().unwrap().picture_at(&s.editor, x + a, y + b), None, "{a} {b}"); }
        let mouse = |s: &mut Screen, (a, b): (i32, i32), buttons: u8| { s.pointer_dot(((x + a) as usize, (y + b) as usize + top), buttons, 0, 0); };
        let steps = s.editor.steps().0;
        for _ in 0..2 {
            mouse(&mut s, (5, 0), POINTER_LEFT);
            mouse(&mut s, (45, 30), POINTER_LEFT);
            mouse(&mut s, (45, 30), 0);
            sheets(&mut s, 100, 50);
            assert!(s.editor.steps().0 == steps && !s.status().contains("DIALOG="), "{}", s.status());
        }
        let chosen = s.desk.as_mut().unwrap().chosen(&s.editor).unwrap();
        assert!(chosen.fixed && !chosen.sides);
        // Where the lower right handle of a picture would be.
        assert!(s.desk.as_mut().unwrap().handle(&s.editor, x + 80, y + 40).is_none());
        press(&mut s, KEY_DELETE);
        assert!(!s.editor.document.paragraphs[0].text().contains(OBJECT));
        s.key(letter('u', MOD_CTRL));
        assert!(s.editor.document.paragraphs[0].text().contains(OBJECT));
    }
}

/// What is kept of a document has it, and what was cut or changed is not taken for one.
#[test]
fn a_figure_is_kept_with_its_document() {
    for seed in 1..random::rounds(300) {
        let mut dice = random::Dice(seed);
        let point = |dice: &mut random::Dice| [dice.roll(400_000) as i32 - 100_000, dice.roll(400_000) as i32 - 100_000];
        let tint = |dice: &mut random::Dice| Tint { ink: [dice.roll(256) as u8, dice.roll(256) as u8, dice.roll(256) as u8], there: *dice.one(&[255, 128, 5]) };
        let parts = (0..dice.roll(5)).map(|_| Part {
            steps: core::iter::once(Step::Move(point(&mut dice))).chain((0..dice.roll(8)).map(|_| match dice.roll(4) { 0 => Step::Move(point(&mut dice)), 1 => Step::Close, 2 => { let ([a, b], [c, d], [x, y]) = (point(&mut dice), point(&mut dice), point(&mut dice)); Step::Curve([a, b, c, d, x, y]) } _ => Step::Line(point(&mut dice)) }).collect::<Vec<_>>()).collect(),
            ground: (dice.roll(2) == 0).then(|| tint(&mut dice)),
            line: (dice.roll(2) == 0).then(|| Line { tint: tint(&mut dice), thick: dice.roll(9000) as i32, dash: dice.roll(11) as u8, round: dice.roll(2) == 0, sharp: dice.roll(2) == 0 }),
        }).collect();
        let site = *dice.one(&[None, Some(Site::LEFT), Some(Site { across: Across::At(-40), down: Down::Sheet(300), wrap: Wrap::Behind }), Some(Site { across: Across::Right, down: Down::Lower(77), wrap: Wrap::Both })]);
        let figure = Figure { wide: dice.roll(300_000) as i32, high: dice.roll(300_000) as i32, site, parts, whole: dice.roll(2) == 0 };
        // Whatever it is, it is drawn.
        let mut s = with("one @ two @ three", figure.clone());
        sheets(&mut s, 100, 50);
        let bytes = crate::packed::pack(&s.editor.document, s.editor.cursor());
        let (again, _) = crate::packed::unpack(&bytes).unwrap();
        let found = again.things.iter().find_map(|thing| if let Thing::Kept(kept) = thing { kept.drawn.clone() } else { None }).unwrap();
        assert_eq!(*found, figure, "seed {seed}");
        for _ in 0..20 {
            let mut other = bytes.clone();
            if dice.roll(2) == 0 { other.truncate(dice.roll(bytes.len())); assert!(crate::packed::unpack(&other).is_none()); continue; }
            let at = dice.roll(other.len());
            other[at] ^= 1 << dice.roll(8);
            let _ = crate::packed::unpack(&other);
        }
        press(&mut s, KEY_HOME);
        s.key(key(KEY_RIGHT, MOD_SHIFT));
        sheets(&mut s, 100, 50);
    }
}
