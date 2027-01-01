//! Documents made of dice, and what the host tests of `write` ask of documents (tests/write_host.rs, write_odt_host.rs, write_docx_host.rs).
use crate::doc::*;
use crate::ends::{End, ENDS};
use crate::headings::{Rule, Rules, Short, FIGURES, GAPS, WAYS};
use crate::paper::{Paper, NAMED};
use crate::pose::Pose;
use crate::site::{Across, Down, Site, Wrap};
use crate::stops::{self, Stop, Stops};
use crate::styles::{allowed, Font, Line, Says, Styles};
use crate::walls::{Drawn, Ground, High, Known, Stand, Stroke, Walls, NONE, USUAL};

/// Numbers that come out the same each time.
pub struct Dice(pub u64);
impl Dice {
    pub fn roll(&mut self, sides: usize) -> usize { self.0 ^= self.0 << 13; self.0 ^= self.0 >> 7; self.0 ^= self.0 << 17; (self.0 >> 11) as usize % sides }
    pub fn one<'a, T>(&mut self, of: &'a [T]) -> &'a T { &of[self.roll(of.len())] }
}

pub const SCRAPS: [&str; 65] = [
    "слово", "word", "Straße", "a", "b1", " ", " ", " ", "  ", "*", "**", "***", "_", "__", "~", "~~", "`", "``", "[", "]", "(", ")", "<", ">", "&", "&amp;", "!", "\\", "\\\\", "#", "# ", "## ", "+", "+ ", "- ", "-", "---", "=", "===", "|", "| - |",
    ":", ":::", "{", "}", "{.underline}", ".", "1. ", "2) ", "10", "\"", "'", ",", "e\u{301}", "№", "—", "\t", "http://a.b/c", "<b>", "</b>", "<!--", "-->", "[ ] ", "^", "«",
];

pub fn words(dice: &mut Dice, most: usize) -> String { (0..dice.roll(most + 1)).map(|_| *dice.one(&SCRAPS)).collect() }

/// Where a picture with these words stands: among the words, at an edge of the text, or anywhere.
pub fn stood(words: &str) -> Option<Site> {
    let sum = words.bytes().map(usize::from).sum::<usize>();
    if sum % 3 > 0 { return [None, Some(Site::LEFT), Some(Site::RIGHT), None][words.len() % 4]; }
    let sum = sum / 3;
    Some(Site {
        across: [Across::Middle, Across::At(330), Across::At(-120), Across::Left, Across::Right, Across::At(700), Across::At(1100)][sum % 7],
        down: [Down::Lower(0), Down::Lower(85), Down::Sheet(900), Down::Lower(-40), Down::Lower(0)][sum / 7 % 5],
        wrap: [Wrap::Both, Wrap::Both, Wrap::Left, Wrap::Right, Wrap::Apart, Wrap::Over, Wrap::Behind][sum / 35 % 7],
    })
}

/// And how it is shown: as its file has it, or stretched, cut, mirrored and turned.
pub fn posed(words: &str) -> Pose {
    let sum = words.bytes().map(|byte| usize::from(byte) * 5).sum::<usize>() + words.len();
    if sum % 5 < 2 { return Pose::default(); }
    let sum = sum / 5;
    Pose {
        high: [1000, 1000, 875, 2300, 10, 60_000][sum % 6],
        cut: [[0; 4], [0; 4], [100, 50, 0, 25], [0, 0, 333, 0], [-90, -1000, 0, 995], [0, 495, 990, 495]][sum / 6 % 6],
        mirrored: sum / 36 % 3 == 0,
        turn: [0, 0, 900, 1800, 2700, 1, 3599, 128, 2005][sum / 108 % 9],
    }.sound().unwrap()
}

pub fn dressed(dice: &mut Dice, document: &mut Document, own: bool, notes: &[Id]) -> Rich {
    let mut rich = Rich::default();
    for _ in 0..dice.roll(6) {
        let mut look = Look::default();
        for mark in [STRONG, EMPHASIS, STRUCK, CODE] { if dice.roll(4) == 0 { look.marks |= mark; } }
        if own { for mark in [UNDERLINE, RAISED, LOWERED, CAPITALS, SMALL] { if dice.roll(7) == 0 { look.marks |= mark; } } if dice.roll(7) == 0 { look.colour = Some([200, 0, 16]); } if dice.roll(9) == 0 { look.behind = Some([255, 255, 0]); }
            if dice.roll(9) == 0 && look.marks & CODE == 0 { look.font = Some([Font::Serif, Font::Sans][dice.roll(2)]); } if dice.roll(9) == 0 { look.size = Some([180, 205, 220, 260, 640][dice.roll(5)]); } }
        if dice.roll(6) == 0 { look.link = document.thing(Thing::Link { to: ["http://a.b/c", "", "a b", "x(y)", "#sec|t", "\\<&amp;"][dice.roll(6)].into(), title: words(dice, 1) }); }
        match dice.roll(12) {
            0 => {
                let (words, title) = (words(dice, 3).replace(['\t'], " "), words(dice, 1));
                // At an edge of the text or among its words, as its own ones say: the dice are for what was there before.
                let (site, pose) = if own { (stood(&words), posed(&words)) } else { Default::default() };
                look.object = document.thing(Thing::Image { from: "p.png".into(), words, title, width: if own { dice.roll(2) as u8 * 50 } else { 0 }, site, pose }); look.marks &= !CODE;
            }
            1 if !notes.is_empty() => { look.object = *dice.one(notes); look.marks &= !CODE; look.link = 0; }
            2 => { look.object = document.thing(Thing::Tag(["<b>", "</b>", "<i class='x'>"][dice.roll(3)].into())); look.marks &= !CODE; }
            3 => { rich.push(["\n", "\u{2028}"][dice.roll(2)], look); continue; }
            _ => {}
        }
        if look.object != 0 { rich.push("\u{FFFC}", look); } else { rich.push(&words(dice, 4), look); }
    }
    rich
}

