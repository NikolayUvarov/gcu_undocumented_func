//! A document as bytes with all it has here (258-APP-0340): numbers of containers and things, and where each paragraph was read,
//! so that what was not saved comes back as it was. No system calls: tested on the host by tests/write_host.rs.
use crate::boxes::Boxed;
use crate::doc::*;
use crate::editing::Place;
use crate::ends::End;
use crate::figure::{self, Figure, Inner, Inside, Part, Step, Tint, Words, DASHES, FAR};
use crate::headings::{Rule, Short, FIGURES, GAPS};
use crate::paper::Paper;
use crate::pose::Pose;
use crate::signs::Signs;
use crate::site::{Across, Down, Site, WRAPS};
use crate::stops::{self, Stop, Stops, LEADS, SIDES};
use crate::styles::{Font, Line, Says, Styles, APART, FONTS, SIZES, SORTS};
use crate::walls::{self, Drawn, Ground, High, Stand, Stroke, Walls};
use alloc::collections::BTreeMap;
use alloc::rc::Rc;
use alloc::string::String;
use alloc::vec::Vec;

/// The edition of this form; a record of another one is not read.
pub const FORM: u32 = 33;
/// So deep words may stand in figures of words in figures.
pub const DEEP: usize = 4;

pub(crate) fn number(out: &mut Vec<u8>, mut n: u64) { while n > 127 { out.push(n as u8 | 128); n >>= 7; } out.push(n as u8); }
pub(crate) fn text(out: &mut Vec<u8>, text: &str) { number(out, text.len() as u64); out.extend_from_slice(text.as_bytes()); }

/// How far letters are apart: 0 if nothing is said of it, and 1 for the least there is.
pub(crate) fn apart(apart: Option<i16>) -> u64 { apart.map_or(0, |apart| (i32::from(apart) - i32::from(*APART.start()) + 1).max(1) as u64) }

fn align(align: Align) -> u8 { match align { Align::Own => 0, Align::Left => 1, Align::Centre => 2, Align::Right => 3, Align::Both => 4 } }
fn aligned(n: u8) -> Option<Align> { [Align::Own, Align::Left, Align::Centre, Align::Right, Align::Both].get(usize::from(n)).copied() }

pub(crate) fn papered(out: &mut Vec<u8>, paper: &Paper) { for n in [paper.wide, paper.high].into_iter().chain(paper.margins).chain(paper.ends) { number(out, u64::from(n)); } }
/// What each kind says: the fields there are, and then what they say.
pub(crate) fn styled(out: &mut Vec<u8>, styles: &Styles) {
    for says in &styles.all { spoken(out, says); }
    for rule in &styles.numbers {
        let Some(rule) = rule else { out.push(0); continue };
        out.extend([1 + rule.gap as u8 + if rule.through { 3 } else { 0 }, FIGURES.iter().position(|(form, ..)| *form == rule.form).unwrap_or(0) as u8]);
        number(out, rule.start.into());
        text(out, rule.text.text());
    }
    number(out, styles.step.into());
}
fn spoken(out: &mut Vec<u8>, says: &Says) {
    let signed = |n: i16| (i32::from(n) + 32_768) as u32;
    let line = says.line.map(|line| match line { Line::Part(n) => u32::from(n) * 3, Line::Least(n) => u32::from(n) * 3 + 1, Line::Exact(n) => u32::from(n) * 3 + 2 });
    let all: [Option<u32>; 19] = [says.font.map(|font| font as u32), says.size.map(u32::from), says.bold.map(u32::from), says.italic.map(u32::from), says.colour.map(|[r, g, b]| u32::from_be_bytes([0, r, g, b])), says.align.map(|one| u32::from(align(one))), says.above.map(u32::from), says.below.map(u32::from), line, says.left.map(signed), says.right.map(signed), says.first.map(signed), says.page.map(u32::from), says.number.map(u32::from), says.close.map(u32::from), says.underlined.map(u32::from), says.capitals.map(u32::from), says.small.map(u32::from), says.apart.map(signed)];
    number(out, all.iter().enumerate().fold(0, |there, (nth, one)| there | u64::from(one.is_some()) << nth));
    for one in all.into_iter().flatten() { number(out, u64::from(one)); }
}

// Where a picture stands: how, and the lengths of that.
fn sited(out: &mut Vec<u8>, site: Option<&Site>) {
    let Some(site) = site else { out.push(0); return };
    let signed = |n: i16| (i64::from(n) + 32_768) as u64;
    let (across, far) = match site.across { Across::Left => (0, None), Across::Middle => (1, None), Across::Right => (2, None), Across::At(n) => (3, Some(n)) };
    let (down, low) = match site.down { Down::Lower(n) => (0, n), Down::Sheet(n) => (1, n) };
    out.push(1 + across + 4 * down + 8 * site.wrap as u8);
    for n in far.into_iter().chain([low]) { number(out, signed(n)); }
}

