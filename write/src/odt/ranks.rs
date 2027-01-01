//! The numbers of headings in an OpenDocument text (000-APP-0376): the outline says for each level how they are written and where
//! its lines begin (OpenDocument 1.3, part 3, 16.36 and 19.863), and a heading may say that it has none or begins anew. How they
//! come out is as LibreOffice has it.
use crate::docx::numbering::pictured;
use super::styles::{bare, Counts, Styles, LISTED, NUMBERS};
use crate::doc::*;
use crate::headings::{plain, ranked, replaced, stands, Gap, Rule, Rules, Short, LEVELS};
use crate::office::ranks::{settle, without, Counted};
use crate::signs::{self, Part};
use crate::office::xml::{added, attributes, children, escaped, find, first, past, put, text as written, value, Attributes};
use crate::styles::HEADING;
use alloc::collections::BTreeSet;
use alloc::collections::BTreeMap;
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;
use mind::numbers::Form;
use mind::package::{owned, said};
use mind::xml::{local, Event, Reader, Tag};

pub const OUTLINE: &str = "text:outline-style";
/// The space of names of what LibreOffice says more.
const MORE: (&str, &str) = ("loext", "urn:org:documentfoundation:names:experimental:office:xmlns:loext:1.0");
/// The ways to write a number; those after the fifth have the names that LibreOffice gives them.
const FORMS: [(Form, &str); 10] = [
    (Form::Decimal, "1"), (Form::Roman, "I"), (Form::LowerRoman, "i"), (Form::Letter, "A"), (Form::LowerLetter, "a"),
    (Form::Zero, "01, 02, 03, ..."), (Form::Russian, "А, Б, .., Аа, Аб, ... (ru)"), (Form::LowerRussian, "а, б, .., аа, аб, ... (ru)"), (Form::Ordinal, "1st"), (Form::Signs, "*, †, ‡, §, **, ††, ..."),
];

/// How the numbers of a level are written, and where the lines of it begin.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Sign { /** None: no number is shown. */ form: Option<Form>, /** Its form is one that is known here. */ known: bool, /** After the last letter each is there twice, and not two of them. */ twice: bool, /** All its numbers are in common figures, whatever their levels say. */ legal: bool, /** With a `%1` for the number of the first level, and so on. */ text: String, pub start: u32, gap: Gap, pub begins: [i16; 2], /** That is said in the newer way, which stands before what the style behind a heading's says. */ pub aligned: bool, /** The small picture it has instead of a number. */ bullet: Option<char> }
/// Those of the lists' styles, by their names; without one those of the headings.
pub type Signs = BTreeMap<String, Vec<Sign>>;

impl Sign {
    // How its numbers are written in a level whose are all in common figures; none: as it says itself.
    fn common(&self, legal: bool) -> Option<Form> { self.form.filter(|form| legal && *form != Form::Zero).map(|_| Form::Decimal) }
    fn write(&self, number: u32) -> String {
        // Two letters and more for the numbers after the last one.
        let letters = |all: &[char], big: bool| {
            let (mut left, mut out, count) = (number, Vec::new(), all.len() as u32);
            while left > 0 { out.push(all[((left - 1) % count) as usize]); left = (left - 1) / count; }
            out.iter().rev().enumerate().flat_map(|(nth, c)| if big && nth > 0 { c.to_lowercase().collect::<Vec<_>>() } else { [*c].into() }).collect()
        };
        match self.form {
            Some(form @ (Form::Letter | Form::LowerLetter)) if !self.twice && number > 26 => letters(&(1..=26).filter_map(|n| form.write(n).chars().next()).collect::<Vec<_>>(), false),
            Some(form @ (Form::Russian | Form::LowerRussian)) if number > 29 => letters(&(1..=29).filter_map(|n| form.write(n).chars().next()).collect::<Vec<_>>(), form == Form::Russian),
            Some(form) => form.write(number),
            None => String::new(),
        }
    }
}

