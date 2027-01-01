//! The parts of a `.docx` file: found by the relations between them, not by their names, and written again with a changed text.
use super::boxes::Theme;
use super::looks::Letters;
use super::remarks::Parts;
use super::styles::Styles;
use super::ends;
use super::{blank, numbering, Around, Relation, Relations};
use crate::elsewhere::Home;
use crate::ends::{End, Headed, On, Shown, OTHERS};
use crate::office::xml::{added, escaped, first, past, readdressed, usual, Spaces};
use crate::office::GENERATOR;
use crate::pictures::Part;
use crate::stops::STEP;
use alloc::collections::{BTreeMap, BTreeSet};
use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec::Vec;
use core::ops::Range;
use mind::deflate::Archive;
use mind::package::{owned, said, Files};
use mind::xml::{local, Event, Reader, Tag};

/// The namespaces of what is read and written, those of the standard's strict form after them.
pub const SPACES: [(&str, &str); 15] = [
    ("w", "http://schemas.openxmlformats.org/wordprocessingml/2006/main"), ("r", "http://schemas.openxmlformats.org/officeDocument/2006/relationships"), ("wp", "http://schemas.openxmlformats.org/drawingml/2006/wordprocessingDrawing"),
    ("a", "http://schemas.openxmlformats.org/drawingml/2006/main"), ("pic", "http://schemas.openxmlformats.org/drawingml/2006/picture"), ("m", "http://schemas.openxmlformats.org/officeDocument/2006/math"),
    ("mc", "http://schemas.openxmlformats.org/markup-compatibility/2006"), ("v", "urn:schemas-microsoft-com:vml"), ("o", "urn:schemas-microsoft-com:office:office"),
    ("w", "http://purl.oclc.org/ooxml/wordprocessingml/main"), ("r", "http://purl.oclc.org/ooxml/officeDocument/relationships"), ("wp", "http://purl.oclc.org/ooxml/drawingml/wordprocessingDrawing"),
    ("a", "http://purl.oclc.org/ooxml/drawingml/main"), ("pic", "http://purl.oclc.org/ooxml/drawingml/picture"), ("m", "http://purl.oclc.org/ooxml/officeDocument/math"),
];
/// Those a new part or a changed one needs.
pub fn spaces(strict: bool) -> &'static Spaces { if strict { &SPACES[9..14] } else { &SPACES[..5] } }

/// How many parts have text at the least: the text itself, its footnotes and its endnotes, and the heads and feet of pages in the order of
/// `ENDS`. Those that other sections have come after these.
pub const PARTS: usize = 9;
/// Which of them a head or a foot is.
pub fn part_of(end: End) -> usize { match end.on { On::Other(nth) => PARTS + usize::from(nth), _ => PARTS - 6 + end.nth() } }
/// Where these are, which stand one after another; an empty stretch: it is not there.
pub type Stretches = Vec<Range<usize>>;
/// Where the only part of a text is.
pub fn alone(text: &str) -> Stretches { let mut parts = alloc::vec![0..0; PARTS]; parts[0] = 0..text.len(); parts }

/// The names of the parts: the text, its styles, its lists and its settings, its theme and what is said of its fonts, the notes, those with comments, the heads and feet of the section that stands for the text, and those of others.
#[derive(Clone, Debug, Default)]
pub struct Names { pub main: String, pub styles: String, pub theme: String, pub fonts: String, pub numbering: String, pub settings: String, pub notes: [String; 2], pub remarks: [String; 4], pub ends: [String; 6], pub others: Vec<String> }

impl Names {
    /// The name of a part with text.
    pub fn text(&self, nth: usize) -> &String { match nth { 0 => &self.main, 1 | 2 => &self.notes[nth - 1], 3..PARTS => &self.ends[nth - 3], _ => &self.others[nth - PARTS] } }
    /// How many parts there are.
    pub fn count(&self) -> usize { PARTS + self.others.len() }
}

/// The parts beside the text; one that is not there is empty. `strict`: the names are those of the standard's strict form;
/// `all`: the names of all parts.
#[derive(Clone, Debug, Default)]
pub struct Texts { pub names: Names, pub parts: Stretches, pub styles: String, pub letters: Letters, pub theme: Theme, pub numbering: String, pub settings: String, pub relations: Vec<String>, pub remarks: Parts, pub strict: bool, pub all: BTreeSet<String>, pub ends: Ended }

