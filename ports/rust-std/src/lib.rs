#![no_std]
//! `mind_std` (`ports/rust-std/`, `650-DEV-0004` & `650-DEV-0018`): Rust `std`-surface platform abstraction layer
//! over `libmind_posix.a` (`ports/posix/`, ABI 54) for ported Rust `staticlib` crates and standalone ported Rust
//! binaries targeting `x86_64-unknown-mind` and `aarch64-unknown-mind`.
//!
//! Honors `MC-3.1`, `MC-3.11`, and `MC-12.3`: file I/O and sockets run strictly over the task's granted VFS and
//! `SLOT_NETWORK` capabilities, threads and synchronization run over ABI-54 `pthread_*` / futex primitives, and
//! ambient `process::Command::spawn` returns `ErrorKind::Unsupported` (`ENOSYS`) explicitly.

pub extern crate alloc;

pub use alloc::{borrow, boxed, fmt, format, rc, slice, str, string, vec};
pub use core::{any, array, cell, char, clone, cmp, convert, default, hash, hint, iter, marker, mem, num, ops, option, pin, ptr, result};

pub mod collections;
pub mod env;
pub mod fs;
pub mod io;
pub mod net;
pub mod pal;
pub mod path;
pub mod process;
pub mod sync;
pub mod thread;
pub mod time;

pub mod ffi {
    pub use alloc::ffi::{CString, NulError};
    pub use core::ffi::{c_char, c_double, c_float, c_int, c_long, c_longlong, c_short, c_uchar, c_uint, c_ulong, c_ulonglong, c_ushort, c_void, CStr};
}

pub mod prelude {
    pub use alloc::borrow::ToOwned;
    pub use alloc::boxed::Box;
    pub use alloc::string::{String, ToString};
    pub use alloc::vec::Vec;
    pub use core::prelude::rust_2021::*;
    pub use crate::{eprint, eprintln, print, println};
}

pub const REQUEST_CONSOLE: u32 = 1 << 0;
pub const REQUEST_SYSINFO: u32 = 1 << 1;
pub const REQUEST_FILE: u32 = 1 << 2;
pub const REQUEST_LOG: u32 = 1 << 4;
pub const REQUEST_FILES: u32 = 1 << 5;
pub const REQUEST_NETWORK: u32 = 1 << 6;
pub const REQUEST_WINDOW: u32 = 1 << 8;
pub const REQUEST_TLS: u32 = 1 << 17;
pub const REQUEST_PARSE: u32 = 1 << 18;
pub const REQUEST_OWN: u32 = 1 << 25;

pub const REQUEST_MORE_NONE: u32 = 0;
pub const REQUEST_MORE_BENCH: u32 = 1 << 0;

pub const fn encode_request_note_more(flags: u32, memory_mib: u32, more: u32) -> [u8; 40] {
    let (f, m, w) = (flags.to_le_bytes(), memory_mib.to_le_bytes(), more.to_le_bytes());
    [
        5, 0, 0, 0, // namesz = 5 ("MIND\0")
        20, 0, 0, 0, // descsz = 20 ("MINDREQ2" + flags + memory_mib + more)
        1, 0, 0, 0, // type = 1 (NT_MIND_REQUEST)
        b'M', b'I', b'N', b'D', 0, 0, 0, 0, // owner padded to 4-byte boundary
        b'M', b'I', b'N', b'D', b'R', b'E', b'Q', b'2',
        f[0], f[1], f[2], f[3],
        m[0], m[1], m[2], m[3],
        w[0], w[1], w[2], w[3],
    ]
}

pub const fn encode_request_note(flags: u32, memory_mib: u32) -> [u8; 40] {
    encode_request_note_more(flags, memory_mib, 0)
}

pub const fn encode_about_note<const N: usize>(text: &str) -> [u8; N] {
    let bytes = text.as_bytes();
    let mut out = [0u8; N];
    let mut i = 0;
    while i < N && i < bytes.len() {
        out[i] = bytes[i];
        i += 1;
    }
    out
}

/// Emits the 40-byte ELF64 `PT_NOTE` `MINDREQ2` `.note.mind.request` record (`262-KRN-0356`, `100005-KRN-0416`, `MC-3.11`).
#[macro_export]
macro_rules! request {
    ($flags:expr) => {
        $crate::request!($flags, memory: 0, more: 0);
    };
    ($flags:expr, memory: $mib:expr) => {
        $crate::request!($flags, memory: $mib, more: 0);
    };
    ($flags:expr, more: $more:expr) => {
        $crate::request!($flags, memory: 0, more: $more);
    };
    ($flags:expr, memory: $mib:expr, more: $more:expr) => {
        #[repr(C, align(4))]
        pub struct __MindRequestNoteBytes(pub [u8; 40]);
        #[used]
        #[no_mangle]
        #[link_section = ".note.mind.request"]
        pub static __MIND_REQUEST_NOTE: __MindRequestNoteBytes =
            __MindRequestNoteBytes($crate::encode_request_note_more($flags, $mib, $more));
    };
}

/// Emits the `.mind_about` section read by `help <program>`.
#[macro_export]
macro_rules! about {
    ($text:expr) => {
        #[used]
        #[no_mangle]
        #[link_section = ".mind_about"]
        pub static __MIND_ABOUT_NOTE: [u8; { $text.len() }] = $crate::encode_about_note::<{ $text.len() }>($text);
    };
}

/// Defines the C `main(argc, argv, envp)` entry point invoked by `libmind_posix.a`'s `_start`, initializing
/// `mind_std::env::args()` and returning exit code `0` on `()` / `Ok(())` or `1` on `Err(e)`.
#[macro_export]
macro_rules! main {
    ($entry_fn:path) => {
        #[no_mangle]
        pub unsafe extern "C" fn main(
            argc: core::ffi::c_int,
            argv: *const *const core::ffi::c_char,
            _envp: *const *const core::ffi::c_char,
        ) -> core::ffi::c_int {
            $crate::env::init_from_c_main(argc, argv);
            $crate::__MainReturn::into_exit_code($entry_fn())
        }
    };
}

#[doc(hidden)]
pub trait __MainReturn {
    fn into_exit_code(self) -> core::ffi::c_int;
}

impl __MainReturn for () {
    fn into_exit_code(self) -> core::ffi::c_int {
        0
    }
}

impl __MainReturn for i32 {
    fn into_exit_code(self) -> core::ffi::c_int {
        self
    }
}

impl<E: core::fmt::Display> __MainReturn for Result<(), E> {
    fn into_exit_code(self) -> core::ffi::c_int {
        match self {
            Ok(()) => 0,
            Err(e) => {
                crate::eprintln!("Error: {}", e);
                1
            }
        }
    }
}

#[macro_export]
macro_rules! print {
    ($($arg:tt)*) => {
        $crate::io::_print_stdout(core::format_args!($($arg)*))
    };
}

#[macro_export]
macro_rules! println {
    () => {
        $crate::print!("\n")
    };
    ($($arg:tt)*) => {
        $crate::io::_print_stdout(core::format_args!("{}\n", core::format_args!($($arg)*)))
    };
}

#[macro_export]
macro_rules! eprint {
    ($($arg:tt)*) => {
        $crate::io::_print_stderr(core::format_args!($($arg)*))
    };
}

#[macro_export]
macro_rules! eprintln {
    () => {
        $crate::eprint!("\n")
    };
    ($($arg:tt)*) => {
        $crate::io::_print_stderr(core::format_args!("{}\n", core::format_args!($($arg)*)))
    };
}
