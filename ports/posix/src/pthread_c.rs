//! Preemptive `<pthread.h>` and C++/Rust thread-local destructor runtime over MIND Core ABI 54 (`SYSCALL_THREAD_START`,
//! `SYSCALL_THREAD_EXIT`, `SYSCALL_FUTEX_WAIT`, `SYSCALL_FUTEX_WAKE`, and `PT_TLS`; `650-KRN-0354`, `650-KRN-0355`,
//! `650-DEV-0018`).

use core::ffi::{c_int, c_ulong, c_void};
use core::ptr;
use crate::errno_c::{EAGAIN, EINVAL};

pub type PthreadT = usize;
pub type PthreadKeyT = u32;
pub type PthreadOnceT = c_int;

pub const PTHREAD_KEYS_MAX: usize = 128;
pub const PTHREAD_DESTRUCTOR_ITERATIONS: usize = 4;

pub const PTHREAD_MUTEX_NORMAL: c_int = 0;
pub const PTHREAD_MUTEX_RECURSIVE: c_int = 1;
pub const PTHREAD_MUTEX_ERRORCHECK: c_int = 2;
pub const PTHREAD_MUTEX_DEFAULT: c_int = PTHREAD_MUTEX_NORMAL;

pub const PTHREAD_CREATE_JOINABLE: c_int = 0;
pub const PTHREAD_CREATE_DETACHED: c_int = 1;

pub const DEFAULT_PTHREAD_STACK_BYTES: usize = 256 * 1024;
pub const MIN_PTHREAD_STACK_BYTES: usize = 16 * 1024;

#[repr(C)]
pub struct PthreadAttr {
    pub stacksize: c_ulong,
    pub detachstate: c_int,
}

#[repr(C)]
pub struct PthreadMutexAttr {
    pub kind: c_int,
}

#[repr(C)]
pub struct PthreadMutex {
    pub kind: c_int,
    pub state: u32,
    pub owner: u32,
    pub count: u32,
}

#[repr(C)]
pub struct PthreadCondAttr {
    pub clock_id: c_int,
}

#[repr(C)]
pub struct PthreadCond {
    pub seq: u32,
    pub clock_id: u32,
}

#[repr(C)]
pub struct PthreadRwLock {
    pub state: u32,
    pub writers_waiting: u32,
    pub writer_wake: u32,
    pub reader_wake: u32,
}

/// Standalone `KeyTable` kept public for deterministic multi-pass POSIX destructor host unit tests in `tests/posix_host.rs`.
#[derive(Clone, Copy)]
struct KeySlot {
    in_use: bool,
    dtor: Option<unsafe extern "C" fn(*mut c_void)>,
    value: *mut c_void,
}

impl KeySlot {
    const EMPTY: Self = Self { in_use: false, dtor: None, value: ptr::null_mut() };
}

pub struct KeyTable {
    slots: [KeySlot; PTHREAD_KEYS_MAX],
}

impl KeyTable {
    pub const fn new() -> Self {
        Self { slots: [KeySlot::EMPTY; PTHREAD_KEYS_MAX] }
    }

    pub fn create(&mut self, dtor: Option<unsafe extern "C" fn(*mut c_void)>) -> Result<PthreadKeyT, c_int> {
        for (i, slot) in self.slots.iter_mut().enumerate() {
            if !slot.in_use {
                *slot = KeySlot { in_use: true, dtor, value: ptr::null_mut() };
                return Ok(i as PthreadKeyT);
            }
        }
        Err(EAGAIN)
    }

    pub fn delete(&mut self, key: PthreadKeyT) -> c_int {
        let Some(slot) = self.slots.get_mut(key as usize) else {
            return EINVAL;
        };
        if !slot.in_use {
            return EINVAL;
        }
        *slot = KeySlot::EMPTY;
        0
    }

    pub fn set(&mut self, key: PthreadKeyT, val: *mut c_void) -> c_int {
        let Some(slot) = self.slots.get_mut(key as usize) else {
            return EINVAL;
        };
        if !slot.in_use {
            return EINVAL;
        }
        slot.value = val;
        0
    }

    pub fn get(&self, key: PthreadKeyT) -> *mut c_void {
        match self.slots.get(key as usize) {
            Some(slot) if slot.in_use => slot.value,
            _ => ptr::null_mut(),
        }
    }

    pub unsafe fn run_destructors(&mut self) {
        for _ in 0..PTHREAD_DESTRUCTOR_ITERATIONS {
            let mut ran_any = false;
            for i in 0..PTHREAD_KEYS_MAX {
                if self.slots[i].in_use && !self.slots[i].value.is_null() {
                    if let Some(dtor) = self.slots[i].dtor {
                        let val = core::mem::replace(&mut self.slots[i].value, ptr::null_mut());
                        ran_any = true;
                        dtor(val);
                    }
                }
            }
            if !ran_any {
                break;
            }
        }
    }
}

