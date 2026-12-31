#![cfg_attr(target_os = "none", no_std)]
#![allow(non_snake_case, non_camel_case_types)]
//! First-party `#![no_std]` + `alloc` Rust implementation of the `libwebp` 1.4.0 C ABI
//! (`ports/libwebp/`, `libwebp.a`, `<webp/decode.h>`, `<webp/encode.h>`) for MIND Core ports (`650-DEV-0010`).

extern crate alloc;

pub mod vp8;
pub mod vp8l;

use alloc::vec;
use alloc::vec::Vec;
use core::ffi::{c_float, c_int, c_void};
use core::ptr;
use vp8::{decode_vp8_argb, encode_vp8_lossy_riff, probe_vp8_header};
use vp8l::{decode_vp8l_argb, decode_vp8l_headless_stream, encode_vp8l_riff, probe_vp8l_header, Vp8lError};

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

pub const VP8_STATUS_OK: c_int = 0;
pub const VP8_STATUS_OUT_OF_MEMORY: c_int = 1;
pub const VP8_STATUS_INVALID_PARAM: c_int = 2;
pub const VP8_STATUS_BITSTREAM_ERROR: c_int = 3;
pub const VP8_STATUS_UNSUPPORTED_FEATURE: c_int = 4;
pub const VP8_STATUS_NOT_ENOUGH_DATA: c_int = 7;

const WEBP_VERSION_HEX: c_int = 0x010400; // 1.4.0

#[repr(C)]
pub struct WebPBitstreamFeatures {
    pub width: c_int,
    pub height: c_int,
    pub has_alpha: c_int,
    pub has_animation: c_int,
    pub format: c_int, // 0 = mixed/extended, 1 = lossy (VP8), 2 = lossless (VP8L)
    pub pad: [u32; 5],
}

#[derive(Clone, Copy)]
enum PixelFmt {
    Rgba,
    Argb,
    Bgra,
    Rgb,
    Bgr,
}

impl PixelFmt {
    fn bpp(self) -> usize {
        match self {
            Self::Rgba | Self::Argb | Self::Bgra => 4,
            Self::Rgb | Self::Bgr => 3,
        }
    }
}

struct ParsedRiff<'a> {
    width: usize,
    height: usize,
    has_alpha: bool,
    has_anim: bool,
    format: c_int,
    alph_chunk: Option<&'a [u8]>,
    vp8_chunk: Option<&'a [u8]>,
    vp8l_chunk: Option<&'a [u8]>,
}