/// The heads and feet of a file: what its sections say of them; how many parts there are that are not read, as they cannot be or are too
/// many, and which those are.
#[derive(Clone, Debug, Default)]
pub struct Ended { pub headed: Headed, pub left: usize, broken: BTreeSet<String> }

/// Programs a file has of its own.
pub fn program(name: &str) -> bool { let name = name.rsplit('/').next().unwrap_or(name); name.starts_with("vba") && (name.ends_with(".bin") || name.ends_with(".xml")) }

fn text(mut bytes: Vec<u8>) -> Result<String, &'static str> {
    if bytes.starts_with(b"\xEF\xBB\xBF") { bytes.drain(..3); }
    String::from_utf8(bytes).map_err(|_| "the file is in another encoding than UTF-8")
}

fn part(files: &Files, name: &str) -> Result<String, &'static str> { if name.is_empty() { return Ok(String::new()); } text(files.read(name)?.unwrap_or_default()) }

/// The part that says where another one leads to.
pub fn related(part: &str) -> String { match part.rsplit_once('/') { Some((folder, name)) => format!("{folder}/_rels/{name}.rels"), None => format!("_rels/{part}.rels") } }

/// The relations of a part, whose names are said from the directory it is in.
pub fn relations(xml: &str, part: &str) -> Relations {
    let folder = part.rsplit_once('/').map_or("", |(folder, _)| folder);
    let (mut all, mut reader) = (Relations::new(), Reader::new(xml.as_bytes()));
    while let Some(event) = reader.next() {
        let Event::Start(tag) = event else { continue };
        if local(tag.name) != b"Relationship" { continue; }
        let outside = said(&tag, "TargetMode").is_some_and(|mode| mode.eq_ignore_ascii_case("External"));
        let mut to = owned(&tag, "Target");
        if !outside {
            let mut parts: Vec<&str> = if to.starts_with('/') { Vec::new() } else { folder.split('/').filter(|part| !part.is_empty()).collect() };
            for part in to.split('/') { match part { "" | "." => {} ".." => { parts.pop(); } part => parts.push(part) } }
            to = parts.join("/");
        }
        let of = owned(&tag, "Type");
        all.entry(owned(&tag, "Id")).or_insert(Relation { kind: String::from(of.rsplit('/').next().unwrap_or("")), of, to, outside });
    }
    all
}

