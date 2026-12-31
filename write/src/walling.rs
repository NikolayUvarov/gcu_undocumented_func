//! The dialog of how the cells of a table look (000-APP-0378): their lines, what is behind them, where their words stand, how
//! high their rows are and the room around the words. What was not touched stays as each cell has it. The dialogs of what stands at a
//! place of its own, a picture or a box, are here too (000-APP-0383).
use crate::boxes::{Boxed, WIDE};
use crate::editing::Around;
use crate::paper::{millimetres, number, numbers};
use crate::pose::{tenths, Pose};
use crate::screen::COLOURS;
use crate::site::{Across, Down, Site, FAR, WRAPS};
use crate::tables::{Edges, Walling, Whose};
use crate::walls::{Drawn, High, Stand, Stroke, Walls, HIGH, WIDEST};
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;
use mind::form::Form;

const WHOSE: [Whose; 4] = [Whose::Here, Whose::Rows, Whose::Columns, Whose::Table];
const EDGES: [(&str, Edges); 7] = [("All", Edges::All), ("Around", Edges::Around), ("Between the cells", Edges::Between), ("Above", Edges::Above), ("Below", Edges::Below), ("At the left", Edges::Left), ("At the right", Edges::Right)];
/// The lines to choose from: how thick in eighths of a point, and how drawn.
const LINES: [(&str, u8, Drawn); 8] = [("0.5 pt", 4, Drawn::Solid), ("1 pt", 8, Drawn::Solid), ("1.5 pt", 12, Drawn::Solid), ("2.25 pt", 18, Drawn::Solid), ("Double", 6, Drawn::Double), ("Dashed", 4, Drawn::Dashed), ("Dotted", 8, Drawn::Dotted), ("No line", 0, Drawn::Solid)];
/// What may be behind a cell: pale enough for black words, or dark enough for white ones.
const GROUNDS: [(&str, [u8; 3]); 10] = [("Pale grey", [0xF2; 3]), ("Grey", [0xD9; 3]), ("Pale yellow", [0xFF, 0xF2, 0xCC]), ("Pale orange", [0xFB, 0xE5, 0xD6]), ("Pale red", [0xF8, 0xD7, 0xDA]), ("Pale green", [0xE2, 0xF0, 0xD9]), ("Pale blue", [0xDE, 0xEB, 0xF7]), ("Pale violet", [0xE4, 0xDF, 0xEC]), ("Dark blue", [0x1F, 0x38, 0x64]), ("Black", [0; 3])];
const STANDS: [(&str, Stand); 3] = [("Above", Stand::Top), ("In the middle", Stand::Middle), ("Below", Stand::Bottom)];

fn names<T>(all: &[T], name: impl Fn(&T) -> &str) -> Vec<String> { all.iter().map(|one| String::from(name(one))).collect() }
fn hex([r, g, b]: [u8; 3]) -> String { format!("#{r:02x}{g:02x}{b:02x}") }

const ROOMS: &str = "Room around the words, in mm: above and beside, or all four";
fn rooms(room: [u16; 4]) -> String {
    let [above, right, below, left] = room.map(millimetres);
    if (&above, &left) == (&below, &right) { format!("{above} {right}") } else { format!("{above} {right} {below} {left}") }
}
fn roomed(text: &str) -> Option<[u16; 4]> { numbers(text).and_then(|all| match all[..] { [all] => Some([all; 4]), [above, beside] => Some([above, beside, above, beside]), [above, right, below, left] => Some([above, right, below, left]), _ => None }).filter(|room| room.iter().all(|&one| one <= WIDEST)) }
/// The line whose kind and colour are chosen to begin with.
fn line(own: &Walls, usual: Stroke) -> Stroke { own.lines.iter().copied().find(|line| line.thick > 0).unwrap_or(usual) }
type Choice = (Vec<String>, usize);
/// The kinds of lines, their colours and the grounds, and which of them are there. A line that is not offered, a colour without a name and
/// another ground are the last ones, so that they can be kept.
fn choices(line: Stroke, behind: Option<[u8; 3]>) -> (Choice, Choice, Choice) {
    let (mut lines, mut inks, mut grounds) = (names(&LINES, |one| one.0), names(&COLOURS, |one| one.0), Vec::from([String::from("None")]));
    grounds.extend(names(&GROUNDS, |one| one.0));
    let drawn = LINES.iter().position(|(_, thick, drawn)| (*thick, *drawn) == (line.thick, line.drawn)).unwrap_or_else(|| { lines.push(format!("{} pt{}", crate::walls::points(line.thick), ["", ", dotted", ", dashed", ", double"][line.drawn as usize])); lines.len() - 1 });
    let ink = COLOURS.iter().position(|(_, ink)| *ink == line.ink).unwrap_or_else(|| { inks.push(hex(line.ink)); inks.len() - 1 });
    let ground = behind.map_or(0, |ink| GROUNDS.iter().position(|(_, known)| *known == ink).map_or_else(|| { grounds.push(hex(ink)); grounds.len() - 1 }, |at| at + 1));
    ((lines, drawn), (inks, ink), (grounds, ground))
}

