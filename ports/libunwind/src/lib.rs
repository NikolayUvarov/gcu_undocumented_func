#![cfg_attr(target_os = "none", no_std)]
#![allow(non_snake_case, non_camel_case_types, non_upper_case_globals)]
//! First-party `#![no_std]` Rust Itanium C++ ABI Level-1 unwind & bounded frame-pointer stack
//! walker (`ports/libunwind/`, `libunwind.a`, `<unwind.h>`, `<libunwind.h>`) for MIND Core ports
//! (`650-DEV-0013`).

use core::ffi::{c_char, c_int, c_void};
use core::ptr;

#[cfg(target_os = "none")]
extern "C" {
    fn __mind_posix_stack_top() -> usize;
    fn abort() -> !;
}

#[cfg(target_os = "none")]
#[panic_handler]
fn on_panic(_info: &core::panic::PanicInfo<'_>) -> ! {
    unsafe { abort() }
}

pub type _Unwind_Reason_Code = c_int;
pub type _Unwind_Action = c_int;
pub type _Unwind_Word = usize;
pub type _Unwind_Ptr = usize;
pub type _Unwind_Exception_Class = u64;

pub const _URC_NO_REASON: _Unwind_Reason_Code = 0;
pub const _URC_FOREIGN_EXCEPTION_CAUGHT: _Unwind_Reason_Code = 1;
pub const _URC_FATAL_PHASE2_ERROR: _Unwind_Reason_Code = 2;
pub const _URC_FATAL_PHASE1_ERROR: _Unwind_Reason_Code = 3;
pub const _URC_NORMAL_STOP: _Unwind_Reason_Code = 4;
pub const _URC_END_OF_STACK: _Unwind_Reason_Code = 5;
pub const _URC_CONTINUE_UNWIND: _Unwind_Reason_Code = 8;

pub const UNW_ESUCCESS: c_int = 0;
pub const UNW_EUNSPEC: c_int = -6540;
pub const UNW_EBADREG: c_int = -6542;
pub const UNW_EBADFRAME: c_int = -6546;
pub const UNW_EINVAL: c_int = -6547;
pub const UNW_ENOINFO: c_int = -6549;

pub const UNW_REG_IP: c_int = -1;
pub const UNW_REG_SP: c_int = -2;

pub type _Unwind_Exception_Cleanup_Fn =
    Option<unsafe extern "C" fn(_Unwind_Reason_Code, *mut _Unwind_Exception)>;

#[repr(C, align(16))]
pub struct _Unwind_Exception {
    pub exception_class: _Unwind_Exception_Class,
    pub exception_cleanup: _Unwind_Exception_Cleanup_Fn,
    pub private_1: _Unwind_Word,
    pub private_2: _Unwind_Word,
}

pub type _Unwind_Stop_Fn = Option<
    unsafe extern "C" fn(
        c_int,
        _Unwind_Action,
        _Unwind_Exception_Class,
        *mut _Unwind_Exception,
        *mut _Unwind_Context,
        *mut c_void,
    ) -> _Unwind_Reason_Code,
>;

pub type _Unwind_Trace_Fn =
    Option<unsafe extern "C" fn(*mut _Unwind_Context, *mut c_void) -> _Unwind_Reason_Code>;