/// What a paragraph says itself, of dice.
pub fn placed(dice: &mut Dice, paragraph: &Paragraph) -> Says {
    // By dice of its own: so the documents of all seeds stay what they were otherwise.
    let mut close = Dice(dice.0.wrapping_mul(0x9E6D_62D0_6F6A_9A9B) | 1);
    let (close, not) = ((close.roll(4) == 0).then(|| close.roll(4) > 0), [(); 3].map(|()| (close.roll(3) == 0).then_some(false)));
    let mut some = |one: usize| (dice.roll(3) == 0).then(|| dice.roll(one));
    let says = Says {
        above: some(4).map(|n| [0, 60, 125, 480][n]), below: some(4).map(|n| [0, 40, 160, 300][n]), line: some(5).map(|n| [Line::Part(100), Line::Part(120), Line::Part(175), Line::Least(360), Line::Exact(290)][n]),
        left: some(3).map(|n| [0, 50, 125][n]), right: some(3).map(|n| [0, 100, 45][n]), first: some(4).map(|n| [0, 125, -50, 60][n]), size: some(3).map(|n| [160, 210, 560][n]), bold: some(1).map(|_| false), italic: some(1).map(|_| false), page: some(1).map(|_| false), close, underlined: not[0], capitals: not[1], small: not[2], ..Says::default()
    };
    allowed(paragraph, says)
}

/// What a list begins its items with. Its number says it and no roll: so the documents of all seeds stay what they were otherwise.
fn signs(list: Id, numbered: bool, document: &mut Document, within: &[Frame]) -> Id {
    let mut dice = Dice((list as u64).wrapping_mul(0x9E6C_63D0_876A_3F6B) | 1);
    dice.roll(2);
    if dice.roll(2) == 0 { return 0; }
    let around = crate::containers::levels(within);
    let (numbers, signs) = (["(%n)", "%n)", "%n", "Clause %n:", "%1.%n", "%1.%2.%n.", "%2-%n", "%%n%", "[%n] \"", "%1"], ["–", "✓", "»", "a b", "•", "○", "▪", "→ &amp;", "\\", "%1:"]);
    let text = if numbered { dice.one(&numbers) } else { dice.one(&signs) };
    let form = if numbered { dice.one(&FIGURES).0 } else { mind::numbers::Form::Decimal };
    let signs = crate::signs::Signs::new(text, form).filter(|signs| !signs.astray(around));
    document.signed(signs, numbered, around)
}

pub fn grown(dice: &mut Dice, document: &mut Document, within: &[Frame], own: bool, notes: &[Id], depth: usize) {
    for _ in 0..1 + dice.roll(3) {
        let mut paragraph = Paragraph { within: within.to_vec(), ..Paragraph::default() };
        let inside = |frame: Frame| { let mut within = within.to_vec(); within.push(frame); within };
        match dice.roll(if depth < 3 { 14 } else { 9 }) {
            0..=4 => { paragraph.rich = dressed(dice, document, own, notes); // A list of contents takes no roll of its own: so the documents of all seeds stay what they were otherwise.
                let listed = Some(paragraph.text().len()).filter(|len| len % 3 == 0 && crate::contents::allowed(within)).map(|len| Kind::Contents(1 + (len / 3 % 6) as u8));
                if own { match dice.roll(8) { 0 => paragraph.kind = listed.unwrap_or(Kind::Title), 1 => paragraph.align = Align::Centre, 2 => paragraph.page = Opens::page(), _ => {} } } }
            5 | 6 => { paragraph.kind = Kind::Heading(1 + dice.roll(6) as u8); paragraph.rich = dressed(dice, document, own, notes); if own && dice.roll(6) == 0 { paragraph.align = Align::Right; } }
            7 => paragraph.kind = Kind::Rule,
            8 => { paragraph.kind = Kind::Code; paragraph.rich = Rich::plain(&(0..dice.roll(4)).map(|_| words(dice, 4)).collect::<Vec<_>>().join("\n")); paragraph.info = ["", "rust", "a`b", "x &amp; y"][dice.roll(4)].to_string().into(); }
            9 => { let id = document.number(); grown(dice, document, &inside(Frame::Quote(id)), own, notes, depth + 1); continue; }
            10..=12 => {
                let (list, from, loose) = (document.number(), [None, Some(1), Some(0), Some(7)][dice.roll(4)], dice.roll(2) == 0);
                let signs = if own { signs(list, from.is_some(), document, within) } else { 0 };
                for _ in 0..1 + dice.roll(3) { let item = document.number(); let ticked = [None, None, Some(true), Some(false)][dice.roll(4)]; grown(dice, document, &inside(Frame::Item(Item { list, item, from, loose, ticked, signs })), own, notes, depth + 1); }
                continue;
            }
            _ => {
                let (table, columns, rows) = (document.number(), 1 + dice.roll(3), 1 + dice.roll(3));
                let align: Vec<Align> = (0..columns).map(|_| [Align::Own, Align::Left, Align::Centre, Align::Right][dice.roll(4)]).collect();
                let blocks = own && dice.roll(2) == 0;
                let spread = if own && dice.roll(3) == 0 { let one = spread(dice, columns); document.spreads(one) } else { 0 };
                let mut taken = std::collections::BTreeSet::new();
                for row in 0..rows { for column in 0..columns {
                    if taken.contains(&(row, column)) { continue; }
                    let across = 1 + usize::from(own && column + 1 < columns && !taken.contains(&(row, column + 1)) && dice.roll(6) == 0);
                    let down = 1 + usize::from(own && row + 1 < rows && dice.roll(6) == 0);
                    for row in row..row + down { for column in column..column + across { taken.insert((row, column)); } }
                    let within = inside(Frame::Cell(Cell { table, row: row as u32, column: column as u16, down: down as u16, across: across as u16, head: row == 0, align: align[column], face: 0, spread, walls: 0 }));
                    if blocks { grown(dice, document, &within, own, notes, depth + 1); } else { let rich = dressed(dice, document, own, notes); document.paragraphs.push(Paragraph { within, rich, ..Paragraph::default() }); }
                } }
                continue;
            }
        }
        if own && dice.roll(5) == 0 { paragraph.own = placed(dice, &paragraph); }
        document.paragraphs.push(paragraph);
    }
}

