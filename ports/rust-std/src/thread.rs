//! `std::thread` (`spawn`, `Builder`, `JoinHandle`, `sleep`, `yield_now`, `available_parallelism`) over
//! `libmind_posix.a` ABI-54 `pthread_*` threads (`650-DEV-0004`, `650-DEV-0018`).

use alloc::boxed::Box;
use alloc::sync::Arc;
use core::cell::UnsafeCell;
use core::ffi::c_void;
use core::fmt;
use core::num::NonZeroUsize;
use core::ptr;
use core::time::Duration;
use crate::io::{self, Error};
use crate::pal::{self, CPthreadAttr, CTimespec};

pub fn sleep(dur: Duration) {
    let req = CTimespec {
        tv_sec: dur.as_secs() as i64,
        tv_nsec: dur.subsec_nanos() as core::ffi::c_long,
    };
    unsafe {
        let _ = pal::nanosleep(&req, ptr::null_mut());
    }
}

pub fn yield_now() {
    unsafe {
        let _ = pal::sched_yield();
    }
}

pub fn available_parallelism() -> io::Result<NonZeroUsize> {
    let n = unsafe { pal::sysconf(pal::_SC_NPROCESSORS_ONLN) };
    if n > 0 {
        Ok(NonZeroUsize::new(n as usize).unwrap())
    } else {
        Err(Error::last_os_error())
    }
}

struct ResultPacket<T> {
    slot: UnsafeCell<Option<T>>,
}

unsafe impl<T: Send> Send for ResultPacket<T> {}
unsafe impl<T: Send> Sync for ResultPacket<T> {}

pub struct JoinHandle<T> {
    tid: Option<usize>,
    packet: Arc<ResultPacket<T>>,
}

impl<T> fmt::Debug for JoinHandle<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("JoinHandle").field("tid", &self.tid).finish()
    }
}

impl<T> JoinHandle<T> {
    pub fn join(mut self) -> io::Result<T> {
        let Some(tid) = self.tid.take() else {
            return Err(Error::from_raw_os_error(pal::EINVAL));
        };
        let rc = unsafe { pal::pthread_join(tid, ptr::null_mut()) };
        if rc != 0 {
            return Err(Error::from_raw_os_error(rc));
        }
        let res = unsafe { (*self.packet.slot.get()).take() };
        res.ok_or_else(|| Error::from_raw_os_error(pal::EINVAL))
    }
}

impl<T> Drop for JoinHandle<T> {
    fn drop(&mut self) {
        if let Some(tid) = self.tid.take() {
            unsafe {
                let _ = pal::pthread_detach(tid);
            }
        }
    }
}

#[derive(Clone, Debug, Default)]
pub struct Builder {
    stack_size: Option<usize>,
}

impl Builder {
    pub fn new() -> Self {
        Self { stack_size: None }
    }

    pub fn stack_size(mut self, size: usize) -> Self {
        self.stack_size = Some(size);
        self
    }

    pub fn spawn<F, T>(self, f: F) -> io::Result<JoinHandle<T>>
    where
        F: FnOnce() -> T + Send + 'static,
        T: Send + 'static,
    {
        let packet = Arc::new(ResultPacket { slot: UnsafeCell::new(None) });
        let packet_child = Arc::clone(&packet);
        let entry: Box<Box<dyn FnOnce() + Send + 'static>> = Box::new(Box::new(move || unsafe {
            *packet_child.slot.get() = Some(f());
        }));
        let raw_arg = Box::into_raw(entry) as *mut c_void;

        unsafe extern "C" fn thread_trampoline(arg: *mut c_void) -> *mut c_void {
            let closure = unsafe { Box::from_raw(arg as *mut Box<dyn FnOnce() + Send + 'static>) };
            closure();
            ptr::null_mut()
        }

        let mut tid = 0usize;
        let rc = unsafe {
            if let Some(sz) = self.stack_size {
                let mut attr = CPthreadAttr { stack_size: 0, detach_state: 0 };
                let _ = pal::pthread_attr_init(&mut attr);
                let _ = pal::pthread_attr_setstacksize(&mut attr, sz);
                let r = pal::pthread_create(&mut tid, &attr, thread_trampoline, raw_arg);
                let _ = pal::pthread_attr_destroy(&mut attr);
                r
            } else {
                pal::pthread_create(&mut tid, ptr::null(), thread_trampoline, raw_arg)
            }
        };
        if rc != 0 {
            unsafe {
                drop(Box::from_raw(raw_arg as *mut Box<dyn FnOnce() + Send + 'static>));
            }
            return Err(Error::from_raw_os_error(rc));
        }
        Ok(JoinHandle { tid: Some(tid), packet })
    }
}

pub fn spawn<F, T>(f: F) -> JoinHandle<T>
where
    F: FnOnce() -> T + Send + 'static,
    T: Send + 'static,
{
    Builder::new().spawn(f).expect("failed to spawn thread")
}

pub fn try_spawn<F, T>(f: F) -> io::Result<JoinHandle<T>>
where
    F: FnOnce() -> T + Send + 'static,
    T: Send + 'static,
{
    Builder::new().spawn(f)
}
