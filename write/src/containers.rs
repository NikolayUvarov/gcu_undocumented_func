//! Lists, quotes and notes made, changed and left (258-APP-0339): the containers of paragraphs are said in each of them, and
//! what a change leaves in two places gets a number of its own.
use crate::doc::*;
use crate::editing::{fixed, Done, Editor, Place};
use crate::ends::{self, End, Ends, On, ENDS};
use crate::paper::Paper;
use crate::series;
use crate::signs::{Signs, Wish};
use crate::styles::BODY;
use alloc::borrow::Cow;
use alloc::collections::{BTreeMap, BTreeSet};
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;
use core::ops::Range;
use mind::numbers::Form;

/// What a list's items begin with.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum List { Bullets, Numbers, Boxes }

impl List {
    pub fn of(item: &Item) -> Self { if item.ticked.is_some() { List::Boxes } else if item.from.is_some() { List::Numbers } else { List::Bullets } }
}

/// The numbers of the items and of the headings, which take the whole document to be known.
#[derive(Default)]
pub struct Numbers { items: BTreeMap<Id, u32>, /** The largest one of each list. */ lists: BTreeMap<Id, u32>, /** By their paragraphs. */ heads: BTreeMap<usize, String>, /** What the items begin with whose list has signs of its own. */ signs: BTreeMap<Id, String>, /** The widest of these in each list: in characters, and in hundredths of an em. */ wide: BTreeMap<Id, [usize; 2]> }

impl Numbers {
    pub fn new(document: &Document) -> Self {
        let mut numbers = Self { heads: crate::headings::numbers(document), ..Self::default() };
        let mut before: &[Frame] = &[];
        for paragraph in &document.paragraphs {
            for (depth, frame) in paragraph.within.iter().enumerate().skip(shared(before, &paragraph.within)) {
                let Frame::Item(item) = frame else { continue };
                if let Some(from) = item.from {
                    let last = numbers.lists.entry(item.list).and_modify(|last| *last = last.saturating_add(1)).or_insert(from);
                    numbers.items.insert(item.item, *last);
                }
                let Some(signs) = document.signs(item.signs).filter(|_| item.ticked.is_none()) else { continue };
                let around = |nth| numbers.around(document, &paragraph.within[..depth], nth);
                let said = signs.only(|nth| around(nth).is_some()).said(numbers.of(item.item).unwrap_or(0), around);
                // That of a heading has its letters, which are larger than those the room is for.
                let (size, body) = (crate::usual::size(&document.styles, paragraph), document.styles.of(BODY).size);
                let broad = said.chars().map(broad).sum::<usize>() * usize::from(size.max(body)) / usize::from(body.max(1));
                let wide = numbers.wide.entry(item.list).or_default();
                *wide = [wide[0].max(said.chars().count()), wide[1].max(broad)];
                numbers.signs.insert(item.item, said);
            }
            before = &paragraph.within;
        }
        numbers
    }
    pub fn of(&self, item: Id) -> Option<u32> { self.items.get(&item).copied() }
    // The number of one of the items around, counted from the outermost, as its own list has it written.
    fn around(&self, document: &Document, within: &[Frame], nth: usize) -> Option<String> {
        let cell = within.iter().rposition(Frame::cages).map_or(0, |at| at + 1);
        let item = within[cell..].iter().filter_map(|frame| if let Frame::Item(item) = frame { Some(item) } else { None }).nth(nth)?;
        Some(document.signs(item.signs).map_or(Form::Decimal, |signs| signs.form).write(self.of(item.item)?))
    }
    /// What an item begins with; none: with a bullet as it is usual where it stands, or with a box.
    pub fn said(&self, item: &Item) -> Option<Cow<'_, str>> {
        if item.ticked.is_some() { return None; }
        self.signs.get(&item.item).map(|said| Cow::Borrowed(said.as_str())).or_else(|| item.from.map(|_| Cow::Owned(format!("{}.", self.of(item.item).unwrap_or(0)))))
    }
    /// How wide the widest sign of a list is that has signs of its own: in characters, and in hundredths of an em.
    pub fn wide(&self, list: Id) -> Option<[usize; 2]> { self.wide.get(&list).copied() }
    /// What is written before the words of a heading.
    pub fn head(&self, paragraph: usize) -> Option<&str> { self.heads.get(&paragraph).map(String::as_str) }
    /// The first heading whose number is another one there.
    pub fn apart(&self, other: &Self) -> Option<usize> {
        let first = self.heads.iter().zip(&other.heads).find(|(a, b)| a != b).map(|(a, b)| *a.0.min(b.0));
        first.or_else(|| self.heads.keys().nth(other.heads.len()).or_else(|| other.heads.keys().nth(self.heads.len())).copied())
    }
    /// The lists of these numbers that are of other widths there.
    pub fn otherwise(&self, other: &Self) -> Vec<Id> {
        let all: BTreeSet<Id> = self.lists.keys().chain(self.wide.keys()).copied().collect();
        all.into_iter().filter(|&list| (self.widest(list), self.wide(list)) != (other.widest(list), other.wide(list))).collect()
    }
    /// The figures of a list's largest number.
    pub fn widest(&self, list: Id) -> usize { self.lists.get(&list).map_or(1, |last| last.checked_ilog10().unwrap_or(0) as usize + 1) }
}

/// About how wide a character of a sign is, in hundredths of an em.
pub fn broad(c: char) -> usize {
    match c { '.' | ',' | ':' | ';' | '!' | '|' | '\'' | '·' | 'i' | 'j' | 'l' | 'I' => 30, '(' | ')' | '[' | ']' | '-' | ' ' => 35, 'm' | 'w' | 'M' | 'W' | '\u{1100}'.. => 100, '0'..='9' | 'a'..='z' => 57, _ => 72 }
}