#[repr(C)]
pub struct _Unwind_Context {
    ip: usize,
    cfa: usize,
    fp: usize,
    gr: [usize; 33],
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct unw_context_t {
    pub data: [u64; 8],
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct unw_cursor_t {
    // [0]=cur_fp, [1]=cur_ip, [2]=cur_sp(cfa), [3]=next_fp, [4]=stack_low, [5]=stack_high, [6]=valid
    pub data: [u64; 8],
}

#[repr(C)]
pub struct unw_proc_info_t {
    pub start_ip: usize,
    pub end_ip: usize,
    pub lsda: usize,
    pub handler: usize,
    pub gp: usize,
    pub flags: usize,
    pub format: c_int,
    pub unwind_info_size: c_int,
    pub unwind_info: *mut c_void,
}

#[inline(always)]
fn read_fp_and_sp() -> (usize, usize) {
    let fp: usize;
    let sp: usize;
    #[cfg(target_arch = "x86_64")]
    unsafe {
        core::arch::asm!(
            "mov {fp}, rbp",
            "mov {sp}, rsp",
            fp = out(reg) fp,
            sp = out(reg) sp,
            options(nomem, nostack, preserves_flags)
        );
    }
    #[cfg(target_arch = "aarch64")]
    unsafe {
        core::arch::asm!(
            "mov {fp}, x29",
            "mov {sp}, sp",
            fp = out(reg) fp,
            sp = out(reg) sp,
            options(nomem, nostack, preserves_flags)
        );
    }
    #[cfg(not(any(target_arch = "x86_64", target_arch = "aarch64")))]
    {
        fp = 0;
        sp = 0;
    }
    (fp, sp)
}

fn stack_window(cur_sp: usize) -> (usize, usize) {
    const MAX_SPAN: usize = 8 * 1024 * 1024;
    #[cfg(target_os = "none")]
    {
        let top = unsafe { __mind_posix_stack_top() };
        if top > cur_sp && (top - cur_sp) <= MAX_SPAN {
            return (cur_sp, top);
        }
    }
    (cur_sp, cur_sp.saturating_add(MAX_SPAN))
}

unsafe fn read_frame_pair(fp: usize, low: usize, high: usize) -> Option<(usize, usize)> {
    if fp == 0 || (fp & 7) != 0 || fp < low || fp.saturating_add(16) > high {
        return None;
    }
    let saved_fp = ptr::read(fp as *const usize);
    let raw_ip = ptr::read((fp + 8) as *const usize);
    #[cfg(target_arch = "aarch64")]
    let ret_ip = raw_ip & 0x0000_FFFF_FFFF_FFFF;
    #[cfg(not(target_arch = "aarch64"))]
    let ret_ip = raw_ip;
    if ret_ip < 0x1000 {
        return None;
    }
    Some((saved_fp, ret_ip))
}

// ============================================================================
// Itanium C++ ABI Level-1 Unwind (`<unwind.h>`)
// ============================================================================

#[cfg_attr(target_os = "none", no_mangle)]
pub unsafe extern "C" fn _Unwind_GetIP(context: *mut _Unwind_Context) -> _Unwind_Ptr {
    if context.is_null() {
        0
    } else {
        (*context).ip
    }
}

#[cfg_attr(target_os = "none", no_mangle)]
pub unsafe extern "C" fn _Unwind_GetIPInfo(
    context: *mut _Unwind_Context,
    ip_before_insn: *mut c_int,
) -> _Unwind_Ptr {
    if !ip_before_insn.is_null() {
        *ip_before_insn = 0;
    }
    _Unwind_GetIP(context)
}

#[cfg_attr(target_os = "none", no_mangle)]
pub unsafe extern "C" fn _Unwind_SetIP(context: *mut _Unwind_Context, new_value: _Unwind_Ptr) {
    if !context.is_null() {
        (*context).ip = new_value;
    }
}

#[cfg_attr(target_os = "none", no_mangle)]
pub unsafe extern "C" fn _Unwind_GetCFA(context: *mut _Unwind_Context) -> _Unwind_Word {
    if context.is_null() {
        0
    } else {
        (*context).cfa
    }
}

#[cfg_attr(target_os = "none", no_mangle)]
pub unsafe extern "C" fn _Unwind_GetGR(
    context: *mut _Unwind_Context,
    index: c_int,
) -> _Unwind_Word {
    if context.is_null() || !(0..33).contains(&index) {
        return 0;
    }
    (*context).gr[index as usize]
}

#[cfg_attr(target_os = "none", no_mangle)]
pub unsafe extern "C" fn _Unwind_SetGR(
    context: *mut _Unwind_Context,
    index: c_int,
    new_value: _Unwind_Word,
) {
    if !context.is_null() && (0..33).contains(&index) {
        (*context).gr[index as usize] = new_value;
    }
}

#[cfg_attr(target_os = "none", no_mangle)]
pub extern "C" fn _Unwind_GetLanguageSpecificData(_context: *mut _Unwind_Context) -> _Unwind_Ptr {
    0
}

#[cfg_attr(target_os = "none", no_mangle)]
pub extern "C" fn _Unwind_GetRegionStart(_context: *mut _Unwind_Context) -> _Unwind_Ptr {
    0
}

#[cfg_attr(target_os = "none", no_mangle)]
pub extern "C" fn _Unwind_FindEnclosingFunction(_pc: *mut c_void) -> *mut c_void {
    ptr::null_mut()
}

#[cfg_attr(target_os = "none", no_mangle)]
pub unsafe extern "C" fn _Unwind_DeleteException(exception_object: *mut _Unwind_Exception) {
    if !exception_object.is_null() {
        if let Some(cleanup) = (*exception_object).exception_cleanup {
            cleanup(_URC_FOREIGN_EXCEPTION_CAUGHT, exception_object);
        }
    }
}

#[cfg_attr(target_os = "none", no_mangle)]
pub extern "C" fn _Unwind_RaiseException(
    _exception_object: *mut _Unwind_Exception,
) -> _Unwind_Reason_Code {
    _URC_END_OF_STACK
}

#[cfg_attr(target_os = "none", no_mangle)]
pub extern "C" fn _Unwind_ForcedUnwind(
    _exception_object: *mut _Unwind_Exception,
    _stop: _Unwind_Stop_Fn,
    _stop_parameter: *mut c_void,
) -> _Unwind_Reason_Code {
    _URC_END_OF_STACK
}

#[cfg_attr(target_os = "none", no_mangle)]
pub unsafe extern "C" fn _Unwind_Resume(_exception_object: *mut _Unwind_Exception) -> ! {
    #[cfg(target_os = "none")]
    {
        abort()
    }
    #[cfg(not(target_os = "none"))]
    {
        std::process::abort()
    }
}

#[cfg_attr(target_os = "none", no_mangle)]
#[inline(never)]
pub unsafe extern "C" fn _Unwind_Backtrace(
    trace: _Unwind_Trace_Fn,
    trace_argument: *mut c_void,
) -> _Unwind_Reason_Code {
    let Some(cb) = trace else {
        return _URC_END_OF_STACK;
    };
    let (mut fp, sp) = read_fp_and_sp();
    let (low, high) = stack_window(sp);

    for _depth in 0..128 {
        let Some((next_fp, ret_ip)) = read_frame_pair(fp, low, high) else {
            break;
        };
        let cfa = fp.saturating_add(16);
        let mut ctx = _Unwind_Context {
            ip: ret_ip,
            cfa,
            fp,
            gr: [0; 33],
        };
        #[cfg(target_arch = "x86_64")]
        {
            ctx.gr[6] = next_fp; // RBP
            ctx.gr[7] = cfa; // RSP
            ctx.gr[16] = ret_ip; // RIP
        }
        #[cfg(target_arch = "aarch64")]
        {
            ctx.gr[29] = next_fp; // X29 (FP)
            ctx.gr[30] = ret_ip; // X30 (LR)
            ctx.gr[31] = cfa; // SP
            ctx.gr[32] = ret_ip; // PC
        }
        let code = cb(&mut ctx, trace_argument);
        if code != _URC_NO_REASON {
            return code;
        }
        if next_fp <= fp || (next_fp - fp) > 4 * 1024 * 1024 {
            break;
        }
        fp = next_fp;
    }
    _URC_END_OF_STACK
}

// ============================================================================
// Local Cursor Unwind (`<libunwind.h>`)
// ============================================================================

#[no_mangle]
#[inline(never)]
pub unsafe extern "C" fn unw_getcontext(ucp: *mut unw_context_t) -> c_int {
    if ucp.is_null() {
        return UNW_EINVAL;
    }
    let (callee_fp, callee_sp) = read_fp_and_sp();
    let (low, high) = stack_window(callee_sp);
    // Capture the CALLER's live `(caller_fp, caller_pc, caller_sp)` while `callee_fp` is still on
    // the stack; once `unw_getcontext` returns, `[callee_fp]` lies below the caller's `sp` and
    // will be overwritten by subsequent calls such as `unw_init_local`.
    let Some((caller_fp, caller_pc)) = read_frame_pair(callee_fp, low, high) else {
        (*ucp).data = [0; 8];
        return UNW_EBADFRAME;
    };
    let caller_sp = callee_fp.saturating_add(16);
    (*ucp).data = [
        caller_fp as u64,
        caller_pc as u64,
        caller_sp as u64,
        high as u64,
        0,
        0,
        0,
        1,
    ];
    UNW_ESUCCESS
}

#[no_mangle]
pub unsafe extern "C" fn unw_init_local(
    cursor: *mut unw_cursor_t,
    ucp: *mut unw_context_t,
) -> c_int {
    if cursor.is_null() || ucp.is_null() || (*ucp).data[7] != 1 {
        return UNW_EINVAL;
    }
    let caller_fp = (*ucp).data[0] as usize;
    let caller_pc = (*ucp).data[1] as usize;
    let caller_sp = (*ucp).data[2] as usize;
    let high = (*ucp).data[3] as usize;
    if caller_pc < 0x1000 {
        (*cursor).data = [0; 8];
        return UNW_EBADFRAME;
    }
    // Peek at the next frame above `caller_fp` (if any) without failing if `caller` is the top frame.
    let next_fp = read_frame_pair(caller_fp, caller_sp, high)
        .map(|(nfp, _)| nfp)
        .unwrap_or(0);
    (*cursor).data = [
        caller_fp as u64,
        caller_pc as u64,
        caller_sp as u64,
        next_fp as u64,
        caller_sp as u64,
        high as u64,
        1,
        0,
    ];
    UNW_ESUCCESS
}

#[no_mangle]
pub unsafe extern "C" fn unw_step(cursor: *mut unw_cursor_t) -> c_int {
    if cursor.is_null() {
        return UNW_EINVAL;
    }
    let c = &mut *cursor;
    if c.data[6] == 0 {
        return 0;
    }
    let prev_sp = c.data[2] as usize;
    let cur_fp = c.data[0] as usize;
    let low = c.data[4] as usize;
    let high = c.data[5] as usize;
    let Some((next_fp, ret_ip)) = read_frame_pair(cur_fp, low, high) else {
        c.data[6] = 0;
        return 0;
    };
    let next_sp = cur_fp.saturating_add(16);
    if next_sp <= prev_sp || (next_sp - prev_sp) > 4 * 1024 * 1024 {
        c.data[6] = 0;
        return 0;
    }
    c.data[0] = next_fp as u64;
    c.data[1] = ret_ip as u64;
    c.data[2] = next_sp as u64;
    c.data[3] = 0;
    1
}

#[no_mangle]
pub unsafe extern "C" fn unw_get_reg(
    cursor: *mut unw_cursor_t,
    regnum: c_int,
    valp: *mut usize,
) -> c_int {
    if cursor.is_null() || valp.is_null() {
        return UNW_EINVAL;
    }
    let c = &*cursor;
    if c.data[6] == 0 {
        return UNW_EBADFRAME;
    }
    let val = match regnum {
        UNW_REG_IP | 16 | 30 | 32 => c.data[1] as usize,
        UNW_REG_SP | 7 | 31 => c.data[2] as usize,
        6 | 29 => c.data[0] as usize,
        _ => return UNW_EBADREG,
    };
    *valp = val;
    UNW_ESUCCESS
}

#[no_mangle]
pub unsafe extern "C" fn unw_set_reg(
    cursor: *mut unw_cursor_t,
    regnum: c_int,
    val: usize,
) -> c_int {
    if cursor.is_null() {
        return UNW_EINVAL;
    }
    let c = &mut *cursor;
    if c.data[6] == 0 {
        return UNW_EBADFRAME;
    }
    match regnum {
        UNW_REG_IP | 16 | 30 | 32 => c.data[1] = val as u64,
        UNW_REG_SP | 7 | 31 => c.data[2] = val as u64,
        6 | 29 => c.data[0] = val as u64,
        _ => return UNW_EBADREG,
    }
    UNW_ESUCCESS
}

#[no_mangle]
pub unsafe extern "C" fn unw_get_proc_info(
    cursor: *mut unw_cursor_t,
    pip: *mut unw_proc_info_t,
) -> c_int {
    if cursor.is_null() || pip.is_null() {
        return UNW_EINVAL;
    }
    let c = &*cursor;
    if c.data[6] == 0 {
        return UNW_EBADFRAME;
    }
    *pip = unw_proc_info_t {
        start_ip: c.data[1] as usize,
        end_ip: c.data[1] as usize,
        lsda: 0,
        handler: 0,
        gp: 0,
        flags: 0,
        format: 0,
        unwind_info_size: 0,
        unwind_info: ptr::null_mut(),
    };
    UNW_ESUCCESS
}

#[no_mangle]
pub extern "C" fn unw_get_proc_name(
    _cursor: *mut unw_cursor_t,
    _bufp: *mut c_char,
    _len: usize,
    _offp: *mut usize,
) -> c_int {
    UNW_ENOINFO
}