impl Texts {
    /// The text itself and what is beside it.
    pub fn read(files: &Files) -> Result<(String, Texts), &'static str> {
        let mut names = Texts::named(files)?;
        let main = usual(part(files, &names.main)?, &SPACES);
        match first(&main).ok_or("this is no .docx file")?.name {
            b"w:document" => {}
            name => return Err(match local(name) { b"workbook" => "this is a workbook, which calc opens", b"presentation" => "this is a presentation, which write does not read", _ => "this is no text of the kind write knows" }),
        }
        let mut content = main;
        let mut parts = alone(&content);
        let ends = Texts::ended(files, &mut names, &content)?;
        parts.resize(names.count(), 0..0);
        for (nth, part_) in parts.iter_mut().enumerate().skip(1) {
            let more = usual(part(files, names.text(nth))?, &SPACES);
            *part_ = content.len()..content.len() + more.len();
            content.reserve_exact(more.len());
            content.push_str(&more);
        }
        let texts = Texts::around_it(files, names, &content, parts, ends)?;
        Ok((content, texts))
    }
    /// What is beside a text that was read before. `parts`: where its notes, its heads and its feet are.
    pub fn beside(files: &Files, content: &str, others: &[Range<usize>]) -> Result<Texts, &'static str> {
        let mut names = Texts::named(files)?;
        let mut parts = alone(&content[..others[0].start]);
        parts.truncate(1);
        parts.extend_from_slice(others);
        let ends = Texts::ended(files, &mut names, &content[parts[0].clone()])?;
        parts.resize(names.count(), 0..0);
        Texts::around_it(files, names, content, parts, ends)
    }
    // Which heads and feet the pages have, and their parts.
    fn ended(files: &Files, names: &mut Names, main: &str) -> Result<Ended, &'static str> {
        let leads = relations(&part(files, &related(&names.main))?, &names.main);
        let settings = part(files, &names.settings).map(|text| usual(text, &SPACES)).unwrap_or_default();
        let sections = ends::sections(main);
        let even = even(&settings);
        let mut found = Ended::default();
        let sound = |name: &String| part(files, name).is_ok_and(|text| ends::sound(&usual(text, &SPACES)));
        loop {
            let of = |id: &str| headed(&leads, id).filter(|name| files.has(name) && !found.broken.contains(name));
            let says: Vec<ends::Says> = sections.iter().map(|(raw, _)| ends::Says::of(raw, &of)).collect();
            let at = ends::main(&sections, &of).0;
            let shown = ends::shown(&says, even, at);
            let others: Vec<(String, bool)> = ends::used(&says, even).into_iter().filter(|(name, _)| !shown.iter().any(|one| one.part() == Some(name))).collect();
            let bad: Vec<String> = shown.iter().filter_map(Shown::part).chain(others.iter().take(OTHERS.into()).map(|other| &other.0)).filter(|name| !sound(name)).cloned().collect();
            if !bad.is_empty() { found.broken.extend(bad); continue; }
            found.left = found.broken.len() + others.len().saturating_sub(OTHERS.into());
            let start = main.as_ptr() as usize;
            found.headed = Headed { main: at, others, even, sections: sections.iter().map(|(raw, _)| { let at = raw.as_ptr() as usize - start; at..at + raw.len() }).collect(), ..Headed::default() };
            found.headed.leads = leads.keys().filter_map(|id| Some((id.clone(), of(id)?))).collect();
            found.headed.shown = shown;
            break;
        }
        let headed = &mut found.headed;
        headed.others.truncate(OTHERS.into());
        for (name, one) in names.ends.iter_mut().zip(&headed.shown) { if let Shown::Part(part) = one { *name = part.clone(); } }
        names.others = headed.others.iter().map(|other| other.0.clone()).collect();
        Ok(found)
    }
    /// Where the text leads to.
    pub fn leads(&self) -> Relations { relations(&self.relations[0], self.names.text(0)) }
    /// The part that a section means by the name of a relation, if that can be read.
    pub fn end(&self, leads: &Relations, id: &str) -> Option<String> { headed(leads, id).filter(|name| self.all.contains(name) && !self.ends.broken.contains(name)) }
    /// What a new file has.
    pub fn blank() -> Texts {
        let of = |name: &str| format!("word/{name}.xml");
        Texts { names: Names { main: of("document"), styles: of("styles"), settings: of("settings"), ..Names::default() }, styles: blank::STYLES.into(), settings: blank::SETTINGS.into(), relations: (0..PARTS).map(|nth| if nth == 0 { blank::RELATIONS.into() } else { String::new() }).collect(), parts: alone(""), ..Texts::default() }
    }
    fn named(files: &Files) -> Result<Names, &'static str> {
        let root = relations(&part(files, "_rels/.rels")?, "");
        let mut names = Names { main: root.values().find(|one| one.kind == "officeDocument").map_or(String::from("word/document.xml"), |one| one.to.clone()), ..Names::default() };
        if !files.has(&names.main) { return Err("this is no .docx file"); }
        let mut kinds: BTreeMap<String, String> = BTreeMap::new();
        for relation in relations(&part(files, &related(&names.main))?, &names.main).into_values().filter(|one| !one.outside) { kinds.entry(relation.kind).or_insert(relation.to); }
        let mut of = |kind: &str| kinds.remove(kind).filter(|name| files.has(name)).unwrap_or_default();
        (names.styles, names.numbering, names.settings, names.notes, names.remarks) = (of("styles"), of("numbering"), of("settings"), [of("footnotes"), of("endnotes")], ["comments", "commentsExtended", "commentsIds", "commentsExtensible"].map(&mut of));
        (names.theme, names.fonts) = (of("theme"), of("fontTable"));
        Ok(names)
    }
    fn around_it(files: &Files, names: Names, content: &str, parts: Stretches, ends: Ended) -> Result<Texts, &'static str> {
        let strict = first(content).is_some_and(|root| said(&root, "w").is_some_and(|space| space.starts_with("http://purl.oclc.org/")));
        let of = |name: &str| if name.is_empty() { Ok(String::new()) } else { part(files, &related(name)) };
        let relations = (0..names.count()).map(|nth| of(names.text(nth))).collect::<Result<_, _>>()?;
        let read = |name: &str| part(files, name).map(|text| usual(text, &SPACES));
        let theme = read(&names.theme).unwrap_or_default();
        let letters = Letters::read(&theme, &read(&names.fonts).unwrap_or_default());
        Ok(Texts { styles: read(&names.styles)?, letters, theme: Theme::read(&theme), numbering: read(&names.numbering)?, settings: read(&names.settings).unwrap_or_default(), remarks: Parts { comments: read(&names.remarks[0])?, extended: read(&names.remarks[1])?, ids: read(&names.remarks[2])?, extensible: read(&names.remarks[3])? }, relations, strict, all: files.archive.entries().map(|entry| entry.name.into()).collect(), parts, names, ends })
    }

    /// Whether the words of a table begin where the text does, and not its edge: so it is in texts for Word before 2013.
    pub fn out(&self) -> bool {
        let mut reader = Reader::new(self.settings.as_bytes());
        while let Some(event) = reader.next() { if let Event::Start(tag) = event { if tag.name == b"w:compatSetting" && said(&tag, "name") == Some("compatibilityMode") { return said(&tag, "val").and_then(|mode| mode.trim().parse::<u32>().ok()).is_none_or(|mode| mode < 15); } } }
        true
    }
    /// Whether changes are to be recorded.
    pub fn recording(&self) -> bool {
        let mut reader = Reader::new(self.settings.as_bytes());
        while let Some(event) = reader.next() { if let Event::Start(tag) = event { if tag.name == b"w:trackRevisions" { return !matches!(owned(&tag, "val").as_str(), "0" | "false" | "off"); } } }
        false
    }
    /// How far tabs go that no stop is said for (17.15.1.25).
    pub fn step(&self) -> u16 {
        let mut reader = Reader::new(self.settings.as_bytes());
        while let Some(event) = reader.next() { if let Event::Start(tag) = event { if tag.name == b"w:defaultTabStop" { return said(&tag, "val").and_then(|n| n.trim().parse::<f32>().ok()).map(|n| super::looks::tenths(n) as u16).filter(|step| STEP.contains(step)).unwrap_or(HALF); } } }
        HALF
    }
    /// Whether pages of even numbers have heads and feet of their own.
    pub fn even(&self) -> bool { even(&self.settings) }
    /// The settings that say so, or that they are not, how far tabs go, and whether even pages have their own heads and feet;
    /// none if the file says that already, or has some that cannot be read.
    pub fn told(&self, recording: bool, step: u16, even: bool) -> Option<String> {
        let (turned, stepped, paired) = (recording != self.recording(), step != self.step(), even != self.even());
        if !(turned || stepped || paired) || self.settings.is_empty() && !self.names.settings.is_empty() { return None; }
        let mut all = if first(&self.settings).is_none_or(|root| root.empty) { format!("<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n<w:settings xmlns:w=\"{}\"></w:settings>", spaces(self.strict)[0].1) } else { self.settings.clone() };
        if turned { all = setting(all, b"trackRevisions", if recording { "<w:trackRevisions/>" } else { "" })?; }
        if stepped { all = setting(all, b"defaultTabStop", &format!("<w:defaultTabStop w:val=\"{}\"/>", super::looks::in_twips(step as i16)))?; }
        if paired { all = setting(all, b"evenAndOddHeaders", if even { "<w:evenAndOddHeaders/>" } else { "" })?; }
        Some(all)
    }

    /// What they say of the text.
    pub fn around(&self) -> Around {
        let of = |nth: usize, name: &str| relations(&self.relations[nth], name);
        Around { seen: false, series: None, refers: None, out: self.out(), styles: Styles::read(&self.styles, &self.letters), numbers: numbering::read(&self.numbering), relations: (0..self.names.count()).map(|nth| of(nth, self.names.text(nth))).collect(), comments: super::remarks::names(&self.remarks), blank: self.ends.headed.shown.each_ref().map(|one| *one == Shown::Blank), others: self.ends.headed.others.iter().map(|other| other.1).collect(), left: self.ends.left }
    }
}

