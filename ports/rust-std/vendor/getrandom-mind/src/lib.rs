#![no_std]
#![allow(unexpected_cfgs)]
//! MIND Core ports `getrandom` 0.4 implementation (`ports/rust-std/vendor/getrandom-mind/`,
//! `650-DEV-0017`), delegating to `libmind_posix.a`'s `getentropy` (`SYSCALL_RANDOM`) on
//! `target_os = "mind"` and `/dev/urandom` or `getrandom(2)` on Unix build hosts.

use core::fmt;
use core::mem::MaybeUninit;
use core::num::NonZeroU32;

#[derive(Copy, Clone, Eq, PartialEq)]
pub struct Error(NonZeroU32);

impl Error {
    pub const UNEXPECTED: Error = match NonZeroU32::new(0x8000_0001) {
        Some(v) => Error(v),
        None => unreachable!(),
    };

    #[inline]
    pub const fn raw_os_error(self) -> Option<i32> {
        Some((self.0.get() & 0x7FFF_FFFF) as i32)
    }
}

impl fmt::Debug for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "getrandom::Error(0x{:08x})", self.0.get())
    }
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "OS CSPRNG error (0x{:08x})", self.0.get())
    }
}

impl core::error::Error for Error {}

#[cfg(target_os = "mind")]
extern "C" {
    fn getentropy(buffer: *mut core::ffi::c_void, length: usize) -> core::ffi::c_int;
}

#[cfg(unix)]
extern "C" {
    fn getentropy(buffer: *mut core::ffi::c_void, length: usize) -> core::ffi::c_int;
}

#[inline]
pub fn fill(dest: &mut [u8]) -> Result<(), Error> {
    #[cfg(any(target_os = "mind", unix))]
    {
        for chunk in dest.chunks_mut(256) {
            let rc = unsafe { getentropy(chunk.as_mut_ptr().cast(), chunk.len()) };
            if rc != 0 {
                return Err(Error::UNEXPECTED);
            }
        }
        Ok(())
    }
    #[cfg(not(any(target_os = "mind", unix)))]
    {
        let _ = dest;
        Err(Error::UNEXPECTED)
    }
}

#[inline]
pub fn fill_uninit(dest: &mut [MaybeUninit<u8>]) -> Result<&mut [u8], Error> {
    for b in dest.iter_mut() {
        b.write(0);
    }
    let init = unsafe { core::slice::from_raw_parts_mut(dest.as_mut_ptr().cast::<u8>(), dest.len()) };
    fill(init)?;
    Ok(init)
}

#[inline]
pub fn u32() -> Result<u32, Error> {
    let mut buf = [0u8; 4];
    fill(&mut buf)?;
    Ok(u32::from_ne_bytes(buf))
}

#[inline]
pub fn u64() -> Result<u64, Error> {
    let mut buf = [0u8; 8];
    fill(&mut buf)?;
    Ok(u64::from_ne_bytes(buf))
}