fn parse_webp_container(data: &[u8]) -> Result<ParsedRiff<'_>, c_int> {
    if data.len() < 16 {
        return Err(VP8_STATUS_NOT_ENOUGH_DATA);
    }
    if &data[0..4] != b"RIFF" || &data[8..12] != b"WEBP" {
        return Err(VP8_STATUS_BITSTREAM_ERROR);
    }
    let riff_size = u32::from_le_bytes([data[4], data[5], data[6], data[7]]) as usize;
    let end = (8usize.saturating_add(riff_size)).min(data.len());
    if end < 12 {
        return Err(VP8_STATUS_NOT_ENOUGH_DATA);
    }

    let mut pos = 12usize;
    let mut vp8x_dims: Option<(usize, usize, bool, bool)> = None;
    let mut alph_chunk: Option<&[u8]> = None;
    let mut vp8_chunk: Option<&[u8]> = None;
    let mut vp8l_chunk: Option<&[u8]> = None;

    while pos + 8 <= end {
        let tag = &data[pos..pos + 4];
        let clen = u32::from_le_bytes([data[pos + 4], data[pos + 5], data[pos + 6], data[pos + 7]]) as usize;
        pos += 8;
        if pos + clen > data.len() {
            return Err(VP8_STATUS_NOT_ENOUGH_DATA);
        }
        let chunk = &data[pos..pos + clen];
        pos += clen + (clen & 1);

        match tag {
            b"VP8X" => {
                if chunk.len() < 10 {
                    return Err(VP8_STATUS_BITSTREAM_ERROR);
                }
                let flags = chunk[0];
                let has_anim = (flags & 0x02) != 0;
                let has_alpha = (flags & 0x10) != 0;
                let w = (u32::from(chunk[4]) | (u32::from(chunk[5]) << 8) | (u32::from(chunk[6]) << 16)) as usize + 1;
                let h = (u32::from(chunk[7]) | (u32::from(chunk[8]) << 8) | (u32::from(chunk[9]) << 16)) as usize + 1;
                vp8x_dims = Some((w, h, has_alpha, has_anim));
            }
            b"ALPH" => {
                alph_chunk = Some(chunk);
            }
            b"VP8 " if vp8_chunk.is_none() && vp8l_chunk.is_none() => {
                vp8_chunk = Some(chunk);
            }
            b"VP8L" if vp8_chunk.is_none() && vp8l_chunk.is_none() => {
                vp8l_chunk = Some(chunk);
            }
            _ => {}
        }
    }

    if let Some((_, _, _, true)) = vp8x_dims {
        return Err(VP8_STATUS_UNSUPPORTED_FEATURE);
    }

    if let Some(vp8l) = vp8l_chunk {
        let (w, h, alpha) = probe_vp8l_header(vp8l).map_err(map_vp8l_err)?;
        if let Some((xw, xh, _, _)) = vp8x_dims {
            if xw != w || xh != h {
                return Err(VP8_STATUS_BITSTREAM_ERROR);
            }
        }
        return Ok(ParsedRiff {
            width: w,
            height: h,
            has_alpha: alpha || vp8x_dims.is_some_and(|d| d.2),
            has_anim: false,
            format: 2,
            alph_chunk,
            vp8_chunk: None,
            vp8l_chunk: Some(vp8l),
        });
    }

    if let Some(vp8) = vp8_chunk {
        let (w, h) = probe_vp8_header(vp8).map_err(map_vp8l_err)?;
        if let Some((xw, xh, _, _)) = vp8x_dims {
            if xw != w || xh != h {
                return Err(VP8_STATUS_BITSTREAM_ERROR);
            }
        }
        let has_alpha = vp8x_dims.is_some_and(|d| d.2) || alph_chunk.is_some();
        return Ok(ParsedRiff {
            width: w,
            height: h,
            has_alpha,
            has_anim: false,
            format: if alph_chunk.is_some() { 0 } else { 1 },
            alph_chunk,
            vp8_chunk: Some(vp8),
            vp8l_chunk: None,
        });
    }

    Err(VP8_STATUS_BITSTREAM_ERROR)
}

fn map_vp8l_err(e: Vp8lError) -> c_int {
    match e {
        Vp8lError::NotEnoughData => VP8_STATUS_NOT_ENOUGH_DATA,
        Vp8lError::Bitstream(_) => VP8_STATUS_BITSTREAM_ERROR,
        Vp8lError::Unsupported(_) => VP8_STATUS_UNSUPPORTED_FEATURE,
    }
}