/// A line of a cell, and how all of one may look.
pub fn line(dice: &mut Dice) -> Stroke {
    match dice.roll(5) { 0 => NONE, 1 | 2 => USUAL, _ => Stroke { thick: [2, 4, 6, 8, 12, 24][dice.roll(6)], drawn: [Drawn::Solid, Drawn::Solid, Drawn::Dotted, Drawn::Dashed, Drawn::Double][dice.roll(5)], ink: [[0, 0, 0], [0x80, 0x80, 0x80], [0xC0, 0, 0x20]][dice.roll(3)] } }
}
pub fn look(dice: &mut Dice) -> Walls {
    let all = line(dice);
    let mut walls = Walls { lines: [all; 4], ..Walls::default() };
    if dice.roll(3) == 0 { walls.lines[dice.roll(4)] = line(dice); }
    walls.ground = match dice.roll(6) { 0 => Ground::Bare, 1 => Ground::Ink([0xFF, 0xF0, 0x80]), 2 => Ground::Ink([0x10, 0x20, 0x60]), _ => Ground::Own };
    walls.stand = [Stand::Top, Stand::Top, Stand::Middle, Stand::Bottom][dice.roll(4)];
    walls.high = match dice.roll(6) { 0 => High::Least(50 + dice.roll(300) as u16), 1 => High::Exact(30 + dice.roll(200) as u16), _ => High::Own };
    if dice.roll(4) == 0 { walls.room = [dice.roll(40) as u16, dice.roll(60) as u16, dice.roll(40) as u16, dice.roll(60) as u16]; }
    walls
}
/// Lines around some paragraphs, and grounds behind some, neighbours often alike; room is what all kinds of files can say.
pub fn boxed(dice: &mut Dice, document: &mut Document) {
    let (mut known, mut last) = (Known::default(), crate::walls::PLAIN);
    for nth in 0..document.paragraphs.len() {
        if !crate::walls::takes(&document.paragraphs[nth]) { continue; }
        match dice.roll(8) {
            0 => { let look = look(dice); last = Walls { room: std::array::from_fn(|_| [0, 4, 14, 14, 35, 71][dice.roll(6)]), ..look }; if dice.roll(3) == 0 { last.lines = [NONE; 4]; last.lines[dice.roll(4)] = line(dice); } }
            1 | 2 => {}
            _ => continue,
        }
        document.paragraphs[nth].walls = known.boxed(document, last);
    }
}
/// Some tables of a document get cells that look otherwise than usual.
pub fn walled(dice: &mut Dice, document: &mut Document) {
    let deepest = document.paragraphs.iter().map(|p| p.within.len()).max().unwrap_or(0);
    let mut known = Known::default();
    for depth in 0..deepest {
        let (mut table, mut looks, mut usual) = (0, vec![0], 1);
        for (cell, range) in crate::walls::cells(&document.paragraphs, 0..document.paragraphs.len(), depth) {
            if cell.table != table { (table, looks, usual) = (cell.table, (0..3).map(|_| { let look = look(dice); known.id(document, look) }).collect(), 1 + dice.roll(4)); }
            let id = if dice.roll(usual) == 0 { looks[dice.roll(3)] } else { looks[0] };
            for paragraph in &mut document.paragraphs[range] { if let Some(Frame::Cell(cell)) = paragraph.within.get_mut(depth) { cell.walls = id; } }
        }
    }
    let mut paragraphs = std::mem::take(&mut document.paragraphs);
    crate::walls::settled(document, &mut paragraphs);
    document.paragraphs = paragraphs;
}

/// How a table of so many columns may be spread out.
pub fn spread(dice: &mut Dice, columns: usize) -> Spread {
    let align = [Align::Own, Align::Centre, Align::Right][dice.roll(3)];
    let even = 100 + dice.roll(600) as u16;
    let part = dice.roll(3) == 0;
    let columns = match dice.roll(4) { 0 => Vec::new(), _ if part => Spread::shares(&(0..columns).map(|_| 1.0 + dice.roll(6) as f32).collect::<Vec<_>>(), [1000.0, 1000.0, 500.0, 337.0][dice.roll(4)]), 1 => vec![even; columns], _ => (0..columns).map(|_| 60 + dice.roll(900) as u16).collect() };
    Spread { columns, part, align, indent: if align == Align::Own && dice.roll(3) == 0 { dice.roll(400) as i16 - 100 } else { 0 } }.sound().unwrap_or_default()
}

/// A document without its comments.
pub fn bare(mut document: Document) -> Document {
    let spots: Vec<Id> = (1..=document.things.len() as Id).filter(|&id| matches!(document.get(id), Some(Thing::Spot(_)))).collect();
    for p in &mut document.paragraphs {
        let mut rich = Rich::default();
        for (range, look) in p.rich.spans().filter(|(_, look)| !spots.contains(&look.object)) { rich.push(&p.rich.text[range], Look { said: 0, ..look }); }
        p.rich = rich;
    }
    document.comments.clear();
    document
}

/// The comments of a document, each with the words it is on.
pub fn talks(document: &Document) -> Vec<String> {
    let of = |id: Id| {
        let words = |rich: &Rich| rich.spans().filter(|(_, look)| document.said(look.said).contains(&id)).map(|(range, _)| &rich.text[range]).collect::<String>();
        document.paragraphs.iter().map(|p| words(&p.rich)).filter(|words| !words.is_empty()).collect::<Vec<_>>().join("/")
    };
    let mut ids: Vec<Id> = crate::comments::standing(document).into_iter().map(|(id, _)| id).collect();
    ids.dedup();
    ids.into_iter().map(|id| { let one = &document.comments[&id]; format!("{:?}{} {}", of(id), if one.done { " settled" } else { "" }, one.said.iter().map(|r| format!("[{} {} {:?}]", r.who, r.when, r.words)).collect::<Vec<_>>().join("")) }).collect()
}

