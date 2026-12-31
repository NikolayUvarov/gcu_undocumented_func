//! OpenDocument texts, `.odt` (258-APP-0341): read, and written so that what nobody changed stays as the file has it. No system
//! calls: tested on the host by tests/write_odt_host.rs.
mod blank;
pub mod boxes;
mod cells;
pub mod changes;
pub mod captions;
mod contents;
mod ends;
mod layouts;
mod looks;
pub mod package;
mod ranks;
mod reading;
pub mod refers;
pub mod remarks;
mod spread;
mod styles;
mod writing;

pub use reading::read;
pub use writing::write;

use crate::doc::{Document, Format};
use crate::office::{whole, Fitted, Has};

pub const DOCUMENT: &str = "application/vnd.oasis.opendocument.text";

/// An address in the file as one from the directory the file is in: within a package `../` leads there. A part of the package
/// keeps its name.
fn address(href: &str, has: Has) -> alloc::string::String {
    match href.strip_prefix("../") { Some(rest) if !has(rest) => rest.into(), _ => href.into() }
}
/// The way back.
fn placed(to: &str, has: Has) -> alloc::string::String {
    if whole(to) || has(to.trim_start_matches("./")) || to.strip_prefix("../").is_some_and(has) { to.into() } else { alloc::format!("../{to}") }
}

/// A document as such a file can hold it, with no picture in it.
pub fn fitted(document: &Document) -> Fitted { crate::office::fitted(document, Format::Odt) }
