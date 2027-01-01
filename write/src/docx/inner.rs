//! Words in the shapes of a `.docx` file as a document of their own, in which each shape's are a box (000-APP-0407): it is read as the
//! file's text is, so that all that a text can have is there. The file itself stays as it is.
use super::boxes::Theme;
use super::figures::Kinds;
use super::package::alone;
use super::{boxes, figures, ranks, reading, styles, Around};
use crate::boxes::Boxed;
use crate::doc::{Document, Id, Thing};
use crate::office::charts::Words;
use crate::office::looks::{Book, Names};
use crate::office::own::single;
use crate::office::xml::{children, escaped, find, first, inside};
use crate::paper::Paper;
use crate::styles::Styles as Looks;
use crate::walls::Walls;
use alloc::format;
use alloc::rc::Rc;
use alloc::string::String;
use alloc::vec::Vec;
use mind::numbers::Numbers;
use mind::package::{owned, said, Files};

/// Words that are still as the file has them: paragraphs of a text, what is around them, and their colour if they say none.
pub struct Raw { pub words: String, pub walls: Walls, pub ink: Option<[u8; 3]> }

/// What is known of the file.
pub struct Ways<'a> { pub files: &'a Files<'a>, pub theme: &'a Theme, pub kinds: Kinds<'a>, pub around: Around, pub styles: &'a styles::Styles, pub numbers: &'a Numbers, pub book: &'a Book, pub names: Names, pub looks: Looks, pub paper: Paper }

/// What each of the shapes is called, by its number.
const NAME: &str = "<w:pict><v:shape id=\"mind";

impl Ways<'_> {
    /// Reads words of one part of the file. Gives which box each of them is.
    pub fn read(&mut self, words: &[&Raw], part: usize, deep: usize) -> Option<(Rc<Document>, Vec<Option<Id>>)> {
        if deep > crate::packed::DEEP { return None; }
        let mut content = String::from("<w:document><w:body>");
        for (nth, one) in words.iter().enumerate() {
            content.push_str(&format!("<w:p><w:r>{NAME}{nth}\" type=\"#_x0000_t202\" style=\"position:absolute;width:72pt;height:72pt\"><v:textbox><w:txbxContent>{}</w:txbxContent></v:textbox></v:shape></w:pict></w:r></w:p>", one.words));
        }
        content.push_str("</w:body></w:document>");
        // It has no parts but this one, whose addresses lead where those of the part do.
        self.around.relations.swap(0, part);
        let made = self.made(content, words, deep);
        self.around.relations.swap(0, part);
        made
    }
    fn made(&mut self, content: String, words: &[&Raw], deep: usize) -> Option<(Rc<Document>, Vec<Option<Id>>)> {
        let parts = alone(&content);
        let others = core::mem::take(&mut self.around.others);
        let parsed = reading::parsed(content, &parts, &self.around);
        self.around.others = others;
        let mut document = parsed.ok()?;
        (document.paper, document.source.paper) = (self.paper, self.paper);
        document.widened(self.files, &|raw, paper, _| reading::shown(raw, paper));
        crate::boxes::dressed(&mut document, |raw, paper| boxes::look(raw, paper, self.theme));
        document.source.named = self.names.clone();
        document.styles = self.looks;
        ranks::read(&mut document, self.styles, self.numbers, &self.names, [true; crate::headings::LEVELS]);
        let mut ids = alloc::vec![None; words.len()];
        for (&id, raw) in &document.originals {
            let Some(nth) = raw.strip_prefix(NAME).and_then(|rest| rest.split('"').next()?.parse::<usize>().ok()).filter(|nth| *nth < words.len()) else { continue };
            let Some(Thing::Box(one)) = document.things.get_mut((id as usize).wrapping_sub(1)) else { continue };
            *one = Boxed { walls: words[nth].walls, ..Boxed::usual() }.sound();
            ids[nth] = Some(id);
        }
        let inks = ids.iter().zip(words).filter_map(|(id, one)| Some(((*id)?, one.ink?))).collect();
        single(&mut document, &[], (self.book, &self.names), &inks, |raw| self.styles.stood(raw, self.numbers), |_, raw| self.styles.words(raw));
        figures::drawn(&mut document, self, deep);
        document.originals.clear();
        document.source = Default::default();
        Some((Rc::new(crate::changes::clean(&document).into_owned()), ids))
    }
}

