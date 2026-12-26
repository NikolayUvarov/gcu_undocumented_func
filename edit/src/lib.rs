//! The text editor `edit` (docs/tools §4.2): a piece table with undo, the open files, the editor's keys, dialogs and
//! drawing.
//! Everything but the program's main builds on the host and is tested there (tests/edit_host.rs).
#![no_std]
extern crate alloc;

pub use mind::{abi, charset, chooser, keys, misspelt, path, pattern, regex, sha256, spell, tui, unsaved};

pub mod across;
pub mod buffer;
pub mod commands;
pub mod cursors;
pub mod disk;
pub mod document;
pub mod editor;
pub mod find;
pub mod forms;
pub mod hex;
pub mod kept;
pub mod lines;
pub mod macros;
pub mod named;
pub mod origin;
pub mod outline;
pub mod places;
pub mod rows;
pub mod settings;
pub mod spelling;
pub mod versions;
pub mod watch;

/// Whether Esc was pressed: a long search is given up. Other keys pressed meanwhile are dropped.
pub fn escaped() -> bool { mind::input::read_key().is_some_and(|key| key.is_escape()) }
