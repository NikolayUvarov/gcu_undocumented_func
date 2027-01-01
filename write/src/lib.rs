//! The document editor `write` (issues-done/258-wysiwyg-document-editor.done): a document and its files (258-APP-0338).
//! Everything but the program's main builds on the host and is tested there (tests/write_host.rs).
#![no_std]
extern crate alloc;

/// How long a text the system's clipboard takes.
pub const CLIPBOARD: usize = mind::clipboard::MAX;

pub mod attributes;
pub mod blocks;
pub mod cards;
pub mod changes;
pub mod recording;
pub mod checking;
pub mod clip;
pub mod comments;
pub mod containers;
pub mod contents;
pub mod desk;
pub mod doc;
pub mod dots;
pub mod docx;
pub mod editing;
pub mod elsewhere;
pub mod ends;
pub mod files;
pub mod find;
pub mod headings;
pub mod hypertext;
pub mod inline;
pub mod kept;
pub mod layers;
pub mod odt;
pub mod office;
pub mod packed;
pub mod paged;
pub mod pages;
pub mod paper;
pub mod pdf;
pub mod pictures;
pub mod refers;
pub mod restyling;
pub mod review;
pub mod rows;
pub mod screen;
pub mod series;
pub mod settings;
pub mod settled;
pub mod signs;
pub mod sheets;
pub mod pose;
pub mod site;
pub mod spelling;
pub mod stops;
pub mod styles;
pub mod usual;
pub mod tables;
pub mod view;
pub mod walling;
pub mod walls;
pub mod boxes;
pub mod figure;
pub mod web;
pub mod wire;
pub mod writing;
