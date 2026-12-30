#![cfg_attr(target_os = "none", no_std)]
#![allow(non_snake_case, non_camel_case_types, non_upper_case_globals)]
//! First-party `#![no_std]` + `alloc` Rust OpenSSL 3.3.2 (`libcrypto.a` + `libssl.a`) sysroot port
//! (`ports/openssl/`, `650-DEV-0015`).

extern crate alloc;

pub mod asym_x509;
pub mod hash_mac;
pub mod sym_aead;
pub mod tls13;

use alloc::boxed::Box;
use alloc::format;
use alloc::rc::Rc;
use alloc::string::{String, ToString};
use alloc::vec;
use alloc::vec::Vec;
use core::cell::RefCell;
use core::ffi::{c_char, c_int, c_long, c_uchar, c_uint, c_ulong, c_void};
use core::ptr;
use core::slice;

use asym_x509::{
    ed25519_public_from_seed, ed25519_sign, ed25519_verify, p256_ecdh, p256_ecdsa_sign_der,
    p256_public_from_private, parse_pkcs8_private_key, parse_spki,
    parse_x509_der, pem_decode_blocks, verify_cert_hostname, verify_signature_with_pubkey,
    x25519_public_from_private, x25519_scalarmult, ParsedX509, PrivateKeyData, PublicKeyData,
    X509SigAlg, X509_V_ERR_CERT_UNTRUSTED, X509_V_OK,
};
use hash_mac::{
    ct_eq, digest_oneshot, hkdf_expand, hkdf_extract, hmac_oneshot, pbkdf2_hmac, DigestAlg,
    DigestState, HmacState,
};
use sym_aead::{CipherAlg, EvpCipherEngine};
use tls13::{Tls13ClientSession, TlsError, TlsTransport};

#[cfg(target_os = "none")]
mod target_rt {
    use core::alloc::{GlobalAlloc, Layout};

    extern "C" {
        fn __mind_posix_rust_alloc(size: usize, align: usize) -> *mut u8;
        fn __mind_posix_rust_alloc_zeroed(size: usize, align: usize) -> *mut u8;
        fn __mind_posix_rust_dealloc(ptr: *mut u8, size: usize, align: usize);
        fn __mind_posix_rust_realloc(
            ptr: *mut u8,
            old_size: usize,
            align: usize,
            new_size: usize,
        ) -> *mut u8;
        fn abort() -> !;
    }

    struct PosixSharedHeap;

    unsafe impl GlobalAlloc for PosixSharedHeap {
        #[inline(never)]
        unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
            __mind_posix_rust_alloc(layout.size(), layout.align())
        }

        #[inline(never)]
        unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
            __mind_posix_rust_alloc_zeroed(layout.size(), layout.align())
        }

        #[inline(never)]
        unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
            __mind_posix_rust_dealloc(ptr, layout.size(), layout.align());
        }

        #[inline(never)]
        unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
            __mind_posix_rust_realloc(ptr, layout.size(), layout.align(), new_size)
        }
    }

    #[global_allocator]
    static ALLOC: PosixSharedHeap = PosixSharedHeap;

    #[panic_handler]
    fn on_panic(_info: &core::panic::PanicInfo<'_>) -> ! {
        unsafe { abort() }
    }
}

#[allow(clashing_extern_declarations)]
extern "C" {
    fn malloc(size: usize) -> *mut c_void;
    fn free(ptr: *mut c_void);
    fn fopen(path: *const c_char, mode: *const c_char) -> *mut c_void;
    fn fread(ptr: *mut c_void, size: usize, nmemb: usize, stream: *mut c_void) -> usize;
    fn fseek(stream: *mut c_void, offset: c_long, whence: c_int) -> c_int;
    fn ftell(stream: *mut c_void) -> c_long;
    fn fclose(stream: *mut c_void) -> c_int;
    fn read(fd: c_int, buf: *mut c_void, count: usize) -> isize;
    fn write(fd: c_int, buf: *const c_void, count: usize) -> isize;
    fn getrandom(buf: *mut c_void, buflen: usize, flags: c_uint) -> isize;
    fn time(tloc: *mut i64) -> i64;
}

#[cfg(target_os = "none")]
extern "C" {
    fn __mind_posix_tls_available() -> c_int;
    fn __mind_posix_tls_connect_fd(
        fd: c_int,
        server_name: *const c_char,
        timeout_ms: u32,
        out_session: *mut u32,
    ) -> c_int;
    fn __mind_posix_tls_write(
        session: u32,
        buf: *const u8,
        len: usize,
        timeout_ms: u32,
    ) -> isize;
    fn __mind_posix_tls_read(session: u32, buf: *mut u8, len: usize, timeout_ms: u32) -> isize;
    fn __mind_posix_tls_close(session: u32) -> c_int;
}

// ============================================================================
// Constants & Error Queue (`<openssl/opensslv.h>`, `<openssl/err.h>`, `<openssl/crypto.h>`)
// ============================================================================

pub const OPENSSL_VERSION_NUMBER: c_ulong = 0x3030_2000;
const VERSION_STR_C: &[u8] = b"OpenSSL 3.3.2 (MIND Core ports/openssl)\0";

pub const EVP_CTRL_AEAD_SET_IVLEN: c_int = 0x09;
pub const EVP_CTRL_AEAD_GET_TAG: c_int = 0x10;
pub const EVP_CTRL_AEAD_SET_TAG: c_int = 0x11;

pub const EVP_PKEY_NONE: c_int = 0;
pub const EVP_PKEY_RSA: c_int = 6;
pub const EVP_PKEY_EC: c_int = 408;
pub const EVP_PKEY_HMAC: c_int = 855;
pub const EVP_PKEY_HKDF: c_int = 1036;
pub const EVP_PKEY_X25519: c_int = 1034;
pub const EVP_PKEY_ED25519: c_int = 1087;

pub const TLS1_2_VERSION: c_int = 0x0303;
pub const TLS1_3_VERSION: c_int = 0x0304;

pub const SSL_VERIFY_NONE: c_int = 0x00;
pub const SSL_VERIFY_PEER: c_int = 0x01;

pub const SSL_ERROR_NONE: c_int = 0;
pub const SSL_ERROR_SSL: c_int = 1;
pub const SSL_ERROR_WANT_READ: c_int = 2;
pub const SSL_ERROR_WANT_WRITE: c_int = 3;
pub const SSL_ERROR_SYSCALL: c_int = 5;
pub const SSL_ERROR_ZERO_RETURN: c_int = 6;

const ERR_CODE_CRYPTO_FAIL: c_ulong = 0x0300_0001;
const ERR_CODE_TLS_PROTOCOL: c_ulong = 0x1400_0002;
const ERR_CODE_CERT_VERIFY: c_ulong = 0x1400_0086;

static mut LAST_ERR: c_ulong = 0;

unsafe fn push_err(code: c_ulong) {
    LAST_ERR = code;
}

unsafe fn cstr_to_str<'a>(p: *const c_char) -> Option<&'a str> {
    if p.is_null() {
        return None;
    }
    let b = p as *const u8;
    let mut len = 0usize;
    while *b.add(len) != 0 {
        len += 1;
    }
    core::str::from_utf8(slice::from_raw_parts(b, len)).ok()
}

unsafe fn read_whole_file(path: &str) -> Option<Vec<u8>> {
    let mut cpath = Vec::with_capacity(path.len() + 1);
    cpath.extend_from_slice(path.as_bytes());
    cpath.push(0);
    let fp = fopen(
        cpath.as_ptr() as *const c_char,
        b"rb\0".as_ptr() as *const c_char,
    );
    if fp.is_null() {
        return None;
    }
    if fseek(fp, 0, 2) != 0 {
        let _ = fclose(fp);
        return None;
    }
    let sz = ftell(fp);
    if sz < 0 || fseek(fp, 0, 0) != 0 {
        let _ = fclose(fp);
        return None;
    }
    let len = sz as usize;
    let mut buf = vec![0u8; len];
    if len > 0 && fread(buf.as_mut_ptr() as *mut c_void, 1, len, fp) != len {
        let _ = fclose(fp);
        return None;
    }
    let _ = fclose(fp);
    Some(buf)
}

#[no_mangle]
pub extern "C" fn OpenSSL_version_num() -> c_ulong {
    OPENSSL_VERSION_NUMBER
}

#[no_mangle]
pub extern "C" fn OpenSSL_version(_type_id: c_int) -> *const c_char {
    VERSION_STR_C.as_ptr() as *const c_char
}

#[no_mangle]
pub extern "C" fn OPENSSL_init_crypto(_opts: u64, _settings: *const c_void) -> c_int {
    1
}

#[no_mangle]
pub extern "C" fn OPENSSL_init_ssl(_opts: u64, _settings: *const c_void) -> c_int {
    1
}

#[no_mangle]
pub unsafe extern "C" fn ERR_get_error() -> c_ulong {
    let e = LAST_ERR;
    LAST_ERR = 0;
    e
}

#[no_mangle]
pub unsafe extern "C" fn ERR_peek_error() -> c_ulong {
    LAST_ERR
}

#[no_mangle]
pub unsafe extern "C" fn ERR_clear_error() {
    LAST_ERR = 0;
}

#[no_mangle]
pub unsafe extern "C" fn ERR_error_string_n(e: c_ulong, buf: *mut c_char, len: usize) {
    if buf.is_null() || len == 0 {
        return;
    }
    let msg: &[u8] = match e {
        0 => b"error:00000000:lib(0)::no error",
        ERR_CODE_CERT_VERIFY => b"error:14000086:SSL routines::certificate verify failed",
        ERR_CODE_TLS_PROTOCOL => b"error:14000002:SSL routines::tls13 protocol error",
        _ => b"error:03000001:digital envelope routines::operation failed",
    };
    let n = msg.len().min(len - 1);
    ptr::copy_nonoverlapping(msg.as_ptr() as *const c_char, buf, n);
    *buf.add(n) = 0;
}

#[no_mangle]
pub unsafe extern "C" fn ERR_error_string(e: c_ulong, buf: *mut c_char) -> *mut c_char {
    static mut STATIC_ERR_BUF: [c_char; 128] = [0; 128];
    let dst = if buf.is_null() {
        (&raw mut STATIC_ERR_BUF).cast::<c_char>()
    } else {
        buf
    };
    ERR_error_string_n(e, dst, 128);
    dst
}

#[no_mangle]
pub unsafe extern "C" fn CRYPTO_malloc(
    num: usize,
    _file: *const c_char,
    _line: c_int,
) -> *mut c_void {
    malloc(num.max(1))
}

#[no_mangle]
pub unsafe extern "C" fn CRYPTO_zalloc(
    num: usize,
    _file: *const c_char,
    _line: c_int,
) -> *mut c_void {
    let n = num.max(1);
    let p = malloc(n);
    if !p.is_null() {
        ptr::write_bytes(p as *mut u8, 0, n);
    }
    p
}

#[no_mangle]
pub unsafe extern "C" fn CRYPTO_free(ptr_in: *mut c_void, _file: *const c_char, _line: c_int) {
    if !ptr_in.is_null() {
        free(ptr_in);
    }
}

#[no_mangle]
pub unsafe extern "C" fn OPENSSL_cleanse(ptr_in: *mut c_void, len: usize) {
    if !ptr_in.is_null() {
        let p = ptr_in as *mut u8;
        for i in 0..len {
            ptr::write_volatile(p.add(i), 0);
        }
    }
}

#[no_mangle]
pub unsafe extern "C" fn CRYPTO_memcmp(a: *const c_void, b: *const c_void, len: usize) -> c_int {
    if len == 0 {
        return 0;
    }
    if a.is_null() || b.is_null() {
        return 1;
    }
    let sa = slice::from_raw_parts(a as *const u8, len);
    let sb = slice::from_raw_parts(b as *const u8, len);
    if ct_eq(sa, sb) {
        0
    } else {
        1
    }
}

