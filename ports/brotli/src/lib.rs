#![cfg_attr(target_os = "none", no_std)]
#![allow(non_snake_case, non_camel_case_types)]
//! First-party `#![no_std]` + `alloc` Rust implementation of the Brotli 1.1.0 decoder & encoder C ABI
//! (`ports/brotli/`, `libbrotlicommon.a` + `libbrotlidec.a` + `libbrotlienc.a`, `650-DEV-0016`).

extern crate alloc;

pub mod brotli_core;

use alloc::boxed::Box;
use alloc::vec::Vec;
use core::ffi::{c_char, c_int, c_void};
use core::ptr;
use core::slice;

use brotli_core::{decode_brotli_full, encode_brotli, BrotliError};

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

pub type brotli_alloc_func = Option<unsafe extern "C" fn(*mut c_void, usize) -> *mut c_void>;
pub type brotli_free_func = Option<unsafe extern "C" fn(*mut c_void, *mut c_void)>;

pub const BROTLI_FALSE: c_int = 0;
pub const BROTLI_TRUE: c_int = 1;

pub const BROTLI_DECODER_RESULT_ERROR: c_int = 0;
pub const BROTLI_DECODER_RESULT_SUCCESS: c_int = 1;
pub const BROTLI_DECODER_RESULT_NEEDS_MORE_INPUT: c_int = 2;
pub const BROTLI_DECODER_RESULT_NEEDS_MORE_OUTPUT: c_int = 3;

pub const BROTLI_DECODER_NO_ERROR: c_int = 0;
pub const BROTLI_DECODER_SUCCESS: c_int = 1;
pub const BROTLI_DECODER_NEEDS_MORE_INPUT: c_int = 2;
pub const BROTLI_DECODER_NEEDS_MORE_OUTPUT: c_int = 3;
pub const BROTLI_DECODER_ERROR_FORMAT_RESERVED: c_int = -2;
pub const BROTLI_DECODER_ERROR_FORMAT_CONTEXT_MAP_REPEAT: c_int = -6;
pub const BROTLI_DECODER_ERROR_FORMAT_BLOCK_LENGTH_1: c_int = -7;
pub const BROTLI_DECODER_ERROR_FORMAT_DICTIONARY: c_int = -9;
pub const BROTLI_DECODER_ERROR_FORMAT_TRANSFORM: c_int = -10;
pub const BROTLI_DECODER_ERROR_FORMAT_PADDING_1: c_int = -11;
pub const BROTLI_DECODER_ERROR_FORMAT_DISTANCE: c_int = -13;
pub const BROTLI_DECODER_ERROR_DICTIONARY_NOT_SET: c_int = -19;
pub const BROTLI_DECODER_ERROR_INVALID_ARGUMENTS: c_int = -20;

pub const BROTLI_OPERATION_PROCESS: c_int = 0;
pub const BROTLI_OPERATION_FLUSH: c_int = 1;
pub const BROTLI_OPERATION_FINISH: c_int = 2;
pub const BROTLI_OPERATION_EMIT_METADATA: c_int = 3;

pub const BROTLI_PARAM_MODE: c_int = 0;
pub const BROTLI_PARAM_QUALITY: c_int = 1;
pub const BROTLI_PARAM_LGWIN: c_int = 2;

const BROTLI_VERSION_HEX: u32 = 0x0100_0110;

pub struct BrotliDecoderState {
    in_buf: Vec<u8>,
    out_buf: Vec<u8>,
    out_pos: usize,
    decoded_done: bool,
    used: bool,
    large_window: bool,
    err_code: c_int,
    custom_dict: Option<Vec<u8>>,
    _alloc_cb: brotli_alloc_func,
    _free_cb: brotli_free_func,
    _opaque: *mut c_void,
}

fn map_err_code(err: BrotliError) -> c_int {
    match err {
        BrotliError::NeedMoreInput => BROTLI_DECODER_NEEDS_MORE_INPUT,
        BrotliError::FormatReserved | BrotliError::FormatPrefixCode => {
            BROTLI_DECODER_ERROR_FORMAT_RESERVED
        }
        BrotliError::FormatContextMap => BROTLI_DECODER_ERROR_FORMAT_CONTEXT_MAP_REPEAT,
        BrotliError::FormatBlockLength => BROTLI_DECODER_ERROR_FORMAT_BLOCK_LENGTH_1,
        BrotliError::FormatPadding => BROTLI_DECODER_ERROR_FORMAT_PADDING_1,
        BrotliError::FormatDistance => BROTLI_DECODER_ERROR_FORMAT_DISTANCE,
        BrotliError::FormatTransform => BROTLI_DECODER_ERROR_FORMAT_TRANSFORM,
        BrotliError::FormatDictionary => BROTLI_DECODER_ERROR_FORMAT_DICTIONARY,
        BrotliError::DictionaryNotSet => BROTLI_DECODER_ERROR_DICTIONARY_NOT_SET,
        BrotliError::InvalidArguments => BROTLI_DECODER_ERROR_INVALID_ARGUMENTS,
    }
}

