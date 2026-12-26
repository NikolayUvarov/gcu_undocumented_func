//! The fonts of a page (ISO 32000-1, 9.5 to 9.8): what glyph each code of a text is, how far it goes and what outline it
//! has. A font that the file does not bring is drawn with one of the reader's own, squeezed to the widths the file tells.
use super::cmap::Map;
use super::draw::{BOLD, EVEN, LEANS};
use super::file::File;
use super::function::numbers;
use super::metrics::TIMES;
use super::names::{self, Base};
use super::pages::four;
use super::shape::Matrix;
use super::type1::Type1;
use super::value::{Dict, Stream, Value};
use crate::letters;
use alloc::collections::BTreeMap;
use alloc::rc::Rc;
use alloc::string::String;
use alloc::vec::Vec;
use core::cell::{OnceCell, RefCell};
use mind::cff::Cff;
use mind::opentype::{Font, Pen, UNIT};

/// The largest font that is read, unpacked.
const LARGEST: usize = 24 << 20;
/// Entries in the lists of widths.
const MOST_WIDTHS: usize = 1 << 16;

enum Shapes {
    Tables(Font),
    Cubic(Rc<Vec<u8>>, Cff),
    Old(Type1),
    /// One of the reader's own: how much its letters are squeezed, and whether they are made to lean or to be bolder.
    Own { font: Font, squeezed: f64, lean: bool },
    /// Glyphs that are drawn as a page is (Type 3).
    Drawn(Drawn),
    Nothing,
}

pub struct Drawn { pub glyphs: Vec<Option<Rc<Stream>>>, pub matrix: Matrix, pub resources: Value }

/// A code of a text as it is set.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Sign {
    pub code: u32,
    /// `None`: nothing is drawn.
    pub glyph: Option<u32>,
    /// How far the next one lies, of the size of the font: to the right, or down in a text from top to bottom.
    pub wide: f64,
    /// Where the glyph's own zero lies from the place on the line, in a text from top to bottom.
    pub from: (f64, f64),
    /// A blank of one byte, after which words stand further apart.
    pub blank: bool,
}

pub struct Face {
    /// Its own number among those of a reader's, by which glyphs drawn before are found.
    pub id: u32,
    shapes: Shapes,
    /// Of fonts with codes of one byte.
    glyphs: Vec<Option<u32>>,
    widths: Vec<f64>,
    texts: Vec<Option<char>>,
    /// Of fonts with more glyphs.
    many: Option<Many>,
    said: Option<Map>,
    /// How its letters look: `BOLD`, `LEANS`, `EVEN`.
    pub looks: u8,
    /// How high its letters are, of its size, if that is told: of glyphs that are drawn as pages are.
    high: f64,
    /// The characters of codes asked for before, and those of the glyphs, for a font whose codes the file does not explain.
    known: RefCell<BTreeMap<u32, Option<Rc<str>>>>,
    turned: OnceCell<BTreeMap<u16, char>>,
}

struct Many {
    codes: Map,
    /// The first number, the last one and the width of each.
    widths: Vec<(u32, u32, f64)>,
    usual: f64,
    /// Down, and where the zero is: `(first, last, down, x, y)`.
    tall: Vec<(u32, u32, [f64; 3])>,
    usual_tall: [f64; 2],
    /// The glyphs of the numbers, two bytes each.
    glyphs: Option<Vec<u8>>,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Kind { Serif, Sans, Mono }

/// What of a font's name and description tells which of the reader's own is nearest.
struct Look { kind: Kind, bold: bool, lean: bool, base: Option<Base> }

fn look(name: &str, flags: i64) -> Look {
    let name: String = name.rsplit('+').next().unwrap_or(name).to_ascii_lowercase();
    let has = |all: &[&str]| all.iter().any(|one| name.contains(one));
    let kind = if has(&["courier", "mono", "consol", "typewriter", "cmtt", "fixed"]) || flags & 1 != 0 { Kind::Mono }
        else if has(&["arial", "helvetica", "sans", "verdana", "tahoma", "calibri", "gothic", "cmss"]) { Kind::Sans }
        else if has(&["times", "roman", "serif", "georgia", "garamond", "palatino", "bookman", "schoolbook", "minion", "cambria", "cmr", "cmb", "cmti"]) || flags & 2 != 0 { Kind::Serif }
        else { Kind::Sans };
    let base = if name.starts_with("symbol") { Some(Base::Symbol) } else if name.contains("dingbats") { Some(Base::Dingbats) } else { None };
    Look { kind, bold: has(&["bold", "black", "heavy", "demi"]) || flags & 1 << 18 != 0, lean: has(&["italic", "oblique", "slanted"]) || flags & 1 << 6 != 0, base }
}

impl Look {
    fn looks(&self) -> u8 { (if self.bold { BOLD } else { 0 }) | (if self.lean { LEANS } else { 0 }) | (if self.kind == Kind::Mono { EVEN } else { 0 }) }
    // Which of the reader's own fonts, and whether it is made to lean.
    fn nearest(&self) -> (usize, bool) { match self.kind { Kind::Serif => ((self.lean as usize) + 2 * (self.bold as usize), false), Kind::Mono => (4, self.lean), Kind::Sans => (5 + self.bold as usize, self.lean) } }
}

impl Face {
    /// The bytes it holds, near enough: what the file brings for it.
    pub fn size(&self) -> usize { match &self.shapes { Shapes::Tables(font) => font.size(), Shapes::Cubic(data, _) => data.len(), Shapes::Old(font) => font.size(), _ => 0 } }

