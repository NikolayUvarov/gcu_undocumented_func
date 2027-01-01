//! The file a document is in (258-APP-0339, 258-APP-0341, 258-APP-0342): what can be opened, in what encoding, and what a file of another
//! kind does not hold. No system calls: tested on the host by tests/write_screen_host.rs.
use crate::contents::Paged;
use crate::doc::*;
use crate::editing::{weight, ROOM};
use crate::pictures::{Album, Load, Part, Pictures, ROOMLESS};
use crate::{blocks, docx, odt, office, web, writing};
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;
use mind::charset::{self, Charset};
use mind::package;

/// The longest text that is opened; an archive, and a web page, which may have its pictures in it, is `office::LIMIT` at most.
pub const LIMIT: usize = 8 << 20;

/// The date and the second of the day that a file is written with.
pub type When = Option<((u32, u32, u32), u32)>;

/// What of a path is the file's name.
pub fn name_of(path: &str) -> &str { path.rsplit(['/', ':']).next().unwrap_or(path) }

fn ends(path: &str, with: &[&str]) -> bool { let path = path.to_ascii_lowercase(); with.iter().any(|end| path.ends_with(end)) }
/// Whether a file is a web page by its name.
pub fn page(path: &str) -> bool { ends(path, &[".html", ".htm", ".xhtml", ".xht", ".shtml"]) }

/// How long a file of that name may be that begins so.
pub fn limit(head: &[u8], path: &str) -> usize { if package::is(head) || page(path) { office::LIMIT } else { LIMIT } }

/// A template, or a document with programs that would not be in it any more, is not written over: what is made of it gets a
/// name of its own. So it is with a web page.
pub fn template(path: &str) -> bool { ends(path, &[".ott", ".dotx", ".dotm", ".docm"]) || page(path) }

/// What the name of a file says of what is in it, for the worker that reads it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Named { /** Its bytes say it. */ #[default] Nothing, Page, Markdown }
impl Named {
    pub fn of(path: &str) -> Self { if page(path) { Named::Page } else if ends(path, &[".md", ".markdown"]) { Named::Markdown } else { Named::Nothing } }
    pub fn from(n: u64) -> Self { match n { 1 => Named::Page, 2 => Named::Markdown, _ => Named::Nothing } }
}

/// How the names of such files end.
pub fn end(format: Format) -> &'static str { match format { Format::Markdown => ".md", Format::Odt => ".odt", Format::Docx => ".docx" } }

/// The kind of file a name asks for; whatever says nothing else is Markdown.
pub fn kind_of(path: &str) -> Result<Format, &'static str> {
    let name = name_of(path).to_ascii_lowercase();
    match name.rfind('.').map_or("", |dot| &name[dot + 1..]) {
        "odt" => Ok(Format::Odt),
        "docx" => Ok(Format::Docx),
        "html" | "htm" | "xhtml" | "xht" | "shtml" => Err("a web page is made with File, A copy as a web page"),
        "ott" | "fodt" | "doc" | "dot" | "docm" | "dotx" | "dotm" | "rtf" | "pdf" | "epub" | "fb2" | "ods" | "odp" | "xlsx" | "pptx" | "zip" => Err("write saves .docx, .odt and .md files"),
        _ => Ok(Format::Markdown),
    }
}

/// The document in a file's bytes, without those of an archive, and the encoding of a text if it was not UTF-8. In the system
/// a worker reads them, which holds the bytes and nothing else.
pub fn read(bytes: &[u8]) -> Result<(Document, Option<Charset>), String> { read_named(bytes, Named::Nothing) }
/// The same, by what its name says.
pub fn read_named(bytes: &[u8], named: Named) -> Result<(Document, Option<Charset>), String> {
    let (document, charset) = document(bytes, named)?;
    if weight(&document.paragraphs) > ROOM { return Err(format!("{} paragraphs are more than it has room for", document.paragraphs.len())); }
    Ok((document, charset))
}
fn document(bytes: &[u8], named: Named) -> Result<(Document, Option<Charset>), String> {
    let page = named == Named::Page || named == Named::Nothing && web::is(bytes);
    let limit = if page { office::LIMIT } else { limit(bytes, "") };
    if bytes.len() > limit { return Err(format!("larger than {} MiB", limit >> 20)); }
    if package::is(bytes) {
        let files = package::Files::open(bytes, office::LARGEST, "this is an archive that is not whole")?;
        // Each says itself what it is.
        let read = if files.has("content.xml") { odt::read(bytes) } else if files.has("[Content_Types].xml") { docx::read(bytes) } else { Err("this is an archive and no .odt or .docx file") };
        return Ok((read?, None));
    }
    if bytes.starts_with(&[0xD0, 0xCF, 0x11, 0xE0]) {
        // A .docx file with a password is within a file like the old ones, under this name.
        let locked = bytes.windows(32).any(|part| part.iter().step_by(2).eq(b"EncryptedPackage") && part.iter().skip(1).step_by(2).all(|&b| b == 0));
        return Err(String::from(if locked { "the file is locked with a password" } else { "this is an old Word file, .doc: `read` shows those" }));
    }
    if bytes.starts_with(b"{\\rtf") { return Err(String::from("this is an .rtf file, which write does not read")); }
    if bytes.starts_with(b"%PDF") { return Err(String::from("this is a PDF file: `read` shows those")); }
    if page {
        let (text, charset) = web::text(bytes);
        if text.contains('\0') { return Err(String::from("this is not a text: it has zero bytes")); }
        return Ok((web::read(&text)?, charset));
    }
    if let Some((charset, _, text)) = charset::other(bytes) { return Ok((blocks::read(&text)?, Some(charset))); }
    let bytes = bytes.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(bytes);
    let text = core::str::from_utf8(bytes).map_err(|error| format!("this is not a text: byte {} is no part of one", error.valid_up_to() + 1))?;
    if text.contains('\0') { return Err(String::from("this is not a text: it has zero bytes")); }
    Ok((blocks::read(text)?, None))
}

