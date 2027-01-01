//! DOC files (Word 97 to 2003) for the tests of `read` (266-APP-0280), written after [MS-CFB], [MS-DOC] and [MS-ODRAW]: the
//! text is in short pieces of one byte or of two for a character, kept in another order than they are read in, and the
//! sectors of every stream go backwards. Used by tests/read_host.rs.
#![allow(dead_code)]

const SECTOR: usize = 512;
/// Where what the text's stream has besides the text begins.
const MORE: usize = 1024;
/// Characters of a piece.
const PIECE: usize = 37;

pub fn half(value: usize) -> [u8; 2] { (value as u16).to_le_bytes() }
pub fn word(value: usize) -> [u8; 4] { (value as u32).to_le_bytes() }
pub fn wide(text: &str) -> Vec<u8> { text.encode_utf16().flat_map(u16::to_le_bytes).collect() }
fn padded(mut bytes: Vec<u8>, to: usize) -> Vec<u8> { bytes.resize(bytes.len().next_multiple_of(to), 0); bytes }

/// A property and what it is set to.
pub fn set(name: u16, value: &[u8]) -> Vec<u8> { [&name.to_le_bytes()[..], value].concat() }
/// Places in the text and what is said of each: there is one place more.
pub fn plex(places: &[usize], items: &[Vec<u8>]) -> Vec<u8> { places.iter().flat_map(|&at| word(at)).chain(items.iter().flatten().copied()).collect() }
/// A record of a drawing.
pub fn record(of: usize, kind: usize, inner: &[u8]) -> Vec<u8> { [&half(of)[..], &half(kind), &word(inner.len()), inner].concat() }
/// The properties of a shape; a text among them comes after them all.
pub fn shaped(all: &[(u16, usize, &str)]) -> Vec<u8> {
    let texts: Vec<Vec<u8>> = all.iter().map(|one| if one.2.is_empty() { Vec::new() } else { wide(&format!("{}\0", one.2)) }).collect();
    let heads = all.iter().zip(&texts).flat_map(|(one, text)| if text.is_empty() { set(one.0, &word(one.1)) } else { set(one.0 | 0x8000, &word(text.len())) });
    record(all.len() << 4 | 3, 0xF00B, &heads.chain(texts.iter().flatten().copied()).collect::<Vec<u8>>())
}
/// A shape by its number.
pub fn shape(id: usize, says: &[u8]) -> Vec<u8> { record(15, 0xF004, &[&record(2, 0xF00A, &[word(id), word(0)].concat())[..], says].concat()) }
/// A picture's file as a drawing has it.
pub fn blip(bytes: &[u8]) -> Vec<u8> { record(0x6E00, 0xF01E, &[&[7u8; 17][..], bytes].concat()) }
/// An EMF or a WMF as Office keeps it: `packed` by zlib or not, and its size in parts of 1/914400 inch.
pub fn drawn(emf: bool, packed: &[u8], is: bool, [wide, high]: [usize; 2]) -> Vec<u8> {
    let head = [&word(0)[..], &[0; 16], &word(wide), &word(high), &word(packed.len()), &[if is { 0 } else { 0xFE }, 0xFE]].concat();
    record(if emf { 0x3D40 } else { 0x2170 }, if emf { 0xF01A } else { 0xF01B }, &[&[7u8; 32][if emf { 16 } else { 0 }..], &head, packed].concat())
}
/// A picture that stands in the text, as the stream of data has it.
pub fn inline(says: &[u8], file: &[u8]) -> Vec<u8> { within(says, if file.is_empty() { Vec::new() } else { blip(file) }) }
pub fn within(says: &[u8], blip: Vec<u8>) -> Vec<u8> {
    let inner = [shape(1, says), if blip.is_empty() { Vec::new() } else { record(2, 0xF007, &[&[0u8; 36][..], &blip].concat()) }].concat();
    [&word(68 + inner.len())[..], &half(68), &half(0x64), &[0; 60], &inner].concat()
}
/// What a field of a form is: its sort and what it is set to, and what may be chosen.
pub fn form(sort: u8, now: u8, usual: usize, choices: &[&str]) -> Vec<u8> {
    let string = |text: &str| [&half(text.encode_utf16().count())[..], &wide(text), &[0, 0]].concat();
    let mut out = [&[0xFF; 4][..], &[sort | now << 2, 0, 0, 0, 20, 0], &string("имя"), &half(usual)].concat();
    for text in ["", "помощь", "", "", ""] { out.extend(string(text)); }
    if sort == 2 { out.extend([half(0xFFFF), half(choices.len()), half(0)].concat()); for one in choices { out.extend(half(one.encode_utf16().count())); out.extend(wide(one)); } }
    [&word(68 + out.len())[..], &half(68), &[0; 62], &out].concat()
}

