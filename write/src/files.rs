//! The file a document is in (258-APP-0339, 258-APP-0341): what can be opened, in what encoding, and what a file of another
//! kind does not hold. No system calls: tested on the host by tests/write_screen_host.rs.
use crate::doc::*;
use crate::editing::{weight, ROOM};
use crate::{blocks, odt, writing};
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;
use mind::charset::{self, Charset};
use mind::package;

/// The longest text that is opened; an archive is `odt::LIMIT` at most.
pub const LIMIT: usize = 8 << 20;

/// The date and the second of the day that a file is written with.
pub type When = Option<((u32, u32, u32), u32)>;

/// What of a path is the file's name.
pub fn name_of(path: &str) -> &str { path.rsplit(['/', ':']).next().unwrap_or(path) }

/// How long a file may be that begins so.
pub fn limit(head: &[u8]) -> usize { if package::is(head) { odt::LIMIT } else { LIMIT } }

/// A template is not written over: what is made of it gets a name of its own.
pub fn template(path: &str) -> bool { path.to_ascii_lowercase().ends_with(".ott") }

/// The kind of file a name asks for; whatever says nothing else is Markdown.
pub fn kind_of(path: &str) -> Result<Format, &'static str> {
    let name = name_of(path).to_ascii_lowercase();
    match name.rfind('.').map_or("", |dot| &name[dot + 1..]) {
        "odt" => Ok(Format::Odt),
        "html" | "htm" | "xhtml" => Err("a web page is made with File, A copy as a web page"),
        "ott" | "fodt" | "doc" | "docx" | "docm" | "dotx" | "rtf" | "pdf" | "epub" | "fb2" | "ods" | "odp" | "xlsx" | "pptx" | "zip" => Err("write saves .md and .odt files"),
        _ => Ok(Format::Markdown),
    }
}

/// The document in a file's bytes, without those of an archive, and the encoding of a text if it was not UTF-8. In the system
/// a worker reads them, which holds the bytes and nothing else.
pub fn read(bytes: &[u8]) -> Result<(Document, Option<Charset>), String> {
    let (document, charset) = document(bytes)?;
    if weight(&document.paragraphs) > ROOM { return Err(format!("{} paragraphs are more than it has room for", document.paragraphs.len())); }
    Ok((document, charset))
}
fn document(bytes: &[u8]) -> Result<(Document, Option<Charset>), String> {
    if bytes.len() > limit(bytes) { return Err(format!("larger than {} MiB", limit(bytes) >> 20)); }
    if package::is(bytes) {
        let files = package::Files::open(bytes, odt::LARGEST, "this is an archive that is not whole")?;
        if files.has("word/document.xml") { return Err(String::from("this is a .docx file: `read` shows those")); }
        if !files.has("content.xml") { return Err(String::from("this is an archive and no .odt file")); }
        return Ok((odt::read(bytes)?, None));
    }
    if bytes.starts_with(b"%PDF") { return Err(String::from("this is a PDF file: `read` shows those")); }
    if let Some((charset, _, text)) = charset::other(bytes) { return Ok((blocks::read(&text)?, Some(charset))); }
    let bytes = bytes.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(bytes);
    let text = core::str::from_utf8(bytes).map_err(|error| format!("this is not a text: byte {} is no part of one", error.valid_up_to() + 1))?;
    if text.contains('\0') { return Err(String::from("this is not a text: it has zero bytes")); }
    Ok((blocks::read(text)?, None))
}

/// What is said of a file once it is open.
pub fn told(document: &Document, charset: Option<Charset>) -> String {
    if let Some(charset) = charset { return format!("Read as {}; it is saved in UTF-8", charset.name()); }
    if document.source.beside.is_empty() { return String::new(); }
    format!("Kept, not shown: {}", in_words(&document.source.beside).join(", "))
}
pub fn in_words(left: &Left) -> Vec<String> { left.iter().map(|(what, count)| if *count > 1 { format!("{what} ({count})") } else { what.clone() }).collect() }

/// A document as a file of one kind.
pub struct Written { pub bytes: Vec<u8>, /** What the file has not of it. */ pub left: Left, /** The first paragraph that would be read otherwise. */ pub lost: Option<usize> }

pub fn written(document: &Document, format: Format, when: When) -> Result<Written, &'static str> {
    room(document)?;
    match format {
        Format::Odt => {
            let odt::Written { bytes, mut left, lost } = odt::write(document, when)?;
            // What came out of another file that is not at hand.
            if document.source.format != Format::Odt { left.extend(unsaid(document)); }
            Ok(Written { bytes, left, lost })
        }
        Format::Markdown => {
            let writing::Written { text, lost } = writing::write(document);
            // What has no words there is gone, and the numbers after it are others.
            let lost = lost.map(|nth| document.paragraphs.iter().enumerate().filter(|(_, p)| !document.unsaid(p)).nth(nth).map_or(0, |(nth, _)| nth));
            Ok(Written { bytes: text.into_bytes(), left: unsaid(document), lost })
        }
    }
}

// It is written, and read again to be compared, only where there is the memory for all of that: a program that runs out of it
// ends, and the document with it.
fn room(document: &Document) -> Result<(), &'static str> {
    let need = 3 * weight(&document.paragraphs) + 2 * document.source.text.len();
    Vec::<u8>::new().try_reserve_exact(need).map_err(|_| "there is no memory to write it; end other programs, and try again")
}

/// What Markdown has not of a document out of another file.
fn unsaid(document: &Document) -> Left {
    let ours = document.source.format == Format::Odt;
    let mut left = if ours { document.source.beside.clone() } else { Left::new() };
    let archive = if ours { package::Files::open(&document.source.package, odt::LARGEST, "").ok() } else { None };
    for run in document.paragraphs.iter().flat_map(|p| &p.rich.runs) {
        let what = match document.get(run.look.object) {
            Some(Thing::Image { from, .. }) if archive.as_ref().is_some_and(|files| files.has(from)) => "pictures that are inside of the file",
            Some(Thing::Kept(kept)) => match &*kept.what {
                // Changes are told of already, and places say nothing.
                "change" | "place" | "end of the section" => continue,
                "field" => "fields, which become their words",
                "section" => "sections, whose paragraphs stay",
                "comment" => if kept.stands == Stands::Mark { continue } else { "comments" },
                "frame" => "frames", "shape" | "shapes" => "shapes", "control" => "controls", "formula" => "formulas", "chart" => "charts", "sheet" => "sheets", "object" => "objects",
                "contents" => "a table of contents", "index" => "an index", "bibliography" => "a bibliography", "table" => "tables without cells",
                _ => "things without a name here",
            },
            _ => continue,
        };
        leave(&mut left, what);
    }
    left
}
