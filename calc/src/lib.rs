//! `calc`, the spreadsheet (issues-done/259-spreadsheet.done): what it computes (259-APP-0288), its screen (259-APP-0289) and its
//! files (259-APP-0291).
//! Everything but the program's main builds on the host and is tested there (tests/calc_host.rs, tests/calc_screen_host.rs).
#![no_std]
extern crate alloc;

pub use mind::{abi, charset, chooser, deflate, font16, keys, tui, xml, zip};
/// How long a text the system's clipboard takes.
pub const CLIPBOARD: usize = mind::clipboard::MAX;

pub mod book;
pub mod cell_styles;
pub mod chart;
pub mod charting;
pub mod column;
pub mod conditions;
pub mod csv;
pub mod dates;
pub mod entry;
pub mod eval;
pub mod face;
pub mod files;
pub mod filters;
pub mod form;
pub mod format;
pub mod formula;
pub mod functions;
pub mod lines;
pub mod maths;
pub mod number_styles;
pub mod ods;
pub mod ods_charts;
pub mod package;
pub mod plot;
pub mod readers;
pub mod rules;
pub mod ruling;
pub mod screen;
pub mod script;
pub mod sieve;
pub mod text_form;
pub mod value;
pub mod waiting;
pub mod wire;
pub mod work;
pub mod xlsx;
pub mod xlsx_charts;
pub mod xlsx_filters;
pub mod xlsx_rules;
pub mod xlsx_styles;
pub mod xlsx_tables;
