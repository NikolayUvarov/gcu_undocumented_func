//! The document editor `write` (issues/258-wysiwyg-document-editor.md): a document and its files (258-APP-0338).
//! Everything but the program's main builds on the host and is tested there (tests/write_host.rs).
#![no_std]
extern crate alloc;

pub mod attributes;
pub mod blocks;
pub mod doc;
pub mod hypertext;
pub mod inline;
pub mod layers;
pub mod settled;
pub mod writing;
