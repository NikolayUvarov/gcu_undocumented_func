//! `mindvm_core` (`105000-MVM-0002`): shared `#![no_std]` + `alloc`, `100%` `#![forbid(unsafe_code)]`,
//! zero-third-party-crate `.mapp` v1 container codec, W3C WebAssembly 1.0 + `mind.wasm.component` v1.0/v1.1 validator,
//! pre-decoded 64-bit `FastOp` bytecode VM, canonical-NaN `app-fp` float engine, protected `(generation << 32) | slot`
//! capability table, 2D framebuffer/TUI `mind:ui@1.0` canvas, and `MIND-CKP` v4 + `MRN-ST01` CAR state bridge.
//!
//! Shared identically by:
//! - `mindvm/` (`mindvm.elf` on MIND Core `x86_64` & `aarch64`);
//! - `tools/mindvm/` (Linux, Windows, and macOS standalone host runner & bundler);
//! - `tests/mindvm_host.rs` (offline host verification suite).
#![no_std]
#![forbid(unsafe_code)]

extern crate alloc;

#[cfg(feature = "mind-os")]
pub use mind::{car, checkpoint, cid, dag, journal, sha256, tree, worktree};

#[cfg(not(feature = "mind-os"))]
#[path = "../../libmind/src/sha256.rs"]
pub mod sha256;
#[cfg(not(feature = "mind-os"))]
#[path = "../../libmind/src/cid.rs"]
pub mod cid;
#[cfg(not(feature = "mind-os"))]
#[path = "../../libmind/src/dag.rs"]
pub mod dag;
#[cfg(not(feature = "mind-os"))]
#[path = "../../libmind/src/tree.rs"]
pub mod tree;
#[cfg(not(feature = "mind-os"))]
#[path = "../../libmind/src/journal.rs"]
pub mod journal;
#[cfg(not(feature = "mind-os"))]
#[path = "../../libmind/src/worktree.rs"]
pub mod worktree;
#[cfg(not(feature = "mind-os"))]
#[path = "../../libmind/src/checkpoint.rs"]
pub mod checkpoint;
#[cfg(not(feature = "mind-os"))]
#[path = "../../libmind/src/car.rs"]
pub mod car;

pub mod aot;
pub mod cap;
pub mod ed25519;
pub mod float;
pub mod mapp;
pub mod mindc;
pub mod selftest;
pub mod state;
pub mod ui;
pub mod vm;
pub mod wasm_builder;
pub mod wasm_ir;