/// What is said of a file once it is open.
pub fn told(document: &Document, charset: Option<Charset>) -> String {
    let changes = match crate::changes::stretches(document).len() { 0 => None, 1 => Some(String::from("A change was recorded in it: Alt+G shows it")), count => Some(format!("{count} changes were recorded in it: Alt+G goes to the first")) };
    let beside = (!document.source.beside.is_empty()).then(|| in_words(&document.source.beside).join(", "));
    let read = match charset {
        _ if document.source.page => Some(format!("A web page{}, which stays as it is: F4 saves a document{}", charset.map_or(String::new(), |charset| format!(" in {}", charset.name())), beside.map_or(String::new(), |beside| format!(". Not in it: {beside}")))),
        Some(charset) => Some(format!("Read as {}; it is saved in UTF-8", charset.name())),
        None => beside.map(|beside| format!("Kept, not shown: {beside}")),
    };
    let recording = document.recording.then(|| String::from("What you do is recorded as changes"));
    [changes, recording, read].into_iter().flatten().collect::<Vec<_>>().join(". ")
}
pub fn in_words(left: &Left) -> Vec<String> { left.iter().map(|(what, count)| if *count > 1 { format!("{what} ({count})") } else { what.clone() }).collect() }

/// A document as a file of one kind.
#[derive(Default)]
pub struct Written { pub bytes: Vec<u8>, /** What the file has not of it. */ pub left: Left, /** The first paragraph that would be read otherwise. */ pub lost: Option<usize>, /** The pictures it has in it that its document came without. */ pub album: Album, /** How many stay beside it. */ pub outside: usize, /** Pictures that get files beside it. */ pub beside: Vec<Part> }

/// `load`: gives the pictures beside the document; `pages`: on which page each heading is.
pub fn written(document: &Document, format: Format, when: When, load: Load, pages: Paged) -> Result<Written, &'static str> {
    room(document)?;
    match format {
        Format::Odt | Format::Docx => {
            let office::Written { bytes, mut left, lost, album, outside, gone } = if format == Format::Odt { odt::write(document, when, load, pages)? } else { docx::write(document, when, load, pages)? };
            // What came out of another file that is not at hand.
            if document.source.format != format { left.extend(unsaid(document)); }
            if gone > 0 { left.push((String::from(GONE), gone)); }
            Ok(Written { bytes, left, lost, album, outside, ..Written::default() })
        }
        Format::Markdown => Ok(marked(document, Pictures::without(inside(document)))),
    }
}

/// A document as a Markdown text, with its pictures where they are then ([`Pictures::beside`]).
pub fn marked(document: &Document, pictures: Pictures) -> Written {
    let Pictures { names, parts: beside, album, lost: gone, .. } = pictures;
    let mut other = None;
    if !names.is_empty() {
        let mut led = document.clone();
        for paragraph in &mut led.paragraphs { if paragraph.rich.runs.iter().any(|run| names.contains_key(&run.look.object)) { paragraph.origin = None; } }
        for (id, name) in names { if let Some(Thing::Image { from, .. }) = led.things.get_mut(id as usize - 1) { *from = name; } }
        other = Some(led);
    }
    let writing::Written { text, lost } = writing::write(other.as_ref().unwrap_or(document));
    // What has no words there is gone, and the numbers after it are others.
    let lost = lost.map(|nth| document.paragraphs.iter().enumerate().filter(|(_, p)| !document.unsaid(p)).nth(nth).map_or(0, |(nth, _)| nth));
    let mut left = unsaid(document);
    if gone > 0 { left.push((String::from(GONE), gone)); }
    if text.len() > LIMIT { leave(&mut left, office::LONG); }
    Written { bytes: text.into_bytes(), left, lost, album, beside, ..Written::default() }
}
const GONE: &str = "pictures that are inside of the document";

