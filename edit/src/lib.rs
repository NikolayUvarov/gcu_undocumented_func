//! The text editor `edit` (docs/tools §4.2): a piece table with undo, the open files, the editor's keys, dialogs and
//! drawing.
//! Everything but the program's main builds on the host and is tested there (tests/edit_host.rs).
#![no_std]
extern crate alloc;

pub use mind::{abi, fs as volumes, keys, tui};

pub mod buffer;
pub mod document;
pub mod editor;
