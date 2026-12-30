//! POSIX `<sys/utsname.h>` (`uname`) reporting MIND Core platform identity honestly (650-DEV-0006, MC-12.3).

use core::ffi::{c_char, c_int};
use core::ptr;
use crate::errno_c::{fail_i32, EFAULT};

pub const UTSNAME_LEN: usize = 65;

#[repr(C)]
#[derive(Clone, Copy)]
pub struct Utsname {
    pub sysname: [c_char; UTSNAME_LEN],
    pub nodename: [c_char; UTSNAME_LEN],
    pub release: [c_char; UTSNAME_LEN],
    pub version: [c_char; UTSNAME_LEN],
    pub machine: [c_char; UTSNAME_LEN],
}

fn fill_field(dst: &mut [c_char; UTSNAME_LEN], src: &[u8]) {
    *dst = [0; UTSNAME_LEN];
    let n = src.len().min(UTSNAME_LEN - 1);
    unsafe {
        ptr::copy_nonoverlapping(src.as_ptr() as *const c_char, dst.as_mut_ptr(), n);
    }
}

#[cfg_attr(target_os = "none", no_mangle)]
pub unsafe extern "C" fn uname(buf: *mut Utsname) -> c_int {
    if buf.is_null() {
        return fail_i32(EFAULT);
    }
    let out = &mut *buf;
    fill_field(&mut out.sysname, b"MIND");
    fill_field(&mut out.nodename, b"mind");
    fill_field(&mut out.release, b"0.1-abi46");
    fill_field(&mut out.version, b"MIND Core");
    #[cfg(target_arch = "x86_64")]
    fill_field(&mut out.machine, b"x86_64");
    #[cfg(target_arch = "aarch64")]
    fill_field(&mut out.machine, b"aarch64");
    #[cfg(not(any(target_arch = "x86_64", target_arch = "aarch64")))]
    fill_field(&mut out.machine, b"unknown");
    0
}