    /// Reads a font. One that cannot be read is replaced by what is nearest to it.
    pub fn new(file: &File, dict: &Dict, id: u32) -> Self {
        let said = Some(dict.get("ToUnicode")).filter(|value| !value.is_null()).and_then(|value| Map::new(file, value));
        match file.get(dict, "Subtype").name() { Some(b"Type0") => Self::composite(file, dict, id, said), Some(b"Type3") => Self::drawn(file, dict, id, said), _ => Self::simple(file, dict, id, said) }
    }

    // What codes are called: an encoding's names, and those the font tells beside it.
    fn encoding(file: &File, dict: &Dict) -> (Option<Base>, Vec<Option<Rc<[u8]>>>) {
        let named = |value: &Value| match value.name()? { b"WinAnsiEncoding" => Some(Base::Win), b"MacRomanEncoding" => Some(Base::Mac), b"StandardEncoding" => Some(Base::Standard), _ => None };
        let mut own = alloc::vec![None; 256];
        let encoding = file.get(dict, "Encoding");
        let Some(said) = encoding.dict() else { return (named(&encoding), own) };
        let mut code = 0usize;
        for one in file.get(said, "Differences").list().unwrap_or(&[]) {
            match file.value(one) {
                Value::Number(n) => code = n.max(0.0) as usize,
                Value::Name(name) => { if let Some(place) = own.get_mut(code) { *place = Some(name); } code = code.saturating_add(1); }
                _ => {}
            }
        }
        (named(&file.get(said, "BaseEncoding")), own)
    }

    fn drawn(file: &File, dict: &Dict, id: u32, said: Option<Map>) -> Self {
        let (_, own) = Self::encoding(file, dict);
        let all = file.get(dict, "CharProcs");
        let glyphs: Vec<Option<Rc<Stream>>> = own.iter().map(|name| name.as_ref().and_then(|name| file.value(all.dict()?.get(core::str::from_utf8(name).ok()?)).stream().cloned())).collect();
        let matrix = numbers(file, dict.get("FontMatrix")).try_into().map_or(Matrix::scaled(0.001, 0.001), Matrix);
        let widths = Self::widths(file, dict, &Value::Null).into_iter().map(|wide| wide.unwrap_or(0.0) * 1000.0 * matrix.0[0]).collect();
        let mut texts: Vec<Option<char>> = own.iter().map(|name| names::of_name(core::str::from_utf8(name.as_ref()?).ok()?)).collect();
        numbered(&own, &mut texts);
        // Its units may be any: the box around its glyphs tells how high they are, or else how wide most of them are.
        let widths: Vec<f64> = widths;
        let around = four(file, &file.get(dict, "FontBBox")).map_or(0.0, |r| ((r[3] - r[1]) * matrix.0[3]).abs());
        let (sum, count) = widths.iter().filter(|&&wide| wide > 0.0).fold((0.0, 0), |sum, wide| (sum.0 + wide, sum.1 + 1));
        let mean = if count > 0 { 2.0 * sum / count as f64 } else { 1.0 };
        let high = if around > mean / 3.0 && around < 3.0 * mean { around * 0.85 } else { mean };
        Self { looks: 0, high, known: RefCell::default(), turned: OnceCell::new(), id, glyphs: glyphs.iter().enumerate().map(|(code, glyph)| glyph.as_ref().map(|_| code as u32)).collect(), widths, texts, shapes: Shapes::Drawn(Drawn { glyphs, matrix, resources: file.get(dict, "Resources") }), many: None, said }
    }

