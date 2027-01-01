//! The dialog that says how the paragraphs of a kind look (258-APP-0355): what it asks, and what an answer makes of the
//! styles. What was not touched stays as it is, as the body has it or not. And the one of single paragraphs (258-APP-0358):
//! the room around them, their lines, and how far they are set in. And the one of a table (258-APP-0359): the widths of its
//! columns, and where it stands. And the one of the numbers of headings (000-APP-0376), and of what a list's items begin with
//! (000-APP-0424).
use crate::doc::{Align, Item, Kind, Paragraph, Spread, COLUMN, PART};
use crate::headings::{self, Rule, Short, FIGURES, GAPS, LEVELS, WAYS};
use crate::paper::{millimetres as tenths, number, numbers};
use crate::signs::{self, Signs, Wish};
use crate::screen::{colours, COLOURS};
use crate::stops::{self, Stops};
use crate::styles::{allowed, between, from_between, from_line, from_millimetres, from_points, line, millimetres, near, points, sort, Manner, Says, Styles, APART, BODY, FONTS, HEADING, SORTS};
use crate::usual::{aside, roomy, stands, Stand};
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

/// Whether its words are in capitals.
const CASES: [&str; 3] = ["None", "All", "Small"];
fn case(manner: &Manner) -> usize { if manner.capitals { 1 } else if manner.small { 2 } else { 0 } }

/// What is asked of a kind.
pub fn form(styles: &Styles, sort: usize) -> Form {
    let (says, manner, body) = (&styles.all[sort], styles.of(sort), styles.of(BODY));
    let other = sort != BODY;
    let font = named(FONTS.iter().map(|(_, name, _)| *name), says.font.map(|font| font as usize), other.then(|| FONTS[body.font as usize].1));
    let align = STANDS.iter().position(|(_, align)| Some(*align) == says.align);
    let align = named(STANDS.iter().map(|(name, _)| *name), align, other.then(|| STANDS.iter().find(|(_, align)| *align == body.align).map_or("Left", |(name, _)| name)));
    let (inks, ink) = colours(says.colour, if other { "As the body" } else { "As usual" });
    let form = Form::new(format!("All of the kind: {}", SORTS[sort].0)).pick("Letters", font.0, font.1).pick("Colour", inks, ink).pick("Stands", align.0, align.1)
        .tick("Bold", manner.bold).tick("Italic", manner.italic).tick("Underlined", manner.underlined)
        .pick("Capitals", CASES.map(String::from).into(), case(&manner))
        .text("The size, in points:", &points(manner.size))
        .text("A line: 120 % of what is needed, 14 pt, or 14 pt+", &line(manner.line))
        .text("Room above and below, in points:", &rooms(styles, sort))
        .text("How far in, mm: left, right, the first line more", &manner.aside())
        .tick("All as in a new document", false);
    let form = if other { form.tick("Each begins a page", manner.page) } else { form };
    form.tick("No room between two of them", manner.close).text("Its letters farther apart, in points; -0.5: closer", &between(manner.apart))
}

/// So many numbers, with a comma, a space or both between them; a comma without a space is that of a number where there are enough.
fn parted<const N: usize>(text: &str) -> Option<[&str; N]> {
    let spaced: Vec<&str> = text.split([' ', ';', '\t']).map(|part| part.trim_end_matches(',')).filter(|part| !part.is_empty()).collect();
    spaced.try_into().ok().or_else(|| text.split(',').map(str::trim).collect::<Vec<&str>>().try_into().ok())
}

