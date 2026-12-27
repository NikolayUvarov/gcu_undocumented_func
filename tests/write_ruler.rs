//! The ruler above the pages, and lines of tables that the mouse moves (258-APP-0360), for tests/write_screen_host.rs.
use super::*;
use crate::desk::ruler::{Grip, HIGH};
use crate::doc::Spread;
use crate::pages::long;
use crate::styles::Says;

const SIZE: (usize, usize) = (120, 40);

pub fn pages(text: &str) -> Screen {
    let mut s = open(text);
    (s.canvas, s.window) = (true, true);
    sheets(&mut s, SIZE.0, SIZE.1);
    s
}
/// Where something is: on the ruler, or on the pages.
pub fn on_ruler(s: &mut Screen, grip: Grip) -> Option<(usize, usize)> {
    let (left, top, wide, _) = s.area_dots();
    let desk = s.desk.as_mut().unwrap();
    // The middle of the dots that take it.
    let y = if matches!(grip, Grip::First | Grip::Stop(_)) { 3 } else { HIGH as i32 - 3 };
    let all: Vec<i32> = (0..wide as i32).filter(|&x| desk.grip(&s.editor, x, y).is_some_and(|pull| pull.grip == grip)).collect();
    all.get(all.len() / 2).map(|&x| (left + x as usize, top + y as usize))
}
fn on_page(s: &mut Screen, grip: Grip, near: usize) -> Option<(usize, usize)> {
    let (left, top, wide, high) = s.area_dots();
    let desk = s.desk.as_mut().unwrap();
    let y = (near as i32..high as i32 - HIGH as i32).step_by(3).find(|&y| (0..wide as i32).any(|x| desk.edge_at(&s.editor, x, y).is_some_and(|pull| pull.grip == grip)))?;
    let all: Vec<i32> = (0..wide as i32).filter(|&x| desk.edge_at(&s.editor, x, y).is_some_and(|pull| pull.grip == grip)).collect();
    Some((left + all[all.len() / 2] as usize, top + HIGH + y as usize))
}
pub fn down(s: &mut Screen, (x, y): (usize, usize)) -> Outcome { s.pointer_dot((x, y), POINTER_LEFT, 0, 0) }
pub fn up(s: &mut Screen, (x, y): (usize, usize)) -> Outcome { s.pointer_dot((x, y), 0, 0, 0) }
/// Moves it by so many dots; what is said on the way.
pub fn drag(s: &mut Screen, from: (usize, usize), by: i32) -> String {
    down(s, from);
    let to = ((from.0 as i32 + by) as usize, from.1);
    down(s, to);
    let said = s.status().split("SAID=").nth(1).unwrap_or("").to_string();
    up(s, to);
    sheets(s, SIZE.0, SIZE.1);
    said
}
pub fn ruled(s: &mut Screen, grip: Grip, by: i32) -> String { let at = on_ruler(s, grip).unwrap_or_else(|| panic!("no {grip:?}")); drag(s, at, by) }
fn own(s: &Screen, nth: usize) -> Says { s.editor.document.paragraphs[nth].own }
pub fn go(s: &mut Screen, paragraph: usize) { s.editor.go(Place { paragraph, at: 0 }, false); sheets(s, SIZE.0, SIZE.1); }
fn spread(s: &Screen, nth: usize) -> Spread { s.editor.spread(nth).unwrap().0 }

