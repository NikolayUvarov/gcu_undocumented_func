//! The numbers of headings in a `.docx` text (000-APP-0376): those of each level are of a list and a level of it, by their style or
//! by what they say themselves (ECMA-376-1, 17.9). Most of a level's headings say which.
use super::styles::Styles;
use crate::doc::*;
use crate::headings::{level, ranked, replaced, stands, Gap, Places, Rule, Rules, Short, LEVELS};
use crate::office::ranks::{settle, without, Counted};
use crate::office::looks::Names;
use crate::styles::HEADING;
use alloc::collections::BTreeMap;
use alloc::format;
use alloc::string::String;
use mind::numbers::{Form, Mark, Numbers};

/// How a paragraph of a style says that it is of it.
fn of_style(name: &str) -> String { format!("<w:pStyle w:val=\"{}\"/>", crate::office::xml::escaped(name)) }
/// The place that a style gives its headings.
pub fn styled(styles: &Styles, numbers: &Numbers, name: &str) -> Option<(u32, usize)> { if name.is_empty() { None } else { known(styles, numbers, &of_style(name)) } }
fn known(styles: &Styles, numbers: &Numbers, raw: &str) -> Option<(u32, usize)> { styles.dress(raw, numbers).place.filter(|&(list, level)| numbers.level(list, level).is_some()) }
/// Whether two places are counted as one.
pub fn same(numbers: &Numbers, a: (u32, usize), b: (u32, usize)) -> bool { a.1 == b.1 && numbers.joined(a.0, b.0) }

/// The numbers of a document's headings become its own. `names`: the styles of its kinds; `only`: levels that may have some.
pub fn read(document: &mut Document, styles: &Styles, numbers: &Numbers, names: &Names, only: [bool; LEVELS]) -> Places {
    let none = [None; LEVELS];
    if numbers.lists.is_empty() { return none; }
    let mut faces: BTreeMap<Id, Option<(u32, usize)>> = BTreeMap::new();
    let mut place = |document: &Document, face: Id| *faces.entry(face).or_insert_with(|| known(styles, numbers, match document.get(face) { Some(Thing::Style(raw)) => raw, _ => "" }));
    let mut votes: [BTreeMap<(u32, usize), usize>; LEVELS] = Default::default();
    for paragraph in &document.paragraphs { if let Some(level) = level(document, paragraph) { if let Some(place) = place(document, paragraph.face) { *votes[level].entry(place).or_default() += 1; } } }
    // Where no heading or as many of them say otherwise it is the style's.
    let mut places: Places = core::array::from_fn(|level| {
        let own = styled(styles, numbers, &names[HEADING + level]);
        let count = |place: &(u32, usize)| votes[level].get(place).copied().unwrap_or(0);
        votes[level].keys().fold(own, |best, place| if best.is_none_or(|best| count(place) > count(&best)) { Some(*place) } else { best })
    });
    if places == none { return none; }
    let mut rules: Rules = core::array::from_fn(|level| if only[level] { rule(&places, level, numbers) } else { None });
    for level in 0..LEVELS { if only[level] && places[level].is_some() && rules[level].is_none() { without(&mut rules, level); } }
    if rules.iter().all(Option::is_none) { return none; }
    // Every paragraph of these lists is counted, whatever it is.
    let (mut engine, mut counted) = (numbers.clone(), Counted::new());
    for (at, paragraph) in document.paragraphs.iter().enumerate() {
        // One that was taken out is not counted, and may come back.
        let is = |place: Option<(u32, usize)>| ranked(paragraph).is_some_and(|level| place.is_some_and(|place| places[level].is_some_and(|other| same(numbers, other, place))));
        if !stands(document, paragraph) { if is(place(document, paragraph.face)) { counted.insert(at, None); } continue; }
        // Those in something kept are counted too, and have no number here.
        for (_, look) in paragraph.rich.spans() {
            let Some(Thing::Kept(kept)) = document.get(look.object).filter(|_| paragraph.kind == Kind::Kept) else { continue };
            for says in super::contents::kinds(&kept.file) { if let Some((list, on)) = known(styles, numbers, &says) { engine.next(list, on); } }
        }
        let Some((list, on)) = place(document, paragraph.face) else { continue };
        let mark = engine.next(list, on);
        if !is(Some((list, on))) { continue; }
        counted.insert(at, match mark { Some(Mark::Bullet) => None, Some(Mark::Text(text)) => Some(text), None => Some(String::new()) });
    }
    settle(document, rules, &counted);
    for (place, rule) in places.iter_mut().zip(&document.styles.numbers) { if rule.is_none() { *place = None; } }
    places
}