/// What dice did to the words of a document and to the ends of its paragraphs. `moved`: some of it was moved.
pub fn tracked(dice: &mut Dice, document: &mut Document, moved: bool) {
    let hand = |dice: &mut Dice| Hand { who: dice.one(&["Ann", "", "Анна \"А\" & |Б|", "x\\"]).to_string(), when: dice.one(&["", "2026-12-26T10:00:00", "1999-01-02T03:04:05"]).to_string(), moved: moved && dice.roll(4) == 0 };
    let ids: Vec<Id> = (0..1 + dice.roll(4)).map(|_| { let what = dice.roll(5); let change = Change { came: (what != 1 && what != 3).then(|| hand(dice)), gone: (what == 1 || what >= 3).then(|| hand(dice)) }; document.thing(Thing::Change(change)) }).collect();
    let mut left = 0;
    let mut now = 0;
    for nth in 0..document.paragraphs.len() {
        let p = &document.paragraphs[nth];
        if p.raw() || p.kind == Kind::Rule || document.alone(p).is_some() { left = 0; continue; }
        let was = std::mem::take(&mut document.paragraphs[nth].rich);
        let mut rich = Rich::default();
        for (range, look) in was.spans() { for c in was.text[range].chars() {
            if left == 0 { (left, now) = (1 + dice.roll(12), if dice.roll(2) == 0 { 0 } else { *dice.one(&ids) }); }
            left -= 1;
            // A place is of nobody.
            let change = if matches!(document.get(look.object), Some(Thing::Spot(_))) { 0 } else { now };
            rich.push(c.encode_utf8(&mut [0; 4]), Look { change, ..look });
        } }
        document.paragraphs[nth].rich = rich;
        document.paragraphs[nth].end = if dice.roll(3) == 0 { *dice.one(&ids) } else { 0 };
    }
}

/// Remarks of dice.
pub fn remark(dice: &mut Dice) -> Remark { Remark::new(*dice.one(&["Ann", "", "Анна \"А\" & |Б|", "x\\", "&amp; </b>", "'"]), *dice.one(&["", "2026-12-26T10:00:00", "1999-01-02T03:04:05"]), &words(dice, 5).replace('\t', "\n")) }

/// Comments of dice over the words of a document, and at places among them.
pub fn commented(dice: &mut Dice, document: &mut Document) {
    for _ in 0..dice.roll(5) {
        let open = |document: &Document, nth: usize| { let p = &document.paragraphs[nth]; !p.raw() && p.kind != Kind::Rule && document.alone(p).is_none() };
        let first = dice.roll(document.paragraphs.len());
        let last = (first + dice.roll(3) * dice.roll(3)).min(document.paragraphs.len() - 1);
        if !open(document, first) || !open(document, last) { continue; }
        let mut place = |document: &Document, nth: usize| { let text = document.paragraphs[nth].text(); let mut at = dice.roll(text.len() + 1); while !text.is_char_boundary(at) { at -= 1; } at };
        let (mut from, mut to) = (place(document, first), place(document, last));
        if first == last && from > to { core::mem::swap(&mut from, &mut to); }
        let comment = Comment { said: (0..1 + dice.roll(3)).map(|_| remark(dice)).collect(), done: dice.roll(4) == 0 };
        let id = document.number();
        document.comments.insert(id, comment);
        if first == last && from == to {
            let (object, said) = (document.thing(Thing::Spot(id)), document.say(vec![id]));
            let mut sign = Rich::default();
            sign.push("\u{FFFC}", Look { object, said, ..Look::default() });
            document.paragraphs[first].rich.replace(from..from, &sign);
            continue;
        }
        for nth in (first..=last).filter(|&nth| open(document, nth)).collect::<Vec<_>>() {
            let was = std::mem::take(&mut document.paragraphs[nth].rich);
            let (start, end) = (if nth == first { from } else { 0 }, if nth == last { to } else { was.text.len() });
            let mut now = was.part(0..start);
            for (range, look) in was.part(start..end).spans() { let mut ids = document.said(look.said).to_vec(); ids.push(id); let said = document.say(ids); now.push(&was.text[start..][range], Look { said, ..look }); }
            now.append(&was.part(end..was.text.len()));
            document.paragraphs[nth].rich = now;
        }
    }
}

/// Paper of any size with any margins.
pub fn sheet(seed: u64) -> Paper {
    let mut dice = Dice(seed.wrapping_mul(0xD6E8_FEB8_6659_FD93) | 1);
    let (_, wide, high) = NAMED[dice.roll(NAMED.len())];
    let mut paper = Paper { wide, high, margins: [0; 4].map(|_| dice.roll(500) as u16), ..Paper::default() };
    if dice.roll(3) == 0 { paper.margins = [dice.roll(400) as u16; 4]; }
    match dice.roll(4) { 0 => (paper.wide, paper.high) = (high, wide), 1 => (paper.wide, paper.high) = (1300 + dice.roll(9000) as u16, 1300 + dice.roll(9000) as u16), _ => {} }
    paper.sound().unwrap_or_default()
}

