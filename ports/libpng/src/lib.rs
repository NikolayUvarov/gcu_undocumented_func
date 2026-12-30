#![cfg_attr(target_os = "none", no_std)]
#![allow(non_snake_case)]
//! First-party `#![no_std]` + `alloc` Rust implementation of the standard libpng 1.6 C ABI (`ports/libpng/`,
//! `libpng16.a` / `libpng.a`) for MIND Core ports (`650-DEV-0009`).

extern crate alloc;

pub mod codec;

use alloc::boxed::Box;
use alloc::vec;
use alloc::vec::Vec;
use core::ffi::{c_char, c_int, c_ulong, c_void};
use core::ptr;
use codec::{
    channels_for_color, decode_raw_rows, encode_raw_rows, transform_row, Ihdr, PngColor, PngColor16, Transforms,
    COLOR_GRAY, COLOR_PALETTE, COLOR_RGB, FILTER_MASK_ALL, INTERLACE_ADAM7, PNG_SIG,
};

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
    fn calloc(nmemb: usize, size: usize) -> *mut c_void;
    fn free(ptr: *mut c_void);
    fn fread(ptr: *mut c_void, size: usize, nmemb: usize, stream: *mut c_void) -> usize;
    fn fwrite(ptr: *const c_void, size: usize, nmemb: usize, stream: *mut c_void) -> usize;
    fn fflush(stream: *mut c_void) -> c_int;
    fn abort() -> !;
}

#[cfg(target_os = "none")]
mod z_ffi {
    use core::ffi::{c_char, c_int, c_uint, c_ulong, c_void};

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
        pub zalloc: Option<unsafe extern "C" fn(*mut c_void, c_uint, c_uint) -> *mut c_void>,
        pub zfree: Option<unsafe extern "C" fn(*mut c_void, *mut c_void)>,
        pub opaque: *mut c_void,
        pub data_type: c_int,
        pub adler: c_ulong,
        pub reserved: c_ulong,
    }

    extern "C" {
        pub fn crc32(crc: c_ulong, buf: *const u8, len: c_uint) -> c_ulong;
        pub fn compressBound(sourceLen: c_ulong) -> c_ulong;
        pub fn compress2(
            dest: *mut u8,
            destLen: *mut c_ulong,
            source: *const u8,
            sourceLen: c_ulong,
            level: c_int,
        ) -> c_int;
        pub fn inflateInit_(strm: *mut ZStream, version: *const c_char, stream_size: c_int) -> c_int;
        pub fn inflate(strm: *mut ZStream, flush: c_int) -> c_int;
        pub fn inflateEnd(strm: *mut ZStream) -> c_int;
    }
}

#[cfg(not(target_os = "none"))]
mod z_ffi {
    pub use super::super::mind_zlib::{
        compress2, compressBound, crc32, inflate, inflateEnd, inflateInit_, ZStream,
    };
}

const PNG_LIBPNG_VER: u32 = 10643;
const PNG_VER_CSTR: &[u8] = b"1.6.43\0";
const ZLIB_VER_CSTR: &[u8] = b"1.3.1\0";

const PNG_INFO_PLTE: u32 = 0x0008;
const PNG_INFO_TRNS: u32 = 0x0010;
const PNG_INFO_IDAT: u32 = 0x8000;

const PNG_TRANSFORM_STRIP_16: c_int = 0x0001;
const PNG_TRANSFORM_STRIP_ALPHA: c_int = 0x0002;
const PNG_TRANSFORM_PACKING: c_int = 0x0004;
const PNG_TRANSFORM_EXPAND: c_int = 0x0010;
const PNG_TRANSFORM_BGR: c_int = 0x0080;
const PNG_TRANSFORM_GRAY_TO_RGB: c_int = 0x2000;
const PNG_TRANSFORM_SCALE_16: c_int = 0x4000;

pub type PngErrorFn = unsafe extern "C" fn(*mut PngStruct, *const c_char);
pub type PngRwFn = unsafe extern "C" fn(*mut PngStruct, *mut u8, usize);
pub type PngFlushFn = unsafe extern "C" fn(*mut PngStruct);
pub type PngLongjmpFn = unsafe extern "C" fn(*mut u64, c_int) -> !;

fn chunk_crc(chunk_type: &[u8; 4], data: &[u8]) -> u32 {
    unsafe {
        let init = z_ffi::crc32(0, ptr::null(), 0);
        let c1 = z_ffi::crc32(init, chunk_type.as_ptr(), 4);
        let mut cur = c1;
        let mut off = 0usize;
        while off < data.len() {
            let take = (data.len() - off).min(u32::MAX as usize);
            cur = z_ffi::crc32(cur, data.as_ptr().add(off), take as u32);
            off += take;
        }
        cur as u32
    }
}

fn zlib_compress(raw: &[u8], level: c_int) -> Result<Vec<u8>, &'static str> {
    unsafe {
        let bound = z_ffi::compressBound(raw.len() as c_ulong) as usize;
        let mut out = vec![0u8; bound.max(32)];
        let mut dlen = out.len() as c_ulong;
        let rc = z_ffi::compress2(out.as_mut_ptr(), &mut dlen, raw.as_ptr(), raw.len() as c_ulong, level);
        if rc != 0 {
            return Err("zlib compress2 failed while writing PNG IDAT");
        }
        out.truncate(dlen as usize);
        Ok(out)
    }
}

fn zlib_decompress(compressed: &[u8], max_out: usize) -> Result<Vec<u8>, &'static str> {
    unsafe {
        let mut strm: z_ffi::ZStream = core::mem::zeroed();
        let rc_init = z_ffi::inflateInit_(
            &mut strm,
            ZLIB_VER_CSTR.as_ptr() as *const c_char,
            core::mem::size_of::<z_ffi::ZStream>() as c_int,
        );
        if rc_init != 0 {
            return Err("zlib inflateInit failed on PNG IDAT");
        }
        strm.next_in = compressed.as_ptr();
        strm.avail_in = compressed.len().min(u32::MAX as usize) as u32;

        let mut out = Vec::new();
        let mut chunk = [0u8; 8192];
        loop {
            strm.next_out = chunk.as_mut_ptr();
            strm.avail_out = chunk.len() as u32;
            let rc = z_ffi::inflate(&mut strm, 0);
            let produced = chunk.len() - (strm.avail_out as usize);
            if out.len().saturating_add(produced) > max_out {
                let _ = z_ffi::inflateEnd(&mut strm);
                return Err("PNG IDAT decompressed size exceeds bound");
            }
            if produced > 0 {
                out.extend_from_slice(&chunk[..produced]);
            }
            if rc == 1 {
                // Z_STREAM_END
                let _ = z_ffi::inflateEnd(&mut strm);
                return Ok(out);
            }
            if rc != 0 || (produced == 0 && strm.avail_in == 0) {
                let _ = z_ffi::inflateEnd(&mut strm);
                return Err("corrupt PNG IDAT zlib stream");
            }
        }
    }
}