// ============================================================================
// CSPRNG (`<openssl/rand.h>`)
// ============================================================================

fn fill_csprng(out: &mut [u8]) -> bool {
    let mut done = 0usize;
    while done < out.len() {
        let rc = unsafe {
            getrandom(
                out[done..].as_mut_ptr() as *mut c_void,
                out.len() - done,
                0,
            )
        };
        if rc <= 0 {
            return false;
        }
        done += rc as usize;
    }
    true
}

#[no_mangle]
pub unsafe extern "C" fn RAND_bytes(buf: *mut c_uchar, num: c_int) -> c_int {
    if num < 0 || (num > 0 && buf.is_null()) {
        return 0;
    }
    if num == 0 {
        return 1;
    }
    c_int::from(fill_csprng(slice::from_raw_parts_mut(buf, num as usize)))
}

#[no_mangle]
pub unsafe extern "C" fn RAND_priv_bytes(buf: *mut c_uchar, num: c_int) -> c_int {
    RAND_bytes(buf, num)
}

#[no_mangle]
pub extern "C" fn RAND_status() -> c_int {
    let mut probe = [0u8; 4];
    c_int::from(fill_csprng(&mut probe))
}

// ============================================================================
// One-Shot `SHA*` & Streaming `EVP_MD_CTX` (`<openssl/sha.h>`, `<openssl/evp.h>`)
// ============================================================================

#[repr(C)]
pub struct EVP_MD {
    alg: DigestAlg,
}

static MD_SHA1: EVP_MD = EVP_MD {
    alg: DigestAlg::Sha1,
};
static MD_SHA256: EVP_MD = EVP_MD {
    alg: DigestAlg::Sha256,
};
static MD_SHA384: EVP_MD = EVP_MD {
    alg: DigestAlg::Sha384,
};
static MD_SHA512: EVP_MD = EVP_MD {
    alg: DigestAlg::Sha512,
};

#[no_mangle]
pub extern "C" fn EVP_sha1() -> *const EVP_MD {
    &MD_SHA1
}
#[no_mangle]
pub extern "C" fn EVP_sha256() -> *const EVP_MD {
    &MD_SHA256
}
#[no_mangle]
pub extern "C" fn EVP_sha384() -> *const EVP_MD {
    &MD_SHA384
}
#[no_mangle]
pub extern "C" fn EVP_sha512() -> *const EVP_MD {
    &MD_SHA512
}

#[no_mangle]
pub unsafe extern "C" fn EVP_MD_get_size(md: *const EVP_MD) -> c_int {
    if md.is_null() {
        0
    } else {
        (*md).alg.output_len() as c_int
    }
}

#[no_mangle]
pub unsafe extern "C" fn SHA1(
    d: *const c_uchar,
    n: usize,
    md_out: *mut c_uchar,
) -> *mut c_uchar {
    static mut BUF: [u8; 20] = [0; 20];
    let data = if n == 0 || d.is_null() {
        &[]
    } else {
        slice::from_raw_parts(d, n)
    };
    let h = digest_oneshot(DigestAlg::Sha1, data);
    let dst = if md_out.is_null() {
        (&raw mut BUF).cast::<u8>()
    } else {
        md_out
    };
    ptr::copy_nonoverlapping(h.as_ptr(), dst, 20);
    dst
}

#[no_mangle]
pub unsafe extern "C" fn SHA256(
    d: *const c_uchar,
    n: usize,
    md_out: *mut c_uchar,
) -> *mut c_uchar {
    static mut BUF: [u8; 32] = [0; 32];
    let data = if n == 0 || d.is_null() {
        &[]
    } else {
        slice::from_raw_parts(d, n)
    };
    let h = digest_oneshot(DigestAlg::Sha256, data);
    let dst = if md_out.is_null() {
        (&raw mut BUF).cast::<u8>()
    } else {
        md_out
    };
    ptr::copy_nonoverlapping(h.as_ptr(), dst, 32);
    dst
}

#[no_mangle]
pub unsafe extern "C" fn SHA384(
    d: *const c_uchar,
    n: usize,
    md_out: *mut c_uchar,
) -> *mut c_uchar {
    static mut BUF: [u8; 48] = [0; 48];
    let data = if n == 0 || d.is_null() {
        &[]
    } else {
        slice::from_raw_parts(d, n)
    };
    let h = digest_oneshot(DigestAlg::Sha384, data);
    let dst = if md_out.is_null() {
        (&raw mut BUF).cast::<u8>()
    } else {
        md_out
    };
    ptr::copy_nonoverlapping(h.as_ptr(), dst, 48);
    dst
}

#[no_mangle]
pub unsafe extern "C" fn SHA512(
    d: *const c_uchar,
    n: usize,
    md_out: *mut c_uchar,
) -> *mut c_uchar {
    static mut BUF: [u8; 64] = [0; 64];
    let data = if n == 0 || d.is_null() {
        &[]
    } else {
        slice::from_raw_parts(d, n)
    };
    let h = digest_oneshot(DigestAlg::Sha512, data);
    let dst = if md_out.is_null() {
        (&raw mut BUF).cast::<u8>()
    } else {
        md_out
    };
    ptr::copy_nonoverlapping(h.as_ptr(), dst, 64);
    dst
}

enum SignVerifyState {
    None,
    Sign {
        pkey: Rc<EvpPkeyInner>,
        md: Option<DigestAlg>,
        buf: Vec<u8>,
    },
    Verify {
        pkey: Rc<EvpPkeyInner>,
        md: Option<DigestAlg>,
        buf: Vec<u8>,
    },
}

pub struct EVP_MD_CTX {
    state: Option<DigestState>,
    sv: SignVerifyState,
}

#[no_mangle]
pub extern "C" fn EVP_MD_CTX_new() -> *mut EVP_MD_CTX {
    Box::into_raw(Box::new(EVP_MD_CTX {
        state: None,
        sv: SignVerifyState::None,
    }))
}

#[no_mangle]
pub unsafe extern "C" fn EVP_MD_CTX_free(ctx: *mut EVP_MD_CTX) {
    if !ctx.is_null() {
        drop(Box::from_raw(ctx));
    }
}

#[no_mangle]
pub unsafe extern "C" fn EVP_MD_CTX_reset(ctx: *mut EVP_MD_CTX) -> c_int {
    if ctx.is_null() {
        return 0;
    }
    (*ctx).state = None;
    (*ctx).sv = SignVerifyState::None;
    1
}

#[no_mangle]
pub unsafe extern "C" fn EVP_DigestInit_ex(
    ctx: *mut EVP_MD_CTX,
    type_md: *const EVP_MD,
    _impl_eng: *mut c_void,
) -> c_int {
    if ctx.is_null() || type_md.is_null() {
        return 0;
    }
    (*ctx).state = Some(DigestState::new((*type_md).alg));
    1
}

#[no_mangle]
pub unsafe extern "C" fn EVP_DigestInit(ctx: *mut EVP_MD_CTX, type_md: *const EVP_MD) -> c_int {
    EVP_DigestInit_ex(ctx, type_md, ptr::null_mut())
}

#[no_mangle]
pub unsafe extern "C" fn EVP_DigestUpdate(
    ctx: *mut EVP_MD_CTX,
    d: *const c_void,
    cnt: usize,
) -> c_int {
    if ctx.is_null() || (cnt > 0 && d.is_null()) {
        return 0;
    }
    let slice = if cnt == 0 {
        &[]
    } else {
        slice::from_raw_parts(d as *const u8, cnt)
    };
    match &mut (*ctx).sv {
        SignVerifyState::Sign { buf, .. } | SignVerifyState::Verify { buf, .. } => {
            buf.extend_from_slice(slice);
            return 1;
        }
        SignVerifyState::None => {}
    }
    let Some(st) = (*ctx).state.as_mut() else {
        return 0;
    };
    st.update(slice);
    1
}

#[no_mangle]
pub unsafe extern "C" fn EVP_DigestFinal_ex(
    ctx: *mut EVP_MD_CTX,
    md: *mut c_uchar,
    s: *mut c_uint,
) -> c_int {
    if ctx.is_null() || md.is_null() {
        return 0;
    }
    let Some(st) = (*ctx).state.take() else {
        return 0;
    };
    let out = st.finalize_vec();
    ptr::copy_nonoverlapping(out.as_ptr(), md, out.len());
    if !s.is_null() {
        *s = out.len() as c_uint;
    }
    1
}

#[no_mangle]
pub unsafe extern "C" fn EVP_Digest(
    data: *const c_void,
    count: usize,
    md: *mut c_uchar,
    size: *mut c_uint,
    type_md: *const EVP_MD,
    _impl_eng: *mut c_void,
) -> c_int {
    if md.is_null() || type_md.is_null() || (count > 0 && data.is_null()) {
        return 0;
    }
    let slice = if count == 0 {
        &[]
    } else {
        slice::from_raw_parts(data as *const u8, count)
    };
    let out = digest_oneshot((*type_md).alg, slice);
    ptr::copy_nonoverlapping(out.as_ptr(), md, out.len());
    if !size.is_null() {
        *size = out.len() as c_uint;
    }
    1
}

// ============================================================================
// HMAC, `EVP_Q_mac`, & `PKCS5_PBKDF2_HMAC` (`<openssl/hmac.h>`, `<openssl/kdf.h>`)
// ============================================================================

pub struct HMAC_CTX {
    alg: Option<DigestAlg>,
    key: Vec<u8>,
    state: Option<HmacState>,
}

#[no_mangle]
pub extern "C" fn HMAC_CTX_new() -> *mut HMAC_CTX {
    Box::into_raw(Box::new(HMAC_CTX {
        alg: None,
        key: Vec::new(),
        state: None,
    }))
}

#[no_mangle]
pub unsafe extern "C" fn HMAC_CTX_free(ctx: *mut HMAC_CTX) {
    if !ctx.is_null() {
        drop(Box::from_raw(ctx));
    }
}

#[no_mangle]
pub unsafe extern "C" fn HMAC_Init_ex(
    ctx: *mut HMAC_CTX,
    key: *const c_void,
    len: c_int,
    md: *const EVP_MD,
    _impl_eng: *mut c_void,
) -> c_int {
    if ctx.is_null() || len < 0 {
        return 0;
    }
    let c = &mut *ctx;
    if !md.is_null() {
        c.alg = Some((*md).alg);
    }
    if !key.is_null() {
        c.key = if len == 0 {
            Vec::new()
        } else {
            slice::from_raw_parts(key as *const u8, len as usize).to_vec()
        };
    }
    let Some(alg) = c.alg else {
        return 0;
    };
    c.state = Some(HmacState::new(alg, &c.key));
    1
}

#[no_mangle]
pub unsafe extern "C" fn HMAC_Update(
    ctx: *mut HMAC_CTX,
    data: *const c_uchar,
    len: usize,
) -> c_int {
    if ctx.is_null() || (len > 0 && data.is_null()) {
        return 0;
    }
    let Some(st) = (*ctx).state.as_mut() else {
        return 0;
    };
    if len > 0 {
        st.update(slice::from_raw_parts(data, len));
    }
    1
}

#[no_mangle]
pub unsafe extern "C" fn HMAC_Final(
    ctx: *mut HMAC_CTX,
    md: *mut c_uchar,
    len: *mut c_uint,
) -> c_int {
    if ctx.is_null() || md.is_null() {
        return 0;
    }
    let Some(st) = (*ctx).state.take() else {
        return 0;
    };
    let out = st.finalize();
    ptr::copy_nonoverlapping(out.as_ptr(), md, out.len());
    if !len.is_null() {
        *len = out.len() as c_uint;
    }
    1
}