    // The widths told for the codes, of the size of the font.
    fn widths(file: &File, dict: &Dict, description: &Value) -> Vec<Option<f64>> {
        let (first, list) = (file.get(dict, "FirstChar").whole().unwrap_or(0), file.get(dict, "Widths"));
        let missing = description.dict().and_then(|own| file.get(own, "MissingWidth").number());
        let Some(list) = list.list() else { return alloc::vec![None; 256] };
        (0..256i64).map(|code| usize::try_from(code - first).ok().and_then(|at| list.get(at)).and_then(|value| file.value(value).number()).or(missing).or(Some(0.0)).map(|n| n / 1000.0)).collect()
    }

    // The font's file, if there is one that can be read.
    fn brought(file: &File, description: &Value) -> Option<Shapes> {
        let own = description.dict()?;
        let stream = ["FontFile3", "FontFile2", "FontFile"].iter().find_map(|name| file.get(own, name).stream().cloned())?;
        let data = file.unpacked(&stream, LARGEST).data;
        // What it is is told by its first bytes: files say one thing and bring another.
        if matches!(data.get(..4)?, [0, 1, 0, 0] | b"true" | b"OTTO" | b"ttcf") { return Font::new(data, 0).ok().map(Shapes::Tables); }
        if matches!(data[..2], [b'%', b'!'] | [0x80, 1]) { return Type1::new(&data).map(Shapes::Old); }
        if data[0] == 1 { let data = Rc::new(data); let cff = Cff::new(&data, 0..data.len()).ok()?; return Some(Shapes::Cubic(data, cff)); }
        Type1::new(&data).map(Shapes::Old)
    }

    fn simple(file: &File, dict: &Dict, id: u32, said: Option<Map>) -> Self {
        let description = file.get(dict, "FontDescriptor");
        let flags = description.dict().and_then(|own| file.get(own, "Flags").whole()).unwrap_or(0);
        let name = file.get(dict, "BaseFont").name().map(|name| String::from_utf8_lossy(name).into_owned()).unwrap_or_default();
        let look = look(&name, flags);
        let (base, own) = Self::encoding(file, dict);
        let told = Self::widths(file, dict, &description);
        let encoded = base.is_some() || own.iter().any(Option::is_some);
        let shapes = Self::brought(file, &description);
        // The name of a code by all that is known without the font's own.
        let name_in = |base: Base, code: usize| own[code].clone().or_else(|| names::named(base, code as u8).map(|name| name.as_bytes().into()));
        let character = |code: usize| match &own[code] {
            Some(name) => names::of_name(core::str::from_utf8(name).ok()?),
            None => names::character(base.or(look.base).unwrap_or(Base::Standard), code as u8),
        };
        let mut texts: Vec<Option<char>> = (0..256).map(character).collect();
        let glyphs: Vec<Option<u32>> = match &shapes {
            Some(Shapes::Old(font)) => (0..256).map(|code| {
                let name = own[code].clone().or_else(|| match (base, &font.encoding) { (Some(base), _) => names::named(base, code as u8).map(|name| name.as_bytes().into()), (None, Some(own)) => own[code].clone(), _ => name_in(Base::Standard, code) })?;
                if base.is_none() && own[code].is_none() { texts[code] = core::str::from_utf8(&name).ok().and_then(names::of_name).or(texts[code]); }
                font.named(&name).map(u32::from)
            }).collect(),
            Some(Shapes::Cubic(data, cff)) => (0..256).map(|code| {
                let of = |name: &[u8]| core::str::from_utf8(name).ok().and_then(names::cff_number).map(|n| n as u16).or_else(|| cff.own_name(data, name)).and_then(|id| cff.glyph(data, id));
                if cff.is_numbered(data) { return Some(code as u32); }
                let name = own[code].clone().or_else(|| base.and_then(|base| names::named(base, code as u8)).map(|name| name.as_bytes().into()));
                match name { Some(name) => of(&name), None => cff.encoded(data, code as u8) }.map(u32::from)
            }).collect(),
            Some(Shapes::Tables(font)) => (0..256).map(|code| by_table(font, code as u8, flags & 4 != 0, encoded, own[code].as_deref(), base).map(u32::from)).collect(),
            _ => Vec::new(),
        };
        let mut face = Self { id, shapes: shapes.unwrap_or(Shapes::Nothing), glyphs, widths: Vec::new(), texts, many: None, said, looks: look.looks(), high: 1.0, known: RefCell::default(), turned: OnceCell::new() };
        if let Shapes::Nothing = face.shapes { face.stand_in(&look, &told); }
        // A font whose widths the file does not tell has those of its own.
        face.widths = (0..256).map(|code| told[code].unwrap_or_else(|| {
            if let (Shapes::Own { .. }, Kind::Serif, None) = (&face.shapes, look.kind, look.base) {
                let win = face.texts[code].and_then(|c| (32..=255u8).find(|&at| names::character(Base::Win, at) == Some(c)));
                if let Some(at) = win { return TIMES[(look.lean as usize) + 2 * (look.bold as usize)][at as usize - 32] as f64 / 1000.0; }
            }
            face.glyphs[code].map_or(0.0, |glyph| face.own_width(glyph))
        })).collect();
        face
    }

