#![cfg_attr(target_os = "none", no_std)]
#![allow(non_snake_case)]
//! First-party `#![no_std]` + `alloc` Rust implementation of the standard zlib 1.3.1 C ABI (`ports/zlib/`, `libz.a`)
//! for MIND Core ports (`650-DEV-0007`).
//!
//! Dual-part safety boundary:
//! - Compression, decompression, Adler-32, and IEEE CRC-32 state machines (`checksum.rs`, `inflate_stream.rs`,
//!   `deflate_stream.rs`) are `#![forbid(unsafe_code)]`.
//! - This FFI module bridges C `<zlib.h>` pointers (`z_stream`, custom `zalloc`/`zfree` hooks, one-shot helpers,
//!   and `gzFile`) over `libmind_posix.a`'s shared heap.

extern crate alloc;

pub mod checksum;
pub mod deflate_stream;
pub mod gz;
pub mod inflate_stream;

use core::ffi::{c_char, c_int, c_uint, c_ulong, c_void};
use core::ptr;
use checksum::{adler32_combine_u32, adler32_update, crc32_combine_u32, crc32_update};
use deflate_stream::{deflate_bound_calc, DeflateCore, DeflateStatus, Z_FINISH, Z_NO_FLUSH};
use inflate_stream::{InflateCore, InflateStatus, WrapMode};

#[cfg(target_os = "none")]
mod target_rt {
    use core::alloc::{GlobalAlloc, Layout};

    extern "C" {
        fn __mind_posix_rust_alloc(size: usize, align: usize) -> *mut u8;
        fn __mind_posix_rust_alloc_zeroed(size: usize, align: usize) -> *mut u8;
        fn __mind_posix_rust_dealloc(ptr: *mut u8, size: usize, align: usize);
        fn __mind_posix_rust_realloc(ptr: *mut u8, old_size: usize, align: usize, new_size: usize) -> *mut u8;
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
    fn on_panic(_info: &core::panic::PanicInfo) -> ! {
        unsafe { abort() }
    }
}

extern "C" {
    fn malloc(size: usize) -> *mut c_void;
    fn free(ptr: *mut c_void);
}

pub const Z_OK: c_int = 0;
pub const Z_STREAM_END: c_int = 1;
pub const Z_NEED_DICT: c_int = 2;
pub const Z_ERRNO: c_int = -1;
pub const Z_STREAM_ERROR: c_int = -2;
pub const Z_DATA_ERROR: c_int = -3;
pub const Z_MEM_ERROR: c_int = -4;
pub const Z_BUF_ERROR: c_int = -5;
pub const Z_VERSION_ERROR: c_int = -6;

pub const Z_DEFLATED: c_int = 8;
pub const ZLIB_VERSION_CSTR: &[u8] = b"1.3.1\0";

pub type AllocFunc = unsafe extern "C" fn(opaque: *mut c_void, items: c_uint, size: c_uint) -> *mut c_void;
pub type FreeFunc = unsafe extern "C" fn(opaque: *mut c_void, address: *mut c_void);

#[repr(C)]
pub struct ZStream {
    pub next_in: *const u8,
    pub avail_in: c_uint,
    pub total_in: c_ulong,

    pub next_out: *mut u8,
    pub avail_out: c_uint,
    pub total_out: c_ulong,

    pub msg: *const c_char,
    pub state: *mut c_void,

    pub zalloc: Option<AllocFunc>,
    pub zfree: Option<FreeFunc>,
    pub opaque: *mut c_void,