/// Whether a paragraph is the first one of its container at `depth`.
pub fn begins(paragraphs: &[Paragraph], nth: usize, depth: usize) -> bool { nth.checked_sub(1).is_none_or(|before| shared(&paragraphs[before].within, &paragraphs[nth].within) <= depth) }

/// The paragraphs of the container at `depth` that one stands in.
pub fn span(paragraphs: &[Paragraph], nth: usize, depth: usize) -> Range<usize> {
    let within = &paragraphs[nth].within;
    let from = (0..nth).rev().take_while(|&at| shared(&paragraphs[at].within, within) > depth).last().unwrap_or(nth);
    let to = (nth + 1..paragraphs.len()).take_while(|&at| shared(&paragraphs[at].within, within) > depth).last().unwrap_or(nth);
    from..to + 1
}

/// The paragraphs of the list or table whose item or cell at `depth` a paragraph stands in.
pub fn whole(paragraphs: &[Paragraph], nth: usize, depth: usize) -> Range<usize> {
    let within = &paragraphs[nth].within;
    let same = |at: usize| paragraphs[at].within.get(depth).is_some_and(|frame| frame.akin(&within[depth])) && shared(&paragraphs[at].within, within) >= depth;
    let from = (0..nth).rev().take_while(|&at| same(at)).last().unwrap_or(nth);
    let to = (nth + 1..paragraphs.len()).take_while(|&at| same(at)).last().unwrap_or(nth);
    from..to + 1
}

/// A paragraph went into one with other containers: what stood under it in its item goes along. Where that ends.
pub fn adopted(paragraphs: &[Paragraph], last: usize, frames: &[Frame], by: &mut Vec<Paragraph>) -> usize {
    let old = &paragraphs[last].within;
    let from = shared(frames, old);
    if !matches!(old.get(from), Some(Frame::Item(_))) { return last + 1; }
    let mut end = last + 1;
    while let Some(paragraph) = paragraphs.get(end) {
        let depth = shared(&paragraph.within, old);
        if depth <= from { break; }
        let mut other = paragraph.clone();
        other.within = frames.iter().take(depth).chain(&paragraph.within[depth..]).copied().collect();
        by.push(other);
        end += 1;
    }
    end
}

/// Containers that now stand in two places get numbers of their own, a numbered list goes on from where it was parted, and all
/// items of a list say the same of it.
pub fn mended(paragraphs: &mut [Paragraph], last: &mut Id, said: &mut BTreeMap<Id, String>) {
    let (mut seen, mut counts) = (BTreeSet::new(), BTreeMap::new());
    let mut number = |seen: &mut BTreeSet<(u8, Id)>, what: u8, id: Id| {
        if seen.insert((what, id)) { return id; }
        *last += 1;
        // Both parts are what the file says of the whole.
        if let Some(whole) = said.get(&id).cloned() { said.insert(*last, whole); }
        *last
    };
    let mut open: Vec<(Frame, Frame)> = Vec::new();
    for paragraph in paragraphs {
        let was = core::mem::take(&mut paragraph.within);
        // Whether all containers around are those of the paragraph before.
        let mut along = true;
        let mut now = Vec::with_capacity(was.len());
        for (depth, &frame) in was.iter().enumerate() {
            let before = open.get(depth).copied().filter(|_| along);
            let same = before.is_some_and(|(old, _)| old.joins(&frame));
            now.push(match (before, frame) {
                (Some((_, Frame::Item(new))), Frame::Item(_)) if same => Frame::Item(new),
                (Some((_, Frame::Cell(new))), Frame::Cell(_)) if same => Frame::Cell(new),
                (Some((_, new)), _) if same => new,
                (_, Frame::Item(item)) => {
                    let count: &mut u32 = counts.entry(item.list).or_insert(0);
                    let of = match before { Some((Frame::Item(old), Frame::Item(new))) if old.list == item.list => new, _ => {
                        let list = number(&mut seen, 0, item.list);
                        Item { list, from: if list == item.list { item.from } else { item.from.map(|from| from.saturating_add(*count)) }, ..item }
                    } };
                    *count += 1;
                    Frame::Item(Item { list: of.list, from: of.from, loose: of.loose, signs: of.signs, item: number(&mut seen, 1, item.item), ticked: item.ticked })
                }
                (_, Frame::Cell(cell)) => Frame::Cell(Cell { table: match before { Some((Frame::Cell(old), Frame::Cell(new))) if old.table == cell.table => new.table, _ => number(&mut seen, 2, cell.table) }, ..cell }),
                (_, Frame::Quote(id)) => Frame::Quote(number(&mut seen, 3, id)),
                (_, Frame::Note(_) | Frame::Box(_) | Frame::End(_)) => frame,
            });
            along &= same;
        }
        open = was.into_iter().zip(now.iter().copied()).collect();
        paragraph.within = now;
    }
}

/// The most containers that stand in one another.
const DEEPEST: usize = 128;