fn high(own: High) -> String { match own { High::Own => String::new(), High::Least(n) => millimetres(n), High::Exact(n) => format!("exactly {}", millimetres(n)) } }
fn heightened(text: &str) -> Option<High> {
    let (exact, text) = match text.strip_prefix("exactly") { Some(text) => (true, text.trim_start()), None => (false, text) };
    if text.is_empty() && !exact { return Some(High::Own); }
    number(text).filter(|high| HIGH.contains(high)).map(if exact { High::Exact } else { High::Least })
}
fn grounded(at: usize) -> Option<[u8; 3]> { at.checked_sub(1).and_then(|at| GROUNDS.get(at)).map(|one| one.1) }

/// What is asked, by how the first of the cells looks; `many`: several are selected; `head`: it is of the table's head.
pub fn form(own: &Walls, head: bool, many: bool) -> Form {
    let line = line(own, crate::walls::USUAL);
    let ((lines, drawn), (inks, ink), (grounds, ground)) = choices(line, own.behind(head));
    let whose = [if many { "The cells selected" } else { "This cell" }, if many { "Their rows" } else { "Its row" }, if many { "Their columns" } else { "Its column" }, "The whole table"].map(String::from).into();
    let edges = core::iter::once("As they are").chain(EDGES.iter().map(|(name, _)| *name)).map(String::from).collect();
    Form::new("Lines and grounds").pick("Of", whose, if many { 0 } else { 3 })
        .pick("Lines", edges, 0).pick("Kind", lines, drawn).pick("Colour", inks, ink)
        .pick("Ground", grounds, ground)
        .pick("Words stand", names(&STANDS, |one| one.0), STANDS.iter().position(|(_, stand)| *stand == own.stand).unwrap_or(0))
        .text("The rows are high, in mm: 10, or exactly 10; empty: by words", &high(own.high))
        .text(ROOMS, &rooms(own.room))
}

/// What was answered, or what is wrong with it.
pub fn answered(form: &Form, own: &Walls, head: bool, many: bool) -> Result<Walling, &'static str> {
    let bare = self::form(own, head, many);
    let picked = |at: usize| Some(form.picked(at)).filter(|&to| to != bare.picked(at));
    let typed = |at: usize| Some(form.typed(at).trim()).filter(|text| *text != bare.typed(at)).map(|text| text.strip_suffix("mm").unwrap_or(text).trim_end());
    let line = line(own, crate::walls::USUAL);
    let lines = form.picked(1).checked_sub(1).map(|at| {
        let (thick, drawn) = LINES.get(form.picked(2)).map_or((line.thick, line.drawn), |one| (one.1, one.2));
        (EDGES[at].1, Stroke { thick, drawn, ink: COLOURS.get(form.picked(3)).map_or(line.ink, |one| one.1) }.sound())
    });
    // A line chosen for no edge would be lost without a word.
    if lines.is_none() && (picked(2).is_some() || picked(3).is_some()) { return Err("which of the lines? Choose it under Lines"); }
    let high = match typed(6).map(heightened) { Some(None) => return Err("a row is 0.1 to 560 mm high: 10, or exactly 10"), Some(high) => high, None => None };
    let room = typed(7).map(roomed);
    let room = match room { Some(None) => return Err("room is one, two or four numbers, 0 to 50 mm"), Some(room) => room, None => None };
    Ok(Walling { of: WHOSE[form.picked(0).min(3)], lines, ground: picked(4).map(grounded), stand: picked(5).map(|at| STANDS[at].1), high, room })
}