#[no_mangle]
pub unsafe extern "C" fn BrotliDecoderCreateInstance(
    alloc_cb: brotli_alloc_func,
    free_cb: brotli_free_func,
    opaque: *mut c_void,
) -> *mut BrotliDecoderState {
    Box::into_raw(Box::new(BrotliDecoderState {
        in_buf: Vec::new(),
        out_buf: Vec::new(),
        out_pos: 0,
        decoded_done: false,
        used: false,
        large_window: false,
        err_code: BROTLI_DECODER_NO_ERROR,
        custom_dict: None,
        _alloc_cb: alloc_cb,
        _free_cb: free_cb,
        _opaque: opaque,
    }))
}

#[no_mangle]
pub unsafe extern "C" fn BrotliDecoderDestroyInstance(st: *mut BrotliDecoderState) {
    if !st.is_null() {
        drop(Box::from_raw(st));
    }
}

#[no_mangle]
pub unsafe extern "C" fn BrotliDecoderSetParameter(
    st: *mut BrotliDecoderState,
    param: c_int,
    value: u32,
) -> c_int {
    if st.is_null() || (*st).used {
        return BROTLI_FALSE;
    }
    if param == 1 {
        (*st).large_window = value != 0;
        return BROTLI_TRUE;
    }
    if param == 0 {
        return BROTLI_TRUE;
    }
    BROTLI_FALSE
}

#[no_mangle]
pub unsafe extern "C" fn BrotliDecoderAttachDictionary(
    st: *mut BrotliDecoderState,
    _kind: c_int,
    size: usize,
    data: *const u8,
) -> c_int {
    if st.is_null() || (size > 0 && data.is_null()) {
        return BROTLI_FALSE;
    }
    let slice = if size == 0 {
        &[]
    } else {
        slice::from_raw_parts(data, size)
    };
    (*st).custom_dict = Some(slice.to_vec());
    BROTLI_TRUE
}

#[no_mangle]
pub unsafe extern "C" fn BrotliDecoderDecompress(
    encoded_size: usize,
    encoded_buffer: *const u8,
    decoded_size: *mut usize,
    decoded_buffer: *mut u8,
) -> c_int {
    if decoded_size.is_null() || (encoded_size > 0 && encoded_buffer.is_null()) {
        return BROTLI_DECODER_RESULT_ERROR;
    }
    let cap = *decoded_size;
    if cap > 0 && decoded_buffer.is_null() {
        return BROTLI_DECODER_RESULT_ERROR;
    }
    let src = if encoded_size == 0 {
        &[]
    } else {
        slice::from_raw_parts(encoded_buffer, encoded_size)
    };
    let Ok((out, consumed)) = decode_brotli_full(src, None, true) else {
        return BROTLI_DECODER_RESULT_ERROR;
    };
    if consumed != src.len() || out.len() > cap {
        return BROTLI_DECODER_RESULT_ERROR;
    }
    if !out.is_empty() {
        ptr::copy_nonoverlapping(out.as_ptr(), decoded_buffer, out.len());
    }
    *decoded_size = out.len();
    BROTLI_DECODER_RESULT_SUCCESS
}

fn drain_decoder_out(
    st: &mut BrotliDecoderState,
    avail_out: *mut usize,
    next_out: *mut *mut u8,
    total_out: *mut usize,
) {
    unsafe {
        if !avail_out.is_null() && *avail_out > 0 && !next_out.is_null() && !(*next_out).is_null() {
            let rem = st.out_buf.len().saturating_sub(st.out_pos);
            let n = rem.min(*avail_out);
            if n > 0 {
                ptr::copy_nonoverlapping(st.out_buf.as_ptr().add(st.out_pos), *next_out, n);
                st.out_pos += n;
                *next_out = (*next_out).add(n);
                *avail_out -= n;
            }
        }
        if !total_out.is_null() {
            *total_out = st.out_pos;
        }
    }
}

