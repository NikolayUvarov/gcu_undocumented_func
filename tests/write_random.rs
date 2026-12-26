//! Documents made of dice, and what the host tests of `write` ask of documents (tests/write_host.rs, write_odt_host.rs, write_docx_host.rs).
use crate::doc::*;

/// Numbers that come out the same each time.
pub struct Dice(pub u64);
impl Dice {
    pub fn roll(&mut self, sides: usize) -> usize { self.0 ^= self.0 << 13; self.0 ^= self.0 >> 7; self.0 ^= self.0 << 17; (self.0 >> 11) as usize % sides }
    pub fn one<'a, T>(&mut self, of: &'a [T]) -> &'a T { &of[self.roll(of.len())] }
}

pub const SCRAPS: [&str; 64] = [
    "слово", "word", "a", "b1", " ", " ", " ", "  ", "*", "**", "***", "_", "__", "~", "~~", "`", "``", "[", "]", "(", ")", "<", ">", "&", "&amp;", "!", "\\", "\\\\", "#", "# ", "## ", "+", "+ ", "- ", "-", "---", "=", "===", "|", "| - |",
    ":", ":::", "{", "}", "{.underline}", ".", "1. ", "2) ", "10", "\"", "'", ",", "e\u{301}", "№", "—", "\t", "http://a.b/c", "<b>", "</b>", "<!--", "-->", "[ ] ", "^", "«",
];

pub fn words(dice: &mut Dice, most: usize) -> String { (0..dice.roll(most + 1)).map(|_| *dice.one(&SCRAPS)).collect() }

pub fn dressed(dice: &mut Dice, document: &mut Document, own: bool, notes: &[Id]) -> Rich {
    let mut rich = Rich::default();
    for _ in 0..dice.roll(6) {
        let mut look = Look::default();
        for mark in [STRONG, EMPHASIS, STRUCK, CODE] { if dice.roll(4) == 0 { look.marks |= mark; } }
        if own { for mark in [UNDERLINE, RAISED, LOWERED] { if dice.roll(7) == 0 { look.marks |= mark; } } if dice.roll(7) == 0 { look.colour = Some([200, 0, 16]); } if dice.roll(9) == 0 { look.behind = Some([255, 255, 0]); } }
        if dice.roll(6) == 0 { look.link = document.thing(Thing::Link { to: ["http://a.b/c", "", "a b", "x(y)", "#sec|t", "\\<&amp;"][dice.roll(6)].into(), title: words(dice, 1) }); }
        match dice.roll(12) {
            0 => { look.object = document.thing(Thing::Image { from: "p.png".into(), words: words(dice, 3).replace(['\t'], " "), title: words(dice, 1), width: if own { dice.roll(2) as u8 * 50 } else { 0 } }); look.marks &= !CODE; }
            1 if !notes.is_empty() => { look.object = *dice.one(notes); look.marks &= !CODE; look.link = 0; }
            2 => { look.object = document.thing(Thing::Tag(["<b>", "</b>", "<i class='x'>"][dice.roll(3)].into())); look.marks &= !CODE; }
            3 => { rich.push(["\n", "\u{2028}"][dice.roll(2)], look); continue; }
            _ => {}
        }
        if look.object != 0 { rich.push("\u{FFFC}", look); } else { rich.push(&words(dice, 4), look); }
    }
    rich
}