/// Whether the containers of a document that another process answered with are such as this one makes them: each in one place
/// under a number of its own, and tables whose cells take every place once.
pub fn sound(document: &Document) -> bool {
    let all = &document.paragraphs;
    all.iter().all(|p| p.within.len() <= DEEPEST) && document.comments.keys().all(|&id| id <= document.last) && stand(all, 0, document.last, &mut BTreeSet::new())
}
fn stand(all: &[Paragraph], depth: usize, last: Id, seen: &mut BTreeSet<(u8, Id)>) -> bool {
    let mut rest = all;
    while let Some(first) = rest.first() {
        let Some(frame) = first.within.get(depth) else { rest = &rest[1..]; continue };
        let count = |of: &[Paragraph], one: &dyn Fn(&Frame) -> bool| of.iter().take_while(|p| p.within.get(depth).is_some_and(one)).count();
        let (mut parts, after) = rest.split_at(count(rest, &|other| other.akin(frame)));
        rest = after;
        let (what, id) = match *frame { Frame::Item(item) => (0, item.list), Frame::Cell(cell) => (2, cell.table), Frame::Quote(id) => (3, id), Frame::Note(id) | Frame::Box(id) => (4, id), Frame::End(end) => (5, end.nth() as Id) };
        if (what < 4 && id > last) || !seen.insert((what, id)) { return false; }
        let mut cells = Vec::new();
        while let Some(own) = parts.first().map(|p| p.within[depth]) {
            let (part, others) = parts.split_at(count(parts, &|other| other.joins(&own)));
            match own { Frame::Item(item) => if item.item > last || !seen.insert((1, item.item)) { return false; }, Frame::Cell(cell) => cells.push(cell), _ => {} }
            if !stand(part, depth + 1, last, seen) { return false; }
            parts = others;
        }
        if !cells.is_empty() && !crate::tables::full(&cells) { return false; }
    }
    true
}

// The item at `depth` that a paragraph is in goes one level out, or leaves its list.
fn outward(paragraphs: &mut [Paragraph], nth: usize, depth: usize, nested: &Nested) {
    let own = span(paragraphs, nth, depth);
    nested.turn(&mut paragraphs[own.clone()], depth + 1, false);
    let around = depth.checked_sub(1).and_then(|above| match paragraphs[nth].within[above] { Frame::Item(item) => Some((above, item)), _ => None });
    let (Some((above, parent)), Frame::Item(item)) = (around, paragraphs[nth].within[depth]) else {
        for paragraph in &mut paragraphs[own] { paragraph.within.remove(depth); }
        return;
    };
    let whole = span(paragraphs, nth, above);
    let item = Frame::Item(Item { item: item.item, ticked: parent.ticked.map(|_| item.ticked.unwrap_or(false)), ..parent });
    for at in own.clone() { paragraphs[at].within.remove(above); paragraphs[at].within[above] = item; }
    // What stood after it in the item around stands under it now.
    for paragraph in &mut paragraphs[own.end..whole.end] { paragraph.within[above] = item; }
}

/// The innermost item of these containers, in one cell, and where it is among them.
fn innermost(within: &[Frame]) -> Option<(usize, Item)> { within.iter().enumerate().rev().take_while(|(_, frame)| !frame.cages()).find_map(|(depth, frame)| if let Frame::Item(item) = frame { Some((depth, *item)) } else { None }) }
/// How many items are around what stands in these containers, in one cell.
pub fn levels(within: &[Frame]) -> usize { within.iter().rev().take_while(|frame| !frame.cages()).filter(|frame| matches!(frame, Frame::Item(_))).count() }

/// The signs of lists that name the items around them, by how many those are, where there is one more or one less.
struct Nested(BTreeMap<(Id, usize, bool), Id>);
impl Nested {
    fn new(editor: &mut Editor) -> Self {
        let range = editor.region(editor.lines());
        let all: BTreeSet<(Id, usize)> = editor.document.paragraphs[range].iter().flat_map(|p| p.within.iter().enumerate().filter_map(|(depth, frame)| match frame { Frame::Item(item) if item.signs != 0 => Some((item.signs, levels(&p.within[..depth]))), _ => None })).collect();
        let mut nested = BTreeMap::new();
        for (id, around) in all {
            let Some(signs) = editor.document.signs(id).copied().filter(Signs::nests) else { continue };
            for (deeper, signs, around_then) in [(true, signs.deeper(around), around + 1), (false, signs.flatter(around), around.saturating_sub(1))] { nested.insert((id, around, deeper), editor.document.signed(Some(signs), true, around_then)); }
        }
        Self(nested)
    }
    fn of(&self, item: &Item, around: usize, deeper: bool) -> Id { self.0.get(&(item.signs, around, deeper)).copied().unwrap_or(item.signs) }
    // The items from a depth on, in paragraphs that are about to go in or out.
    fn turn(&self, paragraphs: &mut [Paragraph], from: usize, deeper: bool) {
        if self.0.is_empty() { return; }
        for paragraph in paragraphs {
            for depth in from..paragraph.within.len() { let around = levels(&paragraph.within[..depth]); if let Frame::Item(item) = &mut paragraph.within[depth] { item.signs = self.of(item, around, deeper); } }
        }
    }
}

// It goes under the item before it, if there is one.
fn inward(paragraphs: &mut [Paragraph], nth: usize, depth: usize, last: &mut Id, nested: &Nested) -> bool {
    let own = span(paragraphs, nth, depth);
    let Some(before) = own.start.checked_sub(1).map(|at| paragraphs[at].within.clone()) else { return false };
    let (Frame::Item(item), Some(Frame::Item(above))) = (paragraphs[nth].within[depth], before.get(depth).copied()) else { return false };
    if shared(&before, &paragraphs[nth].within) < depth || above.list != item.list { return false; }
    let of = match before.get(depth + 1) { Some(Frame::Item(other)) if List::of(other) == List::of(&item) => *other, _ => {
        *last += 1;
        // A new list begins its items as the one before it does that is as deep in the same one.
        let alike = paragraphs[..own.start].iter().rev().take_while(|p| p.within.get(depth).is_some()).find_map(|p| match (p.within[depth], p.within.get(depth + 1)) { (Frame::Item(outer), Some(Frame::Item(inner))) if outer.list == item.list && List::of(inner) == List::of(&item) => Some(inner.signs), _ => None });
        Item { list: *last, from: item.from.map(|_| 1), signs: alike.unwrap_or_else(|| nested.of(&item, levels(&before[..depth]), true)), ..item }
    } };
    nested.turn(&mut paragraphs[own.clone()], depth + 1, true);
    for paragraph in &mut paragraphs[own] { paragraph.within.splice(depth..=depth, [Frame::Item(above), Frame::Item(Item { item: item.item, ticked: item.ticked, ..of })]); }
    true
}