fn apply_alph_chunk(alph: &[u8], width: usize, height: usize, argb: &mut [u32]) -> Result<(), c_int> {
    if alph.is_empty() {
        return Err(VP8_STATUS_BITSTREAM_ERROR);
    }
    let hdr = alph[0];
    let comp = hdr & 0x03;
    let filt = (hdr >> 2) & 0x03;
    let raw = &alph[1..];
    let total = width * height;

    let mut alpha_plane = match comp {
        0 => {
            if raw.len() < total {
                return Err(VP8_STATUS_NOT_ENOUGH_DATA);
            }
            raw[..total].to_vec()
        }
        1 => {
            let green_img = decode_vp8l_headless_stream(raw, width, height).map_err(map_vp8l_err)?;
            green_img.into_iter().map(|p| ((p >> 8) & 0xFF) as u8).collect()
        }
        _ => return Err(VP8_STATUS_BITSTREAM_ERROR),
    };

    // Unfilter ALPH plane (0 = None, 1 = Horizontal, 2 = Vertical, 3 = Gradient).
    match filt {
        0 => {}
        1 => {
            for x in 1..width {
                alpha_plane[x] = alpha_plane[x].wrapping_add(alpha_plane[x - 1]);
            }
            for y in 1..height {
                let r = y * width;
                alpha_plane[r] = alpha_plane[r].wrapping_add(alpha_plane[r - width]);
                for x in 1..width {
                    alpha_plane[r + x] = alpha_plane[r + x].wrapping_add(alpha_plane[r + x - 1]);
                }
            }
        }
        2 => {
            for x in 1..width {
                alpha_plane[x] = alpha_plane[x].wrapping_add(alpha_plane[x - 1]);
            }
            for y in 1..height {
                let r = y * width;
                for x in 0..width {
                    alpha_plane[r + x] = alpha_plane[r + x].wrapping_add(alpha_plane[r - width + x]);
                }
            }
        }
        3 => {
            for x in 1..width {
                alpha_plane[x] = alpha_plane[x].wrapping_add(alpha_plane[x - 1]);
            }
            for y in 1..height {
                let r = y * width;
                alpha_plane[r] = alpha_plane[r].wrapping_add(alpha_plane[r - width]);
                for x in 1..width {
                    let a = i32::from(alpha_plane[r + x - 1]);
                    let b = i32::from(alpha_plane[r - width + x]);
                    let c = i32::from(alpha_plane[r - width + x - 1]);
                    let g = (a + b - c).clamp(0, 255) as u8;
                    alpha_plane[r + x] = alpha_plane[r + x].wrapping_add(g);
                }
            }
        }
        _ => return Err(VP8_STATUS_BITSTREAM_ERROR),
    }

    for (px, a) in argb.iter_mut().zip(alpha_plane.into_iter()) {
        *px = (*px & 0x00FF_FFFF) | (u32::from(a) << 24);
    }
    Ok(())
}

fn decode_webp_argb_vec(data: &[u8]) -> Result<(usize, usize, Vec<u32>), c_int> {
    let parsed = parse_webp_container(data)?;
    if let Some(vp8l) = parsed.vp8l_chunk {
        let (w, h, _, argb) = decode_vp8l_argb(vp8l).map_err(map_vp8l_err)?;
        return Ok((w, h, argb));
    }
    if let Some(vp8) = parsed.vp8_chunk {
        let (w, h, mut argb) = decode_vp8_argb(vp8).map_err(map_vp8l_err)?;
        if let Some(alph) = parsed.alph_chunk {
            apply_alph_chunk(alph, w, h, &mut argb)?;
        }
        return Ok((w, h, argb));
    }
    Err(VP8_STATUS_BITSTREAM_ERROR)
}

fn write_formatted_rows(argb: &[u32], width: usize, height: usize, fmt: PixelFmt, dst: &mut [u8], stride: usize) {
    let bpp = fmt.bpp();
    for y in 0..height {
        let row = &mut dst[y * stride..y * stride + width * bpp];
        for x in 0..width {
            let p = argb[y * width + x];
            let a = ((p >> 24) & 0xFF) as u8;
            let r = ((p >> 16) & 0xFF) as u8;
            let g = ((p >> 8) & 0xFF) as u8;
            let b = (p & 0xFF) as u8;
            let cell = &mut row[x * bpp..(x + 1) * bpp];
            match fmt {
                PixelFmt::Rgba => {
                    cell[0] = r;
                    cell[1] = g;
                    cell[2] = b;
                    cell[3] = a;
                }
                PixelFmt::Argb => {
                    cell[0] = a;
                    cell[1] = r;
                    cell[2] = g;
                    cell[3] = b;
                }
                PixelFmt::Bgra => {
                    cell[0] = b;
                    cell[1] = g;
                    cell[2] = r;
                    cell[3] = a;
                }
                PixelFmt::Rgb => {
                    cell[0] = r;
                    cell[1] = g;
                    cell[2] = b;
                }
                PixelFmt::Bgr => {
                    cell[0] = b;
                    cell[1] = g;
                    cell[2] = r;
                }
            }
        }
    }
}