pub struct PngInfo {
    ihdr: Option<Ihdr>,
    updated_depth: u8,
    updated_color: u8,
    updated_channels: u8,
    updated_rowbytes: usize,
    valid_flags: u32,
    palette: Vec<PngColor>,
    trns_alpha: Vec<u8>,
    trns_color: PngColor16,
    has_trns_color: bool,
    managed_rows: Vec<*mut u8>,
    owns_managed_rows: bool,
    external_rows: *mut *mut u8,
}

impl PngInfo {
    fn new() -> Self {
        Self {
            ihdr: None,
            updated_depth: 0,
            updated_color: 0,
            updated_channels: 0,
            updated_rowbytes: 0,
            valid_flags: 0,
            palette: Vec::new(),
            trns_alpha: Vec::new(),
            trns_color: PngColor16::default(),
            has_trns_color: false,
            managed_rows: Vec::new(),
            owns_managed_rows: false,
            external_rows: ptr::null_mut(),
        }
    }

    unsafe fn free_managed_rows(&mut self) {
        if self.owns_managed_rows {
            for &row_ptr in &self.managed_rows {
                if !row_ptr.is_null() {
                    free(row_ptr as *mut c_void);
                }
            }
            self.managed_rows.clear();
            self.owns_managed_rows = false;
        }
    }

    fn sync_from_ihdr(&mut self, ihdr: Ihdr, tr: &Transforms) {
        self.ihdr = Some(ihdr);
        let has_trns = (self.valid_flags & PNG_INFO_TRNS) != 0;
        let layout = tr.output_layout(&ihdr, has_trns);
        self.updated_depth = layout.bit_depth;
        self.updated_color = layout.color_type;
        self.updated_channels = layout.channels;
        self.updated_rowbytes = layout.rowbytes;
    }
}

impl Drop for PngInfo {
    fn drop(&mut self) {
        unsafe {
            self.free_managed_rows();
        }
    }
}

#[repr(C, align(16))]
pub struct PngStruct {
    jmp_buf_words: [u64; 32],
    longjmp_fn: Option<PngLongjmpFn>,
    is_writer: bool,
    error_ptr: *mut c_void,
    error_fn: Option<PngErrorFn>,
    warn_fn: Option<PngErrorFn>,
    io_ptr: *mut c_void,
    read_fn: Option<PngRwFn>,
    write_fn: Option<PngRwFn>,
    flush_fn: Option<PngFlushFn>,
    sig_bytes: usize,
    ihdr: Option<Ihdr>,
    palette: Vec<PngColor>,
    trns_alpha: Vec<u8>,
    trns_color: Option<PngColor16>,
    has_trns: bool,
    transforms: Transforms,
    filter_mask: u32,
    compression_level: c_int,
    idat_compressed: Vec<u8>,
    saw_iend: bool,
    decoded_rows: Vec<Vec<u8>>,
    images_decoded: bool,
    read_row_cursor: usize,
    written_rows: Vec<Vec<u8>>,
}

unsafe extern "C" fn stdio_read_cb(png_ptr: *mut PngStruct, data: *mut u8, length: usize) {
    let fp = (*png_ptr).io_ptr;
    if fp.is_null() {
        raise_error(png_ptr, b"PNG read from NULL FILE*\0");
    }
    let got = fread(data as *mut c_void, 1, length, fp);
    if got != length {
        raise_error(png_ptr, b"PNG unexpected EOF while reading\0");
    }
}

unsafe extern "C" fn stdio_write_cb(png_ptr: *mut PngStruct, data: *mut u8, length: usize) {
    let fp = (*png_ptr).io_ptr;
    if fp.is_null() {
        raise_error(png_ptr, b"PNG write to NULL FILE*\0");
    }
    let put = fwrite(data as *const c_void, 1, length, fp);
    if put != length {
        raise_error(png_ptr, b"PNG short fwrite\0");
    }
}

unsafe extern "C" fn stdio_flush_cb(png_ptr: *mut PngStruct) {
    let fp = (*png_ptr).io_ptr;
    if !fp.is_null() {
        let _ = fflush(fp);
    }
}

unsafe fn raise_error(png_ptr: *const PngStruct, msg_nul: &[u8]) -> ! {
    if !png_ptr.is_null() {
        let p = png_ptr as *mut PngStruct;
        if let Some(efn) = (*p).error_fn {
            efn(p, msg_nul.as_ptr() as *const c_char);
        }
        if let Some(lj) = (*p).longjmp_fn {
            lj((*p).jmp_buf_words.as_mut_ptr(), 1);
        }
    }
    abort()
}

unsafe fn raise_str_error(png_ptr: *const PngStruct, msg: &str) -> ! {
    let mut buf = Vec::with_capacity(msg.len() + 1);
    buf.extend_from_slice(msg.as_bytes());
    buf.push(0);
    raise_error(png_ptr, &buf)
}

impl PngStruct {
    fn new(is_writer: bool, error_ptr: *mut c_void, error_fn: Option<PngErrorFn>, warn_fn: Option<PngErrorFn>) -> Self {
        Self {
            jmp_buf_words: [0u64; 32],
            longjmp_fn: None,
            is_writer,
            error_ptr,
            error_fn,
            warn_fn,
            io_ptr: ptr::null_mut(),
            read_fn: None,
            write_fn: None,
            flush_fn: None,
            sig_bytes: 0,
            ihdr: None,
            palette: Vec::new(),
            trns_alpha: Vec::new(),
            trns_color: None,
            has_trns: false,
            transforms: Transforms::default(),
            filter_mask: FILTER_MASK_ALL,
            compression_level: 6,
            idat_compressed: Vec::new(),
            saw_iend: false,
            decoded_rows: Vec::new(),
            images_decoded: false,
            read_row_cursor: 0,
            written_rows: Vec::new(),
        }
    }

    unsafe fn io_read(&mut self, buf: &mut [u8]) {
        if buf.is_empty() {
            return;
        }
        let Some(cb) = self.read_fn else {
            raise_error(self, b"PNG read callback not initialized\0");
        };
        cb(self, buf.as_mut_ptr(), buf.len());
    }

    unsafe fn io_write(&mut self, data: &[u8]) {
        if data.is_empty() {
            return;
        }
        let Some(cb) = self.write_fn else {
            raise_error(self, b"PNG write callback not initialized\0");
        };
        // libpng's `png_rw_ptr` signature uses non-const `png_bytep`; copy to a mutable scratch slice safely.
        let mut tmp = data.to_vec();
        cb(self, tmp.as_mut_ptr(), tmp.len());
    }