// It is written, and read again to be compared, only where there is the memory for all of that: a program that runs out of it
// ends, and the document with it.
pub fn room(document: &Document) -> Result<(), &'static str> {
    let need = 3 * weight(&document.paragraphs) + 2 * document.source.text.len();
    Vec::<u8>::new().try_reserve_exact(need).map_err(|_| ROOMLESS)
}

// How many pictures shown are in the file the document came from.
fn inside(document: &Document) -> usize {
    if document.source.package.is_empty() { return 0; }
    let Ok(files) = package::Files::open(&document.source.package, office::LARGEST, "") else { return 0 };
    document.paragraphs.iter().flat_map(|p| &p.rich.runs).filter(|run| matches!(document.get(run.look.object), Some(Thing::Image { from, .. }) if files.has(from))).count()
}

/// What another kind of file has not of a document.
fn unsaid(document: &Document) -> Left {
    let format = document.source.format;
    let mut left = if format != Format::Markdown { document.source.beside.clone() } else { Left::new() };
    for run in document.paragraphs.iter().flat_map(|p| &p.rich.runs) {
        let what = match document.get(run.look.object) {
            Some(Thing::Kept(kept)) => match named(kept, format) { Some(what) => what, None => continue },
            _ => continue,
        };
        leave(&mut left, what);
    }
    if !docx::ends::known(document).alike() { leave(&mut left, "heads and feet of pages, which other sections have"); }
    if format != Format::Markdown {
        let count = crate::usual::plainer(&document.styles, &mut document.paragraphs.clone());
        if count > 0 { left.push(("room, lines and indents of paragraphs in lists, tables and notes".into(), count)); }
    }
    left
}

// What a thing kept out of another file is called; none if nothing is to be said of it.
fn named(kept: &Kept, format: Format) -> Option<&'static str> {
    Some(match &*kept.what {
        // Changes are told of already; places, and an end of a comment that there is not, say nothing.
        "change" | "place" | "comment" | "end of the section" | "end of the control" => return None,
        // Its words stand in the text.
        "control" if format == Format::Docx => "controls, whose words stay",
        "page break" | "column break" => "breaks of pages and columns within a paragraph",
        "sign" => "signs of fonts of their own", "words with their reading" => "readings over words", "hidden words" => "hidden words", "note" => "notes within notes",
        "field" => "fields, which become their words",
        "section" if format == Format::Docx && docx::parts::plain(&kept.file) => return None,
        "section" => "sections, whose paragraphs stay",
        "frame" => "frames", "shape" | "shapes" => "shapes", "control" => "controls", "formula" => "formulas", "chart" => "charts", "sheet" => "sheets", "object" => "objects",
        "contents" => "a table of contents", "index" => "an index", "bibliography" => "a bibliography", "table" => "tables without cells",
        _ => "things without a name here",
    })
}

/// What of a thing kept is not seen where it is drawn, if it is; its words are in the text, if they are of it.
pub fn unseen(kept: &Kept, format: Format) -> Option<&'static str> {
    if kept.stands == Stands::Words || kept.drawn.as_ref().is_some_and(|figure| figure.whole) { None } else { named(kept, format) }
}

/// What of a document its pages have not.
pub fn unshown(document: &Document) -> Left {
    let mut left = if document.source.format != Format::Markdown { document.source.beside.clone() } else { Left::new() };
    for paragraph in &document.paragraphs {
        let text = paragraph.text().trim();
        if paragraph.kind == Kind::Html && !(text.starts_with("<!--") && text.ends_with("-->")) { leave(&mut left, "blocks of HTML"); }
        for run in &paragraph.rich.runs {
            let what = match document.get(run.look.object) {
                Some(Thing::Tag(tag)) if does(tag).is_none() && !tag.starts_with("<!--") => "tags of HTML",
                // Pages and columns end where these are.
                Some(Thing::Kept(kept)) if matches!(&*kept.what, "page break" | "column break") && !paragraph.within.iter().any(Frame::cages) => continue,
                Some(Thing::Kept(kept)) if kept.what == "section" && document.source.format == Format::Docx && docx::parts::shown(&kept.file) => continue,
                Some(Thing::Kept(kept)) => match unseen(kept, document.source.format) { Some(what) => what, None => continue },
                _ => continue,
            };
            leave(&mut left, what);
        }
    }
    left
}