    pub data_type: c_int,
    pub adler: c_ulong,
    pub reserved: c_ulong,
}

unsafe extern "C" fn default_zalloc(_opaque: *mut c_void, items: c_uint, size: c_uint) -> *mut c_void {
    let Some(bytes) = (items as usize).checked_mul(size as usize) else {
        return ptr::null_mut();
    };
    malloc(bytes.max(1))
}

unsafe extern "C" fn default_zfree(_opaque: *mut c_void, address: *mut c_void) {
    if !address.is_null() {
        free(address);
    }
}

fn check_version_major(version: *const c_char, stream_size: c_int) -> bool {
    if version.is_null() || stream_size as usize != core::mem::size_of::<ZStream>() {
        return false;
    }
    unsafe { (*version as u8) == b'1' }
}

unsafe fn zstream_alloc<T>(strm: &mut ZStream, value: T) -> Result<*mut T, c_int> {
    let alloc_fn = strm.zalloc.unwrap_or(default_zalloc);
    let free_fn = strm.zfree.unwrap_or(default_zfree);
    strm.zalloc = Some(alloc_fn);
    strm.zfree = Some(free_fn);

    let align = core::mem::align_of::<T>();
    let total = core::mem::size_of::<T>() + align + core::mem::size_of::<*mut c_void>();
    let raw = alloc_fn(strm.opaque, 1, total as c_uint);
    if raw.is_null() {
        return Err(Z_MEM_ERROR);
    }
    let header_end = (raw as usize) + core::mem::size_of::<*mut c_void>();
    let aligned = (header_end + align - 1) & !(align - 1);
    let back_slot = (aligned - core::mem::size_of::<*mut c_void>()) as *mut *mut c_void;
    ptr::write(back_slot, raw);
    let typed = aligned as *mut T;
    ptr::write(typed, value);
    Ok(typed)
}

unsafe fn zstream_free<T>(strm: &mut ZStream, typed: *mut T) {
    if typed.is_null() {
        return;
    }
    ptr::drop_in_place(typed);
    let back_slot = ((typed as usize) - core::mem::size_of::<*mut c_void>()) as *const *mut c_void;
    let raw = ptr::read(back_slot);
    let free_fn = strm.zfree.unwrap_or(default_zfree);
    free_fn(strm.opaque, raw);
}

// --- Metadata & checksums ---

#[cfg_attr(target_os = "none", no_mangle)]
pub extern "C" fn zlibVersion() -> *const c_char {
    ZLIB_VERSION_CSTR.as_ptr().cast()
}

#[cfg_attr(target_os = "none", no_mangle)]
pub extern "C" fn zlibCompileFlags() -> c_ulong {
    // 64-bit uLong (1 << 2) + pointer 64-bit (2 << 4) + z_off_t 64-bit (2 << 6)
    (1 << 0) | (1 << 2) | (2 << 4) | (2 << 6)
}

#[cfg_attr(target_os = "none", no_mangle)]
pub extern "C" fn zError(err: c_int) -> *const c_char {
    let msg: &'static [u8] = match err {
        Z_OK => b"\0",
        Z_STREAM_END => b"stream end\0",
        Z_NEED_DICT => b"need dictionary\0",
        Z_ERRNO => b"file error\0",
        Z_STREAM_ERROR => b"stream error\0",
        Z_DATA_ERROR => b"data error\0",
        Z_MEM_ERROR => b"insufficient memory\0",
        Z_BUF_ERROR => b"buffer error\0",
        Z_VERSION_ERROR => b"incompatible version\0",
        _ => b"unknown zlib error\0",
    };
    msg.as_ptr().cast()
}

#[cfg_attr(target_os = "none", no_mangle)]
pub unsafe extern "C" fn adler32(adler: c_ulong, buf: *const u8, len: c_uint) -> c_ulong {
    if buf.is_null() {
        return 1;
    }
    let slice = if len == 0 { &[] } else { core::slice::from_raw_parts(buf, len as usize) };
    c_ulong::from(adler32_update(adler as u32, slice))
}

#[cfg_attr(target_os = "none", no_mangle)]
pub unsafe extern "C" fn adler32_z(adler: c_ulong, buf: *const u8, len: usize) -> c_ulong {
    if buf.is_null() {
        return 1;
    }
    let slice = if len == 0 { &[] } else { core::slice::from_raw_parts(buf, len) };
    c_ulong::from(adler32_update(adler as u32, slice))
}

#[cfg_attr(target_os = "none", no_mangle)]
pub extern "C" fn adler32_combine(adler1: c_ulong, adler2: c_ulong, len2: i64) -> c_ulong {
    c_ulong::from(adler32_combine_u32(adler1 as u32, adler2 as u32, len2))
}

#[cfg_attr(target_os = "none", no_mangle)]
pub extern "C" fn adler32_combine64(adler1: c_ulong, adler2: c_ulong, len2: i64) -> c_ulong {
    adler32_combine(adler1, adler2, len2)
}

#[cfg_attr(target_os = "none", no_mangle)]
pub unsafe extern "C" fn crc32(crc: c_ulong, buf: *const u8, len: c_uint) -> c_ulong {
    if buf.is_null() {
        return 0;
    }
    let slice = if len == 0 { &[] } else { core::slice::from_raw_parts(buf, len as usize) };
    c_ulong::from(crc32_update(crc as u32, slice))
}

#[cfg_attr(target_os = "none", no_mangle)]
pub unsafe extern "C" fn crc32_z(crc: c_ulong, buf: *const u8, len: usize) -> c_ulong {
    if buf.is_null() {
        return 0;
    }
    let slice = if len == 0 { &[] } else { core::slice::from_raw_parts(buf, len) };
    c_ulong::from(crc32_update(crc as u32, slice))
}

