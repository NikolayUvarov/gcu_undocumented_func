//! The file a document is in (258-APP-0339): what can be opened, and in what encoding. No system calls: tested on the host by
//! tests/write_screen_host.rs.
use crate::blocks;
use crate::doc::Document;
use crate::editing::{weight, ROOM};
use alloc::format;
use alloc::string::String;
use mind::charset::{self, Charset};

/// The longest file that is opened.
pub const LIMIT: usize = 8 << 20;

/// What of a path is the file's name.
pub fn name_of(path: &str) -> &str { path.rsplit(['/', ':']).next().unwrap_or(path) }

/// The document in a file's bytes, and the encoding they were in if it was not UTF-8.
pub fn read(bytes: &[u8]) -> Result<(Document, Option<Charset>), String> {
    let (document, charset) = document(bytes)?;
    if weight(&document.paragraphs) > ROOM { return Err(format!("{} paragraphs are more than it has room for", document.paragraphs.len())); }
    Ok((document, charset))
}
fn document(bytes: &[u8]) -> Result<(Document, Option<Charset>), String> {
    if bytes.starts_with(b"PK\x03\x04") { return Err(String::from("this is an archive, as .docx, .odt and .epub files are: `read` shows those")); }
    if bytes.starts_with(b"%PDF") { return Err(String::from("this is a PDF file: `read` shows those")); }
    if let Some((charset, _, text)) = charset::other(bytes) { return Ok((blocks::read(&text)?, Some(charset))); }
    let bytes = bytes.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(bytes);
    let text = core::str::from_utf8(bytes).map_err(|error| format!("this is not a text: byte {} is no part of one", error.valid_up_to() + 1))?;
    if text.contains('\0') { return Err(String::from("this is not a text: it has zero bytes")); }
    Ok((blocks::read(text)?, None))
}