impl Editor {
    /// The paragraphs of all outermost containers that some of these stand in.
    fn region(&self, range: Range<usize>) -> Range<usize> {
        let paragraphs = &self.document.paragraphs;
        let akin = |a: usize, b: usize| paragraphs[a].within.first().zip(paragraphs[b].within.first()).is_some_and(|(a, b)| a.akin(b));
        let (mut from, mut to) = (range.start, range.end);
        while from > 0 && akin(from - 1, from) { from -= 1; }
        // A list goes on after another one that was put into it.
        while to < paragraphs.len() && (akin(to - 1, to) || (from..to).any(|one| akin(one, to))) { to += 1; }
        from..to
    }

    // Changes containers: `change` gets all paragraphs of those around, and where the chosen ones are among them.
    fn contained(&mut self, range: Range<usize>, change: impl FnOnce(&mut Vec<Paragraph>, Range<usize>, &mut Id) -> Done) -> Done {
        let region = self.region(range.clone());
        // One more before and after, for a list that is joined.
        let region = region.start.saturating_sub(1)..(region.end + 1).min(self.document.paragraphs.len());
        let region = self.region(region);
        let mut by = self.document.paragraphs[region.clone()].to_vec();
        let (selected, mut last) = (self.selected, self.document.last);
        change(&mut by, range.start - region.start..range.end - region.start, &mut last)?;
        mended(&mut by, &mut last, &mut self.document.containers);
        self.document.last = last;
        self.put(region, by);
        self.selected = selected;
        Ok(())
    }

    // What a change parted gets numbers of its own.
    pub(crate) fn mend(&mut self, range: Range<usize>) {
        let region = self.region(range);
        let (mut by, mut last, selected) = (self.document.paragraphs[region.clone()].to_vec(), self.document.last, self.selected);
        mended(&mut by, &mut last, &mut self.document.containers);
        self.document.last = last;
        self.lay(region, by);
        self.selected = selected;
    }

    /// The innermost list the cursor is in, and how many items are around it.
    pub fn innermost(&self) -> Option<(Item, usize)> { innermost(&self.here().within).map(|(depth, item)| (item, levels(&self.here().within[..depth]))) }
    /// The lists that what is selected stands in, each time the innermost one, begin their items otherwise.
    pub fn sign(&mut self, wish: Wish) -> Done {
        let Some((of, around)) = self.innermost() else { return Err("The cursor is in no list") };
        self.step(|editor| {
            let range = editor.region(editor.lines());
            let items = || editor.document.paragraphs[range.clone()].iter().flat_map(|p| p.within.iter()).filter_map(|frame| match frame { Frame::Item(item) => Some(item), _ => None });
            let now = editor.document.signs(of.signs).copied();
            let same: BTreeSet<Id> = items().filter(|item| editor.document.signs(item.signs).copied() == now).map(|item| item.signs).collect();
            let deepest = editor.document.paragraphs[range.clone()].iter().map(|p| p.within.len()).max().unwrap_or(0);
            // What is usual for a bullet goes by how deep it is.
            let signs: Vec<Id> = (0..=deepest).map(|depth| editor.document.signed(wish.signs, wish.numbered, depth)).collect();
            editor.contained(editor.lines(), |all, range, _| {
                let chosen: BTreeSet<Id> = all[range].iter().filter_map(|p| innermost(&p.within)).map(|(_, item)| item.list).collect();
                let outermost = |within: &[Frame], depth: usize| { let cell = within[..depth].iter().rposition(Frame::cages).map_or(0, |at| at + 1); within[cell..=depth].iter().find_map(|frame| if let Frame::Item(item) = frame { Some(item.list) } else { None }) };
                let homes: BTreeSet<Id> = all.iter().filter_map(|p| innermost(&p.within).filter(|(_, item)| chosen.contains(&item.list)).and_then(|(depth, _)| outermost(&p.within, depth))).collect();
                for paragraph in all.iter_mut() {
                    for depth in 0..paragraph.within.len() {
                        let Frame::Item(item) = paragraph.within[depth] else { continue };
                        let (deep, own) = (levels(&paragraph.within[..depth]), chosen.contains(&item.list));
                        let like = || wish.alike && deep == around && List::of(&item) == List::of(&of) && same.contains(&item.signs) && outermost(&paragraph.within, depth).is_some_and(|home| homes.contains(&home));
                        if !own && !like() { continue; }
                        let from = wish.numbered.then(|| wish.from.filter(|_| own).or(item.from).unwrap_or(1));
                        paragraph.within[depth] = Frame::Item(Item { signs: signs[deep], from, ticked: None, ..item });
                    }
                }
                Ok(())
            })
        })
    }