#[no_mangle]
pub unsafe extern "C" fn HMAC(
    evp_md: *const EVP_MD,
    key: *const c_void,
    key_len: c_int,
    d: *const c_uchar,
    n: usize,
    md: *mut c_uchar,
    md_len: *mut c_uint,
) -> *mut c_uchar {
    static mut BUF: [u8; 64] = [0; 64];
    if evp_md.is_null() || key_len < 0 || (key_len > 0 && key.is_null()) || (n > 0 && d.is_null()) {
        return ptr::null_mut();
    }
    let k = if key_len == 0 {
        &[]
    } else {
        slice::from_raw_parts(key as *const u8, key_len as usize)
    };
    let msg = if n == 0 {
        &[]
    } else {
        slice::from_raw_parts(d, n)
    };
    let out = hmac_oneshot((*evp_md).alg, k, msg);
    let dst = if md.is_null() {
        (&raw mut BUF).cast::<u8>()
    } else {
        md
    };
    ptr::copy_nonoverlapping(out.as_ptr(), dst, out.len());
    if !md_len.is_null() {
        *md_len = out.len() as c_uint;
    }
    dst
}

#[no_mangle]
pub unsafe extern "C" fn EVP_Q_mac(
    _libctx: *mut c_void,
    name: *const c_char,
    _propq: *const c_char,
    subalg: *const c_char,
    _params: *const c_void,
    key: *const c_void,
    keylen: usize,
    data: *const c_uchar,
    datalen: usize,
    out: *mut c_uchar,
    outsize: usize,
    outlen: *mut usize,
) -> *mut c_uchar {
    let Some(mac_name) = cstr_to_str(name) else {
        return ptr::null_mut();
    };
    if !mac_name.eq_ignore_ascii_case("HMAC") {
        return ptr::null_mut();
    }
    let alg = match cstr_to_str(subalg).unwrap_or("SHA256").to_ascii_uppercase().as_str() {
        "SHA1" | "SHA-1" => DigestAlg::Sha1,
        "SHA256" | "SHA-256" => DigestAlg::Sha256,
        "SHA384" | "SHA-384" => DigestAlg::Sha384,
        "SHA512" | "SHA-512" => DigestAlg::Sha512,
        _ => return ptr::null_mut(),
    };
    if out.is_null() || outsize < alg.output_len() {
        return ptr::null_mut();
    }
    let k = if keylen == 0 || key.is_null() {
        &[]
    } else {
        slice::from_raw_parts(key as *const u8, keylen)
    };
    let d = if datalen == 0 || data.is_null() {
        &[]
    } else {
        slice::from_raw_parts(data, datalen)
    };
    let mac = hmac_oneshot(alg, k, d);
    ptr::copy_nonoverlapping(mac.as_ptr(), out, mac.len());
    if !outlen.is_null() {
        *outlen = mac.len();
    }
    out
}

#[no_mangle]
pub unsafe extern "C" fn PKCS5_PBKDF2_HMAC(
    pass: *const c_char,
    passlen: c_int,
    salt: *const c_uchar,
    saltlen: c_int,
    iter: c_int,
    digest: *const EVP_MD,
    keylen: c_int,
    out: *mut c_uchar,
) -> c_int {
    if digest.is_null() || iter <= 0 || keylen < 0 || (keylen > 0 && out.is_null()) || saltlen < 0 {
        return 0;
    }
    let p_bytes: &[u8] = if pass.is_null() {
        &[]
    } else if passlen < 0 {
        cstr_to_str(pass).map_or(&[], |s| s.as_bytes())
    } else {
        slice::from_raw_parts(pass as *const u8, passlen as usize)
    };
    let s_bytes: &[u8] = if salt.is_null() || saltlen == 0 {
        &[]
    } else {
        slice::from_raw_parts(salt, saltlen as usize)
    };
    let dst = if keylen == 0 {
        &mut []
    } else {
        slice::from_raw_parts_mut(out, keylen as usize)
    };
    c_int::from(pbkdf2_hmac((*digest).alg, p_bytes, s_bytes, iter as u32, dst))
}

// ============================================================================
// Symmetric `EVP_CIPHER_CTX` (`<openssl/evp.h>`, `<openssl/aes.h>`)
// ============================================================================

#[repr(C)]
pub struct EVP_CIPHER {
    alg: CipherAlg,
}

static CIPH_AES_128_CBC: EVP_CIPHER = EVP_CIPHER {
    alg: CipherAlg::Aes128Cbc,
};
static CIPH_AES_256_CBC: EVP_CIPHER = EVP_CIPHER {
    alg: CipherAlg::Aes256Cbc,
};
static CIPH_AES_128_CTR: EVP_CIPHER = EVP_CIPHER {
    alg: CipherAlg::Aes128Ctr,
};
static CIPH_AES_256_CTR: EVP_CIPHER = EVP_CIPHER {
    alg: CipherAlg::Aes256Ctr,
};
static CIPH_AES_128_GCM: EVP_CIPHER = EVP_CIPHER {
    alg: CipherAlg::Aes128Gcm,
};
static CIPH_AES_256_GCM: EVP_CIPHER = EVP_CIPHER {
    alg: CipherAlg::Aes256Gcm,
};
static CIPH_CHACHA20_POLY1305: EVP_CIPHER = EVP_CIPHER {
    alg: CipherAlg::ChaCha20Poly1305,
};

#[no_mangle]
pub extern "C" fn EVP_aes_128_cbc() -> *const EVP_CIPHER {
    &CIPH_AES_128_CBC
}
#[no_mangle]
pub extern "C" fn EVP_aes_256_cbc() -> *const EVP_CIPHER {
    &CIPH_AES_256_CBC
}
#[no_mangle]
pub extern "C" fn EVP_aes_128_ctr() -> *const EVP_CIPHER {
    &CIPH_AES_128_CTR
}
#[no_mangle]
pub extern "C" fn EVP_aes_256_ctr() -> *const EVP_CIPHER {
    &CIPH_AES_256_CTR
}
#[no_mangle]
pub extern "C" fn EVP_aes_128_gcm() -> *const EVP_CIPHER {
    &CIPH_AES_128_GCM
}
#[no_mangle]
pub extern "C" fn EVP_aes_256_gcm() -> *const EVP_CIPHER {
    &CIPH_AES_256_GCM
}
#[no_mangle]
pub extern "C" fn EVP_chacha20_poly1305() -> *const EVP_CIPHER {
    &CIPH_CHACHA20_POLY1305
}

pub struct EVP_CIPHER_CTX {
    eng: EvpCipherEngine,
}

#[no_mangle]
pub extern "C" fn EVP_CIPHER_CTX_new() -> *mut EVP_CIPHER_CTX {
    Box::into_raw(Box::new(EVP_CIPHER_CTX {
        eng: EvpCipherEngine::new(),
    }))
}

#[no_mangle]
pub unsafe extern "C" fn EVP_CIPHER_CTX_free(ctx: *mut EVP_CIPHER_CTX) {
    if !ctx.is_null() {
        drop(Box::from_raw(ctx));
    }
}

#[no_mangle]
pub unsafe extern "C" fn EVP_CIPHER_CTX_reset(ctx: *mut EVP_CIPHER_CTX) -> c_int {
    if ctx.is_null() {
        return 0;
    }
    (*ctx).eng.reset();
    1
}

#[no_mangle]
pub unsafe extern "C" fn EVP_CIPHER_CTX_set_padding(
    ctx: *mut EVP_CIPHER_CTX,
    pad: c_int,
) -> c_int {
    if ctx.is_null() {
        return 0;
    }
    (*ctx).eng.padding = pad != 0;
    1
}

unsafe fn cipher_init_common(
    ctx: *mut EVP_CIPHER_CTX,
    cipher: *const EVP_CIPHER,
    key: *const c_uchar,
    iv: *const c_uchar,
    enc: Option<bool>,
) -> c_int {
    if ctx.is_null() {
        return 0;
    }
    let e = &mut (*ctx).eng;
    let alg = if cipher.is_null() {
        None
    } else {
        Some((*cipher).alg)
    };
    let eff_alg = alg.or(e.alg);
    let Some(ca) = eff_alg else {
        return 0;
    };
    let key_sl = if key.is_null() {
        None
    } else {
        Some(slice::from_raw_parts(key, ca.key_len()))
    };
    let iv_len = if ca.is_aead() {
        if alg.is_some() && e.alg != alg {
            ca.default_iv_len()
        } else {
            e.iv_len
        }
    } else {
        ca.default_iv_len()
    };
    let iv_sl = if iv.is_null() {
        None
    } else {
        Some(slice::from_raw_parts(iv, iv_len))
    };
    if e.init(alg, key_sl, iv_sl, enc) {
        1
    } else {
        push_err(ERR_CODE_CRYPTO_FAIL);
        0
    }
}

#[no_mangle]
pub unsafe extern "C" fn EVP_EncryptInit_ex(
    ctx: *mut EVP_CIPHER_CTX,
    cipher: *const EVP_CIPHER,
    _impl_eng: *mut c_void,
    key: *const c_uchar,
    iv: *const c_uchar,
) -> c_int {
    cipher_init_common(ctx, cipher, key, iv, Some(true))
}

#[no_mangle]
pub unsafe extern "C" fn EVP_DecryptInit_ex(
    ctx: *mut EVP_CIPHER_CTX,
    cipher: *const EVP_CIPHER,
    _impl_eng: *mut c_void,
    key: *const c_uchar,
    iv: *const c_uchar,
) -> c_int {
    cipher_init_common(ctx, cipher, key, iv, Some(false))
}

#[no_mangle]
pub unsafe extern "C" fn EVP_CipherInit_ex(
    ctx: *mut EVP_CIPHER_CTX,
    cipher: *const EVP_CIPHER,
    _impl_eng: *mut c_void,
    key: *const c_uchar,
    iv: *const c_uchar,
    enc: c_int,
) -> c_int {
    let opt_enc = if enc < 0 { None } else { Some(enc != 0) };
    cipher_init_common(ctx, cipher, key, iv, opt_enc)
}

unsafe fn cipher_update_common(
    ctx: *mut EVP_CIPHER_CTX,
    out: *mut c_uchar,
    outl: *mut c_int,
    in_buf: *const c_uchar,
    inl: c_int,
) -> c_int {
    if ctx.is_null() || outl.is_null() || inl < 0 || (inl > 0 && in_buf.is_null()) {
        return 0;
    }
    let input = if inl == 0 {
        &[]
    } else {
        slice::from_raw_parts(in_buf, inl as usize)
    };
    // OpenSSL AEAD AAD convention: `out == NULL` appends Additional Authenticated Data!
    if out.is_null() {
        if (*ctx).eng.add_aad(input) {
            *outl = inl;
            return 1;
        }
        push_err(ERR_CODE_CRYPTO_FAIL);
        return 0;
    }
    let Some(produced) = (*ctx).eng.update(input) else {
        push_err(ERR_CODE_CRYPTO_FAIL);
        return 0;
    };
    if !produced.is_empty() {
        ptr::copy_nonoverlapping(produced.as_ptr(), out, produced.len());
    }
    *outl = produced.len() as c_int;
    1
}

#[no_mangle]
pub unsafe extern "C" fn EVP_EncryptUpdate(
    ctx: *mut EVP_CIPHER_CTX,
    out: *mut c_uchar,
    outl: *mut c_int,
    in_buf: *const c_uchar,
    inl: c_int,
) -> c_int {
    cipher_update_common(ctx, out, outl, in_buf, inl)
}