#[cfg(target_os = "none")]
mod target {
    use super::*;
    use crate::errno_c::{EBUSY, EDEADLK, ENOMEM, EPERM, ESRCH, ETIMEDOUT};
    use alloc::boxed::Box;
    use alloc::sync::Arc;
    use alloc::vec::Vec;
    use core::cell::UnsafeCell;
    use core::sync::atomic::{AtomicBool, AtomicU32, AtomicUsize, Ordering};
    use mind::abi::{SyscallMailbox, ERR_TIMEOUT, SYSCALL_THREAD_EXIT, SYSCALL_THREAD_START};
    use mind::mem::Pages;
    use mind::sys::{check, syscall};
    use mind::thread::{futex_wait, futex_wake};
    use mind::thread_local::{self, Area};
    use crate::sync_lock::PosixMutex;
    use crate::time_c::{monotonic_ns_and_res, realtime_timespec, Timespec, CLOCK_MONOTONIC};

    #[derive(Clone, Copy)]
    struct KeyMeta {
        in_use: bool,
        generation: u32,
        dtor: Option<unsafe extern "C" fn(*mut c_void)>,
    }

    impl KeyMeta {
        const EMPTY: Self = Self { in_use: false, generation: 0, dtor: None };
    }

    static KEY_META: PosixMutex<[KeyMeta; PTHREAD_KEYS_MAX]> =
        PosixMutex::new([KeyMeta::EMPTY; PTHREAD_KEYS_MAX]);

    struct ThreadLocalExitState {
        keys: [(u32, *mut c_void); PTHREAD_KEYS_MAX],
        cxa_dtors: Vec<(unsafe extern "C" fn(*mut c_void), *mut c_void)>,
    }

    impl ThreadLocalExitState {
        fn new() -> Self {
            Self {
                keys: [(0, ptr::null_mut()); PTHREAD_KEYS_MAX],
                cxa_dtors: Vec::new(),
            }
        }
    }

    #[thread_local]
    static mut TLS_MAILBOX: *mut SyscallMailbox = ptr::null_mut();
    #[thread_local]
    static mut TLS_STACK_TOP: usize = 0;
    #[thread_local]
    static mut TLS_PTHREAD_ID: PthreadT = 1;
    #[thread_local]
    static mut TLS_RECORD_RAW: *const PthreadRecord = ptr::null();
    #[thread_local]
    static mut TLS_EXIT_STATE: *mut ThreadLocalExitState = ptr::null_mut();

    fn tls_mailbox_hook() -> *mut SyscallMailbox {
        unsafe { TLS_MAILBOX }
    }

    pub unsafe fn init_main_thread_tls(mailbox: *mut SyscallMailbox, stack_top: usize) {
        TLS_MAILBOX = mailbox;
        TLS_STACK_TOP = stack_top;
        TLS_PTHREAD_ID = 1;
        TLS_RECORD_RAW = ptr::null();
        TLS_EXIT_STATE = ptr::null_mut();
        mind::sys::set_mailbox_hook(tls_mailbox_hook);
    }

    #[inline]
    pub fn current_stack_top() -> usize {
        unsafe { TLS_STACK_TOP }
    }

