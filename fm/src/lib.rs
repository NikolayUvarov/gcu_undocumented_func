//! The file manager `fm` (docs/tools §4.1): two panels over the boot disk and `ram:`, the built-in viewer and editor
//! (`edit`'s library), quick view, find, copy/move/mkdir/delete.
//! Everything but the program's main builds on the host and is tested there with a disk in memory (tests/fm_host.rs).
#![no_std]
extern crate alloc;

pub use edit::{across, buffer, commands, document, editor, find, kept, macros, origin, places, settings, versions, watch};
pub use mind::{abi, chooser, cid, dag, keys, pattern, regex, tui};

pub mod panel;
pub mod fm;
pub mod store;
/// The directory lent to a program that asks for a file, as the shell chooses it (260-APP-0185).
#[path = "../../shell/src/scope.rs"]
pub mod scope;