#[cfg_attr(target_os = "none", no_mangle)]
pub extern "C" fn crc32_combine(crc1: c_ulong, crc2: c_ulong, len2: i64) -> c_ulong {
    c_ulong::from(crc32_combine_u32(crc1 as u32, crc2 as u32, len2))
}

#[cfg_attr(target_os = "none", no_mangle)]
pub extern "C" fn crc32_combine64(crc1: c_ulong, crc2: c_ulong, len2: i64) -> c_ulong {
    crc32_combine(crc1, crc2, len2)
}

// --- Streaming `inflate` ---

struct InflateHolder {
    mode: WrapMode,
    core: InflateCore,
}

#[cfg_attr(target_os = "none", no_mangle)]
pub unsafe extern "C" fn inflateInit2_(
    strm: *mut ZStream,
    window_bits: c_int,
    version: *const c_char,
    stream_size: c_int,
) -> c_int {
    if !check_version_major(version, stream_size) {
        return Z_VERSION_ERROR;
    }
    if strm.is_null() {
        return Z_STREAM_ERROR;
    }
    let Some(mode) = WrapMode::from_window_bits(window_bits) else {
        return Z_STREAM_ERROR;
    };
    let s = &mut *strm;
    s.msg = ptr::null();
    s.total_in = 0;
    s.total_out = 0;
    s.data_type = 0;
    let core = InflateCore::new(mode);
    s.adler = c_ulong::from(core.checksum);
    match zstream_alloc(s, InflateHolder { mode, core }) {
        Ok(ptr_state) => {
            s.state = ptr_state.cast();
            Z_OK
        }
        Err(err) => err,
    }
}

#[cfg_attr(target_os = "none", no_mangle)]
pub unsafe extern "C" fn inflateInit_(strm: *mut ZStream, version: *const c_char, stream_size: c_int) -> c_int {
    inflateInit2_(strm, 15, version, stream_size)
}

#[cfg_attr(target_os = "none", no_mangle)]
pub unsafe extern "C" fn inflateReset2(strm: *mut ZStream, window_bits: c_int) -> c_int {
    if strm.is_null() || (*strm).state.is_null() {
        return Z_STREAM_ERROR;
    }
    let Some(mode) = WrapMode::from_window_bits(window_bits) else {
        return Z_STREAM_ERROR;
    };
    let s = &mut *strm;
    let holder = &mut *(s.state as *mut InflateHolder);
    holder.mode = mode;
    holder.core.reset(mode);
    s.total_in = 0;
    s.total_out = 0;
    s.msg = ptr::null();
    s.adler = c_ulong::from(holder.core.checksum);
    Z_OK
}

#[cfg_attr(target_os = "none", no_mangle)]
pub unsafe extern "C" fn inflateReset(strm: *mut ZStream) -> c_int {
    if strm.is_null() || (*strm).state.is_null() {
        return Z_STREAM_ERROR;
    }
    let s = &mut *strm;
    let holder = &mut *(s.state as *mut InflateHolder);
    let mode = holder.mode;
    holder.core.reset(mode);
    s.total_in = 0;
    s.total_out = 0;
    s.msg = ptr::null();
    s.adler = c_ulong::from(holder.core.checksum);
    Z_OK
}

#[cfg_attr(target_os = "none", no_mangle)]
pub unsafe extern "C" fn inflate(strm: *mut ZStream, _flush: c_int) -> c_int {
    if strm.is_null() || (*strm).state.is_null() {
        return Z_STREAM_ERROR;
    }
    let s = &mut *strm;
    if (s.avail_in > 0 && s.next_in.is_null()) || (s.avail_out > 0 && s.next_out.is_null()) {
        return Z_STREAM_ERROR;
    }
    let in_slice = if s.avail_in == 0 {
        &[]
    } else {
        core::slice::from_raw_parts(s.next_in, s.avail_in as usize)
    };
    let out_slice = if s.avail_out == 0 {
        &mut []
    } else {
        core::slice::from_raw_parts_mut(s.next_out, s.avail_out as usize)
    };

    let holder = &mut *(s.state as *mut InflateHolder);
    let (used_in, used_out, status) = holder.core.step(in_slice, out_slice);

    if used_in > 0 {
        s.next_in = s.next_in.add(used_in);
        s.avail_in -= used_in as c_uint;
        s.total_in = s.total_in.wrapping_add(used_in as c_ulong);
    }
    if used_out > 0 {
        s.next_out = s.next_out.add(used_out);
        s.avail_out -= used_out as c_uint;
        s.total_out = s.total_out.wrapping_add(used_out as c_ulong);
    }
    s.adler = c_ulong::from(holder.core.checksum);

    match status {
        InflateStatus::Ok => Z_OK,
        InflateStatus::StreamEnd => Z_STREAM_END,
        InflateStatus::NeedDict => Z_NEED_DICT,
        InflateStatus::BufError => Z_BUF_ERROR,
        InflateStatus::DataError(_) => {
            s.msg = zError(Z_DATA_ERROR);
            Z_DATA_ERROR
        }
    }
}

