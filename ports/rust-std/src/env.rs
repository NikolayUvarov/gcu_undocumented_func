//! `std::env` (`var`, `set_var`, `remove_var`, `current_dir`, `set_current_dir`, `args`) over `libmind_posix.a`
//! (650-DEV-0004).

use alloc::ffi::CString;
use alloc::string::String;
use alloc::vec::Vec;
use core::cell::UnsafeCell;
use core::ffi::{c_char, c_int, CStr};
use crate::fs::cstring_path;
use crate::io::{self, Error};
use crate::pal;
use crate::path::{Path, PathBuf};

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum VarError {
    NotPresent,
    NotUnicode,
}

struct SavedArgs(UnsafeCell<Vec<String>>);
unsafe impl Sync for SavedArgs {}
static SAVED_ARGS: SavedArgs = SavedArgs(UnsafeCell::new(Vec::new()));

#[doc(hidden)]
pub unsafe fn init_from_c_main(argc: c_int, argv: *const *const c_char) {
    let slot = &mut *SAVED_ARGS.0.get();
    slot.clear();
    if argv.is_null() || argc <= 0 {
        return;
    }
    for i in 0..(argc as usize) {
        let p = *argv.add(i);
        if !p.is_null() {
            slot.push(String::from(CStr::from_ptr(p).to_string_lossy().as_ref()));
        }
    }
}

pub fn args() -> alloc::vec::IntoIter<String> {
    let copy = unsafe { (*SAVED_ARGS.0.get()).clone() };
    copy.into_iter()
}

pub fn var(key: &str) -> Result<String, VarError> {
    let Ok(ckey) = CString::new(key) else {
        return Err(VarError::NotPresent);
    };
    unsafe {
        let ptr = pal::getenv(ckey.as_ptr());
        if ptr.is_null() {
            return Err(VarError::NotPresent);
        }
        CStr::from_ptr(ptr)
            .to_str()
            .map(String::from)
            .map_err(|_| VarError::NotUnicode)
    }
}

pub fn set_var(key: &str, value: &str) {
    if let (Ok(ck), Ok(cv)) = (CString::new(key), CString::new(value)) {
        unsafe {
            let _ = pal::setenv(ck.as_ptr(), cv.as_ptr(), 1);
        }
    }
}

pub fn remove_var(key: &str) {
    if let Ok(ck) = CString::new(key) {
        unsafe {
            let _ = pal::unsetenv(ck.as_ptr());
        }
    }
}

pub fn current_dir() -> io::Result<PathBuf> {
    let mut buf = [0u8; 1024];
    let p = unsafe { pal::getcwd(buf.as_mut_ptr() as *mut c_char, buf.len()) };
    if p.is_null() {
        return Err(Error::last_os_error());
    }
    let s = unsafe { CStr::from_ptr(p) }
        .to_str()
        .map_err(|_| Error::new(io::ErrorKind::InvalidData, "non-UTF-8 cwd"))?;
    Ok(PathBuf::from(s))
}

pub fn set_current_dir<P: AsRef<Path>>(path: P) -> io::Result<()> {
    let cpath = cstring_path(path.as_ref())?;
    if unsafe { pal::chdir(cpath.as_ptr()) } == 0 {
        Ok(())
    } else {
        Err(Error::last_os_error())
    }
}