#[no_mangle]
pub unsafe extern "C" fn EVP_DecryptUpdate(
    ctx: *mut EVP_CIPHER_CTX,
    out: *mut c_uchar,
    outl: *mut c_int,
    in_buf: *const c_uchar,
    inl: c_int,
) -> c_int {
    cipher_update_common(ctx, out, outl, in_buf, inl)
}

#[no_mangle]
pub unsafe extern "C" fn EVP_CipherUpdate(
    ctx: *mut EVP_CIPHER_CTX,
    out: *mut c_uchar,
    outl: *mut c_int,
    in_buf: *const c_uchar,
    inl: c_int,
) -> c_int {
    cipher_update_common(ctx, out, outl, in_buf, inl)
}

unsafe fn cipher_final_common(
    ctx: *mut EVP_CIPHER_CTX,
    outm: *mut c_uchar,
    outl: *mut c_int,
) -> c_int {
    if ctx.is_null() || outl.is_null() {
        return 0;
    }
    let Some(tail) = (*ctx).eng.finalize() else {
        push_err(ERR_CODE_CRYPTO_FAIL);
        return 0;
    };
    if !tail.is_empty() {
        if outm.is_null() {
            return 0;
        }
        ptr::copy_nonoverlapping(tail.as_ptr(), outm, tail.len());
    }
    *outl = tail.len() as c_int;
    1
}

#[no_mangle]
pub unsafe extern "C" fn EVP_EncryptFinal_ex(
    ctx: *mut EVP_CIPHER_CTX,
    outm: *mut c_uchar,
    outl: *mut c_int,
) -> c_int {
    cipher_final_common(ctx, outm, outl)
}

#[no_mangle]
pub unsafe extern "C" fn EVP_DecryptFinal_ex(
    ctx: *mut EVP_CIPHER_CTX,
    outm: *mut c_uchar,
    outl: *mut c_int,
) -> c_int {
    cipher_final_common(ctx, outm, outl)
}

#[no_mangle]
pub unsafe extern "C" fn EVP_CipherFinal_ex(
    ctx: *mut EVP_CIPHER_CTX,
    outm: *mut c_uchar,
    outl: *mut c_int,
) -> c_int {
    cipher_final_common(ctx, outm, outl)
}

#[no_mangle]
pub unsafe extern "C" fn EVP_CIPHER_CTX_ctrl(
    ctx: *mut EVP_CIPHER_CTX,
    ctrl_type: c_int,
    arg: c_int,
    ptr_arg: *mut c_void,
) -> c_int {
    if ctx.is_null() {
        return 0;
    }
    let e = &mut (*ctx).eng;
    match ctrl_type {
        EVP_CTRL_AEAD_SET_IVLEN => {
            if arg <= 0 || !e.set_iv_len(arg as usize) {
                return 0;
            }
            1
        }
        EVP_CTRL_AEAD_GET_TAG => {
            if arg != 16 || ptr_arg.is_null() || !e.has_tag {
                return 0;
            }
            ptr::copy_nonoverlapping(e.tag.as_ptr(), ptr_arg as *mut u8, 16);
            1
        }
        EVP_CTRL_AEAD_SET_TAG => {
            if arg != 16 || ptr_arg.is_null() {
                return 0;
            }
            ptr::copy_nonoverlapping(ptr_arg as *const u8, e.tag.as_mut_ptr(), 16);
            e.has_tag = true;
            1
        }
        _ => 0,
    }
}

// ============================================================================
// `EVP_PKEY`, `EVP_PKEY_CTX` (HKDF / Keygen / Derive), `BIO`, & `X509`
// ============================================================================

struct EvpPkeyInner {
    id: c_int,
    pub_key: Option<PublicKeyData>,
    priv_key: Option<PrivateKeyData>,
}

pub struct EVP_PKEY {
    inner: Rc<EvpPkeyInner>,
}

#[no_mangle]
pub extern "C" fn EVP_PKEY_new() -> *mut EVP_PKEY {
    Box::into_raw(Box::new(EVP_PKEY {
        inner: Rc::new(EvpPkeyInner {
            id: EVP_PKEY_NONE,
            pub_key: None,
            priv_key: None,
        }),
    }))
}

#[no_mangle]
pub unsafe extern "C" fn EVP_PKEY_free(pkey: *mut EVP_PKEY) {
    if !pkey.is_null() {
        drop(Box::from_raw(pkey));
    }
}

#[no_mangle]
pub unsafe extern "C" fn EVP_PKEY_up_ref(pkey: *mut EVP_PKEY) -> c_int {
    if pkey.is_null() {
        0
    } else {
        1
    }
}

#[no_mangle]
pub unsafe extern "C" fn EVP_PKEY_base_id(pkey: *const EVP_PKEY) -> c_int {
    if pkey.is_null() {
        EVP_PKEY_NONE
    } else {
        (&(*pkey).inner).id
    }
}

#[no_mangle]
pub unsafe extern "C" fn EVP_PKEY_new_raw_private_key(
    type_id: c_int,
    _e: *mut c_void,
    priv_bytes: *const c_uchar,
    len: usize,
) -> *mut EVP_PKEY {
    if priv_bytes.is_null() || len != 32 {
        return ptr::null_mut();
    }
    let mut raw = [0u8; 32];
    raw.copy_from_slice(slice::from_raw_parts(priv_bytes, 32));
    let (pub_k, priv_k) = match type_id {
        EVP_PKEY_ED25519 => (
            PublicKeyData::Ed25519(ed25519_public_from_seed(&raw)),
            PrivateKeyData::Ed25519Seed(raw),
        ),
        EVP_PKEY_X25519 => (
            PublicKeyData::X25519(x25519_public_from_private(&raw)),
            PrivateKeyData::X25519(raw),
        ),
        EVP_PKEY_EC => {
            let Some(sec1) = p256_public_from_private(&raw) else {
                return ptr::null_mut();
            };
            (PublicKeyData::P256(sec1), PrivateKeyData::P256(raw))
        }
        _ => return ptr::null_mut(),
    };
    Box::into_raw(Box::new(EVP_PKEY {
        inner: Rc::new(EvpPkeyInner {
            id: type_id,
            pub_key: Some(pub_k),
            priv_key: Some(priv_k),
        }),
    }))
}

#[no_mangle]
pub unsafe extern "C" fn EVP_PKEY_new_raw_public_key(
    type_id: c_int,
    _e: *mut c_void,
    pub_bytes: *const c_uchar,
    len: usize,
) -> *mut EVP_PKEY {
    if pub_bytes.is_null() {
        return ptr::null_mut();
    }
    let sl = slice::from_raw_parts(pub_bytes, len);
    let pub_k = match (type_id, len) {
        (EVP_PKEY_ED25519, 32) => {
            let mut k = [0u8; 32];
            k.copy_from_slice(sl);
            PublicKeyData::Ed25519(k)
        }
        (EVP_PKEY_X25519, 32) => {
            let mut k = [0u8; 32];
            k.copy_from_slice(sl);
            PublicKeyData::X25519(k)
        }
        (EVP_PKEY_EC, 65) if sl[0] == 0x04 => {
            let mut k = [0u8; 65];
            k.copy_from_slice(sl);
            PublicKeyData::P256(k)
        }
        _ => return ptr::null_mut(),
    };
    Box::into_raw(Box::new(EVP_PKEY {
        inner: Rc::new(EvpPkeyInner {
            id: type_id,
            pub_key: Some(pub_k),
            priv_key: None,
        }),
    }))
}

#[no_mangle]
pub unsafe extern "C" fn EVP_PKEY_get_raw_public_key(
    pkey: *const EVP_PKEY,
    pub_out: *mut c_uchar,
    len: *mut usize,
) -> c_int {
    if pkey.is_null() || len.is_null() {
        return 0;
    }
    let bytes: &[u8] = match (&(*pkey).inner).pub_key.as_ref() {
        Some(PublicKeyData::Ed25519(k) | PublicKeyData::X25519(k)) => k,
        Some(PublicKeyData::P256(k)) => k,
        _ => return 0,
    };
    if !pub_out.is_null() {
        if *len < bytes.len() {
            return 0;
        }
        ptr::copy_nonoverlapping(bytes.as_ptr(), pub_out, bytes.len());
    }
    *len = bytes.len();
    1
}

#[no_mangle]
pub unsafe extern "C" fn EVP_PKEY_get_raw_private_key(
    pkey: *const EVP_PKEY,
    priv_out: *mut c_uchar,
    len: *mut usize,
) -> c_int {
    if pkey.is_null() || len.is_null() {
        return 0;
    }
    let bytes: &[u8] = match (&(*pkey).inner).priv_key.as_ref() {
        Some(
            PrivateKeyData::Ed25519Seed(k) | PrivateKeyData::X25519(k) | PrivateKeyData::P256(k),
        ) => k,
        None => return 0,
    };
    if !priv_out.is_null() {
        if *len < bytes.len() {
            return 0;
        }
        ptr::copy_nonoverlapping(bytes.as_ptr(), priv_out, bytes.len());
    }
    *len = bytes.len();
    1
}

#[no_mangle]
pub unsafe extern "C" fn EVP_DigestSignInit(
    ctx: *mut EVP_MD_CTX,
    _pctx: *mut *mut EVP_PKEY_CTX,
    type_md: *const EVP_MD,
    _e: *mut c_void,
    pkey: *mut EVP_PKEY,
) -> c_int {
    if ctx.is_null() || pkey.is_null() {
        return 0;
    }
    let md = if type_md.is_null() {
        None
    } else {
        Some((*type_md).alg)
    };
    (*ctx).sv = SignVerifyState::Sign {
        pkey: (*pkey).inner.clone(),
        md,
        buf: Vec::new(),
    };
    1
}

#[no_mangle]
pub unsafe extern "C" fn EVP_DigestSign(
    ctx: *mut EVP_MD_CTX,
    sigret: *mut c_uchar,
    siglen: *mut usize,
    tbs: *const c_uchar,
    tbslen: usize,
) -> c_int {
    if ctx.is_null() || siglen.is_null() || (tbslen > 0 && tbs.is_null()) {
        return 0;
    }
    let SignVerifyState::Sign { pkey, md, .. } = &(*ctx).sv else {
        return 0;
    };
    let msg = if tbslen == 0 {
        &[]
    } else {
        slice::from_raw_parts(tbs, tbslen)
    };
    let sig_vec: Vec<u8> = match pkey.priv_key.as_ref() {
        Some(PrivateKeyData::Ed25519Seed(seed)) => {
            if sigret.is_null() {
                *siglen = 64;
                return 1;
            }
            ed25519_sign(seed, msg).to_vec()
        }
        Some(PrivateKeyData::P256(d)) => {
            if sigret.is_null() {
                *siglen = 72;
                return 1;
            }
            let halg = md.unwrap_or(DigestAlg::Sha256);
            let dig = digest_oneshot(halg, msg);
            let Some(der) = p256_ecdsa_sign_der(d, &dig) else {
                return 0;
            };
            der
        }
        _ => return 0,
    };
    if *siglen < sig_vec.len() {
        return 0;
    }
    ptr::copy_nonoverlapping(sig_vec.as_ptr(), sigret, sig_vec.len());
    *siglen = sig_vec.len();
    1
}

#[no_mangle]
pub unsafe extern "C" fn EVP_DigestVerifyInit(
    ctx: *mut EVP_MD_CTX,
    _pctx: *mut *mut EVP_PKEY_CTX,
    type_md: *const EVP_MD,
    _e: *mut c_void,
    pkey: *mut EVP_PKEY,
) -> c_int {
    if ctx.is_null() || pkey.is_null() {
        return 0;
    }
    let md = if type_md.is_null() {
        None
    } else {
        Some((*type_md).alg)
    };
    (*ctx).sv = SignVerifyState::Verify {
        pkey: (*pkey).inner.clone(),
        md,
        buf: Vec::new(),
    };
    1
}