/// The head or the foot that a relation leads to.
fn headed(leads: &Relations, id: &str) -> Option<String> { leads.get(id).filter(|one| !one.outside && matches!(one.kind.as_str(), "header" | "footer")).map(|one| one.to.clone()) }
fn even(settings: &str) -> bool {
    let mut reader = Reader::new(settings.as_bytes());
    while let Some(event) = reader.next() { if let Event::Start(tag) = event { if tag.name == b"w:evenAndOddHeaders" { return super::styles::on(&tag); } } }
    false
}

// The settings with one of them said so, or not at all.
fn setting(old: String, name: &[u8], whole: &str) -> Option<String> {
    let old = sifted(&old, name, |_, _| Some(String::new()));
    if whole.is_empty() { return Some(old); }
    // It stands after all of these.
    let before = BEFORE.iter().position(|other| *other == name).map_or(&BEFORE[..], |nth| &BEFORE[..nth]);
    let mut reader = Reader::new(old.as_bytes());
    let (mut at, mut deep) = (None, 0usize);
    while let Some(event) = reader.next() {
        match event {
            Event::Start(tag) if tag.empty => if deep == 1 && before.contains(&local(tag.name)) { at = Some(reader.at()); },
            Event::Start(_) => { deep += 1; if deep == 1 { at = Some(reader.at()); } }
            Event::End(name) => { deep = deep.saturating_sub(1); if deep == 1 && before.contains(&local(name)) { at = Some(reader.at()); } }
            _ => {}
        }
    }
    at.map(|at| [&old[..at], whole, &old[at..]].concat())
}

