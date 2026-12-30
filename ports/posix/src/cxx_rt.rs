//! Itanium C++ ABI Level-II runtime (`ports/posix/src/cxx_rt.rs`) for C++23 code linked against
//! `libmind_posix.a` (`650-DEV-0002`, `650-DEV-0018`, `650-DEV-0020`):
//! - Global `operator new` / `operator delete` (throwing `std::bad_alloc`, `nothrow`, sized, and over-aligned);
//! - Futex-backed thread-safe static initialization guards (`__cxa_guard_*`) and `PT_TLS` `__cxa_thread_atexit`;
//! - Thread-local (`PT_TLS`) `__cxa_eh_globals`, heap + emergency-pool `__cxa_allocate_exception`, `__cxa_throw`,
//!   `__cxa_begin_catch`, `__cxa_end_catch`, `__cxa_rethrow`, `std::uncaught_exceptions()`, `std::exception_ptr`,
//!   `std::terminate()` / `__clang_call_terminate`, and `.gcc_except_table` LSDA v1 `__gxx_personality_v0`;
//! - Full Itanium RTTI descriptors (`__cxxabiv1::*type_info` + 24 C++23 fundamental types + `T*`/`const T*`),
//!   `__dynamic_cast` (single, multiple, cross-cast, and virtual diamond VMI inheritance), `__cxa_bad_cast`, and
//!   `__cxa_bad_typeid`.

use core::ffi::{c_char, c_int, c_void};
use core::ptr;
use core::sync::atomic::{AtomicBool, AtomicU32, AtomicU8, AtomicUsize, Ordering};
use mind::thread::{futex_wait, futex_wake};
use crate::crt::abort;
use crate::stdlib_c::{free, malloc, posix_memalign};

// ============================================================================
// Level-1 `<unwind.h>` FFI (provided by `ports/libunwind/` `libunwind.a`)
// ============================================================================

type UnwindReasonCode = c_int;
type UnwindAction = c_int;

const URC_NO_REASON: UnwindReasonCode = 0;
const URC_FATAL_PHASE2_ERROR: UnwindReasonCode = 2;
const URC_FATAL_PHASE1_ERROR: UnwindReasonCode = 3;
const URC_HANDLER_FOUND: UnwindReasonCode = 6;
const URC_INSTALL_CONTEXT: UnwindReasonCode = 7;
const URC_CONTINUE_UNWIND: UnwindReasonCode = 8;

const UA_SEARCH_PHASE: UnwindAction = 1;
const UA_CLEANUP_PHASE: UnwindAction = 2;
const UA_HANDLER_FRAME: UnwindAction = 4;
const UA_FORCE_UNWIND: UnwindAction = 8;

#[repr(C)]
pub struct UnwindContext {
    _opaque: [u8; 0],
}

#[repr(C, align(16))]
pub struct UnwindException {
    pub exception_class: u64,
    pub exception_cleanup: Option<unsafe extern "C" fn(UnwindReasonCode, *mut UnwindException)>,
    pub private_1: usize,
    pub private_2: usize,
}

extern "C" {
    fn _Unwind_RaiseException(exc: *mut UnwindException) -> UnwindReasonCode;
    fn _Unwind_Resume_or_Rethrow(exc: *mut UnwindException) -> UnwindReasonCode;
    fn _Unwind_GetLanguageSpecificData(ctx: *mut UnwindContext) -> usize;
    fn _Unwind_GetRegionStart(ctx: *mut UnwindContext) -> usize;
    fn _Unwind_GetIPInfo(ctx: *mut UnwindContext, ip_before_insn: *mut c_int) -> usize;
    fn _Unwind_SetGR(ctx: *mut UnwindContext, index: c_int, val: usize);
    fn _Unwind_SetIP(ctx: *mut UnwindContext, val: usize);
}

// ============================================================================
// Global `operator new` / `operator delete` & Virtual / Static Guards
// ============================================================================

#[no_mangle]
pub unsafe extern "C" fn _Znwm(size: usize) -> *mut c_void {
    let p = malloc(size.max(1));
    if p.is_null() {
        __cxa_throw_bad_alloc();
    }
    p
}

#[no_mangle]
pub unsafe extern "C" fn _Znam(size: usize) -> *mut c_void {
    _Znwm(size)
}

#[no_mangle]
pub unsafe extern "C" fn _ZnwmRKSt9nothrow_t(size: usize, _tag: *const c_void) -> *mut c_void {
    malloc(size.max(1))
}

#[no_mangle]
pub unsafe extern "C" fn _ZnamRKSt9nothrow_t(size: usize, _tag: *const c_void) -> *mut c_void {
    malloc(size.max(1))
}

#[no_mangle]
pub unsafe extern "C" fn _ZnwmSt11align_val_t(size: usize, align: usize) -> *mut c_void {
    let mut out: *mut c_void = ptr::null_mut();
    let eff_align = align.max(core::mem::size_of::<usize>()).next_power_of_two();
    if posix_memalign(&mut out, eff_align, size.max(1)) != 0 || out.is_null() {
        __cxa_throw_bad_alloc();
    }
    out
}

#[no_mangle]
pub unsafe extern "C" fn _ZnamSt11align_val_t(size: usize, align: usize) -> *mut c_void {
    _ZnwmSt11align_val_t(size, align)
}

#[no_mangle]
pub unsafe extern "C" fn _ZnwmSt11align_val_tRKSt9nothrow_t(
    size: usize,
    align: usize,
    _tag: *const c_void,
) -> *mut c_void {
    let mut out: *mut c_void = ptr::null_mut();
    let eff_align = align.max(core::mem::size_of::<usize>()).next_power_of_two();
    if posix_memalign(&mut out, eff_align, size.max(1)) != 0 {
        return ptr::null_mut();
    }
    out
}

#[no_mangle]
pub unsafe extern "C" fn _ZnamSt11align_val_tRKSt9nothrow_t(
    size: usize,
    align: usize,
    tag: *const c_void,
) -> *mut c_void {
    _ZnwmSt11align_val_tRKSt9nothrow_t(size, align, tag)
}

#[no_mangle]
pub unsafe extern "C" fn _ZdlPv(ptr: *mut c_void) {
    free(ptr);
}

#[no_mangle]
pub unsafe extern "C" fn _ZdaPv(ptr: *mut c_void) {
    free(ptr);
}

#[no_mangle]
pub unsafe extern "C" fn _ZdlPvRKSt9nothrow_t(ptr: *mut c_void, _tag: *const c_void) {
    free(ptr);
}

#[no_mangle]
pub unsafe extern "C" fn _ZdaPvRKSt9nothrow_t(ptr: *mut c_void, _tag: *const c_void) {
    free(ptr);
}

#[no_mangle]
pub unsafe extern "C" fn _ZdlPvm(ptr: *mut c_void, _size: usize) {
    free(ptr);
}

#[no_mangle]
pub unsafe extern "C" fn _ZdaPvm(ptr: *mut c_void, _size: usize) {
    free(ptr);
}

#[no_mangle]
pub unsafe extern "C" fn _ZdlPvSt11align_val_t(ptr: *mut c_void, _align: usize) {
    free(ptr);
}

#[no_mangle]
pub unsafe extern "C" fn _ZdaPvSt11align_val_t(ptr: *mut c_void, _align: usize) {
    free(ptr);
}

#[no_mangle]
pub unsafe extern "C" fn _ZdlPvmSt11align_val_t(ptr: *mut c_void, _size: usize, _align: usize) {
    free(ptr);
}

#[no_mangle]
pub unsafe extern "C" fn _ZdaPvmSt11align_val_t(ptr: *mut c_void, _size: usize, _align: usize) {
    free(ptr);
}

#[no_mangle]
pub unsafe extern "C" fn __cxa_pure_virtual() -> ! {
    mind::process::log(b"PURE VIRTUAL CALL\n");
    abort()
}

#[no_mangle]
pub unsafe extern "C" fn __cxa_deleted_virtual() -> ! {
    mind::process::log(b"DELETED VIRTUAL CALL\n");
    abort()
}

#[no_mangle]
pub unsafe extern "C" fn __cxa_guard_acquire(guard: *mut u64) -> c_int {
    let done = &*(guard as *const AtomicU8);
    if done.load(Ordering::Acquire) != 0 {
        return 0;
    }
    let lock = &*((guard as *const AtomicU32).add(1));
    loop {
        if done.load(Ordering::Acquire) != 0 {
            return 0;
        }
        match lock.compare_exchange(0, 1, Ordering::Acquire, Ordering::Acquire) {
            Ok(_) => {
                if done.load(Ordering::Acquire) != 0 {
                    lock.store(3, Ordering::Release);
                    let _ = futex_wake(lock, usize::MAX);
                    return 0;
                }
                return 1;
            }
            Err(1) => {
                let _ = lock.compare_exchange(1, 2, Ordering::Relaxed, Ordering::Relaxed);
                let _ = futex_wait(lock, 2, 0);
            }
            Err(2) => {
                let _ = futex_wait(lock, 2, 0);
            }
            Err(_) => {
                if done.load(Ordering::Acquire) != 0 {
                    return 0;
                }
                core::hint::spin_loop();
            }
        }
    }
}

#[no_mangle]
pub unsafe extern "C" fn __cxa_guard_release(guard: *mut u64) {
    let done = &*(guard as *const AtomicU8);
    let lock = &*((guard as *const AtomicU32).add(1));
    done.store(1, Ordering::Release);
    if lock.swap(3, Ordering::Release) == 2 {
        let _ = futex_wake(lock, usize::MAX);
    }
}

#[no_mangle]
pub unsafe extern "C" fn __cxa_guard_abort(guard: *mut u64) {
    let lock = &*((guard as *const AtomicU32).add(1));
    if lock.swap(0, Ordering::Release) == 2 {
        let _ = futex_wake(lock, 1);
    }
}

#[no_mangle]
pub unsafe extern "C" fn __cxa_thread_atexit_impl(
    func: Option<unsafe extern "C" fn(*mut c_void)>,
    obj: *mut c_void,
    _dso_symbol: *mut c_void,
) -> c_int {
    let Some(f) = func else {
        return 0;
    };
    crate::pthread_c::register_cxa_thread_dtor(f, obj)
}