/// A document of dice, with what only such files have.
/// How the kinds of paragraphs may look, some of them otherwise than in a new document.
pub fn looked(seed: u64) -> Styles {
    let mut dice = Dice(seed.wrapping_mul(0xA076_1D64_78BD_642F) | 1);
    let mut styles = Styles::default();
    for _ in 0..1 + dice.roll(4) {
        let at = dice.roll(styles.all.len());
        let (new, says) = (Styles::default().all[0], &mut styles.all[at]);
        for _ in 0..1 + dice.roll(4) {
            let none = dice.roll(6) == 0;
            macro_rules! put { ($field:ident, $made:expr) => { says.$field = if none { if at == 0 { new.$field } else { None } } else { Some($made) } } }
            match dice.roll(13) {
                0 => put!(font, [Font::Serif, Font::Sans, Font::Mono][dice.roll(3)]),
                1 => put!(size, if dice.roll(8) == 0 { 40 + dice.roll(3961) as u16 } else { 120 + dice.roll(400) as u16 }),
                2 => put!(bold, dice.roll(2) == 0),
                3 => put!(italic, dice.roll(2) == 0),
                4 => says.colour = (!none).then(|| [0; 3].map(|_: u8| dice.roll(256) as u8)),
                5 => put!(align, [Align::Left, Align::Centre, Align::Right, Align::Both][dice.roll(4)]),
                6 => put!(above, dice.roll(600) as u16),
                7 => put!(below, dice.roll(600) as u16),
                8 => put!(line, match dice.roll(4) { 0 => Line::Least(20 + dice.roll(700) as u16), 1 => Line::Exact(20 + dice.roll(700) as u16), _ => Line::Part(50 + dice.roll(451) as u16) }),
                9 => put!(left, dice.roll(500) as i16),
                10 => put!(right, dice.roll(500) as i16),
                11 => put!(first, dice.roll(600) as i16 - 200),
                _ => if at > 0 { put!(page, dice.roll(2) == 0) },
            }
        }
    }
    let mut close = Dice(seed.wrapping_mul(0x9E6D_62D0_6F6A_9A9B) | 1);
    if close.roll(3) == 0 { for _ in 0..1 + close.roll(3) { let at = close.roll(styles.all.len()); styles.all[at].close = Some(close.roll(3) > 0); } }
    // What came later has dice of its own too: lines under words, and capitals (000-APP-0412).
    let mut marks = Dice(seed.wrapping_mul(0xD6E8_FEB8_6659_FD93) | 1);
    if marks.roll(2) == 0 { for _ in 0..1 + marks.roll(4) {
        let (at, yes) = (marks.roll(styles.all.len()), Some(marks.roll(4) > 0));
        match marks.roll(3) { 0 => styles.all[at].underlined = yes, 1 => styles.all[at].capitals = yes, _ => styles.all[at].small = yes }
    } }
    // Letters apart as well (000-APP-0422).
    let mut apart = Dice(seed.wrapping_mul(0xA24B_AED4_963E_E407) | 1);
    if apart.roll(3) == 0 { let at = apart.roll(styles.all.len()); styles.all[at].apart = Some([0, -10, 5, 20, 45][apart.roll(5)]); }
    styles.numbers = numbered(seed);
    styles.sound().unwrap()
}
/// How the headings are numbered, by dice of their own: so the documents of all seeds stay what they were otherwise.
pub fn numbered(seed: u64) -> Rules {
    let mut dice = Dice(seed.wrapping_mul(0xD6E8_FEB8_6659_FD93) | 1);
    let mut rules: Rules = [None; 6];
    match dice.roll(5) {
        0 => WAYS[dice.roll(WAYS.len())].rules(),
        1 | 2 => {
            for level in 0..rules.len() {
                let mut text = String::new();
                for _ in 0..dice.roll(4) { text += &match dice.roll(6) { 0 => String::from(["Part ", "§ ", "a: ", " #", "100%", "\"", "&amp;", "Глава "][dice.roll(8)]), 1 => ["(", ")", ".", "-"][dice.roll(4)].into(), _ => format!("%{}.", 1 + dice.roll(level + 1)) }; }
                if dice.roll(4) > 0 { rules[level] = Some(Rule { text: Short::of(&text).unwrap(), form: FIGURES[dice.roll(FIGURES.len())].0, start: [1, 1, 1, 0, 4, 27][dice.roll(6)], gap: GAPS[dice.roll(3)].0, through: dice.roll(6) == 0 }); }
            }
            rules
        }
        _ => rules,
    }
}
/// Some pages that a paragraph begins are on paper of their own.
pub fn sheeted(dice: &mut Dice, document: &mut Document) {
    let own = [document.paper, sheet(dice.roll(1 << 16) as u64), Paper { wide: document.paper.high, high: document.paper.wide, ..document.paper }.sound().unwrap_or_default()];
    for paragraph in document.paragraphs.iter_mut().filter(|p| p.page.on()) { if dice.roll(2) == 0 { paragraph.page = (*dice.one(&own)).into(); } }
}
pub fn any(seed: u64) -> Document {
    let mut dice = Dice(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1);
    let own = seed % 4 != 0;
    let mut document = Document { own, recording: seed % 5 == 0, ..Document::default() };
    if own && seed % 7 == 0 { document.paper = sheet(seed); }
    if own && seed % 6 == 1 { document.styles = looked(seed); }
    if own && seed % 6 == 5 { document.styles.numbers = numbered(seed); }
    let notes: Vec<Id> = (0..dice.roll(3)).map(|nth| document.thing(Thing::Note(format!("n{nth}")))).collect();
    grown(&mut dice, &mut document, &[], own, &notes, 0);
    for &note in &notes { grown(&mut dice, &mut document, &[Frame::Note(note)], own, &notes, 1); }
    if own && seed % 5 == 3 { ended(&mut Dice(seed.wrapping_mul(0x8EBC_6AF0_9C88_C6E3) | 1), &mut document); }
    if own { for paragraph in &mut document.paragraphs { match dice.roll(12) { 0 => paragraph.align = Align::Both, 1 => paragraph.page = Opens::page(), _ => {} } } }
    if own { for (nth, paragraph) in document.paragraphs.iter_mut().enumerate() { if (seed + nth as u64) % 9 == 4 { paragraph.own = allowed(paragraph, Says { number: Some(false), ..paragraph.own }); } } }
    if own && seed % 3 == 1 {
        let mut apart = Dice(seed.wrapping_mul(0xA24B_AED4_963E_E407) | 1);
        for run in document.paragraphs.iter_mut().filter(|p| !p.raw()).flat_map(|p| &mut p.rich.runs) { if run.look.object == 0 && apart.roll(6) == 0 { run.look.apart = Some([0, -10, 5, 20, 45][apart.roll(5)]); } }
    }
    // Links that lead to headings.
    let heads: Vec<String> = document.paragraphs.iter().filter(|p| matches!(p.kind, Kind::Heading(_))).map(|p| slug(&p.text().replace(OBJECT, ""))).collect();
    if !heads.is_empty() { for thing in &mut document.things { if let Thing::Link { to, .. } = thing { if to == "#sec|t" && dice.roll(3) > 0 { *to = format!("#{}", dice.one(&heads)); } } } }
    // Things in the letters of programs, which Markdown has no signs for.
    for run in document.paragraphs.iter_mut().flat_map(|p| &mut p.rich.runs) { if run.look.object != 0 && dice.roll(5) == 0 { run.look.marks |= CODE; } }
    if own { commented(&mut dice, &mut document); }
    if own && seed % 3 != 1 { walled(&mut Dice(seed.wrapping_mul(0x5851_F42D_4C95_7F2D) | 1), &mut document); }
    if own && dice.roll(3) == 0 { tracked(&mut dice, &mut document, false); }
    // With dice of their own, so that the rest of a seed stays what it was.
    let mut dice = Dice(seed.wrapping_mul(0xD6E8_FEB8_6659_FD93) | 1);
    if own && seed % 3 == 1 { captioned(&mut Dice(seed.wrapping_mul(0xA24B_AED4_963E_E407) | 1), &mut document); }
    if own && seed % 4 == 1 { referring(&mut Dice(seed.wrapping_mul(0xE703_7ED1_A0B4_28DB) | 1), &mut document); }
    if own && seed % 9 == 2 { document.styles.step = [100, 127, 200, 333][dice.roll(4)]; }
    if own { for paragraph in document.paragraphs.iter_mut().filter(|p| stops::takes(p)) { if dice.roll(5) == 0 { paragraph.stops = stopped(&mut dice); } } }
    if own && seed % 2 == 0 { boxed(&mut Dice(seed.wrapping_mul(0x9FB2_1C65_1E98_DF25) | 1), &mut document); }
    if own && seed % 3 == 2 { sheeted(&mut Dice(seed.wrapping_mul(0xB492_B66F_BE98_F273) | 1), &mut document); }
    if own && seed % 5 == 2 { beside(&mut Dice(seed.wrapping_mul(0x8A5C_D789_635D_2DFF) | 1), &mut document); }
    document
}