pub fn grown(dice: &mut Dice, document: &mut Document, within: &[Frame], own: bool, notes: &[Id], depth: usize) {
    for _ in 0..1 + dice.roll(3) {
        let mut paragraph = Paragraph { within: within.to_vec(), ..Paragraph::default() };
        let inside = |frame: Frame| { let mut within = within.to_vec(); within.push(frame); within };
        match dice.roll(if depth < 3 { 14 } else { 9 }) {
            0..=4 => { paragraph.rich = dressed(dice, document, own, notes); if own { match dice.roll(8) { 0 => paragraph.kind = Kind::Title, 1 => paragraph.align = Align::Centre, 2 => paragraph.page = true, _ => {} } } }
            5 | 6 => { paragraph.kind = Kind::Heading(1 + dice.roll(6) as u8); paragraph.rich = dressed(dice, document, own, notes); if own && dice.roll(6) == 0 { paragraph.align = Align::Right; } }
            7 => paragraph.kind = Kind::Rule,
            8 => { paragraph.kind = Kind::Code; paragraph.rich = Rich::plain(&(0..dice.roll(4)).map(|_| words(dice, 4)).collect::<Vec<_>>().join("\n")); paragraph.info = ["", "rust", "a`b", "x &amp; y"][dice.roll(4)].into(); }
            9 => { let id = document.number(); grown(dice, document, &inside(Frame::Quote(id)), own, notes, depth + 1); continue; }
            10..=12 => {
                let (list, from, loose) = (document.number(), [None, Some(1), Some(0), Some(7)][dice.roll(4)], dice.roll(2) == 0);
                for _ in 0..1 + dice.roll(3) { let item = document.number(); let ticked = [None, None, Some(true), Some(false)][dice.roll(4)]; grown(dice, document, &inside(Frame::Item(Item { list, item, from, loose, ticked })), own, notes, depth + 1); }
                continue;
            }
            _ => {
                let (table, columns, rows) = (document.number(), 1 + dice.roll(3), 1 + dice.roll(3));
                let align: Vec<Align> = (0..columns).map(|_| [Align::Own, Align::Left, Align::Centre, Align::Right][dice.roll(4)]).collect();
                let blocks = own && dice.roll(2) == 0;
                let mut taken = std::collections::BTreeSet::new();
                for row in 0..rows { for column in 0..columns {
                    if taken.contains(&(row, column)) { continue; }
                    let across = 1 + usize::from(own && column + 1 < columns && !taken.contains(&(row, column + 1)) && dice.roll(6) == 0);
                    let down = 1 + usize::from(own && row + 1 < rows && dice.roll(6) == 0);
                    for row in row..row + down { for column in column..column + across { taken.insert((row, column)); } }
                    let within = inside(Frame::Cell(Cell { table, row: row as u32, column: column as u16, down: down as u16, across: across as u16, head: row == 0, align: align[column], face: 0 }));
                    if blocks { grown(dice, document, &within, own, notes, depth + 1); } else { let rich = dressed(dice, document, own, notes); document.paragraphs.push(Paragraph { within, rich, ..Paragraph::default() }); }
                } }
                continue;
            }
        }
        document.paragraphs.push(paragraph);
    }
}

/// A document of dice, with what only such files have.
pub fn any(seed: u64) -> Document {
    let mut dice = Dice(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1);
    let own = seed % 4 != 0;
    let mut document = Document { own, ..Document::default() };
    let notes: Vec<Id> = (0..dice.roll(3)).map(|nth| document.thing(Thing::Note(format!("n{nth}")))).collect();
    grown(&mut dice, &mut document, &[], own, &notes, 0);
    for &note in &notes { grown(&mut dice, &mut document, &[Frame::Note(note)], own, &notes, 1); }
    if own { for paragraph in &mut document.paragraphs { match dice.roll(12) { 0 => paragraph.align = Align::Both, 1 => paragraph.page = true, _ => {} } } }
    // Links that lead to headings.
    let heads: Vec<String> = document.paragraphs.iter().filter(|p| matches!(p.kind, Kind::Heading(_))).map(|p| slug(&p.text().replace(OBJECT, ""))).collect();
    if !heads.is_empty() { for thing in &mut document.things { if let Thing::Link { to, .. } = thing { if to == "#sec|t" && dice.roll(3) > 0 { *to = format!("#{}", dice.one(&heads)); } } } }
    // Things in the letters of programs, which Markdown has no signs for.
    for run in document.paragraphs.iter_mut().flat_map(|p| &mut p.rich.runs) { if run.look.object != 0 && dice.roll(5) == 0 { run.look.marks |= CODE; } }
    document
}

pub fn rounds(few: u64) -> u64 { std::env::var("MIND_ROUNDS").ok().and_then(|rounds| rounds.parse().ok()).unwrap_or(few) }

