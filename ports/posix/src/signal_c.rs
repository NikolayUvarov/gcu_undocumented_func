//! Single-threaded synchronous `<signal.h>` handler and signal-mask table (650-DEV-0005).
//! Synchronous in-process signals (`raise`, `abort` -> `SIGABRT`, `kill(getpid(), sig)`) invoke registered handlers;
//! cross-process asynchronous signalling returns `ENOSYS` honestly on static-PIE Phase A MIND Core (MC-12.3).

use core::ffi::c_int;
use crate::errno_c::{fail_i32, EINVAL, ENOSYS, ESRCH};
use crate::fd::getpid;
use crate::sync_lock::PosixMutex;

pub const SIGHUP: c_int = 1;
pub const SIGINT: c_int = 2;
pub const SIGQUIT: c_int = 3;
pub const SIGILL: c_int = 4;
pub const SIGTRAP: c_int = 5;
pub const SIGABRT: c_int = 6;
pub const SIGBUS: c_int = 7;
pub const SIGFPE: c_int = 8;
pub const SIGKILL: c_int = 9;
pub const SIGUSR1: c_int = 10;
pub const SIGSEGV: c_int = 11;
pub const SIGUSR2: c_int = 12;
pub const SIGPIPE: c_int = 13;
pub const SIGALRM: c_int = 14;
pub const SIGTERM: c_int = 15;
pub const SIGCHLD: c_int = 17;
pub const SIGCONT: c_int = 18;
pub const SIGSTOP: c_int = 19;
pub const NSIG: usize = 32;

pub const SIG_DFL: usize = 0;
pub const SIG_IGN: usize = 1;
pub const SIG_ERR: usize = usize::MAX;

pub const SIG_BLOCK: c_int = 0;
pub const SIG_UNBLOCK: c_int = 1;
pub const SIG_SETMASK: c_int = 2;

pub const SA_NOCLDSTOP: c_int = 1;
pub const SA_RESTART: c_int = 0x1000_0000;
pub const SA_NODEFER: c_int = 0x4000_0000;
pub const SA_RESETHAND: c_int = -0x8000_0000i32;

pub type SigsetT = u64;

#[repr(C)]
#[derive(Clone, Copy)]
pub struct Sigaction {
    pub sa_handler: usize,
    pub sa_mask: SigsetT,
    pub sa_flags: c_int,
}

impl Default for Sigaction {
    fn default() -> Self {
        Self { sa_handler: SIG_DFL, sa_mask: 0, sa_flags: 0 }
    }
}

struct SignalTable {
    actions: [Sigaction; NSIG],
    blocked: SigsetT,
}

impl SignalTable {
    const fn new() -> Self {
        Self {
            actions: [Sigaction { sa_handler: SIG_DFL, sa_mask: 0, sa_flags: 0 }; NSIG],
            blocked: 0,
        }
    }
}

static SIGNALS: PosixMutex<SignalTable> = PosixMutex::new(SignalTable::new());

fn valid_signum(sig: c_int) -> bool {
    sig > 0 && (sig as usize) < NSIG
}

fn uncatchable(sig: c_int) -> bool {
    sig == SIGKILL || sig == SIGSTOP
}

pub fn current_sigmask() -> u64 {
    SIGNALS.lock().blocked
}

pub fn set_sigmask(mask: u64) {
    let unstoppable = (1u64 << SIGKILL) | (1u64 << SIGSTOP);
    SIGNALS.lock().blocked = mask & !unstoppable;
}

#[cfg_attr(target_os = "none", no_mangle)]
pub unsafe extern "C" fn sigemptyset(set: *mut SigsetT) -> c_int {
    if set.is_null() {
        return fail_i32(EINVAL);
    }
    *set = 0;
    0
}

#[cfg_attr(target_os = "none", no_mangle)]
pub unsafe extern "C" fn sigfillset(set: *mut SigsetT) -> c_int {
    if set.is_null() {
        return fail_i32(EINVAL);
    }
    *set = (1u64 << NSIG) - 2;
    0
}

#[cfg_attr(target_os = "none", no_mangle)]
pub unsafe extern "C" fn sigaddset(set: *mut SigsetT, signum: c_int) -> c_int {
    if set.is_null() || !valid_signum(signum) {
        return fail_i32(EINVAL);
    }
    *set |= 1u64 << (signum as u32);
    0
}

#[cfg_attr(target_os = "none", no_mangle)]
pub unsafe extern "C" fn sigdelset(set: *mut SigsetT, signum: c_int) -> c_int {
    if set.is_null() || !valid_signum(signum) {
        return fail_i32(EINVAL);
    }
    *set &= !(1u64 << (signum as u32));
    0
}

#[cfg_attr(target_os = "none", no_mangle)]
pub unsafe extern "C" fn sigismember(set: *const SigsetT, signum: c_int) -> c_int {
    if set.is_null() || !valid_signum(signum) {
        return fail_i32(EINVAL);
    }
    c_int::from((*set & (1u64 << (signum as u32))) != 0)
}