/// The styles after an answer, or what is wrong with it.
pub fn answered(form: &Form, was: &Styles, sort: usize) -> Result<Styles, &'static str> {
    let (mut styles, manner, other) = (*was, was.of(sort), sort != BODY);
    if form.ticked(11) { styles.all[sort] = Styles::default().all[sort]; return Ok(styles); }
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
    if form.ticked(5) != manner.underlined { says.underlined = Some(form.ticked(5)); }
    if form.picked(6) != case(&manner) { (says.capitals, says.small) = (Some(form.picked(6) == 1), Some(form.picked(6) == 2)); }
    if other && form.ticked(12) != manner.page { says.page = Some(form.ticked(12)); }
    if form.ticked(12 + own) != manner.close { says.close = Some(form.ticked(12 + own)); }
    let all = |parts: Option<[&str; 3]>| { let [left, right, first] = parts?; Some((from_millimetres(left)?, from_millimetres(right)?, from_millimetres(first)?)) };
    if let Some(text) = typed(7) { put!(size: if text.is_empty() { None } else { Some((from_points(text).ok_or("the size is a number of points, as 11 or 10.5")?,)) }); }
    if let Some(text) = typed(13 + own) { put!(apart: if text.is_empty() { None } else { Some((from_between(text).ok_or("how far apart is a number of points, as 1 or -0.5")?,)) }); }
    if says.apart.is_some_and(|apart| !APART.contains(&apart)) { return Err("letters are -20 to 100 points farther apart"); }
    if let Some(text) = typed(8) { put!(line: if text.is_empty() { None } else { Some((from_line(text).ok_or("a line is as 120 %, 14 pt, or 14 pt+ for no less")?,)) }); }
    if let Some(text) = typed(9) { put!(above, below: if text.is_empty() { None } else { Some(parted::<2>(text).and_then(|[above, below]| Some((from_points(above)?, from_points(below)?))).ok_or("room is two numbers of points, as 6, 8")?) }); }
    if let Some(text) = typed(10) { put!(left, right, first: if text.is_empty() { None } else { Some(all(parted(text)).ok_or("three numbers of millimetres, as 10, 0, 12.5")?) }); }
    styles.sound().ok_or("2 to 200 pt; lines 50 to 500 %; room to 500 pt, 300 mm")
}

/// All kinds, each with its look in words; those that are not as in a new document are marked.
pub fn list(styles: &Styles, name: impl Fn([u8; 3]) -> String) -> Vec<String> {
    let changed: Vec<usize> = styles.changed().collect();
    SORTS.iter().enumerate().map(|(sort, (kind, _))| format!("{} {kind:<10} {}", if changed.contains(&sort) { '•' } else { ' ' }, styles.of(sort).told(&name)) + &numbered_as(styles, sort)).collect()
}

// How the headings of a kind are numbered.
fn numbered_as(styles: &Styles, sort: usize) -> String {
    let told = sort.checked_sub(HEADING).filter(|level| *level < LEVELS).map_or(String::new(), |level| headings::told(&styles.numbers, level));
    if told.is_empty() { told } else { format!(", numbers {told}") }
}
/// The level whose numbers are asked of at a paragraph, from 0.
fn level(here: &Paragraph) -> usize { if let Kind::Heading(level) = here.kind { usize::from(level.clamp(1, LEVELS as u8)) - 1 } else { 0 } }
/// What is asked of the numbers of headings: of those of all levels, of those of the level the cursor is at, and of the heading there.
pub fn numbering(styles: &Styles, here: &Paragraph) -> Form {
    let level = level(here);
    let (rule, told) = (styles.numbers[level].unwrap_or_default(), headings::told(&styles.numbers, level));
    let names = |all: &mut dyn Iterator<Item = &'static str>| all.map(String::from).collect::<Vec<_>>();
    let form = Form::new("Numbers of headings").note(format!("Below: level {}, now {}", level + 1, if told.is_empty() { "without numbers" } else { &told }))
        .pick("All levels", names(&mut ["As they are", "Without numbers"].into_iter().chain(WAYS.iter().map(|way| way.name))), 0)
        .text("This level, as Chapter %1. or %1.%2 (%1: the number of level 1)", rule.text.text())
        .pick("Its figures", names(&mut FIGURES.iter().map(|(_, name, _)| *name)), FIGURES.iter().position(|(form, ..)| *form == rule.form).unwrap_or(0))
        .text("Its first number:", &format!("{}", rule.start))
        .pick("Behind the number", names(&mut GAPS.iter().map(|(_, name, ..)| *name)), rule.gap as usize)
        .tick("It goes on over the headings above it", rule.through);
    if allowed(here, NUMBERLESS).number.is_some() { form.tick("This heading has no number", here.own.number.is_some()) } else { form }
}
const NUMBERLESS: Says = Says { number: Some(false), font: None, size: None, apart: None, bold: None, italic: None, underlined: None, capitals: None, small: None, colour: None, align: None, above: None, below: None, line: None, left: None, right: None, first: None, close: None, page: None };
/// What was answered of them: the styles, and what the headings chosen say from now on; or what is wrong with it.
pub fn numbered(form: &Form, was: &Styles, here: &Paragraph) -> Result<(Styles, Stand), String> {
    let (mut styles, level, bare) = (*was, level(here), self::numbering(was, here));
    match form.picked(0) { 0 => {} 1 => styles.numbers = [None; LEVELS], way => styles.numbers = WAYS[(way - 2).min(WAYS.len() - 1)].rules() }
    let (picked, typed) = (|at: usize| Some(form.picked(at)).filter(|&to| to != bare.picked(at)), |at: usize| Some(form.typed(at)).filter(|text| *text != bare.typed(at)));
    // Without a text of its own a level has no numbers: the rest is said of those it has.
    if let Some(text) = typed(1) {
        let text = Short::of(text).ok_or_else(|| format!("no more than {} letters", Short::MOST))?;
        styles.numbers[level] = Some(Rule { text, ..styles.numbers[level].unwrap_or_default() }).filter(|_| !text.text().is_empty());
    }
    if let Some(rule) = &mut styles.numbers[level] {
        if let Some(at) = picked(2) { rule.form = FIGURES[at].0; }
        if let Some(text) = typed(3) { rule.start = text.trim().parse().map_err(|_| "the first number is one from 0 to 65535")?; }
        if let Some(at) = picked(4) { rule.gap = GAPS[at].0; }
        if form.ticked(5) != bare.ticked(5) { rule.through = form.ticked(5); }
    }
    if let Some(level) = headings::astray(&styles.numbers) { return Err(format!("level {0} can have the numbers up to %{0} only", level + 1)); }
    Ok((styles, Stand { number: (form.ticked(6) != bare.ticked(6)).then(|| form.ticked(6).then_some(false)), ..Stand::default() }))
}

