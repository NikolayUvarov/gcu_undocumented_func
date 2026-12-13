#![cfg_attr(target_os = "none", no_std)]
#![allow(non_snake_case, non_camel_case_types)]
//! First-party `#![no_std]` + `alloc` Rust TrueType (`.ttf`/`.ttc`) & WOFF1 font engine implementing the
//! FreeType 2.13.3 C ABI (`ports/freetype/`, `libfreetype.a`, `<ft2build.h>`) for MIND Core ports (`650-DEV-0011`).

extern crate alloc;

pub mod raster;
pub mod sfnt;

use alloc::boxed::Box;
use alloc::vec::Vec;
use core::ffi::{c_char, c_int, c_long, c_schar, c_short, c_uchar, c_uint, c_ulong, c_ushort, c_void};
use core::ops::Bound::{Excluded, Unbounded};
use core::ptr;
use raster::{
    decompose_outline_steps, rasterize_outline, scale_glyph_outline, OutlineStep, CURVE_TAG_CONIC, CURVE_TAG_CUBIC,
    CURVE_TAG_ON,
};
use sfnt::{
    ParsedFont, FT_ERR_CANNOT_OPEN_RESOURCE, FT_ERR_INVALID_ARGUMENT, FT_ERR_INVALID_FACE_HANDLE,
    FT_ERR_INVALID_FILE_FORMAT, FT_ERR_INVALID_GLYPH_INDEX, FT_ERR_INVALID_HANDLE, FT_ERR_INVALID_LIBRARY_HANDLE,
    FT_ERR_INVALID_OUTLINE, FT_ERR_INVALID_PIXEL_SIZE, FT_ERR_INVALID_SLOT_HANDLE, FT_ERR_OK, FT_ERR_OUT_OF_MEMORY,
    FT_ERR_TABLE_MISSING, FT_ERR_UNKNOWN_FILE_FORMAT,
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

pub type FT_Bool = c_uchar;
pub type FT_FWord = c_short;
pub type FT_UFWord = c_ushort;
pub type FT_Char = c_schar;
pub type FT_Byte = c_uchar;
pub type FT_Bytes = *const FT_Byte;
pub type FT_Tag = u32;
pub type FT_String = c_char;
pub type FT_Short = c_short;
pub type FT_UShort = c_ushort;
pub type FT_Int = c_int;
pub type FT_UInt = c_uint;
pub type FT_Int32 = i32;
pub type FT_UInt32 = u32;
pub type FT_Long = c_long;
pub type FT_ULong = c_ulong;
pub type FT_F26Dot6 = c_long;
pub type FT_Fixed = c_long;
pub type FT_Pos = c_long;
pub type FT_Error = c_int;

pub const FREETYPE_MAJOR: FT_Int = 2;
pub const FREETYPE_MINOR: FT_Int = 13;
pub const FREETYPE_PATCH: FT_Int = 3;

pub const FT_PIXEL_MODE_NONE: c_uchar = 0;
pub const FT_PIXEL_MODE_MONO: c_uchar = 1;
pub const FT_PIXEL_MODE_GRAY: c_uchar = 2;

pub const FT_OUTLINE_EVEN_ODD_FILL: c_int = 0x2;

pub const FT_GLYPH_FORMAT_NONE: u32 = 0;
pub const FT_GLYPH_FORMAT_BITMAP: u32 = 0x6269_7473;
pub const FT_GLYPH_FORMAT_OUTLINE: u32 = 0x6F75_746C;

pub const FT_ENCODING_NONE: u32 = 0;
pub const FT_ENCODING_UNICODE: u32 = 0x756E_6963;
pub const FT_ENCODING_APPLE_ROMAN: u32 = 0x6172_6D6E;

pub const FT_FACE_FLAG_SCALABLE: FT_Long = 1 << 0;
pub const FT_FACE_FLAG_FIXED_WIDTH: FT_Long = 1 << 2;
pub const FT_FACE_FLAG_SFNT: FT_Long = 1 << 3;
pub const FT_FACE_FLAG_HORIZONTAL: FT_Long = 1 << 4;
pub const FT_FACE_FLAG_KERNING: FT_Long = 1 << 6;

pub const FT_STYLE_FLAG_ITALIC: FT_Long = 1 << 0;
pub const FT_STYLE_FLAG_BOLD: FT_Long = 1 << 1;

pub const FT_LOAD_DEFAULT: FT_Int32 = 0x0;
pub const FT_LOAD_NO_SCALE: FT_Int32 = 1 << 0;
pub const FT_LOAD_NO_HINTING: FT_Int32 = 1 << 1;
pub const FT_LOAD_RENDER: FT_Int32 = 1 << 2;
pub const FT_LOAD_MONOCHROME: FT_Int32 = 1 << 12;
pub const FT_LOAD_LINEAR_DESIGN: FT_Int32 = 1 << 13;

pub const FT_RENDER_MODE_NORMAL: c_uint = 0;
pub const FT_RENDER_MODE_LIGHT: c_uint = 1;
pub const FT_RENDER_MODE_MONO: c_uint = 2;

pub const FT_KERNING_DEFAULT: FT_UInt = 0;
pub const FT_KERNING_UNFITTED: FT_UInt = 1;
pub const FT_KERNING_UNSCALED: FT_UInt = 2;

const FT_ERR_INVALID_CHARMAP_HANDLE: FT_Error = 0x26;
const FT_ERR_INVALID_GLYPH_FORMAT: FT_Error = 0x12;

const LIBRARY_MAGIC: u64 = 0x4D49_4E44_4654_3231;
const MAX_FONT_FILE_BYTES: usize = 64 << 20;

#[repr(C)]
pub struct FT_LibraryRec {
    magic: u64,
}

pub type FT_Library = *mut FT_LibraryRec;
pub type FT_Face = *mut FT_FaceRec;
pub type FT_Size = *mut FT_SizeRec;
pub type FT_GlyphSlot = *mut FT_GlyphSlotRec;
pub type FT_CharMap = *mut FT_CharMapRec;
pub type FT_Glyph = *mut FT_GlyphRec;

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct FT_Matrix {
    pub xx: FT_Fixed,
    pub xy: FT_Fixed,
    pub yx: FT_Fixed,
    pub yy: FT_Fixed,
}

pub type FT_Generic_Finalizer = Option<unsafe extern "C" fn(*mut c_void)>;

#[repr(C)]
#[derive(Clone, Copy)]
pub struct FT_Generic {
    pub data: *mut c_void,
    pub finalizer: FT_Generic_Finalizer,
}

impl Default for FT_Generic {
    fn default() -> Self {
        Self {
            data: ptr::null_mut(),
            finalizer: None,
        }
    }
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct FT_Vector {
    pub x: FT_Pos,
    pub y: FT_Pos,
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct FT_BBox {
    pub xMin: FT_Pos,
    pub yMin: FT_Pos,
    pub xMax: FT_Pos,
    pub yMax: FT_Pos,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct FT_Bitmap {
    pub rows: c_uint,
    pub width: c_uint,
    pub pitch: c_int,
    pub buffer: *mut c_uchar,
    pub num_grays: c_ushort,
    pub pixel_mode: c_uchar,
    pub palette_mode: c_uchar,
    pub palette: *mut c_void,
}

impl Default for FT_Bitmap {
    fn default() -> Self {
        Self {
            rows: 0,
            width: 0,
            pitch: 0,
            buffer: ptr::null_mut(),
            num_grays: 0,
            pixel_mode: FT_PIXEL_MODE_NONE,
            palette_mode: 0,
            palette: ptr::null_mut(),
        }
    }
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct FT_Outline {
    pub n_contours: c_short,
    pub n_points: c_short,
    pub points: *mut FT_Vector,
    pub tags: *mut c_char,
    pub contours: *mut c_short,
    pub flags: c_int,
}

impl Default for FT_Outline {
    fn default() -> Self {
        Self {
            n_contours: 0,
            n_points: 0,
            points: ptr::null_mut(),
            tags: ptr::null_mut(),
            contours: ptr::null_mut(),
            flags: 0,
        }
    }
}

pub type FT_Outline_MoveToFunc = Option<unsafe extern "C" fn(*const FT_Vector, *mut c_void) -> c_int>;
pub type FT_Outline_LineToFunc = Option<unsafe extern "C" fn(*const FT_Vector, *mut c_void) -> c_int>;
pub type FT_Outline_ConicToFunc =
    Option<unsafe extern "C" fn(*const FT_Vector, *const FT_Vector, *mut c_void) -> c_int>;
pub type FT_Outline_CubicToFunc =
    Option<unsafe extern "C" fn(*const FT_Vector, *const FT_Vector, *const FT_Vector, *mut c_void) -> c_int>;

#[repr(C)]
pub struct FT_Outline_Funcs {
    pub move_to: FT_Outline_MoveToFunc,
    pub line_to: FT_Outline_LineToFunc,
    pub conic_to: FT_Outline_ConicToFunc,
    pub cubic_to: FT_Outline_CubicToFunc,
    pub shift: c_int,
    pub delta: FT_Pos,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct FT_CharMapRec {
    pub face: FT_Face,
    pub encoding: u32,
    pub platform_id: FT_UShort,
    pub encoding_id: FT_UShort,
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct FT_Glyph_Metrics {
    pub width: FT_Pos,
    pub height: FT_Pos,
    pub horiBearingX: FT_Pos,
    pub horiBearingY: FT_Pos,
    pub horiAdvance: FT_Pos,
    pub vertBearingX: FT_Pos,
    pub vertBearingY: FT_Pos,
    pub vertAdvance: FT_Pos,
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct FT_Bitmap_Size {
    pub height: FT_Short,
    pub width: FT_Short,
    pub size: FT_Pos,
    pub x_ppem: FT_Pos,
    pub y_ppem: FT_Pos,
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct FT_Size_Metrics {
    pub x_ppem: FT_UShort,
    pub y_ppem: FT_UShort,
    pub x_scale: FT_Fixed,
    pub y_scale: FT_Fixed,
    pub ascender: FT_Pos,
    pub descender: FT_Pos,
    pub height: FT_Pos,
    pub max_advance: FT_Pos,
}

#[repr(C)]
pub struct FT_SizeRec {
    pub face: FT_Face,
    pub generic: FT_Generic,
    pub metrics: FT_Size_Metrics,
    pub internal: *mut c_void,
}

#[repr(C)]
pub struct FT_GlyphSlotRec {
    pub library: FT_Library,
    pub face: FT_Face,
    pub next: FT_GlyphSlot,
    pub glyph_index: FT_UInt,
    pub generic: FT_Generic,
    pub metrics: FT_Glyph_Metrics,
    pub linearHoriAdvance: FT_Fixed,
    pub linearVertAdvance: FT_Fixed,
    pub advance: FT_Vector,
    pub format: u32,
    pub bitmap: FT_Bitmap,
    pub bitmap_left: FT_Int,
    pub bitmap_top: FT_Int,
    pub outline: FT_Outline,
    pub num_subglyphs: FT_UInt,
    pub subglyphs: *mut c_void,
    pub control_data: *mut c_void,
    pub control_len: c_long,
    pub lsb_delta: FT_Pos,
    pub rsb_delta: FT_Pos,
    pub other: *mut c_void,
    pub internal: *mut c_void,
}

#[repr(C)]
pub struct FT_FaceRec {
    pub num_faces: FT_Long,
    pub face_index: FT_Long,
    pub face_flags: FT_Long,
    pub style_flags: FT_Long,
    pub num_glyphs: FT_Long,
    pub family_name: *mut FT_String,
    pub style_name: *mut FT_String,
    pub num_fixed_sizes: FT_Int,
    pub available_sizes: *mut FT_Bitmap_Size,
    pub num_charmaps: FT_Int,
    pub charmaps: *mut FT_CharMap,
    pub generic: FT_Generic,
    pub bbox: FT_BBox,
    pub units_per_EM: FT_UShort,
    pub ascender: FT_Short,
    pub descender: FT_Short,
    pub height: FT_Short,
    pub max_advance_width: FT_Short,
    pub max_advance_height: FT_Short,
    pub underline_position: FT_Short,
    pub underline_thickness: FT_Short,
    pub glyph: FT_GlyphSlot,
    pub size: FT_Size,
    pub charmap: FT_CharMap,
    pub _mind_priv: *mut c_void,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct FT_GlyphRec {
    pub library: FT_Library,
    pub clazz: *const c_void,
    pub format: u32,
    pub advance: FT_Vector,
}

#[repr(C)]
pub struct FT_BitmapGlyphRec {
    pub root: FT_GlyphRec,
    pub left: FT_Int,
    pub top: FT_Int,
    pub bitmap: FT_Bitmap,
}

#[repr(C)]
pub struct FT_OutlineGlyphRec {
    pub root: FT_GlyphRec,
    pub outline: FT_Outline,
}

static BITMAP_GLYPH_CLASS: u8 = 0xB1;
static OUTLINE_GLYPH_CLASS: u8 = 0x01;

#[repr(C)]
struct StandaloneBitmapGlyph {
    pub_rec: FT_BitmapGlyphRec,
    owned_buf: Vec<u8>,
}

#[repr(C)]
struct StandaloneOutlineGlyph {
    pub_rec: FT_OutlineGlyphRec,
    owned_points: Vec<FT_Vector>,
    owned_tags: Vec<c_char>,
    owned_contours: Vec<c_short>,
}

struct FacePriv {
    refcount: usize,
    parsed: ParsedFont,
    _family_cstr: Vec<u8>,
    _style_cstr: Vec<u8>,
    _charmap_recs: Vec<FT_CharMapRec>,
    _charmap_ptrs: Vec<FT_CharMap>,
    active_unicode: bool,
    size_rec: Box<FT_SizeRec>,
    slot_rec: Box<FT_GlyphSlotRec>,
    slot_points: Vec<FT_Vector>,
    slot_tags: Vec<c_char>,
    slot_contours: Vec<c_short>,
    slot_bitmap_buf: Vec<u8>,
}

#[inline]
fn mul_fix_i64(a: i64, b_16_16: i64) -> i64 {
    let sign = if (a < 0) ^ (b_16_16 < 0) { -1i128 } else { 1i128 };
    let ua = (a as i128).unsigned_abs();
    let ub = (b_16_16 as i128).unsigned_abs();
    let prod = ((ua * ub + 0x8000) >> 16) as i128;
    (sign * prod) as i64
}

#[inline]
unsafe fn valid_library(lib: FT_Library) -> bool {
    !lib.is_null() && (*lib).magic == LIBRARY_MAGIC
}

#[inline]
unsafe fn face_priv_mut<'a>(face: FT_Face) -> Option<&'a mut FacePriv> {
    if face.is_null() {
        return None;
    }
    let p = (*face)._mind_priv as *mut FacePriv;
    if p.is_null() {
        None
    } else {
        Some(&mut *p)
    }
}

#[cfg(target_os = "none")]
unsafe fn read_file_bytes(c_path: *const c_char) -> Result<Vec<u8>, FT_Error> {
    extern "C" {
        fn fopen(pathname: *const c_char, mode: *const c_char) -> *mut c_void;
        fn fread(ptr: *mut c_void, size: usize, nmemb: usize, stream: *mut c_void) -> usize;
        fn ferror(stream: *mut c_void) -> c_int;
        fn fclose(stream: *mut c_void) -> c_int;
    }

    let fp = fopen(c_path, b"rb\0".as_ptr() as *const c_char);
    if fp.is_null() {
        return Err(FT_ERR_CANNOT_OPEN_RESOURCE);
    }
    let mut out = Vec::new();
    let mut chunk = [0u8; 4096];
    loop {
        let got = fread(chunk.as_mut_ptr() as *mut c_void, 1, chunk.len(), fp);
        if got > 0 {
            if out.len().saturating_add(got) > MAX_FONT_FILE_BYTES {
                let _ = fclose(fp);
                return Err(FT_ERR_OUT_OF_MEMORY);
            }
            out.extend_from_slice(&chunk[..got]);
        }
        if got < chunk.len() {
            let had_err = ferror(fp) != 0;
            let _ = fclose(fp);
            if had_err {
                return Err(FT_ERR_CANNOT_OPEN_RESOURCE);
            }
            break;
        }
    }
    Ok(out)
}

#[cfg(not(target_os = "none"))]
unsafe fn read_file_bytes(c_path: *const c_char) -> Result<Vec<u8>, FT_Error> {
    use core::ffi::CStr;
    let Ok(path_str) = CStr::from_ptr(c_path).to_str() else {
        return Err(FT_ERR_INVALID_ARGUMENT);
    };
    let bytes = std::fs::read(path_str).map_err(|_| FT_ERR_CANNOT_OPEN_RESOURCE)?;
    if bytes.len() > MAX_FONT_FILE_BYTES {
        return Err(FT_ERR_OUT_OF_MEMORY);
    }
    Ok(bytes)
}

type Woff2DecodeAllocFn = unsafe extern "C" fn(*const u8, usize, *mut *mut u8, *mut usize) -> c_int;

#[cfg(target_os = "none")]
extern "C" {
    fn __mind_posix_get_woff2_hook() -> usize;
    fn __mind_posix_set_woff2_hook(fn_ptr: usize);
}

#[cfg(not(target_os = "none"))]
static HOST_WOFF2_HOOK: core::sync::atomic::AtomicUsize = core::sync::atomic::AtomicUsize::new(0);

#[no_mangle]
pub extern "C" fn __mind_ft_register_woff2_decoder(hook: Option<Woff2DecodeAllocFn>) {
    let addr = hook.map(|f| f as *const () as usize).unwrap_or(0);
    #[cfg(target_os = "none")]
    unsafe {
        __mind_posix_set_woff2_hook(addr);
    }
    #[cfg(not(target_os = "none"))]
    {
        HOST_WOFF2_HOOK.store(addr, core::sync::atomic::Ordering::Release);
    }
}

unsafe fn try_decode_woff2_via_hook(data: &[u8]) -> Result<Option<Vec<u8>>, FT_Error> {
    if data.len() < 4 || &data[..4] != b"wOF2" {
        return Ok(None);
    }
    #[cfg(target_os = "none")]
    let addr = __mind_posix_get_woff2_hook();
    #[cfg(not(target_os = "none"))]
    let addr = HOST_WOFF2_HOOK.load(core::sync::atomic::Ordering::Acquire);
    if addr == 0 {
        return Err(FT_ERR_UNKNOWN_FILE_FORMAT);
    }
    let decode_fn: Woff2DecodeAllocFn = core::mem::transmute(addr);
    let mut out_ptr: *mut u8 = ptr::null_mut();
    let mut out_len: usize = 0;
    if decode_fn(data.as_ptr(), data.len(), &mut out_ptr, &mut out_len) == 0
        || out_ptr.is_null()
        || out_len == 0
    {
        return Err(FT_ERR_INVALID_FILE_FORMAT);
    }
    let decoded = core::slice::from_raw_parts(out_ptr, out_len).to_vec();
    extern "C" {
        fn free(p: *mut c_void);
    }
    free(out_ptr as *mut c_void);
    Ok(Some(decoded))
}

unsafe fn build_face_from_bytes(
    library: FT_Library,
    data: &[u8],
    face_index: FT_Long,
    aface: *mut FT_Face,
) -> FT_Error {
    if !valid_library(library) {
        return FT_ERR_INVALID_LIBRARY_HANDLE;
    }
    let decoded_woff2 = match try_decode_woff2_via_hook(data) {
        Ok(opt) => opt,
        Err(e) => return e,
    };
    let effective = decoded_woff2.as_deref().unwrap_or(data);
    if face_index < 0 && aface.is_null() {
        return match ParsedFont::parse(effective, face_index as isize) {
            Ok(_) => FT_ERR_OK,
            Err(e) => e,
        };
    }
    if aface.is_null() {
        return FT_ERR_INVALID_ARGUMENT;
    }
    *aface = ptr::null_mut();

    let parsed = match ParsedFont::parse(effective, face_index as isize) {
        Ok(f) => f,
        Err(e) => return e,
    };

    let mut family_cstr = parsed.family_name.as_bytes().to_vec();
    family_cstr.push(0);
    let mut style_cstr = parsed.style_name.as_bytes().to_vec();
    style_cstr.push(0);

    let face_box = Box::new(FT_FaceRec {
        num_faces: parsed.num_faces as FT_Long,
        face_index: parsed.face_index as FT_Long,
        face_flags: 0,
        style_flags: 0,
        num_glyphs: parsed.num_glyphs as FT_Long,
        family_name: ptr::null_mut(),
        style_name: ptr::null_mut(),
        num_fixed_sizes: 0,
        available_sizes: ptr::null_mut(),
        num_charmaps: 0,
        charmaps: ptr::null_mut(),
        generic: FT_Generic::default(),
        bbox: FT_BBox {
            xMin: parsed.x_min as FT_Pos,
            yMin: parsed.y_min as FT_Pos,
            xMax: parsed.x_max as FT_Pos,
            yMax: parsed.y_max as FT_Pos,
        },
        units_per_EM: parsed.units_per_em,
        ascender: parsed.ascender,
        descender: parsed.descender,
        height: parsed
            .ascender
            .saturating_sub(parsed.descender)
            .saturating_add(parsed.line_gap),
        max_advance_width: parsed.max_advance_width.min(i16::MAX as u16) as FT_Short,
        max_advance_height: parsed
            .ascender
            .saturating_sub(parsed.descender)
            .saturating_add(parsed.line_gap),
        underline_position: parsed.underline_position,
        underline_thickness: parsed.underline_thickness,
        glyph: ptr::null_mut(),
        size: ptr::null_mut(),
        charmap: ptr::null_mut(),
        _mind_priv: ptr::null_mut(),
    });
    let face_ptr = Box::into_raw(face_box);

    let mut face_flags = FT_FACE_FLAG_SCALABLE | FT_FACE_FLAG_SFNT | FT_FACE_FLAG_HORIZONTAL;
    if parsed.is_fixed_pitch {
        face_flags |= FT_FACE_FLAG_FIXED_WIDTH;
    }
    if !parsed.kern_pairs.is_empty() {
        face_flags |= FT_FACE_FLAG_KERNING;
    }
    let mut style_flags: FT_Long = 0;
    if parsed.is_italic {
        style_flags |= FT_STYLE_FLAG_ITALIC;
    }
    if parsed.is_bold {
        style_flags |= FT_STYLE_FLAG_BOLD;
    }

    let mut charmap_recs = Vec::with_capacity(parsed.charmaps.len());
    for cm in &parsed.charmaps {
        charmap_recs.push(FT_CharMapRec {
            face: face_ptr,
            encoding: if cm.is_unicode {
                FT_ENCODING_UNICODE
            } else if cm.platform_id == 1 && cm.encoding_id == 0 {
                FT_ENCODING_APPLE_ROMAN
            } else {
                FT_ENCODING_NONE
            },
            platform_id: cm.platform_id,
            encoding_id: cm.encoding_id,
        });
    }
    let mut charmap_ptrs: Vec<FT_CharMap> = Vec::with_capacity(charmap_recs.len());
    for i in 0..charmap_recs.len() {
        charmap_ptrs.push(charmap_recs.as_mut_ptr().add(i));
    }

    let mut default_cm: FT_CharMap = ptr::null_mut();
    let mut active_unicode = false;
    for &cm_ptr in &charmap_ptrs {
        if (*cm_ptr).encoding == FT_ENCODING_UNICODE {
            default_cm = cm_ptr;
            active_unicode = true;
            break;
        }
    }
    if default_cm.is_null() && !charmap_ptrs.is_empty() {
        default_cm = charmap_ptrs[0];
        active_unicode = !parsed.unicode_map.is_empty();
    }

    let size_rec = Box::new(FT_SizeRec {
        face: face_ptr,
        generic: FT_Generic::default(),
        metrics: FT_Size_Metrics::default(),
        internal: ptr::null_mut(),
    });

    let slot_rec = Box::new(FT_GlyphSlotRec {
        library,
        face: face_ptr,
        next: ptr::null_mut(),
        glyph_index: 0,
        generic: FT_Generic::default(),
        metrics: FT_Glyph_Metrics::default(),
        linearHoriAdvance: 0,
        linearVertAdvance: 0,
        advance: FT_Vector::default(),
        format: FT_GLYPH_FORMAT_NONE,
        bitmap: FT_Bitmap::default(),
        bitmap_left: 0,
        bitmap_top: 0,
        outline: FT_Outline::default(),
        num_subglyphs: 0,
        subglyphs: ptr::null_mut(),
        control_data: ptr::null_mut(),
        control_len: 0,
        lsb_delta: 0,
        rsb_delta: 0,
        other: ptr::null_mut(),
        internal: ptr::null_mut(),
    });

    let mut priv_box = Box::new(FacePriv {
        refcount: 1,
        parsed,
        _family_cstr: family_cstr,
        _style_cstr: style_cstr,
        _charmap_recs: charmap_recs,
        _charmap_ptrs: charmap_ptrs,
        active_unicode,
        size_rec,
        slot_rec,
        slot_points: Vec::new(),
        slot_tags: Vec::new(),
        slot_contours: Vec::new(),
        slot_bitmap_buf: Vec::new(),
    });

    (*face_ptr).face_flags = face_flags;
    (*face_ptr).style_flags = style_flags;
    (*face_ptr).family_name = priv_box._family_cstr.as_mut_ptr() as *mut FT_String;
    (*face_ptr).style_name = priv_box._style_cstr.as_mut_ptr() as *mut FT_String;
    (*face_ptr).num_charmaps = priv_box._charmap_ptrs.len() as FT_Int;
    (*face_ptr).charmaps = if priv_box._charmap_ptrs.is_empty() {
        ptr::null_mut()
    } else {
        priv_box._charmap_ptrs.as_mut_ptr()
    };
    (*face_ptr).charmap = default_cm;
    (*face_ptr).size = priv_box.size_rec.as_mut() as *mut FT_SizeRec;
    (*face_ptr).glyph = priv_box.slot_rec.as_mut() as *mut FT_GlyphSlotRec;
    (*face_ptr)._mind_priv = Box::into_raw(priv_box) as *mut c_void;

    *aface = face_ptr;
    FT_ERR_OK
}

#[no_mangle]
pub unsafe extern "C" fn FT_Init_FreeType(alibrary: *mut FT_Library) -> FT_Error {
    if alibrary.is_null() {
        return FT_ERR_INVALID_LIBRARY_HANDLE;
    }
    let lib = Box::new(FT_LibraryRec { magic: LIBRARY_MAGIC });
    *alibrary = Box::into_raw(lib);
    FT_ERR_OK
}

#[no_mangle]
pub unsafe extern "C" fn FT_Done_FreeType(library: FT_Library) -> FT_Error {
    if !valid_library(library) {
        return FT_ERR_INVALID_LIBRARY_HANDLE;
    }
    (*library).magic = 0;
    drop(Box::from_raw(library));
    FT_ERR_OK
}

#[no_mangle]
pub unsafe extern "C" fn FT_Library_Version(
    _library: FT_Library,
    amajor: *mut FT_Int,
    aminor: *mut FT_Int,
    apatch: *mut FT_Int,
) {
    if !amajor.is_null() {
        *amajor = FREETYPE_MAJOR;
    }
    if !aminor.is_null() {
        *aminor = FREETYPE_MINOR;
    }
    if !apatch.is_null() {
        *apatch = FREETYPE_PATCH;
    }
}

#[no_mangle]
pub unsafe extern "C" fn FT_Error_String(error_code: FT_Error) -> *const c_char {
    let msg: &[u8] = match error_code {
        FT_ERR_OK => b"no error\0",
        FT_ERR_CANNOT_OPEN_RESOURCE => b"cannot open resource\0",
        FT_ERR_UNKNOWN_FILE_FORMAT => b"unknown file format\0",
        FT_ERR_INVALID_FILE_FORMAT => b"broken file\0",
        FT_ERR_INVALID_ARGUMENT => b"invalid argument\0",
        FT_ERR_INVALID_GLYPH_INDEX => b"invalid glyph index\0",
        FT_ERR_INVALID_GLYPH_FORMAT => b"unsupported glyph image format\0",
        FT_ERR_INVALID_OUTLINE => b"invalid outline\0",
        FT_ERR_INVALID_PIXEL_SIZE => b"invalid pixel size\0",
        FT_ERR_INVALID_HANDLE => b"invalid object handle\0",
        FT_ERR_INVALID_LIBRARY_HANDLE => b"invalid library handle\0",
        FT_ERR_INVALID_FACE_HANDLE => b"invalid face handle\0",
        FT_ERR_INVALID_SLOT_HANDLE => b"invalid slot handle\0",
        FT_ERR_INVALID_CHARMAP_HANDLE => b"invalid charmap handle\0",
        FT_ERR_OUT_OF_MEMORY => b"out of memory\0",
        FT_ERR_TABLE_MISSING => b"SFNT font table missing\0",
        _ => b"freetype error\0",
    };
    msg.as_ptr() as *const c_char
}

#[no_mangle]
pub unsafe extern "C" fn FT_New_Face(
    library: FT_Library,
    filepathname: *const c_char,
    face_index: FT_Long,
    aface: *mut FT_Face,
) -> FT_Error {
    if !valid_library(library) {
        return FT_ERR_INVALID_LIBRARY_HANDLE;
    }
    if filepathname.is_null() {
        return FT_ERR_INVALID_ARGUMENT;
    }
    let bytes = match read_file_bytes(filepathname) {
        Ok(b) => b,
        Err(e) => return e,
    };
    build_face_from_bytes(library, &bytes, face_index, aface)
}

#[no_mangle]
pub unsafe extern "C" fn FT_New_Memory_Face(
    library: FT_Library,
    file_base: *const FT_Byte,
    file_size: FT_Long,
    face_index: FT_Long,
    aface: *mut FT_Face,
) -> FT_Error {
    if !valid_library(library) {
        return FT_ERR_INVALID_LIBRARY_HANDLE;
    }
    if file_base.is_null() || file_size <= 0 {
        return FT_ERR_INVALID_ARGUMENT;
    }
    let len = file_size as usize;
    if len > MAX_FONT_FILE_BYTES {
        return FT_ERR_OUT_OF_MEMORY;
    }
    let slice = core::slice::from_raw_parts(file_base, len);
    build_face_from_bytes(library, slice, face_index, aface)
}

#[no_mangle]
pub unsafe extern "C" fn FT_Reference_Face(face: FT_Face) -> FT_Error {
    let Some(fp) = face_priv_mut(face) else {
        return FT_ERR_INVALID_FACE_HANDLE;
    };
    fp.refcount = fp.refcount.saturating_add(1);
    FT_ERR_OK
}

#[no_mangle]
pub unsafe extern "C" fn FT_Done_Face(face: FT_Face) -> FT_Error {
    if face.is_null() || (*face)._mind_priv.is_null() {
        return FT_ERR_INVALID_FACE_HANDLE;
    }
    let priv_ptr = (*face)._mind_priv as *mut FacePriv;
    if (*priv_ptr).refcount > 1 {
        (*priv_ptr).refcount -= 1;
        return FT_ERR_OK;
    }

    if let Some(fin) = (*priv_ptr).slot_rec.generic.finalizer {
        fin((*priv_ptr).slot_rec.as_mut() as *mut FT_GlyphSlotRec as *mut c_void);
    }
    if let Some(fin) = (*priv_ptr).size_rec.generic.finalizer {
        fin((*priv_ptr).size_rec.as_mut() as *mut FT_SizeRec as *mut c_void);
    }
    if let Some(fin) = (*face).generic.finalizer {
        fin(face as *mut c_void);
    }

    (*face)._mind_priv = ptr::null_mut();
    drop(Box::from_raw(priv_ptr));
    drop(Box::from_raw(face));
    FT_ERR_OK
}

#[no_mangle]
pub unsafe extern "C" fn FT_Select_Charmap(face: FT_Face, encoding: u32) -> FT_Error {
    let Some(fp) = face_priv_mut(face) else {
        return FT_ERR_INVALID_FACE_HANDLE;
    };
    for &cm_ptr in &fp._charmap_ptrs {
        if (*cm_ptr).encoding == encoding {
            (*face).charmap = cm_ptr;
            fp.active_unicode = encoding == FT_ENCODING_UNICODE || !fp.parsed.unicode_map.is_empty();
            return FT_ERR_OK;
        }
    }
    FT_ERR_INVALID_ARGUMENT
}

#[no_mangle]
pub unsafe extern "C" fn FT_Set_Charmap(face: FT_Face, charmap: FT_CharMap) -> FT_Error {
    let Some(fp) = face_priv_mut(face) else {
        return FT_ERR_INVALID_FACE_HANDLE;
    };
    if charmap.is_null() {
        return FT_ERR_INVALID_CHARMAP_HANDLE;
    }
    for &cm_ptr in &fp._charmap_ptrs {
        if cm_ptr == charmap {
            (*face).charmap = cm_ptr;
            fp.active_unicode = (*cm_ptr).encoding == FT_ENCODING_UNICODE || !fp.parsed.unicode_map.is_empty();
            return FT_ERR_OK;
        }
    }
    FT_ERR_INVALID_CHARMAP_HANDLE
}

unsafe fn apply_size_scales(face: FT_Face, fp: &mut FacePriv, x_ppem: u16, y_ppem: u16, x_scale: i64, y_scale: i64) {
    let asc = (mul_fix_i64(i64::from(fp.parsed.ascender), y_scale) + 32) & !63;
    let desc = (mul_fix_i64(i64::from(fp.parsed.descender), y_scale) + 32) & !63;
    let raw_h = i64::from(fp.parsed.ascender) - i64::from(fp.parsed.descender) + i64::from(fp.parsed.line_gap);
    let height = (mul_fix_i64(raw_h, y_scale) + 32) & !63;
    let max_adv = (mul_fix_i64(i64::from(fp.parsed.max_advance_width), x_scale) + 32) & !63;

    fp.size_rec.metrics = FT_Size_Metrics {
        x_ppem,
        y_ppem,
        x_scale: x_scale as FT_Fixed,
        y_scale: y_scale as FT_Fixed,
        ascender: asc as FT_Pos,
        descender: desc as FT_Pos,
        height: height as FT_Pos,
        max_advance: max_adv as FT_Pos,
    };
    (*face).size = fp.size_rec.as_mut() as *mut FT_SizeRec;
}

#[no_mangle]
pub unsafe extern "C" fn FT_Set_Pixel_Sizes(face: FT_Face, pixel_width: FT_UInt, pixel_height: FT_UInt) -> FT_Error {
    let Some(fp) = face_priv_mut(face) else {
        return FT_ERR_INVALID_FACE_HANDLE;
    };
    let pw = if pixel_width == 0 { pixel_height } else { pixel_width };
    let ph = if pixel_height == 0 { pixel_width } else { pixel_height };
    if pw == 0 || ph == 0 || pw > 16_384 || ph > 16_384 {
        return FT_ERR_INVALID_PIXEL_SIZE;
    }
    let upem = i64::from(fp.parsed.units_per_em);
    let x_scale = (((pw as i64) * 64) << 16) / upem;
    let y_scale = (((ph as i64) * 64) << 16) / upem;
    apply_size_scales(face, fp, pw as u16, ph as u16, x_scale, y_scale);
    FT_ERR_OK
}

#[no_mangle]
pub unsafe extern "C" fn FT_Set_Char_Size(
    face: FT_Face,
    char_width: FT_F26Dot6,
    char_height: FT_F26Dot6,
    horz_resolution: FT_UInt,
    vert_resolution: FT_UInt,
) -> FT_Error {
    let Some(fp) = face_priv_mut(face) else {
        return FT_ERR_INVALID_FACE_HANDLE;
    };
    let cw = if char_width == 0 { char_height } else { char_width };
    let ch = if char_height == 0 { char_width } else { char_height };
    if cw <= 0 || ch <= 0 {
        return FT_ERR_INVALID_PIXEL_SIZE;
    }
    let hdpi = if horz_resolution == 0 {
        if vert_resolution == 0 { 72 } else { vert_resolution }
    } else {
        horz_resolution
    };
    let vdpi = if vert_resolution == 0 { hdpi } else { vert_resolution };

    let x_px_26_6 = ((cw as i64) * (hdpi as i64) + 36) / 72;
    let y_px_26_6 = ((ch as i64) * (vdpi as i64) + 36) / 72;
    if x_px_26_6 <= 0 || y_px_26_6 <= 0 {
        return FT_ERR_INVALID_PIXEL_SIZE;
    }
    let upem = i64::from(fp.parsed.units_per_em);
    let x_scale = (x_px_26_6 << 16) / upem;
    let y_scale = (y_px_26_6 << 16) / upem;
    let x_ppem = ((x_px_26_6 + 32) / 64).clamp(1, u16::MAX as i64) as u16;
    let y_ppem = ((y_px_26_6 + 32) / 64).clamp(1, u16::MAX as i64) as u16;
    apply_size_scales(face, fp, x_ppem, y_ppem, x_scale, y_scale);
    FT_ERR_OK
}

#[no_mangle]
pub unsafe extern "C" fn FT_Get_Char_Index(face: FT_Face, charcode: FT_ULong) -> FT_UInt {
    let Some(fp) = face_priv_mut(face) else {
        return 0;
    };
    if !fp.active_unicode || charcode > u32::MAX as FT_ULong {
        return 0;
    }
    fp.parsed
        .unicode_map
        .get(&(charcode as u32))
        .copied()
        .map(FT_UInt::from)
        .unwrap_or(0)
}

#[no_mangle]
pub unsafe extern "C" fn FT_Get_First_Char(face: FT_Face, agindex: *mut FT_UInt) -> FT_ULong {
    let Some(fp) = face_priv_mut(face) else {
        if !agindex.is_null() {
            *agindex = 0;
        }
        return 0;
    };
    if let Some((&cp, &gid)) = fp.parsed.unicode_map.iter().next() {
        if !agindex.is_null() {
            *agindex = FT_UInt::from(gid);
        }
        cp as FT_ULong
    } else {
        if !agindex.is_null() {
            *agindex = 0;
        }
        0
    }
}

#[no_mangle]
pub unsafe extern "C" fn FT_Get_Next_Char(face: FT_Face, char_code: FT_ULong, agindex: *mut FT_UInt) -> FT_ULong {
    let Some(fp) = face_priv_mut(face) else {
        if !agindex.is_null() {
            *agindex = 0;
        }
        return 0;
    };
    if char_code >= u32::MAX as FT_ULong {
        if !agindex.is_null() {
            *agindex = 0;
        }
        return 0;
    }
    if let Some((&cp, &gid)) = fp
        .parsed
        .unicode_map
        .range((Excluded(char_code as u32), Unbounded))
        .next()
    {
        if !agindex.is_null() {
            *agindex = FT_UInt::from(gid);
        }
        cp as FT_ULong
    } else {
        if !agindex.is_null() {
            *agindex = 0;
        }
        0
    }
}

#[no_mangle]
pub unsafe extern "C" fn FT_Load_Glyph(face: FT_Face, glyph_index: FT_UInt, load_flags: FT_Int32) -> FT_Error {
    let Some(fp) = face_priv_mut(face) else {
        return FT_ERR_INVALID_FACE_HANDLE;
    };
    if glyph_index >= FT_UInt::from(fp.parsed.num_glyphs) {
        return FT_ERR_INVALID_GLYPH_INDEX;
    }
    let no_scale = (load_flags & FT_LOAD_NO_SCALE) != 0;
    let x_scale = fp.size_rec.metrics.x_scale as i64;
    let y_scale = fp.size_rec.metrics.y_scale as i64;
    if !no_scale && (x_scale <= 0 || y_scale <= 0) {
        return FT_ERR_INVALID_PIXEL_SIZE;
    }

    let raw = match fp.parsed.load_raw_glyph(glyph_index as u16) {
        Ok(g) => g,
        Err(e) => return e,
    };

    fp.slot_points.clear();
    fp.slot_tags.clear();
    fp.slot_contours.clear();
    fp.slot_bitmap_buf.clear();

    if no_scale {
        for p in &raw.points {
            fp.slot_points.push(FT_Vector {
                x: p.x as FT_Pos,
                y: p.y as FT_Pos,
            });
            fp.slot_tags
                .push((if p.on_curve { CURVE_TAG_ON } else { CURVE_TAG_CONIC }) as c_char);
        }
    } else {
        let (scaled_pts, tags) = scale_glyph_outline(&raw.points, x_scale, y_scale);
        for (x, y) in scaled_pts {
            fp.slot_points.push(FT_Vector {
                x: x as FT_Pos,
                y: y as FT_Pos,
            });
        }
        for t in tags {
            fp.slot_tags.push(t as c_char);
        }
    }
    for &ce in &raw.contour_ends {
        fp.slot_contours.push(ce as c_short);
    }

    let (metrics, adv_x, linear_adv) = if no_scale {
        let w = if raw.points.is_empty() {
            0
        } else {
            i64::from(raw.x_max).saturating_sub(i64::from(raw.x_min)).max(0)
        };
        let h = if raw.points.is_empty() {
            0
        } else {
            i64::from(raw.y_max).saturating_sub(i64::from(raw.y_min)).max(0)
        };
        let bx = if raw.points.is_empty() { 0 } else { i64::from(raw.x_min) };
        let by = if raw.points.is_empty() { 0 } else { i64::from(raw.y_max) };
        let adv = i64::from(raw.advance_width);
        (
            FT_Glyph_Metrics {
                width: w as FT_Pos,
                height: h as FT_Pos,
                horiBearingX: bx as FT_Pos,
                horiBearingY: by as FT_Pos,
                horiAdvance: adv as FT_Pos,
                vertBearingX: 0,
                vertBearingY: 0,
                vertAdvance: i64::from(fp.parsed.units_per_em) as FT_Pos,
            },
            adv as FT_Pos,
            adv as FT_Fixed,
        )
    } else {
        let x_min = mul_fix_i64(i64::from(raw.x_min), x_scale);
        let x_max = mul_fix_i64(i64::from(raw.x_max), x_scale);
        let y_min = mul_fix_i64(i64::from(raw.y_min), y_scale);
        let y_max = mul_fix_i64(i64::from(raw.y_max), y_scale);
        let adv_26 = mul_fix_i64(i64::from(raw.advance_width), x_scale);
        let fitted_adv = if (load_flags & (FT_LOAD_NO_HINTING | FT_LOAD_LINEAR_DESIGN)) != 0 {
            adv_26
        } else {
            (adv_26 + 32) & !63
        };
        let (w, h, bx, by) = if raw.points.is_empty() {
            (0, 0, 0, 0)
        } else {
            ((x_max - x_min).max(0), (y_max - y_min).max(0), x_min, y_max)
        };
        (
            FT_Glyph_Metrics {
                width: w as FT_Pos,
                height: h as FT_Pos,
                horiBearingX: bx as FT_Pos,
                horiBearingY: by as FT_Pos,
                horiAdvance: fitted_adv as FT_Pos,
                vertBearingX: 0,
                vertBearingY: 0,
                vertAdvance: fp.size_rec.metrics.height,
            },
            fitted_adv as FT_Pos,
            (adv_26 << 10) as FT_Fixed,
        )
    };

    fp.slot_rec.glyph_index = glyph_index;
    fp.slot_rec.metrics = metrics;
    fp.slot_rec.linearHoriAdvance = linear_adv;
    fp.slot_rec.linearVertAdvance = fp.size_rec.metrics.height << 10;
    fp.slot_rec.advance = FT_Vector { x: adv_x, y: 0 };
    fp.slot_rec.format = FT_GLYPH_FORMAT_OUTLINE;
    fp.slot_rec.bitmap = FT_Bitmap::default();
    fp.slot_rec.bitmap_left = 0;
    fp.slot_rec.bitmap_top = 0;
    fp.slot_rec.outline = FT_Outline {
        n_contours: fp.slot_contours.len() as c_short,
        n_points: fp.slot_points.len() as c_short,
        points: if fp.slot_points.is_empty() {
            ptr::null_mut()
        } else {
            fp.slot_points.as_mut_ptr()
        },
        tags: if fp.slot_tags.is_empty() {
            ptr::null_mut()
        } else {
            fp.slot_tags.as_mut_ptr()
        },
        contours: if fp.slot_contours.is_empty() {
            ptr::null_mut()
        } else {
            fp.slot_contours.as_mut_ptr()
        },
        flags: 0,
    };

    if (load_flags & FT_LOAD_RENDER) != 0 {
        let mode = if (load_flags & FT_LOAD_MONOCHROME) != 0 {
            FT_RENDER_MODE_MONO
        } else {
            FT_RENDER_MODE_NORMAL
        };
        return FT_Render_Glyph((*face).glyph, mode);
    }

    FT_ERR_OK
}

#[no_mangle]
pub unsafe extern "C" fn FT_Load_Char(face: FT_Face, char_code: FT_ULong, load_flags: FT_Int32) -> FT_Error {
    if face_priv_mut(face).is_none() {
        return FT_ERR_INVALID_FACE_HANDLE;
    }
    let gid = FT_Get_Char_Index(face, char_code);
    FT_Load_Glyph(face, gid, load_flags)
}

#[no_mangle]
pub unsafe extern "C" fn FT_Render_Glyph(slot: FT_GlyphSlot, render_mode: c_uint) -> FT_Error {
    if slot.is_null() {
        return FT_ERR_INVALID_SLOT_HANDLE;
    }
    if (*slot).format == FT_GLYPH_FORMAT_BITMAP {
        return FT_ERR_OK;
    }
    if (*slot).format != FT_GLYPH_FORMAT_OUTLINE {
        return FT_ERR_INVALID_GLYPH_FORMAT;
    }
    let Some(fp) = face_priv_mut((*slot).face) else {
        return FT_ERR_INVALID_FACE_HANDLE;
    };

    let n_pts = (*slot).outline.n_points.max(0) as usize;
    let n_cnt = (*slot).outline.n_contours.max(0) as usize;
    let mut pts_26_6 = Vec::with_capacity(n_pts);
    let mut tags = Vec::with_capacity(n_pts);
    let mut contours = Vec::with_capacity(n_cnt);

    if n_pts > 0 && !(*slot).outline.points.is_null() && !(*slot).outline.tags.is_null() {
        let p_slice = core::slice::from_raw_parts((*slot).outline.points, n_pts);
        let t_slice = core::slice::from_raw_parts((*slot).outline.tags, n_pts);
        for i in 0..n_pts {
            pts_26_6.push((p_slice[i].x as i64, p_slice[i].y as i64));
            tags.push(t_slice[i] as u8);
        }
    }
    if n_cnt > 0 && !(*slot).outline.contours.is_null() {
        let c_slice = core::slice::from_raw_parts((*slot).outline.contours, n_cnt);
        contours.extend_from_slice(c_slice);
    }

    let even_odd = ((*slot).outline.flags & FT_OUTLINE_EVEN_ODD_FILL) != 0;
    let mono = render_mode == FT_RENDER_MODE_MONO;
    let Ok(bmp) = rasterize_outline(&pts_26_6, &tags, &contours, even_odd, mono) else {
        return FT_ERR_INVALID_OUTLINE;
    };

    fp.slot_bitmap_buf = bmp.buffer;
    (*slot).bitmap = FT_Bitmap {
        rows: bmp.rows,
        width: bmp.width,
        pitch: bmp.pitch,
        buffer: if fp.slot_bitmap_buf.is_empty() {
            ptr::null_mut()
        } else {
            fp.slot_bitmap_buf.as_mut_ptr()
        },
        num_grays: if mono { 2 } else { 256 },
        pixel_mode: if mono { FT_PIXEL_MODE_MONO } else { FT_PIXEL_MODE_GRAY },
        palette_mode: 0,
        palette: ptr::null_mut(),
    };
    (*slot).bitmap_left = bmp.left;
    (*slot).bitmap_top = bmp.top;
    (*slot).format = FT_GLYPH_FORMAT_BITMAP;
    let _ = render_mode == FT_RENDER_MODE_LIGHT;
    FT_ERR_OK
}

#[no_mangle]
pub unsafe extern "C" fn FT_Get_Kerning(
    face: FT_Face,
    left_glyph: FT_UInt,
    right_glyph: FT_UInt,
    kern_mode: FT_UInt,
    akerning: *mut FT_Vector,
) -> FT_Error {
    let Some(fp) = face_priv_mut(face) else {
        return FT_ERR_INVALID_FACE_HANDLE;
    };
    if akerning.is_null() {
        return FT_ERR_INVALID_ARGUMENT;
    }
    *akerning = FT_Vector { x: 0, y: 0 };
    if left_glyph > u16::MAX as FT_UInt || right_glyph > u16::MAX as FT_UInt {
        return FT_ERR_OK;
    }
    let Some(&raw_kern) = fp.parsed.kern_pairs.get(&(left_glyph as u16, right_glyph as u16)) else {
        return FT_ERR_OK;
    };

    let kx = match kern_mode {
        FT_KERNING_UNSCALED => i64::from(raw_kern),
        FT_KERNING_UNFITTED => mul_fix_i64(i64::from(raw_kern), fp.size_rec.metrics.x_scale as i64),
        _ => {
            let scaled = mul_fix_i64(i64::from(raw_kern), fp.size_rec.metrics.x_scale as i64);
            (scaled + 32) & !63
        }
    };
    (*akerning).x = kx as FT_Pos;
    FT_ERR_OK
}

#[no_mangle]
pub unsafe extern "C" fn FT_Load_Sfnt_Table(
    face: FT_Face,
    tag: FT_ULong,
    offset: FT_Long,
    buffer: *mut FT_Byte,
    length: *mut FT_ULong,
) -> FT_Error {
    let Some(fp) = face_priv_mut(face) else {
        return FT_ERR_INVALID_FACE_HANDLE;
    };
    if length.is_null() || offset < 0 {
        return FT_ERR_INVALID_ARGUMENT;
    }
    let Some(tbl) = fp.parsed.raw_table(tag as u32) else {
        return FT_ERR_TABLE_MISSING;
    };
    let off = offset as usize;
    if off > tbl.len() {
        return FT_ERR_INVALID_ARGUMENT;
    }
    let avail = tbl.len() - off;
    if buffer.is_null() {
        *length = avail as FT_ULong;
        return FT_ERR_OK;
    }
    let want = if *length == 0 {
        avail
    } else {
        (*length as usize).min(avail)
    };
    ptr::copy_nonoverlapping(tbl.as_ptr().add(off), buffer, want);
    *length = want as FT_ULong;
    FT_ERR_OK
}

#[no_mangle]
pub extern "C" fn FT_MulFix(a: FT_Long, b: FT_Long) -> FT_Fixed {
    mul_fix_i64(a as i64, b as i64) as FT_Fixed
}

#[no_mangle]
pub unsafe extern "C" fn FT_Outline_Decompose(
    outline: *mut FT_Outline,
    func_interface: *const FT_Outline_Funcs,
    user: *mut c_void,
) -> FT_Error {
    if outline.is_null() || func_interface.is_null() {
        return FT_ERR_INVALID_ARGUMENT;
    }
    let n_cnt = (*outline).n_contours;
    let n_pts = (*outline).n_points;
    if n_cnt < 0 || n_pts < 0 {
        return FT_ERR_INVALID_OUTLINE;
    }
    if n_cnt == 0 || n_pts == 0 {
        return FT_ERR_OK;
    }
    if (*outline).points.is_null() || (*outline).tags.is_null() || (*outline).contours.is_null() {
        return FT_ERR_INVALID_OUTLINE;
    }

    let pts_raw = core::slice::from_raw_parts((*outline).points, n_pts as usize);
    let tags_raw = core::slice::from_raw_parts((*outline).tags as *const u8, n_pts as usize);
    let cnt_raw = core::slice::from_raw_parts((*outline).contours, n_cnt as usize);
    let pts: Vec<(i64, i64)> = pts_raw.iter().map(|v| (v.x as i64, v.y as i64)).collect();

    let shift = (*func_interface).shift.clamp(0, 30) as u32;
    let delta = (*func_interface).delta as i64;
    let Ok(steps) = decompose_outline_steps(&pts, tags_raw, cnt_raw, shift, delta) else {
        return FT_ERR_INVALID_OUTLINE;
    };

    for step in steps {
        let rc = match step {
            OutlineStep::MoveTo(x, y) => {
                let Some(cb) = (*func_interface).move_to else {
                    return FT_ERR_INVALID_ARGUMENT;
                };
                let to = FT_Vector {
                    x: x as FT_Pos,
                    y: y as FT_Pos,
                };
                cb(&to, user)
            }
            OutlineStep::LineTo(x, y) => {
                let Some(cb) = (*func_interface).line_to else {
                    return FT_ERR_INVALID_ARGUMENT;
                };
                let to = FT_Vector {
                    x: x as FT_Pos,
                    y: y as FT_Pos,
                };
                cb(&to, user)
            }
            OutlineStep::ConicTo(cx, cy, x, y) => {
                let Some(cb) = (*func_interface).conic_to else {
                    return FT_ERR_INVALID_ARGUMENT;
                };
                let ctrl = FT_Vector {
                    x: cx as FT_Pos,
                    y: cy as FT_Pos,
                };
                let to = FT_Vector {
                    x: x as FT_Pos,
                    y: y as FT_Pos,
                };
                cb(&ctrl, &to, user)
            }
            OutlineStep::CubicTo(c1x, c1y, c2x, c2y, x, y) => {
                let Some(cb) = (*func_interface).cubic_to else {
                    return FT_ERR_INVALID_ARGUMENT;
                };
                let c1 = FT_Vector {
                    x: c1x as FT_Pos,
                    y: c1y as FT_Pos,
                };
                let c2 = FT_Vector {
                    x: c2x as FT_Pos,
                    y: c2y as FT_Pos,
                };
                let to = FT_Vector {
                    x: x as FT_Pos,
                    y: y as FT_Pos,
                };
                cb(&c1, &c2, &to, user)
            }
        };
        if rc != 0 {
            return rc;
        }
    }
    let _ = CURVE_TAG_CUBIC;
    FT_ERR_OK
}

#[no_mangle]
pub unsafe extern "C" fn FT_Outline_Get_CBox(outline: *const FT_Outline, acbox: *mut FT_BBox) {
    if acbox.is_null() {
        return;
    }
    if outline.is_null() || (*outline).n_points <= 0 || (*outline).points.is_null() {
        *acbox = FT_BBox::default();
        return;
    }
    let pts = core::slice::from_raw_parts((*outline).points, (*outline).n_points as usize);
    let mut x_min = pts[0].x;
    let mut y_min = pts[0].y;
    let mut x_max = pts[0].x;
    let mut y_max = pts[0].y;
    for p in &pts[1..] {
        x_min = x_min.min(p.x);
        y_min = y_min.min(p.y);
        x_max = x_max.max(p.x);
        y_max = y_max.max(p.y);
    }
    *acbox = FT_BBox {
        xMin: x_min,
        yMin: y_min,
        xMax: x_max,
        yMax: y_max,
    };
}

#[no_mangle]
pub unsafe extern "C" fn FT_Outline_Translate(outline: *const FT_Outline, xOffset: FT_Pos, yOffset: FT_Pos) {
    if outline.is_null() || (*outline).n_points <= 0 || (*outline).points.is_null() {
        return;
    }
    let pts = core::slice::from_raw_parts_mut((*outline).points, (*outline).n_points as usize);
    for p in pts {
        p.x = p.x.saturating_add(xOffset);
        p.y = p.y.saturating_add(yOffset);
    }
}

#[no_mangle]
pub unsafe extern "C" fn FT_Outline_Transform(outline: *const FT_Outline, matrix: *const FT_Matrix) {
    if outline.is_null() || matrix.is_null() || (*outline).n_points <= 0 || (*outline).points.is_null() {
        return;
    }
    let m = &*matrix;
    let pts = core::slice::from_raw_parts_mut((*outline).points, (*outline).n_points as usize);
    for p in pts {
        let nx = mul_fix_i64(p.x as i64, m.xx as i64) + mul_fix_i64(p.y as i64, m.xy as i64);
        let ny = mul_fix_i64(p.x as i64, m.yx as i64) + mul_fix_i64(p.y as i64, m.yy as i64);
        p.x = nx as FT_Pos;
        p.y = ny as FT_Pos;
    }
}

#[no_mangle]
pub unsafe extern "C" fn FT_Get_Glyph(slot: FT_GlyphSlot, aglyph: *mut FT_Glyph) -> FT_Error {
    if slot.is_null() || aglyph.is_null() {
        return FT_ERR_INVALID_HANDLE;
    }
    *aglyph = ptr::null_mut();
    let root_adv = FT_Vector {
        x: ((*slot).advance.x << 10) as FT_Pos,
        y: ((*slot).advance.y << 10) as FT_Pos,
    };

    if (*slot).format == FT_GLYPH_FORMAT_BITMAP {
        let byte_len = ((*slot).bitmap.rows as usize) * ((*slot).bitmap.pitch.unsigned_abs() as usize);
        let mut owned_buf = if byte_len > 0 && !(*slot).bitmap.buffer.is_null() {
            core::slice::from_raw_parts((*slot).bitmap.buffer, byte_len).to_vec()
        } else {
            Vec::new()
        };
        let buf_ptr = if owned_buf.is_empty() {
            ptr::null_mut()
        } else {
            owned_buf.as_mut_ptr()
        };
        let mut bmp = (*slot).bitmap;
        bmp.buffer = buf_ptr;
        let g = Box::new(StandaloneBitmapGlyph {
            pub_rec: FT_BitmapGlyphRec {
                root: FT_GlyphRec {
                    library: (*slot).library,
                    clazz: &raw const BITMAP_GLYPH_CLASS as *const c_void,
                    format: FT_GLYPH_FORMAT_BITMAP,
                    advance: root_adv,
                },
                left: (*slot).bitmap_left,
                top: (*slot).bitmap_top,
                bitmap: bmp,
            },
            owned_buf,
        });
        *aglyph = Box::into_raw(g) as FT_Glyph;
        return FT_ERR_OK;
    }

    if (*slot).format == FT_GLYPH_FORMAT_OUTLINE {
        let n_pts = (*slot).outline.n_points.max(0) as usize;
        let n_cnt = (*slot).outline.n_contours.max(0) as usize;
        let mut owned_points = if n_pts > 0 && !(*slot).outline.points.is_null() {
            core::slice::from_raw_parts((*slot).outline.points, n_pts).to_vec()
        } else {
            Vec::new()
        };
        let mut owned_tags = if n_pts > 0 && !(*slot).outline.tags.is_null() {
            core::slice::from_raw_parts((*slot).outline.tags, n_pts).to_vec()
        } else {
            Vec::new()
        };
        let mut owned_contours = if n_cnt > 0 && !(*slot).outline.contours.is_null() {
            core::slice::from_raw_parts((*slot).outline.contours, n_cnt).to_vec()
        } else {
            Vec::new()
        };
        let outline = FT_Outline {
            n_contours: owned_contours.len() as c_short,
            n_points: owned_points.len() as c_short,
            points: if owned_points.is_empty() {
                ptr::null_mut()
            } else {
                owned_points.as_mut_ptr()
            },
            tags: if owned_tags.is_empty() {
                ptr::null_mut()
            } else {
                owned_tags.as_mut_ptr()
            },
            contours: if owned_contours.is_empty() {
                ptr::null_mut()
            } else {
                owned_contours.as_mut_ptr()
            },
            flags: (*slot).outline.flags,
        };
        let g = Box::new(StandaloneOutlineGlyph {
            pub_rec: FT_OutlineGlyphRec {
                root: FT_GlyphRec {
                    library: (*slot).library,
                    clazz: &raw const OUTLINE_GLYPH_CLASS as *const c_void,
                    format: FT_GLYPH_FORMAT_OUTLINE,
                    advance: root_adv,
                },
                outline,
            },
            owned_points,
            owned_tags,
            owned_contours,
        });
        *aglyph = Box::into_raw(g) as FT_Glyph;
        return FT_ERR_OK;
    }

    FT_ERR_INVALID_GLYPH_FORMAT
}

#[no_mangle]
pub unsafe extern "C" fn FT_Glyph_To_Bitmap(
    the_glyph: *mut FT_Glyph,
    render_mode: c_uint,
    origin: *mut FT_Vector,
    destroy: FT_Bool,
) -> FT_Error {
    if the_glyph.is_null() || (*the_glyph).is_null() {
        return FT_ERR_INVALID_HANDLE;
    }
    let cur = *the_glyph;
    if (*cur).format == FT_GLYPH_FORMAT_BITMAP {
        return FT_ERR_OK;
    }
    if (*cur).format != FT_GLYPH_FORMAT_OUTLINE || (*cur).clazz != (&raw const OUTLINE_GLYPH_CLASS as *const c_void) {
        return FT_ERR_INVALID_GLYPH_FORMAT;
    }

    let og = &*(cur as *const StandaloneOutlineGlyph);
    let (ox, oy) = if origin.is_null() {
        (0i64, 0i64)
    } else {
        ((*origin).x as i64, (*origin).y as i64)
    };
    let pts: Vec<(i64, i64)> = og
        .owned_points
        .iter()
        .map(|p| ((p.x as i64) + ox, (p.y as i64) + oy))
        .collect();
    let tags: Vec<u8> = og.owned_tags.iter().map(|&t| t as u8).collect();
    let even_odd = (og.pub_rec.outline.flags & FT_OUTLINE_EVEN_ODD_FILL) != 0;
    let mono = render_mode == FT_RENDER_MODE_MONO;
    let Ok(bmp) = rasterize_outline(&pts, &tags, &og.owned_contours, even_odd, mono) else {
        return FT_ERR_INVALID_OUTLINE;
    };

    let mut owned_buf = bmp.buffer;
    let buf_ptr = if owned_buf.is_empty() {
        ptr::null_mut()
    } else {
        owned_buf.as_mut_ptr()
    };
    let bg = Box::new(StandaloneBitmapGlyph {
        pub_rec: FT_BitmapGlyphRec {
            root: FT_GlyphRec {
                library: (*cur).library,
                clazz: &raw const BITMAP_GLYPH_CLASS as *const c_void,
                format: FT_GLYPH_FORMAT_BITMAP,
                advance: (*cur).advance,
            },
            left: bmp.left,
            top: bmp.top,
            bitmap: FT_Bitmap {
                rows: bmp.rows,
                width: bmp.width,
                pitch: bmp.pitch,
                buffer: buf_ptr,
                num_grays: if mono { 2 } else { 256 },
                pixel_mode: if mono { FT_PIXEL_MODE_MONO } else { FT_PIXEL_MODE_GRAY },
                palette_mode: 0,
                palette: ptr::null_mut(),
            },
        },
        owned_buf,
    });

    if destroy != 0 {
        FT_Done_Glyph(cur);
    }
    *the_glyph = Box::into_raw(bg) as FT_Glyph;
    FT_ERR_OK
}

#[no_mangle]
pub unsafe extern "C" fn FT_Done_Glyph(glyph: FT_Glyph) {
    if glyph.is_null() {
        return;
    }
    if (*glyph).clazz == (&raw const BITMAP_GLYPH_CLASS as *const c_void) {
        drop(Box::from_raw(glyph as *mut StandaloneBitmapGlyph));
    } else if (*glyph).clazz == (&raw const OUTLINE_GLYPH_CLASS as *const c_void) {
        drop(Box::from_raw(glyph as *mut StandaloneOutlineGlyph));
    }
}