/// Adds the ones a part of the file has.
pub fn signs(xml: &str, all: &mut Signs) {
    let (mut reader, mut now): (Reader, Option<(String, Vec<Sign>)>) = (Reader::new(xml.as_bytes()), None);
    while let Some(event) = reader.next() {
        let tag = match event {
            Event::Start(tag) => tag,
            Event::End(name) if matches!(local(name), b"list-style" | b"outline-style") => { if let Some((name, levels)) = now.take() { all.insert(name, shown(levels)); } continue; }
            _ => continue,
        };
        let number = |name: &str| said(&tag, name).and_then(|value| value.parse::<u32>().ok());
        match local(tag.name) {
            b"list-style" | b"outline-style" => { let name = if local(tag.name) == b"list-style" { owned(&tag, "name") } else { String::new() }; if tag.empty { all.insert(name, Vec::new()); } else { now = Some((name, Vec::new())); } }
            name @ (b"outline-level-style" | b"list-level-style-number" | b"list-level-style-bullet" | b"list-level-style-image") => {
                let Some((_, levels)) = &mut now else { continue };
                let nth = number("level").unwrap_or(1).clamp(1, 32) as usize;
                if levels.len() < nth { levels.resize(nth, Sign { start: 1, known: true, ..Sign::default() }); }
                let format = said(&tag, "num-format").unwrap_or("");
                let form = FORMS.iter().find(|(_, name)| *name == format).map(|(form, _)| *form);
                let mut sign = Sign { form: form.or((!format.is_empty()).then_some(Form::Decimal)), known: form.is_some() || format.is_empty(), twice: said(&tag, "num-letter-sync") == Some("true"), legal: said(&tag, "is-legal") == Some("true"), start: number("start-value").unwrap_or(1), gap: Gap::Nothing, ..Sign::default() };
                match name {
                    b"list-level-style-bullet" => sign.bullet = owned(&tag, "bullet-char").chars().next().filter(|c| !c.is_whitespace()),
                    // A picture stands before its items.
                    b"list-level-style-image" => sign.bullet = Some('•'),
                    _ => sign.text = told(&tag, nth),
                }
                levels[nth - 1] = sign;
            }
            b"list-level-properties" => if let Some(sign) = now.as_mut().and_then(|(_, levels)| levels.last_mut()) { (sign.gap, sign.begins) = placed(&tag); },
            b"list-level-label-alignment" => if let Some(sign) = now.as_mut().and_then(|(_, levels)| levels.last_mut()) {
                sign.gap = match said(&tag, "label-followed-by") { Some("space") => Gap::Space, Some("nothing") => Gap::Nothing, _ => Gap::Tab };
                sign.begins = ["margin-left", "text-indent"].map(|name| said(&tag, name).map_or(0, super::looks::tenths));
                sign.aligned = true;
            },
            // The letters of its bullet may be small pictures.
            b"text-properties" => if let Some(sign) = now.as_mut().and_then(|(_, levels)| levels.last_mut()) {
                let font = said(&tag, "font-name").or(said(&tag, "font-family")).unwrap_or("").trim_matches(|c| matches!(c, '\'' | '"'));
                sign.bullet = sign.bullet.map(|c| pictured(font, c as u32));
            },
            b"body" | b"master-styles" => return,
            _ => {}
        }
    }
}
/// A part of a file with the name space of LibreOffice's own words in it, if it has such.
pub fn declared(xml: String) -> String { if xml.contains(" loext:num-list-format=") { crate::office::xml::spaced(xml, &[MORE]) } else { xml } }