#[no_mangle]
pub unsafe extern "C" fn BrotliDecoderDecompressStream(
    st: *mut BrotliDecoderState,
    avail_in: *mut usize,
    next_in: *mut *const u8,
    avail_out: *mut usize,
    next_out: *mut *mut u8,
    total_out: *mut usize,
) -> c_int {
    if st.is_null() || avail_in.is_null() || avail_out.is_null() {
        return BROTLI_DECODER_RESULT_ERROR;
    }
    let s = &mut *st;
    if s.err_code < 0 {
        return BROTLI_DECODER_RESULT_ERROR;
    }

    if !s.decoded_done {
        if *avail_in > 0 {
            if next_in.is_null() || (*next_in).is_null() {
                s.err_code = BROTLI_DECODER_ERROR_INVALID_ARGUMENTS;
                return BROTLI_DECODER_RESULT_ERROR;
            }
            // Consume incoming bytes one step or chunk until stream finishes.
            let chunk = slice::from_raw_parts(*next_in, *avail_in);
            s.in_buf.extend_from_slice(chunk);
            s.used = true;
            let prev_len = s.in_buf.len() - chunk.len();

            match decode_brotli_full(&s.in_buf, s.custom_dict.as_deref(), s.large_window) {
                Ok((out, consumed_total)) => {
                    let newly_consumed = consumed_total.saturating_sub(prev_len).min(chunk.len());
                    *next_in = (*next_in).add(newly_consumed);
                    *avail_in -= newly_consumed;
                    s.in_buf.truncate(consumed_total);
                    s.out_buf = out;
                    s.decoded_done = true;
                }
                Err(BrotliError::NeedMoreInput) => {
                    *next_in = (*next_in).add(chunk.len());
                    *avail_in = 0;
                    s.err_code = BROTLI_DECODER_NEEDS_MORE_INPUT;
                    if !total_out.is_null() {
                        *total_out = s.out_pos;
                    }
                    return BROTLI_DECODER_RESULT_NEEDS_MORE_INPUT;
                }
                Err(e) => {
                    s.err_code = map_err_code(e);
                    return BROTLI_DECODER_RESULT_ERROR;
                }
            }
        } else {
            match decode_brotli_full(&s.in_buf, s.custom_dict.as_deref(), s.large_window) {
                Ok((out, _)) => {
                    s.out_buf = out;
                    s.decoded_done = true;
                }
                Err(BrotliError::NeedMoreInput) => {
                    s.err_code = BROTLI_DECODER_NEEDS_MORE_INPUT;
                    if !total_out.is_null() {
                        *total_out = s.out_pos;
                    }
                    return BROTLI_DECODER_RESULT_NEEDS_MORE_INPUT;
                }
                Err(e) => {
                    s.err_code = map_err_code(e);
                    return BROTLI_DECODER_RESULT_ERROR;
                }
            }
        }
    }

    drain_decoder_out(s, avail_out, next_out, total_out);
    if s.out_pos < s.out_buf.len() {
        s.err_code = BROTLI_DECODER_NEEDS_MORE_OUTPUT;
        BROTLI_DECODER_RESULT_NEEDS_MORE_OUTPUT
    } else {
        s.err_code = BROTLI_DECODER_SUCCESS;
        BROTLI_DECODER_RESULT_SUCCESS
    }
}

#[no_mangle]
pub unsafe extern "C" fn BrotliDecoderHasMoreOutput(st: *const BrotliDecoderState) -> c_int {
    if st.is_null() {
        BROTLI_FALSE
    } else {
        c_int::from((*st).decoded_done && (*st).out_pos < (*st).out_buf.len())
    }
}

#[no_mangle]
pub unsafe extern "C" fn BrotliDecoderTakeOutput(
    st: *mut BrotliDecoderState,
    size: *mut usize,
) -> *const u8 {
    if st.is_null() || size.is_null() {
        return ptr::null();
    }
    let s = &mut *st;
    if !s.decoded_done || s.out_pos >= s.out_buf.len() {
        *size = 0;
        return ptr::null();
    }
    let avail = s.out_buf.len() - s.out_pos;
    let want = if *size == 0 { avail } else { (*size).min(avail) };
    let ptr_out = s.out_buf.as_ptr().add(s.out_pos);
    s.out_pos += want;
    *size = want;
    ptr_out
}