// How a picture is shown: 0 as its file has it.
fn posed(out: &mut Vec<u8>, pose: &Pose) {
    out.push(u8::from(*pose != Pose::default()) + u8::from(pose.mirrored));
    if *pose == Pose::default() { return; }
    for side in pose.cut { number(out, (i64::from(side) + 32_768) as u64); }
    for n in [pose.high, pose.turn] { number(out, n.into()); }
}

// What is drawn of something kept, 0: nothing.
// The documents that words in figures are of, each once.
fn within(document: &Document) -> Vec<&Rc<Document>> {
    let mut all: Vec<&Rc<Document>> = Vec::new();
    for figure in document.things.iter().filter_map(|thing| if let Thing::Kept(kept) = thing { kept.drawn.as_ref() } else { None }) {
        for one in figure.documents() { if !all.iter().any(|other| Rc::ptr_eq(other, one)) { all.push(one); } }
    }
    all
}
fn figured(out: &mut Vec<u8>, figure: Option<&Figure>, within: &[&Rc<Document>]) {
    let Some(figure) = figure else { out.push(0); return };
    out.push(1 + u8::from(figure.whole));
    let signed = |out: &mut Vec<u8>, n: i32| number(out, ((n << 1) ^ (n >> 31)) as u32 as u64);
    let tinted = |out: &mut Vec<u8>, tint: &Tint| { out.extend(tint.ink); out.push(tint.there); };
    for n in [figure.wide, figure.high, figure.lower] { signed(out, n); }
    sited(out, figure.site.as_ref());
    number(out, figure.parts.len() as u64);
    for part in &figure.parts {
        out.push(u8::from(part.ground.is_some()) + 2 * u8::from(part.line.is_some()));
        if let Some(ground) = &part.ground { tinted(out, ground); }
        if let Some(line) = &part.line { tinted(out, &line.tint); signed(out, line.thick); out.push(4 * line.dash + 2 * u8::from(line.round) + u8::from(line.sharp)); }
        number(out, part.steps.len() as u64);
        // Each point is told from the one before it.
        let mut at = [0; 2];
        let mut points = |out: &mut Vec<u8>, sign: u8, all: &[i32]| { out.push(sign); for two in all.chunks_exact(2) { for side in 0..2 { signed(out, two[side].wrapping_sub(at[side])); at[side] = two[side]; } } };
        for step in &part.steps { match step { Step::Move(p) => points(out, 0, p), Step::Line(p) => points(out, 1, p), Step::Curve(p) => points(out, 2, p), Step::Close => out.push(3) } }
    }
    number(out, figure.inner.len() as u64);
    for one in &figure.inner {
        number(out, one.after as u64);
        match &one.what {
            Inside::Words(words) => {
                out.push(u8::from(words.long) + 2 * u8::from(words.ground.is_some()));
                for n in [within.iter().position(|other| Rc::ptr_eq(other, &words.of)).unwrap_or(0) as u64, words.id.into(), words.turn.into()] { number(out, n); }
                for n in words.place { signed(out, n); }
                out.extend(words.ground.into_iter().flatten());
            }
            Inside::Picture { from, place, pose } => { out.push(4); text(out, from); for n in place { signed(out, *n); } posed(out, pose); }
        }
    }
}

fn walled(out: &mut Vec<u8>, walls: &Walls) {
    for line in walls.lines { out.extend([line.thick, line.drawn as u8]); out.extend(line.ink); }
    match walls.ground { Ground::Own => out.push(0), Ground::Bare => out.push(1), Ground::Ink(ink) => { out.push(2); out.extend(ink); } }
    out.push(walls.stand as u8);
    let (sort, high) = match walls.high { High::Own => (0, 0), High::Least(high) => (1, high), High::Exact(high) => (2, high) };
    out.push(sort);
    for n in [high].into_iter().chain(walls.room) { number(out, u64::from(n)); }
}