#[no_mangle]
pub unsafe extern "C" fn __cxa_thread_atexit(
    func: Option<unsafe extern "C" fn(*mut c_void)>,
    obj: *mut c_void,
    dso_symbol: *mut c_void,
) -> c_int {
    __cxa_thread_atexit_impl(func, obj, dso_symbol)
}

#[no_mangle]
pub unsafe extern "C" fn __cxa_demangle(
    _mangled_name: *const c_char,
    _output_buffer: *mut c_char,
    _length: *mut usize,
    status: *mut c_int,
) -> *mut c_char {
    if !status.is_null() {
        *status = -2;
    }
    ptr::null_mut()
}

// ============================================================================
// Itanium C++ ABI RTTI Descriptors & `__dynamic_cast`
// ============================================================================

#[repr(C)]
pub struct TypeInfo {
    pub vptr: *const c_void,
    pub name: *const u8,
}
unsafe impl Sync for TypeInfo {}

#[repr(C)]
pub struct SiClassTypeInfo {
    pub base: TypeInfo,
    pub base_type: *const TypeInfo,
}
unsafe impl Sync for SiClassTypeInfo {}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct BaseClassTypeInfo {
    pub base_type: *const TypeInfo,
    pub offset_flags: isize,
}
unsafe impl Sync for BaseClassTypeInfo {}

const BASE_VIRTUAL_MASK: isize = 0x1;
const BASE_PUBLIC_MASK: isize = 0x2;
const BASE_OFFSET_SHIFT: u32 = 8;

#[repr(C)]
pub struct VmiClassTypeInfoHeader {
    pub base: TypeInfo,
    pub flags: u32,
    pub base_count: u32,
    pub base_info: [BaseClassTypeInfo; 1],
}
unsafe impl Sync for VmiClassTypeInfoHeader {}

#[repr(C)]
pub struct PbaseTypeInfo {
    pub base: TypeInfo,
    pub flags: u32,
    pub pointee: *const TypeInfo,
}
unsafe impl Sync for PbaseTypeInfo {}

const PBASE_CONST_MASK: u32 = 0x1;
const PBASE_VOLATILE_MASK: u32 = 0x2;
const PBASE_CV_MASK: u32 = PBASE_CONST_MASK | PBASE_VOLATILE_MASK;
const PBASE_INCOMPLETE_MASK: u32 = 0x8;
const PBASE_INCOMPLETE_CLASS_MASK: u32 = 0x10;

#[repr(C)]
pub struct TypeInfoVtable {
    pub offset_to_top: isize,
    pub typeinfo: *const TypeInfo,
    pub complete_dtor: unsafe extern "C" fn(*mut c_void),
    pub deleting_dtor: unsafe extern "C" fn(*mut c_void),
}
unsafe impl Sync for TypeInfoVtable {}

unsafe extern "C" fn rtti_noop_dtor(_this: *mut c_void) {}
unsafe extern "C" fn rtti_deleting_dtor(this: *mut c_void) {
    free(this);
}

#[no_mangle]
pub static _ZTSSt9type_info: [u8; 13] = *b"St9type_info\0";

#[no_mangle]
pub static _ZTVSt9type_info: TypeInfoVtable = TypeInfoVtable {
    offset_to_top: 0,
    typeinfo: ptr::addr_of!(_ZTISt9type_info),
    complete_dtor: rtti_noop_dtor,
    deleting_dtor: rtti_deleting_dtor,
};

#[no_mangle]
pub static _ZTISt9type_info: TypeInfo = TypeInfo {
    vptr: ptr::addr_of!(_ZTVN10__cxxabiv117__class_type_infoE.complete_dtor) as *const c_void,
    name: _ZTSSt9type_info.as_ptr(),
};

macro_rules! define_meta_type_info {
    ($vtable_sym:ident, $ti_sym:ident, $ts_sym:ident, $name_bytes:literal, $parent_ti:ident) => {
        #[no_mangle]
        pub static $ts_sym: [u8; $name_bytes.len()] = *$name_bytes;

        #[no_mangle]
        pub static $vtable_sym: TypeInfoVtable = TypeInfoVtable {
            offset_to_top: 0,
            typeinfo: ptr::addr_of!($ti_sym.base),
            complete_dtor: rtti_noop_dtor,
            deleting_dtor: rtti_deleting_dtor,
        };

        #[no_mangle]
        pub static $ti_sym: SiClassTypeInfo = SiClassTypeInfo {
            base: TypeInfo {
                vptr: ptr::addr_of!(_ZTVN10__cxxabiv120__si_class_type_infoE.complete_dtor)
                    as *const c_void,
                name: $ts_sym.as_ptr(),
            },
            base_type: ptr::addr_of!($parent_ti) as *const TypeInfo,
        };
    };
}

define_meta_type_info!(
    _ZTVN10__cxxabiv123__fundamental_type_infoE,
    _ZTIN10__cxxabiv123__fundamental_type_infoE,
    _ZTSN10__cxxabiv123__fundamental_type_infoE,
    b"N10__cxxabiv123__fundamental_type_infoE\0",
    _ZTISt9type_info
);
define_meta_type_info!(
    _ZTVN10__cxxabiv117__array_type_infoE,
    _ZTIN10__cxxabiv117__array_type_infoE,
    _ZTSN10__cxxabiv117__array_type_infoE,
    b"N10__cxxabiv117__array_type_infoE\0",
    _ZTISt9type_info
);
define_meta_type_info!(
    _ZTVN10__cxxabiv120__function_type_infoE,
    _ZTIN10__cxxabiv120__function_type_infoE,
    _ZTSN10__cxxabiv120__function_type_infoE,
    b"N10__cxxabiv120__function_type_infoE\0",
    _ZTISt9type_info
);
define_meta_type_info!(
    _ZTVN10__cxxabiv116__enum_type_infoE,
    _ZTIN10__cxxabiv116__enum_type_infoE,
    _ZTSN10__cxxabiv116__enum_type_infoE,
    b"N10__cxxabiv116__enum_type_infoE\0",
    _ZTISt9type_info
);
define_meta_type_info!(
    _ZTVN10__cxxabiv117__class_type_infoE,
    _ZTIN10__cxxabiv117__class_type_infoE,
    _ZTSN10__cxxabiv117__class_type_infoE,
    b"N10__cxxabiv117__class_type_infoE\0",
    _ZTISt9type_info
);
define_meta_type_info!(
    _ZTVN10__cxxabiv120__si_class_type_infoE,
    _ZTIN10__cxxabiv120__si_class_type_infoE,
    _ZTSN10__cxxabiv120__si_class_type_infoE,
    b"N10__cxxabiv120__si_class_type_infoE\0",
    _ZTIN10__cxxabiv117__class_type_infoE
);
define_meta_type_info!(
    _ZTVN10__cxxabiv121__vmi_class_type_infoE,
    _ZTIN10__cxxabiv121__vmi_class_type_infoE,
    _ZTSN10__cxxabiv121__vmi_class_type_infoE,
    b"N10__cxxabiv121__vmi_class_type_infoE\0",
    _ZTIN10__cxxabiv117__class_type_infoE
);
define_meta_type_info!(
    _ZTVN10__cxxabiv117__pbase_type_infoE,
    _ZTIN10__cxxabiv117__pbase_type_infoE,
    _ZTSN10__cxxabiv117__pbase_type_infoE,
    b"N10__cxxabiv117__pbase_type_infoE\0",
    _ZTISt9type_info
);
define_meta_type_info!(
    _ZTVN10__cxxabiv119__pointer_type_infoE,
    _ZTIN10__cxxabiv119__pointer_type_infoE,
    _ZTSN10__cxxabiv119__pointer_type_infoE,
    b"N10__cxxabiv119__pointer_type_infoE\0",
    _ZTIN10__cxxabiv117__pbase_type_infoE
);
define_meta_type_info!(
    _ZTVN10__cxxabiv129__pointer_to_member_type_infoE,
    _ZTIN10__cxxabiv129__pointer_to_member_type_infoE,
    _ZTSN10__cxxabiv129__pointer_to_member_type_infoE,
    b"N10__cxxabiv129__pointer_to_member_type_infoE\0",
    _ZTIN10__cxxabiv117__pbase_type_infoE
);

macro_rules! define_fundamental_rtti {
    ($(($ti:ident, $ts:ident, $pti:ident, $pts:ident, $pkti:ident, $pkts:ident, $n:literal, $pn:literal, $pkn:literal)),+ $(,)?) => {
        $(
            #[no_mangle]
            pub static $ts: [u8; $n.len()] = *$n;
            #[no_mangle]
            pub static $ti: TypeInfo = TypeInfo {
                vptr: ptr::addr_of!(_ZTVN10__cxxabiv123__fundamental_type_infoE.complete_dtor) as *const c_void,
                name: $ts.as_ptr(),
            };
            #[no_mangle]
            pub static $pts: [u8; $pn.len()] = *$pn;
            #[no_mangle]
            pub static $pti: PbaseTypeInfo = PbaseTypeInfo {
                base: TypeInfo {
                    vptr: ptr::addr_of!(_ZTVN10__cxxabiv119__pointer_type_infoE.complete_dtor) as *const c_void,
                    name: $pts.as_ptr(),
                },
                flags: 0,
                pointee: ptr::addr_of!($ti),
            };
            #[no_mangle]
            pub static $pkts: [u8; $pkn.len()] = *$pkn;
            #[no_mangle]
            pub static $pkti: PbaseTypeInfo = PbaseTypeInfo {
                base: TypeInfo {
                    vptr: ptr::addr_of!(_ZTVN10__cxxabiv119__pointer_type_infoE.complete_dtor) as *const c_void,
                    name: $pkts.as_ptr(),
                },
                flags: PBASE_CONST_MASK,
                pointee: ptr::addr_of!($ti),
            };
        )+
    };
}

