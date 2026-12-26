//! The dialog that says how the paragraphs of a kind look (258-APP-0355): what it asks, and what an answer makes of the
//! styles. What was not touched stays as it is, as the body has it or not.
use crate::doc::Align;
use crate::screen::{colours, COLOURS};
use crate::styles::{from_line, from_millimetres, from_points, line, points, Styles, BODY, FONTS, SORTS};
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;
use mind::form::Form;

const STANDS: [(&str, Align); 4] = [("Left", Align::Left), ("Middle", Align::Centre), ("Right", Align::Right), ("From edge to edge", Align::Both)];

/// The names there are to choose from, and the one chosen. All but the body may be as the body is, which is the first one then.
fn named(names: impl Iterator<Item = &'static str>, at: Option<usize>, body: Option<&str>) -> (Vec<String>, usize) {
    let own = usize::from(body.is_some());
    (body.map(|name| format!("As the body: {name}")).into_iter().chain(names.map(String::from)).collect(), at.map_or(0, |at| at + own))
}
fn rooms(styles: &Styles, sort: usize) -> String { let manner = styles.of(sort); format!("{}, {}", points(manner.above), points(manner.below)) }

/// What is asked of a kind.
pub fn form(styles: &Styles, sort: usize) -> Form {
    let (says, manner, body) = (&styles.all[sort], styles.of(sort), styles.of(BODY));
    let other = sort != BODY;
    let font = named(FONTS.iter().map(|(_, name, _)| *name), says.font.map(|font| font as usize), other.then(|| FONTS[body.font as usize].1));
    let align = STANDS.iter().position(|(_, align)| Some(*align) == says.align);
    let align = named(STANDS.iter().map(|(name, _)| *name), align, other.then(|| STANDS.iter().find(|(_, align)| *align == body.align).map_or("Left", |(name, _)| name)));
    let (inks, ink) = colours(says.colour, if other { "As the body" } else { "As usual" });
    let form = Form::new(format!("All of the kind: {}", SORTS[sort].0)).pick("Letters", font.0, font.1).pick("Colour", inks, ink).pick("Stands", align.0, align.1)
        .tick("Bold", manner.bold).tick("Italic", manner.italic)
        .text("The size, in points:", &points(manner.size))
        .text("A line: 108 % of what is needed, 14 pt, or 14 pt+", &line(manner.line))
        .text("Room above and below, in points:", &rooms(styles, sort))
        .text("How far in, mm: left, right, the first line more", &manner.aside())
        .tick("All as in a new document", false);
    if other { form.tick("Each begins a page", manner.page) } else { form }
}

/// So many numbers, with a comma, a space or both between them; a comma without a space is that of a number where there are enough.
fn parted<const N: usize>(text: &str) -> Option<[&str; N]> {
    let spaced: Vec<&str> = text.split([' ', ';', '\t']).map(|part| part.trim_end_matches(',')).filter(|part| !part.is_empty()).collect();
    spaced.try_into().ok().or_else(|| text.split(',').map(str::trim).collect::<Vec<&str>>().try_into().ok())
}

/// The styles after an answer, or what is wrong with it.
pub fn answered(form: &Form, was: &Styles, sort: usize) -> Result<Styles, &'static str> {
    let (mut styles, manner, other) = (*was, was.of(sort), sort != BODY);
    if form.ticked(9) { styles.all[sort] = Styles::default().all[sort]; return Ok(styles); }
    let (new, own, says) = (Styles::default().all[BODY], usize::from(other), &mut styles.all[sort]);
    let bare = self::form(was, sort);
    let (picked, typed) = (|at: usize| Some(form.picked(at)).filter(|&to| to != bare.picked(at)), |at: usize| Some(form.typed(at).trim()).filter(|text| *text != bare.typed(at)));
    // The body has a word of its own for everything.
    macro_rules! put { ($($field:ident),+: $made:expr) => { if let Some(($($field),+,)) = $made { $(says.$field = Some($field);)+ } else { $(says.$field = if other { None } else { new.$field };)+ } } }
    if let Some(at) = picked(0) { put!(font: at.checked_sub(own).map(|at| (FONTS[at].0,))); }
    if let Some(at) = picked(1) { if at <= COLOURS.len() { says.colour = at.checked_sub(1).map(|at| COLOURS[at].1); } }
    if let Some(at) = picked(2) { put!(align: at.checked_sub(own).map(|at| (STANDS[at].1,))); }
    if form.ticked(3) != manner.bold { says.bold = Some(form.ticked(3)); }
    if form.ticked(4) != manner.italic { says.italic = Some(form.ticked(4)); }
    if other && form.ticked(10) != manner.page { says.page = Some(form.ticked(10)); }
    let all = |parts: Option<[&str; 3]>| { let [left, right, first] = parts?; Some((from_millimetres(left)?, from_millimetres(right)?, from_millimetres(first)?)) };
    if let Some(text) = typed(5) { put!(size: if text.is_empty() { None } else { Some((from_points(text).ok_or("the size is a number of points, as 11 or 10.5")?,)) }); }
    if let Some(text) = typed(6) { put!(line: if text.is_empty() { None } else { Some((from_line(text).ok_or("a line is as 120 %, 14 pt, or 14 pt+ for no less")?,)) }); }
    if let Some(text) = typed(7) { put!(above, below: if text.is_empty() { None } else { Some(parted::<2>(text).and_then(|[above, below]| Some((from_points(above)?, from_points(below)?))).ok_or("room is two numbers of points, as 6, 8")?) }); }
    if let Some(text) = typed(8) { put!(left, right, first: if text.is_empty() { None } else { Some(all(parted(text)).ok_or("three numbers of millimetres, as 10, 0, 12.5")?) }); }
    styles.sound().ok_or("2 to 200 pt; lines 50 to 500 %; room to 500 pt, 300 mm")
}

/// All kinds, each with its look in words; those that are not as in a new document are marked.
pub fn list(styles: &Styles, name: impl Fn([u8; 3]) -> String) -> Vec<String> {
    let changed: Vec<usize> = styles.changed().collect();
    SORTS.iter().enumerate().map(|(sort, (kind, _))| format!("{} {kind:<10} {}", if changed.contains(&sort) { '•' } else { ' ' }, styles.of(sort).told(&name))).collect()
}