/// How far tabs go in a file that does not say it: half an inch.
const HALF: u16 = 127;
/// The settings that stand before that of the heads of even pages, with those of recorded changes and of the way of tabs among
/// them (ECMA-376-1, 17.15.1.78 CT_Settings).
const BEFORE: [&[u8]; 47] = [
    b"writeProtection", b"view", b"zoom", b"removePersonalInformation", b"removeDateAndTime", b"doNotDisplayPageBoundaries", b"displayBackgroundShape", b"printPostScriptOverText", b"printFractionalCharacterWidth",
    b"printFormsData", b"embedTrueTypeFonts", b"embedSystemFonts", b"saveSubsetFonts", b"saveFormsData", b"mirrorMargins", b"alignBordersAndEdges", b"bordersDoNotSurroundHeader", b"bordersDoNotSurroundFooter",
    b"gutterAtTop", b"hideSpellingErrors", b"hideGrammaticalErrors", b"activeWritingStyle", b"proofState", b"formsDesign", b"attachedTemplate", b"linkStyles", b"stylePaneFormatFilter", b"stylePaneSortMethod",
    b"documentType", b"mailMerge", b"revisionView", b"trackRevisions", b"doNotTrackMoves", b"doNotTrackFormatting", b"documentProtection", b"autoFormatOverride", b"styleLockTheme", b"styleLockQFSet",
    b"defaultTabStop", b"autoHyphenation", b"consecutiveHyphenLimit", b"hyphenationZone", b"doNotHyphenateCaps", b"showEnvelope", b"summaryLength", b"clickAndTypeStyle", b"defaultTableStyle",
];

const KINDS: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships/";
const STRICT: &str = "http://purl.oclc.org/ooxml/officeDocument/relationships/";

/// Where the text and its notes lead to, with what was added.
#[derive(Clone, Default)]
pub struct Leads { pub all: Vec<Relations>, pub new: Vec<Vec<(String, Relation)>>, strict: bool }

impl Leads {
    pub fn new(all: &[Relations], strict: bool) -> Leads { Leads { all: all.into(), new: alloc::vec![Vec::new(); all.len()], strict } }
    /// The name of a relation of a part that leads there.
    pub fn to(&mut self, part: usize, kind: &str, to: &str, outside: bool) -> String { let of = format!("{}{kind}", if self.strict { STRICT } else { KINDS }); self.lead(part, Relation { kind: kind.into(), of, to: to.into(), outside }) }
    fn lead(&mut self, part: usize, relation: Relation) -> String {
        if let Some((name, _)) = self.new[part].iter().find(|(_, other)| *other == relation) { return name.clone(); }
        if let Some((name, _)) = self.all[part].iter().find(|(_, other)| (&other.kind, &other.to, other.outside) == (&relation.kind, &relation.to, relation.outside)) { return name.clone(); }
        let name = (self.new[part].len() + 1..).map(|nth| format!("rIdW{nth}")).find(|name| !self.all[part].contains_key(name)).unwrap_or_default();
        self.all[part].insert(name.clone(), relation.clone());
        self.new[part].push((name.clone(), relation));
        name
    }
    /// Something of one part as another one has it: with the names its relations have there.
    pub fn moved(&mut self, file: &str, from: usize, to: usize) -> String {
        let (mut out, mut left) = (String::with_capacity(file.len()), file);
        while let Some(at) = left.find(" r:") {
            let Some(quote) = left[at..].find('"').map(|quote| at + quote + 1) else { break };
            let end = left[quote..].find('"').map_or(left.len(), |end| quote + end);
            out.push_str(&left[..quote]);
            match self.all[from].get(&left[quote..end]).cloned() { Some(relation) => { let name = self.lead(to, relation); out.push_str(&name); } None => out.push_str(&left[quote..end]) }
            left = &left[end..];
        }
        out.push_str(left);
        out
    }
}