    /// The paragraphs selected become items of a list, items of a list another kind of them, and items of that kind already
    /// paragraphs again.
    pub fn list(&mut self, kind: List) -> Done { self.step(|editor| editor.listed(kind, 1, None)) }
    /// `signs`: those of a new list, which goes on with one beside it only if that has them too.
    pub(crate) fn listed(&mut self, kind: List, from: u32, signs: Option<Id>) -> Done {
        let unlike: BTreeSet<Id> = match signs {
            Some(signs) => { let range = self.region(self.lines()); let range = range.start.saturating_sub(1)..(range.end + 1).min(self.document.paragraphs.len()); self.document.paragraphs[range].iter().flat_map(|p| p.within.iter()).filter_map(|frame| match frame { Frame::Item(item) if self.document.signs(item.signs) != self.document.signs(signs) => Some(item.signs), _ => None }).collect() }
            None => BTreeSet::new(),
        };
        let nested = Nested::new(self);
        self.contained(self.lines(), |all, range, last| {
            let item = |p: &Paragraph| match p.within.last() { Some(Frame::Item(item)) => Some(*item), _ => None };
            if all[range.clone()].iter().any(|p| matches!(p.kind, Kind::Matter | Kind::Kept)) { return Err("What is kept as the file has it stands in no list"); }
            if all[range.clone()].iter().all(|p| item(p).is_some_and(|item| List::of(&item) == kind)) {
                // From the last one: what goes out takes what follows it along.
                for nth in range.rev() { if let Some(depth) = all[nth].within.len().checked_sub(1) { if item(&all[nth]).is_some() && (begins(all, nth, depth)) { outward(all, nth, depth, &nested); } } }
                return Ok(());
            }
            let first = if kind == List::Numbers { Some(from) } else { None };
            let ticked = |was: Option<bool>| (kind == List::Boxes).then_some(was.unwrap_or(false));
            let lists: BTreeSet<Id> = all[range.clone()].iter().filter_map(|p| item(p).map(|item| item.list)).collect();
            for paragraph in all.iter_mut() { for frame in &mut paragraph.within { if let Frame::Item(item) = frame { if lists.contains(&item.list) { if kind == List::Boxes || item.from.is_some() != first.is_some() { item.signs = 0; } (item.from, item.ticked) = (first, ticked(item.ticked)); } } } }
            for nth in range {
                if item(&all[nth]).is_some() { continue; }
                let depth = all[nth].within.len();
                let beside = |at: Option<usize>| at.and_then(|at| all.get(at)).filter(|other| shared(&other.within, &all[nth].within) == depth).and_then(|other| match other.within.get(depth) { Some(Frame::Item(item)) if List::of(item) == kind && !unlike.contains(&item.signs) => Some(*item), _ => None });
                let (above, below) = (beside(nth.checked_sub(1)), beside(Some(nth + 1)));
                *last += 2;
                let of = above.or(below).unwrap_or(Item { list: *last, item: 0, from: first, loose: false, ticked: None, signs: signs.unwrap_or(0) });
                all[nth].within.push(Frame::Item(Item { item: *last - 1, ticked: ticked(None), ..of }));
                // The list after it is the same one now.
                if let (Some(above), Some(below)) = (above, below) { for paragraph in &mut all[nth + 1..] { if let Some(Frame::Item(item)) = paragraph.within.get_mut(depth) { if item.list == below.list { (item.list, item.from, item.loose, item.signs) = (above.list, above.from, above.loose, above.signs); } } } }
            }
            Ok(())
        })
    }

    /// The items selected go under the one before, or out from under it.
    pub fn indent(&mut self, back: bool) -> Done {
        if back { return self.step(|editor| editor.out()); }
        let mut moved = false;
        let nested = Nested::new(self);
        self.step(|editor| editor.contained(editor.lines(), |all, range, last| {
            let mut nth = range.start;
            // The outermost of the items selected take theirs along.
            let level = all[range.clone()].iter().map(|p| p.within.len()).min().unwrap_or(0);
            while nth < range.end {
                let Some(depth) = all[nth].within.iter().take(level).rposition(|frame| matches!(frame, Frame::Item(_))) else { return Err("Only items of a list go in and out") };
                let end = span(all, nth, depth).end;
                moved |= inward(all, nth, depth, last, &nested);
                nth = end;
            }
            Ok(())
        }))?;
        if moved { Ok(()) } else { Err("There is no item before it to stand under") }
    }
    pub(crate) fn out(&mut self) -> Done {
        let nested = Nested::new(self);
        self.contained(self.lines(), |all, range, _| {
            let level = all[range.clone()].iter().map(|p| p.within.len()).min().unwrap_or(0);
            let mut nth = range.start;
            while nth < range.end {
                let Some(depth) = all[nth].within.iter().take(level.max(1)).rposition(|frame| matches!(frame, Frame::Item(_))) else { return Err("Only items of a list go in and out") };
                let end = span(all, nth, depth).end;
                outward(all, nth, depth, &nested);
                nth = end;
            }
            Ok(())
        })
    }

    /// Two lists of one kind that nothing stands between any more, after paragraph `nth`, become one.
    pub(crate) fn lists_joined(&mut self, nth: usize) {
        let paragraphs = &self.document.paragraphs;
        let (Some(one), Some(next)) = (paragraphs.get(nth), paragraphs.get(nth + 1)) else { return };
        let depth = shared(&one.within, &next.within);
        let (Some(Frame::Item(a)), Some(Frame::Item(b))) = (one.within.get(depth).copied(), next.within.get(depth).copied()) else { return };
        let signs = |item: &Item| self.document.signs(item.signs);
        if a.list == b.list || List::of(&a) != List::of(&b) || signs(&a) != signs(&b) { return; }
        let of = |p: &Paragraph| shared(&p.within, &one.within) >= depth && matches!(p.within.get(depth), Some(Frame::Item(item)) if item.list == b.list);
        let mut by: Vec<Paragraph> = paragraphs[nth + 1..].iter().take_while(|p| of(p)).cloned().collect();
        for paragraph in &mut by { if let Frame::Item(item) = &mut paragraph.within[depth] { (item.list, item.from, item.loose, item.signs) = (a.list, a.from, a.loose, a.signs); } }
        let selected = self.selected;
        self.lay(nth + 1..nth + 1 + by.len(), by);
        self.selected = selected;
    }