#[no_mangle]
pub unsafe extern "C" fn EVP_DigestVerify(
    ctx: *mut EVP_MD_CTX,
    sigret: *const c_uchar,
    siglen: usize,
    tbs: *const c_uchar,
    tbslen: usize,
) -> c_int {
    if ctx.is_null() || sigret.is_null() || (tbslen > 0 && tbs.is_null()) {
        return 0;
    }
    let SignVerifyState::Verify { pkey, md, .. } = &(*ctx).sv else {
        return 0;
    };
    let Some(pub_k) = pkey.pub_key.as_ref() else {
        return 0;
    };
    let sig = slice::from_raw_parts(sigret, siglen);
    let msg = if tbslen == 0 {
        &[]
    } else {
        slice::from_raw_parts(tbs, tbslen)
    };
    let ok = match pub_k {
        PublicKeyData::Ed25519(pk) => ed25519_verify(pk, msg, sig),
        PublicKeyData::P256(_) => {
            let halg = md.unwrap_or(DigestAlg::Sha256);
            verify_signature_with_pubkey(pub_k, X509SigAlg::EcdsaP256(halg), msg, sig)
        }
        PublicKeyData::Rsa { .. } => {
            let halg = md.unwrap_or(DigestAlg::Sha256);
            verify_signature_with_pubkey(pub_k, X509SigAlg::RsaPkcs1(halg), msg, sig)
                || verify_signature_with_pubkey(pub_k, X509SigAlg::RsaPss(halg), msg, sig)
        }
        PublicKeyData::X25519(_) => false,
    };
    c_int::from(ok)
}

#[no_mangle]
pub unsafe extern "C" fn EVP_DigestVerifyFinal(
    ctx: *mut EVP_MD_CTX,
    sig: *const c_uchar,
    siglen: usize,
) -> c_int {
    if ctx.is_null() || sig.is_null() {
        return 0;
    }
    let buf_copy = match &(*ctx).sv {
        SignVerifyState::Verify { buf, .. } => buf.clone(),
        _ => return 0,
    };
    EVP_DigestVerify(ctx, sig, siglen, buf_copy.as_ptr(), buf_copy.len())
}

pub struct EVP_PKEY_CTX {
    id: c_int,
    own_key: Option<Rc<EvpPkeyInner>>,
    peer_key: Option<Rc<EvpPkeyInner>>,
    hkdf_md: Option<DigestAlg>,
    hkdf_salt: Vec<u8>,
    hkdf_key: Vec<u8>,
    hkdf_info: Vec<u8>,
}

#[no_mangle]
pub extern "C" fn EVP_PKEY_CTX_new_id(id: c_int, _e: *mut c_void) -> *mut EVP_PKEY_CTX {
    Box::into_raw(Box::new(EVP_PKEY_CTX {
        id,
        own_key: None,
        peer_key: None,
        hkdf_md: None,
        hkdf_salt: Vec::new(),
        hkdf_key: Vec::new(),
        hkdf_info: Vec::new(),
    }))
}

#[no_mangle]
pub unsafe extern "C" fn EVP_PKEY_CTX_new(
    pkey: *mut EVP_PKEY,
    _e: *mut c_void,
) -> *mut EVP_PKEY_CTX {
    if pkey.is_null() {
        return ptr::null_mut();
    }
    let inner = (*pkey).inner.clone();
    Box::into_raw(Box::new(EVP_PKEY_CTX {
        id: inner.id,
        own_key: Some(inner),
        peer_key: None,
        hkdf_md: None,
        hkdf_salt: Vec::new(),
        hkdf_key: Vec::new(),
        hkdf_info: Vec::new(),
    }))
}

#[no_mangle]
pub unsafe extern "C" fn EVP_PKEY_CTX_free(ctx: *mut EVP_PKEY_CTX) {
    if !ctx.is_null() {
        drop(Box::from_raw(ctx));
    }
}

#[no_mangle]
pub unsafe extern "C" fn EVP_PKEY_keygen_init(ctx: *mut EVP_PKEY_CTX) -> c_int {
    c_int::from(!ctx.is_null())
}

#[no_mangle]
pub unsafe extern "C" fn EVP_PKEY_keygen(
    ctx: *mut EVP_PKEY_CTX,
    ppkey: *mut *mut EVP_PKEY,
) -> c_int {
    if ctx.is_null() || ppkey.is_null() {
        return 0;
    }
    let mut rnd = [0u8; 32];
    if !fill_csprng(&mut rnd) {
        return 0;
    }
    if (*ctx).id == EVP_PKEY_EC {
        rnd[0] &= 0x7F;
        if rnd == [0u8; 32] {
            rnd[31] = 1;
        }
    }
    let pk = EVP_PKEY_new_raw_private_key((*ctx).id, ptr::null_mut(), rnd.as_ptr(), 32);
    if pk.is_null() {
        return 0;
    }
    *ppkey = pk;
    1
}

#[no_mangle]
pub unsafe extern "C" fn EVP_PKEY_derive_init(ctx: *mut EVP_PKEY_CTX) -> c_int {
    c_int::from(!ctx.is_null())
}

#[no_mangle]
pub unsafe extern "C" fn EVP_PKEY_derive_set_peer(
    ctx: *mut EVP_PKEY_CTX,
    peer: *mut EVP_PKEY,
) -> c_int {
    if ctx.is_null() || peer.is_null() {
        return 0;
    }
    (*ctx).peer_key = Some((*peer).inner.clone());
    1
}

#[no_mangle]
pub unsafe extern "C" fn EVP_PKEY_CTX_set_hkdf_md(
    ctx: *mut EVP_PKEY_CTX,
    md: *const EVP_MD,
) -> c_int {
    if ctx.is_null() || md.is_null() {
        return 0;
    }
    (*ctx).hkdf_md = Some((*md).alg);
    1
}

#[no_mangle]
pub unsafe extern "C" fn EVP_PKEY_CTX_set1_hkdf_salt(
    ctx: *mut EVP_PKEY_CTX,
    salt: *const c_uchar,
    saltlen: c_int,
) -> c_int {
    if ctx.is_null() || saltlen < 0 || (saltlen > 0 && salt.is_null()) {
        return 0;
    }
    (*ctx).hkdf_salt = if saltlen == 0 {
        Vec::new()
    } else {
        slice::from_raw_parts(salt, saltlen as usize).to_vec()
    };
    1
}

#[no_mangle]
pub unsafe extern "C" fn EVP_PKEY_CTX_set1_hkdf_key(
    ctx: *mut EVP_PKEY_CTX,
    key: *const c_uchar,
    keylen: c_int,
) -> c_int {
    if ctx.is_null() || keylen < 0 || (keylen > 0 && key.is_null()) {
        return 0;
    }
    (*ctx).hkdf_key = if keylen == 0 {
        Vec::new()
    } else {
        slice::from_raw_parts(key, keylen as usize).to_vec()
    };
    1
}

#[no_mangle]
pub unsafe extern "C" fn EVP_PKEY_CTX_add1_hkdf_info(
    ctx: *mut EVP_PKEY_CTX,
    info: *const c_uchar,
    infolen: c_int,
) -> c_int {
    if ctx.is_null() || infolen < 0 || (infolen > 0 && info.is_null()) {
        return 0;
    }
    if infolen > 0 {
        (*ctx)
            .hkdf_info
            .extend_from_slice(slice::from_raw_parts(info, infolen as usize));
    }
    1
}

#[no_mangle]
pub unsafe extern "C" fn EVP_PKEY_derive(
    ctx: *mut EVP_PKEY_CTX,
    key: *mut c_uchar,
    keylen: *mut usize,
) -> c_int {
    if ctx.is_null() || keylen.is_null() {
        return 0;
    }
    let c = &*ctx;
    if c.id == EVP_PKEY_HKDF {
        let Some(alg) = c.hkdf_md else {
            return 0;
        };
        if key.is_null() {
            return 1;
        }
        let prk = hkdf_extract(alg, &c.hkdf_salt, &c.hkdf_key);
        let Some(okm) = hkdf_expand(alg, &prk, &c.hkdf_info, *keylen) else {
            return 0;
        };
        ptr::copy_nonoverlapping(okm.as_ptr(), key, okm.len());
        return 1;
    }
    if key.is_null() {
        *keylen = 32;
        return 1;
    }
    if *keylen < 32 {
        return 0;
    }
    let (Some(own), Some(peer)) = (c.own_key.as_ref(), c.peer_key.as_ref()) else {
        return 0;
    };
    let shared: [u8; 32] = match (own.priv_key.as_ref(), peer.pub_key.as_ref()) {
        (Some(PrivateKeyData::X25519(sk)), Some(PublicKeyData::X25519(pk))) => {
            x25519_scalarmult(sk, pk)
        }
        (Some(PrivateKeyData::P256(sk)), Some(PublicKeyData::P256(pk))) => {
            let Some(ss) = p256_ecdh(sk, pk) else {
                return 0;
            };
            ss
        }
        _ => return 0,
    };
    ptr::copy_nonoverlapping(shared.as_ptr(), key, 32);
    *keylen = 32;
    1
}

// ============================================================================
// `BIO` (`<openssl/bio.h>`) & `X509` / `PEM` (`<openssl/x509.h>`, `<openssl/pem.h>`)
// ============================================================================

#[repr(C)]
pub struct BIO_METHOD {
    kind: u8,
}

static BIO_MEM_METHOD: BIO_METHOD = BIO_METHOD { kind: 1 };

#[no_mangle]
pub extern "C" fn BIO_s_mem() -> *const BIO_METHOD {
    &BIO_MEM_METHOD
}

struct BioBuf {
    data: Vec<u8>,
    pos: usize,
}

enum BioInner {
    Mem(BioBuf),
    Pair {
        rx: Rc<RefCell<BioBuf>>,
        tx: Rc<RefCell<BioBuf>>,
    },
}

pub struct BIO {
    inner: BioInner,
}

#[no_mangle]
pub unsafe extern "C" fn BIO_new(method: *const BIO_METHOD) -> *mut BIO {
    if method.is_null() {
        return ptr::null_mut();
    }
    Box::into_raw(Box::new(BIO {
        inner: BioInner::Mem(BioBuf {
            data: Vec::new(),
            pos: 0,
        }),
    }))
}

#[no_mangle]
pub unsafe extern "C" fn BIO_new_mem_buf(buf: *const c_void, len: c_int) -> *mut BIO {
    if buf.is_null() {
        return ptr::null_mut();
    }
    let slice: &[u8] = if len < 0 {
        cstr_to_str(buf as *const c_char).map_or(&[][..], |s| s.as_bytes())
    } else if len == 0 {
        &[]
    } else {
        slice::from_raw_parts(buf as *const u8, len as usize)
    };
    Box::into_raw(Box::new(BIO {
        inner: BioInner::Mem(BioBuf {
            data: slice.to_vec(),
            pos: 0,
        }),
    }))
}

#[no_mangle]
pub unsafe extern "C" fn BIO_new_bio_pair(
    bio1: *mut *mut BIO,
    _writebuf1: usize,
    bio2: *mut *mut BIO,
    _writebuf2: usize,
) -> c_int {
    if bio1.is_null() || bio2.is_null() {
        return 0;
    }
    let q_a_to_b = Rc::new(RefCell::new(BioBuf {
        data: Vec::new(),
        pos: 0,
    }));
    let q_b_to_a = Rc::new(RefCell::new(BioBuf {
        data: Vec::new(),
        pos: 0,
    }));
    *bio1 = Box::into_raw(Box::new(BIO {
        inner: BioInner::Pair {
            rx: q_b_to_a.clone(),
            tx: q_a_to_b.clone(),
        },
    }));
    *bio2 = Box::into_raw(Box::new(BIO {
        inner: BioInner::Pair {
            rx: q_a_to_b,
            tx: q_b_to_a,
        },
    }));
    1
}