#[cfg_attr(target_os = "none", no_mangle)]
pub unsafe extern "C" fn inflateEnd(strm: *mut ZStream) -> c_int {
    if strm.is_null() || (*strm).state.is_null() {
        return Z_STREAM_ERROR;
    }
    let s = &mut *strm;
    let ptr_state = s.state as *mut InflateHolder;
    s.state = ptr::null_mut();
    zstream_free(s, ptr_state);
    Z_OK
}

// --- Streaming `deflate` ---

#[cfg_attr(target_os = "none", no_mangle)]
pub unsafe extern "C" fn deflateInit2_(
    strm: *mut ZStream,
    level: c_int,
    method: c_int,
    window_bits: c_int,
    mem_level: c_int,
    strategy: c_int,
    version: *const c_char,
    stream_size: c_int,
) -> c_int {
    if !check_version_major(version, stream_size) {
        return Z_VERSION_ERROR;
    }
    if strm.is_null() || method != Z_DEFLATED || !(1..=9).contains(&mem_level) || !(0..=4).contains(&strategy) {
        return Z_STREAM_ERROR;
    }
    let Some(mode) = WrapMode::from_window_bits(window_bits) else {
        return Z_STREAM_ERROR;
    };
    let Some(core) = DeflateCore::new(mode, level) else {
        return Z_STREAM_ERROR;
    };
    let s = &mut *strm;
    s.msg = ptr::null();
    s.total_in = 0;
    s.total_out = 0;
    s.data_type = 0;
    s.adler = c_ulong::from(core.checksum);
    match zstream_alloc(s, core) {
        Ok(ptr_state) => {
            s.state = ptr_state.cast();
            Z_OK
        }
        Err(err) => err,
    }
}

#[cfg_attr(target_os = "none", no_mangle)]
pub unsafe extern "C" fn deflateInit_(
    strm: *mut ZStream,
    level: c_int,
    version: *const c_char,
    stream_size: c_int,
) -> c_int {
    deflateInit2_(strm, level, Z_DEFLATED, 15, 8, 0, version, stream_size)
}

#[cfg_attr(target_os = "none", no_mangle)]
pub unsafe extern "C" fn deflateReset(strm: *mut ZStream) -> c_int {
    if strm.is_null() || (*strm).state.is_null() {
        return Z_STREAM_ERROR;
    }
    let s = &mut *strm;
    let core = &mut *(s.state as *mut DeflateCore);
    core.reset();
    s.total_in = 0;
    s.total_out = 0;
    s.msg = ptr::null();
    s.adler = c_ulong::from(core.checksum);
    Z_OK
}

#[cfg_attr(target_os = "none", no_mangle)]
pub extern "C" fn deflateBound(_strm: *mut ZStream, source_len: c_ulong) -> c_ulong {
    deflate_bound_calc(source_len as usize) as c_ulong
}

#[cfg_attr(target_os = "none", no_mangle)]
pub unsafe extern "C" fn deflate(strm: *mut ZStream, flush: c_int) -> c_int {
    if strm.is_null() || (*strm).state.is_null() {
        return Z_STREAM_ERROR;
    }
    let s = &mut *strm;
    if (s.avail_in > 0 && s.next_in.is_null()) || (s.avail_out > 0 && s.next_out.is_null()) {
        return Z_STREAM_ERROR;
    }
    let in_slice = if s.avail_in == 0 {
        &[]
    } else {
        core::slice::from_raw_parts(s.next_in, s.avail_in as usize)
    };
    let out_slice = if s.avail_out == 0 {
        &mut []
    } else {
        core::slice::from_raw_parts_mut(s.next_out, s.avail_out as usize)
    };

    let core = &mut *(s.state as *mut DeflateCore);
    let (used_in, used_out, status) = core.step(in_slice, out_slice, flush);

    if used_in > 0 {
        s.next_in = s.next_in.add(used_in);
        s.avail_in -= used_in as c_uint;
        s.total_in = s.total_in.wrapping_add(used_in as c_ulong);
    }
    if used_out > 0 {
        s.next_out = s.next_out.add(used_out);
        s.avail_out -= used_out as c_uint;
        s.total_out = s.total_out.wrapping_add(used_out as c_ulong);
    }
    s.adler = c_ulong::from(core.checksum);

    match status {
        DeflateStatus::Ok => Z_OK,
        DeflateStatus::StreamEnd => Z_STREAM_END,
        DeflateStatus::BufError => Z_BUF_ERROR,
        DeflateStatus::StreamError => Z_STREAM_ERROR,
    }
}