// The text before the items of a list as it is now, and how its numbers are written.
fn begun(own: Option<&Signs>, item: &Item, depth: usize) -> (String, usize) {
    let text = match own { Some(own) => own.text.text().into(), None if item.from.is_some() => "%n.".into(), None if item.ticked.is_some() => String::new(), None => String::from(signs::BULLETS[depth % signs::BULLETS.len()]) };
    (text, own.and_then(|own| figured().position(|(form, _)| form == own.form)).unwrap_or(0))
}
// All ways a number is written but none at all.
fn figured() -> impl Iterator<Item = (mind::numbers::Form, &'static str)> { FIGURES.iter().map(|(form, name, _)| (*form, *name)).filter(|(form, _)| *form != mind::numbers::Form::Nothing) }
/// What is asked of a list's items, that so many items are around; `now`: what the one at the cursor begins with.
pub fn listing(own: Option<&Signs>, item: &Item, depth: usize, now: &str) -> Form {
    let (text, figures) = begun(own, item, depth);
    let form = Form::new("What the items of this list begin with").note(format!("The one at the cursor: {now}"))
        .pick("All items", ["As they are"].into_iter().chain(signs::WAYS.iter().map(|way| way.0)).map(String::from).collect(), 0)
        .text("Or (%n), %1.%n: %n its number, %1 the outermost one's", &text)
        .pick("Its figures", figured().map(|(_, name)| String::from(name)).collect(), figures)
        .text("Its first number:", &item.from.map_or(String::new(), |from| format!("{from}")));
    if depth > 0 { form.tick("Also lists as deep in the same one that are alike", true) } else { form }
}
/// What was answered of it; none: nothing else than there is.
pub fn listed(form: &Form, own: Option<&Signs>, item: &Item, depth: usize) -> Result<Option<Wish>, String> {
    let bare = listing(own, item, depth, "");
    let (typed, figures, first) = (Some(form.typed(1)).filter(|text| *text != bare.typed(1)), Some(form.picked(2)).filter(|&to| to != bare.picked(2)), form.typed(3).trim());
    if form.picked(0) == 0 && (typed, figures, first) == (None, None, bare.typed(3)) { return Ok(None); }
    let (mut text, mut form_of) = match form.picked(0) { 0 => (String::from(bare.typed(1)), figured().nth(bare.picked(2)).map_or(mind::numbers::Form::Decimal, |(form, _)| form)), way => signs::way(way - 1, depth) };
    if let Some(typed) = typed { text = typed.trim().into(); }
    if let Some(at) = figures { form_of = figured().nth(at).map_or(form_of, |(form, _)| form); }
    if text.is_empty() { return Err("an item begins with something: %n. for its number, or a sign".into()); }
    let Some(mut signs) = Signs::new(&text, form_of) else { return Err(format!("no more than {} letters, and none that is not seen", Short::MOST)) };
    // Whoever asks for figures asks for numbers.
    if figures.is_some() && !signs.counts() && typed.is_none() { signs = Signs::new("%n.", form_of).unwrap_or(signs); }
    if signs.astray(depth) { return Err(if depth == 0 { "there are no items around these: %n is their own number".into() } else { format!("there are only the numbers up to %{depth} around these, and %n") }); }
    let numbered = signs.counts() || (signs.nests() && item.from.is_some());
    let from = match first { "" => None, first => Some(first.parse().ok().filter(|from| *from <= 999_999_999 && first.bytes().all(|b| b.is_ascii_digit())).ok_or("the first number is one from 0 to 999999999")?) };
    if !numbered && from.is_some() && from != item.from { return Err("a list without numbers has no first one: %n stands for the number".into()); }
    Ok(Some(Wish { signs: signs::unusual(Some(signs), numbered, depth), numbered, from, alike: depth > 0 && form.ticked(4) }))
}

// The paragraph that is asked of: the first one that can say all of it, or else most.
fn asked(paragraphs: &[Paragraph]) -> Option<&Paragraph> { paragraphs.iter().find(|p| aside(p)).or_else(|| paragraphs.iter().find(|p| roomy(p))) }
/// What is asked of single paragraphs, and how the first of them that can say so stands now (258-APP-0358).
pub fn stand(styles: &Styles, paragraphs: &[Paragraph]) -> Result<Form, &'static str> {
    let Some(one) = asked(paragraphs) else { return Err("Code and what is kept as it is stand as their kind does") };
    let (says, mm) = (stands(styles, one), |n: Option<i16>| millimetres(n.unwrap_or(0)));
    let form = Form::new("Room, lines and indents here").note(format!("What you empty is as all of the kind have it: {}", SORTS[sort(one)].0))
        .text("Room above, in points:", &points(says.above.unwrap_or(0))).text("Room below, in points:", &points(says.below.unwrap_or(0)))
        .text("A line: 120 % of what is needed, 14 pt, or 14 pt+", &says.line.map_or(String::new(), line));
    let form = if aside(one) { form.text("In from the left, in mm:", &mm(says.left)).text("In from the right, in mm:", &mm(says.right)).text("The first line farther in, in mm; -10: less far", &mm(says.first)) } else { form };
    let form = if near(one) { form.tick("No room between it and others of the kind", says.close == Some(true)) } else { form };
    Ok(form.tick("All of it as the kind has it", false))
}
/// What was answered of them, or what is wrong with it. What was not touched stays as each has it.
pub fn stood(form: &Form, styles: &Styles, paragraphs: &[Paragraph]) -> Result<Stand, &'static str> {
    let (bare, aside) = (self::stand(styles, paragraphs)?, paragraphs.iter().any(aside));
    let (last, near) = (if aside { 6 } else { 3 }, asked(paragraphs).is_some_and(near));
    if form.ticked(last + usize::from(near)) { return Ok(Stand { all: true, ..Stand::default() }); }
    let mut stand = Stand { close: (near && form.ticked(last) != bare.ticked(last)).then(|| Some(form.ticked(last))), ..Stand::default() };
    // A unit may be typed too.
    let typed = |at: usize, unit: &str| Some(form.typed(at).trim()).filter(|text| *text != bare.typed(at)).map(|text| String::from(text.strip_suffix(unit).unwrap_or(text).trim_end()));
    macro_rules! put { ($($field:ident $at:literal $unit:literal $read:expr, $wrong:literal);+) => { $(if let Some(text) = typed($at, $unit) { stand.$field = Some(if text.is_empty() { None } else { Some($read(&text).ok_or($wrong)?) }); })+ } }
    put!(above 0 "pt" from_points, "room is a number of points, as 6 or 7.5"; below 1 "pt" from_points, "room is a number of points, as 6 or 7.5"; line 2 "" from_line, "a line is as 120 %, 14 pt, or 14 pt+ for no less");
    if aside { put!(left 3 "mm" from_millimetres, "a number of millimetres, as 10 or 12.5"; right 4 "mm" from_millimetres, "a number of millimetres, as 10 or 12.5"; first 5 "mm" from_millimetres, "a number of millimetres, as 10 or -10"); }
    let says = Says { above: stand.above.flatten(), below: stand.below.flatten(), line: stand.line.flatten(), left: stand.left.flatten(), right: stand.right.flatten(), first: stand.first.flatten(), ..Says::default() };
    if says.sound() { Ok(stand) } else { Err("50 to 500 %, 500 pt of room, 300 mm; first line 100") }
}