/// The document and where the cursor is.
pub fn pack(document: &Document, cursor: Place) -> Vec<u8> {
    let mut out = Vec::with_capacity(document.paragraphs.iter().map(|p| p.rich.text.len() + 24).sum());
    out.push(u8::from(document.own) | u8::from(document.recording) << 1);
    papered(&mut out, &document.paper);
    styled(&mut out, &document.styles);
    for n in [document.last as usize, cursor.paragraph, cursor.at, document.things.len()] { number(&mut out, n as u64); }
    let within = within(document);
    number(&mut out, within.len() as u64);
    for one in &within { let bytes = pack(one, Place::default()); number(&mut out, bytes.len() as u64); out.extend(bytes); }
    for thing in &document.things {
        match thing {
            Thing::Link { to, title } => { out.push(0); text(&mut out, to); text(&mut out, title); }
            // One that went into the file is known by its name there.
            Thing::Image { from, words, title, width, site, pose } => { out.extend([1, *width]); sited(&mut out, site.as_ref()); posed(&mut out, pose); let from = document.source.album.get(from).map(|taken| &taken.name).filter(|name| !name.is_empty()).unwrap_or(from); for one in [from, words, title] { text(&mut out, one); } }
            Thing::Note(name) => { out.push(2); text(&mut out, name); }
            Thing::Box(one) => { out.push(17); text(&mut out, &one.name); sited(&mut out, Some(&one.site)); number(&mut out, u64::from(one.wide)); walled(&mut out, &one.walls); }
            Thing::Tag(tag) => { out.push(3); text(&mut out, tag); }
            Thing::Style(names) => { out.push(4); text(&mut out, names); }
            Thing::Said(said) => { out.push(9); number(&mut out, said.len() as u64); for id in said { number(&mut out, u64::from(*id)); } }
            Thing::Spot(id) => { out.push(10); number(&mut out, u64::from(*id)); }
            Thing::Change(change) => { out.push(11); for hand in [&change.came, &change.gone] { match hand { Some(hand) => { out.push(1 + u8::from(hand.moved)); text(&mut out, &hand.who); text(&mut out, &hand.when); } None => out.push(0) } } }
            Thing::Spread(spread) => { out.extend([12, align(spread.align) | u8::from(spread.part) << 3]); number(&mut out, (i64::from(spread.indent) + 32_768) as u64); number(&mut out, spread.columns.len() as u64); for wide in &spread.columns { number(&mut out, u64::from(*wide)); } }
            Thing::Walls(walls) => { out.push(16); walled(&mut out, walls); }
            Thing::Signs(signs) => { out.extend([18, FIGURES.iter().position(|(form, ..)| *form == signs.form).unwrap_or(0) as u8]); text(&mut out, signs.text.text()); }
            Thing::Count(count) => out.extend([13, *count as u8]),
            Thing::Nth { of, is } => { out.push(14); text(&mut out, of); number(&mut out, u64::from(*is)); }
            Thing::Refer { to, by, is } => { out.extend([15, *by as u8]); text(&mut out, to); text(&mut out, is); }
            Thing::Kept(kept) => { out.push(5 + kept.stands as u8); for one in [&kept.what, &kept.words, &kept.file] { text(&mut out, one); } figured(&mut out, kept.drawn.as_deref(), &within); }
        }
    }
    for map in [&document.containers, &document.originals] {
        number(&mut out, map.len() as u64);
        for (id, said) in map { number(&mut out, u64::from(*id)); text(&mut out, said); }
    }
    number(&mut out, document.comments.len() as u64);
    for (id, comment) in &document.comments {
        number(&mut out, u64::from(*id));
        out.push(u8::from(comment.done));
        number(&mut out, comment.said.len() as u64);
        for one in &comment.said { for said in [&one.who, &one.when, &one.words, &one.name, &one.file] { text(&mut out, said); } }
    }
    number(&mut out, document.paragraphs.len() as u64);
    for p in &document.paragraphs {
        let own = p.own != Says::default();
        out.push(u8::from(own) << 4 | u8::from(p.stops.is_some()) << 5 | u8::from(!p.name.is_empty()) << 7 | match p.kind { Kind::Body => 0, Kind::Title => 1, Kind::Code => 2, Kind::Rule => 3, Kind::Html => 4, Kind::Matter => 5, Kind::Kept => 6, Kind::Caption => 7, Kind::Heading(level) => 8 | level, Kind::Contents(levels) => 64 | levels });
        out.push(align(p.align) | u8::from(p.page.on()) << 3 | u8::from(!p.info.is_empty()) << 4 | u8::from(p.origin.is_some()) << 5 | u8::from(p.face != 0) << 6 | u8::from(p.end != 0) << 7);
        if p.page.on() { out.push(u8::from(p.page.sheet().is_some())); if let Some(paper) = p.page.sheet() { papered(&mut out, paper); } }
        if !p.name.is_empty() { text(&mut out, &p.name); }
        if !p.info.is_empty() { text(&mut out, &p.info); }
        if let Some(origin) = p.origin { number(&mut out, origin.block() as u64); number(&mut out, origin.nth() as u64); }
        for id in [p.face, p.end] { if id != 0 { number(&mut out, u64::from(id)); } }
        if own { spoken(&mut out, &p.own); }
        if let Some(stops) = &p.stops { number(&mut out, stops.len() as u64); for stop in stops.iter() { number(&mut out, stop.at as u64); out.push(stop.side as u8 | (stop.lead as u8) << 2); } }
        number(&mut out, u64::from(p.walls));
        number(&mut out, p.within.len() as u64);
        for frame in &p.within {
            match frame {
                Frame::Quote(id) => { out.push(0); number(&mut out, u64::from(*id)); }
                Frame::Note(id) => { out.push(1); number(&mut out, u64::from(*id)); }
                Frame::Box(id) => { out.push(5); number(&mut out, u64::from(*id)); }
                Frame::End(end) => { out.push(4); number(&mut out, end.nth() as u64); }
                Frame::Item(item) => {
                    out.extend([2, u8::from(item.from.is_some()) | u8::from(item.loose) << 1 | match item.ticked { None => 0, Some(false) => 4, Some(true) => 8 }]);
                    for n in [item.list, item.item, item.signs].into_iter().chain(item.from) { number(&mut out, u64::from(n)); }
                }
                Frame::Cell(cell) => {
                    out.extend([3, align(cell.align) | u8::from(cell.head) << 3]);
                    for n in [cell.table, cell.row, u32::from(cell.column), u32::from(cell.down), u32::from(cell.across), cell.face, cell.spread, cell.walls] { number(&mut out, u64::from(n)); }
                }
            }
        }
        text(&mut out, &p.rich.text);
        number(&mut out, p.rich.runs.len() as u64);
        for Run { len, look } in &p.rich.runs {
            number(&mut out, *len as u64);
            // What few words have is said by one bit more.
            let more = look.font.is_some() || look.size.is_some() || look.apart.is_some();
            out.extend(look.marks.to_le_bytes());
            out.extend([u8::from(more) << 7 | u8::from(look.colour.is_some()) | u8::from(look.behind.is_some()) << 1 | u8::from(look.link != 0) << 2 | u8::from(look.object != 0) << 3 | u8::from(look.face != 0) << 4 | u8::from(look.said != 0) << 5 | u8::from(look.change != 0) << 6]);
            for colour in [look.colour, look.behind].into_iter().flatten() { out.extend(colour); }
            if more { out.push(look.font.map_or(0, |font| font as u8 + 1)); number(&mut out, look.size.unwrap_or(0).into()); number(&mut out, apart(look.apart)); }
            for id in [look.link, look.object, look.face, look.said, look.change] { if id != 0 { number(&mut out, u64::from(id)); } }
        }
    }
    out
}

