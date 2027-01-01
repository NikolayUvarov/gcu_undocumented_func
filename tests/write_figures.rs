//! What a file has drawn on the pages of the screen (000-APP-0406), for tests/write_screen_host.rs: its dots, the words and the pictures in
//! it (000-APP-0407), what a press takes, and what is kept of it.
use super::*;
use crate::desk::figures;
use crate::figure::{Figure, Inner, Inside, Line, Part, Step, Tint, Words, POINT};
use crate::pictured::saved;
use crate::pose::Pose;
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
    Figure { wide: 60 * POINT, high: 30 * POINT, lower: 0, site, parts, inner: Vec::new(), whole: true }
}
/// A box with these words, as those in shapes are kept.
fn boxed(text: &str, braces: &str) -> (Rc<Document>, u32) {
    let (document, _) = files::read(format!("---\nwrite: 2\n---\n\nIt[^box-1]{{align=right width=60mm lines=none room=1.3,2.5,1.3,2.5mm{braces}}}\n\n[^box-1]: {text}\n").as_bytes()).unwrap();
    let id = document.things.iter().position(|thing| matches!(thing, Thing::Box(_))).unwrap() as u32 + 1;
    (Rc::new(document), id)
}
/// Of 200 by 100 points, with words in it, whose place is in points.
fn worded(text: &str, braces: &str, place: [i32; 4], turn: u16, long: bool, ground: Option<[u8; 3]>) -> Figure {
    let (of, id) = boxed(text, braces);
    let parts = vec![Part { steps: through(&[(0, 0), (200, 0), (200, 100), (0, 100)], true), ground: ground.map(Tint::whole), line: None }];
    Figure { wide: 200 * POINT, high: 100 * POINT, lower: 0, site: None, parts, inner: vec![Inner { after: 1, what: Inside::Words(Words { of, id, place: place.map(|n| n * POINT), turn, long, ground }) }], whole: true }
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
    let drawn = |figure: &Figure, scale: f64| { let mut dots = vec![WHITE; 100 * 60]; figures::draw(&mut faces::Dots { dots: &mut dots, width: 100, height: 60 }, &figure.parts, (10, 10), scale / f64::from(POINT), &|own| ink(own)); dots };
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
    for place in [(-1000, -1000), (90, 50), (5000, 0), (-30, 40)] { let mut dots = vec![WHITE; 100 * 60]; figures::draw(&mut faces::Dots { dots: &mut dots, width: 100, height: 60 }, &sample(None).parts, place, 7.0 / f64::from(POINT), &|own| ink(own)); }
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

/// One that is among the words has its foot on their line, or so far below or above it as the file says; the line has room for both.
#[test]
fn a_figure_is_as_far_down_as_it_says() {
    let of = |lower: i32| {
        let mut s = with("none @ of", Figure { lower: lower * POINT, ..sample(None) });
        press(&mut s, KEY_END);
        let (dots, wide, _) = sheets(&mut s, 100, 50);
        let [left, top, _, low, _] = spread(&dots, wide, |dot| dot == ink(BLUE)).unwrap();
        // The letters before it, all of which stand on the line.
        let words: Vec<u32> = dots.chunks(wide).flat_map(|row| row[left - 40..left - 4].to_vec()).collect();
        let [_, high, _, line, _] = spread(&words, 36, |dot| (dot >> 8 & 0xFF) < 0x80).unwrap();
        // The line around it is two dots thick on each side.
        (low as i32 - 2 - line as i32, top.min(high))
    };
    let (foot, top) = of(0);
    assert!(foot.abs() <= 1, "{foot}");
    for lower in [9, 24, 30, -6, -12] {
        let (now, first) = of(lower);
        assert!((now - foot - lower * 4 / 3).abs() <= 1, "{lower}: {now} {foot}");
        assert!(first.abs_diff(top) <= 3, "{lower}: {first} {top}");
    }
}

/// Where dots of a colour are among those of a page: the least and the most of both ways, and how many there are.
fn spread(dots: &[u32], wide: usize, of: impl Fn(u32) -> bool) -> Option<[usize; 5]> {
    let on: Vec<(usize, usize)> = (0..dots.len()).filter(|at| of(dots[*at])).map(|at| (at % wide, at / wide)).collect();
    Some([on.iter().map(|at| at.0).min()?, on.iter().map(|at| at.1).min()?, on.iter().map(|at| at.0).max()?, on.iter().map(|at| at.1).max()?, on.len()])
}

/// Words in a shape are where the file has them, turned as it says, and as large as their shape has room for.
#[test]
fn words_in_a_figure_are_on_its_page() {
    // Where the ground is, and where the words are in it, in points.
    let of = |figure: Figure| {
        let mut s = with("@ end", figure);
            press(&mut s, KEY_END);
        let (dots, wide, _) = sheets(&mut s, 100, 50);
        let [left, top, right, low, _] = spread(&dots, wide, |dot| dot == ink(RED)).unwrap();
        assert!((right - left).abs_diff(266) < 3 && (low - top).abs_diff(133) < 3, "{left} {top} {right} {low}");
        // They are white on this ground, which is a dark one.
        let inside: Vec<u32> = (top..=low).flat_map(|y| dots[y * wide + left..=y * wide + right].to_vec()).collect();
        let [a, b, c, d, count] = spread(&inside, right - left + 1, |dot| dot >> 8 & 0xFF > 0x80)?;
        Some(([a, b, c, d].map(|n| n * 3 / 4), count))
    };
    let plain = of(worded("Word", "", [50, 40, 100, 20], 0, false, Some(RED))).unwrap();
    let ([left, top, right, low], count) = plain;
    // The room within a box is a tenth of an inch at its sides, half of that above.
    assert!((56..60).contains(&left) && (43..50).contains(&top) && right < 95 && low < 60 && count > 60, "{plain:?}");
    // Around the middle of their place, which is that of the figure too: a quarter, a half and any part of a turn.
    let near = |a: [usize; 4], b: [usize; 4]| a.iter().zip(b).all(|(a, b)| a.abs_diff(b) <= 2);
    let turned = |turn: u16| of(worded("Word", "", [50, 40, 100, 20], turn, false, Some(RED))).unwrap();
    assert!(near(turned(1800).0, [200 - right, 100 - low, 200 - left, 100 - top]), "{:?} {plain:?}", turned(1800));
    assert!(near(turned(900).0, [100 - (low - 50), left - 50, 100 - top + 50, right - 50]), "{:?} {plain:?}", turned(900));
    let (at, dots) = turned(300);
    assert!(at[2] - at[0] < right - left + 4 && at[3] - at[1] > low - top + 8 && dots * 2 > count, "{at:?} {dots} {plain:?}");
    // From the lower edge up, and in the middle.
    assert!(of(worded("Word", " stands=bottom", [50, 0, 100, 100], 0, false, Some(RED))).unwrap().0[1] > 78);
    assert!((40..50).contains(&of(worded("Word", " stands=middle", [50, 0, 100, 100], 0, false, Some(RED))).unwrap().0[1]));
    // More than its place has room for is made smaller; what does not fit as small as that is there all the same.
    let many = of(worded(&"words of it ".repeat(6), "", [50, 20, 100, 60], 0, false, Some(RED))).unwrap();
    assert!(many.0[1] >= 20 && many.0[3] <= 80, "{many:?}");
    assert!(of(worded(&"words of it ".repeat(30), "", [50, 20, 100, 60], 0, false, Some(RED))).unwrap().0[3] > 80);
    // A line that is as long as its words are goes beyond its place.
    let one = of(worded("words of a line", "", [90, 40, 30, 20], 0, true, Some(RED))).unwrap();
    assert!(one.0[2] > 150 && one.0[3] < 62, "{one:?}");
    // They are black on a light ground, and are drawn before what follows them.
    const LIGHT: [u8; 3] = [0xF0, 0xF0, 0x80];
    let black = |figure: Figure| { let mut s = with("@ end", figure);
            press(&mut s, KEY_END); let (dots, wide, _) = sheets(&mut s, 100, 50); let [left, top, right, low, _] = spread(&dots, wide, |dot| dot == ink(LIGHT)).unwrap(); (top..low).flat_map(|y| (left..right).map(move |x| (x, y))).filter(|(x, y)| dots[y * wide + x] >> 8 & 0xFF < 0x60).count() };
    let mut light = worded("Word", "", [50, 40, 100, 20], 0, false, Some(LIGHT));
    assert!(black(light.clone()) > 40);
    light.parts.push(light.parts[0].clone());
    assert_eq!(black(light), 0);
}

/// Pictures in a shape: between its parts, cut and turned.
#[test]
fn pictures_in_a_figure_are_on_its_page() {
    let of = |pose: Pose, after: usize, from: &str| {
        let parts = vec![Part { steps: through(&[(0, 0), (200, 0), (200, 100), (0, 100)], true), ground: Some(Tint::whole(RED)), line: None }];
        let figure = Figure { wide: 200 * POINT, high: 100 * POINT, lower: 0, site: None, parts, inner: vec![Inner { after, what: Inside::Picture { from: from.into(), place: [80, 40, 40, 20].map(|n| n * POINT), pose } }], whole: true };
        let mut s = with("@ end", figure);
            press(&mut s, KEY_END);
        (s.load, s.root) = (|path: &str, most: usize| if path.ends_with("a cat.png") { Some(CAT[..CAT.len().min(most)].to_vec()) } else { None }, "ram:".into());
        let (dots, wide, _) = sheets(&mut s, 100, 50);
        let [left, top, right, low, _] = spread(&dots, wide, |dot| dot == ink(RED)).unwrap();
        let inside: Vec<u32> = (top..=low).flat_map(|y| dots[y * wide + left..=y * wide + right].to_vec()).collect();
        spread(&inside, right - left + 1, |dot| dot != ink(RED)).map(|[a, b, c, d, count]| ([a, b, c, d].map(|n| (n * 3 + 2) / 4), count))
    };
    let near = |got: Option<([usize; 4], usize)>, is: [usize; 4]| assert!(got.is_some_and(|(at, _)| at.iter().zip(is).all(|(a, b)| a.abs_diff(b) <= 1)), "{got:?} {is:?}");
    near(of(Pose::default(), 1, "a cat.png"), [80, 40, 120, 60]);
    near(of(Pose { turn: 900, ..Pose::default() }, 1, "a cat.png"), [90, 30, 110, 70]);
    // One that is not there is a grey place; one behind the ground is not seen.
    near(of(Pose::default(), 1, "none.png"), [80, 40, 120, 60]);
    assert_eq!(of(Pose::default(), 0, "a cat.png"), None);
}

/// A press takes it where something of it is, and nothing makes it larger, moves it or asks what it is to be; it goes with a key.
#[test]
fn a_figure_is_taken_by_a_press() {
    let site = Some(Site { across: Across::At(300), down: Down::Lower(200), wrap: Wrap::Over });
    let level = Figure { wide: 60 * POINT, high: 0, lower: 0, site, parts: vec![Part { steps: through(&[(0, 0), (60, 0)], false), ground: None, line: line(BLUE, 1) }], inner: Vec::new(), whole: true };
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
        let parts: Vec<Part> = (0..dice.roll(5)).map(|_| Part {
            steps: core::iter::once(Step::Move(point(&mut dice))).chain((0..dice.roll(8)).map(|_| match dice.roll(4) { 0 => Step::Move(point(&mut dice)), 1 => Step::Close, 2 => { let ([a, b], [c, d], [x, y]) = (point(&mut dice), point(&mut dice), point(&mut dice)); Step::Curve([a, b, c, d, x, y]) } _ => Step::Line(point(&mut dice)) }).collect::<Vec<_>>()).collect(),
            ground: (dice.roll(2) == 0).then(|| tint(&mut dice)),
            line: (dice.roll(2) == 0).then(|| Line { tint: tint(&mut dice), thick: dice.roll(9000) as i32, dash: dice.roll(11) as u8, round: dice.roll(2) == 0, sharp: dice.roll(2) == 0 }),
        }).collect();
        // Words of one document or of another one, and pictures, before or behind any of its parts.
        let texts = ["one", "**Two** words\n\n    - and an item", ""].map(|text| boxed(text, ""));
        let mut places: Vec<usize> = (0..dice.roll(4)).map(|_| dice.roll(parts.len() + 1)).collect();
        places.sort();
        let inner = places.into_iter().map(|after| {
            let ([x, y], [a, b]) = (point(&mut dice), point(&mut dice));
            let place = [x, y, a.abs() + 1, b.abs() + 1];
            let turn = *dice.one(&[0, 0, 900, 1234, 3599]);
            Inner { after, what: if dice.roll(3) == 0 { Inside::Picture { from: "a cat.png".into(), place, pose: Pose { cut: [0, 100, 0, 250], mirrored: dice.roll(2) == 0, turn, ..Pose::default() } } } else {
                let (of, id) = dice.one(&texts).clone();
                Inside::Words(Words { of, id, place, turn, long: dice.roll(2) == 0, ground: (dice.roll(2) == 0).then_some(BLUE) })
            } }
        }).collect();
        let site = *dice.one(&[None, Some(Site::LEFT), Some(Site { across: Across::At(-40), down: Down::Sheet(300), wrap: Wrap::Behind }), Some(Site { across: Across::Right, down: Down::Lower(77), wrap: Wrap::Both })]);
        let figure = Figure { wide: dice.roll(300_000) as i32, high: dice.roll(300_000) as i32, lower: 0, site, parts, inner, whole: dice.roll(2) == 0 };
        let figure = Figure { lower: if figure.high > 0 { dice.roll(2 * figure.high as usize) as i32 - figure.high } else { 0 }, ..figure };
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

/// The pictures of a web page that is made of a document: each the PNG, its tag without that, and what stands around it.
fn on_page(s: &mut Screen) -> Vec<(Vec<u8>, String, String)> {
    let page = String::from_utf8(saved(s, "a.html")).unwrap();
    let mut out = Vec::new();
    let mut before = page.split("</head>").nth(1).unwrap();
    while let Some((first, rest)) = before.split_once("<img src=\"data:image/png;base64,") {
        let (data, rest) = rest.split_once('"').unwrap();
        let (tag, after) = rest.split_once("/>").unwrap();
        let around = first.rfind("<span").filter(|&at| !first[at..].contains("</span>")).map_or("", |_| &first[first.rfind("<p").unwrap()..]);
        out.push((mime::base64_decode(data.as_bytes()).unwrap(), tag.to_string(), around.to_string()));
        before = after;
    }
    out
}
/// Its dots on a ground of this colour, and how many there are in a row.
fn dots_of(data: &[u8], under: u32) -> (Vec<u32>, usize) {
    let mut dots = Vec::new();
    let size = png::decode(data, under, 4096, &mut |_, row| dots.extend_from_slice(row)).unwrap();
    assert_eq!(dots.len(), size.0 * size.1);
    (dots, size.0)
}

/// A figure is a picture in a web page, clear where nothing is drawn, with its line beyond its edges.
#[test]
fn a_figure_is_in_a_web_page() {
    let mut s = with("Here @ it is.", Figure { lower: 12 * POINT, ..sample(None) });
    let [(data, tag, around)] = &on_page(&mut s)[..] else { panic!("one picture") };
    // It is 80 by 40 dots on the page, seven and a half times as fine here, and the half of its line of three points is beyond it.
    for under in [0xFF_FFFF, 0x12_3456] {
        let (dots, w) = dots_of(data, under);
        assert_eq!((w, dots.len() / w), (630, 330));
        let at = |x: usize, y: usize| dots[y * w + x];
        assert_eq!([at(0, 0), at(29, 100), at(31, 100), at(313, 200), at(316, 200), at(598, 200), at(601, 200), at(629, 329)], [ink(BLUE), ink(BLUE), ink(RED), ink(RED), under, under, ink(BLUE), ink(BLUE)]);
    }
    assert!(around.ends_with("<span style=\"display:inline-block;width:80px;aspect-ratio:80/40;vertical-align:-16px;max-width:100%;position:relative\">"), "{around}");
    assert!(tag.contains("style=\"position:absolute;max-width:none;width:105%;height:110%;left:-2.5%;top:-5%\" data-write=\"width=13%\""), "{tag}");
    // With nothing beyond its edges it has no place around it.
    let mut plain = sample(None);
    plain.parts.pop();
    let [(data, tag, around)] = &on_page(&mut with("Here @ it is.", plain))[..] else { panic!("one picture") };
    assert_eq!((dots_of(data, 0).1, around.as_str()), (600, ""));
    assert!(tag.contains("alt=\"\" style=\"width:80px;aspect-ratio:80/40\""), "{tag}");
}

/// Where it stands beside, over or behind the words is told in the page, and is so when that is read again.
#[test]
fn a_figure_of_a_web_page_stands_where_it_did() {
    // One whose place is measured from the sheet's edge, 40 mm below it, is 20 below the first line of an A4 sheet with such a margin.
    let places = [
        (Site::RIGHT, "<p>", "aspect-ratio:80/40;float:right;margin:0 0 4pt 9pt;max-width:100%;position:relative\">"),
        (Site { across: Across::At(300), down: Down::Lower(50), wrap: Wrap::Over }, "<p style=\"position:relative\">", "aspect-ratio:80/40;max-width:none;position:absolute;left:30mm;top:5mm\">"),
        (Site { across: Across::Middle, down: Down::Sheet(400), wrap: Wrap::Behind }, "<p style=\"position:relative\">", "aspect-ratio:80/40;max-width:none;position:absolute;left:50%;transform:translateX(-50%);top:75.59px;z-index:-1\">"),
    ];
    for (site, paragraph, style) in places {
        let mut s = with("@It is there.", sample(Some(site)));
        let page = String::from_utf8(saved(&mut s, "a.html")).unwrap();
        let [(data, tag, around)] = &on_page(&mut s)[..] else { panic!("one picture") };
        assert!(around.starts_with(paragraph) && around.ends_with(style), "{around}");
        // 84 dots of 624 are 13 hundredths of the text.
        assert!(tag.contains(" data-write=\"") && tag.contains("width=13%"), "{tag}");
        let (document, _) = files::read(page.as_bytes()).unwrap();
        let Some(Thing::Image { from, site: read, width, .. }) = document.things.iter().find(|thing| matches!(thing, Thing::Image { .. })) else { panic!("{:?}", document.things) };
        assert_eq!((*read, *width, document.source.picture(from, usize::MAX).as_ref() == Some(data)), (Some(site), 13, true));
        assert!(!page.contains("body{padding-top"));
        // Alone in its paragraph it leaves a line there, as on the pages, which is no line of the text when it is read again.
        let page = String::from_utf8(saved(&mut with("@\n\nNext.", sample(Some(site))), "a.html")).unwrap();
        assert!(page.contains("</span><br /></p>"), "{}", &page[page.len() - 400..]);
        let texts = |document: &Document| document.paragraphs.iter().map(|paragraph| paragraph.text().to_string()).collect::<Vec<_>>();
        assert_eq!(texts(&files::read(page.as_bytes()).unwrap().0), [OBJECT.to_string(), "Next.".into()]);
    }
}

/// One that reaches into the margin above the text has room in the page, which has no such margin.
#[test]
fn a_figure_above_the_text_has_room_in_a_web_page() {
    for (down, wrap, room) in [(Down::Sheet(50), Wrap::Over, Some("56.69")), (Down::Lower(-100), Wrap::Behind, Some("37.79")), (Down::Lower(-100), Wrap::Both, None)] {
        let page = String::from_utf8(saved(&mut with("@Here.", sample(Some(Site { across: Across::Left, down, wrap }))), "a.html")).unwrap();
        let found = page.split_once("body{padding-top:").map(|(_, rest)| rest.split_once("px}</style>").unwrap().0);
        assert_eq!(found, room);
        assert_eq!(files::read(page.as_bytes()).unwrap().0.paragraphs[0].text(), format!("{OBJECT}Here."));
    }
}

/// Words in a figure are seen in its picture, and told to who does not see it; grounds that let something through still do.
#[test]
fn words_and_clear_grounds_of_a_figure_are_in_a_web_page() {
    let mut figure = worded("Anchor", "", [20, 20, 160, 60], 0, false, None);
    figure.parts[0].ground = Some(Tint { ink: RED, there: 128 });
    let mut s = with("@ stands.", figure);
    for thing in &mut s.editor.document.things { if let Thing::Kept(kept) = thing { kept.words = "An \"anchor\"".into(); } }
    let [(data, tag, _)] = &on_page(&mut s)[..] else { panic!("one picture") };
    assert!(tag.contains("alt=\"An &quot;anchor&quot;\""), "{tag}");
    let (light, w) = dots_of(data, 0xFF_FFFF);
    let (dark, _) = dots_of(data, 0);
    let near = |dot: u32, wanted: [i32; 3]| (0..3).all(|n| ((dot >> (16 - 8 * n) & 255) as i32 - wanted[n as usize]).abs() <= 3);
    assert!(near(light[5 * w + 5], [0xF0, 0x88, 0x88]) && near(dark[5 * w + 5], [0x70, 8, 8]), "{:06x} {:06x}", light[5 * w + 5], dark[5 * w + 5]);
    // The letters are the same on both.
    let letters = light.iter().zip(&dark).enumerate().filter(|(_, (a, b))| near(**a, [0; 3]) && near(**b, [0; 3])).map(|(nth, _)| (nth % w, nth / w)).collect::<Vec<_>>();
    let scale = w as f64 / 200.0;
    assert!(letters.len() > 300 && letters.iter().all(|&(x, y)| (20.0..180.0).contains(&(x as f64 / scale)) && (20.0..80.0).contains(&(y as f64 / scale))), "{}", letters.len());
}

/// What a web page has not of things that are kept is told before it is written.
#[test]
fn a_web_page_says_what_it_has_not_of_figures() {
    let mut whole = with("@ stands.", sample(None));
    assert_ne!(named(&mut whole, "a.html"), Outcome::Redraw);
    let mut part = with("@ stands.", Figure { whole: false, ..sample(None) });
    assert_eq!(named(&mut part, "a.html"), Outcome::Redraw);
    has(&mut part, "shapes");
    let mut none = with("@ stands.", sample(None));
    for thing in &mut none.editor.document.things { if let Thing::Kept(kept) = thing { (kept.what, kept.drawn) = ("formula".into(), None); } }
    assert_eq!(named(&mut none, "a.html"), Outcome::Redraw);
    has(&mut none, "formulas");
}