    // Takes one of the reader's own fonts, with the characters the codes stand for.
    fn stand_in(&mut self, look: &Look, told: &[Option<f64>]) {
        let (nth, lean) = look.nearest();
        let Ok(font) = Font::new(letters::FILES[nth], 0) else { return };
        let units = font.units() as f64;
        // What the font has no letter for is taken from none: a sign of another font would look like something else.
        self.glyphs = self.texts.iter().map(|c| c.and_then(|c| glyph_of(&font, c)).map(u32::from)).collect();
        // By how much its letters are wider than those the file means.
        let (mut own, mut meant) = (0.0, 0.0);
        for code in 0..256 { if let (Some(glyph), Some(wide), Some(c)) = (self.glyphs[code], told[code], self.texts[code]) { if wide > 0.0 && c.is_alphanumeric() { own += font.advance(glyph as u16) as f64 / units; meant += wide; } } }
        let mut squeezed = if own > 0.0 && meant > 0.0 { (meant / own).clamp(0.5, 1.2) } else { 1.0 };
        // Times without widths has its own.
        if told.iter().all(Option::is_none) && look.kind == Kind::Serif { squeezed = 0.92; }
        self.shapes = Shapes::Own { font, squeezed, lean };
    }

    fn composite(file: &File, dict: &Dict, id: u32, said: Option<Map>) -> Self {
        let below = file.get(dict, "DescendantFonts").list().and_then(|list| list.first()).map(|one| file.value(one)).unwrap_or_default();
        let none = Dict::default();
        let own = below.dict().unwrap_or(&none);
        let codes = Map::new(file, dict.get("Encoding")).or_else(|| Map::named(b"Identity-H")).unwrap_or_default();
        let mut widths = Vec::new();
        let each = |list: &Value, count: usize, give: &mut dyn FnMut(u32, u32, &[f64])| {
            // `c [w w w]`, or `first last w`.
            let list: Vec<Value> = file.value(list).list().unwrap_or(&[]).iter().take(MOST_WIDTHS).map(|one| file.value(one)).collect();
            let mut at = 0;
            while let Some(first) = list.get(at).and_then(Value::count) {
                let first = first as u32;
                match list.get(at + 1) {
                    Some(Value::List(_)) => { for (i, three) in numbers(file, &list[at + 1]).chunks_exact(count).enumerate() { let code = first.saturating_add(i as u32); give(code, code, three); } at += 2; }
                    Some(Value::Number(last)) => {
                        let values: Vec<f64> = list.get(at + 2..at + 2 + count).unwrap_or(&[]).iter().map(|n| n.number().unwrap_or(0.0)).collect();
                        if values.len() < count { break; }
                        give(first, last.max(0.0) as u32, &values);
                        at += 2 + count;
                    }
                    _ => break,
                }
            }
        };
        each(own.get("W"), 1, &mut |first, last, wide| widths.push((first, last, wide[0] / 1000.0)));
        let mut tall = Vec::new();
        each(own.get("W2"), 3, &mut |first, last, three| tall.push((first, last, [three[0] / 1000.0, three[1] / 1000.0, three[2] / 1000.0])));
        // They are looked through by halves.
        widths.sort_by_key(|one| one.0);
        tall.sort_by_key(|one| one.0);
        let usual_tall = numbers(file, own.get("DW2")).try_into().map_or([0.88, -1.0], |two: [f64; 2]| two.map(|n| n / 1000.0));
        let glyphs = file.get(own, "CIDToGIDMap").stream().map(|stream| file.unpacked(stream, 1 << 17).data);
        let description = file.get(own, "FontDescriptor");
        let shapes = Self::brought(file, &description).unwrap_or(Shapes::Nothing);
        let name = file.get(own, "BaseFont").name().map(|name| String::from_utf8_lossy(name).into_owned()).unwrap_or_default();
        let look = look(&name, description.dict().and_then(|own| file.get(own, "Flags").whole()).unwrap_or(0));
        let many = Many { codes, widths, usual: file.get(own, "DW").number().unwrap_or(1000.0) / 1000.0, tall, usual_tall, glyphs };
        let mut face = Self { id, shapes, glyphs: Vec::new(), widths: Vec::new(), texts: Vec::new(), many: Some(many), said, looks: look.looks(), high: 1.0, known: RefCell::default(), turned: OnceCell::new() };
        if let Shapes::Nothing = face.shapes {
            let (nth, lean) = look.nearest();
            if let Ok(font) = Font::new(letters::FILES[nth], 0) { face.shapes = Shapes::Own { font, squeezed: if nth < 4 { 0.92 } else { 1.0 }, lean }; }
        }
        face
    }

