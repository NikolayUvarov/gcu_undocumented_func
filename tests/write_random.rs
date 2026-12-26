//! Documents made of dice, for the host tests of `write`'s files (tests/write_host.rs, tests/write_odt_host.rs).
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

pub fn rounds(few: u64) -> u64 { std::env::var("MIND_ROUNDS").ok().and_then(|rounds| rounds.parse().ok()).unwrap_or(few) }