#[no_mangle]
pub unsafe extern "C" fn BIO_read(b: *mut BIO, data: *mut c_void, dlen: c_int) -> c_int {
    if b.is_null() || data.is_null() || dlen <= 0 {
        return -1;
    }
    let read_from = |bb: &mut BioBuf, dst: &mut [u8]| -> c_int {
        if bb.pos >= bb.data.len() {
            return -1;
        }
        let take = (bb.data.len() - bb.pos).min(dst.len());
        dst[..take].copy_from_slice(&bb.data[bb.pos..bb.pos + take]);
        bb.pos += take;
        if bb.pos >= bb.data.len() {
            bb.data.clear();
            bb.pos = 0;
        }
        take as c_int
    };
    let dst = slice::from_raw_parts_mut(data as *mut u8, dlen as usize);
    match &mut (*b).inner {
        BioInner::Mem(bb) => read_from(bb, dst),
        BioInner::Pair { rx, .. } => read_from(&mut rx.borrow_mut(), dst),
    }
}

#[no_mangle]
pub unsafe extern "C" fn BIO_write(b: *mut BIO, data: *const c_void, dlen: c_int) -> c_int {
    if b.is_null() || data.is_null() || dlen <= 0 {
        return -1;
    }
    let src = slice::from_raw_parts(data as *const u8, dlen as usize);
    match &mut (*b).inner {
        BioInner::Mem(bb) => bb.data.extend_from_slice(src),
        BioInner::Pair { tx, .. } => tx.borrow_mut().data.extend_from_slice(src),
    }
    dlen
}

#[no_mangle]
pub unsafe extern "C" fn BIO_ctrl_pending(b: *mut BIO) -> usize {
    if b.is_null() {
        return 0;
    }
    match &(*b).inner {
        BioInner::Mem(bb) => bb.data.len().saturating_sub(bb.pos),
        BioInner::Pair { rx, .. } => {
            let bb = rx.borrow();
            bb.data.len().saturating_sub(bb.pos)
        }
    }
}

#[no_mangle]
pub unsafe extern "C" fn BIO_free(a: *mut BIO) -> c_int {
    if !a.is_null() {
        drop(Box::from_raw(a));
    }
    1
}

#[no_mangle]
pub unsafe extern "C" fn BIO_free_all(a: *mut BIO) {
    let _ = BIO_free(a);
}

fn bio_drain_bytes(b: &mut BIO) -> Vec<u8> {
    let mut out = Vec::new();
    let mut chunk = [0u8; 512];
    loop {
        let n = unsafe { BIO_read(b, chunk.as_mut_ptr() as *mut c_void, chunk.len() as c_int) };
        if n <= 0 {
            break;
        }
        out.extend_from_slice(&chunk[..n as usize]);
    }
    out
}

pub struct X509_NAME {
    cn: String,
}

pub struct X509 {
    parsed: ParsedX509,
    subject_name: X509_NAME,
    issuer_name: X509_NAME,
}

impl X509 {
    fn from_parsed(parsed: ParsedX509) -> Self {
        let subject_name = X509_NAME {
            cn: parsed.subject_cn.clone(),
        };
        let issuer_name = X509_NAME {
            cn: parsed.issuer_cn.clone(),
        };
        Self {
            parsed,
            subject_name,
            issuer_name,
        }
    }
}

#[no_mangle]
pub unsafe extern "C" fn X509_free(a: *mut X509) {
    if !a.is_null() {
        drop(Box::from_raw(a));
    }
}

#[no_mangle]
pub unsafe extern "C" fn d2i_X509(
    a: *mut *mut X509,
    pp: *mut *const c_uchar,
    length: c_long,
) -> *mut X509 {
    if pp.is_null() || (*pp).is_null() || length <= 0 {
        return ptr::null_mut();
    }
    let sl = slice::from_raw_parts(*pp, length as usize);
    let Some(parsed) = parse_x509_der(sl) else {
        push_err(ERR_CODE_CRYPTO_FAIL);
        return ptr::null_mut();
    };
    let consumed = parsed.raw_der.len();
    *pp = (*pp).add(consumed);
    let cert = Box::into_raw(Box::new(X509::from_parsed(parsed)));
    if !a.is_null() {
        if !(*a).is_null() {
            X509_free(*a);
        }
        *a = cert;
    }
    cert
}

#[no_mangle]
pub unsafe extern "C" fn PEM_read_bio_X509(
    bp: *mut BIO,
    x: *mut *mut X509,
    _cb: *const c_void,
    _u: *mut c_void,
) -> *mut X509 {
    if bp.is_null() {
        return ptr::null_mut();
    }
    let raw = bio_drain_bytes(&mut *bp);
    for (label, der) in pem_decode_blocks(&raw) {
        if label.contains("CERTIFICATE") {
            if let Some(parsed) = parse_x509_der(&der) {
                let cert = Box::into_raw(Box::new(X509::from_parsed(parsed)));
                if !x.is_null() {
                    *x = cert;
                }
                return cert;
            }
        }
    }
    push_err(ERR_CODE_CRYPTO_FAIL);
    ptr::null_mut()
}

#[no_mangle]
pub unsafe extern "C" fn PEM_read_bio_PUBKEY(
    bp: *mut BIO,
    x: *mut *mut EVP_PKEY,
    _cb: *const c_void,
    _u: *mut c_void,
) -> *mut EVP_PKEY {
    if bp.is_null() {
        return ptr::null_mut();
    }
    let raw = bio_drain_bytes(&mut *bp);
    for (label, der) in pem_decode_blocks(&raw) {
        if label == "PUBLIC KEY" {
            if let Some(pk) = parse_spki(&der) {
                let id = match &pk {
                    PublicKeyData::Rsa { .. } => EVP_PKEY_RSA,
                    PublicKeyData::P256(_) => EVP_PKEY_EC,
                    PublicKeyData::Ed25519(_) => EVP_PKEY_ED25519,
                    PublicKeyData::X25519(_) => EVP_PKEY_X25519,
                };
                let pkey = Box::into_raw(Box::new(EVP_PKEY {
                    inner: Rc::new(EvpPkeyInner {
                        id,
                        pub_key: Some(pk),
                        priv_key: None,
                    }),
                }));
                if !x.is_null() {
                    *x = pkey;
                }
                return pkey;
            }
        }
    }
    ptr::null_mut()
}

#[no_mangle]
pub unsafe extern "C" fn PEM_read_bio_PrivateKey(
    bp: *mut BIO,
    x: *mut *mut EVP_PKEY,
    _cb: *const c_void,
    _u: *mut c_void,
) -> *mut EVP_PKEY {
    if bp.is_null() {
        return ptr::null_mut();
    }
    let raw = bio_drain_bytes(&mut *bp);
    for (label, der) in pem_decode_blocks(&raw) {
        if label == "PRIVATE KEY" {
            if let Some(sk) = parse_pkcs8_private_key(&der) {
                let (id, pk) = match &sk {
                    PrivateKeyData::Ed25519Seed(s) => (
                        EVP_PKEY_ED25519,
                        PublicKeyData::Ed25519(ed25519_public_from_seed(s)),
                    ),
                    PrivateKeyData::X25519(s) => (
                        EVP_PKEY_X25519,
                        PublicKeyData::X25519(x25519_public_from_private(s)),
                    ),
                    PrivateKeyData::P256(s) => {
                        let Some(sec1) = p256_public_from_private(s) else {
                            continue;
                        };
                        (EVP_PKEY_EC, PublicKeyData::P256(sec1))
                    }
                };
                let pkey = Box::into_raw(Box::new(EVP_PKEY {
                    inner: Rc::new(EvpPkeyInner {
                        id,
                        pub_key: Some(pk),
                        priv_key: Some(sk),
                    }),
                }));
                if !x.is_null() {
                    *x = pkey;
                }
                return pkey;
            }
        }
    }
    ptr::null_mut()
}

#[no_mangle]
pub unsafe extern "C" fn X509_get_pubkey(x: *mut X509) -> *mut EVP_PKEY {
    if x.is_null() {
        return ptr::null_mut();
    }
    let pk = (*x).parsed.pub_key.clone();
    let id = match &pk {
        PublicKeyData::Rsa { .. } => EVP_PKEY_RSA,
        PublicKeyData::P256(_) => EVP_PKEY_EC,
        PublicKeyData::Ed25519(_) => EVP_PKEY_ED25519,
        PublicKeyData::X25519(_) => EVP_PKEY_X25519,
    };
    Box::into_raw(Box::new(EVP_PKEY {
        inner: Rc::new(EvpPkeyInner {
            id,
            pub_key: Some(pk),
            priv_key: None,
        }),
    }))
}

#[no_mangle]
pub unsafe extern "C" fn X509_get_subject_name(a: *const X509) -> *mut X509_NAME {
    if a.is_null() {
        ptr::null_mut()
    } else {
        (&raw const (*a).subject_name) as *mut X509_NAME
    }
}

#[no_mangle]
pub unsafe extern "C" fn X509_get_issuer_name(a: *const X509) -> *mut X509_NAME {
    if a.is_null() {
        ptr::null_mut()
    } else {
        (&raw const (*a).issuer_name) as *mut X509_NAME
    }
}

#[no_mangle]
pub unsafe extern "C" fn X509_NAME_oneline(
    a: *const X509_NAME,
    buf: *mut c_char,
    size: c_int,
) -> *mut c_char {
    if a.is_null() {
        return ptr::null_mut();
    }
    let formatted = format!("/CN={}", (*a).cn);
    let bytes = formatted.as_bytes();
    if buf.is_null() {
        let p = malloc(bytes.len() + 1) as *mut c_char;
        if !p.is_null() {
            ptr::copy_nonoverlapping(bytes.as_ptr() as *const c_char, p, bytes.len());
            *p.add(bytes.len()) = 0;
        }
        p
    } else {
        if size <= 0 {
            return ptr::null_mut();
        }
        let n = bytes.len().min((size as usize) - 1);
        ptr::copy_nonoverlapping(bytes.as_ptr() as *const c_char, buf, n);
        *buf.add(n) = 0;
        buf
    }
}

#[no_mangle]
pub unsafe extern "C" fn X509_verify(a: *mut X509, r: *mut EVP_PKEY) -> c_int {
    if a.is_null() || r.is_null() {
        return 0;
    }
    let Some(pk) = (&(*r).inner).pub_key.as_ref() else {
        return 0;
    };
    c_int::from(verify_signature_with_pubkey(
        pk,
        (*a).parsed.sig_alg,
        &(*a).parsed.tbs_raw,
        &(*a).parsed.sig_bytes,
    ))
}

#[no_mangle]
pub unsafe extern "C" fn X509_check_host(
    x: *mut X509,
    chk: *const c_char,
    chklen: usize,
    _flags: c_uint,
    _peername: *mut *mut c_char,
) -> c_int {
    if x.is_null() || chk.is_null() {
        return -1;
    }
    let s = if chklen == 0 {
        cstr_to_str(chk).unwrap_or("")
    } else {
        core::str::from_utf8(slice::from_raw_parts(chk as *const u8, chklen)).unwrap_or("")
    };
    if verify_cert_hostname(&(*x).parsed, s).is_ok() {
        1
    } else {
        0
    }
}

#[no_mangle]
pub unsafe extern "C" fn X509_check_ip_asc(
    x: *mut X509,
    ipasc: *const c_char,
    _flags: c_uint,
) -> c_int {
    let Some(ip_str) = cstr_to_str(ipasc) else {
        return -1;
    };
    if x.is_null() {
        return -1;
    }
    if verify_cert_hostname(&(*x).parsed, ip_str).is_ok() {
        1
    } else {
        0
    }
}