#[no_mangle]
pub extern "C" fn WebPGetDecoderVersion() -> c_int {
    WEBP_VERSION_HEX
}

#[no_mangle]
pub extern "C" fn WebPGetEncoderVersion() -> c_int {
    WEBP_VERSION_HEX
}

#[no_mangle]
pub unsafe extern "C" fn WebPFree(ptr: *mut c_void) {
    if !ptr.is_null() {
        free(ptr);
    }
}

#[no_mangle]
pub unsafe extern "C" fn WebPGetInfo(
    data: *const u8,
    data_size: usize,
    width: *mut c_int,
    height: *mut c_int,
) -> c_int {
    if data.is_null() || data_size < 16 {
        return 0;
    }
    let slice = core::slice::from_raw_parts(data, data_size);
    let Ok(parsed) = parse_webp_container(slice) else {
        return 0;
    };
    if !width.is_null() {
        *width = parsed.width as c_int;
    }
    if !height.is_null() {
        *height = parsed.height as c_int;
    }
    1
}

#[no_mangle]
pub unsafe extern "C" fn WebPGetFeaturesInternal(
    data: *const u8,
    data_size: usize,
    features: *mut WebPBitstreamFeatures,
    version: c_int,
) -> c_int {
    if (version >> 8) != (0x0209 >> 8) {
        return VP8_STATUS_INVALID_PARAM;
    }
    if data.is_null() || features.is_null() {
        return VP8_STATUS_INVALID_PARAM;
    }
    ptr::write_bytes(features, 0, 1);
    let slice = core::slice::from_raw_parts(data, data_size);
    match parse_webp_container(slice) {
        Ok(parsed) => {
            (*features).width = parsed.width as c_int;
            (*features).height = parsed.height as c_int;
            (*features).has_alpha = c_int::from(parsed.has_alpha);
            (*features).has_animation = c_int::from(parsed.has_anim);
            (*features).format = parsed.format;
            VP8_STATUS_OK
        }
        Err(code) => code,
    }
}

unsafe fn decode_alloc(
    data: *const u8,
    data_size: usize,
    width_out: *mut c_int,
    height_out: *mut c_int,
    fmt: PixelFmt,
) -> *mut u8 {
    if data.is_null() || data_size < 16 {
        return ptr::null_mut();
    }
    let slice = core::slice::from_raw_parts(data, data_size);
    let Ok((w, h, argb)) = decode_webp_argb_vec(slice) else {
        return ptr::null_mut();
    };
    let bpp = fmt.bpp();
    let Some(total_bytes) = w.checked_mul(h).and_then(|px| px.checked_mul(bpp)) else {
        return ptr::null_mut();
    };
    let buf = malloc(total_bytes.max(1)) as *mut u8;
    if buf.is_null() {
        return ptr::null_mut();
    }
    let dst = core::slice::from_raw_parts_mut(buf, total_bytes);
    write_formatted_rows(&argb, w, h, fmt, dst, w * bpp);
    if !width_out.is_null() {
        *width_out = w as c_int;
    }
    if !height_out.is_null() {
        *height_out = h as c_int;
    }
    buf
}

unsafe fn decode_into(
    data: *const u8,
    data_size: usize,
    output_buffer: *mut u8,
    output_buffer_size: usize,
    output_stride: c_int,
    fmt: PixelFmt,
) -> *mut u8 {
    if data.is_null() || output_buffer.is_null() || output_stride <= 0 {
        return ptr::null_mut();
    }
    let slice = core::slice::from_raw_parts(data, data_size);
    let Ok((w, h, argb)) = decode_webp_argb_vec(slice) else {
        return ptr::null_mut();
    };
    let stride = output_stride as usize;
    let row_min = w * fmt.bpp();
    if stride < row_min {
        return ptr::null_mut();
    }
    let needed = (h - 1) * stride + row_min;
    if output_buffer_size < needed {
        return ptr::null_mut();
    }
    let dst = core::slice::from_raw_parts_mut(output_buffer, output_buffer_size);
    write_formatted_rows(&argb, w, h, fmt, dst, stride);
    output_buffer
}