    /// The box of the item here ticked, or no more.
    pub fn tick(&mut self) -> Done {
        let nth = self.selected.cursor.paragraph;
        if !self.here().within.iter().any(|frame| matches!(frame, Frame::Item(Item { ticked: Some(_), .. }))) { return Err("There is no box here"); }
        self.step(|editor| { editor.tick_at(nth); Ok(()) })
    }
    /// The box of another paragraph's item, with the cursor left where it is.
    pub fn tick_of(&mut self, nth: usize) -> Done { self.step(|editor| { editor.tick_at(nth); Ok(()) }) }
    /// The box of the item that paragraph `nth` stands in.
    pub(crate) fn tick_at(&mut self, nth: usize) {
        let selected = self.selected;
        let Some(depth) = self.document.paragraphs[nth].within.iter().rposition(|frame| matches!(frame, Frame::Item(Item { ticked: Some(_), .. }))) else { return };
        let range = span(&self.document.paragraphs, nth, depth);
        let mut by = self.document.paragraphs[range.clone()].to_vec();
        for paragraph in &mut by { if let Frame::Item(item) = &mut paragraph.within[depth] { item.ticked = item.ticked.map(|on| !on); } }
        self.put(range, by);
        self.selected = selected;
    }

    /// The paragraphs selected stand in a quote, or no more.
    pub fn quote(&mut self) -> Done { self.step(|editor| editor.quoted()) }
    pub(crate) fn quoted(&mut self) -> Done {
        self.contained(self.lines(), |all, range, last| {
            if all[range.clone()].iter().any(|p| matches!(p.kind, Kind::Matter | Kind::Kept)) { return Err("What is kept as the file has it stands in no quote"); }
            let depths: Vec<Option<usize>> = all[range.clone()].iter().map(|p| p.within.iter().rposition(|frame| matches!(frame, Frame::Quote(_)))).collect();
            if depths.iter().all(Option::is_some) {
                let mut out: BTreeSet<(usize, usize)> = BTreeSet::new();
                for (nth, depth) in range.zip(depths) {
                    let Some(depth) = depth else { continue };
                    // A table leaves it whole.
                    let cell = (depth + 1..all[nth].within.len()).find(|&at| matches!(all[nth].within[at], Frame::Cell(_)));
                    out.extend(cell.map_or(nth..nth + 1, |at| whole(all, nth, at)).map(|at| (at, depth)));
                }
                for (nth, depth) in out.into_iter().rev() { all[nth].within.remove(depth); }
                return Ok(());
            }
            // Around whole items and cells, where more than one is selected.
            let depth = all[range.clone()].windows(2).map(|pair| shared(&pair[0].within, &pair[1].within)).min().unwrap_or(all[range.start].within.len());
            if all[range.clone()].iter().any(|p| matches!(p.within.get(depth), Some(Frame::Note(_) | Frame::Box(_) | Frame::End(_)))) { return Err("A note, a box or a head of pages stands in no quote"); }
            // A table is quoted whole.
            let around = |nth: usize| match all[nth].within.get(depth) { None => nth..nth + 1, Some(Frame::Cell(_)) => whole(all, nth, depth), Some(_) => span(all, nth, depth) };
            let (from, to) = (around(range.start).start, around(range.end - 1).end);
            *last += 1;
            for paragraph in &mut all[from..to] { paragraph.within.insert(depth, Frame::Quote(*last)); }
            Ok(())
        })
    }

    // --- Notes ---

    /// The note, or the box, that a place's mark leads to.
    pub fn note_at(&self, place: Place) -> Option<Id> { let id = self.document.paragraphs[place.paragraph].rich.look(place.at).object; self.document.get(id).is_some_and(Thing::calls).then_some(id) }

    /// A note's mark at the cursor, and an empty note at the end, to be typed.
    pub fn note(&mut self) -> Done {
        self.step(|editor| {
            editor.erase_selected()?;
            let here = editor.here();
            if here.raw() || matches!(here.kind, Kind::Rule | Kind::Kept) { return Err("A note's mark stands in a text"); }
            if here.within.iter().any(|frame| frame.called().is_some()) { return Err("A note or a box has no notes"); }
            if crate::ends::of(here).is_some() { return Err("The heads and feet of pages have no notes"); }
            let taken: BTreeSet<&str> = editor.document.things.iter().filter_map(|thing| match thing { Thing::Note(name) | Thing::Box(crate::boxes::Boxed { name, .. }) => Some(name.as_str()), _ => None }).collect();
            let name = (1..).map(|n| format!("{n}")).find(|name| !taken.contains(name.as_str())).unwrap_or_default();
            let id = editor.document.thing(Thing::Note(name));
            editor.object(id);
            let end = editor.document.paragraphs.len();
            editor.lay(end..end, alloc::vec![Paragraph { within: alloc::vec![Frame::Note(id)], ..Paragraph::default() }]);
            editor.put_cursor(end, 0);
            Ok(())
        })
    }
    pub(crate) fn object(&mut self, id: Id) {
        let Place { paragraph, at } = self.selected.cursor;
        let mut other = self.here().clone();
        let mut mark = Rich::default();
        let mut bytes = [0; 4];
        let around = self.document.around(self.selected.cursor);
        mark.push(OBJECT.encode_utf8(&mut bytes), Look { object: id, said: self.document.say(around), change: self.mine(), ..Look::default() });
        other.rich.replace(at..at, &mark);
        self.lay(paragraph..paragraph + 1, alloc::vec![other]);
        self.put_cursor(paragraph, at + OBJECT.len_utf8());
    }

