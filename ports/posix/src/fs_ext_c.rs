//! POSIX filesystem helpers `realpath`, `mkstemp`, and `mkdtemp` over `getrandom` and the task's granted VFS scope
//! (650-DEV-0005).

use alloc::ffi::CString;
use core::ffi::{c_char, c_int};
use core::ptr;
use crate::errno_c::{fail_i32, get_errno, set_errno, EEXIST, EINVAL, ENAMETOOLONG, ENOMEM};
use crate::fd::{getcwd, mkdir, open_mode, stat, Stat, O_CREAT, O_EXCL, O_RDWR};
use crate::path_util::{resolve_path, to_posix_display};
use crate::stdlib_c::malloc;
use crate::string_c::{c_str_slice, c_strlen};

const PATH_MAX: usize = 1024;
const TEMP_ALPHABET: &[u8; 62] = b"0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz";

#[cfg_attr(target_os = "none", no_mangle)]
pub unsafe extern "C" fn realpath(path: *const c_char, resolved_path: *mut c_char) -> *mut c_char {
    let Some(raw) = c_str_slice(path) else {
        set_errno(EINVAL);
        return ptr::null_mut();
    };
    if raw.is_empty() {
        set_errno(EINVAL);
        return ptr::null_mut();
    }
    let mut cwd_buf = [0 as c_char; 512];
    if getcwd(cwd_buf.as_mut_ptr(), cwd_buf.len()).is_null() {
        return ptr::null_mut();
    }
    let cwd_posix = c_str_slice(cwd_buf.as_ptr()).unwrap_or("/ram");
    let Ok(mind_cwd) = resolve_path("ram:", cwd_posix) else {
        set_errno(EINVAL);
        return ptr::null_mut();
    };
    let Ok(mind_resolved) = resolve_path(&mind_cwd, raw) else {
        set_errno(EINVAL);
        return ptr::null_mut();
    };
    let canonical = to_posix_display(&mind_resolved);
    if canonical.len() + 1 > PATH_MAX {
        set_errno(ENAMETOOLONG);
        return ptr::null_mut();
    }

    let Ok(cpath) = CString::new(canonical.as_str()) else {
        set_errno(EINVAL);
        return ptr::null_mut();
    };
    let mut st = Stat::default();
    if stat(cpath.as_ptr(), &mut st) != 0 {
        return ptr::null_mut();
    }

    let out = if resolved_path.is_null() {
        let p = malloc(canonical.len() + 1) as *mut c_char;
        if p.is_null() {
            set_errno(ENOMEM);
            return ptr::null_mut();
        }
        p
    } else {
        resolved_path
    };
    ptr::copy_nonoverlapping(canonical.as_ptr() as *const c_char, out, canonical.len());
    *out.add(canonical.len()) = 0;
    out
}

unsafe fn fill_xxxxxx(template: *mut c_char) -> Result<&'static mut [u8], ()> {
    if template.is_null() {
        return Err(());
    }
    let len = c_strlen(template);
    if len < 6 {
        return Err(());
    }
    let tail = core::slice::from_raw_parts_mut(template.add(len - 6) as *mut u8, 6);
    if tail != b"XXXXXX" {
        return Err(());
    }
    Ok(tail)
}

#[cfg_attr(target_os = "none", no_mangle)]
pub unsafe extern "C" fn mkstemp(template: *mut c_char) -> c_int {
    let Ok(tail) = fill_xxxxxx(template) else {
        return fail_i32(EINVAL);
    };
    let mut rnd = [0u8; 6];
    for _ in 0..64 {
        mind::random::fill(&mut rnd);
        for i in 0..6 {
            tail[i] = TEMP_ALPHABET[(rnd[i] as usize) % TEMP_ALPHABET.len()];
        }
        let fd = open_mode(template, O_RDWR | O_CREAT | O_EXCL, 0o600);
        if fd >= 0 {
            return fd;
        }
        if get_errno() != EEXIST {
            tail.copy_from_slice(b"XXXXXX");
            return -1;
        }
    }
    tail.copy_from_slice(b"XXXXXX");
    fail_i32(EEXIST)
}

#[cfg_attr(target_os = "none", no_mangle)]
pub unsafe extern "C" fn mkdtemp(template: *mut c_char) -> *mut c_char {
    let Ok(tail) = fill_xxxxxx(template) else {
        set_errno(EINVAL);
        return ptr::null_mut();
    };
    let mut rnd = [0u8; 6];
    for _ in 0..64 {
        mind::random::fill(&mut rnd);
        for i in 0..6 {
            tail[i] = TEMP_ALPHABET[(rnd[i] as usize) % TEMP_ALPHABET.len()];
        }
        if mkdir(template, 0o700) == 0 {
            return template;
        }
        if get_errno() != EEXIST {
            tail.copy_from_slice(b"XXXXXX");
            return ptr::null_mut();
        }
    }
    tail.copy_from_slice(b"XXXXXX");
    set_errno(EEXIST);
    ptr::null_mut()
}
