//! How the paragraphs of each kind look (258-APP-0355): one place for a whole document, whatever file it is in. All other kinds
//! look as the body does where they do not say it themselves. No system calls: tested on the host by tests/write_styles.rs.
use crate::doc::{cased, Align, Frame, Kind, Marks, Paragraph, CAPITALS, EMPHASIS, SMALL, STRONG, UNDERLINE};
use crate::headings::{self, Rules, LEVELS};
use crate::stops;
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

/// The kinds that have a look of their own: their numbers here, their names for people, and in a file.
pub const SORTS: [(&str, &str); 11] = [("Body", "body"), ("Title", "title"), ("Heading 1", "heading-1"), ("Heading 2", "heading-2"), ("Heading 3", "heading-3"), ("Heading 4", "heading-4"), ("Heading 5", "heading-5"), ("Heading 6", "heading-6"), ("Quote", "quote"), ("Code", "code"), ("Caption", "caption")];
pub const BODY: usize = 0;
pub const TITLE: usize = 1;
pub const HEADING: usize = 2;
pub const QUOTE: usize = 8;
pub const CODE: usize = 9;
pub const CAPTION: usize = 10;

/// Which of them a paragraph is of.
pub fn sort(paragraph: &Paragraph) -> usize {
    match paragraph.kind {
        Kind::Title => TITLE,
        // The title of a list of contents looks as a heading does.
        Kind::Contents(_) => HEADING,
        Kind::Heading(level) => HEADING + usize::from(level.clamp(1, 6)) - 1,
        Kind::Code => CODE,
        Kind::Caption => CAPTION,
        Kind::Body if paragraph.within.iter().any(|frame| matches!(frame, Frame::Quote(_))) => QUOTE,
        _ => BODY,
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Font { #[default] Serif, Sans, Mono }
pub const FONTS: [(Font, &str, &str); 3] = [(Font::Serif, "Serif", "serif"), (Font::Sans, "Sans", "sans"), (Font::Mono, "Mono", "mono")];

/// How high a line is: a part of what letters of the usual fonts need, 1.15 of their size, in hundredths; no less than so many 20ths of a point; or that many.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Line { Part(u16), Least(u16), Exact(u16) }

/// What is said of a kind; what is not is as the body has it. Sizes and the room above and below are in 20ths of a point, how
/// far a paragraph is set in in tenths of a millimetre; `first`: how much farther its first line is.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub struct Says { pub font: Option<Font>, pub size: Option<u16>, /** How much farther apart its letters are than their font has them (000-APP-0422). */ pub apart: Option<i16>, pub bold: Option<bool>, pub italic: Option<bool>, pub underlined: Option<bool>, /** In capitals (000-APP-0412). */ pub capitals: Option<bool>, /** In small ones, if not in those. */ pub small: Option<bool>, pub colour: Option<[u8; 3]>, pub align: Option<Align>, pub above: Option<u16>, pub below: Option<u16>, pub line: Option<Line>, pub left: Option<i16>, pub right: Option<i16>, pub first: Option<i16>, /** There is no room between it and one of its kind beside it. */ pub close: Option<bool>, /** Each begins a page. */ pub page: Option<bool>, /** No: the headings of its level have a number, and it has none. Only a heading itself says so. */ pub number: Option<bool> }

/// How a kind looks, all of it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Manner { pub font: Font, pub size: u16, pub apart: i16, pub bold: bool, pub italic: bool, pub underlined: bool, pub capitals: bool, pub small: bool, pub colour: Option<[u8; 3]>, pub align: Align, pub above: u16, pub below: u16, pub line: Line, pub left: i16, pub right: i16, pub first: i16, pub close: bool, pub page: bool }

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Styles { pub all: [Says; SORTS.len()], /** How the headings of each level are numbered. */ pub numbers: Rules, /** How far the stops of tabs are from one another that no paragraph has, in tenths of a millimetre. */ pub step: u16 }

/// What a text may have: letters of 2 to 200 points, 20 points closer to 100 farther apart, 500 points of room, 300 mm to the sides and 100 mm of the first line.
pub(crate) const SIZES: core::ops::RangeInclusive<u16> = 40..=4000;
pub(crate) const APART: core::ops::RangeInclusive<i16> = -400..=2000;
pub(crate) const PARTS: core::ops::RangeInclusive<u16> = 50..=500;
pub(crate) const LINES: core::ops::RangeInclusive<u16> = 20..=10_000;
pub(crate) const ROOM: u16 = 10_000;
pub(crate) const ASIDE: core::ops::RangeInclusive<i16> = 0..=3000;
pub(crate) const FIRST: core::ops::RangeInclusive<i16> = -1000..=1000;

const PLAIN: Manner = Manner { font: Font::Serif, size: 220, apart: 0, bold: false, italic: false, underlined: false, capitals: false, small: false, colour: None, align: Align::Left, above: 0, below: 160, line: Line::Part(120), left: 0, right: 0, first: 0, close: false, page: false };

/// A new document's.
impl Default for Styles {
    fn default() -> Self {
        let body = Says { font: Some(PLAIN.font), size: Some(PLAIN.size), apart: Some(0), bold: Some(false), italic: Some(false), underlined: Some(false), capitals: Some(false), small: Some(false), colour: None, align: Some(PLAIN.align), above: Some(PLAIN.above), below: Some(PLAIN.below), line: Some(PLAIN.line), left: Some(0), right: Some(0), first: Some(0), close: Some(false), page: Some(false), number: None };
        // Headings are not set in with the text, nor spread as it may be.
        let head = |size: Option<u16>, bold: bool, italic: bool, above: u16, below: u16| Says { size, bold: Some(bold), italic: Some(italic), align: Some(Align::Left), above: Some(above * 20), below: Some(below * 20), left: Some(0), right: Some(0), first: Some(0), ..Says::default() };
        Self { step: stops::USUAL, numbers: [None; LEVELS], all: [
            body, head(Some(560), false, false, 0, 8),
            head(Some(360), true, false, 18, 6), head(Some(300), true, false, 14, 5), head(Some(260), true, false, 12, 4), head(Some(240), true, true, 10, 3), head(None, true, false, 8, 3), head(None, false, true, 8, 3),
            Says::default(),
            // 80 of its letters are as wide as the text of an A4 sheet.
            Says { font: Some(Font::Mono), line: Some(PLAIN.line), ..head(Some(190), false, false, 0, 8) },
            head(Some(200), false, true, 4, 10),
        ] }
    }
}

/// What a paragraph can say of itself: the room around it, how high its lines are and how far they are set in; how large it is
/// if it is empty; whether there is room between it and its like; that its words are not bold, slanted, underlined or in capitals and that it begins no page though its kind is so. All else is said of
/// its words. And that a heading has no number.
pub fn allowed(paragraph: &Paragraph, says: Says) -> Says {
    if says == Says::default() || matches!(paragraph.kind, Kind::Code | Kind::Rule | Kind::Html | Kind::Matter | Kind::Kept) { return Says::default(); }
    // What stands in a list or a note has a place of its own.
    let placed = paragraph.within.iter().any(|frame| matches!(frame, Frame::Item(_) | Frame::Note(_)));
    let (aside, empty) = (|n: Option<i16>| n.filter(|_| !placed), paragraph.text().is_empty());
    let lacks = Says::lacking(if empty { 0 } else { says.lacks() });
    let number = says.number.filter(|on| !on && matches!(paragraph.kind, Kind::Heading(_)) && crate::series::counted(&paragraph.within));
    let close = says.close.filter(|_| near(paragraph));
    let page = says.page.filter(|on| !on && !paragraph.page.on() && !paragraph.within.iter().any(|frame| frame.cages()));
    Says { above: says.above, below: says.below, line: says.line, left: aside(says.left), right: aside(says.right), first: aside(says.first), size: says.size.filter(|_| empty), close, page, number, ..lacks }
}
/// Whether a paragraph can stand beside one of its kind without room between them. Whether the items of a list do is the list's.
pub fn near(paragraph: &Paragraph) -> bool { matches!(paragraph.kind, Kind::Body | Kind::Title | Kind::Heading(_) | Kind::Caption) && !crate::usual::listed(paragraph) }

impl Says {
    fn marked(&self, on: bool) -> Marks { [(self.bold, STRONG), (self.italic, EMPHASIS), (self.underlined, UNDERLINE), (self.capitals, CAPITALS), (self.small, SMALL)].iter().filter(|(said, _)| *said == Some(on)).fold(0, |all, (_, mark)| all | mark) }
    /// The marks it gives its words, each as it is said.
    pub fn gives(&self) -> Marks { self.marked(true) }
    /// Those it says that they have not.
    pub fn lacks(&self) -> Marks { self.marked(false) }
    /// Nothing else than that words have some marks not.
    pub fn lacking(marks: Marks) -> Says {
        let not = |mark: Marks| (marks & mark != 0).then_some(false);
        Says { bold: not(STRONG), italic: not(EMPHASIS), underlined: not(UNDERLINE), capitals: not(CAPITALS), small: not(SMALL), ..Says::default() }
    }
    /// The same without what is said of marks.
    pub fn bare(self) -> Says { Says { bold: None, italic: None, underlined: None, capitals: None, small: None, ..self } }
    /// The same, and what it does not say as another one does.
    pub fn over(self, base: Says) -> Says {
        Says { font: self.font.or(base.font), size: self.size.or(base.size), apart: self.apart.or(base.apart), bold: self.bold.or(base.bold), italic: self.italic.or(base.italic), underlined: self.underlined.or(base.underlined), capitals: self.capitals.or(base.capitals), small: self.small.or(base.small), colour: self.colour.or(base.colour), align: self.align.or(base.align), above: self.above.or(base.above), below: self.below.or(base.below), line: self.line.or(base.line), left: self.left.or(base.left), right: self.right.or(base.right), first: self.first.or(base.first), close: self.close.or(base.close), page: self.page.or(base.page), number: self.number.or(base.number) }
    }
    /// Whether a text can be set so.
    pub fn sound(&self) -> bool {
        let line = |line: Line| match line { Line::Part(part) => PARTS.contains(&part), Line::Least(high) | Line::Exact(high) => LINES.contains(&high) };
        self.size.is_none_or(|size| SIZES.contains(&size)) && self.apart.is_none_or(|apart| APART.contains(&apart)) && [self.above, self.below].into_iter().flatten().all(|room| room <= ROOM) && self.line.is_none_or(line)
            && [self.left, self.right].into_iter().flatten().all(|aside| ASIDE.contains(&aside)) && self.first.is_none_or(|first| FIRST.contains(&first)) && self.align != Some(Align::Own)
    }

    /// Its words in a file, those that another one has not.
    pub fn words(&self, other: &Says) -> Vec<String> {
        let mut all = Vec::new();
        // What the other one says and this one does not is as the body has it.
        fn put<T: PartialEq>(all: &mut Vec<String>, name: &str, mine: Option<T>, other: Option<T>, said: impl Fn(T) -> String) { if mine != other { all.push(format!("{name}={}", mine.map_or(String::from("body"), said))); } }
        let yes = |on: bool| String::from(if on { "yes" } else { "no" });
        let (points, mm) = (|n: u16| points(n) + "pt", |n: i16| millimetres(n) + "mm");
        put(&mut all, "font", self.font, other.font, |font| String::from(FONTS[font as usize].2));
        put(&mut all, "size", self.size, other.size, points);
        put(&mut all, "spacing", self.apart, other.apart, |apart| between(apart) + "pt");
        put(&mut all, "bold", self.bold, other.bold, yes);
        put(&mut all, "italic", self.italic, other.italic, yes);
        put(&mut all, "underlined", self.underlined, other.underlined, yes);
        put(&mut all, "capitals", self.capitals, other.capitals, yes);
        put(&mut all, "small-capitals", self.small, other.small, yes);
        put(&mut all, "color", self.colour, other.colour, |[r, g, b]| format!("#{r:02x}{g:02x}{b:02x}"));
        put(&mut all, "align", self.align, other.align, |align| String::from(ALIGNS.iter().find(|(one, _)| *one == align).map_or("left", |(_, name)| name)));
        put(&mut all, "above", self.above, other.above, points);
        put(&mut all, "below", self.below, other.below, points);
        put(&mut all, "line", self.line, other.line, |line| match line { Line::Part(part) => format!("{part}%"), Line::Least(high) => points(high) + "+", Line::Exact(high) => points(high) });
        put(&mut all, "left", self.left, other.left, mm);
        put(&mut all, "right", self.right, other.right, mm);
        put(&mut all, "first", self.first, other.first, mm);
        put(&mut all, "room-between", self.close.map(|close| !close), other.close.map(|close| !close), yes);
        put(&mut all, "new-page", self.page, other.page, yes);
        put(&mut all, "number", self.number, other.number, yes);
        all
    }
    /// One of its words; none if it is not known.
    pub fn takes(&mut self, word: &str) -> Option<()> {
        let (name, value) = word.split_once('=')?;
        let points = |value: &str| from_points(value.strip_suffix("pt")?);
        let mm = |value: &str| from_millimetres(value.strip_suffix("mm")?);
        let yes = |value: &str| match value { "yes" => Some(true), "no" => Some(false), _ => None };
        macro_rules! put { ($field:ident, $read:expr) => { self.$field = if value != "body" { Some($read(value)?) } else { None } } }
        match name {
            "font" => put!(font, |value: &str| FONTS.iter().find(|(.., name)| *name == value).map(|(font, ..)| *font)),
            "size" => put!(size, points),
            "spacing" => put!(apart, |value: &str| from_between(value.strip_suffix("pt")?)),
            "bold" => put!(bold, yes),
            "italic" => put!(italic, yes),
            "underlined" => put!(underlined, yes),
            "capitals" => put!(capitals, yes),
            "small-capitals" => put!(small, yes),
            "color" => put!(colour, crate::attributes::colour),
            "align" => put!(align, |value: &str| ALIGNS.iter().find(|(_, name)| *name == value).map(|(align, _)| *align)),
            "above" => put!(above, points),
            "below" => put!(below, points),
            "line" => put!(line, from_line),
            "left" => put!(left, mm),
            "right" => put!(right, mm),
            "first" => put!(first, mm),
            "room-between" => put!(close, |value: &str| yes(value).map(|room| !room)),
            "new-page" => put!(page, yes),
            "number" => put!(number, yes),
            _ => return None,
        }
        Some(())
    }
}

const ALIGNS: [(Align, &str); 4] = [(Align::Left, "left"), (Align::Centre, "center"), (Align::Right, "right"), (Align::Both, "justify")];

/// What the line of a file is named that says how far the stops of tabs are from one another.
const TABS: &str = "tabs";

impl Styles {
    /// How a kind looks.
    pub fn of(&self, sort: usize) -> Manner { self.whole(self.all[sort]) }
    /// How a paragraph looks: as it says itself, or its kind.
    pub fn manner(&self, paragraph: &Paragraph) -> Manner { let says = self.all[sort(paragraph)]; self.whole(if paragraph.own == Says::default() { says } else { allowed(paragraph, paragraph.own).over(says) }) }
    fn whole(&self, says: Says) -> Manner {
        let says = says.over(self.all[BODY]);
        let Says { font, size, apart, bold, italic, underlined, capitals, small, colour, align, above, below, line, left, right, first, close, page, .. } = says;
        Manner { font: font.unwrap_or(PLAIN.font), size: size.unwrap_or(PLAIN.size), apart: apart.unwrap_or(0), bold: bold == Some(true), italic: italic == Some(true), underlined: underlined == Some(true), capitals: capitals == Some(true), small: small == Some(true) && capitals != Some(true), colour, align: align.unwrap_or(PLAIN.align), above: above.unwrap_or(PLAIN.above), below: below.unwrap_or(PLAIN.below), line: line.unwrap_or(PLAIN.line), left: left.unwrap_or(0), right: right.unwrap_or(0), first: first.unwrap_or(0), close: close == Some(true), page: page == Some(true) }
    }
    /// How a paragraph stands: as it says itself, or its kind.
    pub fn align(&self, paragraph: &Paragraph) -> Align { if paragraph.align == Align::Own { self.of(sort(paragraph)).align } else { paragraph.align } }
    /// One that a text can be set with, whose body leaves nothing unsaid and is not a page for each paragraph.
    pub fn sound(self) -> Option<Self> { let body = self.all[BODY]; (stops::STEP.contains(&self.step) && self.all.iter().all(|says| says.sound() && says.number.is_none()) && self.numbers.iter().flatten().all(headings::Rule::sound) && headings::astray(&self.numbers).is_none() && body.page != Some(true) && body == body.over(Self::default().all[BODY])).then(|| self.cased()) }
    // What is in capitals is not in small ones as well.
    fn cased(mut self) -> Self {
        for sort in 0..SORTS.len() { if self.all[sort].over(self.all[BODY]).capitals == Some(true) { self.all[sort].small = (sort == BODY || self.all[BODY].small == Some(true)).then_some(false); } }
        self
    }
    /// How the headings of a kind are numbered.
    pub fn number(&self, sort: usize) -> Option<&headings::Rule> { self.numbers.get(sort.checked_sub(HEADING)?)?.as_ref() }
    /// The kinds that do not look as in a new document.
    pub fn changed(&self) -> impl Iterator<Item = usize> + '_ { let new = Self::default(); (0..SORTS.len()).filter(move |&sort| self.all[sort] != new.all[sort] || self.number(sort).is_some()) }

    /// What is said of each kind that is not as in a new document: its name in a file, and its words.
    pub fn said(&self) -> Vec<(&'static str, String)> {
        let new = Self::default();
        let step = (self.step != new.step).then(|| (TABS, format!("every={}mm", crate::paper::millimetres(self.step))));
        self.changed().map(|sort| (SORTS[sort].1, self.all[sort].words(&new.all[sort]).into_iter().chain(self.number(sort).map(headings::Rule::words)).collect::<Vec<_>>().join(" "))).chain(step).collect()
    }
    /// The same read; none if a word of it is not known.
    pub fn takes(&mut self, name: &str, words: &str) -> Option<()> {
        if name == TABS {
            self.step = u16::try_from(from_millimetres(words.trim().strip_prefix("every=")?.strip_suffix("mm")?)?).ok()?;
            return self.sound().map(|_| ());
        }
        let sort = SORTS.iter().position(|(_, one)| *one == name)?;
        let (says, mut rule, words) = (&mut self.all[sort], None, words.trim());
        let used = crate::attributes::told(&format!("{{{words}}}"), |name, value| {
            let value = value?;
            if !headings::WORDS.contains(&name) { return says.takes(&format!("{name}={value}")); }
            // The first of a rule's words says that there is one.
            if name == headings::WORDS[0] { rule = rule.or(Some(headings::Rule::default())); }
            rule.as_mut()?.takes(name, &value)
        })?;
        if used != words.len() + 2 { return None; }
        if rule.is_some() { *self.numbers.get_mut(sort.checked_sub(HEADING)?)? = rule; }
        self.sound().map(|_| ())
    }
}

impl Manner {
    /// The marks it gives its words, as they are shown.
    pub fn marks(&self) -> Marks { cased([(self.bold, STRONG), (self.italic, EMPHASIS), (self.underlined, UNDERLINE), (self.capitals, CAPITALS), (self.small, SMALL)].iter().filter(|(on, _)| *on).fold(0, |all, (_, mark)| all | mark)) }
    /// It in words, for people; `name`: a colour's.
    pub fn told(&self, name: impl Fn([u8; 3]) -> String) -> String {
        let mut all = alloc::vec![format!("{} {}", FONTS[self.font as usize].1, points(self.size))];
        if self.apart != 0 { all.push(spaced(self.apart)); }
        if self.bold { all.push("bold".into()); }
        if self.italic { all.push("italic".into()); }
        if self.underlined { all.push("underlined".into()); }
        if self.capitals { all.push("capitals".into()); } else if self.small { all.push("small capitals".into()); }
        if let Some(colour) = self.colour { all.push(name(colour)); }
        match self.align { Align::Own | Align::Left => {} Align::Centre => all.push("middle".into()), Align::Right => all.push("right".into()), Align::Both => all.push("edge to edge".into()) }
        all.push(format!("room {} and {}", points(self.above), points(self.below)));
        if self.close { all.push("none between them".into()); }
        all.push(format!("line {}", line(self.line)));
        if (self.left, self.right, self.first) != (0, 0, 0) { all.push(format!("in {}", self.aside())); }
        if self.page { all.push("begins a page".into()); }
        all.join(", ")
    }
    /// How far it is set in: left, right, the first line.
    pub fn aside(&self) -> String { [self.left, self.right, self.first].map(millimetres).join(", ") }
}

/// 20ths of a point as points.
pub fn points(n: u16) -> String { let part = n % 20 * 5; if part == 0 { format!("{}", n / 20) } else if part % 10 == 0 { format!("{}.{}", n / 20, part / 10) } else { format!("{}.{part:02}", n / 20) } }
/// The same of how far letters are apart, which may be less than nothing; and in words.
pub fn between(n: i16) -> String { format!("{}{}", if n < 0 { "-" } else { "" }, points(n.unsigned_abs())) }
pub fn spaced(apart: i16) -> String { if apart == 0 { "letters as far apart as usual".into() } else { format!("letters {} pt {}", points(apart.unsigned_abs()), if apart < 0 { "closer" } else { "apart" }) } }
pub fn millimetres(n: i16) -> String { format!("{}{}", if n < 0 { "-" } else { "" }, crate::paper::millimetres(n.unsigned_abs())) }
/// A line's height, for people and typed.
pub fn line(line: Line) -> String { match line { Line::Part(part) => format!("{part} %"), Line::Least(high) => format!("{} pt+", points(high)), Line::Exact(high) => format!("{} pt", points(high)) } }

// The hundredths in a number, whose point may be a comma.
fn hundredths(text: &str) -> Option<u32> {
    let (whole, part) = text.split_once(['.', ',']).unwrap_or((text, ""));
    if whole.is_empty() || whole.len() > 4 || part.len() > 2 || ![whole, part].iter().all(|digits| digits.bytes().all(|b| b.is_ascii_digit())) { return None; }
    Some(whole.parse::<u32>().ok()? * 100 + part.parse::<u32>().unwrap_or(0) * if part.len() == 1 { 10 } else { 1 })
}
/// The 20ths of a point in a number of points.
pub fn from_points(text: &str) -> Option<u16> { u16::try_from((hundredths(text.trim())? * 20 + 50) / 100).ok() }
pub fn from_between(text: &str) -> Option<i16> {
    let text = text.trim();
    let (minus, text) = text.strip_prefix(['-', '−']).map_or((false, text), |text| (true, text));
    if !text.starts_with(|c: char| c.is_ascii_digit()) { return None; }
    let n = i16::try_from(from_points(text)?).ok()?;
    Some(if minus { -n } else { n })
}
/// The next larger or smaller of the sizes that programs offer.
pub fn next_size(size: u16, larger: bool) -> u16 {
    const STEPS: [u16; 16] = [8, 9, 10, 11, 12, 14, 16, 18, 20, 22, 24, 26, 28, 36, 48, 72];
    let next = if larger { if size < 160 { size / 20 * 20 + 20 } else { STEPS.iter().map(|step| step * 20).find(|step| *step > size).unwrap_or(size / 200 * 200 + 200) } }
        else if size > 1440 { (size.saturating_sub(1) / 200 * 200).max(1440) } else if size <= 160 { size.saturating_sub(1) / 20 * 20 } else { STEPS.iter().map(|step| step * 20).rfind(|step| *step < size).unwrap_or(160) };
    next.clamp(*SIZES.start(), *SIZES.end())
}
pub fn from_millimetres(text: &str) -> Option<i16> {
    let text = text.trim();
    let (minus, text) = text.strip_prefix(['-', '−']).map_or((false, text), |text| (true, text));
    let n = i16::try_from((hundredths(text)? * 10 + 50) / 100).ok()?;
    Some(if minus { -n } else { n })
}
/// A line's height typed: `120 %`, `14 pt`, or `14 pt+` for no less than that.
pub fn from_line(text: &str) -> Option<Line> {
    let text = text.trim();
    if let Some(part) = text.strip_suffix('%') { return part.trim().parse().ok().map(Line::Part); }
    let (text, least) = text.strip_suffix('+').map_or((text, false), |text| (text.trim_end(), true));
    let high = from_points(text.strip_suffix("pt")?)?;
    Some(if least { Line::Least(high) } else { Line::Exact(high) })
}