/// A style: its number among the built-in ones, 1 for one of paragraphs and 2 for one of characters, what it is based on, its
/// name, and what it says of paragraphs and of characters.
pub type Style = (usize, usize, usize, &'static str, Vec<u8>, Vec<u8>);
pub fn styles(all: &[Style]) -> Vec<u8> {
    let mut out = [&half(18)[..], &half(all.len()), &half(10), &[0; 14]].concat();
    for (at, (id, sort, base, name, set, says)) in all.iter().enumerate() {
        let part = |bytes: &[u8]| padded([&half(bytes.len()), bytes].concat(), 2);
        let mut one = [&half(*id)[..], &half(sort | base << 4), &half(3 - sort), &half(0), &half(0), &half(name.encode_utf16().count()), &wide(name), &[0, 0]].concat();
        if *sort == 1 { one.extend(part(&[&half(at), &set[..]].concat())); }
        one.extend(part(says));
        out.extend(half(one.len()));
        out.extend(one);
    }
    out
}
pub fn fonts(names: &[&str]) -> Vec<u8> { [half(names.len()), half(0)].concat().into_iter().chain(names.iter().flat_map(|name| { let name = wide(&format!("{name}\0")); [&[39 + name.len() as u8][..], &[0; 39], &name].concat() })).collect() }
/// Strings of characters of two bytes, one after another.
pub fn strings(all: &[&str]) -> Vec<u8> { [half(0xFFFF), half(all.len()), half(0)].concat().into_iter().chain(all.iter().flat_map(|one| [&half(one.encode_utf16().count())[..], &wide(one)].concat())).collect() }

/// A level of a list: where it starts, the number of its form, its flags, and its text, with the numbers of levels in it.
pub fn level(start: usize, form: u8, flags: u8, text: &str) -> Vec<u8> {
    let places: Vec<u8> = text.chars().enumerate().filter(|(_, ch)| (*ch as u32) < 9).map(|(at, _)| at as u8 + 1).chain([0; 9]).take(9).collect();
    [&word(start)[..], &[form, flags], &places, &[0; 9], &[3, 0, 0, 0], &[0x35, 8, 1], &half(text.encode_utf16().count()), &wide(text)].concat()
}
/// Lists by their numbers, each of nine levels or of one, as `level` writes them.
pub fn lists(all: &[(usize, Vec<Vec<u8>>)]) -> Vec<u8> {
    let head = |(id, levels): &(usize, Vec<Vec<u8>>)| [&word(*id)[..], &[0; 22], &[(levels.len() == 1) as u8, 0]].concat();
    half(all.len()).into_iter().chain(all.iter().flat_map(head)).chain(all.iter().flat_map(|one| one.1.concat())).collect()
}
/// What the paragraphs name: the number of a list, and what is written instead of its levels.
pub fn listed(all: &[(usize, Vec<Vec<u8>>)]) -> Vec<u8> {
    let head = |(id, own): &(usize, Vec<Vec<u8>>)| [&word(*id)[..], &[0; 8], &[own.len() as u8, 0, 0, 0]].concat();
    word(all.len()).into_iter().chain(all.iter().flat_map(head)).chain(all.iter().flat_map(|one| [vec![0xFF; 4], one.1.concat()].concat())).collect()
}

/// What a document says of itself, in Windows-1251.
pub fn about(title: &str, author: &str) -> Vec<u8> {
    let text = |text: &str| padded([&word(30)[..], &word(text.chars().count() + 1), &text.chars().map(|ch| match ch { 'А'..='я' => (ch as u32 - 0x410 + 0xC0) as u8, ch => ch as u8 }).chain([0]).collect::<Vec<u8>>()].concat(), 4);
    let values = [[word(2), word(1251)].concat(), text(title), text(author)];
    let mut at = 8 + 8 * 3;
    let heads: Vec<u8> = [1usize, 2, 4].into_iter().zip(&values).flat_map(|(name, value)| { let from = at; at += value.len(); [word(name), word(from)].concat() }).collect();
    [&half(0xFFFE)[..], &[0; 22], &word(1), &[0; 16], &word(48), &word(at), &word(3), &heads, &values.concat()].concat()
}

/// A document as it is put together.
#[derive(Clone, Default)]
pub struct Doc {
    text: Vec<u16>,
    /// Up to where characters and paragraphs are, and what is said of them; of a paragraph its style first.
    runs: Vec<(usize, Vec<u8>)>, paragraphs: Vec<(usize, Vec<u8>)>,
    ends: Vec<usize>,
    /// Parts of the table's stream by their numbers in the first block.
    parts: Vec<(usize, Vec<u8>)>,
    data: Vec<u8>, more: Vec<u8>,
    /// What is said of pieces: from where to where, and the two bytes of it; the longer ones by their numbers.
    pub says: Vec<(usize, usize, usize)>, pub longer: Vec<Vec<u8>>,
    /// What else the file has, as `compound` takes it.
    pub files: Vec<(&'static str, usize, Option<Vec<u8>>)>,
}

impl Doc {
    pub fn at(&self) -> usize { self.text.len() }
    pub fn run(&mut self, text: &str, says: &[Vec<u8>]) -> &mut Self { self.text.extend(text.encode_utf16()); self.runs.push((self.text.len(), says.concat())); self }
    /// The end of a paragraph: 13, or 7 of a cell and of a row, or 12 of a page.
    pub fn ended(&mut self, by: u16, style: usize, says: &[Vec<u8>], own: &[Vec<u8>]) -> &mut Self {
        self.text.push(by);
        self.runs.push((self.text.len(), own.concat()));
        self.paragraphs.push((self.text.len(), [&half(style)[..], &says.concat()].concat()));
        self
    }
    pub fn end(&mut self, style: usize, says: &[Vec<u8>]) -> &mut Self { self.ended(13, style, says, &[]) }
    pub fn para(&mut self, style: usize, text: &str) -> &mut Self { self.run(text, &[]).end(style, &[]) }
    /// The texts up to this one, of the seven that there are, end here.
    pub fn close(&mut self, which: usize) -> &mut Self { self.ends.resize(which + 1, self.text.len()); self }
    pub fn part(&mut self, at: usize, bytes: Vec<u8>) -> &mut Self { self.parts.push((at, bytes)); self }
    /// What is put in the stream of data, and beside the text; where it is there.
    pub fn data(&mut self, bytes: &[u8]) -> usize { let at = self.data.len(); self.data.extend_from_slice(bytes); at }
    pub fn beside(&mut self, bytes: &[u8]) -> usize { let at = MORE + self.more.len(); self.more.extend_from_slice(bytes); at }

    pub fn bytes(&self) -> Vec<u8> {
        let mut main = [&vec![0; MORE][..], &self.more].concat();
        // The pieces, from the last to the first.
        let mut cuts: Vec<usize> = (0..=self.text.len()).step_by(PIECE).chain([self.text.len()]).chain(self.says.iter().flat_map(|one| [one.0, one.1])).collect();
        cuts.sort_unstable();
        cuts.dedup();
        let mut pieces: Vec<(usize, usize, usize, bool)> = Vec::new();
        for (nth, cut) in cuts.windows(2).enumerate().rev() {
            let text = &self.text[cut[0]..cut[1]];
            let double = nth % 2 == 1 || text.iter().any(|unit| !matches!(unit, 0..=0x7F | 0xA0..=0xFF));
            pieces.push((cut[0], cut[1], main.len(), double));
            for unit in text { if double { main.extend(unit.to_le_bytes()); } else { main.push(*unit as u8); } }
        }
        let place = |piece: &(usize, usize, usize, bool), at: usize| piece.2 + (at - piece.0) * (1 + piece.3 as usize);
        let said = |all: &[(usize, Vec<u8>)]| {
            let mut out: Vec<(usize, usize, Vec<u8>)> = Vec::new();
            for piece in &pieces {
                let mut from = 0;
                for (to, says) in all { let (begin, end) = (from.max(piece.0), (*to).min(piece.1)); if begin < end { out.push((place(piece, begin), place(piece, end), says.clone())); } from = *to; }
            }
            out
        };
        let first = main.len().next_multiple_of(SECTOR) / SECTOR;
        let runs = pages(&said(&self.runs), 1, first, |says| if says.is_empty() { Vec::new() } else { [&[says.len() as u8], says].concat() });
        let paragraphs = pages(&said(&self.paragraphs), 13, first + runs.1.len() / SECTOR, |says| if says.len() % 2 == 1 { [&[says.len().div_ceil(2) as u8], says].concat() } else { [&[0, says.len() as u8 / 2], says].concat() });
        main = [padded(main, SECTOR), runs.1, paragraphs.1].concat();

        pieces.reverse();
        let texts: Vec<Vec<u8>> = pieces.iter().map(|piece| [&[0; 2][..], &word(if piece.3 { piece.2 } else { piece.2 * 2 | 1 << 30 }), &half(self.says.iter().find(|one| one.0 <= piece.0 && piece.1 <= one.1).map_or(0, |one| one.2))].concat()).collect();
        let texts = plex(&cuts, &texts);
        let clx = [self.longer.iter().flat_map(|one| [&[1][..], &half(one.len()), one].concat()).collect(), vec![2], word(texts.len()).to_vec(), texts].concat();

        let mut table = vec![0; 3];
        let block = &mut main[..MORE];
        for (at, value) in [(0, 0xA5EC), (2, 0xC1), (10, 0x1200), (0x20, 14), (0x3E, 22), (0x98, 93)] { block[at..at + 2].copy_from_slice(&half(value)); }
        for (at, bytes) in self.parts.iter().chain(&[(12, runs.0), (13, paragraphs.0), (33, clx)]) {
            block[0x9A + at * 8..0xA2 + at * 8].copy_from_slice(&[word(table.len()), word(bytes.len())].concat());
            table.extend_from_slice(bytes);
            // The levels of the lists come right after them, and are not counted among them.
            if *at == 73 { block[0x9E + 73 * 8..0xA2 + 73 * 8].copy_from_slice(&word(2 + u16::from_le_bytes([bytes[0], bytes[1]]) as usize * 28)); }
        }
        let mut before = 0;
        for (at, &end) in [0x4C, 0x50, 0x54, 0x58, 0x5C, 0x60, 0x64].into_iter().zip(if self.ends.is_empty() { &[usize::MAX][..] } else { &self.ends }) { let end = end.min(self.text.len()); block[at..at + 4].copy_from_slice(&word(end - before)); before = end; }
        compound(&[&[("WordDocument", 0, Some(main)), ("1Table", 0, Some(table)), ("Data", 0, Some(self.data.clone()))][..], &self.files].concat())
    }
}

// Pages that say how the text is shown (FKP), and the part that finds them: what is said of each run, packed, from the end of
// its page.
fn pages(runs: &[(usize, usize, Vec<u8>)], each: usize, first: usize, pack: impl Fn(&[u8]) -> Vec<u8>) -> (Vec<u8>, Vec<u8>) {
    let (mut places, mut numbers, mut out, mut at) = (Vec::new(), Vec::new(), Vec::new(), 0);
    while at < runs.len() {
        let (mut page, mut end, mut heads, from) = ([0u8; SECTOR], SECTOR - 1, Vec::new(), at);
        while let Some(run) = runs.get(at) {
            let says = pack(&run.2);
            let to = (end - says.len()) & !1;
            if (heads.len() + 2) * 4 + (heads.len() + 1) * each > to { break; }
            if !says.is_empty() { end = to; page[end..end + says.len()].copy_from_slice(&says); }
            heads.push(if says.is_empty() { 0 } else { end / 2 });
            at += 1;
        }
        assert!(at > from, "too much is said of a run");
        for (nth, run) in runs[from..at].iter().enumerate() { page[nth * 4..nth * 4 + 4].copy_from_slice(&word(run.0)); page[(heads.len() + 1) * 4 + nth * each] = heads[nth] as u8; }
        page[heads.len() * 4..heads.len() * 4 + 4].copy_from_slice(&word(runs[at - 1].1));
        page[SECTOR - 1] = heads.len() as u8;
        places.push(runs[from].0);
        numbers.push(word(first + out.len() / SECTOR).to_vec());
        out.extend(page);
    }
    places.push(runs.last().map_or(0, |run| run.1));
    (plex(&places, &numbers), out)
}

/// A compound file of streams and storages: the name of each, which it is in (0 for the file itself, or from 1), and what a
/// stream has.
pub fn compound(files: &[(&str, usize, Option<Vec<u8>>)]) -> Vec<u8> {
    const NONE: usize = 0xFFFF_FFFF;
    const END: usize = 0xFFFF_FFFE;
    let (mut sectors, mut next, mut small, mut few) = (Vec::new(), Vec::new(), Vec::new(), Vec::new());
    // From the last sector to the first.
    let mut put = |bytes: &[u8]| {
        if bytes.is_empty() { return END; }
        let from = next.len();
        for (nth, part) in bytes.chunks(SECTOR).enumerate().collect::<Vec<_>>().into_iter().rev() { sectors.extend(padded(part.to_vec(), SECTOR)); next.push(if nth * SECTOR + part.len() == bytes.len() { END } else { next.len() - 1 }); }
        assert!(next[from] == END);
        next.len() - 1
    };
    let entry = |name: &str, kind: u8, links: [usize; 3], start: usize, size: usize| -> Vec<u8> {
        let mut out = wide(name);
        let length = out.len() + 2;
        out.resize(64, 0);
        [&out[..], &half(length), &[kind, 1], &links.map(word).concat(), &[0; 36], &word(start), &word(size), &[0; 4]].concat()
    };
    // The entries of a storage are one after another to the right.
    let child = |storage: usize| files.iter().position(|one| one.1 == storage).map_or(NONE, |at| at + 1);
    let mut entries = Vec::new();
    for (at, (name, storage, bytes)) in files.iter().enumerate() {
        let right = files.iter().skip(at + 1).position(|one| one.1 == *storage).map_or(NONE, |more| at + more + 2);
        let (start, size) = match bytes {
            None => (0, 0),
            Some(bytes) if bytes.len() >= 4096 => (put(bytes), bytes.len()),
            Some(bytes) => {
                let from = small.len() / 64;
                for (nth, part) in bytes.chunks(64).enumerate() { small.extend(padded(part.to_vec(), 64)); few.extend(word(if nth * 64 + part.len() == bytes.len() { END } else { from + nth + 1 })); }
                (if bytes.is_empty() { END } else { from }, bytes.len())
            }
        };
        entries.extend(entry(name, if bytes.is_some() { 2 } else { 1 }, [NONE, right, child(at + 1)], start, size));
    }
    few.resize(few.len().next_multiple_of(SECTOR), 0xFF);
    let (inner, few_from, few_count) = (put(&small), put(&few), few.len() / SECTOR);
    entries = [entry("Root Entry", 5, [NONE, NONE, child(0)], inner, small.len()), entries].concat();
    let directory = put(&padded(entries, SECTOR));
    // The sectors of the table are in the header, and those that have no room there are in sectors of their own.
    let (mut tables, mut lists) = (1, 0);
    while (next.len() + tables + lists) * 4 > tables * SECTOR { tables += 1; lists = tables.saturating_sub(109).div_ceil(127); }
    let first = next.len();
    next.extend((0..tables).map(|_| 0xFFFF_FFFD).chain((0..lists).map(|_| 0xFFFF_FFFC)));
    next.resize(tables * SECTOR / 4, NONE);
    let table = |at: usize| word(if at < tables { first + at } else { NONE });
    let more = (0..lists).flat_map(|list| (0..127).flat_map(|at| table(109 + list * 127 + at)).chain(word(if list + 1 < lists { first + tables + list + 1 } else { END })).collect::<Vec<u8>>());
    let head = [&b"\xD0\xCF\x11\xE0\xA1\xB1\x1A\xE1"[..], &[0; 16], &half(0x3E), &half(3), &half(0xFFFE), &half(9), &half(6), &[0; 10], &word(tables), &word(directory), &word(0), &word(4096), &word(few_from), &word(few_count), &word(if lists > 0 { first + tables } else { END }), &word(lists)].concat();
    [&head[..], &(0..109).flat_map(table).collect::<Vec<u8>>(), &sectors, &next.into_iter().flat_map(word).collect::<Vec<u8>>(), &more.collect::<Vec<u8>>()].concat()
}