define_fundamental_rtti!(
    (_ZTIv, _ZTSv, _ZTIPv, _ZTSPv, _ZTIPKv, _ZTSPKv, b"v\0", b"Pv\0", b"PKv\0"),
    (_ZTIw, _ZTSw, _ZTIPw, _ZTSPw, _ZTIPKw, _ZTSPKw, b"w\0", b"Pw\0", b"PKw\0"),
    (_ZTIb, _ZTSb, _ZTIPb, _ZTSPb, _ZTIPKb, _ZTSPKb, b"b\0", b"Pb\0", b"PKb\0"),
    (_ZTIc, _ZTSc, _ZTIPc, _ZTSPc, _ZTIPKc, _ZTSPKc, b"c\0", b"Pc\0", b"PKc\0"),
    (_ZTIa, _ZTSa, _ZTIPa, _ZTSPa, _ZTIPKa, _ZTSPKa, b"a\0", b"Pa\0", b"PKa\0"),
    (_ZTIh, _ZTSh, _ZTIPh, _ZTSPh, _ZTIPKh, _ZTSPKh, b"h\0", b"Ph\0", b"PKh\0"),
    (_ZTIs, _ZTSs, _ZTIPs, _ZTSPs, _ZTIPKs, _ZTSPKs, b"s\0", b"Ps\0", b"PKs\0"),
    (_ZTIt, _ZTSt, _ZTIPt, _ZTSPt, _ZTIPKt, _ZTSPKt, b"t\0", b"Pt\0", b"PKt\0"),
    (_ZTIi, _ZTSi, _ZTIPi, _ZTSPi, _ZTIPKi, _ZTSPKi, b"i\0", b"Pi\0", b"PKi\0"),
    (_ZTIj, _ZTSj, _ZTIPj, _ZTSPj, _ZTIPKj, _ZTSPKj, b"j\0", b"Pj\0", b"PKj\0"),
    (_ZTIl, _ZTSl, _ZTIPl, _ZTSPl, _ZTIPKl, _ZTSPKl, b"l\0", b"Pl\0", b"PKl\0"),
    (_ZTIm, _ZTSm, _ZTIPm, _ZTSPm, _ZTIPKm, _ZTSPKm, b"m\0", b"Pm\0", b"PKm\0"),
    (_ZTIx, _ZTSx, _ZTIPx, _ZTSPx, _ZTIPKx, _ZTSPKx, b"x\0", b"Px\0", b"PKx\0"),
    (_ZTIy, _ZTSy, _ZTIPy, _ZTSPy, _ZTIPKy, _ZTSPKy, b"y\0", b"Py\0", b"PKy\0"),
    (_ZTIn, _ZTSn, _ZTIPn, _ZTSPn, _ZTIPKn, _ZTSPKn, b"n\0", b"Pn\0", b"PKn\0"),
    (_ZTIo, _ZTSo, _ZTIPo, _ZTSPo, _ZTIPKo, _ZTSPKo, b"o\0", b"Po\0", b"PKo\0"),
    (_ZTIf, _ZTSf, _ZTIPf, _ZTSPf, _ZTIPKf, _ZTSPKf, b"f\0", b"Pf\0", b"PKf\0"),
    (_ZTId, _ZTSd, _ZTIPd, _ZTSPd, _ZTIPKd, _ZTSPKd, b"d\0", b"Pd\0", b"PKd\0"),
    (_ZTIe, _ZTSe, _ZTIPe, _ZTSPe, _ZTIPKe, _ZTSPKe, b"e\0", b"Pe\0", b"PKe\0"),
    (_ZTIg, _ZTSg, _ZTIPg, _ZTSPg, _ZTIPKg, _ZTSPKg, b"g\0", b"Pg\0", b"PKg\0"),
    (_ZTIDi, _ZTSDi, _ZTIPDi, _ZTSPDi, _ZTIPKDi, _ZTSPKDi, b"Di\0", b"PDi\0", b"PKDi\0"),
    (_ZTIDs, _ZTSDs, _ZTIPDs, _ZTSPDs, _ZTIPKDs, _ZTSPKDs, b"Ds\0", b"PDs\0", b"PKDs\0"),
    (_ZTIDu, _ZTSDu, _ZTIPDu, _ZTSPDu, _ZTIPKDu, _ZTSPKDu, b"Du\0", b"PDu\0", b"PKDu\0"),
    (_ZTIDn, _ZTSDn, _ZTIPDn, _ZTSPDn, _ZTIPKDn, _ZTSPKDn, b"Dn\0", b"PDn\0", b"PKDn\0"),
);

#[derive(Clone, Copy, PartialEq, Eq)]
enum RttiKind {
    Fundamental,
    Array,
    Function,
    Enum,
    Class,
    SiClass,
    VmiClass,
    Pointer,
    PointerToMember,
    Other,
}

#[inline]
unsafe fn cstr_eq(mut a: *const u8, mut b: *const u8) -> bool {
    if a == b {
        return true;
    }
    if a.is_null() || b.is_null() {
        return false;
    }
    loop {
        let ca = *a;
        let cb = *b;
        if ca != cb {
            return false;
        }
        if ca == 0 {
            return true;
        }
        a = a.add(1);
        b = b.add(1);
    }
}

#[inline]
unsafe fn same_type(a: *const TypeInfo, b: *const TypeInfo) -> bool {
    if a == b {
        return true;
    }
    if a.is_null() || b.is_null() {
        return false;
    }
    let na = (*a).name;
    let nb = (*b).name;
    if na == nb {
        return !na.is_null();
    }
    if na.is_null() || nb.is_null() || *na == b'*' || *nb == b'*' {
        return false;
    }
    cstr_eq(na, nb)
}

unsafe fn classify_rtti(ti: *const TypeInfo) -> RttiKind {
    if ti.is_null() || (*ti).vptr.is_null() {
        return RttiKind::Other;
    }
    let vp = (*ti).vptr;
    if vp == ptr::addr_of!(_ZTVN10__cxxabiv117__class_type_infoE.complete_dtor) as *const c_void {
        return RttiKind::Class;
    }
    if vp == ptr::addr_of!(_ZTVN10__cxxabiv120__si_class_type_infoE.complete_dtor) as *const c_void {
        return RttiKind::SiClass;
    }
    if vp == ptr::addr_of!(_ZTVN10__cxxabiv121__vmi_class_type_infoE.complete_dtor) as *const c_void
    {
        return RttiKind::VmiClass;
    }
    if vp == ptr::addr_of!(_ZTVN10__cxxabiv119__pointer_type_infoE.complete_dtor) as *const c_void {
        return RttiKind::Pointer;
    }
    if vp
        == ptr::addr_of!(_ZTVN10__cxxabiv123__fundamental_type_infoE.complete_dtor) as *const c_void
    {
        return RttiKind::Fundamental;
    }
    if vp == ptr::addr_of!(_ZTVN10__cxxabiv116__enum_type_infoE.complete_dtor) as *const c_void {
        return RttiKind::Enum;
    }
    if vp == ptr::addr_of!(_ZTVN10__cxxabiv117__array_type_infoE.complete_dtor) as *const c_void {
        return RttiKind::Array;
    }
    if vp == ptr::addr_of!(_ZTVN10__cxxabiv120__function_type_infoE.complete_dtor) as *const c_void
    {
        return RttiKind::Function;
    }
    if vp
        == ptr::addr_of!(_ZTVN10__cxxabiv129__pointer_to_member_type_infoE.complete_dtor)
            as *const c_void
    {
        return RttiKind::PointerToMember;
    }

    // Fallback when `--allow-multiple-definition` resolved a vtable in another archive: inspect `vptr[-1]`.
    let meta_ti = *((vp as *const *const TypeInfo).offset(-1));
    if meta_ti.is_null() || (*meta_ti).name.is_null() {
        return RttiKind::Other;
    }
    let mname = (*meta_ti).name;
    if cstr_eq(mname, _ZTSN10__cxxabiv117__class_type_infoE.as_ptr()) {
        RttiKind::Class
    } else if cstr_eq(mname, _ZTSN10__cxxabiv120__si_class_type_infoE.as_ptr()) {
        RttiKind::SiClass
    } else if cstr_eq(mname, _ZTSN10__cxxabiv121__vmi_class_type_infoE.as_ptr()) {
        RttiKind::VmiClass
    } else if cstr_eq(mname, _ZTSN10__cxxabiv119__pointer_type_infoE.as_ptr()) {
        RttiKind::Pointer
    } else if cstr_eq(mname, _ZTSN10__cxxabiv123__fundamental_type_infoE.as_ptr()) {
        RttiKind::Fundamental
    } else if cstr_eq(mname, _ZTSN10__cxxabiv120__function_type_infoE.as_ptr()) {
        RttiKind::Function
    } else if cstr_eq(mname, _ZTSN10__cxxabiv129__pointer_to_member_type_infoE.as_ptr()) {
        RttiKind::PointerToMember
    } else {
        RttiKind::Other
    }
}