    /// Whether the texts in it go from top to bottom.
    pub fn is_upright(&self) -> bool { self.many.as_ref().is_some_and(|many| many.codes.upright) }

    /// The codes of a text, one after another.
    pub fn signs(&self, text: &[u8], sign: &mut dyn FnMut(Sign)) {
        let Some(many) = &self.many else {
            for &byte in text { let code = byte as usize; sign(Sign { code: code as u32, glyph: self.glyphs.get(code).copied().flatten(), wide: self.widths.get(code).copied().unwrap_or(0.0), from: (0.0, 0.0), blank: byte == 32 }); }
            return;
        };
        let mut at = 0;
        while at < text.len() {
            let (code, long) = many.codes.next(&text[at..]);
            at += long.max(1);
            let id = many.codes.glyph(code);
            let number = id.unwrap_or(0);
            let of = |all: &[(u32, u32, f64)]| { let after = all.partition_point(|one| one.0 <= number); all[..after].last().filter(|one| number <= one.1).map(|one| one.2) };
            let mut wide = of(&many.widths).unwrap_or(many.usual);
            let mut from = (0.0, 0.0);
            if many.codes.upright {
                let after = many.tall.partition_point(|one| one.0 <= number);
                let [down, x, y] = many.tall[..after].last().filter(|one| number <= one.1).map_or([many.usual_tall[1], wide / 2.0, many.usual_tall[0]], |one| one.2);
                (wide, from) = (down, (-x, -y));
            }
            sign(Sign { code, glyph: self.glyph(many, code, id), wide, from, blank: long == 1 && code == 32 });
        }
    }

    fn glyph(&self, many: &Many, code: u32, id: Option<u32>) -> Option<u32> {
        match &self.shapes {
            Shapes::Tables(font) => {
                if let Some(map) = &many.glyphs { let at = 2 * id? as usize; return Some((*map.get(at)? as u32) << 8 | *map.get(at + 1)? as u32); }
                if let Some((data, cff)) = font.cubic() { if cff.is_numbered(data) { return cff.glyph(data, id? as u16).map(u32::from); } }
                // Codes that are characters: the font knows which glyphs they are.
                match id { Some(id) => Some(id), None => font.glyph(many.codes.text(code)?.chars().next()?).map(u32::from) }
            }
            Shapes::Cubic(data, cff) => { let id = id? as u16; if cff.is_numbered(data) { cff.glyph(data, id) } else { Some(id) }.map(u32::from) }
            Shapes::Old(_) => id,
            Shapes::Own { font, .. } => glyph_of(font, self.text(code)?.chars().next()?).map(u32::from),
            _ => None,
        }
    }