/// An item around another: how many are around it, its number, and how its list writes that.
pub type Outer = (usize, u32, Form);
/// What a list of a style begins its items with at a level, whether these have numbers or not. `around`: the item that stands at a level.
pub fn begins(levels: &[Sign], level: usize, numbered: bool, around: &dyn Fn(usize) -> Option<Outer>) -> Option<signs::Signs> {
    let level = level.min(levels.len().checked_sub(1)?);
    let own = &levels[level];
    if let Some(c) = own.bullet { return signs::Signs::new(pictured("", c as u32).encode_utf8(&mut [0; 4]), Form::Decimal).filter(|_| !numbered); }
    let written = |level: usize| levels.get(level).map_or(String::new(), |sign| { let now = around(level).map_or(sign.start, |(_, number, _)| number); sign.common(own.legal).map_or_else(|| sign.write(now), |form| form.write(now)) });
    let outer = |level: usize| around(level).filter(|(_, number, form)| form.write(*number) == written(level)).map(|(nth, ..)| nth);
    signs::taken(own.text.trim(), level, own.common(own.legal).or(own.form).unwrap_or(Form::Decimal), written, outer)
}
/// The levels of a new style of lists whose items begin with these signs: the list's own one, and how those of the items around have
/// their numbers; `around`: the level of each of these and its own signs, if it has numbers.
pub fn listing(own: &signs::Signs, numbered: bool, level: usize, around: &[Option<(usize, Form)>], from: u32) -> Vec<(usize, String)> {
    let mut all: Vec<(usize, String)> = around.iter().flatten().filter(|_| own.nests()).map(|&(at, form)| (at, leveling(at, &format!("%{}.", at + 1), form, &[], 360))).collect();
    let text = signs::replaced(own.text.text(), |part| Some(match part { Part::Own => format!("%{}", level + 1), Part::Outer(nth) => around.get(nth).copied().flatten().map_or(String::new(), |(at, _)| format!("%{}", at + 1)) }));
    let room = own.room(from);
    let named: Vec<usize> = around.iter().flatten().map(|one| one.0).collect();
    // A level between them that has no number is to show none there.
    if own.nests() { all.extend((0..level).filter(|at| !named.contains(at)).map(|at| (at, bulleted(at, signs::BULLETS[at % signs::BULLETS.len()], 360)))); }
    let mut one = text.chars();
    all.push((level, match (numbered, one.next(), one.next()) { (false, Some(c), None) => bulleted(level, c, room), _ => leveling(level, &text, if numbered { own.form } else { Form::Nothing }, &named, room) }));
    all
}
/// A level of a list with a bullet; `room`: how far its words stand from that, in twentieths of a point.
pub fn bulleted(level: usize, c: char, room: i32) -> String { format!("<text:list-level-style-bullet text:level=\"{}\" text:bullet-char=\"{}\">{}</text:list-level-style-bullet>", level + 1, escaped(&String::from(c)), stood(level, room)) }
/// One with numbers; `text`: `%1` is the number of the first level; `named`: the levels that have numbers beside its own.
pub fn leveling(level: usize, text: &str, form: Form, named: &[usize], room: i32) -> String {
    let mut own = Attributes::new();
    put(&mut own, "text:level", &format!("{}", level + 1));
    worded(&mut own, text, level, form, &|other| named.contains(&other));
    format!("<text:list-level-style-number{}>{}</text:list-level-style-number>", written(&own), stood(level, room))
}
fn stood(level: usize, room: i32) -> String {
    let (left, room) = (0.25 * (level + 2) as f32, room as f32 / 1440.0);
    let room = format!("{:.4}", room.min(left));
    format!("<{PLACES} {MODE}=\"label-alignment\"><{BESIDE} text:label-followed-by=\"listtab\" text:list-tab-stop-position=\"{left}in\" fo:text-indent=\"-{}in\" fo:margin-left=\"{left}in\"/></{PLACES}>", room.trim_end_matches('0').trim_end_matches('.'))
}
// Where the lines of a level begin and what stands behind its number, as it was said before there was a word for either.
fn placed(tag: &Tag) -> (Gap, [i16; 2]) {
    let [before, wide, apart] = ["space-before", "min-label-width", "min-label-distance"].map(|name| said(tag, name).map_or(0, super::looks::tenths));
    (if wide > 0 { Gap::Tab } else if apart > 0 { Gap::Space } else { Gap::Nothing }, [before.saturating_add(wide), wide.saturating_neg()])
}
// What is around the number of a level: as LibreOffice says it, or by what is before and after it and how many levels are shown.
fn told(tag: &Tag, level: usize) -> String {
    let mut out = String::new();
    let mut put = |words: &str| { if out.ends_with('%') && words.starts_with(|c| matches!(c, '1'..='9')) { out.push('\u{2060}'); } out.push_str(words); };
    let Some(format) = said(tag, "num-list-format").map(|_| owned(tag, "num-list-format")) else {
        let from = level + 1 - said(tag, "display-levels").and_then(|n| n.parse::<usize>().ok()).unwrap_or(1).clamp(1, level);
        put(&owned(tag, "num-prefix"));
        put(&(from..=level.min(9)).map(|level| format!("%{level}")).collect::<Vec<_>>().join("."));
        return out + &owned(tag, "num-suffix");
    };
    let (mut rest, mut named) = (format.as_str(), [false; 10]);
    while let Some(at) = rest.find('%') {
        put(&rest[..at]);
        let digits = rest[at + 1..].bytes().take_while(u8::is_ascii_digit).count();
        let is = (digits > 0 && rest[at + 1 + digits..].starts_with('%')).then(|| &rest[at..at + 1 + digits]);
        // There are no more than nine levels here, and each is named once: after that the signs are what they are.
        let one = is.and_then(|is| is[1..].parse::<usize>().ok()).filter(|_| digits == 1);
        if one.is_some_and(|level| core::mem::replace(&mut named[level], true)) { put("%"); put(&is.unwrap_or("")[1..]); put("%"); } else { put(is.map_or("%", |is| if digits == 1 { is } else { "" })); }
        rest = &rest[at + is.map_or(1, |is| is.len() + 1)..];
    }
    put(rest);
    out
}
// A level that shows no number leaves out what stands behind that for the levels after it, and itself shows none of those above.
fn shown(levels: Vec<Sign>) -> Vec<Sign> {
    let mut all = levels.clone();
    for sign in &mut all {
        let none = sign.form.is_none();
        for (nth, _) in levels.iter().enumerate().take(9).filter(|(_, other)| none || other.form.is_none()) {
            let Some(at) = sign.text.find(&format!("%{}", nth + 1)) else { continue };
            let to = sign.text[at + 2..].match_indices('%').map(|(to, _)| at + 2 + to).find(|&to| sign.text.as_bytes().get(to + 1).is_some_and(|c| (b'1'..=b'9').contains(c))).unwrap_or(at + 2);
            sign.text.replace_range(at..to, "");
        }
    }
    all
}