    // A head or a foot at the document's end, with what is counted in its middle; the cursor goes to its beginning.
    fn new_end(&mut self, end: End, counts: &[Count]) {
        let mut paragraph = Paragraph { within: alloc::vec![Frame::End(end)], ..Paragraph::default() };
        if !counts.is_empty() { paragraph.align = Align::Centre; }
        let mut bytes = [0; 4];
        for (nth, count) in counts.iter().enumerate() {
            if nth > 0 { paragraph.rich.push(" / ", Look::default()); }
            let object = self.document.thing(Thing::Count(*count));
            paragraph.rich.push(OBJECT.encode_utf8(&mut bytes), Look { object, ..Look::default() });
        }
        let at = self.document.paragraphs.len();
        self.put(at..at, alloc::vec![paragraph]);
        self.put_cursor(at, 0);
    }
    /// The cursor goes to the head or the foot that a page has, or to that of all pages. If there is none, all pages have one from
    /// now on; the number that stands below a text without a foot stays in it.
    pub fn head(&mut self, own: Option<End>, foot: bool) -> Done {
        let ends = Ends::new(&self.document);
        if let Some(range) = own.and_then(|end| ends.get(end)).or_else(|| ends.get(End { foot, on: On::All })) { self.go(Place { paragraph: range.start, at: 0 }, false); return Ok(()); }
        self.step(|editor| { editor.new_end(End { foot, on: On::All }, if foot && !ends.numbers { &[Count::Page] } else { &[] }); Ok(()) })
    }
    /// What a caption at the cursor is of, the paragraphs of that, and how deep they stand: the picture there, or the table around;
    /// none: it is of neither, and stands at the cursor.
    pub fn captioned(&self) -> Option<(series::Of, Range<usize>, usize)> {
        let (all, nth, here) = (&self.document.paragraphs, self.selected.cursor.paragraph, self.here());
        if here.kind == Kind::Caption { return None; }
        if here.rich.runs.iter().any(|run| matches!(self.document.get(run.look.object), Some(Thing::Image { .. }))) { return Some((series::Of::Picture, nth..nth + 1, here.within.len())); }
        let depth = here.within.iter().rposition(|frame| matches!(frame, Frame::Cell(_)))?;
        Some((series::Of::Table, whole(all, nth, depth), depth))
    }
    /// A caption with the next number of its series, above what it is of or below it. One that has no number yet gets it.
    pub fn caption(&mut self, word: &str, words: &str, above: bool) -> Done {
        let Some(of) = series::named(word) else { return Err("The word before the number has letters, digits and points only, and a letter first") };
        let found = self.captioned();
        let here = self.here();
        if here.kind == Kind::Caption && here.rich.runs.iter().any(|run| matches!(self.document.get(run.look.object), Some(Thing::Nth { .. }))) { return Err("This caption has its number"); }
        if found.is_none() && (here.raw() || fixed(here)) { return Err("There is no place for a caption inside of this"); }
        self.step(|editor| {
            if found.is_none() && editor.here().kind != Kind::Caption { editor.erase_selected()?; }
            let (nth, look) = (editor.selected.cursor.paragraph, Look { change: editor.mine(), ..Look::default() });
            let object = editor.document.thing(Thing::Nth { of, is: 0 });
            let [before, after] = series::around(word, words);
            let mut rich = Rich::default();
            rich.push(&before, look);
            rich.push("\u{FFFC}", Look { object, ..look });
            if editor.here().kind == Kind::Caption {
                let mut here = editor.here().clone();
                if !here.text().trim().is_empty() { rich.push(". ", look); }
                rich.append(&here.rich);
                let end = rich.text.len();
                here.rich = rich;
                editor.lay(nth..nth + 1, alloc::vec![here]);
                editor.put_cursor(nth, end);
                return Ok(());
            }
            rich.push(&after, look);
            let (end, mut caption) = (rich.text.len(), Paragraph { kind: Kind::Caption, rich, end: look.change, ..Paragraph::default() });
            let nth = match found {
                None => { caption.within = editor.here().within.clone(); editor.between(caption)? }
                Some((of, range, depth)) => {
                    let beside = editor.document.paragraphs[range.start].clone();
                    caption.within = beside.within[..depth].to_vec();
                    if of == series::Of::Picture { caption.align = beside.align; }
                    if above {
                        // The page that began with it begins with its caption.
                        if beside.page.on() { let mut other = beside; caption.page = core::mem::take(&mut other.page); editor.lay(range.start..range.start + 1, alloc::vec![other]); }
                        editor.lay(range.start..range.start, alloc::vec![caption]);
                        range.start
                    } else {
                        editor.lay(range.end..range.end, alloc::vec![caption]);
                        range.end
                    }
                }
            };
            editor.put_cursor(nth, end);
            Ok(())
        })
    }
    /// The page's number, or how many there are, at the cursor in a head or a foot; from the text it goes to the end of the
    /// foot that its page has, or of that of all pages.
    pub fn counted(&mut self, count: Count, own: Option<End>) -> Done {
        let ends = Ends::new(&self.document);
        let foot = own.and_then(|end| ends.get(end)).or_else(|| ends.get(End { foot: true, on: On::All })).map(|range| range.end - 1);
        let from_text = ends::of(self.here()).is_none();
        self.step(|editor| {
            let place = match foot.filter(|_| from_text) {
                Some(paragraph) => Place { paragraph, at: editor.document.paragraphs[paragraph].text().len() },
                None if from_text => {
                    editor.new_end(End { foot: true, on: On::All }, if count == Count::Pages { &[Count::Page, Count::Pages] } else { &[Count::Page] });
                    let nth = editor.selected.cursor.paragraph;
                    editor.put_cursor(nth, editor.document.paragraphs[nth].text().len());
                    return Ok(());
                }
                None => { editor.erase_selected()?; editor.selected.cursor }
            };
            let mut other = editor.document.paragraphs[place.paragraph].clone();
            if other.raw() || matches!(other.kind, Kind::Rule | Kind::Kept) { return Err("A page's number stands among words"); }
            let (mut mark, mut bytes, change) = (Rich::default(), [0; 4], editor.mine());
            // From the text it stands apart from what is there.
            if from_text && other.text().ends_with(|c: char| !c.is_whitespace()) { mark.push(" ", Look { change, ..Look::default() }); }
            let around = editor.document.around(place);
            let object = editor.document.thing(Thing::Count(count));
            mark.push(OBJECT.encode_utf8(&mut bytes), Look { object, said: editor.document.say(around), change, ..Look::default() });
            other.rich.replace(place.at..place.at, &mark);
            editor.lay(place.paragraph..place.paragraph + 1, alloc::vec![other]);
            editor.put_cursor(place.paragraph, place.at + mark.text.len());
            Ok(())
        })
    }
    /// Whether the first page and those of even numbers have heads and feet of their own, and how far these stand from the
    /// paper's edges. The first page's are empty when they are new, those of even pages are what all pages had.
    pub fn heads(&mut self, own: [bool; 2], paper: Paper) -> Done {
        self.step(|editor| {
            editor.missed |= editor.document.recording && editor.document.paper != paper;
            editor.told_paper(paper);
            editor.each_sheet(|sheet| Paper { ends: paper.ends, ..*sheet }.sound().unwrap_or(*sheet).into());
            // Where the cursor goes: into the first that is made, or where it was.
            let (mut was, mut new) = (Some(editor.selected.cursor), None::<Place>);
            for (on, own) in [On::First, On::Even].into_iter().zip(own) {
                let ends = Ends::new(&editor.document);
                if own == ends.has(on) { continue; }
                if !own {
                    while let Some(last) = editor.document.paragraphs.iter().rposition(|p| ends::of(p).is_some_and(|end| end.on == on)) {
                        let first = last + 1 - editor.document.paragraphs[..=last].iter().rev().take_while(|p| ends::of(p).is_some_and(|end| end.on == on)).count();
                        for place in [&mut was, &mut new] { *place = place.and_then(|was| if was.paragraph > last { Some(Place { paragraph: was.paragraph - (last + 1 - first), ..was }) } else { Some(was).filter(|was| was.paragraph < first) }); }
                        editor.put(first..last + 1, Vec::new());
                    }
                    continue;
                }
                let at = editor.document.paragraphs.len();
                new = new.or(Some(Place { paragraph: at, at: 0 }));
                let all: Vec<(End, Range<usize>)> = ENDS[..2].iter().filter(|_| on == On::Even).filter_map(|&end| Some((end, ends.get(end)?))).collect();
                if all.is_empty() { for foot in [false, true] { if on == On::First || !foot { editor.new_end(End { foot, on }, &[]); } } }
                for (end, range) in all {
                    let document = &editor.document;
                    let clip = Document { paragraphs: document.paragraphs[range].to_vec(), things: document.things.clone(), containers: document.containers.clone(), originals: document.originals.clone(), ..Document::default() };
                    let mut by = editor.imported(&crate::changes::accepted(clip));
                    for paragraph in &mut by { paragraph.within.insert(0, Frame::End(End { on, ..end })); }
                    let at = editor.document.paragraphs.len();
                    editor.put(at..at, by);
                }
            }
            let to = new.or(was).unwrap_or_else(|| editor.start());
            editor.put_cursor(to.paragraph, to.at);
            Ok(())
        })
    }

