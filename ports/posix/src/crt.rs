//! C runtime startup (`_start` -> `PT_TLS` `init_main` -> `__init_array` -> `main(argc, argv, envp)` -> `exit`),
//! LIFO `atexit` / `__cxa_atexit` handlers, thread-safe environment table (`environ`, `getenv`, `setenv`, `unsetenv`),
//! zero-ambient-slot helper safety (`264-KRN-0358`), and `abort` (`650-DEV-0002`, `650-DEV-0018`).

use alloc::ffi::CString;
use alloc::string::String;
use alloc::vec::Vec;
use core::ffi::{c_char, c_int, c_void};
use core::ptr;
use core::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use mind::abi::{BootInfo, SyscallMailbox, CAP_KIND_ENDPOINT, SLOT_FILE};
use mind::ipc::Endpoint;
use crate::errno_c::{fail_i32, EINVAL, ENOMEM};
use crate::pthread_c::{current_stack_top, init_main_thread_tls, run_current_thread_destructors};
use crate::stdio_c::{flush_all_streams, init_stdio};
use crate::string_c::{c_str_slice, c_strlen};
use crate::sync_lock::PosixMutex;

extern "C" {
    fn main(argc: c_int, argv: *mut *mut c_char, envp: *mut *mut c_char) -> c_int;
    static __init_array_start: usize;
    static __init_array_end: usize;
}

#[derive(Clone, Copy)]
enum ExitHook {
    AtExit(unsafe extern "C" fn()),
    Cxa { func: unsafe extern "C" fn(*mut c_void), arg: *mut c_void, _dso: *mut c_void },
}

unsafe impl Send for ExitHook {}

struct RuntimeState {
    hooks: Vec<ExitHook>,
    argv_strings: Vec<CString>,
    argv_ptrs: Vec<usize>,
    env_strings: Vec<CString>,
    env_ptrs: Vec<usize>,
}

impl RuntimeState {
    const fn new() -> Self {
        Self {
            hooks: Vec::new(),
            argv_strings: Vec::new(),
            argv_ptrs: Vec::new(),
            env_strings: Vec::new(),
            env_ptrs: Vec::new(),
        }
    }

    unsafe fn rebuild_env_ptrs(&mut self) {
        self.env_ptrs.clear();
        for s in self.env_strings.iter() {
            self.env_ptrs.push(s.as_ptr() as usize);
        }
        self.env_ptrs.push(0);
        environ = self.env_ptrs.as_mut_ptr() as *mut *mut c_char;
    }
}

static RT: PosixMutex<RuntimeState> = PosixMutex::new(RuntimeState::new());
static EXITING: AtomicBool = AtomicBool::new(false);

static mut NULL_ENV: [*mut c_char; 1] = [ptr::null_mut()];

#[no_mangle]
pub static mut environ: *mut *mut c_char = ptr::null_mut();

#[no_mangle]
pub static mut __dso_handle: *mut c_void = ptr::null_mut();

static FALLBACK_STACK_TOP: AtomicUsize = AtomicUsize::new(0);
static WOFF2_DECODE_HOOK: AtomicUsize = AtomicUsize::new(0);

#[no_mangle]
pub extern "C" fn __mind_posix_stack_top() -> usize {
    let tls_top = current_stack_top();
    if tls_top != 0 {
        tls_top
    } else {
        FALLBACK_STACK_TOP.load(Ordering::Relaxed)
    }
}

#[no_mangle]
pub extern "C" fn __mind_posix_set_woff2_hook(fn_ptr: usize) {
    WOFF2_DECODE_HOOK.store(fn_ptr, Ordering::Release);
}

#[no_mangle]
pub extern "C" fn __mind_posix_get_woff2_hook() -> usize {
    WOFF2_DECODE_HOOK.load(Ordering::Acquire)
}

#[no_mangle]
pub unsafe extern "C" fn __mind_posix_argc() -> c_int {
    let rt = RT.lock();
    rt.argv_strings.len() as c_int
}

#[no_mangle]
pub unsafe extern "C" fn __mind_posix_argv() -> *const *const c_char {
    let rt = RT.lock();
    if rt.argv_ptrs.is_empty() {
        ptr::null()
    } else {
        rt.argv_ptrs.as_ptr() as *const *const c_char
    }
}