/// The numbers of a text or a list so far, level by level.
#[derive(Clone, Default)]
pub struct Count { now: Vec<Option<u32>> }
impl Count {
    pub fn next(&mut self, level: usize, start: Option<u32>, signs: &[Sign]) {
        if self.now.len() <= level { self.now.resize(level + 1, None); }
        self.now.truncate(level + 1);
        let first = |level: usize| signs.get(level).map_or(1, |sign| sign.start);
        // A level that was left out is at its beginning.
        for (upper, now) in self.now[..level].iter_mut().enumerate() { now.get_or_insert(first(upper)); }
        let first = first(level);
        self.now[level] = Some(start.unwrap_or_else(|| self.now[level].map_or(first, |now| now.saturating_add(1))));
    }
    /// How it is written on that level.
    pub fn said(&self, level: usize, signs: &[Sign]) -> Option<String> {
        let own = signs.get(level)?;
        let number = |level: usize| signs.get(level).map_or(String::new(), |sign| { let now = self.now.get(level).copied().flatten().unwrap_or(sign.start); sign.common(own.legal).map_or_else(|| sign.write(now), |form| form.write(now)) });
        Some(replaced(&own.text, |level| Some(number(level)))).filter(|text| !text.is_empty())
    }
}

/// What a heading says of its number, by the name of its style and what stands behind that: none if it is not counted with the
/// others, and the number it begins anew with if it does. `heading`: it is one, and not only of such a style.
pub fn says(face: &str, styles: &Styles, heading: bool) -> Option<Option<Again>> {
    if !has_numbers(heading, styles.counts(bare(face))) { return None; }
    let more = face.split_once(' ').map_or(String::new(), |(_, more)| format!("<x {more}/>"));
    let Some(tag) = first(&more) else { return Some(None) };
    if said(&tag, NUMBERS[0]) == Some("true") { None } else { Some(again(&tag)) }
}
/// Where numbers begin anew: with this one, or with the first of the level.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Again { From(u32), First }
pub fn again(tag: &Tag) -> Option<Again> { said(tag, NUMBERS[2]).and_then(|start| start.parse().ok()).map(Again::From).or((said(tag, NUMBERS[1]) == Some("true")).then_some(Again::First)) }
impl Again { pub fn number(self, level: usize, signs: &[Sign]) -> u32 { match self { Again::From(number) => number, Again::First => signs.get(level).map_or(1, |sign| sign.start) } } }