/// Whether each box is called and has words: a document that has lost a box's sign is no smaller case of a fault.
pub fn called(document: &Document) -> bool {
    let shown = crate::boxes::shown(document);
    document.paragraphs.iter().filter_map(crate::boxes::of).all(|id| shown.contains_key(&id)) && crate::boxes::called(document, &document.paragraphs).iter().all(|id| shown.contains_key(id))
}
/// A box of dice, without a name.
pub fn one_box(dice: &mut Dice) -> crate::boxes::Boxed {
    let walls = if dice.roll(3) == 0 { crate::boxes::Boxed::plain() } else { look(dice) };
    let site = Site {
        across: [Across::Left, Across::Middle, Across::Right, Across::At(300), Across::At(-120), Across::At(900)][dice.roll(6)],
        down: [Down::Lower(0), Down::Lower(60), Down::Lower(-45), Down::Sheet(700)][dice.roll(4)],
        wrap: [Wrap::Both, Wrap::Both, Wrap::Left, Wrap::Right, Wrap::Apart, Wrap::Over, Wrap::Behind][dice.roll(7)],
    };
    crate::boxes::Boxed { name: String::new(), site, wide: [150, 300, 455, 600, 1200][dice.roll(5)], walls }
}
/// Boxes of dice beside the text, with words of their own (000-APP-0383).
pub fn beside(dice: &mut Dice, document: &mut Document) {
    let open = |document: &Document| (0..document.paragraphs.len()).filter(|&nth| { let p = &document.paragraphs[nth]; !p.raw() && p.kind != Kind::Rule && document.alone(p).is_none() && crate::boxes::allowed(&p.within) }).collect::<Vec<_>>();
    for _ in 0..1 + dice.roll(3) {
        let there = open(document);
        if there.is_empty() { return; }
        let nth = *dice.one(&there);
        let rich = &document.paragraphs[nth].rich;
        let at = dice.roll(rich.text.len() + 1);
        if !rich.text.is_char_boundary(at) { continue; }
        let look = if at < rich.text.len() { rich.look(at) } else { Look::default() };
        let one = crate::boxes::Boxed { name: crate::boxes::unused(document), ..one_box(dice) }.sound();
        let id = document.thing(Thing::Box(one));
        let mut sign = Rich::default();
        sign.push("\u{FFFC}", Look { object: id, marks: look.marks & (STRONG | EMPHASIS), change: 0, said: if at > 0 { look.said } else { 0 }, ..Look::default() });
        document.paragraphs[nth].rich.replace(at..at, &sign);
        document.paragraphs[nth].origin = None;
        grown(dice, document, &[Frame::Box(id)], true, &[], 2);
    }
}

/// Heads and feet of dice, and numbers of pages in them and in the text.
pub fn ended(dice: &mut Dice, document: &mut Document) {
    let from = document.paragraphs.len();
    for &end in ENDS.iter().filter(|end| dice.roll(if end.on == crate::ends::On::All { 2 } else { 4 }) == 0).collect::<Vec<&End>>() { grown(dice, document, &[Frame::End(end)], true, &[], 2); }
    let counts = [Count::Page, Count::Pages].map(|count| document.thing(Thing::Count(count)));
    for nth in 0..document.paragraphs.len() {
        let p = &document.paragraphs[nth];
        if dice.roll(if nth >= from { 2 } else { 9 }) > 0 || matches!(p.kind, Kind::Code | Kind::Rule | Kind::Html | Kind::Matter) || document.alone(p).is_some() { continue; }
        let look = Look { object: *dice.one(&counts), marks: [0, STRONG, EMPHASIS][dice.roll(3)], ..Look::default() };
        let text = document.paragraphs[nth].text();
        let at = dice.roll(text.len() + 1);
        if !text.is_char_boundary(at) { continue; }
        let mut sign = Rich::default();
        sign.push("\u{FFFC}", look);
        document.paragraphs[nth].rich.replace(at..at, &sign);
    }
    if dice.roll(3) == 0 { document.paper.ends = [dice.roll(300) as u16, dice.roll(300) as u16]; document.paper = document.paper.sound().unwrap_or_default(); }
}

/// Captions of dice, and numbers in them and elsewhere.
pub fn captioned(dice: &mut Dice, document: &mut Document) {
    let of = ["Figure", "Table", "Рисунок", "figure", "Eq_2"].map(|of| document.thing(Thing::Nth { of: of.into(), is: 0 }));
    for nth in 0..document.paragraphs.len() {
        let p = &document.paragraphs[nth];
        if matches!(p.kind, Kind::Code | Kind::Rule | Kind::Html | Kind::Matter) || document.alone(p).is_some() { continue; }
        let caption = p.kind == Kind::Body && dice.roll(3) == 0;
        if caption { document.paragraphs[nth].kind = Kind::Caption; }
        for _ in 0..if caption { dice.roll(3) } else { usize::from(dice.roll(8) == 0) } {
            let rich = &document.paragraphs[nth].rich;
            let at = dice.roll(rich.text.len() + 1);
            if !rich.text.is_char_boundary(at) { continue; }
            // Some are among words that came or are gone.
            let change = if at < rich.text.len() && dice.roll(2) == 0 { rich.look(at).change } else { 0 };
            // Within words that something is said of it is one of them.
            let said = if at > 0 && at < rich.text.len() { rich.look(at).said } else { 0 };
            let mut sign = Rich::default();
            sign.push("\u{FFFC}", Look { object: *dice.one(&of), marks: [0, STRONG, EMPHASIS][dice.roll(3)], change, said, ..Look::default() });
            document.paragraphs[nth].rich.replace(at..at, &sign);
        }
    }
    crate::series::renumbered(document);
}