    unsafe fn ensure_exit_state() -> &'static mut ThreadLocalExitState {
        if TLS_EXIT_STATE.is_null() {
            TLS_EXIT_STATE = Box::into_raw(Box::new(ThreadLocalExitState::new()));
        }
        &mut *TLS_EXIT_STATE
    }

    pub unsafe fn register_cxa_thread_dtor(func: unsafe extern "C" fn(*mut c_void), obj: *mut c_void) -> c_int {
        let st = ensure_exit_state();
        st.cxa_dtors.push((func, obj));
        0
    }

    pub unsafe fn run_current_thread_destructors() {
        if !TLS_EXIT_STATE.is_null() {
            // 1. Itanium C++ ABI / Rust `thread_local!` destructors run first in LIFO order.
            loop {
                let next = (*TLS_EXIT_STATE).cxa_dtors.pop();
                match next {
                    Some((dtor, obj)) => dtor(obj),
                    None => break,
                }
            }
            // 2. POSIX `pthread_key_*` destructors run up to `PTHREAD_DESTRUCTOR_ITERATIONS` rounds.
            for _ in 0..PTHREAD_DESTRUCTOR_ITERATIONS {
                let snapshot = *KEY_META.lock();
                let mut ran_any = false;
                for i in 0..PTHREAD_KEYS_MAX {
                    let meta = snapshot[i];
                    if !meta.in_use {
                        continue;
                    }
                    let (gen, val) = (*TLS_EXIT_STATE).keys[i];
                    if gen == meta.generation && !val.is_null() {
                        (*TLS_EXIT_STATE).keys[i] = (meta.generation, ptr::null_mut());
                        if let Some(dtor) = meta.dtor {
                            ran_any = true;
                            dtor(val);
                        }
                    }
                }
                if !ran_any {
                    break;
                }
            }
            let ptr_to_free = ptr::replace(&raw mut TLS_EXIT_STATE, ptr::null_mut());
            drop(Box::from_raw(ptr_to_free));
        }
    }

    struct PthreadRecord {
        id: PthreadT,
        alive: AtomicU32, // 1 while running; zeroed and woken by kernel on SYSCALL_THREAD_EXIT (`clear_tid`).
        detached: AtomicBool,
        joining: AtomicBool,
        stack_high: usize,
        start_fn: unsafe extern "C" fn(*mut c_void) -> *mut c_void,
        start_arg: *mut c_void,
        retval: UnsafeCell<*mut c_void>,
        stack: UnsafeCell<Option<Pages>>,
        tls: UnsafeCell<Option<Area>>,
    }

    unsafe impl Send for PthreadRecord {}
    unsafe impl Sync for PthreadRecord {}

    static NEXT_PTHREAD_ID: AtomicUsize = AtomicUsize::new(2);
    static THREAD_REGISTRY: PosixMutex<Vec<Arc<PthreadRecord>>> = PosixMutex::new(Vec::new());

    fn reap_detached_locked(list: &mut Vec<Arc<PthreadRecord>>) {
        let mut i = 0;
        while i < list.len() {
            if list[i].detached.load(Ordering::Acquire) && list[i].alive.load(Ordering::Acquire) == 0 {
                let rec = list.swap_remove(i);
                unsafe {
                    drop((*rec.stack.get()).take());
                    drop((*rec.tls.get()).take());
                }
                continue;
            }
            i += 1;
        }
    }

    unsafe fn finish_spawned_thread(retval: *mut c_void) -> ! {
        run_current_thread_destructors();
        let raw = TLS_RECORD_RAW;
        TLS_RECORD_RAW = ptr::null();
        let mb = TLS_MAILBOX;
        if !raw.is_null() {
            let arc = Arc::from_raw(raw);
            *arc.retval.get() = retval;
            drop(arc);
        }
        let _ = mind::sys::syscall(SYSCALL_THREAD_EXIT, 0, 0, [0; 4]);
        let _ = mb;
        loop {
            core::hint::spin_loop();
        }
    }

    extern "C" fn pthread_entry_trampoline(arg: usize, mailbox: *mut SyscallMailbox) -> ! {
        unsafe {
            let rec_ptr = arg as *const PthreadRecord;
            let rec = &*rec_ptr;
            TLS_MAILBOX = mailbox;
            TLS_STACK_TOP = rec.stack_high;
            TLS_PTHREAD_ID = rec.id;
            TLS_RECORD_RAW = rec_ptr;
            TLS_EXIT_STATE = ptr::null_mut();
            let ret = (rec.start_fn)(rec.start_arg);
            finish_spawned_thread(ret)
        }
    }

    #[no_mangle]
    pub extern "C" fn pthread_self() -> PthreadT {
        let id = unsafe { TLS_PTHREAD_ID };
        if id == 0 { 1 } else { id }
    }

    #[no_mangle]
    pub extern "C" fn pthread_equal(a: PthreadT, b: PthreadT) -> c_int {
        c_int::from(a == b)
    }

    #[no_mangle]
    pub unsafe extern "C" fn pthread_create(
        thread: *mut PthreadT,
        attr: *const PthreadAttr,
        start_routine: Option<unsafe extern "C" fn(*mut c_void) -> *mut c_void>,
        arg: *mut c_void,
    ) -> c_int {
        if thread.is_null() {
            return EINVAL;
        }
        let Some(entry_fn) = start_routine else {
            return EINVAL;
        };
        let (req_stack, detached) = if attr.is_null() {
            (DEFAULT_PTHREAD_STACK_BYTES, false)
        } else {
            let st = (*attr).detachstate;
            if st != PTHREAD_CREATE_JOINABLE && st != PTHREAD_CREATE_DETACHED {
                return EINVAL;
            }
            let sz = if (*attr).stacksize == 0 {
                DEFAULT_PTHREAD_STACK_BYTES
            } else {
                ((*attr).stacksize as usize).max(MIN_PTHREAD_STACK_BYTES)
            };
            (sz, st == PTHREAD_CREATE_DETACHED)
        };
        let Some(stack_bytes) = req_stack.checked_next_multiple_of(4096) else {
            return EINVAL;
        };
        if stack_bytes > mind::abi::STACK_MAX_BYTES {
            return EINVAL;
        }

        {
            let mut reg = THREAD_REGISTRY.lock();
            reap_detached_locked(&mut reg);
        }

        let Some(stack_pages) = Pages::new_small(stack_bytes) else {
            return ENOMEM;
        };
        let tls_area = if thread_local::template().memsz != 0 {
            let Some(area) = Area::allocate() else {
                return ENOMEM;
            };
            Some(area)
        } else {
            None
        };
        let tp = tls_area.as_ref().map_or(0usize, |a| a.pointer());
        let stack_high = (stack_pages.address() + stack_pages.len()) & !15usize;
        let id = NEXT_PTHREAD_ID.fetch_add(1, Ordering::Relaxed);
        let rec = Arc::new(PthreadRecord {
            id,
            alive: AtomicU32::new(1),
            detached: AtomicBool::new(detached),
            joining: AtomicBool::new(false),
            stack_high,
            start_fn: entry_fn,
            start_arg: arg,
            retval: UnsafeCell::new(ptr::null_mut()),
            stack: UnsafeCell::new(Some(stack_pages)),
            tls: UnsafeCell::new(tls_area),
        });

        {
            let mut reg = THREAD_REGISTRY.lock();
            reg.push(Arc::clone(&rec));
        }

        let clear_tid = ptr::addr_of!(rec.alive) as usize;
        let child_raw = Arc::into_raw(Arc::clone(&rec));
        let entry_addr = pthread_entry_trampoline as *const () as usize;
        let raw = syscall(
            SYSCALL_THREAD_START,
            entry_addr,
            stack_high,
            [child_raw as usize, tp, clear_tid, 0],
        );
        match check(raw.result) {
            Ok(_) => {
                *thread = id;
                0
            }
            Err(_) => {
                drop(Arc::from_raw(child_raw));
                let mut reg = THREAD_REGISTRY.lock();
                if let Some(pos) = reg.iter().position(|r| r.id == id) {
                    reg.swap_remove(pos);
                }
                EAGAIN
            }
        }
    }

    #[no_mangle]
    pub unsafe extern "C" fn pthread_join(thread: PthreadT, retval: *mut *mut c_void) -> c_int {
        if thread == 0 {
            return ESRCH;
        }
        if thread == pthread_self() {
            return EDEADLK;
        }
        let rec = {
            let reg = THREAD_REGISTRY.lock();
            let Some(found) = reg.iter().find(|r| r.id == thread).cloned() else {
                return ESRCH;
            };
            if found.detached.load(Ordering::Acquire)
                || found.joining.compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire).is_err()
            {
                return EINVAL;
            }
            found
        };

        while rec.alive.load(Ordering::Acquire) != 0 {
            let _ = futex_wait(&rec.alive, 1, 0);
        }

        let out_val = *rec.retval.get();
        if !retval.is_null() {
            *retval = out_val;
        }
        {
            let mut reg = THREAD_REGISTRY.lock();
            if let Some(pos) = reg.iter().position(|r| r.id == thread) {
                reg.swap_remove(pos);
            }
            reap_detached_locked(&mut reg);
        }
        drop((*rec.stack.get()).take());
        drop((*rec.tls.get()).take());
        0
    }

    #[no_mangle]
    pub extern "C" fn pthread_detach(thread: PthreadT) -> c_int {
        if thread <= 1 {
            return EINVAL;
        }
        let mut reg = THREAD_REGISTRY.lock();
        let Some(pos) = reg.iter().position(|r| r.id == thread) else {
            return ESRCH;
        };
        if reg[pos].joining.load(Ordering::Acquire)
            || reg[pos].detached.compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire).is_err()
        {
            return EINVAL;
        }
        reap_detached_locked(&mut reg);
        0
    }

    #[no_mangle]
    pub unsafe extern "C" fn pthread_exit(retval: *mut c_void) -> ! {
        if pthread_self() == 1 && TLS_RECORD_RAW.is_null() {
            run_current_thread_destructors();
            let _ = syscall(SYSCALL_THREAD_EXIT, 0, 0, [0; 4]);
            loop {
                core::hint::spin_loop();
            }
        }
        finish_spawned_thread(retval)
    }

    #[no_mangle]
    pub unsafe extern "C" fn pthread_once(
        once_control: *mut PthreadOnceT,
        init_routine: Option<unsafe extern "C" fn()>,
    ) -> c_int {
        if once_control.is_null() {
            return EINVAL;
        }
        let Some(f) = init_routine else {
            return EINVAL;
        };
        let word = &*(once_control as *const AtomicU32);
        if word.load(Ordering::Acquire) == 3 {
            return 0;
        }
        if word.compare_exchange(0, 1, Ordering::Acquire, Ordering::Acquire).is_ok() {
            f();
            if word.swap(3, Ordering::Release) == 2 {
                let _ = futex_wake(word, usize::MAX);
            }
            return 0;
        }
        loop {
            let s = word.load(Ordering::Acquire);
            if s == 3 {
                return 0;
            }
            if s == 1 {
                let _ = word.compare_exchange(1, 2, Ordering::Relaxed, Ordering::Relaxed);
            }
            let _ = futex_wait(word, 2, 0);
        }
    }

    #[no_mangle]
    pub unsafe extern "C" fn pthread_mutexattr_init(attr: *mut PthreadMutexAttr) -> c_int {
        if attr.is_null() {
            return EINVAL;
        }
        (*attr).kind = PTHREAD_MUTEX_NORMAL;
        0
    }

    #[no_mangle]
    pub unsafe extern "C" fn pthread_mutexattr_destroy(attr: *mut PthreadMutexAttr) -> c_int {
        if attr.is_null() { EINVAL } else { 0 }
    }

    #[no_mangle]
    pub unsafe extern "C" fn pthread_mutexattr_settype(attr: *mut PthreadMutexAttr, kind: c_int) -> c_int {
        if attr.is_null() || !matches!(kind, PTHREAD_MUTEX_NORMAL | PTHREAD_MUTEX_RECURSIVE | PTHREAD_MUTEX_ERRORCHECK) {
            return EINVAL;
        }
        (*attr).kind = kind;
        0
    }

    #[no_mangle]
    pub unsafe extern "C" fn pthread_mutex_init(mutex: *mut PthreadMutex, attr: *const PthreadMutexAttr) -> c_int {
        if mutex.is_null() {
            return EINVAL;
        }
        let kind = if attr.is_null() { PTHREAD_MUTEX_NORMAL } else { (*attr).kind };
        *mutex = PthreadMutex { kind, state: 0, owner: 0, count: 0 };
        0
    }

    #[no_mangle]
    pub unsafe extern "C" fn pthread_mutex_destroy(mutex: *mut PthreadMutex) -> c_int {
        if mutex.is_null() {
            return EINVAL;
        }
        let st = &*(ptr::addr_of!((*mutex).state) as *const AtomicU32);
        if st.load(Ordering::Acquire) != 0 {
            return EBUSY;
        }
        0
    }

    #[inline]
    fn self_owner_id() -> u32 {
        (pthread_self() as u32).max(1)
    }

    #[no_mangle]
    pub unsafe extern "C" fn pthread_mutex_trylock(mutex: *mut PthreadMutex) -> c_int {
        if mutex.is_null() {
            return EINVAL;
        }
        let me = self_owner_id();
        let st = &*(ptr::addr_of!((*mutex).state) as *const AtomicU32);
        let ow = &*(ptr::addr_of!((*mutex).owner) as *const AtomicU32);
        if st.load(Ordering::Acquire) != 0 && ow.load(Ordering::Relaxed) == me {
            if (*mutex).kind == PTHREAD_MUTEX_RECURSIVE {
                let Some(next) = (*mutex).count.checked_add(1) else {
                    return EAGAIN;
                };
                (*mutex).count = next;
                return 0;
            }
            return EBUSY;
        }
        if st.compare_exchange(0, 1, Ordering::Acquire, Ordering::Relaxed).is_ok() {
            ow.store(me, Ordering::Relaxed);
            (*mutex).count = 1;
            0
        } else {
            EBUSY
        }
    }

    #[no_mangle]
    pub unsafe extern "C" fn pthread_mutex_lock(mutex: *mut PthreadMutex) -> c_int {
        if mutex.is_null() {
            return EINVAL;
        }
        let me = self_owner_id();
        let st = &*(ptr::addr_of!((*mutex).state) as *const AtomicU32);
        let ow = &*(ptr::addr_of!((*mutex).owner) as *const AtomicU32);
        if st.load(Ordering::Acquire) != 0 && ow.load(Ordering::Relaxed) == me {
            if (*mutex).kind == PTHREAD_MUTEX_RECURSIVE {
                let Some(next) = (*mutex).count.checked_add(1) else {
                    return EAGAIN;
                };
                (*mutex).count = next;
                return 0;
            } else if (*mutex).kind == PTHREAD_MUTEX_ERRORCHECK {
                return EDEADLK;
            }
        }
        if st.compare_exchange(0, 1, Ordering::Acquire, Ordering::Relaxed).is_err() {
            let mut c = st.load(Ordering::Relaxed);
            loop {
                if c == 2 || st.compare_exchange(1, 2, Ordering::Relaxed, Ordering::Relaxed).is_err() {
                    let _ = futex_wait(st, 2, 0);
                }
                match st.swap(2, Ordering::Acquire) {
                    0 => break,
                    v => c = v,
                }
            }
        }
        ow.store(me, Ordering::Relaxed);
        (*mutex).count = 1;
        0
    }

    #[no_mangle]
    pub unsafe extern "C" fn pthread_mutex_unlock(mutex: *mut PthreadMutex) -> c_int {
        if mutex.is_null() {
            return EINVAL;
        }
        let me = self_owner_id();
        let st = &*(ptr::addr_of!((*mutex).state) as *const AtomicU32);
        let ow = &*(ptr::addr_of!((*mutex).owner) as *const AtomicU32);
        if st.load(Ordering::Acquire) == 0 {
            return EPERM;
        }
        if ow.load(Ordering::Relaxed) != me
            && matches!((*mutex).kind, PTHREAD_MUTEX_RECURSIVE | PTHREAD_MUTEX_ERRORCHECK)
        {
            return EPERM;
        }
        if (*mutex).count > 1 {
            (*mutex).count -= 1;
            return 0;
        }
        (*mutex).count = 0;
        ow.store(0, Ordering::Relaxed);
        if st.swap(0, Ordering::Release) == 2 {
            let _ = futex_wake(st, 1);
        }
        0
    }

    #[no_mangle]
    pub unsafe extern "C" fn pthread_cond_init(cond: *mut PthreadCond, attr: *const PthreadCondAttr) -> c_int {
        if cond.is_null() {
            return EINVAL;
        }
        let clk = if attr.is_null() { 0 } else { (*attr).clock_id as u32 };
        *cond = PthreadCond { seq: 0, clock_id: clk };
        0
    }

    #[no_mangle]
    pub unsafe extern "C" fn pthread_cond_destroy(cond: *mut PthreadCond) -> c_int {
        if cond.is_null() { EINVAL } else { 0 }
    }

    #[no_mangle]
    pub unsafe extern "C" fn pthread_cond_signal(cond: *mut PthreadCond) -> c_int {
        if cond.is_null() {
            return EINVAL;
        }
        let seq = &*(ptr::addr_of!((*cond).seq) as *const AtomicU32);
        seq.fetch_add(1, Ordering::Release);
        let _ = futex_wake(seq, 1);
        0
    }

    #[no_mangle]
    pub unsafe extern "C" fn pthread_cond_broadcast(cond: *mut PthreadCond) -> c_int {
        if cond.is_null() {
            return EINVAL;
        }
        let seq = &*(ptr::addr_of!((*cond).seq) as *const AtomicU32);
        seq.fetch_add(1, Ordering::Release);
        let _ = futex_wake(seq, usize::MAX);
        0
    }

    unsafe fn cond_wait_common(cond: *mut PthreadCond, mutex: *mut PthreadMutex, timeout_ns: Option<u64>) -> c_int {
        if cond.is_null() || mutex.is_null() {
            return EINVAL;
        }
        let seq_atom = &*(ptr::addr_of!((*cond).seq) as *const AtomicU32);
        let seq = seq_atom.load(Ordering::Acquire);
        let saved_count = (*mutex).count.max(1);
        (*mutex).count = 1;
        let urc = pthread_mutex_unlock(mutex);
        if urc != 0 {
            (*mutex).count = saved_count;
            return urc;
        }
        let wait_res = futex_wait(seq_atom, seq, timeout_ns.unwrap_or(0));
        let _ = pthread_mutex_lock(mutex);
        (*mutex).count = saved_count;
        match (timeout_ns, wait_res) {
            (Some(_), Err(mind::sys::Error::Other(c))) if c == ERR_TIMEOUT => ETIMEDOUT,
            _ => 0,
        }
    }

    #[no_mangle]
    pub unsafe extern "C" fn pthread_cond_wait(cond: *mut PthreadCond, mutex: *mut PthreadMutex) -> c_int {
        cond_wait_common(cond, mutex, None)
    }

    #[no_mangle]
    pub unsafe extern "C" fn pthread_cond_timedwait(
        cond: *mut PthreadCond,
        mutex: *mut PthreadMutex,
        abstime: *const Timespec,
    ) -> c_int {
        if cond.is_null() || mutex.is_null() || abstime.is_null() {
            return EINVAL;
        }
        let ts = *abstime;
        if ts.tv_nsec < 0 || ts.tv_nsec >= 1_000_000_000 {
            return EINVAL;
        }
        let now_ns: i128 = if (*cond).clock_id == (CLOCK_MONOTONIC as u32) {
            monotonic_ns_and_res().0 as i128
        } else {
            let rt = realtime_timespec();
            (rt.tv_sec as i128) * 1_000_000_000 + (rt.tv_nsec as i128)
        };
        let target_ns: i128 = (ts.tv_sec as i128) * 1_000_000_000 + (ts.tv_nsec as i128);
        if target_ns <= now_ns {
            return ETIMEDOUT;
        }
        let delta = (target_ns - now_ns).min(u64::MAX as i128) as u64;
        cond_wait_common(cond, mutex, Some(delta.max(1)))
    }

    const RW_WRITER: u32 = 0x8000_0000;

    #[no_mangle]
    pub unsafe extern "C" fn pthread_rwlock_init(rw: *mut PthreadRwLock, _attr: *const c_void) -> c_int {
        if rw.is_null() {
            return EINVAL;
        }
        *rw = PthreadRwLock { state: 0, writers_waiting: 0, writer_wake: 0, reader_wake: 0 };
        0
    }

    #[no_mangle]
    pub unsafe extern "C" fn pthread_rwlock_destroy(rw: *mut PthreadRwLock) -> c_int {
        if rw.is_null() { EINVAL } else { 0 }
    }

    #[no_mangle]
    pub unsafe extern "C" fn pthread_rwlock_tryrdlock(rw: *mut PthreadRwLock) -> c_int {
        if rw.is_null() {
            return EINVAL;
        }
        let st = &*(ptr::addr_of!((*rw).state) as *const AtomicU32);
        let ww = &*(ptr::addr_of!((*rw).writers_waiting) as *const AtomicU32);
        let mut cur = st.load(Ordering::Relaxed);
        loop {
            if (cur & RW_WRITER) != 0 || ww.load(Ordering::Acquire) != 0 {
                return EBUSY;
            }
            match st.compare_exchange_weak(cur, cur + 1, Ordering::Acquire, Ordering::Relaxed) {
                Ok(_) => return 0,
                Err(v) => cur = v,
            }
        }
    }

    #[no_mangle]
    pub unsafe extern "C" fn pthread_rwlock_rdlock(rw: *mut PthreadRwLock) -> c_int {
        if rw.is_null() {
            return EINVAL;
        }
        let st = &*(ptr::addr_of!((*rw).state) as *const AtomicU32);
        let ww = &*(ptr::addr_of!((*rw).writers_waiting) as *const AtomicU32);
        let rwake = &*(ptr::addr_of!((*rw).reader_wake) as *const AtomicU32);
        loop {
            let cur = st.load(Ordering::Relaxed);
            if (cur & RW_WRITER) == 0 && ww.load(Ordering::Acquire) == 0 {
                if st.compare_exchange_weak(cur, cur + 1, Ordering::Acquire, Ordering::Relaxed).is_ok() {
                    return 0;
                }
                continue;
            }
            let rseq = rwake.load(Ordering::Acquire);
            if (st.load(Ordering::Acquire) & RW_WRITER) != 0 || ww.load(Ordering::Acquire) != 0 {
                let _ = futex_wait(rwake, rseq, 0);
            }
        }
    }

    #[no_mangle]
    pub unsafe extern "C" fn pthread_rwlock_trywrlock(rw: *mut PthreadRwLock) -> c_int {
        if rw.is_null() {
            return EINVAL;
        }
        let st = &*(ptr::addr_of!((*rw).state) as *const AtomicU32);
        if st.compare_exchange(0, RW_WRITER, Ordering::Acquire, Ordering::Relaxed).is_ok() {
            0
        } else {
            EBUSY
        }
    }

    #[no_mangle]
    pub unsafe extern "C" fn pthread_rwlock_wrlock(rw: *mut PthreadRwLock) -> c_int {
        if rw.is_null() {
            return EINVAL;
        }
        let st = &*(ptr::addr_of!((*rw).state) as *const AtomicU32);
        let ww = &*(ptr::addr_of!((*rw).writers_waiting) as *const AtomicU32);
        let wwake = &*(ptr::addr_of!((*rw).writer_wake) as *const AtomicU32);
        ww.fetch_add(1, Ordering::AcqRel);
        loop {
            if st.compare_exchange(0, RW_WRITER, Ordering::Acquire, Ordering::Relaxed).is_ok() {
                ww.fetch_sub(1, Ordering::AcqRel);
                return 0;
            }
            let wseq = wwake.load(Ordering::Acquire);
            if st.load(Ordering::Acquire) != 0 {
                let _ = futex_wait(wwake, wseq, 0);
            }
        }
    }

    #[no_mangle]
    pub unsafe extern "C" fn pthread_rwlock_unlock(rw: *mut PthreadRwLock) -> c_int {
        if rw.is_null() {
            return EINVAL;
        }
        let st = &*(ptr::addr_of!((*rw).state) as *const AtomicU32);
        let wwake = &*(ptr::addr_of!((*rw).writer_wake) as *const AtomicU32);
        let rwake = &*(ptr::addr_of!((*rw).reader_wake) as *const AtomicU32);
        let cur = st.load(Ordering::Relaxed);
        if cur == 0 {
            return EPERM;
        }
        if cur == RW_WRITER {
            st.store(0, Ordering::Release);
        } else {
            let prev = st.fetch_sub(1, Ordering::Release);
            if prev != 1 {
                return 0;
            }
        }
        wwake.fetch_add(1, Ordering::Release);
        let _ = futex_wake(wwake, 1);
        rwake.fetch_add(1, Ordering::Release);
        let _ = futex_wake(rwake, usize::MAX);
        0
    }

    #[no_mangle]
    pub unsafe extern "C" fn pthread_key_create(
        key: *mut PthreadKeyT,
        destructor: Option<unsafe extern "C" fn(*mut c_void)>,
    ) -> c_int {
        if key.is_null() {
            return EINVAL;
        }
        let mut table = KEY_META.lock();
        for (i, slot) in table.iter_mut().enumerate() {
            if !slot.in_use {
                let next_gen = slot.generation.wrapping_add(1).max(1);
                *slot = KeyMeta { in_use: true, generation: next_gen, dtor: destructor };
                *key = i as PthreadKeyT;
                return 0;
            }
        }
        EAGAIN
    }

    #[no_mangle]
    pub unsafe extern "C" fn pthread_key_delete(key: PthreadKeyT) -> c_int {
        let mut table = KEY_META.lock();
        let Some(slot) = table.get_mut(key as usize) else {
            return EINVAL;
        };
        if !slot.in_use {
            return EINVAL;
        }
        slot.in_use = false;
        slot.dtor = None;
        0
    }

    #[no_mangle]
    pub unsafe extern "C" fn pthread_setspecific(key: PthreadKeyT, value: *const c_void) -> c_int {
        let gen = {
            let table = KEY_META.lock();
            match table.get(key as usize) {
                Some(slot) if slot.in_use => slot.generation,
                _ => return EINVAL,
            }
        };
        let st = ensure_exit_state();
        st.keys[key as usize] = (gen, value as *mut c_void);
        0
    }

    #[no_mangle]
    pub unsafe extern "C" fn pthread_getspecific(key: PthreadKeyT) -> *mut c_void {
        if (key as usize) >= PTHREAD_KEYS_MAX || TLS_EXIT_STATE.is_null() {
            return ptr::null_mut();
        }
        let (gen, val) = (*TLS_EXIT_STATE).keys[key as usize];
        if val.is_null() {
            return ptr::null_mut();
        }
        let table = KEY_META.lock();
        if table[key as usize].in_use && table[key as usize].generation == gen {
            val
        } else {
            ptr::null_mut()
        }
    }

    #[no_mangle]
    pub unsafe extern "C" fn pthread_attr_init(attr: *mut PthreadAttr) -> c_int {
        if !attr.is_null() {
            (*attr).stacksize = 0;
            (*attr).detachstate = PTHREAD_CREATE_JOINABLE;
        }
        0
    }

    #[no_mangle]
    pub unsafe extern "C" fn pthread_attr_destroy(_attr: *mut PthreadAttr) -> c_int {
        0
    }

    #[no_mangle]
    pub unsafe extern "C" fn pthread_attr_setstacksize(attr: *mut PthreadAttr, sz: usize) -> c_int {
        if attr.is_null() {
            return EINVAL;
        }
        (*attr).stacksize = sz as c_ulong;
        0
    }

    #[no_mangle]
    pub unsafe extern "C" fn pthread_attr_getstacksize(attr: *const PthreadAttr, sz: *mut usize) -> c_int {
        if sz.is_null() {
            return EINVAL;
        }
        *sz = if !attr.is_null() && (*attr).stacksize != 0 {
            (*attr).stacksize as usize
        } else {
            DEFAULT_PTHREAD_STACK_BYTES
        };
        0
    }

    #[no_mangle]
    pub unsafe extern "C" fn pthread_attr_setdetachstate(attr: *mut PthreadAttr, st: c_int) -> c_int {
        if attr.is_null() || (st != PTHREAD_CREATE_JOINABLE && st != PTHREAD_CREATE_DETACHED) {
            return EINVAL;
        }
        (*attr).detachstate = st;
        0
    }

    #[no_mangle]
    pub unsafe extern "C" fn pthread_attr_getdetachstate(attr: *const PthreadAttr, st: *mut c_int) -> c_int {
        if st.is_null() {
            return EINVAL;
        }
        *st = if !attr.is_null() { (*attr).detachstate } else { PTHREAD_CREATE_JOINABLE };
        0
    }

    #[no_mangle]
    pub unsafe extern "C" fn pthread_condattr_init(attr: *mut PthreadCondAttr) -> c_int {
        if !attr.is_null() {
            (*attr).clock_id = 0;
        }
        0
    }

    #[no_mangle]
    pub unsafe extern "C" fn pthread_condattr_destroy(_attr: *mut PthreadCondAttr) -> c_int {
        0
    }

    #[no_mangle]
    pub unsafe extern "C" fn pthread_condattr_setclock(attr: *mut PthreadCondAttr, clk: c_int) -> c_int {
        if attr.is_null() {
            return EINVAL;
        }
        (*attr).clock_id = clk;
        0
    }

    #[no_mangle]
    pub unsafe extern "C" fn pthread_rwlockattr_init(attr: *mut c_int) -> c_int {
        if !attr.is_null() {
            *attr = 0;
        }
        0
    }

    #[no_mangle]
    pub unsafe extern "C" fn pthread_rwlockattr_destroy(_attr: *mut c_int) -> c_int {
        0
    }

    #[no_mangle]
    pub unsafe extern "C" fn pthread_rwlockattr_setpshared(attr: *mut c_int, p: c_int) -> c_int {
        if !attr.is_null() {
            *attr = p;
        }
        0
    }

    #[no_mangle]
    pub unsafe extern "C" fn pthread_mutexattr_setpshared(_attr: *mut PthreadMutexAttr, _p: c_int) -> c_int {
        0
    }

    #[no_mangle]
    pub unsafe extern "C" fn pthread_setname_np(_thread: PthreadT, _name: *const core::ffi::c_char) -> c_int {
        0
    }

    #[no_mangle]
    pub unsafe extern "C" fn pthread_getname_np(
        _thread: PthreadT,
        buf: *mut core::ffi::c_char,
        len: usize,
    ) -> c_int {
        if !buf.is_null() && len > 0 {
            *buf = 0;
        }
        0
    }

    #[no_mangle]
    pub unsafe extern "C" fn pthread_setschedparam(
        _thread: PthreadT,
        _policy: c_int,
        _param: *const c_void,
    ) -> c_int {
        0
    }

    /// Raw futex wrappers exported for Rust `-Z build-std` (`std::sys::sync::futex` and `thread_parking`).
    /// Returns 0 when woken, -1 (`EBUSY`) when `*word != expected`, or -2 (`ETIMEDOUT`) on deadline expiry.
    #[no_mangle]
    pub unsafe extern "C" fn __mind_futex_wait(word: *const u32, expected: u32, timeout_ns: u64) -> c_int {
        if word.is_null() {
            return -1;
        }
        let atom = &*(word as *const AtomicU32);
        match futex_wait(atom, expected, timeout_ns) {
            Ok(()) => 0,
            Err(mind::sys::Error::Other(c)) if c == ERR_TIMEOUT => -2,
            Err(_) => -1,
        }
    }

    #[no_mangle]
    pub unsafe extern "C" fn __mind_futex_wake(word: *const u32, count: usize) -> c_int {
        if word.is_null() {
            return 0;
        }
        let atom = &*(word as *const AtomicU32);
        futex_wake(atom, count).unwrap_or(0).min(i32::MAX as usize) as c_int
    }
}

#[cfg(target_os = "none")]
pub use target::*;