pub(crate) struct Reader<'a> { pub bytes: &'a [u8] }

impl<'a> Reader<'a> {
    pub fn byte(&mut self) -> Option<u8> { let (&first, rest) = self.bytes.split_first()?; self.bytes = rest; Some(first) }
    pub fn number(&mut self) -> Option<u64> {
        let mut n = 0;
        for shift in (0..64).step_by(7) { let byte = self.byte()?; n |= u64::from(byte & 127) << shift; if byte < 128 { return Some(n); } }
        None
    }
    pub fn small<T: TryFrom<u64>>(&mut self) -> Option<T> { T::try_from(self.number()?).ok() }
    pub fn apart(&mut self) -> Option<Option<i16>> { Some(match self.small::<u16>()? { 0 => None, n => Some(i16::try_from(i32::from(n) - 1 + i32::from(*APART.start())).ok().filter(|apart| APART.contains(apart))?) }) }
    // How many of something there are, of which each takes so many bytes at least.
    pub fn count(&mut self, bytes: usize) -> Option<usize> { self.small().filter(|count| *count <= self.bytes.len() / bytes) }
    pub fn paper(&mut self) -> Option<Paper> { Paper { wide: self.small()?, high: self.small()?, margins: [self.small()?, self.small()?, self.small()?, self.small()?], ends: [self.small()?, self.small()?] }.sound() }
    pub fn styles(&mut self) -> Option<Styles> {
        let mut styles = Styles::default();
        for says in styles.all.iter_mut().take(SORTS.len()) { *says = self.says()?; }
        for rule in &mut styles.numbers {
            let Some(flags) = self.byte().filter(|flags| *flags < 7)?.checked_sub(1) else { continue };
            *rule = Some(Rule { gap: GAPS[usize::from(flags % 3)].0, through: flags >= 3, form: FIGURES.get(usize::from(self.byte()?))?.0, start: self.small()?, text: Short::of(&self.text()?)? });
        }
        styles.step = self.small()?;
        styles.sound()
    }
    // In their one form: from left to right.
    fn stops(&mut self) -> Stops {
        let count = self.count(2)?;
        let all = (0..count).map(|_| { let (at, flags) = (self.small()?, self.byte()?); Some(Stop { at, side: *SIDES.get(usize::from(flags & 3))?, lead: *LEADS.get(usize::from(flags >> 2))? }) }).collect::<Option<Vec<Stop>>>()?;
        stops::sound(all.clone()).filter(|sound| **sound == all)
    }
    fn says(&mut self) -> Option<Says> {
        let there = self.number().filter(|there| there >> 19 == 0)?;
        let mut all = [None; 19];
        for (nth, one) in all.iter_mut().enumerate() { if there >> nth & 1 > 0 { *one = Some(self.small::<u32>()?); } }
        fn put<T>(one: Option<u32>, made: impl Fn(u32) -> Option<T>) -> Option<Option<T>> { Some(match one { Some(n) => Some(made(n)?), None => None }) }
        let (yes, short) = (|n: u32| (n < 2).then_some(n == 1), |n: u32| u16::try_from(n).ok());
        let signed = |n: u32| i16::try_from(i64::from(n) - 32_768).ok();
        let line = |n: u32| { let high = short(n / 3)?; Some([Line::Part(high), Line::Least(high), Line::Exact(high)][n as usize % 3]) };
        let [font, size, bold, italic, colour, align, above, below, high, left, right, first, page, numbered, close, underlined, capitals, small, apart] = all;
        Some(Says { font: put(font, |n| FONTS.get(n as usize).map(|(font, ..)| *font as Font))?, size: put(size, short)?, apart: put(apart, signed)?, bold: put(bold, yes)?, italic: put(italic, yes)?, underlined: put(underlined, yes)?, capitals: put(capitals, yes)?, small: put(small, yes)?, colour: put(colour, |n| match n.to_be_bytes() { [0, r, g, b] => Some([r, g, b]), _ => None })?, align: put(align, |n| aligned(u8::try_from(n).ok()?))?, above: put(above, short)?, below: put(below, short)?, line: put(high, line)?, left: put(left, signed)?, right: put(right, signed)?, first: put(first, signed)?, close: put(close, yes)?, page: put(page, yes)?, number: put(numbered, yes)? })
    }
    fn walls(&mut self) -> Option<Walls> {
        let ink = |from: &mut Self| Some([from.byte()?, from.byte()?, from.byte()?]);
        let mut lines = [walls::USUAL; 4];
        for line in &mut lines { *line = Stroke { thick: self.byte()?, drawn: *[Drawn::Solid, Drawn::Dotted, Drawn::Dashed, Drawn::Double].get(usize::from(self.byte()?))?, ink: ink(self)? }; }
        let ground = match self.byte()? { 0 => Ground::Own, 1 => Ground::Bare, 2 => Ground::Ink(ink(self)?), _ => return None };
        let stand = *[Stand::Top, Stand::Middle, Stand::Bottom].get(usize::from(self.byte()?))?;
        let (sort, high) = (self.byte()?, self.small()?);
        let high = match sort { 0 => High::Own, 1 => High::Least(high), 2 => High::Exact(high), _ => return None };
        let walls = Walls { lines, ground, stand, high, room: [self.small()?, self.small()?, self.small()?, self.small()?] };
        Some(walls).filter(|walls| walls.sound() == *walls)
    }
    // In its one form.
    fn figure(&mut self, within: &[Rc<Document>]) -> Option<Option<Figure>> {
        let whole = match self.byte()? { 0 => return Some(None), 1 => false, 2 => true, _ => return None };
        let signed = |from: &mut Self| { let n = from.small::<u32>()?; Some((n >> 1) as i32 ^ -((n & 1) as i32)) };
        let length = |from: &mut Self| signed(from).filter(|n| (0..=FAR).contains(n));
        let tint = |from: &mut Self| Some(Tint { ink: [from.byte()?, from.byte()?, from.byte()?], there: from.byte()? });
        let (wide, high) = (length(self)?, length(self)?);
        let (lower, site) = (signed(self).filter(|lower| lower.abs() <= high)?, self.site()?);
        let count = self.count(2)?;
        let parts = (0..count).map(|_| {
            let there = self.byte().filter(|there| *there < 4)?;
            let ground = if there & 1 > 0 { Some(tint(self)?) } else { None };
            let line = if there & 2 > 0 { let (tint, thick, how) = (tint(self)?, length(self)?, self.byte()?); Some(figure::Line { tint, thick, dash: Some(how >> 2).filter(|dash| usize::from(*dash) < DASHES.len())?, round: how & 2 > 0, sharp: how & 1 > 0 }) } else { None };
            let (count, mut at) = (self.count(1)?, [0i32; 2]);
            let mut point = |from: &mut Self| { for side in &mut at { *side = side.checked_add(signed(from)?).filter(|n| (-FAR..=FAR).contains(n))?; } Some(at) };
            let steps = (0..count).map(|_| Some(match self.byte()? { 0 => Step::Move(point(self)?), 1 => Step::Line(point(self)?), 2 => { let ([a, b], [c, d], [x, y]) = (point(self)?, point(self)?, point(self)?); Step::Curve([a, b, c, d, x, y]) } 3 => Step::Close, _ => return None })).collect::<Option<Vec<Step>>>()?;
            Some(Part { steps, ground, line })
        }).collect::<Option<Vec<Part>>>()?;
        let count = self.count(8)?;
        let mut last = 0;
        let inner = (0..count).map(|_| {
            let after = self.small().filter(|after| (last..=parts.len()).contains(after))?;
            last = after;
            let how = self.byte().filter(|how| *how < 5)?;
            if how == 4 { return Some(Inner { after, what: Inside::Picture { from: self.text()?, place: [signed(self)?, signed(self)?, length(self)?, length(self)?], pose: self.pose()? } }); }
            let (of, id, turn) = (within.get(self.small::<usize>()?)?.clone(), self.small()?, self.small().filter(|turn| *turn < 3600)?);
            let place = [signed(self)?, signed(self)?, length(self)?, length(self)?];
            let ground = if how & 2 > 0 { Some([self.byte()?, self.byte()?, self.byte()?]) } else { None };
            Some(Inner { after, what: Inside::Words(Words { of, id, place, turn, long: how & 1 > 0, ground }) })
        }).collect::<Option<Vec<Inner>>>()?;
        Some(Some(Figure { wide, high, lower, site, parts, inner, whole }))
    }
    fn site(&mut self) -> Option<Option<Site>> {
        let Some(how) = self.byte()?.checked_sub(1) else { return Some(None) };
        let far = |from: &mut Self| i16::try_from(from.small::<u32>()? as i64 - 32_768).ok();
        let across = match how & 3 { 0 => Across::Left, 1 => Across::Middle, 2 => Across::Right, _ => Across::At(far(self)?) };
        let low = far(self)?;
        Site { across, down: if how & 4 > 0 { Down::Sheet(low) } else { Down::Lower(low) }, wrap: WRAPS.get(usize::from(how >> 3))?.1 }.sound().map(Some)
    }
    fn pose(&mut self) -> Option<Pose> {
        let how = self.byte().filter(|how| *how < 3)?;
        if how == 0 { return Some(Pose::default()); }
        let mut cut = [0; 4];
        for side in &mut cut { *side = i16::try_from(self.small::<u32>()? as i64 - 32_768).ok()?; }
        Pose { cut, high: self.small()?, turn: self.small()?, mirrored: how == 2 }.sound().filter(|pose| *pose != Pose::default())
    }
    pub fn text(&mut self) -> Option<String> {
        let len = self.count(1)?;
        let (text, rest) = self.bytes.split_at(len);
        self.bytes = rest;
        core::str::from_utf8(text).ok().map(String::from)
    }
    fn map(&mut self) -> Option<BTreeMap<Id, String>> { (0..self.count(2)?).map(|_| Some((self.small()?, self.text()?))).collect() }
    fn colour(&mut self, there: bool) -> Option<Option<[u8; 3]>> { if there { Some(Some([self.byte()?, self.byte()?, self.byte()?])) } else { Some(None) } }
}