/// A document where references only stand: a file has names, ways and words of its own for them.
pub fn unnamed(mut document: Document) -> Document {
    for paragraph in &mut document.paragraphs { paragraph.name.clear(); }
    for thing in &mut document.things { if let Thing::Refer { to, by, is } = thing { (*to, *by, *is) = (String::new(), By::Words, String::new()); } }
    document
}

/// A document without what is told of its boxes beside its text.
pub fn unboxed(mut document: Document) -> Document {
    for thing in &mut document.things { if let Thing::Box(one) = thing { *one = crate::boxes::Boxed::named(core::mem::take(&mut one.name)); } }
    document
}

/// References of dice to headings, captions and other paragraphs, each of which says something.
pub fn referring(dice: &mut Dice, document: &mut Document) {
    crate::series::renumbered(document);
    let open = |document: &Document, nth: usize| { let p = &document.paragraphs[nth]; !p.raw() && p.kind != Kind::Rule && document.alone(p).is_none() };
    // Those that hold a reference may be led to as well: they are given names first.
    let mut there: Vec<(usize, Vec<By>)> = Vec::new();
    for nth in 0..document.paragraphs.len() {
        if !open(document, nth) || dice.roll(if document.paragraphs[nth].kind == Kind::Body { 6 } else { 2 }) > 0 { continue; }
        let ways: Vec<By> = crate::refers::ways(document, nth).into_iter().map(|(by, _)| by).collect();
        if !ways.is_empty() { there.push((nth, ways)); }
    }
    if there.is_empty() { return; }
    for (count, (nth, _)) in there.iter().enumerate() { document.paragraphs[*nth].name = [format!("n{count}"), format!("Место-{count}"), format!("_r.{count}")][dice.roll(3)].clone().into(); }
    for nth in 0..document.paragraphs.len() {
        if !open(document, nth) || matches!(document.paragraphs[nth].kind, Kind::Code | Kind::Html) || dice.roll(4) > 0 { continue; }
        for _ in 0..1 + dice.roll(2) {
            let rich = &document.paragraphs[nth].rich;
            let at = dice.roll(rich.text.len() + 1);
            if !rich.text.is_char_boundary(at) { continue; }
            let change = if at < rich.text.len() && dice.roll(2) == 0 { rich.look(at).change } else { 0 };
            let said = if at > 0 && at < rich.text.len() { rich.look(at).said } else { 0 };
            let (target, ways) = dice.one(&there).clone();
            let object = document.thing(Thing::Refer { to: document.paragraphs[target].name.text(), by: *dice.one(&ways), is: String::new() });
            let mut sign = Rich::default();
            sign.push("\u{FFFC}", Look { object, marks: [0, STRONG, EMPHASIS][dice.roll(3)], change, said, ..Look::default() });
            document.paragraphs[nth].rich.replace(at..at, &sign);
        }
    }
    crate::refers::followed(document);
}

/// Where the tabs of a paragraph may lead to.
pub fn stopped(dice: &mut Dice) -> Stops {
    let near = 1 + dice.roll(60) as i16;
    stops::sound((0..1 + dice.roll(4)).map(|nth| Stop { at: near + nth as i16 * 300 + dice.roll(200) as i16, side: stops::SIDES[dice.roll(7) % 4], lead: *stops::LEADS.get(dice.roll(9)).unwrap_or(&stops::Lead::None) }).collect())
}

pub fn rounds(few: u64) -> u64 { std::env::var("MIND_ROUNDS").ok().and_then(|rounds| rounds.parse().ok()).unwrap_or(few) }

/// A paragraph in a few words.
pub fn said(document: &Document, nth: usize) -> String {
    let Some(p) = document.paragraphs.get(nth) else { return "nothing".into() };
    let within: Vec<String> = p.within.iter().map(|frame| match frame { Frame::Quote(id) => format!("quote {id}"), Frame::Note(id) => format!("note {id}"), Frame::Box(id) => format!("box {id}"), Frame::End(end) => end.name().to_string(), Frame::Item(i) => format!("item {} of {} from {:?} loose {} ticked {:?}{}", i.item, i.list, i.from, i.loose, i.ticked, document.signs(i.signs).map_or(String::new(), |signs| format!(" {}", signs.words()))), Frame::Cell(c) => format!("cell {}:{} of {} {}x{} head {} {:?}{}", c.row, c.column, c.table, c.down, c.across, c.head, c.align, document.spread(c.spread).map_or(String::new(), |spread| format!(" {}", crate::attributes::written(&crate::attributes::Attributes::of_table(spread)))) + &if c.walls == 0 { String::new() } else { let mut words = Vec::new(); crate::walls::Told::between(&Walls::default(), &document.walls(c.walls)).words(&mut words); format!(" {}", words.join(" ")) }) }).collect();
    let words: Vec<String> = p.rich.spans().map(|(range, look)| format!("{:?}{}{}{}{}{}{}{}", &p.rich.text[range], done(document, look.change), if look.said != 0 { format!(" said {:?}", document.said(look.said).iter().map(|id| document.comments.get(id).map(|c| c.said.iter().map(|r| r.words.as_str()).collect::<Vec<_>>())).collect::<Vec<_>>()) } else { String::new() }, if look.marks > 0 { format!(" {:x}", look.marks) } else { String::new() }, look.colour.map_or(String::new(), |c| format!(" ink {c:?}")), look.behind.map_or(String::new(), |c| format!(" on {c:?}")), document.get(look.link).map_or(String::new(), |t| format!(" {t:?}")), document.get(look.object).map_or(String::new(), |t| format!(" {t:?}")))).collect();
    let own = crate::attributes::written(&crate::attributes::Attributes { own: p.own, stops: p.stops.clone(), walls: crate::walls::Told::between(&crate::walls::PLAIN, &document.boxed(p.walls)), ..Default::default() });
    format!("{:?} {:?}{} page {} [{}] {}{}", p.kind, p.align, if own.is_empty() { own } else { format!(" {own}") }, p.page.sheet().map_or(p.page.on().to_string(), Paper::said), within.join(", "), words.join(" | "), if p.end == 0 { String::new() } else { format!(" end{}", done(document, p.end)) })
}
/// Who put something in and took it out: ` +Ann -Bob`.
fn done(document: &Document, id: Id) -> String { document.change(id).map_or(String::new(), |change| [(" +", &change.came), (" -", &change.gone)].iter().filter_map(|(sign, hand)| hand.as_ref().map(|hand| format!("{sign}{}{}", hand.who, if hand.moved { " moved" } else { "" }))).collect()) }

