//! `std::thread` (`sleep`, `yield_now`, `available_parallelism`, and honest `Unsupported` on `Builder::spawn` /
//! `try_spawn` until `KRN` lands shared-address-space threads + `PT_TLS`, MC-12.3; 650-DEV-0004).

use core::marker::PhantomData;
use core::num::NonZeroUsize;
use core::time::Duration;
use crate::io::{self, Error};
use crate::pal::{self, CTimespec};

pub fn sleep(dur: Duration) {
    let req = CTimespec {
        tv_sec: dur.as_secs() as i64,
        tv_nsec: dur.subsec_nanos() as core::ffi::c_long,
    };
    unsafe {
        let _ = pal::nanosleep(&req, core::ptr::null_mut());
    }
}

pub fn yield_now() {
    core::hint::spin_loop();
}

pub fn available_parallelism() -> io::Result<NonZeroUsize> {
    let n = unsafe { pal::sysconf(pal::_SC_NPROCESSORS_ONLN) };
    if n > 0 {
        Ok(NonZeroUsize::new(n as usize).unwrap())
    } else {
        Err(Error::last_os_error())
    }
}

#[derive(Debug)]
pub struct JoinHandle<T>(PhantomData<T>);

impl<T> JoinHandle<T> {
    pub fn join(self) -> io::Result<T> {
        Err(Error::from_raw_os_error(pal::ENOSYS))
    }
}

#[derive(Clone, Debug, Default)]
pub struct Builder {
    _stack_size: Option<usize>,
}

impl Builder {
    pub fn new() -> Self {
        Self { _stack_size: None }
    }

    pub fn stack_size(mut self, size: usize) -> Self {
        self._stack_size = Some(size);
        self
    }

    /// Fails explicitly with `ENOSYS` (`ErrorKind::Unsupported`) in Phase A until `KRN` lands shared-address-space
    /// threads and `PT_TLS` (MC-12.3).
    pub fn spawn<F, T>(self, _f: F) -> io::Result<JoinHandle<T>>
    where
        F: FnOnce() -> T + Send + 'static,
        T: Send + 'static,
    {
        Err(Error::from_raw_os_error(pal::ENOSYS))
    }
}

pub fn try_spawn<F, T>(f: F) -> io::Result<JoinHandle<T>>
where
    F: FnOnce() -> T + Send + 'static,
    T: Send + 'static,
{
    Builder::new().spawn(f)
}