#[test]
fn indents_are_moved_on_it() {
    let mut s = pages("Some words of a text that is as long as two lines of a page are, so that the first one of them and the others are seen beside one another.\n\nmore\n");
    assert!(s.status().contains("ZOOM=100 "), "{}", s.status());
    // 10 mm are 37.8 dots; what is moved goes to whole millimetres.
    assert_eq!(ruled(&mut s, Grip::Left, 38), "In from the left: 10 mm");
    assert_eq!((own(&s, 0), own(&s, 1)), (Says { left: Some(100), ..Says::default() }, Says::default()));
    assert!(s.status().contains("SAID=In from the left: 10 mm") && s.editor.steps().0 == 1, "{}", s.status());
    // The first line goes with the others, and by itself.
    assert_eq!(ruled(&mut s, Grip::First, -20), "The first line: 5 mm less far in");
    assert_eq!(ruled(&mut s, Grip::Right, -76), "In from the right: 20 mm");
    assert_eq!(own(&s, 0), Says { left: Some(100), right: Some(200), first: Some(-50), ..Says::default() });
    assert!(s.status().contains(", in 10, 20, -5 "), "{}", s.status());
    // Not out of the room there is.
    assert_eq!(ruled(&mut s, Grip::First, -200), "The first line: 10 mm less far in");
    assert_eq!(ruled(&mut s, Grip::Left, -300), "In from the left: 0 mm");
    assert_eq!(ruled(&mut s, Grip::Right, 300), "In from the right: 0 mm");
    assert_eq!(ruled(&mut s, Grip::First, 1), "", "a hand that only presses moves a little");
    press(&mut s, KEY_ESC);
    // All of the paragraphs selected, as one step.
    s.key(letter('a', MOD_CTRL));
    s.key(letter('a', MOD_CTRL));
    let steps = s.editor.steps().0;
    ruled(&mut s, Grip::Left, 57);
    assert_eq!((own(&s, 0).left, own(&s, 1).left, s.editor.steps().0), (Some(150), Some(150), steps + 1));
    // It is told that it is no recorded change.
    s.editor.record(true).unwrap();
    ruled(&mut s, Grip::Left, 38);
    assert!(s.status().contains("SAID=Not recorded as a change. In from the left: 25 mm"), "{}", s.status());
    while s.editor.steps().0 > steps + 1 { s.key(letter('u', MOD_CTRL)); }
    // With Shift by tenths of a millimetre.
    go(&mut s, 1);
    s.modifiers = MOD_SHIFT;
    assert_eq!(ruled(&mut s, Grip::Left, 5), "In from the left: 16.3 mm");
    s.modifiers = 0;
    // A key gives it up.
    let at = on_ruler(&mut s, Grip::Left).unwrap();
    down(&mut s, at);
    down(&mut s, (at.0 + 60, at.1));
    press(&mut s, KEY_ESC);
    up(&mut s, (at.0 + 60, at.1));
    assert_eq!(own(&s, 1).left, Some(163));
    // Back where it was nothing is done.
    let steps = s.editor.steps().0;
    down(&mut s, at);
    down(&mut s, (at.0 + 60, at.1));
    down(&mut s, at);
    up(&mut s, at);
    assert_eq!(s.editor.steps().0, steps, "{}", s.status());
}

#[test]
fn a_press_on_it_asks_for_the_numbers() {
    let mut s = pages("one\n\n| a | b |\n|---|---|\n| c | d |\n");
    for (paragraph, grip, title) in [(0, Grip::Left, "Room, lines and indents here"), (0, Grip::Margin(false), "The paper"), (1, Grip::Edge(1), "The table's columns, and where it stands")] {
        go(&mut s, paragraph);
        let at = on_ruler(&mut s, grip).unwrap();
        down(&mut s, at);
        up(&mut s, at);
        assert!(s.status().contains("DIALOG=FORM"), "{grip:?}: {}", s.status());
        let rows = draw(&mut s, SIZE.0, SIZE.1).0.join("\n");
        assert!(rows.contains(title), "{rows}");
        press(&mut s, KEY_ESC);
        sheets(&mut s, SIZE.0, SIZE.1);
    }
    // Where nothing can be taken nothing happens, and the cursor stays.
    let (left, top, ..) = s.area_dots();
    let cursor = s.editor.cursor();
    down(&mut s, (left + 2, top + 8));
    up(&mut s, (left + 2, top + 8));
    assert!(s.editor.cursor() == cursor && !s.status().contains("DIALOG") && !s.editor.modified(), "{}", s.status());
}

#[test]
fn margins_are_moved_on_it() {
    let mut s = pages("one\n");
    assert_eq!(ruled(&mut s, Grip::Margin(false), 38), "The margin at the left: 35 mm");
    assert_eq!(ruled(&mut s, Grip::Margin(true), -19), "The margin at the right: 25 mm");
    assert_eq!(s.editor.document.paper.margins, [200, 250, 200, 350]);
    assert_eq!(s.editor.steps().0, 2);
    // An inch of text is left.
    assert_eq!(ruled(&mut s, Grip::Margin(false), 700), "The margin at the left: 159.6 mm");
    s.key(letter('u', MOD_CTRL));
    s.key(letter('u', MOD_CTRL));
    s.key(letter('u', MOD_CTRL));
    assert!(!s.editor.modified() && s.editor.document.paper == Default::default());
}

