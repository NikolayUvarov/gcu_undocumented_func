//! What is kept of each text that was read (266-APP-0274): the place, the marks, and how it is shown, as JSON in the
//! program's own directory. A text is known by its contents, so that a new name or place loses nothing. No system calls:
//! tested on the host by tests/read_host.rs.
use crate::book::Place;
use crate::charset::Charset;
use alloc::string::String;
use alloc::vec::Vec;
use core::fmt::Write;
use mind::json::{Malformed, Reader};
use mind::sha256::digest;

/// Texts kept, and marks of one, at most.
pub const TEXTS: usize = 200;
pub const MARKS: usize = 200;
/// The bytes of a text's start and end it is known by, with its size.
const KNOWN_BY: usize = 64 * 1024;
/// A string of the file, at most.
const STRING: usize = 1024;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Mark { pub place: Place, /** The first words there. */ pub words: String }

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Kept {
    pub path: String,
    /// Its title and author, of a book that says them.
    pub name: String,
    /// The encoding when it was chosen by hand.
    pub charset: Option<Charset>,
    /// Lines as they are in the file.
    pub as_is: bool,
    pub place: Place,
    /// How large the pages of a PDF file were shown, and by how many quarters they were turned (266-APP-0331).
    pub zoom: String,
    pub turn: u8,
    /// The text of its pages was read set anew (266-APP-0332).
    pub anew: bool,
    pub thousandths: usize,
    /// When it was last read, in seconds; later than all others when there is no clock.
    pub seen: u64,
    pub marks: Vec<Mark>,
}

/// The name of the file a text's record is kept in.
pub fn name(bytes: &[u8]) -> String {
    let (start, end) = (&bytes[..bytes.len().min(KNOWN_BY)], &bytes[bytes.len().saturating_sub(KNOWN_BY)..]);
    let mut known = Vec::with_capacity(start.len() + end.len() + 8);
    known.extend_from_slice(&(bytes.len() as u64).to_le_bytes());
    known.extend_from_slice(start);
    known.extend_from_slice(end);
    let mut name = String::new();
    for byte in &digest(&known)[..8] { let _ = write!(name, "{:02x}", byte); }
    name.push_str(".json");
    name
}

fn quoted(out: &mut String, text: &str) {
    out.push('"');
    for ch in text.chars() {
        match ch {
            '"' | '\\' => { out.push('\\'); out.push(ch); }
            _ if (ch as u32) < 0x20 => { let _ = write!(out, "\\u{:04x}", ch as u32); }
            _ => out.push(ch),
        }
    }
    out.push('"');
}

impl Kept {
    pub fn text(&self) -> String {
        let mut out = String::from("{\"path\":");
        quoted(&mut out, &self.path);
        if !self.name.is_empty() { out.push_str(",\"name\":"); quoted(&mut out, &self.name); }
        let _ = write!(out, ",\"chapter\":{},\"at\":{},\"thousandths\":{},\"seen\":{},\"as_is\":{}", self.place.chapter, self.place.at, self.thousandths, self.seen, self.as_is as u8);
        if let Some(charset) = self.charset { out.push_str(",\"charset\":"); quoted(&mut out, charset.name()); }
        if !self.zoom.is_empty() { out.push_str(",\"zoom\":"); quoted(&mut out, &self.zoom); let _ = write!(out, ",\"turn\":{},\"anew\":{}", self.turn, self.anew as u8); }
        out.push_str(",\"marks\":[");
        for (i, mark) in self.marks.iter().enumerate() {
            let _ = write!(out, "{}{{\"chapter\":{},\"at\":{},\"words\":", if i > 0 { "," } else { "" }, mark.place.chapter, mark.place.at);
            quoted(&mut out, &mark.words);
            out.push('}');
        }
        out.push_str("]}\n");
        out
    }

    /// A record read back; members it does not know are passed over.
    pub fn read(text: &[u8]) -> Result<Self, Malformed> {
        let (mut reader, mut kept, mut string) = (Reader::new(text)?, Kept::default(), [0u8; STRING]);
        let owned = |bytes: &[u8]| String::from_utf8_lossy(bytes).into_owned();
        let mut key = [0u8; 32];
        reader.object()?;
        while let Some(member) = reader.key(&mut key)? {
            match member {
                b"path" => kept.path = owned(reader.string(&mut string)?),
                b"name" => kept.name = owned(reader.string(&mut string)?),
                b"chapter" => kept.place.chapter = reader.integer()? as usize,
                b"at" => kept.place.at = reader.integer()? as usize,
                b"zoom" => kept.zoom = owned(reader.string(&mut string)?),
                b"turn" => kept.turn = (reader.integer()? % 4) as u8,
                b"anew" => kept.anew = reader.integer()? != 0,
                b"thousandths" => kept.thousandths = (reader.integer()? as usize).min(1000),
                b"seen" => kept.seen = reader.integer()?,
                b"as_is" => kept.as_is = reader.integer()? != 0,
                b"charset" => kept.charset = Charset::named(&owned(reader.string(&mut string)?)),
                b"marks" => {
                    reader.array()?;
                    while reader.item()? {
                        let mut mark = Mark::default();
                        reader.object()?;
                        while let Some(member) = reader.key(&mut key)? {
                            match member {
                                b"chapter" => mark.place.chapter = reader.integer()? as usize,
                                b"at" => mark.place.at = reader.integer()? as usize,
                                b"words" => mark.words = owned(reader.string(&mut string)?),
                                _ => reader.skip()?,
                            }
                        }
                        if kept.marks.len() < MARKS { kept.marks.push(mark); }
                    }
                }
                _ => reader.skip()?,
            }
        }
        reader.end()?;
        Ok(kept)
    }
}
