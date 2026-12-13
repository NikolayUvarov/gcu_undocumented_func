//! Minimal SMS and modem status console tool (`sms`, 100005-MOB-0047).
//! Pure protocol/CLI logic lives in `cli` and `demo` so host tests run without syscalls.
#![cfg_attr(not(test), no_std)]

extern crate alloc;

pub mod cli;
pub mod demo;