#[cfg_attr(target_os = "none", no_mangle)]
pub unsafe extern "C" fn sigprocmask(how: c_int, set: *const SigsetT, oldset: *mut SigsetT) -> c_int {
    let cur = current_sigmask();
    if !oldset.is_null() {
        *oldset = cur;
    }
    if !set.is_null() {
        let arg = *set;
        let next = match how {
            SIG_BLOCK => cur | arg,
            SIG_UNBLOCK => cur & !arg,
            SIG_SETMASK => arg,
            _ => return fail_i32(EINVAL),
        };
        set_sigmask(next);
    }
    0
}

#[cfg_attr(target_os = "none", no_mangle)]
pub unsafe extern "C" fn sigaction(signum: c_int, act: *const Sigaction, oldact: *mut Sigaction) -> c_int {
    if !valid_signum(signum) || (!act.is_null() && uncatchable(signum)) {
        return fail_i32(EINVAL);
    }
    let mut tbl = SIGNALS.lock();
    let idx = signum as usize;
    if !oldact.is_null() {
        *oldact = tbl.actions[idx];
    }
    if !act.is_null() {
        tbl.actions[idx] = *act;
    }
    0
}

#[cfg_attr(target_os = "none", no_mangle)]
pub unsafe extern "C" fn signal(signum: c_int, handler: usize) -> usize {
    if !valid_signum(signum) || uncatchable(signum) || handler == SIG_ERR {
        let _ = fail_i32(EINVAL);
        return SIG_ERR;
    }
    let mut tbl = SIGNALS.lock();
    let prev = tbl.actions[signum as usize].sa_handler;
    tbl.actions[signum as usize] = Sigaction { sa_handler: handler, sa_mask: 0, sa_flags: SA_RESTART };
    prev
}

/// Invoked by `abort()`: dispatches a custom `SIGABRT` handler if installed (even if returns; `siglongjmp` may jump out).
pub unsafe fn dispatch_sigabrt_on_abort() {
    let handler_opt = {
        let mut tbl = SIGNALS.lock();
        let act = tbl.actions[SIGABRT as usize];
        if act.sa_handler != SIG_DFL && act.sa_handler != SIG_IGN && act.sa_handler != SIG_ERR {
            if (act.sa_flags & SA_RESETHAND) != 0 {
                tbl.actions[SIGABRT as usize].sa_handler = SIG_DFL;
            }
            Some(act.sa_handler)
        } else {
            None
        }
    };
    if let Some(h) = handler_opt {
        let fn_ptr: unsafe extern "C" fn(c_int) = core::mem::transmute(h);
        fn_ptr(SIGABRT);
    }
}

#[cfg_attr(target_os = "none", no_mangle)]
pub unsafe extern "C" fn raise(sig: c_int) -> c_int {
    if !valid_signum(sig) {
        return fail_i32(EINVAL);
    }
    let bit = 1u64 << (sig as u32);
    let unstoppable = (1u64 << SIGKILL) | (1u64 << SIGSTOP);
    let (act, saved_mask) = {
        let mut tbl = SIGNALS.lock();
        if (tbl.blocked & bit) != 0 && !uncatchable(sig) {
            return 0;
        }
        let act = tbl.actions[sig as usize];
        let saved = tbl.blocked;
        if act.sa_handler != SIG_DFL && act.sa_handler != SIG_IGN {
            if (act.sa_flags & SA_RESETHAND) != 0 {
                tbl.actions[sig as usize].sa_handler = SIG_DFL;
            }
            let block_self = if (act.sa_flags & SA_NODEFER) != 0 { 0 } else { bit };
            tbl.blocked = (saved | act.sa_mask | block_self) & !unstoppable;
        }
        (act, saved)
    };
    match act.sa_handler {
        SIG_IGN => 0,
        SIG_DFL => match sig {
            SIGCHLD | SIGCONT => 0,
            _ => {
                crate::stdio_c::flush_all_streams();
                mind::process::exit_with((128 + (sig as u32)) & 0xFF)
            }
        },
        fn_addr => {
            let handler: unsafe extern "C" fn(c_int) = core::mem::transmute(fn_addr);
            handler(sig);
            set_sigmask(saved_mask);
            0
        }
    }
}

#[cfg_attr(target_os = "none", no_mangle)]
pub unsafe extern "C" fn kill(pid: c_int, sig: c_int) -> c_int {
    if sig < 0 || (sig as usize) >= NSIG {
        return fail_i32(EINVAL);
    }
    if pid == 0 || pid == getpid() {
        if sig == 0 { 0 } else { raise(sig) }
    } else if pid > 1 {
        if sig == 0 {
            if mind::process::alive(pid as u64) { 0 } else { fail_i32(ESRCH) }
        } else if sig == SIGKILL || sig == SIGTERM {
            crate::helper_c::mind_stop_helper(pid as u64)
        } else {
            fail_i32(ENOSYS)
        }
    } else {
        fail_i32(ENOSYS)
    }
}
