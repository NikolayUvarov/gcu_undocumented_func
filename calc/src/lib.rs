//! `calc`, the spreadsheet (issues/259-spreadsheet.md): what it computes, without a screen or a disk (259-APP-0288).
#![no_std]
extern crate alloc;

pub mod book;
pub mod dates;
pub mod eval;
pub mod format;
pub mod formula;
pub mod functions;
pub mod maths;
pub mod value;