const TABLE: &str = "one\n\n| a few words here | some more of them there | and a third column |\n|---|---|---|\n| d | e | f |\n\ntwo\n";

#[test]
fn lines_of_a_table_are_moved() {
    let mut s = pages(TABLE);
    // On the page itself, of a table the cursor is not in; before that its columns were as wide as their words need.
    assert_eq!(spread(&s, 1), Spread::default());
    let wide = |s: &mut Screen| { let (x, y) = (on_page(s, Grip::Edge(0), 0).unwrap(), on_page(s, Grip::Edge(3), 0).unwrap()); y.0 - x.0 };
    let before = wide(&mut s);
    let at = on_page(&mut s, Grip::Edge(1), 0).unwrap();
    let said = drag(&mut s, at, 80);
    let first = spread(&s, 1);
    assert!(said.starts_with("Column 1: ") && said.contains(" mm, column 2: "), "{said}");
    assert!(first.columns.len() == 3 && first.columns[0] % 10 == 0 && (400..=700).contains(&first.columns[0]) && !first.part, "{first:?}");
    assert_eq!((wide(&mut s).abs_diff(before) < 3, s.editor.cursor(), s.editor.steps().0), (true, Place { paragraph: 0, at: 0 }, 1));
    // The last one makes the table wider, the first one moves its left edge.
    go(&mut s, 2);
    ruled(&mut s, Grip::Edge(3), 200);
    let second = spread(&s, 1);
    assert_eq!((&second.columns[..2], second.columns[2] % 10), (&first.columns[..2], 0));
    assert!((480..=580).contains(&second.columns[2].abs_diff(first.columns[2])), "{second:?}");
    let said = ruled(&mut s, Grip::Edge(0), 38);
    assert!(said.ends_with(", in from the left: 10 mm"), "{said}");
    assert_eq!(spread(&s, 1), Spread { indent: 100, columns: vec![second.columns[0] - 100, second.columns[1], second.columns[2]], ..Spread::default() });
    // No column goes to nothing, and none over the paper's edge.
    let said = ruled(&mut s, Grip::Edge(1), -600);
    assert!(said.starts_with("Column 1: 4 mm, "), "{said}");
    ruled(&mut s, Grip::Edge(3), 600);
    let all = spread(&s, 1);
    assert_eq!((all.whole() as i32 + 100 + 250 - 2050).abs() <= 10, true, "{all:?}");
    // A press beside a line puts the cursor.
    let at = on_page(&mut s, Grip::Edge(2), 0).unwrap();
    let steps = s.editor.steps().0;
    down(&mut s, at);
    up(&mut s, at);
    assert_eq!((s.editor.cursor().paragraph == 2 || s.editor.cursor().paragraph == 3, s.editor.steps().0, s.status().contains("DIALOG")), (true, steps, false), "{}", s.status());
}

#[test]
fn tables_in_parts_in_the_middle_and_at_the_right() {
    // In parts of the width there is the numbers stay parts.
    let mut s = pages(&format!("---\nwrite: 2\n---\n\n{}", TABLE.replace("| a few", "{columns=20,30,50%}\n| a few")));
    assert_eq!(spread(&s, 1), Spread { columns: vec![200, 300, 500], part: true, ..Spread::default() });
    go(&mut s, 1);
    // The text is 165 mm wide: 62.4 dots are a tenth.
    assert_eq!(ruled(&mut s, Grip::Edge(1), 63), "Column 1: 30 %, column 2: 20 %");
    assert_eq!(ruled(&mut s, Grip::Edge(3), -125), "Column 3: 30 %, the table: 80 %");
    assert_eq!(spread(&s, 1), Spread { columns: vec![300, 200, 300], part: true, ..Spread::default() });
    // In the middle both sides go.
    let mut s = pages(&format!("---\nwrite: 2\n---\n\n{}", TABLE.replace("| a few", "{align=center columns=30,30,30mm}\n| a few")));
    go(&mut s, 1);
    assert_eq!(ruled(&mut s, Grip::Edge(3), 38), "Column 3: 50 mm, the table: 110 mm");
    assert_eq!(ruled(&mut s, Grip::Edge(0), 19), "Column 1: 20 mm, in from the left: 0 mm");
    // One at the right has no right line that could be moved.
    let mut s = pages(&format!("---\nwrite: 2\n---\n\n{}", TABLE.replace("| a few", "{align=right columns=30,30,30mm}\n| a few")));
    go(&mut s, 1);
    assert_eq!((on_ruler(&mut s, Grip::Edge(3)), on_page(&mut s, Grip::Edge(3), 0)), (None, None));
    ruled(&mut s, Grip::Edge(0), -38);
    assert_eq!(spread(&s, 1), Spread { columns: vec![400, 300, 300], align: Align::Right, ..Spread::default() });
}