    /// The characters a code stands for, for those who search and copy.
    pub fn text(&self, code: u32) -> Option<String> {
        if let Some(text) = self.said.as_ref().and_then(|map| map.text(code)) { return Some(text); }
        if let Some(many) = &self.many { return many.codes.text(code); }
        self.texts.get(code as usize).copied().flatten().map(String::from)
    }

    /// How high its letters are, of its size.
    pub fn high(&self) -> f64 { self.high }

    /// Tells the characters of a code that can be read, or that there are none.
    pub fn characters(&self, code: u32, tell: &mut dyn FnMut(Option<&str>)) {
        if let Some(text) = self.known.borrow().get(&code) { return tell(text.as_deref()); }
        let readable = |text: String| Some(text.chars().filter(|c| !c.is_control() && *c != '\u{FFFD}').collect::<String>()).filter(|text| !text.is_empty());
        let named = || self.many.is_none().then(|| self.texts.get(code as usize).copied().flatten().map(String::from)).flatten();
        let text: Option<Rc<str>> = self.text(code).and_then(readable).or_else(|| named().and_then(readable)).or_else(|| self.by_glyph(code).map(String::from)).or_else(|| self.is_empty(code).then(|| String::from(" "))).map(Rc::from);
        tell(text.as_deref());
        self.known.borrow_mut().insert(code, text);
    }

    fn glyph_of(&self, code: u32) -> Option<u32> { match &self.many { Some(many) => self.glyph(many, code, many.codes.glyph(code)), None => self.glyphs.get(code as usize).copied().flatten() } }

    // Whether the font has a glyph for a code and there is nothing to be seen of it, as of a space.
    fn is_empty(&self, code: u32) -> bool {
        struct Any(bool);
        impl Pen for Any {
            fn move_to(&mut self, _: i32, _: i32) {}
            fn line_to(&mut self, _: i32, _: i32) { self.0 = true; }
            fn quad_to(&mut self, _: i32, _: i32, _: i32, _: i32) { self.0 = true; }
            fn curve_to(&mut self, _: i32, _: i32, _: i32, _: i32, _: i32, _: i32) { self.0 = true; }
            fn close(&mut self) {}
        }
        if matches!(self.shapes, Shapes::Drawn(_) | Shapes::Nothing | Shapes::Own { .. }) { return false; }
        let mut any = Any(false);
        self.glyph_of(code).is_some_and(|glyph| self.outline(glyph, &mut any)) && !any.0
    }

    // The character whose glyph a code is, by the table of the font itself.
    fn by_glyph(&self, code: u32) -> Option<char> {
        let Shapes::Tables(font) = &self.shapes else { return None };
        let glyph = self.glyph_of(code)?;
        self.turned.get_or_init(|| {
            let mut all = BTreeMap::new();
            for c in ('\u{20}'..='\u{D7FF}').chain('\u{F900}'..='\u{FFFC}') { if let Some(glyph) = font.glyph(c).filter(|&glyph| glyph != 0) { all.entry(glyph).or_insert(c); } }
            all
        }).get(&(glyph as u16)).copied()
    }

    pub fn drawing(&self) -> Option<&Drawn> { match &self.shapes { Shapes::Drawn(drawn) => Some(drawn), _ => None } }

    // How wide the font itself makes a glyph.
    fn own_width(&self, glyph: u32) -> f64 { match &self.shapes { Shapes::Tables(font) => font.advance(glyph as u16) as f64 / font.units() as f64, Shapes::Own { font, squeezed, .. } => font.advance(glyph as u16) as f64 / font.units() as f64 * squeezed, _ => 0.5 } }

    /// What makes text units, those of the font's size, of the numbers that `outline` gives.
    pub fn matrix(&self, glyph: u32) -> Matrix {
        let one = 1.0 / UNIT as f64;
        let own = match &self.shapes {
            Shapes::Tables(font) => { let n = 1.0 / font.units() as f64; Matrix::scaled(n, n) }
            Shapes::Own { font, squeezed, lean } => { let n = 1.0 / font.units() as f64; Matrix([n * squeezed, 0.0, if *lean { n * 0.21 } else { 0.0 }, n, 0.0, 0.0]) }
            Shapes::Cubic(data, cff) => Matrix(cff.matrix(data, glyph as u16)),
            Shapes::Old(font) => Matrix(font.matrix),
            _ => Matrix::SAME,
        };
        Matrix::scaled(one, one).then(&own)
    }

