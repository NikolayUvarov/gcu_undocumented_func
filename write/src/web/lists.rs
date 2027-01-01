//! Lists that a page has in other ways than HTML's (258-APP-0353): Word gives each item as a paragraph with its sign in its
//! words, and Google Docs an inner list as one of its own after the outer. No system calls: tested on the host by
//! tests/write_web_host.rs.
use super::tags::Tag;
use super::walk::Walk;
use crate::doc::*;
use crate::signs::{Signs, BULLETS};
use alloc::string::String;
use alloc::vec::Vec;
use mind::css::{declared, number};
use mind::numbers::Form;

/// Inner lists that are told apart.
const LEVELS: usize = 16;
/// The longest sign of an item, in bytes.
const SIGN: usize = 24;

/// Of which list something is, and how deep in it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Lead { key: u32, level: u8 }

/// A list of Google Docs: a class says it.
pub fn list(tag: &Tag) -> Option<Lead> {
    let class = tag.raw("class")?.split_ascii_whitespace().find(|class| class.starts_with("lst-"))?;
    let (name, level) = class.rsplit_once('-')?;
    Some(Lead { key: number(3, name.as_bytes()), level: level.parse().ok()? })
}

/// An item of Word: its style says of which list it is, or how far it stands from the edge.
pub fn paragraph(tag: &Tag) -> Option<Lead> {
    let style = tag.get("style").unwrap_or_default();
    let said = |name: &[u8]| declared(style.as_bytes()).filter(|(own, _)| own.eq_ignore_ascii_case(name)).last().and_then(|(_, value)| core::str::from_utf8(value).ok());
    if let Some(list) = said(b"mso-list") {
        let (mut key, mut level) = (0u32, None);
        for part in list.split_ascii_whitespace() { match part.strip_prefix("level").and_then(|level| level.parse::<u8>().ok()) { Some(n) => level = n.checked_sub(1), None => key = key.wrapping_mul(31).wrapping_add(number(4, part.as_bytes())) } }
        return level.map(|level| Lead { key, level });
    }
    if !tag.raw("class")?.split_ascii_whitespace().any(|class| class.starts_with("MsoList")) { return None; }
    let points = said(b"margin-left").and_then(|far| far.trim().strip_suffix("pt")?.parse::<f32>().ok()).unwrap_or(36.0);
    Some(Lead { key: 0, level: (points / 36.0 - 0.5).clamp(0.0, LEVELS as f32) as u8 })
}

/// What a list, or its first item, says that its items begin with: in a style, or by the letter HTML has for it.
pub fn signs(tag: &Tag, numbers: bool) -> Option<Signs> {
    let style = tag.get("style").unwrap_or_default();
    let said = |name: &[u8]| declared(style.as_bytes()).filter(|(own, _)| own.eq_ignore_ascii_case(name)).last().and_then(|(_, value)| core::str::from_utf8(value).ok());
    let bullet = |word: &str| ["disc", "circle", "square"].iter().position(|name| name.eq_ignore_ascii_case(word)).and_then(|nth| Signs::new(BULLETS[nth].encode_utf8(&mut [0; 4]), Form::Decimal));
    let form = |word: &str| Some(match &word.to_ascii_lowercase()[..] { "decimal-leading-zero" => Form::Zero, "lower-alpha" | "lower-latin" => Form::LowerLetter, "upper-alpha" | "upper-latin" => Form::Letter, "lower-roman" => Form::LowerRoman, "upper-roman" => Form::Roman, "decimal" => Form::Decimal, _ => return None });
    let counted = |form| Signs::new("%n.", form);
    if let Some(value) = said(b"list-style-type").or_else(|| said(b"list-style")) {
        let value = value.trim();
        if let Some(mark) = value.chars().next().filter(|c| matches!(c, '"' | '\'')) {
            let words: String = value[1..].split(mark).next().unwrap_or("").chars().filter(|&c| c != '\\').collect();
            return Some(()).filter(|_| !numbers).and_then(|_| Signs::new(words.trim(), Form::Decimal));
        }
        if let Some(signs) = value.split_ascii_whitespace().find_map(|word| if numbers { form(word).and_then(counted) } else { bullet(word) }) { return Some(signs); }
    }
    let kind = tag.raw("type")?.trim();
    if numbers { match kind { "a" => counted(Form::LowerLetter), "A" => counted(Form::Letter), "i" => counted(Form::LowerRoman), "I" => counted(Form::Roman), _ => None } } else { bullet(kind) }
}