/// The numbers of a document's headings become its own. `levels`: those that have a rule, if that is known.
pub fn read(document: &mut Document, styles: &Styles, levels: Option<[bool; LEVELS]>) {
    let outline = &styles.outline;
    let mut rules: Rules = core::array::from_fn(|level| rule(outline.get(level)));
    for level in 0..LEVELS { if rules[level].is_none() { without(&mut rules, level); } }
    if plain(&rules).iter().all(Option::is_none) { return; }
    let (mut count, mut counted, mut there) = (Count::default(), Counted::new(), [(false, false); LEVELS]);
    for (at, paragraph) in document.paragraphs.iter().enumerate() {
        let there_is = stands(document, paragraph);
        // Those in something kept are counted too, and have no number here.
        for (_, look) in paragraph.rich.spans() {
            if let Some(Thing::Kept(kept)) = document.get(look.object).filter(|_| there_is && paragraph.kind == Kind::Kept) { within(&kept.file, styles, &mut count); }
        }
        // One in a list has the number of its item.
        if paragraph.within.iter().any(|frame| matches!(frame, Frame::Item(_))) { continue; }
        let face = match document.get(paragraph.face) { Some(Thing::Style(face)) => face.as_str(), _ => "" };
        let own = ranked(paragraph);
        if let Some(level) = own.filter(|_| there_is) { there[level].0 = true; }
        let Some(anew) = says(face, styles, own.is_some()) else { continue };
        let rank = styles.rank(bare(face));
        let deep = own.map_or(rank.unwrap_or(0), |level| rank.filter(|&deep| deep >= LEVELS).unwrap_or(level));
        // One that was taken out is not counted, and may come back.
        if !there_is { if own == Some(deep) { counted.insert(at, None); } continue; }
        count.next(deep, anew.map(|anew| anew.number(deep, outline)), outline);
        if let Some(level) = own.filter(|&level| level == deep) { there[level].1 = true; counted.insert(at, Some(count.said(deep, outline).unwrap_or_default())); }
    }
    // A level that has none that is counted does not count, but where those below show its number.
    for level in 0..LEVELS {
        let none = !there[level].1 && (there[level].0 || styles.counts(&document.source.named[HEADING + level]) == Counts::None);
        let idle = none && (rules[level].is_some_and(|rule| rule.text.text().is_empty()) || there[level + 1..].iter().all(|there| !there.1));
        if levels.map_or(idle, |levels| !levels[level]) { without(&mut rules, level); }
    }
    settle(document, rules, &counted);
}
// The rule of a level; none if it cannot be said here.
fn rule(sign: Option<&Sign>) -> Option<Rule> {
    let Some(sign) = sign else { return Some(Rule { form: Form::Nothing, ..Rule::default() }) };
    if !sign.known { return None; }
    Some(Rule { text: Short::of(&sign.text)?, form: sign.common(sign.legal).or(sign.form).unwrap_or(Form::Nothing), start: u16::try_from(sign.start).ok()?, gap: sign.gap, through: false })
}
// The headings in a part of the file are counted.
fn within(raw: &str, styles: &Styles, count: &mut Count) {
    let (mut reader, mut lists) = (Reader::new(raw.as_bytes()), 0usize);
    while let Some(event) = reader.next() {
        let tag = match event { Event::Start(tag) => tag, Event::End(name) => { if local(name) == b"list" { lists = lists.saturating_sub(1); } continue; } _ => continue };
        let name = owned(&tag, "style-name");
        let deep = match local(tag.name) {
            b"tracked-changes" | b"note" | b"annotation" if !tag.empty => { past(&mut reader, tag.name); continue; }
            b"frame" if tag.name.starts_with(b"draw:") && !tag.empty => { past(&mut reader, tag.name); continue; }
            b"list" => { lists += usize::from(!tag.empty); continue; }
            b"h" => Some(said(&tag, "outline-level").and_then(|level| level.parse::<usize>().ok()).unwrap_or(1).clamp(1, 32) - 1),
            b"p" => styles.rank(&name).or(Some(0)),
            _ => continue,
        };
        let Some(deep) = deep.filter(|_| lists == 0 && said(&tag, NUMBERS[0]) != Some("true") && has_numbers(local(tag.name) == b"h", styles.counts(&name))) else { continue };
        count.next(deep, again(&tag).map(|anew| anew.number(deep, &styles.outline)), &styles.outline);
    }
}