#[cfg_attr(target_os = "none", no_mangle)]
pub unsafe extern "C" fn deflateEnd(strm: *mut ZStream) -> c_int {
    if strm.is_null() || (*strm).state.is_null() {
        return Z_STREAM_ERROR;
    }
    let s = &mut *strm;
    let ptr_state = s.state as *mut DeflateCore;
    s.state = ptr::null_mut();
    zstream_free(s, ptr_state);
    Z_OK
}

// --- One-shot `compress` / `compress2` / `compressBound` / `uncompress` / `uncompress2` ---

#[cfg_attr(target_os = "none", no_mangle)]
pub extern "C" fn compressBound(source_len: c_ulong) -> c_ulong {
    deflate_bound_calc(source_len as usize) as c_ulong
}

#[cfg_attr(target_os = "none", no_mangle)]
pub unsafe extern "C" fn compress2(
    dest: *mut u8,
    dest_len: *mut c_ulong,
    source: *const u8,
    source_len: c_ulong,
    level: c_int,
) -> c_int {
    if dest_len.is_null() || (dest.is_null() && *dest_len > 0) || (source.is_null() && source_len > 0) {
        return Z_STREAM_ERROR;
    }
    let Some(mut core) = DeflateCore::new(WrapMode::Zlib, level) else {
        return Z_STREAM_ERROR;
    };
    let in_slice = if source_len == 0 {
        &[]
    } else {
        core::slice::from_raw_parts(source, source_len as usize)
    };
    let out_slice = if *dest_len == 0 {
        &mut []
    } else {
        core::slice::from_raw_parts_mut(dest, *dest_len as usize)
    };
    let (used_in, used_out, status) = core.step(in_slice, out_slice, Z_FINISH);
    *dest_len = used_out as c_ulong;
    match status {
        DeflateStatus::StreamEnd if used_in == in_slice.len() => Z_OK,
        DeflateStatus::StreamError => Z_STREAM_ERROR,
        _ => Z_BUF_ERROR,
    }
}

#[cfg_attr(target_os = "none", no_mangle)]
pub unsafe extern "C" fn compress(
    dest: *mut u8,
    dest_len: *mut c_ulong,
    source: *const u8,
    source_len: c_ulong,
) -> c_int {
    compress2(dest, dest_len, source, source_len, -1)
}

#[cfg_attr(target_os = "none", no_mangle)]
pub unsafe extern "C" fn uncompress2(
    dest: *mut u8,
    dest_len: *mut c_ulong,
    source: *const u8,
    source_len: *mut c_ulong,
) -> c_int {
    if dest_len.is_null() || source_len.is_null() || (dest.is_null() && *dest_len > 0) || (source.is_null() && *source_len > 0) {
        return Z_STREAM_ERROR;
    }
    let mut core = InflateCore::new(WrapMode::Zlib);
    let in_slice = if *source_len == 0 {
        &[]
    } else {
        core::slice::from_raw_parts(source, *source_len as usize)
    };
    let out_slice = if *dest_len == 0 {
        &mut []
    } else {
        core::slice::from_raw_parts_mut(dest, *dest_len as usize)
    };
    let (used_in, used_out, status) = core.step(in_slice, out_slice);
    *source_len = used_in as c_ulong;
    *dest_len = used_out as c_ulong;
    match status {
        InflateStatus::StreamEnd => Z_OK,
        InflateStatus::NeedDict => Z_NEED_DICT,
        InflateStatus::DataError(_) => Z_DATA_ERROR,
        InflateStatus::Ok | InflateStatus::BufError => {
            if used_in == in_slice.len() && used_out < out_slice.len() {
                Z_DATA_ERROR
            } else {
                Z_BUF_ERROR
            }
        }
    }
}

#[cfg_attr(target_os = "none", no_mangle)]
pub unsafe extern "C" fn uncompress(
    dest: *mut u8,
    dest_len: *mut c_ulong,
    source: *const u8,
    source_len: c_ulong,
) -> c_int {
    let mut slen = source_len;
    let _ = Z_NO_FLUSH;
    uncompress2(dest, dest_len, source, &mut slen)
}