// The address of a relation that leads out of the file, as a person says it: what a chart was made from has no address.
fn leading<'a>(tag: &Tag<'a>) -> Option<&'a [u8]> {
    let outside = local(tag.name) == b"Relationship" && said(tag, "TargetMode").is_some_and(|mode| mode.eq_ignore_ascii_case("External"));
    let named = |wanted: &[u8]| tag.attributes().find(|(name, _)| *name == wanted).map(|(_, value)| value);
    named(b"Target").filter(|_| outside && [&b"/hyperlink"[..], b"/image", b"/subDocument", b"/frame"].iter().any(|kind| named(b"Type").is_some_and(|of| of.ends_with(kind))))
}

/// More elements at the end of a list of them. `more` gets what stands before the names of that list.
fn longer(old: &str, more: impl Fn(&str) -> String) -> String {
    let Some(root) = first(old) else { return old.into() };
    let name = String::from_utf8_lossy(root.name).into_owned();
    let more = more(name.rsplit_once(':').map_or("", |(space, _)| &name[..space.len() + 1]));
    added(old, &name, "", &more)
}
/// A list without the elements that are to go, and with others as they are to be: `None` leaves one as it is.
pub fn sifted(old: &str, element: &[u8], mut say: impl FnMut(&mind::xml::Tag, &str) -> Option<String>) -> String {
    let (mut out, mut from, mut reader) = (String::with_capacity(old.len()), 0, Reader::new(old.as_bytes()));
    while let Some(event) = reader.next() {
        let Event::Start(tag) = event else { continue };
        if local(tag.name) != element { continue; }
        let begins = reader.start;
        if !tag.empty { past(&mut reader, tag.name); }
        let Some(other) = say(&tag, &old[begins..reader.at()]) else { continue };
        out.push_str(&old[from..begins]);
        out.push_str(&other);
        from = reader.at();
    }
    out.push_str(&old[from..]);
    out
}

const MAIN: &str = "application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml";

/// What the file says of itself: what was counted in the text is no longer so, and who wrote it is another one.
fn app(old: &str) -> String {
    let mut out = old.to_string();
    for name in ["Pages", "Words", "Characters", "CharactersWithSpaces", "Lines", "Paragraphs", "AppVersion", "Application"] { out = sifted(&out, name.as_bytes(), |_, _| Some(String::new())); }
    longer(&out, |space| format!("<{space}Application>{GENERATOR}</{space}Application>"))
}
fn core(old: &str, when: Option<((u32, u32, u32), u32)>, new: bool) -> String {
    let mut out = sifted(old, b"lastModifiedBy", |_, _| Some(String::new()));
    let Some(((year, month, day), second)) = when.filter(|_| out.contains("xmlns:dcterms=") && out.contains("xmlns:xsi=")) else { return out };
    let when = format!("{year:04}-{month:02}-{day:02}T{:02}:{:02}:{:02}Z", second / 3600, second / 60 % 60, second % 60);
    out = sifted(&out, b"modified", |_, _| Some(String::new()));
    let said = |name: &str| format!("<dcterms:{name} xsi:type=\"dcterms:W3CDTF\">{when}</dcterms:{name}>");
    longer(&out, |_| [if new { said("created") } else { String::new() }, said("modified")].concat())
}