fn split_cmdline(raw: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    let mut quote: Option<char> = None;
    let mut chars = raw.chars().peekable();
    while let Some(ch) = chars.next() {
        match quote {
            Some(q) => {
                if ch == q {
                    quote = None;
                } else if ch == '\\' && q == '"' {
                    if let Some(next) = chars.next() {
                        cur.push(next);
                    }
                } else {
                    cur.push(ch);
                }
            }
            None => {
                if ch == '\'' || ch == '"' {
                    quote = Some(ch);
                } else if ch.is_ascii_whitespace() {
                    if !cur.is_empty() {
                        out.push(core::mem::take(&mut cur));
                    }
                } else {
                    cur.push(ch);
                }
            }
        }
    }
    if !cur.is_empty() {
        out.push(cur);
    }
    out
}

unsafe fn prepare_args_and_env() -> (c_int, *mut *mut c_char, *mut *mut c_char) {
    let mut rt = RT.lock();
    rt.argv_strings.clear();
    if let Ok(prog) = CString::new("mind-posix") {
        rt.argv_strings.push(prog);
    }
    for word in split_cmdline(mind::process::args_str()) {
        let sanitized: Vec<u8> = word.into_bytes().into_iter().filter(|&b| b != 0).collect();
        if let Ok(cs) = CString::new(sanitized) {
            rt.argv_strings.push(cs);
        }
    }
    rt.argv_ptrs = rt.argv_strings.iter().map(|s| s.as_ptr() as usize).collect();
    let argc = rt.argv_ptrs.len() as c_int;
    rt.argv_ptrs.push(0);

    if rt.env_strings.is_empty() {
        for kv in ["HOME=/ram", "TMPDIR=/ram", "PATH=/", "TERM=mind", "LANG=C.UTF-8"] {
            if let Ok(cs) = CString::new(kv) {
                rt.env_strings.push(cs);
            }
        }
    }
    rt.rebuild_env_ptrs();
    (argc, rt.argv_ptrs.as_mut_ptr() as *mut *mut c_char, environ)
}

unsafe fn run_init_array() {
    let start = ptr::addr_of!(__init_array_start) as usize;
    let end = ptr::addr_of!(__init_array_end) as usize;
    if end <= start {
        return;
    }
    let count = (end - start) / core::mem::size_of::<usize>();
    let table = start as *const usize;
    for i in 0..count {
        let addr = ptr::read_unaligned(table.add(i));
        if addr != 0 && addr != usize::MAX {
            let ctor: unsafe extern "C" fn() = core::mem::transmute(addr);
            ctor();
        }
    }
}

/// Runs strictly AFTER `mind::thread_local::init_main()` has installed `FS.base` / `TPIDR_EL0` (`#[inline(never)]`
/// prevents LLVM from hoisting any `%fs` / `tpidr_el0` access into `_start` before `SYSCALL_THREAD_POINTER`).
#[inline(never)]
unsafe fn post_tls_start(mailbox: *mut SyscallMailbox, top_page: usize) -> ! {
    init_main_thread_tls(mailbox, top_page);
    mind::log::prepare();
    mind::output::prepare();
    if mind::dev::cap_info(SLOT_FILE).0 == CAP_KIND_ENDPOINT {
        mind::fs::use_endpoint(Endpoint(SLOT_FILE));
    }
    environ = ptr::addr_of_mut!(NULL_ENV[0]);
    init_stdio();
    let (argc, argv, envp) = prepare_args_and_env();
    run_init_array();
    let rc = main(argc, argv, envp);
    exit(rc)
}

#[no_mangle]
#[link_section = ".text._start"]
pub unsafe extern "C" fn _start(info: &'static BootInfo, mailbox: *mut SyscallMailbox) -> ! {
    let stack_anchor: usize = 0;
    let top_page = ((&raw const stack_anchor as usize).saturating_add(0xFFF)) & !0xFFF;
    FALLBACK_STACK_TOP.store(top_page, Ordering::Relaxed);
    mind::sys::init(mailbox);
    mind::process::check_abi(info);
    if let Some(area) = mind::thread_local::init_main() {
        core::mem::forget(area);
    }
    post_tls_start(mailbox, top_page)
}

#[no_mangle]
pub unsafe extern "C" fn atexit(func: Option<unsafe extern "C" fn()>) -> c_int {
    let Some(f) = func else {
        return -1;
    };
    RT.lock().hooks.push(ExitHook::AtExit(f));
    0
}

#[no_mangle]
pub unsafe extern "C" fn __cxa_atexit(
    func: Option<unsafe extern "C" fn(*mut c_void)>,
    arg: *mut c_void,
    dso: *mut c_void,
) -> c_int {
    let Some(f) = func else {
        return -1;
    };
    RT.lock().hooks.push(ExitHook::Cxa { func: f, arg, _dso: dso });
    0
}