/// The sign at the beginning of an item's words: where they go on, and the numbers it may be; none for a dot.
fn sign(text: &str) -> Option<(usize, Vec<u32>)> {
    let end = text.find('\u{A0}').filter(|end| (1..=SIGN).contains(end))?;
    let sign = text[..end].trim();
    if sign.is_empty() || sign.contains(' ') { return None; }
    let words = end + text[end..].find(|c| c != '\u{A0}' && c != ' ').unwrap_or(text.len() - end);
    // Of 1.2.3. the last is the item's own.
    let last = sign.trim_end_matches(['.', ')', ':']).rsplit(['.', '(']).next().unwrap_or("");
    let plain = last.len() == sign.len();
    let mut numbers = Vec::new();
    if let Ok(n) = last.parse() { numbers.push(n); }
    else if !plain && last.bytes().all(|byte| byte.is_ascii_alphabetic()) && !last.is_empty() {
        let small = last.to_ascii_lowercase();
        numbers.extend(roman(&small));
        // After z come aa, bb and so on.
        if small.bytes().all(|byte| byte == small.as_bytes()[0]) { numbers.push(u32::from(small.as_bytes()[0] - b'a') + 1 + 26 * (small.len() as u32 - 1)); }
        if numbers.is_empty() { return None; }
    }
    // A word is no sign.
    else if last.chars().filter(|c| c.is_alphanumeric()).count() > 1 { return None; }
    Some((words, numbers))
}
fn roman(text: &str) -> Option<u32> {
    let mut rest = text;
    let n = [(1000, "m"), (900, "cm"), (500, "d"), (400, "cd"), (100, "c"), (90, "xc"), (50, "l"), (40, "xl"), (10, "x"), (9, "ix"), (5, "v"), (4, "iv"), (1, "i")].into_iter().fold(0, |mut n, (value, letters)| { while let Some(after) = rest.strip_prefix(letters) { (n, rest) = (n + value, after); } n });
    rest.is_empty().then_some(n)
}

/// An item that is open, and the number of the next one after it.
#[derive(Clone, Copy)]
struct Open { item: Item, next: u32 }

/// Puts the items of such lists where they belong.
pub fn settled(walk: &mut Walk) {
    if walk.exact || walk.leads.is_empty() && !walk.drafts.iter().any(|draft| draft.lead.is_some()) { return; }
    let (mut open, mut around, mut key): (Vec<Open>, Vec<Frame>, u32) = (Vec::new(), Vec::new(), 0);
    let mut last = walk.document.last;
    for draft in &mut walk.drafts {
        let within = &mut draft.paragraph.within;
        let inner = within.iter().enumerate().find_map(|(at, frame)| match frame { Frame::Item(item) => walk.leads.get(&item.list).map(|lead| (at, *item, *lead)), _ => None });
        let Some((at, lead)) = inner.map(|(at, _, lead)| (at, lead)).or_else(|| draft.lead.map(|lead| (within.len(), lead))) else { open.clear(); continue };
        if lead.key != key || within[..at] != around[..] { open.clear(); }
        (key, around) = (lead.key, within[..at].to_vec());
        // None is deeper than in the one before it.
        let level = usize::from(lead.level).min(open.len()).min(LEVELS);
        if let Some((_, item, _)) = inner {
            if open.get(level).is_some_and(|open| open.item.item == item.item) { open.truncate(level + 1); } else {
                let goes = open.get(level).copied().filter(|open| open.item.from.is_some() == item.from.is_some());
                open.truncate(level);
                open.push(Open { item: goes.map_or(item, |goes| Item { list: goes.item.list, from: goes.item.from, signs: goes.item.signs, ..item }), next: 0 });
            }
        } else {
            match sign(&draft.paragraph.rich.text).filter(|_| draft.paragraph.kind == Kind::Body) {
                // Without a sign it goes on with the item before it.
                None => { if open.is_empty() { continue; } open.truncate(level + 1); }
                Some((words, numbers)) => {
                    let goes = open.get(level).copied().filter(|open| if numbers.is_empty() { open.item.from.is_none() } else { open.item.from.is_some() && numbers.contains(&open.next) });
                    let from = goes.map(|goes| goes.next).filter(|_| !numbers.is_empty()).or_else(|| numbers.iter().copied().find(|&n| n == 1)).or(numbers.first().copied());
                    let list = goes.map_or_else(|| { last += 1; last }, |goes| goes.item.list);
                    last += 1;
                    open.truncate(level);
                    open.push(Open { item: Item { list, item: last, from: goes.map_or(from, |goes| goes.item.from), loose: false, ticked: None, signs: 0 }, next: from.unwrap_or(0).saturating_add(1) });
                    draft.paragraph.rich = draft.paragraph.rich.part(words..draft.paragraph.rich.text.len());
                    for (at, _) in &mut draft.marks { *at = at.saturating_sub(words); }
                }
            }
        }
        let rest = within.split_off((at + usize::from(inner.is_some())).min(within.len()));
        within.truncate(at);
        within.extend(open.iter().map(|open| Frame::Item(open.item)).chain(rest));
    }
    walk.document.last = last;
}