#[inline]
unsafe fn is_class_kind(ti: *const TypeInfo) -> bool {
    matches!(classify_rtti(ti), RttiKind::Class | RttiKind::SiClass | RttiKind::VmiClass)
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum BaseMatch {
    NotFound,
    Found(*const u8),
    Ambiguous,
}

unsafe fn find_public_base(
    cur_ptr: *const u8,
    cur_ti: *const TypeInfo,
    dst_ti: *const TypeInfo,
    depth: usize,
) -> BaseMatch {
    if cur_ti.is_null() || dst_ti.is_null() || depth > 32 {
        return BaseMatch::NotFound;
    }
    if same_type(cur_ti, dst_ti) {
        return BaseMatch::Found(cur_ptr);
    }
    match classify_rtti(cur_ti) {
        RttiKind::SiClass => {
            let si = &*(cur_ti as *const SiClassTypeInfo);
            find_public_base(cur_ptr, si.base_type, dst_ti, depth + 1)
        }
        RttiKind::VmiClass => {
            let vmi = &*(cur_ti as *const VmiClassTypeInfoHeader);
            let bases = ptr::addr_of!(vmi.base_info) as *const BaseClassTypeInfo;
            let count = (vmi.base_count as usize).min(64);
            let mut acc = BaseMatch::NotFound;
            for i in 0..count {
                let b = *bases.add(i);
                if (b.offset_flags & BASE_PUBLIC_MASK) == 0 {
                    continue;
                }
                let raw_off = b.offset_flags >> BASE_OFFSET_SHIFT;
                let sub_ptr = if cur_ptr.is_null() {
                    ptr::null()
                } else if (b.offset_flags & BASE_VIRTUAL_MASK) != 0 {
                    let vtable = *(cur_ptr as *const *const u8);
                    if vtable.is_null() {
                        continue;
                    }
                    let vbase_off = ptr::read_unaligned(vtable.offset(raw_off) as *const isize);
                    cur_ptr.offset(vbase_off)
                } else {
                    cur_ptr.offset(raw_off)
                };
                match (acc, find_public_base(sub_ptr, b.base_type, dst_ti, depth + 1)) {
                    (_, BaseMatch::NotFound) => {}
                    (BaseMatch::NotFound, m) => acc = m,
                    (BaseMatch::Ambiguous, _) | (_, BaseMatch::Ambiguous) => {
                        acc = BaseMatch::Ambiguous;
                    }
                    (BaseMatch::Found(p1), BaseMatch::Found(p2)) => {
                        if !cur_ptr.is_null() && p1 == p2 {
                            acc = BaseMatch::Found(p1);
                        } else {
                            acc = BaseMatch::Ambiguous;
                        }
                    }
                }
            }
            acc
        }
        _ => BaseMatch::NotFound,
    }
}

/// Type-only check for null-pointer conversions (`Derived* nullptr -> Base* nullptr`).
unsafe fn is_unambiguous_public_base_of_null(
    cur_ti: *const TypeInfo,
    dst_ti: *const TypeInfo,
    depth: usize,
) -> (u8, bool) {
    // Returns `(match_count, all_virtual)`.
    if cur_ti.is_null() || dst_ti.is_null() || depth > 32 {
        return (0, true);
    }
    if same_type(cur_ti, dst_ti) {
        return (1, false);
    }
    match classify_rtti(cur_ti) {
        RttiKind::SiClass => {
            let si = &*(cur_ti as *const SiClassTypeInfo);
            is_unambiguous_public_base_of_null(si.base_type, dst_ti, depth + 1)
        }
        RttiKind::VmiClass => {
            let vmi = &*(cur_ti as *const VmiClassTypeInfoHeader);
            let bases = ptr::addr_of!(vmi.base_info) as *const BaseClassTypeInfo;
            let count = (vmi.base_count as usize).min(64);
            let mut non_virt_hits = 0u8;
            let mut saw_virt = false;
            for i in 0..count {
                let b = *bases.add(i);
                if (b.offset_flags & BASE_PUBLIC_MASK) == 0 {
                    continue;
                }
                let is_v = (b.offset_flags & BASE_VIRTUAL_MASK) != 0;
                let (cnt, sub_v) =
                    is_unambiguous_public_base_of_null(b.base_type, dst_ti, depth + 1);
                if cnt > 1 {
                    return (2, false);
                }
                if cnt == 1 {
                    if is_v || sub_v {
                        saw_virt = true;
                    } else {
                        non_virt_hits = non_virt_hits.saturating_add(1);
                    }
                }
            }
            let total = non_virt_hits.saturating_add(u8::from(saw_virt));
            (total, non_virt_hits == 0 && saw_virt)
        }
        _ => (0, true),
    }
}

unsafe fn contains_public_subobject(
    cur_ptr: *const u8,
    cur_ti: *const TypeInfo,
    target_ptr: *const u8,
    target_ti: *const TypeInfo,
    depth: usize,
) -> bool {
    if cur_ptr.is_null() || cur_ti.is_null() || depth > 32 {
        return false;
    }
    if cur_ptr == target_ptr && same_type(cur_ti, target_ti) {
        return true;
    }
    match classify_rtti(cur_ti) {
        RttiKind::SiClass => {
            let si = &*(cur_ti as *const SiClassTypeInfo);
            contains_public_subobject(cur_ptr, si.base_type, target_ptr, target_ti, depth + 1)
        }
        RttiKind::VmiClass => {
            let vmi = &*(cur_ti as *const VmiClassTypeInfoHeader);
            let bases = ptr::addr_of!(vmi.base_info) as *const BaseClassTypeInfo;
            let count = (vmi.base_count as usize).min(64);
            for i in 0..count {
                let b = *bases.add(i);
                if (b.offset_flags & BASE_PUBLIC_MASK) == 0 {
                    continue;
                }
                let raw_off = b.offset_flags >> BASE_OFFSET_SHIFT;
                let sub_ptr = if (b.offset_flags & BASE_VIRTUAL_MASK) != 0 {
                    let vtable = *(cur_ptr as *const *const u8);
                    if vtable.is_null() {
                        continue;
                    }
                    let vbase_off = ptr::read_unaligned(vtable.offset(raw_off) as *const isize);
                    cur_ptr.offset(vbase_off)
                } else {
                    cur_ptr.offset(raw_off)
                };
                if contains_public_subobject(
                    sub_ptr,
                    b.base_type,
                    target_ptr,
                    target_ti,
                    depth + 1,
                ) {
                    return true;
                }
            }
            false
        }
        _ => false,
    }
}

unsafe fn find_downcast_containing_src(
    cur_ptr: *const u8,
    cur_ti: *const TypeInfo,
    dst_ti: *const TypeInfo,
    src_ptr: *const u8,
    src_ti: *const TypeInfo,
    depth: usize,
) -> BaseMatch {
    if cur_ptr.is_null() || cur_ti.is_null() || depth > 32 {
        return BaseMatch::NotFound;
    }
    let mut acc = BaseMatch::NotFound;
    if same_type(cur_ti, dst_ti) && contains_public_subobject(cur_ptr, cur_ti, src_ptr, src_ti, 0)
    {
        acc = BaseMatch::Found(cur_ptr);
    }
    match classify_rtti(cur_ti) {
        RttiKind::SiClass => {
            let si = &*(cur_ti as *const SiClassTypeInfo);
            match (
                acc,
                find_downcast_containing_src(
                    cur_ptr,
                    si.base_type,
                    dst_ti,
                    src_ptr,
                    src_ti,
                    depth + 1,
                ),
            ) {
                (BaseMatch::NotFound, m) => m,
                (m, BaseMatch::NotFound) => m,
                (BaseMatch::Found(p1), BaseMatch::Found(p2)) if p1 == p2 => BaseMatch::Found(p1),
                _ => BaseMatch::Ambiguous,
            }
        }
        RttiKind::VmiClass => {
            let vmi = &*(cur_ti as *const VmiClassTypeInfoHeader);
            let bases = ptr::addr_of!(vmi.base_info) as *const BaseClassTypeInfo;
            let count = (vmi.base_count as usize).min(64);
            for i in 0..count {
                let b = *bases.add(i);
                // Note: even inside a private base of `whole_type`, a downcast `Src* -> Dst*` within that
                // subhierarchy succeeds if `Src` is a public base of `Dst`!
                let raw_off = b.offset_flags >> BASE_OFFSET_SHIFT;
                let sub_ptr = if (b.offset_flags & BASE_VIRTUAL_MASK) != 0 {
                    let vtable = *(cur_ptr as *const *const u8);
                    if vtable.is_null() {
                        continue;
                    }
                    let vbase_off = ptr::read_unaligned(vtable.offset(raw_off) as *const isize);
                    cur_ptr.offset(vbase_off)
                } else {
                    cur_ptr.offset(raw_off)
                };
                match (
                    acc,
                    find_downcast_containing_src(
                        sub_ptr,
                        b.base_type,
                        dst_ti,
                        src_ptr,
                        src_ti,
                        depth + 1,
                    ),
                ) {
                    (_, BaseMatch::NotFound) => {}
                    (BaseMatch::NotFound, m) => acc = m,
                    (BaseMatch::Found(p1), BaseMatch::Found(p2)) if p1 == p2 => {
                        acc = BaseMatch::Found(p1);
                    }
                    _ => acc = BaseMatch::Ambiguous,
                }
            }
            acc
        }
        _ => acc,
    }
}

#[no_mangle]
pub unsafe extern "C" fn __dynamic_cast(
    sub: *const c_void,
    src: *const TypeInfo,
    dst: *const TypeInfo,
    _src2dst_offset: isize,
) -> *mut c_void {
    if sub.is_null() || src.is_null() || dst.is_null() {
        return ptr::null_mut();
    }
    if same_type(src, dst) {
        return sub as *mut c_void;
    }
    let vtable = *(sub as *const *const isize);
    if vtable.is_null() {
        return ptr::null_mut();
    }
    let offset_to_top = *vtable.offset(-2);
    let whole_type = *((vtable.offset(-1)) as *const *const TypeInfo);
    if whole_type.is_null() {
        return ptr::null_mut();
    }
    let src_ptr = sub as *const u8;
    let whole_ptr = src_ptr.offset(offset_to_top);

    // 1. Downcast: `dst` subobject contains `(src_ptr, src)` as a public subobject.
    match find_downcast_containing_src(whole_ptr, whole_type, dst, src_ptr, src, 0) {
        BaseMatch::Found(p) => return p as *mut c_void,
        BaseMatch::Ambiguous => return ptr::null_mut(),
        BaseMatch::NotFound => {}
    }

    // 2. Cross-cast: `(src_ptr, src)` is a public subobject of `whole_type` AND `dst` is an unambiguous
    //    public subobject of `whole_type`.
    if contains_public_subobject(whole_ptr, whole_type, src_ptr, src, 0) {
        if let BaseMatch::Found(p) = find_public_base(whole_ptr, whole_type, dst, 0) {
            return p as *mut c_void;
        }
    }
    ptr::null_mut()
}

// ============================================================================
// Built-in `std::exception` / `bad_cast` / `bad_typeid` / `bad_alloc` Objects
// ============================================================================

#[repr(C)]
struct BuiltinExceptionVtable {
    offset_to_top: isize,
    typeinfo: *const TypeInfo,
    complete_dtor: unsafe extern "C" fn(*mut c_void),
    deleting_dtor: unsafe extern "C" fn(*mut c_void),
    what_fn: unsafe extern "C" fn(*const c_void) -> *const c_char,
}
unsafe impl Sync for BuiltinExceptionVtable {}

#[repr(C)]
struct BuiltinExceptionObj {
    vptr: *const c_void,
}

unsafe extern "C" fn bad_cast_what(_this: *const c_void) -> *const c_char {
    b"std::bad_cast\0".as_ptr() as *const c_char
}
unsafe extern "C" fn bad_typeid_what(_this: *const c_void) -> *const c_char {
    b"std::bad_typeid\0".as_ptr() as *const c_char
}
unsafe extern "C" fn bad_alloc_what(_this: *const c_void) -> *const c_char {
    b"std::bad_alloc\0".as_ptr() as *const c_char
}
unsafe extern "C" fn bad_array_new_what(_this: *const c_void) -> *const c_char {
    b"std::bad_array_new_length\0".as_ptr() as *const c_char
}

static BUILTIN_TS_EXCEPTION: [u8; 13] = *b"St9exception\0";
static BUILTIN_TI_EXCEPTION: TypeInfo = TypeInfo {
    vptr: ptr::addr_of!(_ZTVN10__cxxabiv117__class_type_infoE.complete_dtor) as *const c_void,
    name: BUILTIN_TS_EXCEPTION.as_ptr(),
};

static BUILTIN_TS_BAD_CAST: [u8; 12] = *b"St8bad_cast\0";
static BUILTIN_TI_BAD_CAST: SiClassTypeInfo = SiClassTypeInfo {
    base: TypeInfo {
        vptr: ptr::addr_of!(_ZTVN10__cxxabiv120__si_class_type_infoE.complete_dtor)
            as *const c_void,
        name: BUILTIN_TS_BAD_CAST.as_ptr(),
    },
    base_type: ptr::addr_of!(BUILTIN_TI_EXCEPTION),
};
static BUILTIN_VT_BAD_CAST: BuiltinExceptionVtable = BuiltinExceptionVtable {
    offset_to_top: 0,
    typeinfo: ptr::addr_of!(BUILTIN_TI_BAD_CAST.base),
    complete_dtor: rtti_noop_dtor,
    deleting_dtor: rtti_deleting_dtor,
    what_fn: bad_cast_what,
};

static BUILTIN_TS_BAD_TYPEID: [u8; 15] = *b"St10bad_typeid\0";
static BUILTIN_TI_BAD_TYPEID: SiClassTypeInfo = SiClassTypeInfo {
    base: TypeInfo {
        vptr: ptr::addr_of!(_ZTVN10__cxxabiv120__si_class_type_infoE.complete_dtor)
            as *const c_void,
        name: BUILTIN_TS_BAD_TYPEID.as_ptr(),
    },
    base_type: ptr::addr_of!(BUILTIN_TI_EXCEPTION),
};
static BUILTIN_VT_BAD_TYPEID: BuiltinExceptionVtable = BuiltinExceptionVtable {
    offset_to_top: 0,
    typeinfo: ptr::addr_of!(BUILTIN_TI_BAD_TYPEID.base),
    complete_dtor: rtti_noop_dtor,
    deleting_dtor: rtti_deleting_dtor,
    what_fn: bad_typeid_what,
};

static BUILTIN_TS_BAD_ALLOC: [u8; 13] = *b"St9bad_alloc\0";
static BUILTIN_TI_BAD_ALLOC: SiClassTypeInfo = SiClassTypeInfo {
    base: TypeInfo {
        vptr: ptr::addr_of!(_ZTVN10__cxxabiv120__si_class_type_infoE.complete_dtor)
            as *const c_void,
        name: BUILTIN_TS_BAD_ALLOC.as_ptr(),
    },
    base_type: ptr::addr_of!(BUILTIN_TI_EXCEPTION),
};
static BUILTIN_VT_BAD_ALLOC: BuiltinExceptionVtable = BuiltinExceptionVtable {
    offset_to_top: 0,
    typeinfo: ptr::addr_of!(BUILTIN_TI_BAD_ALLOC.base),
    complete_dtor: rtti_noop_dtor,
    deleting_dtor: rtti_deleting_dtor,
    what_fn: bad_alloc_what,
};

static BUILTIN_TS_BAD_ARRAY_NEW: [u8; 25] = *b"St20bad_array_new_length\0";
static BUILTIN_TI_BAD_ARRAY_NEW: SiClassTypeInfo = SiClassTypeInfo {
    base: TypeInfo {
        vptr: ptr::addr_of!(_ZTVN10__cxxabiv120__si_class_type_infoE.complete_dtor)
            as *const c_void,
        name: BUILTIN_TS_BAD_ARRAY_NEW.as_ptr(),
    },
    base_type: ptr::addr_of!(BUILTIN_TI_BAD_ALLOC.base),
};
static BUILTIN_VT_BAD_ARRAY_NEW: BuiltinExceptionVtable = BuiltinExceptionVtable {
    offset_to_top: 0,
    typeinfo: ptr::addr_of!(BUILTIN_TI_BAD_ARRAY_NEW.base),
    complete_dtor: rtti_noop_dtor,
    deleting_dtor: rtti_deleting_dtor,
    what_fn: bad_array_new_what,
};

unsafe fn throw_builtin_exception(vptr: *const c_void, ti: *const TypeInfo) -> ! {
    let mem = __cxa_allocate_exception(core::mem::size_of::<BuiltinExceptionObj>())
        as *mut BuiltinExceptionObj;
    (*mem).vptr = vptr;
    __cxa_throw(mem as *mut c_void, ti as *mut c_void, Some(rtti_noop_dtor))
}

#[no_mangle]
pub unsafe extern "C" fn __cxa_bad_cast() -> ! {
    throw_builtin_exception(
        ptr::addr_of!(BUILTIN_VT_BAD_CAST.complete_dtor) as *const c_void,
        ptr::addr_of!(BUILTIN_TI_BAD_CAST.base),
    )
}

#[no_mangle]
pub unsafe extern "C" fn __cxa_bad_typeid() -> ! {
    throw_builtin_exception(
        ptr::addr_of!(BUILTIN_VT_BAD_TYPEID.complete_dtor) as *const c_void,
        ptr::addr_of!(BUILTIN_TI_BAD_TYPEID.base),
    )
}

#[no_mangle]
pub unsafe extern "C" fn __cxa_throw_bad_alloc() -> ! {
    throw_builtin_exception(
        ptr::addr_of!(BUILTIN_VT_BAD_ALLOC.complete_dtor) as *const c_void,
        ptr::addr_of!(BUILTIN_TI_BAD_ALLOC.base),
    )
}

#[no_mangle]
pub unsafe extern "C" fn __cxa_throw_bad_array_new_length() -> ! {
    throw_builtin_exception(
        ptr::addr_of!(BUILTIN_VT_BAD_ARRAY_NEW.complete_dtor) as *const c_void,
        ptr::addr_of!(BUILTIN_TI_BAD_ARRAY_NEW.base),
    )
}

// ============================================================================
// Level-II Itanium C++ Exception Runtime (`__cxa_*` & `PT_TLS` `__cxa_eh_globals`)
// ============================================================================

const GNU_CXX_EXCEPTION_CLASS: u64 = 0x474e_5543_432b_2b00; // "GNUCC++\0"

#[repr(C, align(16))]
pub struct CxaException {
    pub reference_count: AtomicUsize,
    pub exception_type: *const TypeInfo,
    pub exception_destructor: Option<unsafe extern "C" fn(*mut c_void)>,
    pub unexpected_handler: Option<unsafe extern "C" fn()>,
    pub terminate_handler: Option<unsafe extern "C" fn()>,
    pub next_exception: *mut CxaException,
    pub handler_count: c_int,
    pub handler_switch_value: c_int,
    pub action_record: *const u8,
    pub language_specific_data: *const u8,
    pub catch_temp: usize,
    pub adjusted_ptr: *mut c_void,
    pub _pad_align16: usize,
    pub unwind_header: UnwindException,
}

const _: () = assert!(
    core::mem::offset_of!(CxaException, unwind_header) + core::mem::size_of::<UnwindException>()
        == core::mem::size_of::<CxaException>()
);
const _: () = assert!(core::mem::size_of::<CxaException>() % 16 == 0);

#[repr(C)]
pub struct CxaEhGlobals {
    pub caught_exceptions: *mut CxaException,
    pub uncaught_exceptions: u32,
}

#[cfg(target_os = "none")]
#[thread_local]
static mut TLS_EH_GLOBALS: CxaEhGlobals = CxaEhGlobals {
    caught_exceptions: ptr::null_mut(),
    uncaught_exceptions: 0,
};

#[cfg(not(target_os = "none"))]
std::thread_local! {
    static HOST_EH_GLOBALS: core::cell::UnsafeCell<CxaEhGlobals> = const {
        core::cell::UnsafeCell::new(CxaEhGlobals {
            caught_exceptions: ptr::null_mut(),
            uncaught_exceptions: 0,
        })
    };
}

#[no_mangle]
pub unsafe extern "C" fn __cxa_get_globals() -> *mut CxaEhGlobals {
    #[cfg(target_os = "none")]
    {
        ptr::addr_of_mut!(TLS_EH_GLOBALS)
    }
    #[cfg(not(target_os = "none"))]
    {
        HOST_EH_GLOBALS.with(|c| c.get())
    }
}

#[no_mangle]
pub unsafe extern "C" fn __cxa_get_globals_fast() -> *mut CxaEhGlobals {
    __cxa_get_globals()
}

#[no_mangle]
pub unsafe extern "C" fn _ZSt19uncaught_exceptionsv() -> c_int {
    (*__cxa_get_globals()).uncaught_exceptions as c_int
}

#[no_mangle]
pub unsafe extern "C" fn _ZSt18uncaught_exceptionv() -> bool {
    (*__cxa_get_globals()).uncaught_exceptions != 0
}

static TERMINATE_HANDLER: AtomicUsize = AtomicUsize::new(0);

unsafe extern "C" fn default_terminate() {
    mind::process::log(b"CXX TERMINATE\n");
    abort()
}

#[inline]
fn load_terminate_handler() -> unsafe extern "C" fn() {
    let raw = TERMINATE_HANDLER.load(Ordering::Acquire);
    if raw == 0 {
        default_terminate
    } else {
        unsafe { core::mem::transmute(raw) }
    }
}

#[no_mangle]
pub unsafe extern "C" fn _ZSt13set_terminatePFvvE(
    func: Option<unsafe extern "C" fn()>,
) -> unsafe extern "C" fn() {
    let new_raw = func.map(|f| f as usize).unwrap_or(0);
    let prev = TERMINATE_HANDLER.swap(new_raw, Ordering::AcqRel);
    if prev == 0 {
        default_terminate
    } else {
        core::mem::transmute(prev)
    }
}

#[no_mangle]
pub unsafe extern "C" fn _ZSt13get_terminatev() -> unsafe extern "C" fn() {
    load_terminate_handler()
}

#[no_mangle]
pub unsafe extern "C" fn _ZSt9terminatev() -> ! {
    let h = load_terminate_handler();
    h();
    abort()
}

unsafe fn invoke_terminate(custom: Option<unsafe extern "C" fn()>) -> ! {
    if let Some(h) = custom {
        h();
    } else {
        let h = load_terminate_handler();
        h();
    }
    abort()
}

#[no_mangle]
pub unsafe extern "C" fn __clang_call_terminate(exc: *mut c_void) -> ! {
    if !exc.is_null() {
        let _ = __cxa_begin_catch(exc);
    }
    _ZSt9terminatev()
}

#[no_mangle]
pub unsafe extern "C" fn __cxa_call_unexpected(exc: *mut c_void) -> ! {
    if !exc.is_null() {
        let _ = __cxa_begin_catch(exc);
    }
    _ZSt9terminatev()
}

// Emergency 4-slot static fallback buffer so `throw std::bad_alloc()` succeeds even under OOM.
const EMERGENCY_SLOTS: usize = 4;
const EMERGENCY_SLOT_BYTES: usize = 256;

#[repr(C, align(16))]
struct EmergencySlot([u8; EMERGENCY_SLOT_BYTES]);

static mut EMERGENCY_POOL: [EmergencySlot; EMERGENCY_SLOTS] =
    [const { EmergencySlot([0u8; EMERGENCY_SLOT_BYTES]) }; EMERGENCY_SLOTS];
static EMERGENCY_IN_USE: [AtomicBool; EMERGENCY_SLOTS] =
    [const { AtomicBool::new(false) }; EMERGENCY_SLOTS];

#[inline]
unsafe fn cxa_from_thrown(thrown_obj: *mut c_void) -> *mut CxaException {
    (thrown_obj as usize - core::mem::size_of::<CxaException>()) as *mut CxaException
}

#[inline]
unsafe fn cxa_from_unwind(unwind_exc: *mut UnwindException) -> *mut CxaException {
    (unwind_exc as usize - core::mem::offset_of!(CxaException, unwind_header)) as *mut CxaException
}

#[inline]
unsafe fn thrown_from_cxa(cxa: *mut CxaException) -> *mut c_void {
    (cxa as usize + core::mem::size_of::<CxaException>()) as *mut c_void
}

#[no_mangle]
pub unsafe extern "C" fn __cxa_allocate_exception(thrown_size: usize) -> *mut c_void {
    let total = match core::mem::size_of::<CxaException>().checked_add(thrown_size.max(1)) {
        Some(n) => (n + 15) & !15,
        None => _ZSt9terminatev(),
    };
    let mut mem: *mut c_void = ptr::null_mut();
    if posix_memalign(&mut mem, 16, total) == 0 && !mem.is_null() {
        ptr::write_bytes(mem as *mut u8, 0, total);
        return (mem as usize + core::mem::size_of::<CxaException>()) as *mut c_void;
    }
    if total <= EMERGENCY_SLOT_BYTES {
        for i in 0..EMERGENCY_SLOTS {
            if EMERGENCY_IN_USE[i]
                .compare_exchange(false, true, Ordering::AcqRel, Ordering::Relaxed)
                .is_ok()
            {
                let slot_ptr = ptr::addr_of_mut!(EMERGENCY_POOL[i].0) as *mut u8;
                ptr::write_bytes(slot_ptr, 0, total);
                return slot_ptr.add(core::mem::size_of::<CxaException>()) as *mut c_void;
            }
        }
    }
    _ZSt9terminatev()
}

#[no_mangle]
pub unsafe extern "C" fn __cxa_free_exception(thrown_object: *mut c_void) {
    if thrown_object.is_null() {
        return;
    }
    let raw = cxa_from_thrown(thrown_object) as usize;
    let pool_start = ptr::addr_of!(EMERGENCY_POOL) as usize;
    let pool_end = pool_start + core::mem::size_of::<[EmergencySlot; EMERGENCY_SLOTS]>();
    if raw >= pool_start && raw < pool_end {
        let idx = (raw - pool_start) / EMERGENCY_SLOT_BYTES;
        if idx < EMERGENCY_SLOTS {
            EMERGENCY_IN_USE[idx].store(false, Ordering::Release);
        }
        return;
    }
    free(raw as *mut c_void);
}

unsafe fn release_cxa_ref(cxa: *mut CxaException) {
    if (*cxa).reference_count.fetch_sub(1, Ordering::AcqRel) == 1 {
        let obj = thrown_from_cxa(cxa);
        if let Some(dtor) = (*cxa).exception_destructor {
            dtor(obj);
        }
        __cxa_free_exception(obj);
    }
}

unsafe extern "C" fn cxa_exception_cleanup(
    _reason: UnwindReasonCode,
    unwind_exc: *mut UnwindException,
) {
    if !unwind_exc.is_null() {
        release_cxa_ref(cxa_from_unwind(unwind_exc));
    }
}

#[no_mangle]
pub unsafe extern "C" fn __cxa_throw(
    thrown_object: *mut c_void,
    tinfo: *mut c_void,
    dest: Option<unsafe extern "C" fn(*mut c_void)>,
) -> ! {
    let cxa = cxa_from_thrown(thrown_object);
    (*cxa).reference_count.store(1, Ordering::Release);
    (*cxa).exception_type = tinfo as *const TypeInfo;
    (*cxa).exception_destructor = dest;
    (*cxa).unexpected_handler = None;
    (*cxa).terminate_handler = Some(load_terminate_handler());
    (*cxa).adjusted_ptr = thrown_object;
    (*cxa).unwind_header.exception_class = GNU_CXX_EXCEPTION_CLASS;
    (*cxa).unwind_header.exception_cleanup = Some(cxa_exception_cleanup);

    let globals = __cxa_get_globals();
    (*globals).uncaught_exceptions = (*globals).uncaught_exceptions.saturating_add(1);

    let _ = _Unwind_RaiseException(ptr::addr_of_mut!((*cxa).unwind_header));
    let _ = __cxa_begin_catch(ptr::addr_of_mut!((*cxa).unwind_header) as *mut c_void);
    invoke_terminate((*cxa).terminate_handler)
}

#[no_mangle]
pub unsafe extern "C" fn __cxa_get_exception_ptr(unwind_arg: *mut c_void) -> *mut c_void {
    if unwind_arg.is_null() {
        return ptr::null_mut();
    }
    let unwind_exc = unwind_arg as *mut UnwindException;
    if (*unwind_exc).exception_class == GNU_CXX_EXCEPTION_CLASS {
        (*cxa_from_unwind(unwind_exc)).adjusted_ptr
    } else {
        ptr::null_mut()
    }
}

#[no_mangle]
pub unsafe extern "C" fn __cxa_begin_catch(unwind_arg: *mut c_void) -> *mut c_void {
    if unwind_arg.is_null() {
        return ptr::null_mut();
    }
    let unwind_exc = unwind_arg as *mut UnwindException;
    let globals = __cxa_get_globals();
    (*globals).uncaught_exceptions = (*globals).uncaught_exceptions.saturating_sub(1);

    if (*unwind_exc).exception_class != GNU_CXX_EXCEPTION_CLASS {
        return (unwind_exc as usize + core::mem::size_of::<UnwindException>()) as *mut c_void;
    }

    let cxa = cxa_from_unwind(unwind_exc);
    let hc = (*cxa).handler_count;
    (*cxa).handler_count = if hc < 0 { -hc + 1 } else { hc + 1 };

    if (*globals).caught_exceptions != cxa {
        (*cxa).next_exception = (*globals).caught_exceptions;
        (*globals).caught_exceptions = cxa;
    }
    (*cxa).adjusted_ptr
}

#[no_mangle]
pub unsafe extern "C" fn __cxa_end_catch() {
    let globals = __cxa_get_globals();
    let cxa = (*globals).caught_exceptions;
    if cxa.is_null() {
        return;
    }
    let hc = (*cxa).handler_count;
    if hc < 0 {
        // Exception is currently being rethrown; pop from caught stack once all handlers exit,
        // without destroying the in-flight object!
        let next_hc = hc + 1;
        (*cxa).handler_count = next_hc;
        if next_hc == 0 {
            (*globals).caught_exceptions = (*cxa).next_exception;
            (*cxa).next_exception = ptr::null_mut();
        }
    } else {
        let next_hc = hc - 1;
        (*cxa).handler_count = next_hc;
        if next_hc == 0 {
            (*globals).caught_exceptions = (*cxa).next_exception;
            (*cxa).next_exception = ptr::null_mut();
            release_cxa_ref(cxa);
        }
    }
}

#[no_mangle]
pub unsafe extern "C" fn __cxa_rethrow() -> ! {
    let globals = __cxa_get_globals();
    let cxa = (*globals).caught_exceptions;
    if cxa.is_null() {
        _ZSt9terminatev();
    }
    (*cxa).handler_count = -(*cxa).handler_count.abs();
    (*globals).uncaught_exceptions = (*globals).uncaught_exceptions.saturating_add(1);

    let _ = _Unwind_Resume_or_Rethrow(ptr::addr_of_mut!((*cxa).unwind_header));
    let _ = __cxa_begin_catch(ptr::addr_of_mut!((*cxa).unwind_header) as *mut c_void);
    invoke_terminate((*cxa).terminate_handler)
}

#[no_mangle]
pub unsafe extern "C" fn __cxa_current_exception_type() -> *const TypeInfo {
    let cxa = (*__cxa_get_globals()).caught_exceptions;
    if cxa.is_null() {
        ptr::null()
    } else {
        (*cxa).exception_type
    }
}

// `std::exception_ptr` reference-counted primary exception support (`<exception>`).
#[no_mangle]
pub unsafe extern "C" fn __cxa_current_primary_exception() -> *mut c_void {
    let cxa = (*__cxa_get_globals()).caught_exceptions;
    if cxa.is_null() {
        return ptr::null_mut();
    }
    (*cxa).reference_count.fetch_add(1, Ordering::AcqRel);
    thrown_from_cxa(cxa)
}

#[no_mangle]
pub unsafe extern "C" fn __cxa_increment_exception_refcount(primary_exception: *mut c_void) {
    if !primary_exception.is_null() {
        let cxa = cxa_from_thrown(primary_exception);
        (*cxa).reference_count.fetch_add(1, Ordering::AcqRel);
    }
}

#[no_mangle]
pub unsafe extern "C" fn __cxa_decrement_exception_refcount(primary_exception: *mut c_void) {
    if !primary_exception.is_null() {
        release_cxa_ref(cxa_from_thrown(primary_exception));
    }
}

#[no_mangle]
pub unsafe extern "C" fn __cxa_rethrow_primary_exception(primary_exception: *mut c_void) {
    if primary_exception.is_null() {
        return;
    }
    // Allocate a fresh dependent/copied header or rethrow directly by incrementing refcount when
    // not currently active on another thread's caught list (`handler_count == 0`).
    let src_cxa = cxa_from_thrown(primary_exception);
    (*src_cxa).reference_count.fetch_add(1, Ordering::AcqRel);
    (*src_cxa).adjusted_ptr = primary_exception;
    let globals = __cxa_get_globals();
    (*globals).uncaught_exceptions = (*globals).uncaught_exceptions.saturating_add(1);
    let _ = _Unwind_RaiseException(ptr::addr_of_mut!((*src_cxa).unwind_header));
    let _ = __cxa_begin_catch(ptr::addr_of_mut!((*src_cxa).unwind_header) as *mut c_void);
    invoke_terminate((*src_cxa).terminate_handler)
}

// ============================================================================
// Catch Type Matching (`can_catch`) & `.gcc_except_table` `__gxx_personality_v0`
// ============================================================================

unsafe fn multi_level_ptr_conv(
    catch_p: &PbaseTypeInfo,
    thrown_p: &PbaseTypeInfo,
    depth: usize,
) -> bool {
    if depth > 16 {
        return false;
    }
    if (thrown_p.flags & !catch_p.flags & PBASE_CV_MASK) != 0 {
        return false;
    }
    if same_type(catch_p.pointee, thrown_p.pointee) {
        return true;
    }
    if (catch_p.flags & PBASE_CONST_MASK) == 0 {
        return false;
    }
    if classify_rtti(catch_p.pointee) == RttiKind::Pointer
        && classify_rtti(thrown_p.pointee) == RttiKind::Pointer
    {
        let next_c = &*(catch_p.pointee as *const PbaseTypeInfo);
        let next_t = &*(thrown_p.pointee as *const PbaseTypeInfo);
        return multi_level_ptr_conv(next_c, next_t, depth + 1);
    }
    false
}

unsafe fn can_catch(
    catch_ti: *const TypeInfo,
    thrown_ti: *const TypeInfo,
    thrown_obj: *mut c_void,
) -> Option<*mut c_void> {
    if catch_ti.is_null() || thrown_ti.is_null() {
        return None;
    }
    let catch_kind = classify_rtti(catch_ti);
    let thrown_kind = classify_rtti(thrown_ti);

    // Pointer & `std::nullptr_t` catches: `thrown_obj` stores the pointer value itself (`*thrown_obj`),
    // and `__cxa_begin_catch` returns the dereferenced (and base-adjusted) pointer value!
    if catch_kind == RttiKind::Pointer {
        let catch_p = &*(catch_ti as *const PbaseTypeInfo);
        // `throw nullptr` (`_ZTIDn`) matches any pointer catch with `NULL`.
        if same_type(thrown_ti, ptr::addr_of!(_ZTIDn)) {
            return Some(ptr::null_mut());
        }
        if thrown_kind != RttiKind::Pointer {
            return None;
        }
        let thrown_p = &*(thrown_ti as *const PbaseTypeInfo);
        if (thrown_p.flags & !catch_p.flags & PBASE_CV_MASK) != 0 {
            return None;
        }
        if ((catch_p.flags | thrown_p.flags)
            & (PBASE_INCOMPLETE_MASK | PBASE_INCOMPLETE_CLASS_MASK))
            != 0
            && !same_type(catch_p.pointee, thrown_p.pointee)
            && !same_type(catch_p.pointee, ptr::addr_of!(_ZTIv))
        {
            return None;
        }
        let ptr_val = if thrown_obj.is_null() {
            ptr::null()
        } else {
            *(thrown_obj as *const *const u8)
        };
        if same_type(catch_p.pointee, thrown_p.pointee) {
            return Some(ptr_val as *mut c_void);
        }
        // `T*` -> `void*` / `const void*` (provided `T` is not a function type).
        if same_type(catch_p.pointee, ptr::addr_of!(_ZTIv))
            && classify_rtti(thrown_p.pointee) != RttiKind::Function
        {
            return Some(ptr_val as *mut c_void);
        }
        // Derived class pointer `D*` -> unambiguous public base class pointer `B*`.
        if is_class_kind(catch_p.pointee) && is_class_kind(thrown_p.pointee) {
            if ptr_val.is_null() {
                let (cnt, _) =
                    is_unambiguous_public_base_of_null(thrown_p.pointee, catch_p.pointee, 0);
                if cnt == 1 {
                    return Some(ptr::null_mut());
                }
            } else if let BaseMatch::Found(adj) =
                find_public_base(ptr_val, thrown_p.pointee, catch_p.pointee, 0)
            {
                return Some(adj as *mut c_void);
            }
        }
        if multi_level_ptr_conv(catch_p, thrown_p, 0) {
            return Some(ptr_val as *mut c_void);
        }
        return None;
    }

    if catch_kind == RttiKind::PointerToMember && same_type(thrown_ti, ptr::addr_of!(_ZTIDn)) {
        return Some(ptr::null_mut());
    }

    if same_type(catch_ti, thrown_ti) {
        return Some(thrown_obj);
    }

    if is_class_kind(catch_ti) && is_class_kind(thrown_ti) {
        if let BaseMatch::Found(adj) =
            find_public_base(thrown_obj as *const u8, thrown_ti, catch_ti, 0)
        {
            return Some(adj as *mut c_void);
        }
    }

    None
}

// LSDA `.gcc_except_table` binary helpers
const DW_EH_PE_ABSPTR: u8 = 0x00;
const DW_EH_PE_ULEB128: u8 = 0x01;
const DW_EH_PE_UDATA2: u8 = 0x02;
const DW_EH_PE_UDATA4: u8 = 0x03;
const DW_EH_PE_UDATA8: u8 = 0x04;
const DW_EH_PE_SIGNED: u8 = 0x08;
const DW_EH_PE_SLEB128: u8 = 0x09;
const DW_EH_PE_SDATA2: u8 = 0x0a;
const DW_EH_PE_SDATA4: u8 = 0x0b;
const DW_EH_PE_SDATA8: u8 = 0x0c;
const DW_EH_PE_PCREL: u8 = 0x10;
const DW_EH_PE_INDIRECT: u8 = 0x80;
const DW_EH_PE_OMIT: u8 = 0xff;

#[inline]
unsafe fn lsda_read_u8(p: &mut *const u8) -> u8 {
    let v = **p;
    *p = p.add(1);
    v
}

unsafe fn lsda_read_uleb128(p: &mut *const u8) -> usize {
    let mut acc = 0usize;
    let mut shift = 0u32;
    loop {
        let b = lsda_read_u8(p);
        if shift < 64 {
            acc |= ((b & 0x7f) as usize) << shift;
        }
        if (b & 0x80) == 0 {
            return acc;
        }
        shift += 7;
    }
}

unsafe fn lsda_read_sleb128(p: &mut *const u8) -> isize {
    let mut acc = 0isize;
    let mut shift = 0u32;
    loop {
        let b = lsda_read_u8(p);
        if shift < 64 {
            acc |= ((b & 0x7f) as isize) << shift;
        }
        shift += 7;
        if (b & 0x80) == 0 {
            if shift < 64 && (b & 0x40) != 0 {
                acc |= !0isize << shift;
            }
            return acc;
        }
    }
}

unsafe fn lsda_encoded_size(enc: u8) -> usize {
    if enc == DW_EH_PE_OMIT {
        return 0;
    }
    match enc & 0x0f {
        DW_EH_PE_ABSPTR | DW_EH_PE_SIGNED | DW_EH_PE_UDATA8 | DW_EH_PE_SDATA8 => 8,
        DW_EH_PE_UDATA4 | DW_EH_PE_SDATA4 => 4,
        DW_EH_PE_UDATA2 | DW_EH_PE_SDATA2 => 2,
        _ => 8,
    }
}

unsafe fn lsda_read_encoded(p: &mut *const u8, enc: u8) -> usize {
    if enc == DW_EH_PE_OMIT {
        return 0;
    }
    let field_addr = *p as usize;
    let raw: i64 = match enc & 0x0f {
        DW_EH_PE_ABSPTR | DW_EH_PE_UDATA8 | DW_EH_PE_SIGNED | DW_EH_PE_SDATA8 => {
            let v = ptr::read_unaligned(*p as *const u64);
            *p = p.add(8);
            v as i64
        }
        DW_EH_PE_ULEB128 => lsda_read_uleb128(p) as i64,
        DW_EH_PE_SLEB128 => lsda_read_sleb128(p) as i64,
        DW_EH_PE_UDATA2 => {
            let v = ptr::read_unaligned(*p as *const u16);
            *p = p.add(2);
            v as i64
        }
        DW_EH_PE_SDATA2 => {
            let v = ptr::read_unaligned(*p as *const i16);
            *p = p.add(2);
            v as i64
        }
        DW_EH_PE_UDATA4 => {
            let v = ptr::read_unaligned(*p as *const u32);
            *p = p.add(4);
            v as i64
        }
        DW_EH_PE_SDATA4 => {
            let v = ptr::read_unaligned(*p as *const i32);
            *p = p.add(4);
            v as i64
        }
        _ => return 0,
    };
    if raw == 0 {
        return 0;
    }
    let mut val = if (enc & 0x70) == DW_EH_PE_PCREL {
        (field_addr as i64).wrapping_add(raw) as usize
    } else {
        raw as usize
    };
    if (enc & DW_EH_PE_INDIRECT) != 0 && val != 0 {
        val = ptr::read_unaligned(val as *const usize);
    }
    val
}

unsafe fn read_ttype_at(ttype_enc: u8, ttype_base: *const u8, index: usize) -> *const TypeInfo {
    if ttype_base.is_null() || ttype_enc == DW_EH_PE_OMIT || index == 0 {
        return ptr::null();
    }
    let step = lsda_encoded_size(ttype_enc);
    if step == 0 {
        return ptr::null();
    }
    let mut entry_ptr = ttype_base.sub(index * step);
    lsda_read_encoded(&mut entry_ptr, ttype_enc) as *const TypeInfo
}

#[no_mangle]
pub unsafe extern "C" fn __gxx_personality_v0(
    version: c_int,
    actions: UnwindAction,
    exception_class: u64,
    unwind_exc: *mut UnwindException,
    context: *mut UnwindContext,
) -> UnwindReasonCode {
    if version != 1 || unwind_exc.is_null() || context.is_null() {
        return if (actions & UA_SEARCH_PHASE) != 0 {
            URC_FATAL_PHASE1_ERROR
        } else {
            URC_FATAL_PHASE2_ERROR
        };
    }

    let is_native = exception_class == GNU_CXX_EXCEPTION_CLASS;
    let is_forced = (actions & UA_FORCE_UNWIND) != 0;

    // Fast path for Phase 2 handler installation when cached during Phase 1!
    if (actions & (UA_CLEANUP_PHASE | UA_HANDLER_FRAME)) == (UA_CLEANUP_PHASE | UA_HANDLER_FRAME)
        && !is_forced
        && is_native
    {
        let cxa = cxa_from_unwind(unwind_exc);
        if (*cxa).catch_temp == 0 {
            // Cached `noexcept` / empty specification violation!
            let _ = __cxa_begin_catch(unwind_exc as *mut c_void);
            invoke_terminate((*cxa).terminate_handler);
        }
        _Unwind_SetGR(context, 0, unwind_exc as usize);
        _Unwind_SetGR(context, 1, (*cxa).handler_switch_value as usize);
        _Unwind_SetIP(context, (*cxa).catch_temp);
        return URC_INSTALL_CONTEXT;
    }

    let lsda_addr = _Unwind_GetLanguageSpecificData(context);
    if lsda_addr == 0 {
        return URC_CONTINUE_UNWIND;
    }

    let func_start = _Unwind_GetRegionStart(context);
    let mut ip_before_insn: c_int = 0;
    let raw_ip = _Unwind_GetIPInfo(context, &mut ip_before_insn);
    if raw_ip == 0 {
        return URC_CONTINUE_UNWIND;
    }
    let lookup_ip = if ip_before_insn != 0 { raw_ip } else { raw_ip - 1 };
    if lookup_ip < func_start {
        return URC_CONTINUE_UNWIND;
    }
    let rel_pc = lookup_ip - func_start;

    let mut p = lsda_addr as *const u8;
    let lpstart_enc = lsda_read_u8(&mut p);
    let lpstart = if lpstart_enc != DW_EH_PE_OMIT {
        lsda_read_encoded(&mut p, lpstart_enc)
    } else {
        func_start
    };

    let ttype_enc = lsda_read_u8(&mut p);
    let ttype_base = if ttype_enc != DW_EH_PE_OMIT {
        let off = lsda_read_uleb128(&mut p);
        p.add(off)
    } else {
        ptr::null()
    };

    let cs_enc = lsda_read_u8(&mut p);
    let cs_table_len = lsda_read_uleb128(&mut p);
    let cs_table_end = p.add(cs_table_len);
    let action_table = cs_table_end;

    let mut matched_cs: Option<(usize, usize)> = None;
    while (p as usize) < (cs_table_end as usize) {
        let cs_start = lsda_read_encoded(&mut p, cs_enc);
        let cs_len = lsda_read_encoded(&mut p, cs_enc);
        let cs_lp = lsda_read_encoded(&mut p, cs_enc);
        let cs_action = lsda_read_uleb128(&mut p);
        if rel_pc >= cs_start && rel_pc < cs_start.wrapping_add(cs_len) {
            matched_cs = Some((cs_lp, cs_action));
            break;
        }
    }

    let Some((cs_lp, cs_action)) = matched_cs else {
        // An LSDA is present, yet `rel_pc` lies outside every call-site record: `noexcept` violation!
        if is_forced {
            return URC_CONTINUE_UNWIND;
        }
        if (actions & UA_SEARCH_PHASE) != 0 {
            if is_native {
                let cxa = cxa_from_unwind(unwind_exc);
                (*cxa).handler_switch_value = 0;
                (*cxa).adjusted_ptr = ptr::null_mut();
                (*cxa).catch_temp = 0;
            }
            return URC_HANDLER_FOUND;
        }
        let _ = __cxa_begin_catch(unwind_exc as *mut c_void);
        _ZSt9terminatev();
    };

    if cs_lp == 0 {
        // No landing pad for this call site (`cs_action == 0` -> continue unwind; negative spec -> terminate).
        if cs_action == 0 || is_forced {
            return URC_CONTINUE_UNWIND;
        }
    }

    let landing_pad = if cs_lp != 0 { lpstart.wrapping_add(cs_lp) } else { 0 };

    if cs_action == 0 {
        // Cleanup-only landing pad (RAII destructors without `catch`).
        if (actions & UA_SEARCH_PHASE) != 0 {
            return URC_CONTINUE_UNWIND;
        }
        if (actions & UA_CLEANUP_PHASE) != 0 && landing_pad != 0 {
            _Unwind_SetGR(context, 0, unwind_exc as usize);
            _Unwind_SetGR(context, 1, 0);
            _Unwind_SetIP(context, landing_pad);
            return URC_INSTALL_CONTEXT;
        }
        return URC_CONTINUE_UNWIND;
    }

    let (thrown_ti, thrown_obj) = if is_native {
        let cxa = cxa_from_unwind(unwind_exc);
        ((*cxa).exception_type, thrown_from_cxa(cxa))
    } else {
        (ptr::null(), ptr::null_mut())
    };

    let mut act_ptr = action_table.add(cs_action - 1);
    let mut saw_cleanup = false;

    for _step in 0..256 {
        let record_ptr = act_ptr;
        let type_filter = lsda_read_sleb128(&mut act_ptr);
        let next_pos = act_ptr;
        let next_delta = lsda_read_sleb128(&mut act_ptr);

        if type_filter > 0 {
            if !is_forced {
                let catch_ti = read_ttype_at(ttype_enc, ttype_base, type_filter as usize);
                let matched_adj = if catch_ti.is_null() {
                    // `catch (...)` matches both native and foreign exceptions!
                    Some(thrown_obj)
                } else if is_native {
                    can_catch(catch_ti, thrown_ti, thrown_obj)
                } else {
                    None
                };

                if let Some(adj_ptr) = matched_adj {
                    if (actions & UA_SEARCH_PHASE) != 0 {
                        if is_native {
                            let cxa = cxa_from_unwind(unwind_exc);
                            (*cxa).handler_switch_value = type_filter as c_int;
                            (*cxa).action_record = record_ptr;
                            (*cxa).language_specific_data = lsda_addr as *const u8;
                            (*cxa).catch_temp = landing_pad;
                            (*cxa).adjusted_ptr = adj_ptr;
                        }
                        return URC_HANDLER_FOUND;
                    }
                    if (actions & UA_CLEANUP_PHASE) != 0 && landing_pad != 0 {
                        if is_native {
                            let cxa = cxa_from_unwind(unwind_exc);
                            (*cxa).handler_switch_value = type_filter as c_int;
                            (*cxa).adjusted_ptr = adj_ptr;
                        }
                        _Unwind_SetGR(context, 0, unwind_exc as usize);
                        _Unwind_SetGR(context, 1, type_filter as usize);
                        _Unwind_SetIP(context, landing_pad);
                        return URC_INSTALL_CONTEXT;
                    }
                }
            }
        } else if type_filter == 0 {
            saw_cleanup = true;
        } else if !is_forced {
            // Dynamic exception specification (`type_filter < 0`): check 0-terminated filter list at `ttype_base`.
            let mut spec_allows = false;
            if !ttype_base.is_null() && is_native {
                let mut spec_p = ttype_base.add((-type_filter - 1) as usize);
                loop {
                    let idx = lsda_read_uleb128(&mut spec_p);
                    if idx == 0 {
                        break;
                    }
                    let spec_ti = read_ttype_at(ttype_enc, ttype_base, idx);
                    if !spec_ti.is_null() && can_catch(spec_ti, thrown_ti, thrown_obj).is_some() {
                        spec_allows = true;
                        break;
                    }
                }
            }
            if !spec_allows {
                if (actions & UA_SEARCH_PHASE) != 0 {
                    if is_native {
                        let cxa = cxa_from_unwind(unwind_exc);
                        (*cxa).handler_switch_value = type_filter as c_int;
                        (*cxa).catch_temp = landing_pad;
                        (*cxa).adjusted_ptr = ptr::null_mut();
                    }
                    return URC_HANDLER_FOUND;
                }
                if landing_pad != 0 {
                    _Unwind_SetGR(context, 0, unwind_exc as usize);
                    _Unwind_SetGR(context, 1, type_filter as usize);
                    _Unwind_SetIP(context, landing_pad);
                    return URC_INSTALL_CONTEXT;
                }
                __cxa_call_unexpected(unwind_exc as *mut c_void);
            }
        }

        if next_delta == 0 {
            break;
        }
        act_ptr = next_pos.offset(next_delta);
    }

    if saw_cleanup && (actions & UA_CLEANUP_PHASE) != 0 && landing_pad != 0 {
        _Unwind_SetGR(context, 0, unwind_exc as usize);
        _Unwind_SetGR(context, 1, 0);
        _Unwind_SetIP(context, landing_pad);
        return URC_INSTALL_CONTEXT;
    }

    let _ = URC_NO_REASON;
    URC_CONTINUE_UNWIND
}