#[no_mangle]
pub unsafe extern "C" fn BrotliDecoderIsUsed(st: *const BrotliDecoderState) -> c_int {
    if st.is_null() {
        BROTLI_FALSE
    } else {
        c_int::from((*st).used)
    }
}

#[no_mangle]
pub unsafe extern "C" fn BrotliDecoderIsFinished(st: *const BrotliDecoderState) -> c_int {
    if st.is_null() {
        BROTLI_FALSE
    } else {
        c_int::from((*st).decoded_done && (*st).out_pos >= (*st).out_buf.len())
    }
}

#[no_mangle]
pub unsafe extern "C" fn BrotliDecoderGetErrorCode(st: *const BrotliDecoderState) -> c_int {
    if st.is_null() {
        BROTLI_DECODER_ERROR_INVALID_ARGUMENTS
    } else {
        (*st).err_code
    }
}

#[no_mangle]
pub extern "C" fn BrotliDecoderErrorString(c: c_int) -> *const c_char {
    let msg: &[u8] = match c {
        BROTLI_DECODER_NO_ERROR => b"NO_ERROR\0",
        BROTLI_DECODER_SUCCESS => b"SUCCESS\0",
        BROTLI_DECODER_NEEDS_MORE_INPUT => b"NEEDS_MORE_INPUT\0",
        BROTLI_DECODER_NEEDS_MORE_OUTPUT => b"NEEDS_MORE_OUTPUT\0",
        BROTLI_DECODER_ERROR_DICTIONARY_NOT_SET => b"ERROR_DICTIONARY_NOT_SET\0",
        BROTLI_DECODER_ERROR_FORMAT_DISTANCE => b"ERROR_FORMAT_DISTANCE\0",
        BROTLI_DECODER_ERROR_FORMAT_TRANSFORM => b"ERROR_FORMAT_TRANSFORM\0",
        BROTLI_DECODER_ERROR_FORMAT_PADDING_1 => b"ERROR_FORMAT_PADDING\0",
        _ => b"ERROR_FORMAT\0",
    };
    msg.as_ptr() as *const c_char
}

#[no_mangle]
pub extern "C" fn BrotliDecoderVersion() -> u32 {
    BROTLI_VERSION_HEX
}

// ============================================================================
// Encoder C ABI (`<brotli/encode.h>`)
// ============================================================================

pub struct BrotliEncoderState {
    quality: u32,
    lgwin: u32,
    mode: u8,
    in_buf: Vec<u8>,
    out_buf: Vec<u8>,
    out_pos: usize,
    encoded_done: bool,
    total_written: usize,
}

#[no_mangle]
pub unsafe extern "C" fn BrotliEncoderCreateInstance(
    _alloc_cb: brotli_alloc_func,
    _free_cb: brotli_free_func,
    _opaque: *mut c_void,
) -> *mut BrotliEncoderState {
    Box::into_raw(Box::new(BrotliEncoderState {
        quality: 6,
        lgwin: 22,
        mode: 0,
        in_buf: Vec::new(),
        out_buf: Vec::new(),
        out_pos: 0,
        encoded_done: false,
        total_written: 0,
    }))
}

#[no_mangle]
pub unsafe extern "C" fn BrotliEncoderDestroyInstance(st: *mut BrotliEncoderState) {
    if !st.is_null() {
        drop(Box::from_raw(st));
    }
}

#[no_mangle]
pub unsafe extern "C" fn BrotliEncoderSetParameter(
    st: *mut BrotliEncoderState,
    param: c_int,
    value: u32,
) -> c_int {
    if st.is_null() || (*st).encoded_done {
        return BROTLI_FALSE;
    }
    match param {
        BROTLI_PARAM_MODE => {
            if value > 2 {
                return BROTLI_FALSE;
            }
            (*st).mode = value as u8;
            BROTLI_TRUE
        }
        BROTLI_PARAM_QUALITY => {
            (*st).quality = value.min(11);
            BROTLI_TRUE
        }
        BROTLI_PARAM_LGWIN => {
            if !(10..=24).contains(&value) {
                return BROTLI_FALSE;
            }
            (*st).lgwin = value;
            BROTLI_TRUE
        }
        _ => BROTLI_TRUE,
    }
}

#[no_mangle]
pub extern "C" fn BrotliEncoderMaxCompressedSize(input_size: usize) -> usize {
    if input_size == 0 {
        return 2;
    }
    let num_large_blocks = (input_size >> 14) + 1;
    input_size
        .saturating_add(num_large_blocks.saturating_mul(16))
        .saturating_add(64)
}

