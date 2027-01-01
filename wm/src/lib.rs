//! The window manager `wm` (issue 088): the desktop — windows, their frames, focus and z-order, keys and the mouse,
//! snapping — builds on the host and is tested there (tests/wm_host.rs); `main.rs` connects it to the window broker.
#![no_std]
extern crate alloc;

pub use mind::{abi, bmp, gif, jpegdec, keys, png, tui, webp, window};

pub mod aquarium;
pub mod background;
pub mod bands;
pub mod cellpaint;
pub mod charge;
pub mod closing;
pub mod damage;
pub mod desk;
pub mod keyboard;
pub mod latency;
pub mod launcher;
pub mod menu;
pub mod phases;
pub mod pointer;
pub mod reefrun;
pub mod scale;
/// The directory lent to a program that asks for a file, as the shell chooses it (260-APP-0185).
#[path = "../../shell/src/scope.rs"]
pub mod scope;
/// The proxy-only mode as the shell's `netpolicy` says it (104000-APP-0183).
#[path = "../../shell/src/proxymode.rs"]
pub mod proxymode;
pub mod screens;
pub mod shortcuts;
pub mod settings;
/// MIND Hub's requests that wait for the user, which `improve` keeps in the user's files (100003-APP-0153).
#[allow(dead_code)]
#[path = "../../shell/src/found.rs"]
pub mod found;
#[path = "../../improve/app/src/waiting.rs"]
pub mod waiting;