fn all_said(s: &Screen) -> String { let document = &s.editor.document; (0..document.paragraphs.len()).map(|nth| random::said(document, nth) + "\n").collect::<String>() + &format!("{:?}", document.paper) }

/// Whatever is moved is afterwards where it was shown, and undone it is the document before.
#[test]
fn what_is_moved_is_where_it_was_shown() {
    let rounds = std::env::var("MIND_ROUNDS").ok().and_then(|n| n.parse().ok()).unwrap_or(300);
    let first: u64 = std::env::var("MIND_SEED").ok().and_then(|n| n.parse().ok()).unwrap_or(1);
    let (mut moved, mut kinds) = (0, std::collections::BTreeMap::new());
    for seed in first..first + rounds {
        let mut dice = random::Dice(seed ^ 0x5A5A_0360);
        let document = random::any(seed);
        let mut s = Screen::new(document);
        (s.canvas, s.window) = (true, true);
        s.settings.pages = Some(true);
        sheets(&mut s, SIZE.0, SIZE.1);
        for _ in 0..3 {
            let paragraph = dice.roll(s.editor.document.paragraphs.len());
            go(&mut s, paragraph);
            let desk = s.desk.as_mut().unwrap();
            let marks = desk.marks(&s.editor);
            let all = marks.grips();
            let (grip, _) = all[dice.roll(all.len())];
            // Some are over others: those are not taken here.
            let Some(at) = on_ruler(&mut s, grip) else { continue };
            let by = dice.roll(400) as i32 - 200;
            let was = all_said(&s);
            let steps = s.editor.steps().0;
            down(&mut s, at);
            let to = ((at.0 as i32 + by).max(0) as usize, at.1);
            down(&mut s, to);
            let guide = s.desk.as_ref().unwrap().guide;
            up(&mut s, to);
            sheets(&mut s, SIZE.0, SIZE.1);
            if s.status().contains("DIALOG=") { press(&mut s, KEY_ESC); continue; }
            if s.editor.steps().0 == steps { continue; }
            moved += 1;
            *kinds.entry(match grip { Grip::Edge(_) => "edge".to_string(), Grip::Stop(_) => "stop".into(), Grip::Margin(_) => "margin".into(), other => format!("{other:?}") }).or_insert(0) += 1;
            let after = s.desk.as_mut().unwrap().marks(&s.editor);
            let shown = guide.unwrap().x;
            // A stop is known by where it is, so it has another name now.
            let now = after.grips().into_iter().filter(|one| match grip { Grip::Stop(_) => matches!(one.0, Grip::Stop(_)), _ => one.0 == grip }).map(|one| one.1).min_by_key(|x| (x - shown).abs());
            // A narrow place has its own ways, a cell grows with its words, and a table that is too wide for its place is made
            // narrower; else it is so, but for tenths of a millimetre.
            // Columns that are as wide as their words go with a stop, and so does a table in the middle or at the right.
            let went: Vec<i32> = match (&marks.columns, &after.columns) { (Some(was), Some(now)) if matches!(grip, Grip::Stop(_)) => was.edges.iter().zip(&now.edges).map(|(was, now)| now - was).collect(), _ => Vec::new() };
            let narrow = matches!(grip, Grip::Left | Grip::Right | Grip::First) && (marks.columns.is_some() || marks.stand.is_none_or(|stand| stand.wide < long(600)));
            let cell = marks.columns.as_ref().is_some_and(|columns| columns.depth > 0 && s.editor.document.paragraphs[columns.first].within[..columns.depth].iter().any(|frame| matches!(frame, Frame::Cell(_))));
            // One in the middle or at the right that is wider than there is room stands elsewhere once it is narrower.
            let wide = marks.table != Align::Own && marks.columns.as_ref().is_some_and(|columns| columns.edges[0] - columns.room[0] < 2 || columns.room[1] - columns.edges[columns.edges.len() - 1] < 2);
            // What of a head or a foot has no room any more is not seen.
            let gone = now.is_none() && ends::of(&s.editor.document.paragraphs[paragraph]).is_some();
            // One that a narrower column has no room for is not seen.
            let narrower = now.is_none() && went.iter().any(|went| *went != 0);
            if !narrow && !cell && !wide && !narrower && !gone { assert!(now.is_some_and(|now| went.iter().chain(&[0]).any(|went| (now - shown - went).abs() <= long(6))), "seed {seed}: {grip:?} by {by}: shown at {shown}, is at {now:?}, {:?}, {:?}, {:?}\n{was}\n{}", marks.columns, after.columns, marks.table, all_said(&s)); }
            s.key(letter('u', MOD_CTRL));
            assert_eq!(all_said(&s), was, "seed {seed}: {grip:?} by {by}");
            sheets(&mut s, SIZE.0, SIZE.1);
        }
    }
    println!("{moved} moved: {kinds:?}");
    assert!(moved > rounds as usize / 2);
}