    unsafe fn read_chunk(&mut self) -> ([u8; 4], Vec<u8>) {
        let mut hdr = [0u8; 8];
        self.io_read(&mut hdr);
        let len = u32::from_be_bytes([hdr[0], hdr[1], hdr[2], hdr[3]]) as usize;
        if len > (64 << 20) {
            raise_error(self, b"PNG chunk length exceeds 64 MiB safety bound\0");
        }
        let ctype = [hdr[4], hdr[5], hdr[6], hdr[7]];
        let mut data = vec![0u8; len];
        if len > 0 {
            self.io_read(&mut data);
        }
        let mut crc_bytes = [0u8; 4];
        self.io_read(&mut crc_bytes);
        let expected_crc = u32::from_be_bytes(crc_bytes);
        let actual_crc = chunk_crc(&ctype, &data);
        if actual_crc != expected_crc {
            raise_error(self, b"PNG chunk CRC-32 mismatch\0");
        }
        (ctype, data)
    }

    unsafe fn write_chunk(&mut self, ctype: &[u8; 4], data: &[u8]) {
        let len_be = (data.len() as u32).to_be_bytes();
        let crc_be = chunk_crc(ctype, data).to_be_bytes();
        self.io_write(&len_be);
        self.io_write(ctype);
        self.io_write(data);
        self.io_write(&crc_be);
    }

    unsafe fn ensure_decoded(&mut self) {
        if self.images_decoded {
            return;
        }
        let Some(ihdr) = self.ihdr else {
            raise_error(self, b"PNG png_read_row called before png_read_info\0");
        };
        while !self.saw_iend {
            let (ctype, data) = self.read_chunk();
            match &ctype {
                b"IDAT" => self.idat_compressed.extend_from_slice(&data),
                b"IEND" => {
                    if !data.is_empty() {
                        raise_error(self, b"non-empty PNG IEND chunk\0");
                    }
                    self.saw_iend = true;
                }
                b"IHDR" | b"PLTE" => raise_error(self, b"misplaced PNG critical chunk after IDAT\0"),
                _ => {
                    if (ctype[0] & 0x20) == 0 {
                        raise_error(self, b"unrecognized critical PNG chunk\0");
                    }
                }
            }
        }
        if self.idat_compressed.is_empty() {
            raise_error(self, b"missing PNG IDAT data\0");
        }
        let max_inflated = (ihdr.height as usize)
            .saturating_mul(ihdr.raw_rowbytes().saturating_add(16))
            .saturating_add(4096);
        let inflated = match zlib_decompress(&self.idat_compressed, max_inflated) {
            Ok(v) => v,
            Err(why) => raise_str_error(self, why),
        };
        let raw_rows = match decode_raw_rows(&ihdr, &inflated) {
            Ok(r) => r,
            Err(why) => raise_str_error(self, why),
        };
        let mut final_rows = Vec::with_capacity(raw_rows.len());
        for raw in &raw_rows {
            final_rows.push(transform_row(
                &ihdr,
                raw,
                &self.transforms,
                &self.palette,
                &self.trns_alpha,
                self.trns_color,
                self.has_trns,
            ));
        }
        self.decoded_rows = final_rows;
        self.images_decoded = true;
        self.read_row_cursor = 0;
    }
}

#[no_mangle]
pub extern "C" fn png_access_version_number() -> u32 {
    PNG_LIBPNG_VER
}

#[no_mangle]
pub extern "C" fn png_get_libpng_ver(_png_ptr: *const PngStruct) -> *const c_char {
    PNG_VER_CSTR.as_ptr() as *const c_char
}

#[no_mangle]
pub unsafe extern "C" fn png_sig_cmp(sig: *const u8, start: usize, num_to_check: usize) -> c_int {
    if sig.is_null() {
        return -1;
    }
    if num_to_check == 0 || start >= 8 {
        return 0;
    }
    let count = num_to_check.min(8 - start);
    let user = core::slice::from_raw_parts(sig.add(start), count);
    let reference = &PNG_SIG[start..start + count];
    for (u, r) in user.iter().zip(reference.iter()) {
        if u != r {
            return i32::from(*u) - i32::from(*r);
        }
    }
    0
}

#[no_mangle]
pub unsafe extern "C" fn png_create_read_struct(
    _user_png_ver: *const c_char,
    error_ptr: *mut c_void,
    error_fn: Option<PngErrorFn>,
    warn_fn: Option<PngErrorFn>,
) -> *mut PngStruct {
    Box::into_raw(Box::new(PngStruct::new(false, error_ptr, error_fn, warn_fn)))
}

#[no_mangle]
pub unsafe extern "C" fn png_create_write_struct(
    _user_png_ver: *const c_char,
    error_ptr: *mut c_void,
    error_fn: Option<PngErrorFn>,
    warn_fn: Option<PngErrorFn>,
) -> *mut PngStruct {
    Box::into_raw(Box::new(PngStruct::new(true, error_ptr, error_fn, warn_fn)))
}

#[no_mangle]
pub unsafe extern "C" fn png_create_info_struct(png_ptr: *const PngStruct) -> *mut PngInfo {
    if png_ptr.is_null() {
        return ptr::null_mut();
    }
    Box::into_raw(Box::new(PngInfo::new()))
}

#[no_mangle]
pub unsafe extern "C" fn png_destroy_info_struct(_png_ptr: *const PngStruct, info_ptr_ptr: *mut *mut PngInfo) {
    if !info_ptr_ptr.is_null() && !(*info_ptr_ptr).is_null() {
        drop(Box::from_raw(*info_ptr_ptr));
        *info_ptr_ptr = ptr::null_mut();
    }
}

#[no_mangle]
pub unsafe extern "C" fn png_destroy_read_struct(
    png_ptr_ptr: *mut *mut PngStruct,
    info_ptr_ptr: *mut *mut PngInfo,
    end_info_ptr_ptr: *mut *mut PngInfo,
) {
    png_destroy_info_struct(ptr::null(), info_ptr_ptr);
    png_destroy_info_struct(ptr::null(), end_info_ptr_ptr);
    if !png_ptr_ptr.is_null() && !(*png_ptr_ptr).is_null() {
        drop(Box::from_raw(*png_ptr_ptr));
        *png_ptr_ptr = ptr::null_mut();
    }
}

#[no_mangle]
pub unsafe extern "C" fn png_destroy_write_struct(
    png_ptr_ptr: *mut *mut PngStruct,
    info_ptr_ptr: *mut *mut PngInfo,
) {
    png_destroy_info_struct(ptr::null(), info_ptr_ptr);
    if !png_ptr_ptr.is_null() && !(*png_ptr_ptr).is_null() {
        drop(Box::from_raw(*png_ptr_ptr));
        *png_ptr_ptr = ptr::null_mut();
    }
}

#[no_mangle]
pub unsafe extern "C" fn png_set_longjmp_fn(
    png_ptr: *mut PngStruct,
    longjmp_fn: Option<PngLongjmpFn>,
    jmp_buf_size: usize,
) -> *mut [u64; 24] {
    if png_ptr.is_null() || jmp_buf_size > core::mem::size_of_val(&(*png_ptr).jmp_buf_words) {
        return ptr::null_mut();
    }
    (*png_ptr).longjmp_fn = longjmp_fn;
    (*png_ptr).jmp_buf_words.as_mut_ptr() as *mut [u64; 24]
}

