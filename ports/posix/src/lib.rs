#![no_std]
#![cfg_attr(target_os = "none", feature(thread_local))]
#![allow(unexpected_cfgs)]
//! `mind_posix` (`ports/posix/`, `650-DEV-0002` Phase A & `650-DEV-0018` Phase B): `#![no_std]` + `alloc` Rust
//! C11/C++23/POSIX compatibility library over `libmind` (ABI 54) for ports kept outside MIND Core's OS tree.
//!
//! Exports `libmind_posix.a` (`staticlib`) for `x86_64-unknown-mind` and `aarch64-unknown-mind`.
//! Capabilities are never ambient: file descriptors act strictly within the VFS endpoint/scope granted to the task,
//! sockets act strictly over `SLOT_NETWORK`, package helpers spawn strictly through `loader.wit` `1.13.0`
//! `begin-helper` with explicit capability grants, and unsupported operations (`fork`/`execve`) fail explicitly with
//! `ENOSYS` (`MC-3.1`, `MC-3.4`, `MC-3.11`, `MC-12.3`).

extern crate alloc;

pub mod arena;
pub mod crt;
pub mod ctype_c;
pub mod cxx_rt;
pub mod dlfcn_c;
pub mod errno_c;
pub mod fd;
pub mod fnmatch_c;
pub mod format_c;
pub mod fs_ext_c;
pub mod getopt_c;
pub mod helper_c;
pub mod locale_c;
pub mod math_c;
pub mod mem_c;
pub mod net_c;
pub mod path_util;
pub mod pipe_buf;
pub mod pthread_c;
pub mod setjmp_c;
pub mod signal_c;
pub mod stdio_c;
pub mod stdlib_c;
pub mod string_c;
pub mod sync_lock;
pub mod sys_ext_c;
pub mod time_c;
pub mod tls_bridge;
pub mod utsname_c;
pub mod wchar_c;