/// The dialog of where tabs lead to: the stops of the first paragraph that can have any.
pub fn stops(styles: &Styles, paragraphs: &[Paragraph]) -> Result<Form, &'static str> {
    let Some(one) = paragraphs.iter().find(|p| stops::takes(p)) else { return Err("There are no tab stops in code and in what is kept as it is") };
    Ok(Form::new("Tab stops").note("As 25, 80 middle, 120 decimal, 160 right dots, or line".into())
        .text("The stops here, in mm from where the text begins:", &stops::told(stops::of(one)))
        .text("Behind them, all over the document, at every, in mm:", &tenths(styles.step)))
}
/// What was answered of them: other stops, another distance, or what is wrong.
pub fn stopped(form: &Form, styles: &Styles, paragraphs: &[Paragraph]) -> Result<(Option<Stops>, Option<u16>), &'static str> {
    let bare = stops(styles, paragraphs)?;
    let typed = |at: usize| Some(form.typed(at).trim()).filter(|text| *text != bare.typed(at));
    let own = typed(0).map(stops::typed).transpose()?;
    let step = typed(1).map(|text| number(text.trim_end_matches("mm").trim_end()).filter(|step| stops::STEP.contains(step)).ok_or("Those at every so many mm: 1 to 200")).transpose()?;
    Ok((own, step))
}