#[no_mangle]
pub unsafe extern "C" fn png_error(png_ptr: *const PngStruct, error_message: *const c_char) -> ! {
    if !error_message.is_null() {
        let mut len = 0usize;
        while *error_message.add(len) != 0 {
            len += 1;
        }
        let slice = core::slice::from_raw_parts(error_message as *const u8, len + 1);
        raise_error(png_ptr, slice)
    }
    raise_error(png_ptr, b"libpng error\0")
}

#[no_mangle]
pub unsafe extern "C" fn png_warning(png_ptr: *const PngStruct, warning_message: *const c_char) {
    if !png_ptr.is_null() {
        let p = png_ptr as *mut PngStruct;
        if let Some(wfn) = (*p).warn_fn {
            wfn(p, warning_message);
        }
    }
}

#[no_mangle]
pub unsafe extern "C" fn png_set_error_fn(
    png_ptr: *mut PngStruct,
    error_ptr: *mut c_void,
    error_fn: Option<PngErrorFn>,
    warning_fn: Option<PngErrorFn>,
) {
    if !png_ptr.is_null() {
        (*png_ptr).error_ptr = error_ptr;
        (*png_ptr).error_fn = error_fn;
        (*png_ptr).warn_fn = warning_fn;
    }
}

#[no_mangle]
pub unsafe extern "C" fn png_get_error_ptr(png_ptr: *const PngStruct) -> *mut c_void {
    if png_ptr.is_null() {
        ptr::null_mut()
    } else {
        (*png_ptr).error_ptr
    }
}

#[no_mangle]
pub unsafe extern "C" fn png_init_io(png_ptr: *mut PngStruct, fp: *mut c_void) {
    if png_ptr.is_null() {
        return;
    }
    (*png_ptr).io_ptr = fp;
    if (*png_ptr).is_writer {
        (*png_ptr).write_fn = Some(stdio_write_cb);
        (*png_ptr).flush_fn = Some(stdio_flush_cb);
    } else {
        (*png_ptr).read_fn = Some(stdio_read_cb);
    }
}

#[no_mangle]
pub unsafe extern "C" fn png_set_read_fn(png_ptr: *mut PngStruct, io_ptr: *mut c_void, read_data_fn: Option<PngRwFn>) {
    if !png_ptr.is_null() {
        (*png_ptr).io_ptr = io_ptr;
        (*png_ptr).read_fn = read_data_fn.or(Some(stdio_read_cb));
    }
}

#[no_mangle]
pub unsafe extern "C" fn png_set_write_fn(
    png_ptr: *mut PngStruct,
    io_ptr: *mut c_void,
    write_data_fn: Option<PngRwFn>,
    output_flush_fn: Option<PngFlushFn>,
) {
    if !png_ptr.is_null() {
        (*png_ptr).io_ptr = io_ptr;
        (*png_ptr).write_fn = write_data_fn.or(Some(stdio_write_cb));
        (*png_ptr).flush_fn = output_flush_fn;
    }
}

#[no_mangle]
pub unsafe extern "C" fn png_get_io_ptr(png_ptr: *const PngStruct) -> *mut c_void {
    if png_ptr.is_null() {
        ptr::null_mut()
    } else {
        (*png_ptr).io_ptr
    }
}

#[no_mangle]
pub unsafe extern "C" fn png_set_sig_bytes(png_ptr: *mut PngStruct, num_bytes: c_int) {
    if png_ptr.is_null() {
        return;
    }
    if !(0..=8).contains(&num_bytes) {
        raise_error(png_ptr, b"png_set_sig_bytes out of range (0..=8)\0");
    }
    (*png_ptr).sig_bytes = num_bytes as usize;
}

#[no_mangle]
pub unsafe extern "C" fn png_read_info(png_ptr: *mut PngStruct, info_ptr: *mut PngInfo) {
    if png_ptr.is_null() || info_ptr.is_null() {
        raise_error(png_ptr, b"NULL png_ptr or info_ptr in png_read_info\0");
    }
    let png = &mut *png_ptr;
    let info = &mut *info_ptr;

    if png.sig_bytes < 8 {
        let rem = 8 - png.sig_bytes;
        let mut sig_buf = [0u8; 8];
        png.io_read(&mut sig_buf[..rem]);
        if sig_buf[..rem] != PNG_SIG[png.sig_bytes..8] {
            raise_error(png_ptr, b"Not a PNG file (bad 8-byte signature)\0");
        }
        png.sig_bytes = 8;
    }

    let (first_type, ihdr_data) = png.read_chunk();
    if &first_type != b"IHDR" || ihdr_data.len() != 13 {
        raise_error(png_ptr, b"missing or invalid PNG IHDR chunk\0");
    }
    let ihdr = Ihdr {
        width: u32::from_be_bytes([ihdr_data[0], ihdr_data[1], ihdr_data[2], ihdr_data[3]]),
        height: u32::from_be_bytes([ihdr_data[4], ihdr_data[5], ihdr_data[6], ihdr_data[7]]),
        bit_depth: ihdr_data[8],
        color_type: ihdr_data[9],
        compression: ihdr_data[10],
        filter: ihdr_data[11],
        interlace: ihdr_data[12],
    };
    if let Err(why) = ihdr.validate() {
        raise_str_error(png_ptr, why);
    }
    png.ihdr = Some(ihdr);

    loop {
        let (ctype, data) = png.read_chunk();
        match &ctype {
            b"PLTE" => {
                if data.is_empty() || data.len() % 3 != 0 || data.len() > 256 * 3 {
                    raise_error(png_ptr, b"invalid PNG PLTE chunk length\0");
                }
                png.palette.clear();
                for rgb in data.chunks_exact(3) {
                    png.palette.push(PngColor { red: rgb[0], green: rgb[1], blue: rgb[2] });
                }
                info.palette = png.palette.clone();
                info.valid_flags |= PNG_INFO_PLTE;
            }
            b"tRNS" => {
                match ihdr.color_type {
                    COLOR_PALETTE => {
                        if data.len() > png.palette.len().max(256) {
                            raise_error(png_ptr, b"invalid palette tRNS length\0");
                        }
                        png.trns_alpha = data;
                        png.has_trns = true;
                        info.trns_alpha = png.trns_alpha.clone();
                        info.valid_flags |= PNG_INFO_TRNS;
                    }
                    COLOR_GRAY => {
                        if data.len() != 2 {
                            raise_error(png_ptr, b"invalid gray tRNS length\0");
                        }
                        let tc = PngColor16 {
                            index: 0,
                            red: 0,
                            green: 0,
                            blue: 0,
                            gray: u16::from_be_bytes([data[0], data[1]]),
                        };
                        png.trns_color = Some(tc);
                        png.has_trns = true;
                        info.trns_color = tc;
                        info.has_trns_color = true;
                        info.valid_flags |= PNG_INFO_TRNS;
                    }
                    COLOR_RGB => {
                        if data.len() != 6 {
                            raise_error(png_ptr, b"invalid RGB tRNS length\0");
                        }
                        let tc = PngColor16 {
                            index: 0,
                            red: u16::from_be_bytes([data[0], data[1]]),
                            green: u16::from_be_bytes([data[2], data[3]]),
                            blue: u16::from_be_bytes([data[4], data[5]]),
                            gray: 0,
                        };
                        png.trns_color = Some(tc);
                        png.has_trns = true;
                        info.trns_color = tc;
                        info.has_trns_color = true;
                        info.valid_flags |= PNG_INFO_TRNS;
                    }
                    _ => raise_error(png_ptr, b"tRNS chunk forbidden for alpha color types\0"),
                }
            }
            b"IDAT" => {
                if ihdr.color_type == COLOR_PALETTE && png.palette.is_empty() {
                    raise_error(png_ptr, b"indexed-color PNG missing PLTE before IDAT\0");
                }
                png.idat_compressed.extend_from_slice(&data);
                break;
            }
            b"IEND" => raise_error(png_ptr, b"PNG IEND before IDAT\0"),
            _ => {
                if (ctype[0] & 0x20) == 0 {
                    raise_error(png_ptr, b"unrecognized critical PNG chunk\0");
                }
            }
        }
    }

    info.sync_from_ihdr(ihdr, &png.transforms);
}