#[no_mangle]
pub unsafe extern "C" fn WebPDecodeRGBA(d: *const u8, sz: usize, w: *mut c_int, h: *mut c_int) -> *mut u8 {
    decode_alloc(d, sz, w, h, PixelFmt::Rgba)
}
#[no_mangle]
pub unsafe extern "C" fn WebPDecodeARGB(d: *const u8, sz: usize, w: *mut c_int, h: *mut c_int) -> *mut u8 {
    decode_alloc(d, sz, w, h, PixelFmt::Argb)
}
#[no_mangle]
pub unsafe extern "C" fn WebPDecodeBGRA(d: *const u8, sz: usize, w: *mut c_int, h: *mut c_int) -> *mut u8 {
    decode_alloc(d, sz, w, h, PixelFmt::Bgra)
}
#[no_mangle]
pub unsafe extern "C" fn WebPDecodeRGB(d: *const u8, sz: usize, w: *mut c_int, h: *mut c_int) -> *mut u8 {
    decode_alloc(d, sz, w, h, PixelFmt::Rgb)
}
#[no_mangle]
pub unsafe extern "C" fn WebPDecodeBGR(d: *const u8, sz: usize, w: *mut c_int, h: *mut c_int) -> *mut u8 {
    decode_alloc(d, sz, w, h, PixelFmt::Bgr)
}

#[no_mangle]
pub unsafe extern "C" fn WebPDecodeRGBAInto(d: *const u8, sz: usize, o: *mut u8, osz: usize, st: c_int) -> *mut u8 {
    decode_into(d, sz, o, osz, st, PixelFmt::Rgba)
}
#[no_mangle]
pub unsafe extern "C" fn WebPDecodeARGBInto(d: *const u8, sz: usize, o: *mut u8, osz: usize, st: c_int) -> *mut u8 {
    decode_into(d, sz, o, osz, st, PixelFmt::Argb)
}
#[no_mangle]
pub unsafe extern "C" fn WebPDecodeBGRAInto(d: *const u8, sz: usize, o: *mut u8, osz: usize, st: c_int) -> *mut u8 {
    decode_into(d, sz, o, osz, st, PixelFmt::Bgra)
}
#[no_mangle]
pub unsafe extern "C" fn WebPDecodeRGBInto(d: *const u8, sz: usize, o: *mut u8, osz: usize, st: c_int) -> *mut u8 {
    decode_into(d, sz, o, osz, st, PixelFmt::Rgb)
}
#[no_mangle]
pub unsafe extern "C" fn WebPDecodeBGRInto(d: *const u8, sz: usize, o: *mut u8, osz: usize, st: c_int) -> *mut u8 {
    decode_into(d, sz, o, osz, st, PixelFmt::Bgr)
}

unsafe fn read_input_to_argb(
    src: *const u8,
    width: c_int,
    height: c_int,
    stride: c_int,
    fmt: PixelFmt,
) -> Option<(usize, usize, bool, Vec<u32>)> {
    if src.is_null() || width <= 0 || height <= 0 || width > 16_383 || height > 16_383 {
        return None;
    }
    let w = width as usize;
    let h = height as usize;
    let bpp = fmt.bpp();
    if stride < (w * bpp) as c_int {
        return None;
    }
    let st = stride as usize;
    let mut argb = vec![0u32; w * h];
    let mut saw_non_opaque = false;

    for y in 0..h {
        let row = core::slice::from_raw_parts(src.add(y * st), w * bpp);
        for x in 0..w {
            let c = &row[x * bpp..(x + 1) * bpp];
            let (r, g, b, a) = match fmt {
                PixelFmt::Rgba => (c[0], c[1], c[2], c[3]),
                PixelFmt::Bgra => (c[2], c[1], c[0], c[3]),
                PixelFmt::Argb => (c[1], c[2], c[3], c[0]),
                PixelFmt::Rgb => (c[0], c[1], c[2], 0xFF),
                PixelFmt::Bgr => (c[2], c[1], c[0], 0xFF),
            };
            if a != 0xFF {
                saw_non_opaque = true;
            }
            argb[y * w + x] = (u32::from(a) << 24) | (u32::from(r) << 16) | (u32::from(g) << 8) | u32::from(b);
        }
    }
    Some((w, h, saw_non_opaque, argb))
}