/// What `pack` made of a document; none if it is anything else.
pub fn unpack(bytes: &[u8]) -> Option<(Document, Place)> { unpacked(bytes, 0) }
fn unpacked(bytes: &[u8], deep: usize) -> Option<(Document, Place)> {
    let mut from = Reader { bytes };
    let first = from.byte().filter(|&first| first < 4)?;
    let (own, recording) = (first & 1 > 0, first & 2 > 0);
    let (paper, styles) = (from.paper()?, from.styles()?);
    let (last, cursor, count) = (from.small()?, Place { paragraph: from.small()?, at: from.small()? }, from.count(2)?);
    let within = (0..from.count(8).filter(|&count| count == 0 || deep < DEEP)?).map(|_| {
        let long = from.count(1)?;
        let (own, rest) = from.bytes.split_at(long);
        from.bytes = rest;
        unpacked(own, deep + 1).map(|(document, _)| Rc::new(document))
    }).collect::<Option<Vec<Rc<Document>>>>()?;
    let mut things = Vec::with_capacity(count);
    for _ in 0..count {
        things.push(match from.byte()? {
            0 => Thing::Link { to: from.text()?, title: from.text()? },
            1 => { let (width, site, pose) = (from.byte()?, from.site()?, from.pose()?); Thing::Image { from: from.text()?, words: from.text()?, title: from.text()?, width, site, pose } }
            2 => Thing::Note(from.text()?),
            3 => Thing::Tag(from.text()?),
            4 => Thing::Style(from.text()?),
            stands @ 5..=8 => Thing::Kept(Kept { what: from.text()?, words: from.text()?, file: from.text()?, stands: [Stands::Words, Stands::Mark, Stands::Object, Stands::Block][usize::from(stands) - 5], drawn: from.figure(&within)?.map(Rc::new) }),
            9 => { let count = from.count(1).filter(|&count| count > 0)?; Thing::Said((0..count).map(|_| from.small()).collect::<Option<Vec<Id>>>().filter(|said| said.is_sorted_by(|a, b| a < b))?) }
            10 => Thing::Spot(from.small()?),
            14 => Thing::Nth { of: crate::series::named(&from.text()?)?, is: from.small()? },
            15 => { let by = crate::refers::WAYS.get(usize::from(from.byte()?))?.0; Thing::Refer { to: from.text().filter(|name| crate::refers::sound(name))?, by, is: from.text()? } }
            16 => Thing::Walls(from.walls()?),
            18 => { let (form, ..) = FIGURES.get(usize::from(from.byte()?))?; Thing::Signs(Signs::new(&from.text()?, *form)?) }
            17 => { let one = Boxed { name: from.text()?, site: from.site()??, wide: from.small()?, walls: from.walls()? }; Thing::Box(Some(one).filter(|one| one.clone().sound() == *one)?) }
            13 => Thing::Count(match from.byte()? { 0 => Count::Page, 1 => Count::Pages, _ => return None }),
            11 => { let mut hand = || Some(match from.byte()? { 0 => None, one @ 1..=2 => Some(Hand { who: from.text()?, when: from.text()?, moved: one == 2 }), _ => return None }); Thing::Change(Change { came: hand()?, gone: hand()? }) }
            12 => { let flags = from.byte()?; let (align, part, indent) = (aligned(flags & 7)?, flags & 8 != 0, i16::try_from(from.small::<i32>()? - 32_768).ok()?); let count = from.count(1)?; Thing::Spread(Spread { columns: (0..count).map(|_| from.small()).collect::<Option<Vec<u16>>>()?, part, align, indent }.sound()?) }
            _ => return None,
        });
    }
    let (containers, originals) = (from.map()?, from.map()?);
    let comments = (0..from.count(8)?).map(|_| {
        let (id, done, count) = (from.small()?, from.byte()? != 0, from.count(5).filter(|&count| count > 0)?);
        let said = (0..count).map(|_| Some(Remark { who: from.text()?, when: from.text()?, words: from.text()?, name: from.text()?, file: from.text()? })).collect::<Option<Vec<Remark>>>()?;
        Some((id, Comment { said, done }))
    }).collect::<Option<BTreeMap<Id, Comment>>>()?;
    let thing = |id: Id| (id as usize).checked_sub(1).and_then(|at| things.get(at));
    let style = |id: Id| (id == 0 || matches!(thing(id), Some(Thing::Style(_)))).then_some(id);
    let spread = |id: Id| (id == 0 || matches!(thing(id), Some(Thing::Spread(_)))).then_some(id);
    let walls = |id: Id| (id == 0 || matches!(thing(id), Some(Thing::Walls(_)))).then_some(id);
    let signs = |id: Id| (id == 0 || matches!(thing(id), Some(Thing::Signs(_)))).then_some(id);
    let change = |id: Id| matches!(thing(id), Some(Thing::Change(_))).then_some(id);
    let count = from.count(5)?;
    let mut paragraphs = Vec::with_capacity(count);
    for _ in 0..count {
        let first = from.byte()?;
        let kind = match first & !176 { 0 => Kind::Body, 1 => Kind::Title, 2 => Kind::Code, 3 => Kind::Rule, 4 => Kind::Html, 5 => Kind::Matter, 6 => Kind::Kept, 7 => Kind::Caption, level @ 9..=14 => Kind::Heading(level & 7), levels @ 65..=70 => Kind::Contents(levels & 7), _ => return None };
        let flags = from.byte()?;
        let align = aligned(flags & 7)?;
        let page = if flags & 8 == 0 { Opens::default() } else { match from.byte()? { 0 => Opens::page(), 1 => from.paper()?.into(), _ => return None } };
        let name = if first & 128 != 0 { from.text().filter(|name| crate::refers::sound(name))? } else { String::new() };
        let info = if flags & 16 != 0 { from.text()? } else { String::new() };
        let origin = if flags & 32 != 0 { Some(Origin::of(from.small()?, from.small()?)) } else { None };
        let (face, end) = (if flags & 64 != 0 { style(from.small()?)? } else { 0 }, if flags & 128 != 0 { change(from.small()?)? } else { 0 });
        let own = if first & 16 != 0 { from.says().filter(Says::sound)? } else { Says::default() };
        let stops = if first & 32 != 0 { Some(from.stops()?) } else { None };
        let around = walls(from.small()?)?;
        let frames = from.count(2)?;
        let mut within = Vec::with_capacity(frames);
        for _ in 0..frames {
            within.push(match from.byte()? {
                0 => Frame::Quote(from.small()?),
                1 => Frame::Note(from.small().filter(|&id| matches!(thing(id), Some(Thing::Note(_))))?),
                5 => Frame::Box(from.small().filter(|&id| matches!(thing(id), Some(Thing::Box(_))))?),
                4 => Frame::End(End::of(from.small()?)?),
                2 => {
                    let flags = from.byte()?;
                    let (list, item, signs) = (from.small()?, from.small()?, signs(from.small()?)?);
                    Frame::Item(Item { list, item, from: if flags & 1 != 0 { Some(from.small()?) } else { None }, loose: flags & 2 != 0, ticked: match flags >> 2 { 0 => None, 1 => Some(false), 2 => Some(true), _ => return None }, signs })
                }
                3 => { let flags = from.byte()?; Frame::Cell(Cell { table: from.small()?, row: from.small()?, column: from.small()?, down: from.small()?, across: from.small()?, face: style(from.small()?)?, spread: spread(from.small()?)?, walls: walls(from.small()?)?, head: flags & 8 != 0, align: aligned(flags & 7)? }) }
                _ => return None,
            });
        }
        let text = from.text()?;
        let count = from.count(3)?;
        let (mut runs, mut at) = (Vec::with_capacity(count), 0usize);
        for _ in 0..count {
            let len: u32 = from.small().filter(|&len| len > 0)?;
            at = at.checked_add(len as usize).filter(|&at| text.is_char_boundary(at))?;
            let (marks, flags) = (Marks::from_le_bytes([from.byte()?, from.byte()?]), from.byte()?);
            if marks >= SMALL << 1 { return None; }
            let (colour, behind) = (from.colour(flags & 1 != 0)?, from.colour(flags & 2 != 0)?);
            let (font, size, apart) = if flags & 128 != 0 { (match from.byte()? { 0 => None, 1 => Some(Font::Serif), 2 => Some(Font::Sans), _ => return None }, match from.small()? { 0 => None, size if SIZES.contains(&size) => Some(size), _ => return None }, from.apart()?) } else { (None, None, None) };
            let (link, object, face) = (if flags & 4 != 0 { from.small()? } else { 0 }, if flags & 8 != 0 { from.small()? } else { 0 }, if flags & 16 != 0 { style(from.small()?)? } else { 0 });
            let said = if flags & 32 != 0 { from.small().filter(|&id| matches!(thing(id), Some(Thing::Said(_))))? } else { 0 };
            let change = if flags & 64 != 0 { change(from.small()?)? } else { 0 };
            if [link, object].iter().any(|&id| id != 0 && thing(id).is_none()) { return None; }
            runs.push(Run { len, look: Look { marks, colour, behind, font, size, apart, link, object, face, said, change } });
        }
        if at != text.len() { return None; }
        paragraphs.push(Paragraph { kind, rich: Rich { text, runs }, within, align, page, own, stops, walls: around, info: info.into(), origin, face, end, name: name.into() });
    }
    if !from.bytes.is_empty() || !paragraphs.get(cursor.paragraph).is_some_and(|p: &Paragraph| p.text().is_char_boundary(cursor.at)) { return None; }
    Some((Document { paragraphs, things, own, recording, paper, styles, last, containers, originals, comments, ..Document::default() }, cursor))
}