#[no_mangle]
pub unsafe extern "C" fn png_read_update_info(png_ptr: *mut PngStruct, info_ptr: *mut PngInfo) {
    if png_ptr.is_null() || info_ptr.is_null() {
        return;
    }
    if let Some(ihdr) = (*png_ptr).ihdr {
        (*info_ptr).sync_from_ihdr(ihdr, &(*png_ptr).transforms);
    }
}

#[no_mangle]
pub unsafe extern "C" fn png_write_info(png_ptr: *mut PngStruct, info_ptr: *const PngInfo) {
    if png_ptr.is_null() || info_ptr.is_null() {
        raise_error(png_ptr, b"NULL png_ptr or info_ptr in png_write_info\0");
    }
    let png = &mut *png_ptr;
    let info = &*info_ptr;
    let Some(ihdr) = info.ihdr else {
        raise_error(png_ptr, b"png_write_info called before png_set_IHDR\0");
    };
    if let Err(why) = ihdr.validate() {
        raise_str_error(png_ptr, why);
    }
    png.ihdr = Some(ihdr);
    png.written_rows.clear();

    png.io_write(&PNG_SIG);

    let mut ihdr_buf = [0u8; 13];
    ihdr_buf[0..4].copy_from_slice(&ihdr.width.to_be_bytes());
    ihdr_buf[4..8].copy_from_slice(&ihdr.height.to_be_bytes());
    ihdr_buf[8] = ihdr.bit_depth;
    ihdr_buf[9] = ihdr.color_type;
    ihdr_buf[10] = ihdr.compression;
    ihdr_buf[11] = ihdr.filter;
    ihdr_buf[12] = ihdr.interlace;
    png.write_chunk(b"IHDR", &ihdr_buf);

    if (info.valid_flags & PNG_INFO_PLTE) != 0 && !info.palette.is_empty() {
        let mut plte = Vec::with_capacity(info.palette.len() * 3);
        for c in &info.palette {
            plte.push(c.red);
            plte.push(c.green);
            plte.push(c.blue);
        }
        png.write_chunk(b"PLTE", &plte);
    }

    if (info.valid_flags & PNG_INFO_TRNS) != 0 {
        match ihdr.color_type {
            COLOR_PALETTE if !info.trns_alpha.is_empty() => {
                png.write_chunk(b"tRNS", &info.trns_alpha);
            }
            COLOR_GRAY if info.has_trns_color => {
                png.write_chunk(b"tRNS", &info.trns_color.gray.to_be_bytes());
            }
            COLOR_RGB if info.has_trns_color => {
                let mut trns = [0u8; 6];
                trns[0..2].copy_from_slice(&info.trns_color.red.to_be_bytes());
                trns[2..4].copy_from_slice(&info.trns_color.green.to_be_bytes());
                trns[4..6].copy_from_slice(&info.trns_color.blue.to_be_bytes());
                png.write_chunk(b"tRNS", &trns);
            }
            _ => {}
        }
    }
}

#[no_mangle]
pub unsafe extern "C" fn png_get_IHDR(
    _png_ptr: *const PngStruct,
    info_ptr: *const PngInfo,
    width: *mut u32,
    height: *mut u32,
    bit_depth: *mut c_int,
    color_type: *mut c_int,
    interlace_method: *mut c_int,
    compression_method: *mut c_int,
    filter_method: *mut c_int,
) -> u32 {
    if info_ptr.is_null() {
        return 0;
    }
    let info = &*info_ptr;
    let Some(ihdr) = info.ihdr else {
        return 0;
    };
    if !width.is_null() {
        *width = ihdr.width;
    }
    if !height.is_null() {
        *height = ihdr.height;
    }
    if !bit_depth.is_null() {
        *bit_depth = c_int::from(if info.updated_depth != 0 { info.updated_depth } else { ihdr.bit_depth });
    }
    if !color_type.is_null() {
        *color_type = c_int::from(if info.updated_channels != 0 { info.updated_color } else { ihdr.color_type });
    }
    if !interlace_method.is_null() {
        *interlace_method = c_int::from(ihdr.interlace);
    }
    if !compression_method.is_null() {
        *compression_method = c_int::from(ihdr.compression);
    }
    if !filter_method.is_null() {
        *filter_method = c_int::from(ihdr.filter);
    }
    1
}

#[no_mangle]
pub unsafe extern "C" fn png_set_IHDR(
    png_ptr: *const PngStruct,
    info_ptr: *mut PngInfo,
    width: u32,
    height: u32,
    bit_depth: c_int,
    color_type: c_int,
    interlace_method: c_int,
    compression_method: c_int,
    filter_method: c_int,
) {
    if info_ptr.is_null() {
        raise_error(png_ptr, b"NULL info_ptr in png_set_IHDR\0");
    }
    let ihdr = Ihdr {
        width,
        height,
        bit_depth: bit_depth as u8,
        color_type: color_type as u8,
        compression: compression_method as u8,
        filter: filter_method as u8,
        interlace: interlace_method as u8,
    };
    if let Err(why) = ihdr.validate() {
        raise_str_error(png_ptr, why);
    }
    let info = &mut *info_ptr;
    info.ihdr = Some(ihdr);
    info.updated_depth = ihdr.bit_depth;
    info.updated_color = ihdr.color_type;
    info.updated_channels = ihdr.channels();
    info.updated_rowbytes = ihdr.raw_rowbytes();
}