unsafe fn encode_common(
    src: *const u8,
    width: c_int,
    height: c_int,
    stride: c_int,
    fmt: PixelFmt,
    lossless: bool,
    quality: c_float,
    output: *mut *mut u8,
) -> usize {
    if output.is_null() {
        return 0;
    }
    *output = ptr::null_mut();
    let Some((w, h, has_alpha, argb)) = read_input_to_argb(src, width, height, stride, fmt) else {
        return 0;
    };
    let encoded = if lossless {
        encode_vp8l_riff(w, h, has_alpha, &argb)
    } else {
        encode_vp8_lossy_riff(w, h, has_alpha, quality, &argb)
    };
    let Ok(bytes) = encoded else {
        return 0;
    };
    let buf = malloc(bytes.len().max(1)) as *mut u8;
    if buf.is_null() {
        return 0;
    }
    ptr::copy_nonoverlapping(bytes.as_ptr(), buf, bytes.len());
    *output = buf;
    bytes.len()
}

#[no_mangle]
pub unsafe extern "C" fn WebPEncodeRGB(
    rgb: *const u8,
    w: c_int,
    h: c_int,
    st: c_int,
    q: c_float,
    out: *mut *mut u8,
) -> usize {
    encode_common(rgb, w, h, st, PixelFmt::Rgb, false, q, out)
}
#[no_mangle]
pub unsafe extern "C" fn WebPEncodeBGR(
    bgr: *const u8,
    w: c_int,
    h: c_int,
    st: c_int,
    q: c_float,
    out: *mut *mut u8,
) -> usize {
    encode_common(bgr, w, h, st, PixelFmt::Bgr, false, q, out)
}
#[no_mangle]
pub unsafe extern "C" fn WebPEncodeRGBA(
    rgba: *const u8,
    w: c_int,
    h: c_int,
    st: c_int,
    q: c_float,
    out: *mut *mut u8,
) -> usize {
    encode_common(rgba, w, h, st, PixelFmt::Rgba, false, q, out)
}
#[no_mangle]
pub unsafe extern "C" fn WebPEncodeBGRA(
    bgra: *const u8,
    w: c_int,
    h: c_int,
    st: c_int,
    q: c_float,
    out: *mut *mut u8,
) -> usize {
    encode_common(bgra, w, h, st, PixelFmt::Bgra, false, q, out)
}

#[no_mangle]
pub unsafe extern "C" fn WebPEncodeLosslessRGB(
    rgb: *const u8,
    w: c_int,
    h: c_int,
    st: c_int,
    out: *mut *mut u8,
) -> usize {
    encode_common(rgb, w, h, st, PixelFmt::Rgb, true, 100.0, out)
}
#[no_mangle]
pub unsafe extern "C" fn WebPEncodeLosslessBGR(
    bgr: *const u8,
    w: c_int,
    h: c_int,
    st: c_int,
    out: *mut *mut u8,
) -> usize {
    encode_common(bgr, w, h, st, PixelFmt::Bgr, true, 100.0, out)
}
#[no_mangle]
pub unsafe extern "C" fn WebPEncodeLosslessRGBA(
    rgba: *const u8,
    w: c_int,
    h: c_int,
    st: c_int,
    out: *mut *mut u8,
) -> usize {
    encode_common(rgba, w, h, st, PixelFmt::Rgba, true, 100.0, out)
}
#[no_mangle]
pub unsafe extern "C" fn WebPEncodeLosslessBGRA(
    bgra: *const u8,
    w: c_int,
    h: c_int,
    st: c_int,
    out: *mut *mut u8,
) -> usize {
    encode_common(bgra, w, h, st, PixelFmt::Bgra, true, 100.0, out)
}