/// Where a paragraph can have lines, by its sides: above, at the right, below, at the left.
const SIDES: [(&str, [bool; 4]); 7] = [("All around", [true; 4]), ("Above", [true, false, false, false]), ("Below", [false, false, true, false]), ("Above and below", [true, false, true, false]), ("At the left", [false, false, false, true]), ("At the right", [false, true, false, false]), ("At both sides", [false, true, false, true])];
/// The line that is offered to begin with.
const FIRST: Stroke = Stroke { thick: 4, drawn: Drawn::Solid, ink: [0; 3] };

/// What is asked of the lines around paragraphs and of what is behind them (000-APP-0380), by the first one.
pub fn around(own: &Walls) -> Form { sides(Form::new("Lines and ground"), own, FIRST) }
fn sides(form: Form, own: &Walls, usual: Stroke) -> Form {
    let ((lines, drawn), (inks, ink), (grounds, ground)) = choices(line(own, usual), own.behind(false));
    form.pick("Lines", core::iter::once("As they are").chain(SIDES.iter().map(|one| one.0)).map(String::from).collect(), 0)
        .pick("Kind", lines, drawn).pick("Colour", inks, ink).pick("Ground", grounds, ground).text(ROOMS, &rooms(own.room))
}
/// What was answered of them, or what is wrong with it.
pub fn surrounded(form: &Form, own: &Walls) -> Result<Around, &'static str> { sided(form, &around(own), 0, line(own, FIRST)) }
// Its five fields begin with the one at `from`; `bare`: what was asked.
fn sided(form: &Form, bare: &Form, from: usize, line: Stroke) -> Result<Around, &'static str> {
    let picked = |at: usize| Some(form.picked(from + at)).filter(|&to| to != bare.picked(from + at));
    let lines = form.picked(from).checked_sub(1).map(|at| {
        let (thick, drawn) = LINES.get(form.picked(from + 1)).map_or((line.thick, line.drawn), |one| (one.1, one.2));
        (SIDES[at].1, Stroke { thick, drawn, ink: COLOURS.get(form.picked(from + 2)).map_or(line.ink, |one| one.1) }.sound())
    });
    if lines.is_none() && (picked(1).is_some() || picked(2).is_some()) { return Err("which of the lines? Choose it under Lines"); }
    let text = form.typed(from + 4).trim();
    let room = if text == bare.typed(from + 4) { None } else { Some(roomed(text.strip_suffix("mm").unwrap_or(text).trim_end()).ok_or("room is one, two or four numbers, 0 to 50 mm")?) };
    Ok(Around { lines, ground: picked(3).map(grounded), room })
}

/// Where a picture or a box stands, and what the words do there: `WRAPS`.
const PLACES: [&str; 5] = ["Among the words", "At the left", "At the right", "In the middle", "So far from the left:"];
const BESIDE: [&str; 6] = ["Stand at both its sides", "Stand at its left", "Stand at its right", "Stand above and below it", "Are behind it", "Are over it"];
/// How many fields ask where something stands.
const STANDING: usize = 5;
/// The fields of where something stands; `among`: it may be one of the words.
pub fn standing(form: Form, site: Option<Site>, among: bool) -> Form {
    let first = usize::from(!among);
    let far = |n: i16| crate::styles::millimetres(n);
    form.pick("It stands", PLACES[first..].iter().map(|one| String::from(*one)).collect(), site.map_or(0, |site| match site.across { Across::Left => 1, Across::Right => 2, Across::Middle => 3, Across::At(_) => 4 } - first))
        .text("How far from the left, in mm:", &match site { Some(Site { across: Across::At(n), .. }) => far(n), _ => String::new() })
        .text("How far down, in mm:", &match site.map(|site| site.down) { None | Some(Down::Lower(0)) => String::new(), Some(Down::Lower(n) | Down::Sheet(n)) => far(n) })
        .pick("From", ["Its paragraph's top", "The sheet's upper edge"].map(String::from).into(), usize::from(matches!(site, Some(Site { down: Down::Sheet(_), .. }))))
        .pick("The words", BESIDE.map(String::from).into(), site.map_or(0, |site| site.wrap as usize))
}
/// What was answered of it, in the fields from one on.
pub fn stood(form: &Form, from: usize, among: bool) -> Result<Option<Site>, &'static str> {
    // Lengths can be negative: farther to the left than the text, or higher than the paragraph.
    let far = |field: usize| match form.typed(from + field).trim() { "" => Some(0), typed => crate::attributes::tenths(&typed.trim_end_matches("mm").trim_end().replace(',', ".")).and_then(|n| i16::try_from(n).ok()).filter(|n| (-FAR..=FAR).contains(n)) };
    let across = match form.picked(from) + usize::from(!among) { 0 => return Ok(None), 1 => Across::Left, 2 => Across::Right, 3 => Across::Middle, _ => Across::At(far(1).ok_or("how far from the left is a number of millimetres")?) };
    let low = far(2).ok_or("how far down is a number of millimetres")?;
    Ok(Site { across, down: if form.picked(from + 3) == 1 { Down::Sheet(low) } else { Down::Lower(low) }, wrap: WRAPS[form.picked(from + 4).min(WRAPS.len() - 1)].1 }.sound())
}

