//! The dialog of how the cells of a table look (000-APP-0378): their lines, what is behind them, where their words stand, how
//! high their rows are and the room around the words. What was not touched stays as each cell has it.
use crate::paper::{millimetres, number, numbers};
use crate::screen::COLOURS;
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

/// What is asked, by how the first of the cells looks; `many`: several are selected; `head`: it is of the table's head.
pub fn form(own: &Walls, head: bool, many: bool) -> Form {
    // A line that is not offered, a colour without a name and another ground are the last ones, so that they can be kept.
    let line = own.lines.iter().copied().find(|line| line.thick > 0).unwrap_or(crate::walls::USUAL);
    let (mut lines, mut inks, mut grounds) = (names(&LINES, |one| one.0), names(&COLOURS, |one| one.0), Vec::from([String::from("None")]));
    grounds.extend(names(&GROUNDS, |one| one.0));
    let drawn = LINES.iter().position(|(_, thick, drawn)| (*thick, *drawn) == (line.thick, line.drawn)).unwrap_or_else(|| { lines.push(format!("{} pt{}", crate::walls::points(line.thick), ["", ", dotted", ", dashed", ", double"][line.drawn as usize])); lines.len() - 1 });
    let ink = COLOURS.iter().position(|(_, ink)| *ink == line.ink).unwrap_or_else(|| { inks.push(hex(line.ink)); inks.len() - 1 });
    let ground = own.behind(head).map_or(0, |ink| GROUNDS.iter().position(|(_, known)| *known == ink).map_or_else(|| { grounds.push(hex(ink)); grounds.len() - 1 }, |at| at + 1));
    let whose = [if many { "The cells selected" } else { "This cell" }, if many { "Their rows" } else { "Its row" }, if many { "Their columns" } else { "Its column" }, "The whole table"].map(String::from).into();
    let edges = core::iter::once("As they are").chain(EDGES.iter().map(|(name, _)| *name)).map(String::from).collect();
    let high = match own.high { High::Own => String::new(), High::Least(n) => millimetres(n), High::Exact(n) => format!("exactly {}", millimetres(n)) };
    let [above, right, below, left] = own.room.map(millimetres);
    let room = if (&above, &left) == (&below, &right) { format!("{above} {right}") } else { format!("{above} {right} {below} {left}") };
    Form::new("Lines and grounds").pick("Of", whose, if many { 0 } else { 3 })
        .pick("Lines", edges, 0).pick("Kind", lines, drawn).pick("Colour", inks, ink)
        .pick("Ground", grounds, ground)
        .pick("Words stand", names(&STANDS, |one| one.0), STANDS.iter().position(|(_, stand)| *stand == own.stand).unwrap_or(0))
        .text("The rows are high, in mm: 10, or exactly 10; empty: by words", &high)
        .text("Room around the words, in mm: above and beside, or all four", &room)
}

/// What was answered, or what is wrong with it.
pub fn answered(form: &Form, own: &Walls, head: bool, many: bool) -> Result<Walling, &'static str> {
    let bare = self::form(own, head, many);
    let picked = |at: usize| Some(form.picked(at)).filter(|&to| to != bare.picked(at));
    let typed = |at: usize| Some(form.typed(at).trim()).filter(|text| *text != bare.typed(at)).map(|text| text.strip_suffix("mm").unwrap_or(text).trim_end());
    let line = own.lines.iter().copied().find(|line| line.thick > 0).unwrap_or(crate::walls::USUAL);
    let lines = form.picked(1).checked_sub(1).map(|at| {
        let (thick, drawn) = LINES.get(form.picked(2)).map_or((line.thick, line.drawn), |one| (one.1, one.2));
        (EDGES[at].1, Stroke { thick, drawn, ink: COLOURS.get(form.picked(3)).map_or(line.ink, |one| one.1) }.sound())
    });
    // A line chosen for no edge would be lost without a word.
    if lines.is_none() && (picked(2).is_some() || picked(3).is_some()) { return Err("which of the lines? Choose it under Lines"); }
    let high = typed(6).map(|text| {
        let (exact, text) = match text.strip_prefix("exactly") { Some(text) => (true, text.trim_start()), None => (false, text) };
        if text.is_empty() && !exact { return Some(High::Own); }
        number(text).filter(|high| HIGH.contains(high)).map(if exact { High::Exact } else { High::Least })
    });
    let high = match high { Some(None) => return Err("a row is 0.1 to 560 mm high: 10, or exactly 10"), Some(high) => high, None => None };
    let room = typed(7).map(|text| numbers(text).and_then(|all| match all[..] { [all] => Some([all; 4]), [above, beside] => Some([above, beside, above, beside]), [above, right, below, left] => Some([above, right, below, left]), _ => None }).filter(|room| room.iter().all(|room| *room <= WIDEST)));
    let room = match room { Some(None) => return Err("room is one, two or four numbers, 0 to 50 mm"), Some(room) => room, None => None };
    Ok(Walling { of: WHOSE[form.picked(0).min(3)], lines, ground: picked(4).map(|at| at.checked_sub(1).and_then(|at| GROUNDS.get(at)).map(|one| one.1)), stand: picked(5).map(|at| STANDS[at].1), high, room })
}