    /// Gives the outline of a glyph; `false`: it cannot be read to the end.
    pub fn outline(&self, glyph: u32, pen: &mut dyn Pen) -> bool {
        let Ok(glyph) = u16::try_from(glyph) else { return true };
        match &self.shapes {
            Shapes::Tables(font) | Shapes::Own { font, .. } => font.outline(glyph, pen),
            Shapes::Cubic(data, cff) => cff.outline(data, glyph, pen).is_some(),
            Shapes::Old(font) => font.outline(glyph, pen).is_some(),
            _ => true,
        }
    }
}

// Programs call glyphs by the codes of their characters too: `65`, `a65`, `C65`. If all names that mean nothing are so.
fn numbered(own: &[Option<Rc<[u8]>>], texts: &mut [Option<char>]) {
    let number = |name: &[u8]| {
        let from = name.iter().position(u8::is_ascii_digit).filter(|&from| from <= 2)?;
        core::str::from_utf8(&name[from..]).ok()?.parse::<u8>().ok().filter(|&code| code >= 32 || matches!(code, 9 | 10 | 13))
    };
    let unknown = |code: usize| own[code].as_deref().filter(|name| texts[code].is_none() && *name != b".notdef");
    let all: Vec<(usize, Option<u8>)> = (0..own.len()).filter_map(|code| Some((code, number(unknown(code)?)))).collect();
    if all.iter().any(|one| one.1.is_none()) { return; }
    for (code, number) in all { texts[code] = number.and_then(|number| names::character(Base::Win, number)); }
}

// The glyph of a character, or of one that looks the same.
fn glyph_of(font: &Font, c: char) -> Option<u16> {
    font.glyph(c).or_else(|| font.glyph(match c { '\u{A0}' | '\u{2002}'..='\u{200A}' => ' ', '\u{AD}' | '\u{2010}' | '\u{2011}' => '-', '\u{2212}' => '–', '\u{2219}' => '·', '\u{3BC}' => 'µ', '\u{B5}' => 'μ', '\u{2206}' => 'Δ', '\u{2126}' => 'Ω', '\u{2215}' => '⁄', _ => return None }))
}

// The glyph of a code in a font of tables, by a name that the file gives it or by the font's own tables (9.6.6.4).
fn by_table(font: &Font, code: u8, symbols: bool, encoded: bool, own: Option<&[u8]>, base: Option<Base>) -> Option<u16> {
    let straight = || {
        let code = code as u32;
        [0xF000, 0, 0xF100, 0xF200].iter().find_map(|high| font.by_table(3, 0, high + code)).or_else(|| font.by_table(1, 0, code))
    };
    let by_name = || {
        let name = own.or_else(|| names::named(base.unwrap_or(Base::Standard), code).map(str::as_bytes))?;
        let name = core::str::from_utf8(name).ok()?;
        let c = names::of_name(name);
        let wide = |c: char| font.by_table(3, 10, c as u32).or_else(|| font.by_table(3, 1, c as u32)).or_else(|| [3, 4, 6, 1, 0, 2].iter().find_map(|&encoding| font.by_table(0, encoding, c as u32)));
        c.and_then(wide)
            .or_else(|| { let mac = (32..=255u8).find(|&at| names::named(Base::Mac, at) == Some(name))?; font.by_table(1, 0, mac as u32) })
            .or_else(|| font.by_name(name.as_bytes()))
            // A font cut to what a page needs may call its glyphs by their numbers: `g12`, `glyph12`.
            .or_else(|| { let digits = name.trim_start_matches(|c: char| !c.is_ascii_digit()); let n: u16 = digits.parse().ok()?; (c.is_none() && n < font.glyphs() && matches!(&name[..name.len() - digits.len()], "g" | "glyph" | "gid" | "G" | "cid")).then_some(n) })
    };
    if symbols && own.is_none() || !encoded { straight().or_else(by_name) } else { by_name().or_else(straight) }
        .or_else(|| font.by_table(3, 1, code as u32))
        // A font without any table of characters: the code is the glyph.
        .or_else(|| (!font.has_characters() && (code as u16) < font.glyphs()).then_some(code as u16))
}