pub struct X509_STORE {
    roots: Vec<ParsedX509>,
}

#[no_mangle]
pub extern "C" fn X509_STORE_new() -> *mut X509_STORE {
    Box::into_raw(Box::new(X509_STORE { roots: Vec::new() }))
}

#[no_mangle]
pub unsafe extern "C" fn X509_STORE_free(v: *mut X509_STORE) {
    if !v.is_null() {
        drop(Box::from_raw(v));
    }
}

#[no_mangle]
pub unsafe extern "C" fn X509_STORE_add_cert(ctx: *mut X509_STORE, x: *mut X509) -> c_int {
    if ctx.is_null() || x.is_null() {
        return 0;
    }
    (*ctx).roots.push((*x).parsed.clone());
    1
}

// ============================================================================
// `SSL_CTX` & `SSL` (`<openssl/ssl.h>`)
// ============================================================================

#[repr(C)]
pub struct SSL_METHOD {
    is_client: bool,
}

static TLS_CLIENT_METH: SSL_METHOD = SSL_METHOD { is_client: true };

#[no_mangle]
pub extern "C" fn TLS_client_method() -> *const SSL_METHOD {
    &TLS_CLIENT_METH
}

#[no_mangle]
pub extern "C" fn TLS_method() -> *const SSL_METHOD {
    &TLS_CLIENT_METH
}

#[no_mangle]
pub extern "C" fn SSLv23_client_method() -> *const SSL_METHOD {
    &TLS_CLIENT_METH
}

#[repr(C)]
pub struct SSL_CIPHER {
    suite_id: u16,
}

static CIPHER_TLS13_DEFAULT: SSL_CIPHER = SSL_CIPHER { suite_id: 0x1301 };

struct SslCtxInner {
    min_version: c_int,
    max_version: c_int,
    verify_mode: c_int,
    use_default_paths: bool,
    custom_ca_loaded: bool,
    store: *mut X509_STORE,
}

impl Drop for SslCtxInner {
    fn drop(&mut self) {
        if !self.store.is_null() {
            unsafe { X509_STORE_free(self.store) };
            self.store = ptr::null_mut();
        }
    }
}

pub struct SSL_CTX {
    inner: Rc<RefCell<SslCtxInner>>,
}

#[no_mangle]
pub unsafe extern "C" fn SSL_CTX_new(meth: *const SSL_METHOD) -> *mut SSL_CTX {
    if meth.is_null() {
        return ptr::null_mut();
    }
    Box::into_raw(Box::new(SSL_CTX {
        inner: Rc::new(RefCell::new(SslCtxInner {
            min_version: TLS1_3_VERSION,
            max_version: TLS1_3_VERSION,
            verify_mode: SSL_VERIFY_PEER,
            use_default_paths: false,
            custom_ca_loaded: false,
            store: X509_STORE_new(),
        })),
    }))
}

#[no_mangle]
pub unsafe extern "C" fn SSL_CTX_free(ctx: *mut SSL_CTX) {
    if !ctx.is_null() {
        drop(Box::from_raw(ctx));
    }
}

#[no_mangle]
pub unsafe extern "C" fn SSL_CTX_set_min_proto_version(ctx: *mut SSL_CTX, version: c_int) -> c_int {
    if ctx.is_null() {
        return 0;
    }
    // Refuse deprecated protocol floors below TLS 1.2; TLS 1.3 is negotiated exclusively on wire.
    if version != 0 && version < TLS1_2_VERSION {
        push_err(ERR_CODE_TLS_PROTOCOL);
        return 0;
    }
    (*ctx).inner.borrow_mut().min_version = if version == 0 {
        TLS1_3_VERSION
    } else {
        version
    };
    1
}

#[no_mangle]
pub unsafe extern "C" fn SSL_CTX_set_max_proto_version(ctx: *mut SSL_CTX, version: c_int) -> c_int {
    if ctx.is_null() {
        return 0;
    }
    if version != 0 && version < TLS1_3_VERSION {
        push_err(ERR_CODE_TLS_PROTOCOL);
        return 0;
    }
    (*ctx).inner.borrow_mut().max_version = TLS1_3_VERSION;
    1
}

#[no_mangle]
pub unsafe extern "C" fn SSL_CTX_set_verify(
    ctx: *mut SSL_CTX,
    mode: c_int,
    _callback: *const c_void,
) {
    if !ctx.is_null() {
        (*ctx).inner.borrow_mut().verify_mode = mode;
    }
}

#[no_mangle]
pub unsafe extern "C" fn SSL_CTX_get_cert_store(ctx: *const SSL_CTX) -> *mut X509_STORE {
    if ctx.is_null() {
        ptr::null_mut()
    } else {
        (*ctx).inner.borrow().store
    }
}

fn load_pem_roots_into_vec(pem_bytes: &[u8], dst: &mut Vec<ParsedX509>) -> usize {
    let mut added = 0usize;
    for (label, der) in pem_decode_blocks(pem_bytes) {
        if label.contains("CERTIFICATE") {
            if let Some(parsed) = parse_x509_der(&der) {
                dst.push(parsed);
                added += 1;
            }
        }
    }
    added
}

#[no_mangle]
pub unsafe extern "C" fn SSL_CTX_load_verify_locations(
    ctx: *mut SSL_CTX,
    ca_file: *const c_char,
    _ca_path: *const c_char,
) -> c_int {
    if ctx.is_null() || ca_file.is_null() {
        return 0;
    }
    let Some(path_str) = cstr_to_str(ca_file) else {
        return 0;
    };
    let Some(bytes) = read_whole_file(path_str) else {
        push_err(ERR_CODE_CERT_VERIFY);
        return 0;
    };
    let mut inner = (*ctx).inner.borrow_mut();
    if inner.store.is_null() {
        return 0;
    }
    let count = load_pem_roots_into_vec(&bytes, &mut (*inner.store).roots);
    if count == 0 {
        push_err(ERR_CODE_CERT_VERIFY);
        return 0;
    }
    inner.custom_ca_loaded = true;
    1
}

#[no_mangle]
pub unsafe extern "C" fn SSL_CTX_set_default_verify_paths(ctx: *mut SSL_CTX) -> c_int {
    if ctx.is_null() {
        return 0;
    }
    let mut inner = (*ctx).inner.borrow_mut();
    inner.use_default_paths = true;
    // Try loading standard CA bundle files if accessible directly in VFS / host filesystem;
    // on MIND Core user programs without root VFS scope, `SLOT_TLS` enforces `/tlsroots.pem`.
    for cand in [
        "/tlsroots.pem",
        "tlsroots.pem",
        "/etc/ssl/certs/ca-certificates.crt",
    ] {
        if let Some(bytes) = read_whole_file(cand) {
            if !inner.store.is_null() {
                let n = load_pem_roots_into_vec(&bytes, &mut (*inner.store).roots);
                if n > 0 {
                    break;
                }
            }
        }
    }
    1
}

enum SslBackend {
    None,
    PureRust(Tls13ClientSession),
    #[cfg(target_os = "none")]
    MindSlotTls {
        session: u32,
    },
}

struct FdTransport {
    fd: c_int,
}

impl TlsTransport for FdTransport {
    fn read_exact(&mut self, buf: &mut [u8]) -> Result<(), TlsError> {
        let mut got = 0usize;
        while got < buf.len() {
            let n = unsafe {
                read(
                    self.fd,
                    buf[got..].as_mut_ptr() as *mut c_void,
                    buf.len() - got,
                )
            };
            if n <= 0 {
                return Err(TlsError::Io);
            }
            got += n as usize;
        }
        Ok(())
    }

    fn write_all(&mut self, buf: &[u8]) -> Result<(), TlsError> {
        let mut sent = 0usize;
        while sent < buf.len() {
            let n = unsafe {
                write(
                    self.fd,
                    buf[sent..].as_ptr() as *const c_void,
                    buf.len() - sent,
                )
            };
            if n <= 0 {
                return Err(TlsError::Io);
            }
            sent += n as usize;
        }
        Ok(())
    }
}

struct BioTransport {
    rbio: *mut BIO,
    wbio: *mut BIO,
}

impl TlsTransport for BioTransport {
    fn read_exact(&mut self, buf: &mut [u8]) -> Result<(), TlsError> {
        if self.rbio.is_null() {
            return Err(TlsError::Io);
        }
        let mut got = 0usize;
        while got < buf.len() {
            let n = unsafe {
                BIO_read(
                    self.rbio,
                    buf[got..].as_mut_ptr() as *mut c_void,
                    (buf.len() - got) as c_int,
                )
            };
            if n <= 0 {
                return Err(TlsError::Io);
            }
            got += n as usize;
        }
        Ok(())
    }

    fn write_all(&mut self, buf: &[u8]) -> Result<(), TlsError> {
        if self.wbio.is_null() {
            return Err(TlsError::Io);
        }
        let n =
            unsafe { BIO_write(self.wbio, buf.as_ptr() as *const c_void, buf.len() as c_int) };
        if n == buf.len() as c_int {
            Ok(())
        } else {
            Err(TlsError::Io)
        }
    }
}

pub struct SSL {
    ctx: Rc<RefCell<SslCtxInner>>,
    fd: c_int,
    rbio: *mut BIO,
    wbio: *mut BIO,
    sni_host: Option<String>,
    verify_host_override: Option<String>,
    verify_mode_override: Option<c_int>,
    verify_host_enabled: bool,
    verify_result: c_long,
    last_ssl_err: c_int,
    backend: SslBackend,
}

impl Drop for SSL {
    fn drop(&mut self) {
        #[cfg(target_os = "none")]
        if let SslBackend::MindSlotTls { session } = self.backend {
            let _ = unsafe { __mind_posix_tls_close(session) };
        }
        if !self.rbio.is_null() {
            let same = self.rbio == self.wbio;
            unsafe {
                let _ = BIO_free(self.rbio);
            }
            if !same && !self.wbio.is_null() {
                unsafe {
                    let _ = BIO_free(self.wbio);
                }
            }
        } else if !self.wbio.is_null() {
            unsafe {
                let _ = BIO_free(self.wbio);
            }
        }
    }
}

#[no_mangle]
pub unsafe extern "C" fn SSL_new(ctx: *mut SSL_CTX) -> *mut SSL {
    if ctx.is_null() {
        return ptr::null_mut();
    }
    Box::into_raw(Box::new(SSL {
        ctx: (*ctx).inner.clone(),
        fd: -1,
        rbio: ptr::null_mut(),
        wbio: ptr::null_mut(),
        sni_host: None,
        verify_host_override: None,
        verify_mode_override: None,
        verify_host_enabled: true,
        verify_result: X509_V_OK as c_long,
        last_ssl_err: SSL_ERROR_NONE,
        backend: SslBackend::None,
    }))
}

#[no_mangle]
pub unsafe extern "C" fn SSL_free(ssl: *mut SSL) {
    if !ssl.is_null() {
        drop(Box::from_raw(ssl));
    }
}

#[no_mangle]
pub unsafe extern "C" fn SSL_set_fd(ssl: *mut SSL, fd: c_int) -> c_int {
    if ssl.is_null() || fd < 0 {
        return 0;
    }
    (*ssl).fd = fd;
    1
}

#[no_mangle]
pub unsafe extern "C" fn SSL_get_fd(ssl: *const SSL) -> c_int {
    if ssl.is_null() {
        -1
    } else {
        (*ssl).fd
    }
}

#[no_mangle]
pub unsafe extern "C" fn SSL_set_bio(ssl: *mut SSL, rbio: *mut BIO, wbio: *mut BIO) {
    if ssl.is_null() {
        return;
    }
    (*ssl).rbio = rbio;
    (*ssl).wbio = wbio;
}