/// The rules as a file can say them, and whether they number the same: a number between dashes is one with dashes around it, and a
/// level that shows only the numbers of those above it has figures too. That a level goes on over those above it, or names one twice,
/// nobody can say there.
pub fn sayable(rules: &Rules) -> (Rules, bool) {
    let dashed = |level: usize| rules.get(level).copied().flatten().filter(|rule| rule.form == Form::Dashes).map(|_| format!("- %{} -", level + 1));
    let mut same = true;
    let rules = rules.map(|rule| rule.map(|rule| {
        let mut named = [false; 9];
        let text = replaced(rule.text.text(), |level| if core::mem::replace(&mut named[level], true) { same = false; Some(String::new()) } else { dashed(level) });
        same &= !rule.through;
        let form = if rule.form == Form::Dashes || rule.form == Form::Nothing && named.contains(&true) { Form::Decimal } else { rule.form };
        Rule { text: Short::of(&text).unwrap_or(rule.text), form, through: false, ..rule }
    }));
    (rules, same)
}
/// The styles of a file with an outline that counts by these rules; where the lines of its levels begin stays as it is.
pub fn outlined(xml: &str, rules: &Rules) -> String {
    let old = find(xml, OUTLINE);
    let (tag, inner) = old.as_ref().map_or((format!("<{OUTLINE} style:name=\"Outline\">"), ""), |old| (xml[old.tag.clone()].trim_end_matches('>').trim_end_matches('/').into(), &xml[old.inside.clone()]));
    let tag = if tag.ends_with('>') { tag } else { tag + ">" };
    let had = |level: usize| children(inner).into_iter().map(|(_, whole)| whole).find(|whole| first(whole).and_then(|tag| said(&tag, "level").and_then(|n| n.parse::<usize>().ok())) == Some(level + 1));
    let mut out = tag;
    for level in 0..10 {
        match had(level) { Some(old) if level >= LEVELS => out += old, None if level >= LEVELS => {} old => out += &leveled(level, rules, old) }
    }
    out += &format!("</{OUTLINE}>");
    let out = match old { Some(old) => [&xml[..old.whole.start], &out, &xml[old.whole.end..]].concat(), None => added(xml, "office:styles", "office:automatic-styles", &out) };
    declared(out)
}
const PLACES: &str = "style:list-level-properties";
const BESIDE: &str = "style:list-level-label-alignment";
const MODE: &str = "text:list-level-position-and-space-mode";
// What a level says of its numbers: `text` has `%1` for that of the first level; `there`: which of the others have numbers.
fn worded(own: &mut Attributes, text: &str, level: usize, form: Form, there: &dyn Fn(usize) -> bool) {
    let name = if form == Form::Nothing { "" } else { FORMS.iter().find(|(one, _)| *one == form).map_or("1", |(_, name)| *name) };
    // What is before the first number, which levels are named, and what is after the last one.
    let (mut named, mut plain) = (Vec::new(), format!("%{}", level + 1));
    let format = replaced(text, |other| { named.push(other); Some(format!("%{}%", other + 1)) });
    if let (Some(from), Some(to)) = (named.first(), named.last()) {
        let (from, to) = (text.find(&format!("%{}", from + 1)).unwrap_or(0), text.rfind(&format!("%{}", to + 1)).unwrap_or(0) + 2);
        let (before, after) = (&text[..from], &text[to..]);
        put(own, "style:num-prefix", &escaped(before));
        put(own, "style:num-suffix", &escaped(after));
        let shown = (level + 1).saturating_sub(named[0]).max(1);
        if shown > 1 { put(own, "text:display-levels", &format!("{shown}")); }
        let all = (named[0]..=level).filter(|&other| other == level || there(other)).map(|other| format!("%{}", other + 1)).collect::<Vec<_>>().join(".");
        plain = [before, &all, after].concat();
    } else if name.is_empty() { put(own, "style:num-prefix", &escaped(text)); plain = text.into(); }
    own.retain(|(name, value)| !value.is_empty() || !name.starts_with("style:num-"));
    put(own, "style:num-format", name);
    // Only LibreOffice's own word says any other.
    if plain != text { put(own, "loext:num-list-format", &escaped(&format)); }
    if matches!(form, Form::Letter | Form::LowerLetter) { put(own, "style:num-letter-sync", "true"); }
}
// One of its levels, made of the one the file has.
fn leveled(level: usize, rules: &Rules, old: Option<&str>) -> String {
    let rule = rules[level].unwrap_or(Rule { form: Form::Nothing, gap: Gap::Nothing, ..Rule::default() });
    let text = rule.text.text();
    let mut own = old.and_then(first).map(|tag| attributes(&tag)).unwrap_or_default();
    own.retain(|(name, _)| !matches!(name.as_str(), "loext:num-list-format" | "loext:is-legal" | "style:num-prefix" | "style:num-suffix" | "style:num-format" | "style:num-letter-sync" | "text:display-levels" | "text:start-value"));
    put(&mut own, "text:level", &format!("{}", level + 1));
    worded(&mut own, text, level, rule.form, &|other| rules[other].is_some_and(|rule| rule.form != Form::Nothing));
    if rule.start != 1 { put(&mut own, "text:start-value", &format!("{}", rule.start)); }
    let inner = old.map_or("", crate::office::xml::inside);
    let (mut places, mut rest) = (None, String::new());
    for (name, whole) in children(inner) { if name == PLACES { places = Some(whole); } else { rest += whole; } }
    let was = places.and_then(first);
    let mut around = was.as_ref().map(attributes).unwrap_or_default();
    let beside = places.and_then(|places| children(crate::office::xml::inside(places)).into_iter().find(|(name, _)| *name == BESIDE)).and_then(|(_, whole)| first(whole)).map(|tag| attributes(&tag));
    let mut beside = beside.unwrap_or_else(|| {
        let [left, first] = was.as_ref().map_or([0; 2], |tag| placed(tag).1);
        if [left, first] == [0; 2] { Vec::new() } else { [("fo:text-indent", first), ("fo:margin-left", left)].map(|(name, at)| (name.into(), crate::styles::millimetres(at) + "mm")).into() }
    });
    around.retain(|(name, _)| !matches!(name.as_str(), "text:space-before" | "text:min-label-width" | "text:min-label-distance"));
    put(&mut around, MODE, "label-alignment");
    if rule.gap != Gap::Tab { beside.retain(|(name, _)| name != "text:list-tab-stop-position"); }
    put(&mut beside, "text:label-followed-by", match rule.gap { Gap::Tab => "listtab", Gap::Space => "space", Gap::Nothing => "nothing" });
    format!("<text:outline-level-style{}><{PLACES}{}><{BESIDE}{}/></{PLACES}>{rest}</text:outline-level-style>", written(&own), written(&around), written(&beside))
}