#[no_mangle]
pub unsafe extern "C" fn BrotliEncoderCompress(
    quality: c_int,
    lgwin: c_int,
    mode: c_int,
    input_size: usize,
    input_buffer: *const u8,
    encoded_size: *mut usize,
    encoded_buffer: *mut u8,
) -> c_int {
    if encoded_size.is_null() || (input_size > 0 && input_buffer.is_null()) {
        return BROTLI_FALSE;
    }
    let cap = *encoded_size;
    if cap > 0 && encoded_buffer.is_null() {
        return BROTLI_FALSE;
    }
    let src = if input_size == 0 {
        &[]
    } else {
        slice::from_raw_parts(input_buffer, input_size)
    };
    let q = quality.clamp(0, 11) as u32;
    let w = lgwin.clamp(10, 24) as u32;
    let m = mode.clamp(0, 2) as u8;
    let out = encode_brotli(src, q, w, m);
    if out.len() > cap {
        return BROTLI_FALSE;
    }
    if !out.is_empty() {
        ptr::copy_nonoverlapping(out.as_ptr(), encoded_buffer, out.len());
    }
    *encoded_size = out.len();
    BROTLI_TRUE
}

#[no_mangle]
pub unsafe extern "C" fn BrotliEncoderCompressStream(
    st: *mut BrotliEncoderState,
    op: c_int,
    avail_in: *mut usize,
    next_in: *mut *const u8,
    avail_out: *mut usize,
    next_out: *mut *mut u8,
    total_out: *mut usize,
) -> c_int {
    if st.is_null() || avail_in.is_null() || avail_out.is_null() {
        return BROTLI_FALSE;
    }
    let s = &mut *st;
    if *avail_in > 0 {
        if s.encoded_done || next_in.is_null() || (*next_in).is_null() {
            return BROTLI_FALSE;
        }
        let chunk = slice::from_raw_parts(*next_in, *avail_in);
        s.in_buf.extend_from_slice(chunk);
        *next_in = (*next_in).add(chunk.len());
        *avail_in = 0;
    }

    if !s.encoded_done && (op == BROTLI_OPERATION_FINISH || op == BROTLI_OPERATION_FLUSH) {
        if op == BROTLI_OPERATION_FINISH {
            s.out_buf = encode_brotli(&s.in_buf, s.quality, s.lgwin, s.mode);
            s.in_buf.clear();
            s.encoded_done = true;
        }
    }

    if s.out_pos < s.out_buf.len() && *avail_out > 0 {
        if next_out.is_null() || (*next_out).is_null() {
            return BROTLI_FALSE;
        }
        let n = (s.out_buf.len() - s.out_pos).min(*avail_out);
        ptr::copy_nonoverlapping(s.out_buf.as_ptr().add(s.out_pos), *next_out, n);
        s.out_pos += n;
        s.total_written += n;
        *next_out = (*next_out).add(n);
        *avail_out -= n;
    }

    if !total_out.is_null() {
        *total_out = s.total_written;
    }
    BROTLI_TRUE
}

#[no_mangle]
pub unsafe extern "C" fn BrotliEncoderIsFinished(st: *mut BrotliEncoderState) -> c_int {
    if st.is_null() {
        BROTLI_FALSE
    } else {
        c_int::from((*st).encoded_done && (*st).out_pos >= (*st).out_buf.len())
    }
}

#[no_mangle]
pub unsafe extern "C" fn BrotliEncoderHasMoreOutput(st: *mut BrotliEncoderState) -> c_int {
    if st.is_null() {
        BROTLI_FALSE
    } else {
        c_int::from((*st).out_pos < (*st).out_buf.len())
    }
}

#[no_mangle]
pub unsafe extern "C" fn BrotliEncoderTakeOutput(
    st: *mut BrotliEncoderState,
    size: *mut usize,
) -> *const u8 {
    if st.is_null() || size.is_null() {
        return ptr::null();
    }
    let s = &mut *st;
    if s.out_pos >= s.out_buf.len() {
        *size = 0;
        return ptr::null();
    }
    let avail = s.out_buf.len() - s.out_pos;
    let want = if *size == 0 { avail } else { (*size).min(avail) };
    let p = s.out_buf.as_ptr().add(s.out_pos);
    s.out_pos += want;
    s.total_written += want;
    *size = want;
    p
}

#[no_mangle]
pub extern "C" fn BrotliEncoderVersion() -> u32 {
    BROTLI_VERSION_HEX
}