#[no_mangle]
pub unsafe extern "C" fn SSL_set_tlsext_host_name(ssl: *mut SSL, name: *const c_char) -> c_int {
    if ssl.is_null() {
        return 0;
    }
    (*ssl).sni_host = cstr_to_str(name).map(|s| s.to_string());
    1
}

#[no_mangle]
pub unsafe extern "C" fn SSL_set1_host(ssl: *mut SSL, hostname: *const c_char) -> c_int {
    if ssl.is_null() {
        return 0;
    }
    match cstr_to_str(hostname) {
        Some(h) if !h.is_empty() => {
            (*ssl).verify_host_override = Some(h.to_string());
            (*ssl).verify_host_enabled = true;
        }
        _ => {
            (*ssl).verify_host_override = None;
            (*ssl).verify_host_enabled = false;
        }
    }
    1
}

#[no_mangle]
pub unsafe extern "C" fn SSL_set_verify(
    ssl: *mut SSL,
    mode: c_int,
    _verify_callback: *const c_void,
) {
    if !ssl.is_null() {
        (*ssl).verify_mode_override = Some(mode);
    }
}

#[no_mangle]
pub unsafe extern "C" fn SSL_connect(ssl: *mut SSL) -> c_int {
    if ssl.is_null() {
        return -1;
    }
    let s = &mut *ssl;
    let (verify_mode, custom_ca_loaded, roots_snapshot) = {
        let ctx_ref = s.ctx.borrow();
        let vm = s.verify_mode_override.unwrap_or(ctx_ref.verify_mode);
        let roots = if ctx_ref.store.is_null() {
            Vec::new()
        } else {
            (*ctx_ref.store).roots.clone()
        };
        (vm, ctx_ref.custom_ca_loaded, roots)
    };
    let verify_peer = (verify_mode & SSL_VERIFY_PEER) != 0;
    let target_name = s
        .verify_host_override
        .as_deref()
        .or(s.sni_host.as_deref());

    // On MIND Core (`target_os = "none"`), delegate default system-root (`tlsroots.pem`) socket
    // sessions to MIND Core's isolated `SLOT_TLS` service when available (`650-DEV-0015`).
    #[cfg(target_os = "none")]
    if s.rbio.is_null()
        && s.wbio.is_null()
        && s.fd >= 0
        && verify_peer
        && !custom_ca_loaded
        && roots_snapshot.is_empty()
        && __mind_posix_tls_available() != 0
    {
        let mut c_name = Vec::new();
        let name_ptr = if let Some(h) = target_name {
            c_name.extend_from_slice(h.as_bytes());
            c_name.push(0);
            c_name.as_ptr() as *const c_char
        } else {
            ptr::null()
        };
        let mut session_id = 0u32;
        let rc = __mind_posix_tls_connect_fd(s.fd, name_ptr, 30_000, &mut session_id);
        return match rc {
            0 => {
                s.verify_result = X509_V_OK as c_long;
                s.last_ssl_err = SSL_ERROR_NONE;
                s.backend = SslBackend::MindSlotTls {
                    session: session_id,
                };
                1
            }
            -2 => {
                s.verify_result = X509_V_ERR_CERT_UNTRUSTED as c_long;
                s.last_ssl_err = SSL_ERROR_SSL;
                push_err(ERR_CODE_CERT_VERIFY);
                -1
            }
            _ => {
                s.last_ssl_err = SSL_ERROR_SSL;
                push_err(ERR_CODE_TLS_PROTOCOL);
                -1
            }
        };
    }

    let _ = custom_ca_loaded;
    let mut rnd = [0u8; 128];
    if !fill_csprng(&mut rnd) {
        s.last_ssl_err = SSL_ERROR_SYSCALL;
        return -1;
    }
    let now_ts = time(ptr::null_mut());
    let now_opt = if now_ts > 946_684_800 {
        Some(now_ts)
    } else {
        None
    };

    let res = if !s.rbio.is_null() || !s.wbio.is_null() {
        let mut bio_io = BioTransport {
            rbio: s.rbio,
            wbio: s.wbio,
        };
        Tls13ClientSession::connect(
            &mut bio_io,
            &rnd,
            target_name,
            verify_peer,
            s.verify_host_enabled,
            &roots_snapshot,
            now_opt,
        )
    } else if s.fd >= 0 {
        let mut fd_io = FdTransport { fd: s.fd };
        Tls13ClientSession::connect(
            &mut fd_io,
            &rnd,
            target_name,
            verify_peer,
            s.verify_host_enabled,
            &roots_snapshot,
            now_opt,
        )
    } else {
        s.last_ssl_err = SSL_ERROR_SYSCALL;
        return -1;
    };

    match res {
        Ok(sess) => {
            s.verify_result = sess.verify_result as c_long;
            s.last_ssl_err = SSL_ERROR_NONE;
            s.backend = SslBackend::PureRust(sess);
            1
        }
        Err(TlsError::Verify(code)) => {
            s.verify_result = code as c_long;
            s.last_ssl_err = SSL_ERROR_SSL;
            push_err(ERR_CODE_CERT_VERIFY);
            -1
        }
        Err(TlsError::Io) => {
            s.last_ssl_err = SSL_ERROR_SYSCALL;
            -1
        }
        Err(TlsError::Protocol | TlsError::Alert(_)) => {
            s.last_ssl_err = SSL_ERROR_SSL;
            push_err(ERR_CODE_TLS_PROTOCOL);
            -1
        }
    }
}

#[no_mangle]
pub unsafe extern "C" fn SSL_write(ssl: *mut SSL, buf: *const c_void, num: c_int) -> c_int {
    if ssl.is_null() || buf.is_null() || num <= 0 {
        return -1;
    }
    let s = &mut *ssl;
    let data = slice::from_raw_parts(buf as *const u8, num as usize);
    match &mut s.backend {
        SslBackend::None => {
            s.last_ssl_err = SSL_ERROR_SSL;
            -1
        }
        #[cfg(target_os = "none")]
        SslBackend::MindSlotTls { session } => {
            let n = __mind_posix_tls_write(*session, data.as_ptr(), data.len(), 30_000);
            if n > 0 {
                s.last_ssl_err = SSL_ERROR_NONE;
                n as c_int
            } else {
                s.last_ssl_err = SSL_ERROR_SYSCALL;
                -1
            }
        }
        SslBackend::PureRust(sess) => {
            let res = if !s.wbio.is_null() {
                let mut bio_io = BioTransport {
                    rbio: s.rbio,
                    wbio: s.wbio,
                };
                sess.write_app_data(&mut bio_io, data)
            } else {
                let mut fd_io = FdTransport { fd: s.fd };
                sess.write_app_data(&mut fd_io, data)
            };
            match res {
                Ok(n) => {
                    s.last_ssl_err = SSL_ERROR_NONE;
                    n as c_int
                }
                Err(_) => {
                    s.last_ssl_err = SSL_ERROR_SYSCALL;
                    -1
                }
            }
        }
    }
}

#[no_mangle]
pub unsafe extern "C" fn SSL_read(ssl: *mut SSL, buf: *mut c_void, num: c_int) -> c_int {
    if ssl.is_null() || buf.is_null() || num <= 0 {
        return -1;
    }
    let s = &mut *ssl;
    let out = slice::from_raw_parts_mut(buf as *mut u8, num as usize);
    match &mut s.backend {
        SslBackend::None => {
            s.last_ssl_err = SSL_ERROR_SSL;
            -1
        }
        #[cfg(target_os = "none")]
        SslBackend::MindSlotTls { session } => {
            let n = __mind_posix_tls_read(*session, out.as_mut_ptr(), out.len(), 30_000);
            if n > 0 {
                s.last_ssl_err = SSL_ERROR_NONE;
                n as c_int
            } else if n == 0 {
                s.last_ssl_err = SSL_ERROR_ZERO_RETURN;
                0
            } else {
                s.last_ssl_err = SSL_ERROR_SYSCALL;
                -1
            }
        }
        SslBackend::PureRust(sess) => {
            let res = if !s.rbio.is_null() {
                let mut bio_io = BioTransport {
                    rbio: s.rbio,
                    wbio: s.wbio,
                };
                sess.read_app_data(&mut bio_io, out)
            } else {
                let mut fd_io = FdTransport { fd: s.fd };
                sess.read_app_data(&mut fd_io, out)
            };
            match res {
                Ok(0) => {
                    s.last_ssl_err = SSL_ERROR_ZERO_RETURN;
                    0
                }
                Ok(n) => {
                    s.last_ssl_err = SSL_ERROR_NONE;
                    n as c_int
                }
                Err(_) => {
                    s.last_ssl_err = SSL_ERROR_SYSCALL;
                    -1
                }
            }
        }
    }
}

#[no_mangle]
pub unsafe extern "C" fn SSL_shutdown(ssl: *mut SSL) -> c_int {
    if ssl.is_null() {
        return -1;
    }
    let s = &mut *ssl;
    match core::mem::replace(&mut s.backend, SslBackend::None) {
        SslBackend::None => 1,
        #[cfg(target_os = "none")]
        SslBackend::MindSlotTls { session } => {
            let _ = __mind_posix_tls_close(session);
            1
        }
        SslBackend::PureRust(mut sess) => {
            if !s.wbio.is_null() {
                let mut bio_io = BioTransport {
                    rbio: s.rbio,
                    wbio: s.wbio,
                };
                let _ = sess.shutdown(&mut bio_io);
            } else if s.fd >= 0 {
                let mut fd_io = FdTransport { fd: s.fd };
                let _ = sess.shutdown(&mut fd_io);
            }
            1
        }
    }
}

#[no_mangle]
pub unsafe extern "C" fn SSL_get_error(ssl: *const SSL, ret_code: c_int) -> c_int {
    if ret_code > 0 {
        return SSL_ERROR_NONE;
    }
    if ssl.is_null() {
        return SSL_ERROR_SSL;
    }
    (*ssl).last_ssl_err
}

#[no_mangle]
pub unsafe extern "C" fn SSL_get_verify_result(ssl: *const SSL) -> c_long {
    if ssl.is_null() {
        X509_V_ERR_CERT_UNTRUSTED as c_long
    } else {
        (*ssl).verify_result
    }
}

#[no_mangle]
pub unsafe extern "C" fn SSL_get1_peer_certificate(ssl: *const SSL) -> *mut X509 {
    if ssl.is_null() {
        return ptr::null_mut();
    }
    match &(*ssl).backend {
        SslBackend::PureRust(sess) => sess
            .peer_leaf
            .as_ref()
            .map_or(ptr::null_mut(), |p| Box::into_raw(Box::new(X509::from_parsed(p.clone())))),
        _ => ptr::null_mut(),
    }
}

#[no_mangle]
pub unsafe extern "C" fn SSL_get_current_cipher(_ssl: *const SSL) -> *const SSL_CIPHER {
    &CIPHER_TLS13_DEFAULT
}

#[no_mangle]
pub unsafe extern "C" fn SSL_CIPHER_get_name(c: *const SSL_CIPHER) -> *const c_char {
    if c.is_null() {
        b"(NONE)\0".as_ptr() as *const c_char
    } else {
        match (*c).suite_id {
            0x1302 => b"TLS_AES_256_GCM_SHA384\0".as_ptr() as *const c_char,
            0x1303 => b"TLS_CHACHA20_POLY1305_SHA256\0".as_ptr() as *const c_char,
            _ => b"TLS_AES_128_GCM_SHA256\0".as_ptr() as *const c_char,
        }
    }
}

#[no_mangle]
pub extern "C" fn SSL_get_version(_ssl: *const SSL) -> *const c_char {
    b"TLSv1.3\0".as_ptr() as *const c_char
}