#[no_mangle]
pub unsafe extern "C" fn png_get_PLTE(
    _png_ptr: *const PngStruct,
    info_ptr: *mut PngInfo,
    palette: *mut *mut PngColor,
    num_palette: *mut c_int,
) -> u32 {
    if info_ptr.is_null() || ((*info_ptr).valid_flags & PNG_INFO_PLTE) == 0 {
        return 0;
    }
    let info = &mut *info_ptr;
    if !palette.is_null() {
        *palette = info.palette.as_mut_ptr();
    }
    if !num_palette.is_null() {
        *num_palette = info.palette.len() as c_int;
    }
    PNG_INFO_PLTE
}

#[no_mangle]
pub unsafe extern "C" fn png_set_PLTE(
    png_ptr: *mut PngStruct,
    info_ptr: *mut PngInfo,
    palette: *const PngColor,
    num_palette: c_int,
) {
    if png_ptr.is_null() || info_ptr.is_null() || palette.is_null() || !(1..=256).contains(&num_palette) {
        raise_error(png_ptr, b"invalid arguments to png_set_PLTE\0");
    }
    let slice = core::slice::from_raw_parts(palette, num_palette as usize);
    (*png_ptr).palette = slice.to_vec();
    (*info_ptr).palette = slice.to_vec();
    (*info_ptr).valid_flags |= PNG_INFO_PLTE;
}

#[no_mangle]
pub unsafe extern "C" fn png_get_tRNS(
    _png_ptr: *const PngStruct,
    info_ptr: *mut PngInfo,
    trans_alpha: *mut *mut u8,
    num_trans: *mut c_int,
    trans_color: *mut *mut PngColor16,
) -> u32 {
    if info_ptr.is_null() || ((*info_ptr).valid_flags & PNG_INFO_TRNS) == 0 {
        return 0;
    }
    let info = &mut *info_ptr;
    if !trans_alpha.is_null() && !info.trns_alpha.is_empty() {
        *trans_alpha = info.trns_alpha.as_mut_ptr();
    }
    if !num_trans.is_null() {
        *num_trans = if !info.trns_alpha.is_empty() {
            info.trns_alpha.len() as c_int
        } else {
            1
        };
    }
    if !trans_color.is_null() && info.has_trns_color {
        *trans_color = &mut info.trns_color;
    }
    PNG_INFO_TRNS
}

#[no_mangle]
pub unsafe extern "C" fn png_set_tRNS(
    png_ptr: *mut PngStruct,
    info_ptr: *mut PngInfo,
    trans_alpha: *const u8,
    num_trans: c_int,
    trans_color: *const PngColor16,
) {
    if png_ptr.is_null() || info_ptr.is_null() {
        raise_error(png_ptr, b"NULL pointer in png_set_tRNS\0");
    }
    if !trans_alpha.is_null() && num_trans > 0 && num_trans <= 256 {
        let s = core::slice::from_raw_parts(trans_alpha, num_trans as usize);
        (*png_ptr).trns_alpha = s.to_vec();
        (*info_ptr).trns_alpha = s.to_vec();
    }
    if !trans_color.is_null() {
        let tc = *trans_color;
        (*png_ptr).trns_color = Some(tc);
        (*info_ptr).trns_color = tc;
        (*info_ptr).has_trns_color = true;
    }
    (*png_ptr).has_trns = true;
    (*info_ptr).valid_flags |= PNG_INFO_TRNS;
}

#[no_mangle]
pub unsafe extern "C" fn png_get_valid(_png_ptr: *const PngStruct, info_ptr: *const PngInfo, flag: u32) -> u32 {
    if info_ptr.is_null() {
        0
    } else {
        (*info_ptr).valid_flags & flag
    }
}

#[no_mangle]
pub unsafe extern "C" fn png_get_image_width(_png_ptr: *const PngStruct, info_ptr: *const PngInfo) -> u32 {
    if info_ptr.is_null() {
        0
    } else {
        (*info_ptr).ihdr.map_or(0, |h| h.width)
    }
}

#[no_mangle]
pub unsafe extern "C" fn png_get_image_height(_png_ptr: *const PngStruct, info_ptr: *const PngInfo) -> u32 {
    if info_ptr.is_null() {
        0
    } else {
        (*info_ptr).ihdr.map_or(0, |h| h.height)
    }
}

#[no_mangle]
pub unsafe extern "C" fn png_get_bit_depth(_png_ptr: *const PngStruct, info_ptr: *const PngInfo) -> u8 {
    if info_ptr.is_null() {
        0
    } else if (*info_ptr).updated_depth != 0 {
        (*info_ptr).updated_depth
    } else {
        (*info_ptr).ihdr.map_or(0, |h| h.bit_depth)
    }
}

#[no_mangle]
pub unsafe extern "C" fn png_get_color_type(_png_ptr: *const PngStruct, info_ptr: *const PngInfo) -> u8 {
    if info_ptr.is_null() {
        0
    } else if (*info_ptr).updated_channels != 0 {
        (*info_ptr).updated_color
    } else {
        (*info_ptr).ihdr.map_or(0, |h| h.color_type)
    }
}

#[no_mangle]
pub unsafe extern "C" fn png_get_filter_type(_png_ptr: *const PngStruct, info_ptr: *const PngInfo) -> u8 {
    if info_ptr.is_null() {
        0
    } else {
        (*info_ptr).ihdr.map_or(0, |h| h.filter)
    }
}

#[no_mangle]
pub unsafe extern "C" fn png_get_interlace_type(_png_ptr: *const PngStruct, info_ptr: *const PngInfo) -> u8 {
    if info_ptr.is_null() {
        0
    } else {
        (*info_ptr).ihdr.map_or(0, |h| h.interlace)
    }
}

#[no_mangle]
pub unsafe extern "C" fn png_get_compression_type(_png_ptr: *const PngStruct, info_ptr: *const PngInfo) -> u8 {
    if info_ptr.is_null() {
        0
    } else {
        (*info_ptr).ihdr.map_or(0, |h| h.compression)
    }
}

#[no_mangle]
pub unsafe extern "C" fn png_get_rowbytes(_png_ptr: *const PngStruct, info_ptr: *const PngInfo) -> usize {
    if info_ptr.is_null() {
        0
    } else if (*info_ptr).updated_rowbytes != 0 {
        (*info_ptr).updated_rowbytes
    } else {
        (*info_ptr).ihdr.map_or(0, |h| h.raw_rowbytes())
    }
}

#[no_mangle]
pub unsafe extern "C" fn png_get_channels(_png_ptr: *const PngStruct, info_ptr: *const PngInfo) -> u8 {
    if info_ptr.is_null() {
        0
    } else if (*info_ptr).updated_channels != 0 {
        (*info_ptr).updated_channels
    } else {
        (*info_ptr).ihdr.map_or(0, |h| channels_for_color(h.color_type))
    }
}