/// The paragraphs of a document in few words each.
pub fn all(document: &Document) -> Vec<String> { (0..document.paragraphs.len()).map(|nth| said(document, nth)).collect() }

/// The fewest paragraphs that still lose something say more.
pub fn least(mut document: Document, bad: impl Fn(&Document) -> bool) -> Document {
    let mut nth = 0;
    while nth < document.paragraphs.len() {
        let mut less = document.clone();
        less.paragraphs.remove(nth);
        let firsts = crate::tables::firsts(&less.paragraphs);
        less.paragraphs = crate::tables::filled(less.paragraphs, 0);
        crate::tables::narrowed(&mut less, &firsts);
        if less.paragraphs.len() < document.paragraphs.len() && !less.paragraphs.is_empty() && called(&less) && bad(&less) { document = less; } else { nth += 1; }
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
    let firsts = crate::tables::firsts(&paragraphs);
    (document.paragraphs, document.last) = (crate::tables::filled(paragraphs, 0), last);
    crate::tables::narrowed(document, &firsts);
    crate::series::renumbered(document);
}

/// The tags of a text, of which some are gone, twice there, or say something else.
pub fn broken(dice: &mut Dice, text: &str) -> String {
    let mut text = text.to_string();
    for _ in 0..1 + dice.roll(3) {
        // Whole tags, mostly: other things end the reading at once.
        let tags: Vec<(usize, usize)> = text.match_indices('<').filter_map(|(at, _)| text[at..].find('>').map(|end| (at, at + end + 1))).collect();
        if tags.is_empty() { break; }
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

/// A page as what its characters stand in: the tags of blocks, and each character with the looks it has.
pub fn flat(page: &str) -> Vec<String> {
    const INLINE: [&str; 7] = ["em", "strong", "code", "a", "del", "sup", "span"];
    let (mut out, mut open, mut at, mut pre) = (Vec::<String>::new(), Vec::<(String, String)>::new(), 0, 0);
    let mut space = false;
    while at < page.len() {
        let rest = &page[at..];
        if let Some(end) = rest.find('>').map(|end| end + 1).filter(|_| rest.starts_with('<')) {
            let tag = &rest[..end];
            let name: String = tag[1..].trim_start_matches('/').chars().take_while(|c| c.is_ascii_alphanumeric()).collect();
            at += end;
            if INLINE.contains(&name.as_str()) && !(name == "code" && pre > 0) {
                if tag.starts_with("</") { if let Some(nth) = open.iter().rposition(|(other, _)| *other == name) { open.remove(nth); } } else { open.push((name, tag.to_string())); }
                continue;
            }
            if name == "pre" { if tag.starts_with("</") { pre -= i32::from(pre > 0); } else { pre += 1; } }
            space = false;
            if name == "img" { let mut looks: Vec<String> = open.iter().map(|(_, tag)| tag.clone()).collect(); looks.sort(); looks.dedup(); out.push(format!("{tag} {looks:?}")); } else { while out.last().is_some_and(|last| last.starts_with(" ") && pre == 0) { out.pop(); } out.push(tag.to_string()); }
            continue;
        }
        let c = rest.chars().next().unwrap();
        at += c.len_utf8();
        let mut looks: Vec<String> = open.iter().map(|(_, tag)| tag.clone()).collect();
        looks.sort();
        looks.dedup();
        if c.is_ascii_whitespace() && pre == 0 { if !space && out.last().is_some_and(|last| !last.starts_with('<') || last.starts_with("<img")) { space = true; out.push(" ".into()); } continue; }
        space = false;
        out.push(format!("{c}{looks:?}"));
    }
    while out.last().is_some_and(|last| last.starts_with(' ')) { out.pop(); }
    out
}

/// The examples of the CommonMark specification: the number of each, its text and its page.
pub fn examples() -> Vec<(usize, String, String)> {
    let text = std::fs::read_to_string(std::env::var("MIND_COMMONMARK").expect("MIND_COMMONMARK names spec.json")).unwrap();
    // The file is a list of objects of plain members: taken apart by hand.
    let string = |from: &str| { let mut end = 0; let bytes = from.as_bytes(); while bytes[end] != b'"' { end += 1 + usize::from(bytes[end] == b'\\'); } unquoted(&from[..end]) };
    text.split("\"markdown\": \"").skip(1).map(|part| (part.split_once("\"example\": ").unwrap().1.split(',').next().unwrap().parse().unwrap(), string(part), string(part.split_once("\"html\": \"").unwrap().1))).collect()
}
fn unquoted(text: &str) -> String {
    let mut out = String::new();
    let mut chars = text.chars();
    let mut high = 0;
    while let Some(c) = chars.next() {
        if c != '\\' { out.push(c); continue; }
        match chars.next().unwrap() {
            'n' => out.push('\n'), 't' => out.push('\t'), 'r' => out.push('\r'), 'b' => out.push('\u{8}'), 'f' => out.push('\u{c}'),
            'u' => { let code = u32::from_str_radix(&chars.by_ref().take(4).collect::<String>(), 16).unwrap(); if (0xD800..0xDC00).contains(&code) { high = code; } else if (0xDC00..0xE000).contains(&code) { out.push(char::from_u32(0x10000 + ((high - 0xD800) << 10) + (code - 0xDC00)).unwrap()); } else { out.push(char::from_u32(code).unwrap()); } }
            c => out.push(c),
        }
    }
    out
}