/// The styles of a file, of which these have the numbers of headings.
pub fn lifted(xml: &str, names: &BTreeSet<String>) -> String {
    let (mut out, mut from, mut reader) = (String::with_capacity(xml.len()), 0, Reader::new(xml.as_bytes()));
    while let Some(event) = reader.next() {
        let Event::Start(tag) = event else { continue };
        if local(tag.name) == b"automatic-styles" { break; }
        if tag.name != b"style:style" || said(&tag, "family") != Some("paragraph") || !names.contains(&owned(&tag, "name")) { continue; }
        let mut own = attributes(&tag);
        put(&mut own, LISTED, "Outline");
        out.extend([&xml[from..reader.start], "<style:style", &written(&own), if tag.empty { "/>" } else { ">" }]);
        from = reader.at();
    }
    out + &xml[from..]
}

/// How a file is to count its headings; `anew`: its outline is a new one.
#[derive(Clone, Copy, Debug, Default)]
pub struct Ranks { pub rules: Rules, pub anew: bool }
impl Ranks {
    /// Whether a paragraph is to be counted; none: that stays as it is. `face`: as the file has it.
    pub fn of(&self, paragraph: &Paragraph, face: &str, styles: &Styles) -> Option<bool> {
        if paragraph.within.iter().any(|frame| matches!(frame, Frame::Item(_))) { return None; }
        // One that is no heading may be of a style made for those, as the title of a list of contents.
        let Some(level) = ranked(paragraph) else { return ((self.anew || !styles.lifted.is_empty()) && styles.counts(bare(face)) == Counts::All).then_some(false) };
        match self.rules[level] { Some(_) => Some(paragraph.own.number.is_none()), None => (self.anew && self.rules.iter().any(Option::is_some)).then_some(false) }
    }
    /// Whether one of the file is so already.
    pub fn has(&self, paragraph: &Paragraph, face: &str, styles: &Styles) -> bool {
        let Some(want) = self.of(paragraph, face, styles) else { return true };
        let now = says(face, styles, ranked(paragraph).is_some());
        now.is_some() == want && !(self.anew && want && now != Some(None))
    }
}
/// Whether paragraphs have the numbers of headings; `heading`: they are some.
pub fn has_numbers(heading: bool, style: Counts) -> bool { style == Counts::All || heading && style == Counts::Headings }
/// A style of the document alone says so of its paragraphs, by its parts.
pub fn listed(own: &mut Attributes, want: Option<bool>, heading: bool, styles: &Styles) {
    match want {
        Some(true) => own.retain(|(name, _)| name != LISTED),
        Some(false) if value(own, LISTED).is_none() && has_numbers(heading, value(own, "style:parent-style-name").map_or(Counts::Headings, |parent| styles.counts(parent))) => own.push((LISTED.into(), String::new())),
        _ => {}
    }
}