#[no_mangle]
pub unsafe extern "C" fn png_set_expand(png_ptr: *mut PngStruct) {
    if !png_ptr.is_null() {
        (*png_ptr).transforms.expand_subbyte = true;
        (*png_ptr).transforms.palette_to_rgb = true;
        (*png_ptr).transforms.trns_to_alpha = true;
    }
}

#[no_mangle]
pub unsafe extern "C" fn png_set_expand_gray_1_2_4_to_8(png_ptr: *mut PngStruct) {
    if !png_ptr.is_null() {
        (*png_ptr).transforms.expand_subbyte = true;
    }
}

#[no_mangle]
pub unsafe extern "C" fn png_set_packing(png_ptr: *mut PngStruct) {
    if !png_ptr.is_null() {
        (*png_ptr).transforms.packing_bytes = true;
    }
}

#[no_mangle]
pub unsafe extern "C" fn png_set_palette_to_rgb(png_ptr: *mut PngStruct) {
    if !png_ptr.is_null() {
        (*png_ptr).transforms.palette_to_rgb = true;
    }
}

#[no_mangle]
pub unsafe extern "C" fn png_set_tRNS_to_alpha(png_ptr: *mut PngStruct) {
    if !png_ptr.is_null() {
        (*png_ptr).transforms.trns_to_alpha = true;
        (*png_ptr).transforms.palette_to_rgb = true;
        (*png_ptr).transforms.expand_subbyte = true;
    }
}

#[no_mangle]
pub unsafe extern "C" fn png_set_gray_to_rgb(png_ptr: *mut PngStruct) {
    if !png_ptr.is_null() {
        (*png_ptr).transforms.gray_to_rgb = true;
        (*png_ptr).transforms.expand_subbyte = true;
    }
}

#[no_mangle]
pub unsafe extern "C" fn png_set_strip_16(png_ptr: *mut PngStruct) {
    if !png_ptr.is_null() {
        (*png_ptr).transforms.strip_16 = true;
    }
}

#[no_mangle]
pub unsafe extern "C" fn png_set_scale_16(png_ptr: *mut PngStruct) {
    if !png_ptr.is_null() {
        (*png_ptr).transforms.strip_16 = true;
    }
}

#[no_mangle]
pub unsafe extern "C" fn png_set_strip_alpha(png_ptr: *mut PngStruct) {
    if !png_ptr.is_null() {
        (*png_ptr).transforms.strip_alpha = true;
    }
}

#[no_mangle]
pub unsafe extern "C" fn png_set_bgr(png_ptr: *mut PngStruct) {
    if !png_ptr.is_null() {
        (*png_ptr).transforms.bgr = true;
    }
}

#[no_mangle]
pub unsafe extern "C" fn png_set_filler(png_ptr: *mut PngStruct, filler: u32, flags: c_int) {
    if !png_ptr.is_null() {
        (*png_ptr).transforms.filler = Some((filler as u16, flags != 0, false));
    }
}

#[no_mangle]
pub unsafe extern "C" fn png_set_add_alpha(png_ptr: *mut PngStruct, filler: u32, flags: c_int) {
    if !png_ptr.is_null() {
        (*png_ptr).transforms.filler = Some((filler as u16, flags != 0, true));
    }
}

#[no_mangle]
pub unsafe extern "C" fn png_set_interlace_handling(png_ptr: *mut PngStruct) -> c_int {
    if png_ptr.is_null() {
        return 1;
    }
    match (*png_ptr).ihdr {
        Some(h) if h.interlace == INTERLACE_ADAM7 => 7,
        _ => 1,
    }
}

#[no_mangle]
pub unsafe extern "C" fn png_set_filter(png_ptr: *mut PngStruct, _method: c_int, filters: c_int) {
    if !png_ptr.is_null() {
        (*png_ptr).filter_mask = filters as u32;
    }
}

#[no_mangle]
pub unsafe extern "C" fn png_set_compression_level(png_ptr: *mut PngStruct, level: c_int) {
    if !png_ptr.is_null() {
        (*png_ptr).compression_level = level;
    }
}

#[no_mangle]
pub unsafe extern "C" fn png_read_row(png_ptr: *mut PngStruct, row: *mut u8, display_row: *mut u8) {
    if png_ptr.is_null() {
        return;
    }
    let png = &mut *png_ptr;
    png.ensure_decoded();
    let h = png.decoded_rows.len();
    if h == 0 {
        raise_error(png_ptr, b"PNG image has 0 decoded rows\0");
    }
    let idx = png.read_row_cursor % h;
    png.read_row_cursor += 1;
    let src = &png.decoded_rows[idx];
    if !row.is_null() {
        ptr::copy_nonoverlapping(src.as_ptr(), row, src.len());
    }
    if !display_row.is_null() {
        ptr::copy_nonoverlapping(src.as_ptr(), display_row, src.len());
    }
}

#[no_mangle]
pub unsafe extern "C" fn png_read_rows(
    png_ptr: *mut PngStruct,
    row: *mut *mut u8,
    display_row: *mut *mut u8,
    num_rows: u32,
) {
    for i in 0..(num_rows as usize) {
        let r = if row.is_null() { ptr::null_mut() } else { *row.add(i) };
        let d = if display_row.is_null() { ptr::null_mut() } else { *display_row.add(i) };
        png_read_row(png_ptr, r, d);
    }
}

#[no_mangle]
pub unsafe extern "C" fn png_read_image(png_ptr: *mut PngStruct, image: *mut *mut u8) {
    if png_ptr.is_null() || image.is_null() {
        raise_error(png_ptr, b"NULL pointer in png_read_image\0");
    }
    let png = &mut *png_ptr;
    png.ensure_decoded();
    for (y, src) in png.decoded_rows.iter().enumerate() {
        let dst = *image.add(y);
        if dst.is_null() {
            raise_error(png_ptr, b"NULL row pointer in png_read_image\0");
        }
        ptr::copy_nonoverlapping(src.as_ptr(), dst, src.len());
    }
    png.read_row_cursor = png.decoded_rows.len();
}

#[no_mangle]
pub unsafe extern "C" fn png_read_end(png_ptr: *mut PngStruct, _info_ptr: *mut PngInfo) {
    if png_ptr.is_null() {
        return;
    }
    let png = &mut *png_ptr;
    while !png.saw_iend {
        let (ctype, data) = png.read_chunk();
        if &ctype == b"IEND" {
            if !data.is_empty() {
                raise_error(png_ptr, b"non-empty PNG IEND chunk\0");
            }
            png.saw_iend = true;
        }
    }
}

#[no_mangle]
pub unsafe extern "C" fn png_get_rows(_png_ptr: *const PngStruct, info_ptr: *const PngInfo) -> *mut *mut u8 {
    if info_ptr.is_null() {
        return ptr::null_mut();
    }
    if !(*info_ptr).external_rows.is_null() {
        (*info_ptr).external_rows
    } else if !(*info_ptr).managed_rows.is_empty() {
        (*info_ptr).managed_rows.as_ptr() as *mut *mut u8
    } else {
        ptr::null_mut()
    }
}