/// A paragraph in a few words.
pub fn said(document: &Document, nth: usize) -> String {
    let Some(p) = document.paragraphs.get(nth) else { return "nothing".into() };
    let within: Vec<String> = p.within.iter().map(|frame| match frame { Frame::Quote(id) => format!("quote {id}"), Frame::Note(id) => format!("note {id}"), Frame::Item(i) => format!("item {} of {} from {:?} loose {} ticked {:?}", i.item, i.list, i.from, i.loose, i.ticked), Frame::Cell(c) => format!("cell {}:{} of {} {}x{} head {} {:?}", c.row, c.column, c.table, c.down, c.across, c.head, c.align) }).collect();
    let words: Vec<String> = p.rich.spans().map(|(range, look)| format!("{:?}{}{}{}{}{}", &p.rich.text[range], if look.marks > 0 { format!(" {:x}", look.marks) } else { String::new() }, look.colour.map_or(String::new(), |c| format!(" ink {c:?}")), look.behind.map_or(String::new(), |c| format!(" on {c:?}")), document.get(look.link).map_or(String::new(), |t| format!(" {t:?}")), document.get(look.object).map_or(String::new(), |t| format!(" {t:?}")))).collect();
    format!("{:?} {:?} page {} [{}] {}", p.kind, p.align, p.page, within.join(", "), words.join(" | "))
}

/// The paragraphs of a document in few words each.
pub fn all(document: &Document) -> Vec<String> { (0..document.paragraphs.len()).map(|nth| said(document, nth)).collect() }

/// The fewest paragraphs that still lose something say more.
pub fn least(mut document: Document, bad: impl Fn(&Document) -> bool) -> Document {
    let mut nth = 0;
    while nth < document.paragraphs.len() {
        let mut less = document.clone();
        less.paragraphs.remove(nth);
        less.paragraphs = crate::tables::filled(less.paragraphs, 0);
        if less.paragraphs.len() < document.paragraphs.len() && !less.paragraphs.is_empty() && bad(&less) { document = less; } else { nth += 1; }
    }
    document
}

/// Changes of dice in a document: words added, paragraphs taken away, put twice or elsewhere.
pub fn changed(document: &mut Document, dice: &mut Dice) {
    for _ in 0..1 + dice.roll(4) {
        let at = dice.roll(document.paragraphs.len());
        let fixed = document.alone(&document.paragraphs[at]).is_some();
        match dice.roll(6) {
            0..=2 if !fixed => { let p = &mut document.paragraphs[at]; if p.kind != Kind::Rule { let look = p.rich.runs.last().map_or(Look::default(), |run| Look { object: 0, ..run.look }); p.rich.push(" new", look); p.origin = None; } }
            3 if document.paragraphs.len() > 1 => { document.paragraphs.remove(at); }
            4 => { let mut copy = document.paragraphs[at].clone(); copy.origin = None; document.paragraphs.insert(at + 1, copy); }
            5 => { let to = dice.roll(document.paragraphs.len()); document.paragraphs.swap(at, to); }
            _ => {}
        }
    }
    // As the editor keeps it.
    let (mut paragraphs, mut last) = (core::mem::take(&mut document.paragraphs), document.last);
    crate::containers::mended(&mut paragraphs, &mut last, &mut document.containers);
    (document.paragraphs, document.last) = (crate::tables::filled(paragraphs, 0), last);
}

/// The tags of a text, of which some are gone, twice there, or say something else.
pub fn broken(dice: &mut Dice, text: &str) -> String {
    let mut text = text.to_string();
    for _ in 0..1 + dice.roll(3) {
        // Whole tags, mostly: other things end the reading at once.
        let tags: Vec<(usize, usize)> = text.match_indices('<').filter_map(|(at, _)| text[at..].find('>').map(|end| (at, at + end + 1))).collect();
        let ((a, b), (c, d)) = (tags[dice.roll(tags.len())], tags[dice.roll(tags.len())]);
        match dice.roll(6) {
            0 => text.replace_range(a..b, ""),
            1 => { let tag = text[c..d].to_string(); text.insert_str(a, &tag); }
            2 => { let tag = text[c..d].to_string(); text.replace_range(a..b, &tag); }
            3 if b <= c => { let more = text[a..d].to_string(); text.insert_str(d, &more); }
            4 => { let tag = text[a..b].replace(|c: char| c.is_ascii_digit(), ["9999999999", "-1", "0", "x"][dice.roll(4)]); text.replace_range(a..b, &tag); }
            _ => { let tag = text[a..b].replace("=\"", ["=\"&#0;", "='", " \"", "=\"&lt;"][dice.roll(4)]); text.replace_range(a..b, &tag); }
        }
        if text.len() > 200_000 { break; }
    }
    text
}