/// Without it there is more room; it is kept as the other settings are.
#[test]
fn it_is_shown_or_hidden() {
    let mut s = pages("one\n");
    let high = |s: &mut Screen| { let (_, _, _, high) = s.area_dots(); (s.ruler(), high) };
    assert_eq!(high(&mut s).0, HIGH);
    press(&mut s, KEY_RIGHT);
    let (dots, wide, _) = sheets(&mut s, SIZE.0, SIZE.1);
    // Paper between two zones of the margins, and signs on it.
    let row = |y: usize| dots[y * wide..(y + 1) * wide].to_vec();
    assert!(row(4).contains(&0xFF_FFFF) && row(12).iter().any(|&dot| dot == 0) && row(0).iter().all(|&dot| dot == s.ground()));
    s.key(key(KEY_F1 + 8, 0));
    press(&mut s, KEY_LEFT);
    press(&mut s, KEY_LEFT);
    for _ in 0..15 { press(&mut s, KEY_DOWN); }
    assert!(draw(&mut s, SIZE.0, SIZE.1).0.join("\n").contains("Ruler: shown / hidden"));
    press(&mut s, KEY_ENTER);
    assert_eq!((high(&mut s).0, s.settings.text().contains("ruler = hidden\n")), (0, true), "{}", s.settings.text());
    assert_eq!(settings::Settings::read(&s.settings.text()).0, s.settings);
    // A window with few rows has none anyway.
    s.settings.ruler = true;
    sheets(&mut s, 80, 8);
    assert_eq!(s.ruler(), 0);
}

/// A picture of the pages with their ruler: MIND_FILE, MIND_TO, MIND_PARAGRAPH, MIND_MOVE=dots of the left indent, MIND_NIGHT.
#[test]
#[ignore]
fn seen() {
    let var = |name: &str| std::env::var(name).ok();
    let mut s = pages(&std::fs::read_to_string(var("MIND_FILE").unwrap()).unwrap());
    s.settings.night = var("MIND_NIGHT").is_some();
    if let Some(zoom) = var("MIND_ZOOM") { s.zoom = desk::Zoom::Of(zoom.parse().unwrap()); if let Some(desk) = &mut s.desk { desk.zoom = s.zoom; } }
    go(&mut s, var("MIND_PARAGRAPH").and_then(|n| n.parse().ok()).unwrap_or(0));
    if let Some(by) = var("MIND_MOVE").and_then(|n| n.parse::<i32>().ok()) {
        let nth = var("MIND_EDGE").and_then(|n| n.parse().ok());
        let at = on_ruler(&mut s, nth.map_or(Grip::Left, Grip::Edge)).unwrap();
        down(&mut s, at);
        down(&mut s, ((at.0 as i32 + by) as usize, at.1));
    }
    draw(&mut s, SIZE.0, SIZE.1);
    let (_, _, w, h) = s.area_dots();
    let mut dots = vec![0; w * h];
    s.paint(&mut faces::Dots { dots: &mut dots, width: w, height: h }, true);
    let mut out = format!("P6\n{w} {h}\n255\n").into_bytes();
    for dot in dots { out.extend_from_slice(&dot.to_be_bytes()[1..]); }
    std::fs::write(var("MIND_TO").unwrap(), out).unwrap();
}