/// The dialog of a table of so many columns, by how it is spread out.
pub fn spread(own: &Spread, columns: usize) -> Form {
    let whole = if own.columns.is_empty() { String::from("as wide as its words need") } else if own.part { format!("{} % of the text's width", tenths(own.whole() as u16)) } else { format!("{} mm wide", tenths(own.whole().min(65_535) as u16)) };
    let widths = own.columns.iter().map(|&wide| tenths(wide)).collect::<Vec<_>>().join(" ");
    let widths = if widths.is_empty() { widths } else { format!("{widths} {}", if own.part { "%" } else { "mm" }) };
    let stands = [(Align::Own, "Left"), (Align::Centre, "Middle"), (Align::Right, "Right")];
    Form::new("The table's columns, and where it stands").note(format!("{columns} column{}; the table is {whole}", if columns == 1 { "" } else { "s" }))
        .text("Their widths, as 30 50.5 mm or 25 75 %; empty: by words", &widths)
        .pick("It stands", stands.iter().map(|(_, name)| String::from(*name)).collect(), stands.iter().position(|(align, _)| *align == own.align).unwrap_or(0))
        .text("In from the left, in mm; -2: out of the text", &millimetres(own.indent))
}
/// What was answered of it. One width is that of each column.
pub fn spread_out(form: &Form, columns: usize) -> Result<Spread, String> {
    let typed = form.typed(0).trim();
    let part = typed.contains('%');
    let bare = typed.replace("mm", " ").replace('%', " ");
    let all = match (bare.trim(), numbers(&bare)) {
        ("", _) => Vec::new(),
        (_, Some(all)) if all.len() == columns => all,
        (one, all) => match number(one).or(all.filter(|all| all.len() == 1).map(|all| all[0])) { Some(one) => alloc::vec![one; columns], None => return Err(format!("{columns} numbers are needed, or one for all")) },
    };
    let range = if part { PART } else { COLUMN };
    if all.iter().any(|wide| !range.contains(wide)) { return Err("a column is 1 to 1000 mm wide, or 1 to 100 %".into()); }
    let align = [Align::Own, Align::Centre, Align::Right][form.picked(1).min(2)];
    let indent = match form.typed(2).trim().trim_end_matches("mm") { "" => 0, typed => from_millimetres(typed).ok_or("a number of millimetres, as 10 or -2")? };
    Spread { columns: all, part, align, indent }.sound().ok_or_else(|| "at most 200 mm in or out".into())
}