// Words of a file in capitals; the names of signs in them stay (`&amp;`).
fn capitals(words: &str) -> String {
    let mut sign = false;
    words.chars().fold(String::new(), |mut out, c| { sign |= c == '&'; if sign { out.push(c); } else { out.extend(c.to_uppercase()); } sign &= c != ';'; out })
}

/// The lines of words of a chart as paragraphs of a text; `side`: at the left, in the middle or at the right.
pub fn lines(words: &Words, side: f64) -> String {
    let align = if side < 0.25 { "left" } else if side > 0.75 { "right" } else { "center" };
    let mut out = String::new();
    for line in &words.lines {
        out.push_str(&format!("<w:p><w:pPr><w:spacing w:before=\"0\" w:after=\"0\" w:line=\"240\" w:lineRule=\"auto\"/><w:ind w:left=\"0\" w:firstLine=\"0\"/><w:jc w:val=\"{align}\"/></w:pPr>"));
        for (words, how) in line {
            let font = match how.font.as_str() { "" => "w:asciiTheme=\"minorHAnsi\" w:hAnsiTheme=\"minorHAnsi\"".into(), font if font.starts_with("+mj") => "w:asciiTheme=\"majorHAnsi\" w:hAnsiTheme=\"majorHAnsi\"".into(), font if font.starts_with('+') => "w:asciiTheme=\"minorHAnsi\" w:hAnsiTheme=\"minorHAnsi\"".into(), font => format!("w:ascii=\"{0}\" w:hAnsi=\"{0}\"", escaped(font)) };
            // Black that is said is black on any ground, which a text's own is not.
            let [r, g, b] = if how.ink == [0; 3] { [1; 3] } else { how.ink };
            let (bold, slanted) = (if how.bold { "<w:b/>" } else { "<w:b w:val=\"0\"/>" }, if how.slanted { "<w:i/>" } else { "<w:i w:val=\"0\"/>" });
            out.push_str(&format!("<w:r><w:rPr><w:rFonts {font}/>{bold}{slanted}<w:color w:val=\"{r:02X}{g:02X}{b:02X}\"/><w:sz w:val=\"{}\"/></w:rPr><w:t xml:space=\"preserve\">{}</w:t></w:r>", ((how.size * 2.0 + 0.5) as i32).max(2), escaped(words)));
        }
        out.push_str("</w:p>");
    }
    out
}