    /// From a mark to its note, and from a note back to its mark.
    pub fn follow_note(&mut self) -> bool {
        let cursor = self.selected.cursor;
        let near = [Some(cursor), Some(self.beside(cursor, true, false)).filter(|before| before.paragraph == cursor.paragraph)];
        if let Some(id) = near.into_iter().flatten().find_map(|place| self.note_at(place)) {
            let Some(to) = self.document.paragraphs.iter().position(|p| p.within.iter().any(|frame| frame.called() == Some(id))) else { return false };
            self.go(Place { paragraph: to, at: 0 }, false);
            return true;
        }
        let Some(id) = self.here().within.iter().find_map(Frame::called) else { return false };
        let mark = self.document.paragraphs.iter().enumerate().find_map(|(paragraph, p)| p.rich.spans().find(|(_, look)| look.object == id).map(|(range, _)| Place { paragraph, at: range.end }));
        if let Some(to) = mark { self.go(to, false); }
        mark.is_some()
    }
}

/// The paragraph that a paragraph's block begins with: a table is one.
pub fn first(document: &Document, nth: usize) -> usize {
    let within = &document.paragraphs[nth].within;
    within.iter().position(|frame| matches!(frame, Frame::Cell(_))).map_or(nth, |depth| whole(&document.paragraphs, nth, depth).start)
}