#[no_mangle]
pub unsafe extern "C" fn exit(status: c_int) -> ! {
    if EXITING.compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire).is_ok() {
        run_current_thread_destructors();
        loop {
            let next = RT.lock().hooks.pop();
            match next {
                Some(ExitHook::AtExit(f)) => f(),
                Some(ExitHook::Cxa { func, arg, .. }) => func(arg),
                None => break,
            }
        }
        flush_all_streams();
    }
    _exit(status)
}

#[no_mangle]
pub extern "C" fn _exit(status: c_int) -> ! {
    mind::process::exit_with((status as u32) & 0xFF)
}

#[no_mangle]
pub extern "C" fn _Exit(status: c_int) -> ! {
    _exit(status)
}

#[no_mangle]
pub unsafe extern "C" fn abort() -> ! {
    crate::signal_c::dispatch_sigabrt_on_abort();
    flush_all_streams();
    mind::process::log(b"POSIX ABORT\n");
    mind::process::exit_with(134)
}

fn env_key_matches(entry: &[u8], key: &[u8]) -> Option<usize> {
    if entry.len() > key.len() && &entry[..key.len()] == key && entry[key.len()] == b'=' {
        Some(key.len() + 1)
    } else {
        None
    }
}

#[no_mangle]
pub unsafe extern "C" fn getenv(name: *const c_char) -> *mut c_char {
    if name.is_null() {
        return ptr::null_mut();
    }
    let key_len = c_strlen(name);
    if key_len == 0 {
        return ptr::null_mut();
    }
    let key = core::slice::from_raw_parts(name as *const u8, key_len);
    if key.contains(&b'=') {
        return ptr::null_mut();
    }
    let rt = RT.lock();
    for entry in rt.env_strings.iter() {
        let bytes = entry.as_bytes();
        if let Some(val_off) = env_key_matches(bytes, key) {
            return entry.as_ptr().add(val_off) as *mut c_char;
        }
    }
    ptr::null_mut()
}

#[no_mangle]
pub unsafe extern "C" fn setenv(name: *const c_char, value: *const c_char, overwrite: c_int) -> c_int {
    let (Some(k), Some(v)) = (c_str_slice(name), c_str_slice(value)) else {
        return fail_i32(EINVAL);
    };
    if k.is_empty() || k.contains('=') {
        return fail_i32(EINVAL);
    }
    let mut combined = String::with_capacity(k.len() + 1 + v.len());
    combined.push_str(k);
    combined.push('=');
    combined.push_str(v);
    let Ok(cs) = CString::new(combined) else {
        return fail_i32(ENOMEM);
    };
    let mut rt = RT.lock();
    let key_bytes = k.as_bytes();
    for i in 0..rt.env_strings.len() {
        if env_key_matches(rt.env_strings[i].as_bytes(), key_bytes).is_some() {
            if overwrite != 0 {
                rt.env_strings[i] = cs;
                rt.rebuild_env_ptrs();
            }
            return 0;
        }
    }
    rt.env_strings.push(cs);
    rt.rebuild_env_ptrs();
    0
}

#[no_mangle]
pub unsafe extern "C" fn unsetenv(name: *const c_char) -> c_int {
    let Some(k) = c_str_slice(name) else {
        return fail_i32(EINVAL);
    };
    if k.is_empty() || k.contains('=') {
        return fail_i32(EINVAL);
    }
    let mut rt = RT.lock();
    let key_bytes = k.as_bytes();
    rt.env_strings.retain(|e| env_key_matches(e.as_bytes(), key_bytes).is_none());
    rt.rebuild_env_ptrs();
    0
}

#[no_mangle]
pub unsafe extern "C" fn secure_getenv(name: *const c_char) -> *mut c_char {
    getenv(name)
}

#[no_mangle]
pub unsafe extern "C" fn putenv(string: *mut c_char) -> c_int {
    let Some(s) = c_str_slice(string as *const c_char) else {
        return fail_i32(EINVAL);
    };
    let Some(eq) = s.find('=') else {
        let Ok(k_cs) = CString::new(s) else {
            return fail_i32(ENOMEM);
        };
        return unsetenv(k_cs.as_ptr());
    };
    let k = &s[..eq];
    let v = &s[eq + 1..];
    let (Ok(k_cs), Ok(v_cs)) = (CString::new(k), CString::new(v)) else {
        return fail_i32(ENOMEM);
    };
    setenv(k_cs.as_ptr(), v_cs.as_ptr(), 1)
}

#[no_mangle]
pub unsafe extern "C" fn clearenv() -> c_int {
    let mut rt = RT.lock();
    rt.env_strings.clear();
    rt.rebuild_env_ptrs();
    0
}