/// What the ends of names say of the parts.
fn ends(types: &str) -> BTreeMap<String, String> {
    let (mut all, mut reader) = (BTreeMap::new(), Reader::new(types.as_bytes()));
    while let Some(event) = reader.next() { if let Event::Start(tag) = event { if local(tag.name) == b"Default" { all.insert(owned(&tag, "Extension").to_ascii_lowercase(), owned(&tag, "ContentType")); } } }
    all
}

/// The archive: `old` with another text, or a new one. `settings`: empty if they are as they were; `more`: the pictures it gets.
#[allow(clippy::too_many_arguments)]
pub fn packed(old: Option<&Files>, texts: &Texts, content: &str, parts: &Stretches, styles: &str, numbering: &str, settings: &str, remarks: &Parts, leads: &Leads, more: &[Part], gone_ends: Vec<(String, String)>, home: &Home, when: Option<((u32, u32, u32), u32)>) -> Result<Vec<u8>, &'static str> {
    let of = |name: &str, blank: &str| -> Result<String, &'static str> { match old { Some(old) => part(old, name), None => Ok(blank.into()) } };
    let folder = texts.names.main.rsplit_once('/').map_or(String::new(), |(folder, _)| format!("{folder}/"));
    // The names of parts the file has not yet.
    let mut names = texts.names.clone();
    let mut new: Vec<(&str, String)> = Vec::new();
    let mut give = |name: &mut String, kind: &'static str, there: bool| if name.is_empty() && there { *name = core::iter::once(format!("{folder}{kind}.xml")).chain((2..).map(|nth| format!("{folder}{kind}{nth}.xml"))).find(|name| !texts.all.contains(name)).unwrap_or_default(); new.push((kind, name.clone())); };
    give(&mut names.styles, "styles", !styles.is_empty());
    give(&mut names.numbering, "numbering", !numbering.is_empty());
    give(&mut names.settings, "settings", !settings.is_empty());
    give(&mut names.notes[0], "footnotes", !parts[1].is_empty());
    give(&mut names.notes[1], "endnotes", !parts[2].is_empty());
    give(&mut names.remarks[0], "comments", !remarks.comments.is_empty());
    give(&mut names.remarks[1], "commentsExtended", !remarks.extended.is_empty());
    // Programs, a picture of the old text, and who signed that do not go along.
    let root = of("_rels/.rels", blank::ROOT)?;
    let mut gone: BTreeSet<String> = texts.all.iter().filter(|name| program(name) || name.rsplit('/').next().is_some_and(|last| last.strip_suffix(".rels").is_some_and(program)) || name.starts_with("_xmlsignatures/")).cloned().collect();
    gone.extend(relations(&root, "").into_values().filter(|one| one.kind == "thumbnail").map(|one| one.to));
    let clean = |old: &str, from: &str| { let known = relations(old, from); sifted(old, b"Relationship", |tag, _| known.get(&owned(tag, "Id")).filter(|one| !one.outside && (gone.contains(&one.to) || one.kind == "origin")).map(|_| String::new())) };
    let kinds = if texts.strict { STRICT } else { KINDS };
    let mut related_ones: Vec<(String, String)> = Vec::new();
    for nth in 0..names.count() {
        let name = names.text(nth);
        if name.is_empty() || nth > 2 && parts[nth].is_empty() { continue; }
        let mut more: Vec<(String, Relation)> = leads.new[nth].clone();
        if nth == 0 { for (kind, name) in &new { more.push((format!("rIdP{kind}"), Relation { kind: (*kind).into(), of: if *kind == "commentsExtended" { "http://schemas.microsoft.com/office/2011/relationships/commentsExtended".into() } else { format!("{kinds}{kind}") }, to: name.clone(), outside: false })); } }
        if more.is_empty() && texts.relations[nth].is_empty() { continue; }
        let was = if texts.relations[nth].is_empty() { blank::NONE } else { &texts.relations[nth] };
        let xml = longer(&clean(was, name), |space| more.iter().map(|(id, one)| format!("<{space}Relationship Id=\"{}\" Type=\"{}\" Target=\"{}{}\"{}/>", escaped(id), escaped(&one.of), if one.outside { "" } else { "/" }, escaped(&one.to), if one.outside { " TargetMode=\"External\"" } else { "" })).collect());
        related_ones.push((related(name), xml));
    }
    // In another directory they lead from there, and so do those of the parts that stay as they are.
    if home.ways.is_some() {
        if let Some(old) = old { for name in texts.all.iter().filter(|name| name.contains("/_rels/") && !gone.contains(*name) && !related_ones.iter().any(|(other, _)| other == *name)).collect::<Vec<_>>() { related_ones.push((name.clone(), part(old, name)?)); } }
        for (_, xml) in &mut related_ones { if let Some(other) = readdressed(xml, leading, |to| home.way(to)) { *xml = other; } }
    }
    let main = format!("/{}", names.main);
    let types = of("[Content_Types].xml", blank::TYPES)?;
    // A template, or a text with programs, becomes a plain one.
    let mut known = false;
    let types = sifted(&types, b"Override", |tag, _| {
        let name = owned(tag, "PartName");
        if gone.contains(name.trim_start_matches('/')) { return Some(String::new()); }
        if !name.eq_ignore_ascii_case(&main) { return None; }
        if known { return Some(String::new()); }
        known = owned(tag, "ContentType") == MAIN;
        if known { None } else { Some(String::new()) }
    });
    // What a name's end says holds for all parts of such a name.
    let ends = ends(&types);
    let types = longer(&types, |space| {
        let mut out = if known { String::new() } else { format!("<{space}Override PartName=\"{}\" ContentType=\"{MAIN}\"/>", escaped(&main)) };
        let heads = (0..6).filter(|nth| !parts[3 + nth].is_empty() && !texts.all.contains(&names.ends[*nth])).map(|nth| (if nth % 2 == 0 { "header" } else { "footer" }, &names.ends[nth]));
        for (kind, name) in new.iter().map(|(kind, name)| (*kind, name)).chain(heads) { out += &format!("<{space}Override PartName=\"/{}\" ContentType=\"application/vnd.openxmlformats-officedocument.wordprocessingml.{kind}+xml\"/>", escaped(name)); }
        let mut said = BTreeSet::new();
        for part in more {
            match ends.get(part.kind.end) {
                Some(media) if media != part.kind.media => out += &format!("<{space}Override PartName=\"/{}\" ContentType=\"{}\"/>", escaped(&part.name), part.kind.media),
                None if said.insert(part.kind.end) => out += &format!("<{space}Default Extension=\"{}\" ContentType=\"{}\"/>", part.kind.end, part.kind.media),
                _ => {}
            }
        }
        out
    });
    let root = clean(&root, "");
    let about = relations(&root, "");
    let found = |kind: &str| about.values().find(|one| one.kind == kind).map(|one| one.to.clone());
    let mut texts_there: Vec<(String, String)> = alloc::vec![("[Content_Types].xml".into(), types), ("_rels/.rels".into(), root)];
    if let Some(name) = found("core-properties") { let text = core(&of(&name, blank::CORE)?, when, old.is_none()); texts_there.push((name, text)); }
    if let Some(name) = found("extended-properties") { let text = app(&of(&name, blank::APP).unwrap_or_else(|_| blank::APP.into())); texts_there.push((name, text)); }
    texts_there.extend(related_ones);
    texts_there.extend(gone_ends);
    let mut out = Archive::new(when);
    let mut met: BTreeSet<String> = gone;
    let long = [(&names.styles, styles), (&names.numbering, numbering), (&names.settings, settings)].into_iter().chain((0..names.count()).map(|nth| (names.text(nth), &content[parts[nth].clone()]))).chain([(&names.remarks[0], remarks.comments.as_str()), (&names.remarks[1], remarks.extended.as_str()), (&names.remarks[2], remarks.ids.as_str()), (&names.remarks[3], remarks.extensible.as_str())]);
    for (name, text) in texts_there.iter().map(|(name, text)| (name, text.as_str())).chain(long) {
        if name.is_empty() || text.is_empty() || !met.insert(name.clone()) { continue; }
        out.file(name, true);
        out.write(text.as_bytes());
    }
    for part in more { met.insert(part.name.clone()); out.file(&part.name, part.packed()); out.write(&part.bytes); }
    if let Some(old) = old {
        for entry in old.archive.entries() {
            if entry.is_dir() || !met.insert(entry.name.into()) { continue; }
            // What was not packed there is no smaller for it.
            out.file(entry.name, entry.method != 0);
            old.archive.read(&entry, &mut |piece| { out.write(piece); true }).map_err(|_| "a part of the file is damaged")?;
        }
    }
    Ok(out.finish())
}