/// The rule of a level by what its list says; none if there is no such rule.
fn rule(places: &Places, level: usize, numbers: &Numbers) -> Option<Rule> {
    let (list, at) = places[level]?;
    let own = numbers.level(list, at)?;
    let start = u16::try_from(numbers.start(list, at)?).ok()?;
    let gap = match own.gap { Some('\t') => Gap::Tab, Some(_) => Gap::Space, None => Gap::Nothing };
    if own.form == Form::Bullet {
        // Signs of a font of symbols have places of their own there.
        let text: String = own.text.chars().map(|c| if matches!(c, '\u{E000}'..='\u{F8FF}') { '•' } else { c }).filter(|c| *c != '%').collect();
        return Some(Rule { text: Short::of(&text)?, form: Form::Nothing, start, gap, through: false });
    }
    // The level of headings that a level of the list is.
    let upper = |named: usize| (0..LEVELS).find(|&other| places[other].is_some_and(|(of, on)| on == named && numbers.joined(of, list)));
    let through = match own.restart { Some(0) => at > 0, Some(after) if (after as usize) < at => return None, _ => false };
    let mut lost = false;
    let text = replaced(&own.text, |named| Some(if named == at { format!("%{}", level + 1) } else if named > at { String::new() } else {
        let form = numbers.level(list, named).map_or(Form::Decimal, |level| level.form);
        match upper(named) {
            Some(other) => { lost |= other >= level || own.legal && !matches!(form, Form::Decimal | Form::Nothing | Form::Bullet); format!("%{}", other + 1) }
            // One that no heading is of stays at its beginning.
            None => if own.legal && form != Form::Nothing { Form::Decimal } else { form }.write(numbers.start(list, named).unwrap_or(1)),
        }
    }));
    if lost { return None; }
    Some(Rule { text: Short::of(&text)?, form: if own.legal && own.form != Form::Nothing { Form::Decimal } else { own.form }, start, gap, through })
}

/// How a file is to count its headings.
#[derive(Clone, Copy, Debug, Default)]
pub struct Ranks { pub places: Places, /** The lists are made anew: a heading that has no number here has none in the file. */ pub anew: bool }

/// What a heading is to say of its place in the lists.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub enum Rank { #[default] /** What it says. */ Kept, /** None at all. */ Nowhere, /** Not this one. */ Not((u32, usize)), At((u32, usize)) }

impl Ranks {
    pub fn of(&self, paragraph: &Paragraph) -> Rank {
        // The title of a list of contents is of a style made of that of headings.
        if matches!(paragraph.kind, Kind::Contents(_)) && (self.anew || paragraph.face == 0) { return Rank::Nowhere; }
        let Some(level) = ranked(paragraph) else { return Rank::Kept };
        match self.places[level] {
            Some(place) if paragraph.own.number.is_none() => Rank::At(place),
            _ if self.anew => Rank::Nowhere,
            Some(place) => Rank::Not(place),
            None => Rank::Kept,
        }
    }
}
impl Rank {
    /// Whether one that is there is so.
    pub fn has(self, numbers: &Numbers, now: Option<(u32, usize)>) -> bool {
        match self { Rank::Kept => true, Rank::Nowhere => now.is_none(), Rank::Not(place) => now.is_none_or(|now| !same(numbers, now, place)), Rank::At(place) => now.is_some_and(|now| same(numbers, now, place)) }
    }
}