/// How a picture is shown, as is asked (000-APP-0386).
pub fn posing(own: &Pose) -> Form {
    Form::new("Picture: cut, turned").note(String::from("Its width and its place: Shift+F8"))
        .text("Its height in % of what its width gives:", &tenths(own.high.into()))
        .text("Cut away above, right, below, left, in %:", &if own.cut == [0; 4] { String::from("0") } else { own.cut.map(|side| tenths(side.into())).join(", ") })
        .text("Turned as a clock's hand goes, in degrees:", &tenths(own.turn.into()))
        .tick("Mirrored: its left is at the right", own.mirrored)
}
/// What was answered of it.
pub fn posed(form: &Form) -> Result<Pose, &'static str> {
    let number = |typed: &str| crate::attributes::tenths(&typed.trim().replace(',', "."));
    let high = match form.typed(0).trim().trim_end_matches('%').trim_end() { "" => Some(1000), typed => number(typed) };
    let high = high.and_then(|high| u16::try_from(high).ok()).filter(|high| Pose { high: *high, ..Pose::default() }.sound().is_some()).ok_or("the height is 1 to 6000 %")?;
    // Between numbers with points or without parts a comma stands, or room.
    let cut: Option<Vec<i16>> = form.typed(1).split([',', ' ', '%', ';']).filter(|one| !one.is_empty()).map(|one| number(one)?.try_into().ok()).collect();
    let cut = match cut.as_deref() { Some([]) => Some([0; 4]), Some(&[all]) => Some([all; 4]), Some(&[above, beside]) => Some([above, beside, above, beside]), Some(&[above, right, below, left]) => Some([above, right, below, left]), _ => None };
    let cut = cut.filter(|cut| Pose { cut: *cut, ..Pose::default() }.sound().is_some()).ok_or("one, two or four numbers, that leave 1 % of it")?;
    let turn = match form.typed(2).trim().trim_end_matches('°').trim_end() { "" => Some(0), typed => number(typed) }.ok_or("the turn is a number of degrees")?;
    Ok(Pose { cut, high, mirrored: form.ticked(3), turn: turn.rem_euclid(3600) as u16 })
}

/// What is asked of a box.
pub fn boxed(own: &Boxed) -> Form {
    let form = standing(Form::new("Text box"), Some(own.site), false).text("Its width, in mm:", &millimetres(own.wide)).text("Its height, in mm: 30, or exactly 30; empty: by its words", &high(own.walls.high))
        .pick("Words stand", names(&STANDS, |one| one.0), STANDS.iter().position(|(_, stand)| *stand == own.walls.stand).unwrap_or(0));
    sides(form, &own.walls, crate::walls::USUAL)
}
/// The box as it was answered.
pub fn reboxed(form: &Form, own: &Boxed) -> Result<Boxed, &'static str> {
    let millimetres = |at: usize| { let text = form.typed(at).trim(); text.strip_suffix("mm").unwrap_or(text).trim_end() };
    let mut new = own.clone();
    if let Some(site) = stood(form, 0, false)? { new.site = site; }
    new.wide = number(millimetres(STANDING)).filter(|wide| WIDE.contains(wide)).ok_or("the width is 5 to 560 mm")?;
    new.walls.high = heightened(millimetres(STANDING + 1)).ok_or("the height is 0.1 to 560 mm: 30, or exactly 30")?;
    new.walls.stand = STANDS[form.picked(STANDING + 2).min(2)].1;
    sided(form, &boxed(own), STANDING + 3, line(&own.walls, crate::walls::USUAL))?.on(&mut new.walls);
    Ok(new)
}