/// Words that the drawing language says itself (`a:txBody`; ISO/IEC 29500-1, 21.1.2), as those of a text are said, `part` of as large.
pub fn told(raw: &str, theme: &Theme, part: f32) -> String {
    let small = part;
    let twips = |emus: f32| (emus / 635.0 * small) as i32;
    let number = |tag: &Option<mind::xml::Tag>, name: &str| tag.as_ref().and_then(|tag| said(tag, name)?.trim_end_matches('%').parse::<f32>().ok());
    let listed = find(raw, "a:lstStyle").map_or("", |found| &raw[found.inside]);
    let mut out = String::new();
    for (_, paragraph) in children(inside(raw)).into_iter().filter(|(name, _)| *name == "a:p") {
        let parts = children(inside(paragraph));
        let own = parts.iter().find(|(name, _)| *name == "a:pPr").map_or("", |(_, whole)| *whole);
        let level = number(&first(own), "lvl").unwrap_or(0.0).clamp(0.0, 8.0) as usize + 1;
        let usual = children(listed).into_iter().find(|(name, _)| *name == format!("a:lvl{level}pPr")).map_or("", |(_, whole)| whole);
        let tags = [first(own), first(usual)];
        let says = |name: &str| tags.iter().find_map(|tag| tag.as_ref().and_then(|tag| said(tag, name)));
        let part = |name: &str| [own, usual].into_iter().find_map(|whole| find(whole, name).map(|found| &whole[found.whole]));
        // In hundredths of a point, or in thousandths of a hundredth of a line.
        let room = |name: &str| part(name).map(|whole| (find(whole, "a:spcPts").and_then(|found| number(&first(&whole[found.tag]), "val")), find(whole, "a:spcPct").and_then(|found| number(&first(&whole[found.tag]), "val"))));
        let points = |name: &str| room(name).and_then(|room| room.0).map_or(0, |points| (points / 5.0 * small) as i32);
        let line = match room("a:lnSpc") { Some((Some(points), _)) => format!("w:line=\"{}\" w:lineRule=\"exact\"", (points / 5.0 * small) as i32), Some((_, Some(part))) => format!("w:line=\"{}\" w:lineRule=\"auto\"", (part * 240.0 / 100_000.0) as i32), _ => "w:line=\"240\" w:lineRule=\"auto\"".into() };
        let far = |name: &str| says(name).and_then(|far| far.parse().ok()).map_or(0, twips);
        let align = match says("algn") { Some("ctr") => "center", Some("r") => "right", Some("just" | "dist") => "both", _ => "left" };
        out.push_str(&format!("<w:p><w:pPr><w:spacing w:before=\"{}\" w:after=\"{}\" {line}/><w:ind w:left=\"{}\" w:firstLine=\"{}\"/><w:jc w:val=\"{align}\"/></w:pPr>", points("a:spcBef"), points("a:spcAft"), far("marL"), far("indent")));
        let mut sign = part("a:buChar").and_then(|whole| first(whole)).map(|tag| owned(&tag, "char")).filter(|_| find(own, "a:buNone").is_none());
        let base = find(usual, "a:defRPr").map_or("", |found| &usual[found.whole]);
        for (name, whole) in &parts {
            if !matches!(*name, "a:r" | "a:fld" | "a:br") { continue; }
            let own = find(whole, "a:rPr").map_or("", |found| &whole[found.whole]);
            let tags = [first(own), first(base)];
            let says = |name: &str| tags.iter().find_map(|tag| tag.as_ref().and_then(|tag| said(tag, name)));
            let part = |name: &str| [own, base].into_iter().find_map(|whole| find(whole, name).map(|found| &whole[found.whole]));
            let on = |name: &str| matches!(says(name), Some("1" | "true"));
            let mut look = String::new();
            if let Some(font) = part("a:latin").and_then(first).map(|tag| owned(&tag, "typeface")).filter(|font| !font.is_empty() && !font.starts_with('+')) { look.push_str(&format!("<w:rFonts w:ascii=\"{0}\" w:hAnsi=\"{0}\"/>", escaped(&font))); }
            for (name, sign) in [("b", "<w:b/>"), ("i", "<w:i/>")] { if on(name) { look.push_str(sign); } }
            if says("strike").is_some_and(|how| how != "noStrike") { look.push_str("<w:strike/>"); }
            // The line around the letters has a ground of its own.
            let ground = [own, base].into_iter().find_map(|whole| children(inside(whole)).into_iter().find(|(name, _)| *name == "a:solidFill"));
            if let Some([r, g, b]) = ground.and_then(|(_, whole)| boxes::ink(inside(whole), theme, None)) { look.push_str(&format!("<w:color w:val=\"{r:02X}{g:02X}{b:02X}\"/>")); }
            look.push_str(&format!("<w:sz w:val=\"{}\"/>", (says("sz").and_then(|size| size.parse::<f32>().ok()).unwrap_or(1800.0) / 50.0 * small + 0.5) as i32));
            if says("u").is_some_and(|how| how != "none") { look.push_str("<w:u w:val=\"single\"/>"); }
            if let Some(up) = says("baseline").and_then(|up| up.trim_end_matches('%').parse::<f32>().ok()).filter(|up| *up != 0.0) { look.push_str(&format!("<w:vertAlign w:val=\"{}\"/>", if up > 0.0 { "superscript" } else { "subscript" })); }
            let words = if *name == "a:br" { "<w:br/>".into() } else { let words = find(whole, "a:t").map_or("", |found| &whole[found.inside]); let words = if says("cap") == Some("all") { capitals(words) } else { words.into() }; format!("<w:t xml:space=\"preserve\">{}{words}</w:t>", sign.take().map_or(String::new(), |sign| format!("{} ", escaped(&sign)))) };
            out.push_str(&format!("<w:r><w:rPr>{look}</w:rPr>{words}</w:r>"));
        }
        out.push_str("</w:p>");
    }
    out
}
