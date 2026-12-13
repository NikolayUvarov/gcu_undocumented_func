#![cfg_attr(target_os = "none", no_std)]
#![allow(non_snake_case, non_camel_case_types)]
//! First-party `#![no_std]` + `alloc` Rust W3C WOFF 2.0 WebFont decoder & encoder C ABI
//! (`ports/woff2/`, `libwoff2common.a` + `libwoff2dec.a`, `650-DEV-0016`).

extern crate alloc;

pub mod woff2_core;

use alloc::vec;
use core::ffi::{c_int, c_void};
use core::ptr;
use core::slice;

use woff2_core::{compute_woff2_final_size, decode_woff2_to_ttf, encode_ttf_to_woff2, Woff2Error};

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
    fn BrotliDecoderDecompress(
        encoded_size: usize,
        encoded_buffer: *const u8,
        decoded_size: *mut usize,
        decoded_buffer: *mut u8,
    ) -> c_int;
    fn BrotliEncoderMaxCompressedSize(input_size: usize) -> usize;
    fn BrotliEncoderCompress(
        quality: c_int,
        lgwin: c_int,
        mode: c_int,
        input_size: usize,
        input_buffer: *const u8,
        encoded_size: *mut usize,
        encoded_buffer: *mut u8,
    ) -> c_int;
}

#[cfg(target_os = "none")]
extern "C" {
    fn __mind_posix_set_woff2_hook(fn_ptr: usize);
}

#[inline]
fn ensure_ft_hook_registered() {
    #[cfg(target_os = "none")]
    unsafe {
        __mind_posix_set_woff2_hook(woff2_convert_to_ttf_alloc as *const () as usize);
    }
}

fn brotli_dec_cb(comp: &[u8], expected_len: usize) -> Result<alloc::vec::Vec<u8>, Woff2Error> {
    if expected_len > 128 * 1024 * 1024 {
        return Err(Woff2Error::BrotliFailed);
    }
    let mut out = vec![0u8; expected_len];
    let mut out_len = expected_len;
    let rc = unsafe {
        BrotliDecoderDecompress(
            comp.len(),
            comp.as_ptr(),
            &mut out_len,
            if expected_len == 0 {
                ptr::null_mut()
            } else {
                out.as_mut_ptr()
            },
        )
    };
    if rc != 1 || out_len != expected_len {
        return Err(Woff2Error::BrotliFailed);
    }
    Ok(out)
}

fn brotli_enc_cb(uncomp: &[u8]) -> Result<alloc::vec::Vec<u8>, Woff2Error> {
    let cap = unsafe { BrotliEncoderMaxCompressedSize(uncomp.len()) };
    let mut out = vec![0u8; cap];
    let mut out_len = cap;
    let rc = unsafe {
        BrotliEncoderCompress(
            6,
            22,
            2, // BROTLI_MODE_FONT
            uncomp.len(),
            uncomp.as_ptr(),
            &mut out_len,
            out.as_mut_ptr(),
        )
    };
    if rc == 0 || out_len > cap {
        return Err(Woff2Error::BrotliFailed);
    }
    out.truncate(out_len);
    Ok(out)
}

#[no_mangle]
pub unsafe extern "C" fn woff2_compute_final_size(data: *const u8, length: usize) -> usize {
    ensure_ft_hook_registered();
    if data.is_null() || length < 48 {
        return 0;
    }
    let slice = slice::from_raw_parts(data, length);
    compute_woff2_final_size(slice).unwrap_or(0)
}

#[no_mangle]
pub unsafe extern "C" fn woff2_convert_to_ttf(
    result: *mut u8,
    result_length: usize,
    data: *const u8,
    length: usize,
) -> c_int {
    ensure_ft_hook_registered();
    if result.is_null() || data.is_null() || length < 48 {
        return 0;
    }
    let slice = slice::from_raw_parts(data, length);
    let Ok(ttf) = decode_woff2_to_ttf(slice, brotli_dec_cb) else {
        return 0;
    };
    if ttf.len() > result_length {
        return 0;
    }
    ptr::copy_nonoverlapping(ttf.as_ptr(), result, ttf.len());
    1
}

#[no_mangle]
pub unsafe extern "C" fn woff2_convert_to_ttf_alloc(
    data: *const u8,
    length: usize,
    out_buf: *mut *mut u8,
    out_len: *mut usize,
) -> c_int {
    if data.is_null() || out_buf.is_null() || out_len.is_null() || length < 48 {
        return 0;
    }
    *out_buf = ptr::null_mut();
    *out_len = 0;
    let slice = slice::from_raw_parts(data, length);
    let Ok(ttf) = decode_woff2_to_ttf(slice, brotli_dec_cb) else {
        return 0;
    };
    if ttf.is_empty() {
        return 0;
    }
    let raw = malloc(ttf.len()) as *mut u8;
    if raw.is_null() {
        return 0;
    }
    ptr::copy_nonoverlapping(ttf.as_ptr(), raw, ttf.len());
    *out_buf = raw;
    *out_len = ttf.len();
    1
}

#[no_mangle]
pub unsafe extern "C" fn woff2_convert_ttf_to_woff2_alloc(
    ttf_data: *const u8,
    ttf_length: usize,
    out_buf: *mut *mut u8,
    out_len: *mut usize,
) -> c_int {
    if ttf_data.is_null() || out_buf.is_null() || out_len.is_null() || ttf_length < 12 {
        return 0;
    }
    *out_buf = ptr::null_mut();
    *out_len = 0;
    let slice = slice::from_raw_parts(ttf_data, ttf_length);
    let Ok(woff2) = encode_ttf_to_woff2(slice, brotli_enc_cb) else {
        return 0;
    };
    if woff2.is_empty() {
        return 0;
    }
    let raw = malloc(woff2.len()) as *mut u8;
    if raw.is_null() {
        return 0;
    }
    ptr::copy_nonoverlapping(woff2.as_ptr(), raw, woff2.len());
    *out_buf = raw;
    *out_len = woff2.len();
    1
}