#[no_mangle]
pub unsafe extern "C" fn png_set_rows(_png_ptr: *const PngStruct, info_ptr: *mut PngInfo, row_pointers: *mut *mut u8) {
    if !info_ptr.is_null() {
        (*info_ptr).free_managed_rows();
        (*info_ptr).external_rows = row_pointers;
        (*info_ptr).valid_flags |= PNG_INFO_IDAT;
    }
}

#[no_mangle]
pub unsafe extern "C" fn png_read_png(
    png_ptr: *mut PngStruct,
    info_ptr: *mut PngInfo,
    transforms: c_int,
    _params: *mut c_void,
) {
    if png_ptr.is_null() || info_ptr.is_null() {
        raise_error(png_ptr, b"NULL pointer in png_read_png\0");
    }
    png_read_info(png_ptr, info_ptr);
    if (transforms & (PNG_TRANSFORM_STRIP_16 | PNG_TRANSFORM_SCALE_16)) != 0 {
        png_set_strip_16(png_ptr);
    }
    if (transforms & PNG_TRANSFORM_STRIP_ALPHA) != 0 {
        png_set_strip_alpha(png_ptr);
    }
    if (transforms & PNG_TRANSFORM_PACKING) != 0 {
        png_set_packing(png_ptr);
    }
    if (transforms & PNG_TRANSFORM_EXPAND) != 0 {
        png_set_expand(png_ptr);
    }
    if (transforms & PNG_TRANSFORM_BGR) != 0 {
        png_set_bgr(png_ptr);
    }
    if (transforms & PNG_TRANSFORM_GRAY_TO_RGB) != 0 {
        png_set_gray_to_rgb(png_ptr);
    }
    png_read_update_info(png_ptr, info_ptr);

    let h = png_get_image_height(png_ptr, info_ptr) as usize;
    let rb = png_get_rowbytes(png_ptr, info_ptr);
    let info = &mut *info_ptr;
    info.free_managed_rows();
    info.managed_rows = Vec::with_capacity(h);
    info.owns_managed_rows = true;
    for _ in 0..h {
        let p = malloc(rb.max(1)) as *mut u8;
        if p.is_null() {
            raise_error(png_ptr, b"out of memory in png_read_png\0");
        }
        info.managed_rows.push(p);
    }
    png_read_image(png_ptr, info.managed_rows.as_mut_ptr());
    png_read_end(png_ptr, info_ptr);
    (*info_ptr).valid_flags |= PNG_INFO_IDAT;
}

#[no_mangle]
pub unsafe extern "C" fn png_write_row(png_ptr: *mut PngStruct, row: *const u8) {
    if png_ptr.is_null() || row.is_null() {
        raise_error(png_ptr, b"NULL pointer in png_write_row\0");
    }
    let png = &mut *png_ptr;
    let Some(ihdr) = png.ihdr else {
        raise_error(png_ptr, b"png_write_row called before png_write_info\0");
    };
    let rb = ihdr.raw_rowbytes();
    let slice = core::slice::from_raw_parts(row, rb);
    png.written_rows.push(slice.to_vec());
}

#[no_mangle]
pub unsafe extern "C" fn png_write_rows(png_ptr: *mut PngStruct, row: *mut *mut u8, num_rows: u32) {
    if row.is_null() {
        raise_error(png_ptr, b"NULL row array in png_write_rows\0");
    }
    for i in 0..(num_rows as usize) {
        png_write_row(png_ptr, *row.add(i));
    }
}

#[no_mangle]
pub unsafe extern "C" fn png_write_image(png_ptr: *mut PngStruct, image: *mut *mut u8) {
    if png_ptr.is_null() || image.is_null() {
        raise_error(png_ptr, b"NULL pointer in png_write_image\0");
    }
    let Some(ihdr) = (*png_ptr).ihdr else {
        raise_error(png_ptr, b"png_write_image called before png_write_info\0");
    };
    png_write_rows(png_ptr, image, ihdr.height);
}

#[no_mangle]
pub unsafe extern "C" fn png_write_flush(png_ptr: *mut PngStruct) {
    if !png_ptr.is_null() {
        if let Some(fl) = (*png_ptr).flush_fn {
            fl(png_ptr);
        }
    }
}

#[no_mangle]
pub unsafe extern "C" fn png_write_end(png_ptr: *mut PngStruct, _info_ptr: *mut PngInfo) {
    if png_ptr.is_null() {
        return;
    }
    let png = &mut *png_ptr;
    let Some(ihdr) = png.ihdr else {
        raise_error(png_ptr, b"png_write_end called before png_write_info\0");
    };
    if png.written_rows.len() != (ihdr.height as usize) {
        raise_error(png_ptr, b"png_write_end called with incomplete row count\0");
    }
    let refs: Vec<&[u8]> = png.written_rows.iter().map(Vec::as_slice).collect();
    let filtered = match encode_raw_rows(&ihdr, &refs, png.filter_mask) {
        Ok(b) => b,
        Err(why) => raise_str_error(png_ptr, why),
    };
    let compressed = match zlib_compress(&filtered, png.compression_level) {
        Ok(c) => c,
        Err(why) => raise_str_error(png_ptr, why),
    };
    for idat_piece in compressed.chunks(32 * 1024) {
        png.write_chunk(b"IDAT", idat_piece);
    }
    png.write_chunk(b"IEND", &[]);
    if let Some(fl) = png.flush_fn {
        fl(png_ptr);
    }
}

#[no_mangle]
pub unsafe extern "C" fn png_write_png(
    png_ptr: *mut PngStruct,
    info_ptr: *mut PngInfo,
    _transforms: c_int,
    _params: *mut c_void,
) {
    if png_ptr.is_null() || info_ptr.is_null() {
        raise_error(png_ptr, b"NULL pointer in png_write_png\0");
    }
    let rows = png_get_rows(png_ptr, info_ptr);
    if rows.is_null() {
        raise_error(png_ptr, b"png_write_png called without png_set_rows\0");
    }
    png_write_info(png_ptr, info_ptr);
    png_write_image(png_ptr, rows);
    png_write_end(png_ptr, info_ptr);
}

#[no_mangle]
pub unsafe extern "C" fn png_malloc(png_ptr: *const PngStruct, size: usize) -> *mut c_void {
    let p = malloc(size.max(1));
    if p.is_null() {
        raise_error(png_ptr, b"out of memory in png_malloc\0");
    }
    p
}

#[no_mangle]
pub unsafe extern "C" fn png_calloc(png_ptr: *const PngStruct, size: usize) -> *mut c_void {
    let p = calloc(1, size.max(1));
    if p.is_null() {
        raise_error(png_ptr, b"out of memory in png_calloc\0");
    }
    p
}

#[no_mangle]
pub unsafe extern "C" fn png_free(_png_ptr: *const PngStruct, ptr_in: *mut c_void) {
    if !ptr_in.is_null() {
        free(ptr_in);
    }
}
