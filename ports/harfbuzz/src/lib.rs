#![cfg_attr(target_os = "none", no_std)]
#![allow(non_snake_case, non_camel_case_types)]
//! First-party `#![no_std]` + `alloc` Rust OpenType text shaping engine implementing the
//! HarfBuzz 9.0.0 C ABI (`ports/harfbuzz/`, `libharfbuzz.a`, `<harfbuzz/hb.h>`) for MIND Core
//! ports (`650-DEV-0012`).

extern crate alloc;

pub mod ot;

use alloc::boxed::Box;
use alloc::collections::BTreeMap;
use alloc::string::String;
use alloc::vec::Vec;
use core::ffi::{c_char, c_float, c_int, c_long, c_short, c_uchar, c_uint, c_ulong, c_ushort, c_void};
use core::ptr;
use ot::{
    hb_tag, parse_sfnt_directory, scale_design, script_for_codepoint, script_horizontal_direction,
    shape_items, FeatureSpec, GlyphItem, OtFaceMetrics, HB_DIRECTION_BTT, HB_DIRECTION_INVALID,
    HB_DIRECTION_LTR, HB_DIRECTION_RTL, HB_DIRECTION_TTB, HB_SCRIPT_COMMON, HB_SCRIPT_INHERITED,
    HB_SCRIPT_INVALID, HB_SCRIPT_LATIN, HB_SCRIPT_UNKNOWN,
};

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

extern "C" {
    fn fopen(path: *const c_char, mode: *const c_char) -> *mut c_void;
    fn fread(ptr: *mut c_void, size: usize, nmemb: usize, stream: *mut c_void) -> usize;
    fn fseek(stream: *mut c_void, offset: c_long, whence: c_int) -> c_int;
    fn ftell(stream: *mut c_void) -> c_long;
    fn fclose(stream: *mut c_void) -> c_int;
}

pub type hb_bool_t = c_int;
pub type hb_codepoint_t = u32;
pub type hb_position_t = i32;
pub type hb_mask_t = u32;
pub type hb_tag_t = u32;
pub type hb_direction_t = u32;
pub type hb_script_t = u32;
pub type hb_destroy_func_t = Option<unsafe extern "C" fn(*mut c_void)>;
pub type hb_reference_table_func_t =
    Option<unsafe extern "C" fn(*mut hb_face_t, hb_tag_t, *mut c_void) -> *mut hb_blob_t>;

#[repr(C)]
pub struct hb_language_impl_t {
    bytes: Vec<u8>, // NUL-terminated lowercase tag
}

pub type hb_language_t = *const hb_language_impl_t;

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct hb_glyph_info_t {
    pub codepoint: hb_codepoint_t,
    pub mask: hb_mask_t,
    pub cluster: u32,
    pub var1: u32,
    pub var2: u32,
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct hb_glyph_position_t {
    pub x_advance: hb_position_t,
    pub y_advance: hb_position_t,
    pub x_offset: hb_position_t,
    pub y_offset: hb_position_t,
    pub var: u32,
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct hb_font_extents_t {
    pub ascender: hb_position_t,
    pub descender: hb_position_t,
    pub line_gap: hb_position_t,
    pub reserved9: hb_position_t,
    pub reserved8: hb_position_t,
    pub reserved7: hb_position_t,
    pub reserved6: hb_position_t,
    pub reserved5: hb_position_t,
    pub reserved4: hb_position_t,
    pub reserved3: hb_position_t,
    pub reserved2: hb_position_t,
    pub reserved1: hb_position_t,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct hb_feature_t {
    pub tag: hb_tag_t,
    pub value: u32,
    pub start: c_uint,
    pub end: c_uint,
}

unsafe fn read_str_bytes<'a>(s: *const c_char, len: c_int) -> &'a [u8] {
    if s.is_null() || len == 0 {
        return &[];
    }
    let b = s as *const u8;
    if len > 0 {
        return core::slice::from_raw_parts(b, len as usize);
    }
    let mut n = 0usize;
    while *b.add(n) != 0 {
        n += 1;
    }
    core::slice::from_raw_parts(b, n)
}

// ============================================================================
// Version, Direction, Script, & Language Helpers
// ============================================================================

#[no_mangle]
pub unsafe extern "C" fn hb_version(
    major: *mut c_uint,
    minor: *mut c_uint,
    micro: *mut c_uint,
) {
    if !major.is_null() {
        *major = 9;
    }
    if !minor.is_null() {
        *minor = 0;
    }
    if !micro.is_null() {
        *micro = 0;
    }
}

#[no_mangle]
pub extern "C" fn hb_version_string() -> *const c_char {
    b"9.0.0\0".as_ptr() as *const c_char
}

#[no_mangle]
pub extern "C" fn hb_version_atleast(
    major: c_uint,
    minor: c_uint,
    micro: c_uint,
) -> hb_bool_t {
    hb_bool_t::from((major, minor, micro) <= (9, 0, 0))
}

#[no_mangle]
pub unsafe extern "C" fn hb_direction_from_string(
    str_ptr: *const c_char,
    len: c_int,
) -> hb_direction_t {
    let bytes = read_str_bytes(str_ptr, len);
    let Some(&first) = bytes.first() else {
        return HB_DIRECTION_INVALID;
    };
    match first.to_ascii_lowercase() {
        b'l' => HB_DIRECTION_LTR,
        b'r' => HB_DIRECTION_RTL,
        b't' => HB_DIRECTION_TTB,
        b'b' => HB_DIRECTION_BTT,
        _ => HB_DIRECTION_INVALID,
    }
}

#[no_mangle]
pub extern "C" fn hb_direction_to_string(direction: hb_direction_t) -> *const c_char {
    let s: &'static [u8] = match direction {
        HB_DIRECTION_LTR => b"ltr\0",
        HB_DIRECTION_RTL => b"rtl\0",
        HB_DIRECTION_TTB => b"ttb\0",
        HB_DIRECTION_BTT => b"btt\0",
        _ => b"invalid\0",
    };
    s.as_ptr() as *const c_char
}

#[no_mangle]
pub extern "C" fn hb_script_from_iso15924_tag(tag: hb_tag_t) -> hb_script_t {
    if tag == 0 {
        return HB_SCRIPT_INVALID;
    }
    let b0 = ((tag >> 24) as u8).to_ascii_uppercase();
    let b1 = ((tag >> 16) as u8).to_ascii_lowercase();
    let b2 = ((tag >> 8) as u8).to_ascii_lowercase();
    let b3 = (tag as u8).to_ascii_lowercase();
    hb_tag(b0, b1, b2, b3)
}

#[no_mangle]
pub unsafe extern "C" fn hb_script_from_string(
    str_ptr: *const c_char,
    len: c_int,
) -> hb_script_t {
    let bytes = read_str_bytes(str_ptr, len);
    if bytes.is_empty() {
        return HB_SCRIPT_INVALID;
    }
    let mut t = [b' '; 4];
    for (i, &b) in bytes.iter().take(4).enumerate() {
        t[i] = b;
    }
    hb_script_from_iso15924_tag(hb_tag(t[0], t[1], t[2], t[3]))
}

#[no_mangle]
pub extern "C" fn hb_script_to_iso15924_tag(script: hb_script_t) -> hb_tag_t {
    if script == HB_SCRIPT_INVALID {
        0
    } else {
        script
    }
}

#[no_mangle]
pub extern "C" fn hb_script_get_horizontal_direction(script: hb_script_t) -> hb_direction_t {
    script_horizontal_direction(script)
}

// Single-threaded interned language table (`ports/posix/` is single-threaded on ABI 46;
// guarded cleanly inside a helper module).
static mut LANG_INTERN: Option<Vec<Box<hb_language_impl_t>>> = None;

#[no_mangle]
pub unsafe extern "C" fn hb_language_from_string(
    str_ptr: *const c_char,
    len: c_int,
) -> hb_language_t {
    let raw = read_str_bytes(str_ptr, len);
    if raw.is_empty() {
        return ptr::null();
    }
    let mut norm = Vec::with_capacity(raw.len() + 1);
    for &b in raw {
        if b == 0 {
            break;
        }
        norm.push(if b == b'_' {
            b'-'
        } else {
            b.to_ascii_lowercase()
        });
    }
    if norm.is_empty() {
        return ptr::null();
    }
    norm.push(0);

    let list_ptr = &raw mut LANG_INTERN;
    if (*list_ptr).is_none() {
        *list_ptr = Some(Vec::new());
    }
    let list = (*list_ptr).as_mut().unwrap();
    for entry in list.iter() {
        if entry.bytes == norm {
            return entry.as_ref() as *const hb_language_impl_t;
        }
    }
    let boxed = Box::new(hb_language_impl_t { bytes: norm });
    let ptr_out = boxed.as_ref() as *const hb_language_impl_t;
    list.push(boxed);
    ptr_out
}

#[no_mangle]
pub unsafe extern "C" fn hb_language_to_string(language: hb_language_t) -> *const c_char {
    if language.is_null() {
        return ptr::null();
    }
    (*language).bytes.as_ptr() as *const c_char
}

#[no_mangle]
pub unsafe extern "C" fn hb_language_get_default() -> hb_language_t {
    hb_language_from_string(b"en\0".as_ptr() as *const c_char, 2)
}

// ============================================================================
// `hb_blob_t`
// ============================================================================

enum BlobStorage {
    Empty,
    Owned(Vec<u8>),
    Borrowed(*const u8, usize),
}

pub struct hb_blob_t {
    refcount: usize,
    immutable_singleton: bool,
    storage: BlobStorage,
    user_data: *mut c_void,
    destroy: hb_destroy_func_t,
}

static mut EMPTY_BLOB: hb_blob_t = hb_blob_t {
    refcount: 1,
    immutable_singleton: true,
    storage: BlobStorage::Empty,
    user_data: ptr::null_mut(),
    destroy: None,
};

#[no_mangle]
pub extern "C" fn hb_blob_get_empty() -> *mut hb_blob_t {
    &raw mut EMPTY_BLOB
}

#[no_mangle]
pub unsafe extern "C" fn hb_blob_create(
    data: *const c_char,
    length: c_uint,
    mode: c_uint,
    user_data: *mut c_void,
    destroy: hb_destroy_func_t,
) -> *mut hb_blob_t {
    if data.is_null() || length == 0 {
        if let Some(d) = destroy {
            d(user_data);
        }
        return hb_blob_get_empty();
    }
    let slice = core::slice::from_raw_parts(data as *const u8, length as usize);
    // Mode 0 (`HB_MEMORY_MODE_DUPLICATE`) copies immediately; borrowed modes reference caller buffer.
    let (storage, ud, dfn) = if mode == 0 {
        let vec = slice.to_vec();
        if let Some(d) = destroy {
            d(user_data);
        }
        (BlobStorage::Owned(vec), ptr::null_mut(), None)
    } else {
        (BlobStorage::Borrowed(data as *const u8, length as usize), user_data, destroy)
    };
    Box::into_raw(Box::new(hb_blob_t {
        refcount: 1,
        immutable_singleton: false,
        storage,
        user_data: ud,
        destroy: dfn,
    }))
}

#[no_mangle]
pub unsafe extern "C" fn hb_blob_create_from_file_or_fail(
    file_name: *const c_char,
) -> *mut hb_blob_t {
    if file_name.is_null() {
        return ptr::null_mut();
    }
    let fp = fopen(file_name, b"rb\0".as_ptr() as *const c_char);
    if fp.is_null() {
        return ptr::null_mut();
    }
    if fseek(fp, 0, 2) != 0 {
        let _ = fclose(fp);
        return ptr::null_mut();
    }
    let sz = ftell(fp);
    if sz < 0 || fseek(fp, 0, 0) != 0 {
        let _ = fclose(fp);
        return ptr::null_mut();
    }
    let len = sz as usize;
    let mut buf = alloc::vec![0u8; len];
    if len > 0 {
        let got = fread(buf.as_mut_ptr() as *mut c_void, 1, len, fp);
        if got != len {
            let _ = fclose(fp);
            return ptr::null_mut();
        }
    }
    let _ = fclose(fp);
    Box::into_raw(Box::new(hb_blob_t {
        refcount: 1,
        immutable_singleton: false,
        storage: BlobStorage::Owned(buf),
        user_data: ptr::null_mut(),
        destroy: None,
    }))
}

#[no_mangle]
pub unsafe extern "C" fn hb_blob_create_from_file(file_name: *const c_char) -> *mut hb_blob_t {
    let b = hb_blob_create_from_file_or_fail(file_name);
    if b.is_null() {
        hb_blob_get_empty()
    } else {
        b
    }
}

#[no_mangle]
pub unsafe extern "C" fn hb_blob_reference(blob: *mut hb_blob_t) -> *mut hb_blob_t {
    if !blob.is_null() && !(*blob).immutable_singleton {
        (*blob).refcount = (*blob).refcount.saturating_add(1);
    }
    blob
}

#[no_mangle]
pub unsafe extern "C" fn hb_blob_destroy(blob: *mut hb_blob_t) {
    if blob.is_null() || (*blob).immutable_singleton {
        return;
    }
    if (*blob).refcount > 1 {
        (*blob).refcount -= 1;
        return;
    }
    let b = Box::from_raw(blob);
    if let Some(d) = b.destroy {
        d(b.user_data);
    }
}

#[no_mangle]
pub unsafe extern "C" fn hb_blob_get_length(blob: *mut hb_blob_t) -> c_uint {
    if blob.is_null() {
        return 0;
    }
    let b = &*blob;
    match &b.storage {
        BlobStorage::Empty => 0,
        BlobStorage::Owned(v) => v.len() as c_uint,
        BlobStorage::Borrowed(_, len) => *len as c_uint,
    }
}

#[no_mangle]
pub unsafe extern "C" fn hb_blob_get_data(
    blob: *mut hb_blob_t,
    length: *mut c_uint,
) -> *const c_char {
    if blob.is_null() {
        if !length.is_null() {
            *length = 0;
        }
        return ptr::null();
    }
    let b = &*blob;
    let (ptr_out, len_out) = match &b.storage {
        BlobStorage::Empty => (ptr::null(), 0usize),
        BlobStorage::Owned(v) => (
            if v.is_empty() { ptr::null() } else { v.as_ptr() },
            v.len(),
        ),
        BlobStorage::Borrowed(p, l) => (*p, *l),
    };
    if !length.is_null() {
        *length = len_out as c_uint;
    }
    ptr_out as *const c_char
}

// ============================================================================
// `hb_face_t`
// ============================================================================

pub struct hb_face_t {
    refcount: usize,
    immutable_singleton: bool,
    tables: BTreeMap<u32, Vec<u8>>,
    table_func: hb_reference_table_func_t,
    user_data: *mut c_void,
    destroy: hb_destroy_func_t,
    metrics: OtFaceMetrics,
}

fn empty_metrics() -> OtFaceMetrics {
    OtFaceMetrics {
        upem: 1000,
        num_glyphs: 0,
        ascender: 800,
        descender: -200,
        line_gap: 0,
        h_advances: Vec::new(),
        cmap: BTreeMap::new(),
        kern_pairs: BTreeMap::new(),
        gdef: None,
        gsub: None,
        gpos: None,
    }
}

#[no_mangle]
pub extern "C" fn hb_face_get_empty() -> *mut hb_face_t {
    static mut EMPTY_FACE_PTR: *mut hb_face_t = ptr::null_mut();
    unsafe {
        let slot = &raw mut EMPTY_FACE_PTR;
        if (*slot).is_null() {
            *slot = Box::into_raw(Box::new(hb_face_t {
                refcount: 1,
                immutable_singleton: true,
                tables: BTreeMap::new(),
                table_func: None,
                user_data: ptr::null_mut(),
                destroy: None,
                metrics: empty_metrics(),
            }));
        }
        *slot
    }
}

#[no_mangle]
pub unsafe extern "C" fn hb_face_create(blob: *mut hb_blob_t, index: c_uint) -> *mut hb_face_t {
    if blob.is_null() {
        return hb_face_get_empty();
    }
    let mut len: c_uint = 0;
    let data_ptr = hb_blob_get_data(blob, &mut len);
    if data_ptr.is_null() || len == 0 {
        return hb_face_get_empty();
    }
    let slice = core::slice::from_raw_parts(data_ptr as *const u8, len as usize);
    let tables = parse_sfnt_directory(slice, index);
    let metrics = OtFaceMetrics::from_table_loader(|tag| tables.get(&tag).cloned());
    Box::into_raw(Box::new(hb_face_t {
        refcount: 1,
        immutable_singleton: false,
        tables,
        table_func: None,
        user_data: ptr::null_mut(),
        destroy: None,
        metrics,
    }))
}

#[no_mangle]
pub unsafe extern "C" fn hb_face_create_for_tables(
    reference_table_func: hb_reference_table_func_t,
    user_data: *mut c_void,
    destroy: hb_destroy_func_t,
) -> *mut hb_face_t {
    let face_ptr = Box::into_raw(Box::new(hb_face_t {
        refcount: 1,
        immutable_singleton: false,
        tables: BTreeMap::new(),
        table_func: reference_table_func,
        user_data,
        destroy,
        metrics: empty_metrics(),
    }));
    if let Some(cb) = reference_table_func {
        let metrics = OtFaceMetrics::from_table_loader(|tag| {
            let b = cb(face_ptr, tag, user_data);
            if b.is_null() {
                return None;
            }
            let mut blen: c_uint = 0;
            let bptr = hb_blob_get_data(b, &mut blen);
            let res = if !bptr.is_null() && blen > 0 {
                Some(core::slice::from_raw_parts(bptr as *const u8, blen as usize).to_vec())
            } else {
                None
            };
            hb_blob_destroy(b);
            res
        });
        (*face_ptr).metrics = metrics;
    }
    face_ptr
}

#[no_mangle]
pub unsafe extern "C" fn hb_face_reference(face: *mut hb_face_t) -> *mut hb_face_t {
    if !face.is_null() && !(*face).immutable_singleton {
        (*face).refcount = (*face).refcount.saturating_add(1);
    }
    face
}

#[no_mangle]
pub unsafe extern "C" fn hb_face_destroy(face: *mut hb_face_t) {
    if face.is_null() || (*face).immutable_singleton {
        return;
    }
    if (*face).refcount > 1 {
        (*face).refcount -= 1;
        return;
    }
    let f = Box::from_raw(face);
    if let Some(d) = f.destroy {
        d(f.user_data);
    }
}

#[no_mangle]
pub unsafe extern "C" fn hb_face_get_glyph_count(face: *const hb_face_t) -> c_uint {
    if face.is_null() {
        return 0;
    }
    (*face).metrics.num_glyphs
}

#[no_mangle]
pub unsafe extern "C" fn hb_face_set_glyph_count(face: *mut hb_face_t, glyph_count: c_uint) {
    if !face.is_null() && !(*face).immutable_singleton {
        (*face).metrics.num_glyphs = glyph_count;
    }
}

#[no_mangle]
pub unsafe extern "C" fn hb_face_get_upem(face: *const hb_face_t) -> c_uint {
    if face.is_null() {
        return 1000;
    }
    (*face).metrics.upem
}

#[no_mangle]
pub unsafe extern "C" fn hb_face_set_upem(face: *mut hb_face_t, upem: c_uint) {
    if !face.is_null() && !(*face).immutable_singleton && upem >= 16 {
        (*face).metrics.upem = upem;
    }
}

#[no_mangle]
pub unsafe extern "C" fn hb_face_reference_table(
    face: *const hb_face_t,
    tag: hb_tag_t,
) -> *mut hb_blob_t {
    if face.is_null() {
        return hb_blob_get_empty();
    }
    let f = &*face;
    if let Some(vec) = f.tables.get(&tag) {
        return hb_blob_create(
            vec.as_ptr() as *const c_char,
            vec.len() as c_uint,
            0,
            ptr::null_mut(),
            None,
        );
    }
    if let Some(cb) = f.table_func {
        let b = cb(face as *mut hb_face_t, tag, f.user_data);
        if !b.is_null() {
            return b;
        }
    }
    hb_blob_get_empty()
}

// ============================================================================
// `hb_font_t`
// ============================================================================

pub struct hb_font_t {
    refcount: usize,
    immutable_singleton: bool,
    face: *mut hb_face_t,
    x_scale: c_int,
    y_scale: c_int,
    x_ppem: c_uint,
    y_ppem: c_uint,
    ptem: c_float,
    ft_face: *mut FT_FaceRec,
    ft_destroy: hb_destroy_func_t,
    ft_load_flags: c_int,
}

#[no_mangle]
pub extern "C" fn hb_font_get_empty() -> *mut hb_font_t {
    static mut EMPTY_FONT_PTR: *mut hb_font_t = ptr::null_mut();
    unsafe {
        let slot = &raw mut EMPTY_FONT_PTR;
        if (*slot).is_null() {
            let ef = hb_face_get_empty();
            *slot = Box::into_raw(Box::new(hb_font_t {
                refcount: 1,
                immutable_singleton: true,
                face: ef,
                x_scale: 1000,
                y_scale: 1000,
                x_ppem: 0,
                y_ppem: 0,
                ptem: 0.0,
                ft_face: ptr::null_mut(),
                ft_destroy: None,
                ft_load_flags: 0,
            }));
        }
        *slot
    }
}

#[no_mangle]
pub unsafe extern "C" fn hb_font_create(face: *mut hb_face_t) -> *mut hb_font_t {
    let f = if face.is_null() {
        hb_face_get_empty()
    } else {
        hb_face_reference(face)
    };
    let upem = (*f).metrics.upem as c_int;
    Box::into_raw(Box::new(hb_font_t {
        refcount: 1,
        immutable_singleton: false,
        face: f,
        x_scale: upem,
        y_scale: upem,
        x_ppem: 0,
        y_ppem: 0,
        ptem: 0.0,
        ft_face: ptr::null_mut(),
        ft_destroy: None,
        ft_load_flags: 0,
    }))
}

#[no_mangle]
pub unsafe extern "C" fn hb_font_create_sub_font(parent: *mut hb_font_t) -> *mut hb_font_t {
    if parent.is_null() {
        return hb_font_get_empty();
    }
    let p = &*parent;
    let f = hb_face_reference(p.face);
    Box::into_raw(Box::new(hb_font_t {
        refcount: 1,
        immutable_singleton: false,
        face: f,
        x_scale: p.x_scale,
        y_scale: p.y_scale,
        x_ppem: p.x_ppem,
        y_ppem: p.y_ppem,
        ptem: p.ptem,
        ft_face: p.ft_face,
        ft_destroy: None,
        ft_load_flags: p.ft_load_flags,
    }))
}

#[no_mangle]
pub unsafe extern "C" fn hb_font_reference(font: *mut hb_font_t) -> *mut hb_font_t {
    if !font.is_null() && !(*font).immutable_singleton {
        (*font).refcount = (*font).refcount.saturating_add(1);
    }
    font
}

#[no_mangle]
pub unsafe extern "C" fn hb_font_destroy(font: *mut hb_font_t) {
    if font.is_null() || (*font).immutable_singleton {
        return;
    }
    if (*font).refcount > 1 {
        (*font).refcount -= 1;
        return;
    }
    let f = Box::from_raw(font);
    if let Some(d) = f.ft_destroy {
        if !f.ft_face.is_null() {
            d(f.ft_face as *mut c_void);
        }
    }
    hb_face_destroy(f.face);
}

#[no_mangle]
pub unsafe extern "C" fn hb_font_get_face(font: *mut hb_font_t) -> *mut hb_face_t {
    if font.is_null() {
        return hb_face_get_empty();
    }
    (*font).face
}

#[no_mangle]
pub unsafe extern "C" fn hb_font_set_scale(font: *mut hb_font_t, x_scale: c_int, y_scale: c_int) {
    if !font.is_null() && !(*font).immutable_singleton {
        (*font).x_scale = x_scale;
        (*font).y_scale = y_scale;
    }
}

#[no_mangle]
pub unsafe extern "C" fn hb_font_get_scale(
    font: *mut hb_font_t,
    x_scale: *mut c_int,
    y_scale: *mut c_int,
) {
    let (xs, ys) = if font.is_null() {
        (0, 0)
    } else {
        ((*font).x_scale, (*font).y_scale)
    };
    if !x_scale.is_null() {
        *x_scale = xs;
    }
    if !y_scale.is_null() {
        *y_scale = ys;
    }
}

#[no_mangle]
pub unsafe extern "C" fn hb_font_set_ppem(font: *mut hb_font_t, x_ppem: c_uint, y_ppem: c_uint) {
    if !font.is_null() && !(*font).immutable_singleton {
        (*font).x_ppem = x_ppem;
        (*font).y_ppem = y_ppem;
    }
}

#[no_mangle]
pub unsafe extern "C" fn hb_font_get_ppem(
    font: *mut hb_font_t,
    x_ppem: *mut c_uint,
    y_ppem: *mut c_uint,
) {
    let (xp, yp) = if font.is_null() {
        (0, 0)
    } else {
        ((*font).x_ppem, (*font).y_ppem)
    };
    if !x_ppem.is_null() {
        *x_ppem = xp;
    }
    if !y_ppem.is_null() {
        *y_ppem = yp;
    }
}

#[no_mangle]
pub unsafe extern "C" fn hb_font_set_ptem(font: *mut hb_font_t, ptem: c_float) {
    if !font.is_null() && !(*font).immutable_singleton {
        (*font).ptem = ptem;
    }
}

#[no_mangle]
pub unsafe extern "C" fn hb_font_get_ptem(font: *mut hb_font_t) -> c_float {
    if font.is_null() {
        0.0
    } else {
        (*font).ptem
    }
}

#[no_mangle]
pub unsafe extern "C" fn hb_font_get_nominal_glyph(
    font: *mut hb_font_t,
    unicode: hb_codepoint_t,
    glyph: *mut hb_codepoint_t,
) -> hb_bool_t {
    if font.is_null() || (*font).face.is_null() {
        if !glyph.is_null() {
            *glyph = 0;
        }
        return 0;
    }
    let face = &*(*font).face;
    match face.metrics.nominal_glyph(unicode) {
        Some(gid) => {
            if !glyph.is_null() {
                *glyph = gid;
            }
            1
        }
        None => {
            if !glyph.is_null() {
                *glyph = 0;
            }
            0
        }
    }
}

#[no_mangle]
pub unsafe extern "C" fn hb_font_get_glyph_h_advance(
    font: *mut hb_font_t,
    glyph: hb_codepoint_t,
) -> hb_position_t {
    if font.is_null() || (*font).face.is_null() {
        return 0;
    }
    let f = &*font;
    let face = &*f.face;
    scale_design(
        face.metrics.unscaled_h_advance(glyph),
        f.x_scale,
        face.metrics.upem,
    )
}

#[no_mangle]
pub unsafe extern "C" fn hb_font_get_h_extents(
    font: *mut hb_font_t,
    extents: *mut hb_font_extents_t,
) -> hb_bool_t {
    if font.is_null() || (*font).face.is_null() || extents.is_null() {
        return 0;
    }
    let f = &*font;
    let face = &*f.face;
    *extents = hb_font_extents_t {
        ascender: scale_design(face.metrics.ascender, f.y_scale, face.metrics.upem),
        descender: scale_design(face.metrics.descender, f.y_scale, face.metrics.upem),
        line_gap: scale_design(face.metrics.line_gap, f.y_scale, face.metrics.upem),
        ..hb_font_extents_t::default()
    };
    1
}

// ============================================================================
// `hb_buffer_t` & `hb_shape`
// ============================================================================

pub struct hb_buffer_t {
    refcount: usize,
    immutable_singleton: bool,
    content_type: c_uint,
    direction: hb_direction_t,
    script: hb_script_t,
    language: hb_language_t,
    flags: c_uint,
    cluster_level: c_uint,
    infos: Vec<hb_glyph_info_t>,
    positions: Vec<hb_glyph_position_t>,
    have_positions: bool,
}

impl hb_buffer_t {
    fn clear_data(&mut self) {
        self.content_type = 0;
        self.direction = HB_DIRECTION_INVALID;
        self.script = HB_SCRIPT_INVALID;
        self.language = ptr::null();
        self.infos.clear();
        self.positions.clear();
        self.have_positions = false;
    }
}

#[no_mangle]
pub extern "C" fn hb_buffer_get_empty() -> *mut hb_buffer_t {
    static mut EMPTY_BUF_PTR: *mut hb_buffer_t = ptr::null_mut();
    unsafe {
        let slot = &raw mut EMPTY_BUF_PTR;
        if (*slot).is_null() {
            *slot = Box::into_raw(Box::new(hb_buffer_t {
                refcount: 1,
                immutable_singleton: true,
                content_type: 0,
                direction: HB_DIRECTION_INVALID,
                script: HB_SCRIPT_INVALID,
                language: ptr::null(),
                flags: 0,
                cluster_level: 0,
                infos: Vec::new(),
                positions: Vec::new(),
                have_positions: false,
            }));
        }
        *slot
    }
}

#[no_mangle]
pub extern "C" fn hb_buffer_create() -> *mut hb_buffer_t {
    Box::into_raw(Box::new(hb_buffer_t {
        refcount: 1,
        immutable_singleton: false,
        content_type: 0,
        direction: HB_DIRECTION_INVALID,
        script: HB_SCRIPT_INVALID,
        language: ptr::null(),
        flags: 0,
        cluster_level: 0,
        infos: Vec::new(),
        positions: Vec::new(),
        have_positions: false,
    }))
}

#[no_mangle]
pub unsafe extern "C" fn hb_buffer_reference(buffer: *mut hb_buffer_t) -> *mut hb_buffer_t {
    if !buffer.is_null() && !(*buffer).immutable_singleton {
        (*buffer).refcount = (*buffer).refcount.saturating_add(1);
    }
    buffer
}

#[no_mangle]
pub unsafe extern "C" fn hb_buffer_destroy(buffer: *mut hb_buffer_t) {
    if buffer.is_null() || (*buffer).immutable_singleton {
        return;
    }
    if (*buffer).refcount > 1 {
        (*buffer).refcount -= 1;
        return;
    }
    drop(Box::from_raw(buffer));
}

#[no_mangle]
pub unsafe extern "C" fn hb_buffer_reset(buffer: *mut hb_buffer_t) {
    if !buffer.is_null() && !(*buffer).immutable_singleton {
        let b = &mut *buffer;
        b.clear_data();
        b.flags = 0;
        b.cluster_level = 0;
    }
}

#[no_mangle]
pub unsafe extern "C" fn hb_buffer_clear_contents(buffer: *mut hb_buffer_t) {
    if !buffer.is_null() && !(*buffer).immutable_singleton {
        (*buffer).clear_data();
    }
}

#[no_mangle]
pub unsafe extern "C" fn hb_buffer_set_content_type(
    buffer: *mut hb_buffer_t,
    content_type: c_uint,
) {
    if !buffer.is_null() && !(*buffer).immutable_singleton {
        (*buffer).content_type = content_type;
    }
}

#[no_mangle]
pub unsafe extern "C" fn hb_buffer_get_content_type(buffer: *const hb_buffer_t) -> c_uint {
    if buffer.is_null() {
        0
    } else {
        (*buffer).content_type
    }
}

#[no_mangle]
pub unsafe extern "C" fn hb_buffer_set_direction(
    buffer: *mut hb_buffer_t,
    direction: hb_direction_t,
) {
    if !buffer.is_null() && !(*buffer).immutable_singleton {
        (*buffer).direction = direction;
    }
}

#[no_mangle]
pub unsafe extern "C" fn hb_buffer_get_direction(buffer: *const hb_buffer_t) -> hb_direction_t {
    if buffer.is_null() {
        HB_DIRECTION_INVALID
    } else {
        (*buffer).direction
    }
}

#[no_mangle]
pub unsafe extern "C" fn hb_buffer_set_script(buffer: *mut hb_buffer_t, script: hb_script_t) {
    if !buffer.is_null() && !(*buffer).immutable_singleton {
        (*buffer).script = script;
    }
}

#[no_mangle]
pub unsafe extern "C" fn hb_buffer_get_script(buffer: *const hb_buffer_t) -> hb_script_t {
    if buffer.is_null() {
        HB_SCRIPT_INVALID
    } else {
        (*buffer).script
    }
}

#[no_mangle]
pub unsafe extern "C" fn hb_buffer_set_language(
    buffer: *mut hb_buffer_t,
    language: hb_language_t,
) {
    if !buffer.is_null() && !(*buffer).immutable_singleton {
        (*buffer).language = language;
    }
}

#[no_mangle]
pub unsafe extern "C" fn hb_buffer_get_language(buffer: *const hb_buffer_t) -> hb_language_t {
    if buffer.is_null() {
        ptr::null()
    } else {
        (*buffer).language
    }
}

#[no_mangle]
pub unsafe extern "C" fn hb_buffer_set_flags(buffer: *mut hb_buffer_t, flags: c_uint) {
    if !buffer.is_null() && !(*buffer).immutable_singleton {
        (*buffer).flags = flags;
    }
}

#[no_mangle]
pub unsafe extern "C" fn hb_buffer_get_flags(buffer: *const hb_buffer_t) -> c_uint {
    if buffer.is_null() {
        0
    } else {
        (*buffer).flags
    }
}

#[no_mangle]
pub unsafe extern "C" fn hb_buffer_set_cluster_level(
    buffer: *mut hb_buffer_t,
    cluster_level: c_uint,
) {
    if !buffer.is_null() && !(*buffer).immutable_singleton {
        (*buffer).cluster_level = cluster_level;
    }
}

#[no_mangle]
pub unsafe extern "C" fn hb_buffer_get_cluster_level(buffer: *const hb_buffer_t) -> c_uint {
    if buffer.is_null() {
        0
    } else {
        (*buffer).cluster_level
    }
}

#[no_mangle]
pub unsafe extern "C" fn hb_buffer_set_length(
    buffer: *mut hb_buffer_t,
    length: c_uint,
) -> hb_bool_t {
    if buffer.is_null() || (*buffer).immutable_singleton {
        return 0;
    }
    let b = &mut *buffer;
    b.infos.resize(length as usize, hb_glyph_info_t::default());
    b.positions
        .resize(length as usize, hb_glyph_position_t::default());
    1
}

#[no_mangle]
pub unsafe extern "C" fn hb_buffer_get_length(buffer: *const hb_buffer_t) -> c_uint {
    if buffer.is_null() {
        0
    } else {
        (&(*buffer).infos).len() as c_uint
    }
}

#[no_mangle]
pub unsafe extern "C" fn hb_buffer_add(
    buffer: *mut hb_buffer_t,
    codepoint: hb_codepoint_t,
    cluster: c_uint,
) {
    if buffer.is_null() || (*buffer).immutable_singleton {
        return;
    }
    let b = &mut *buffer;
    if b.content_type == 0 {
        b.content_type = 1; // HB_BUFFER_CONTENT_TYPE_UNICODE
    }
    b.infos.push(hb_glyph_info_t {
        codepoint,
        mask: 1,
        cluster,
        var1: 0,
        var2: 0,
    });
    b.positions.push(hb_glyph_position_t::default());
}

#[no_mangle]
pub unsafe extern "C" fn hb_buffer_add_utf8(
    buffer: *mut hb_buffer_t,
    text: *const c_char,
    text_length: c_int,
    item_offset: c_uint,
    item_length: c_int,
) {
    if buffer.is_null() || (*buffer).immutable_singleton || text.is_null() {
        return;
    }
    let full = read_str_bytes(text, text_length);
    let start = (item_offset as usize).min(full.len());
    let end = if item_length < 0 {
        full.len()
    } else {
        start.saturating_add(item_length as usize).min(full.len())
    };
    let mut i = start;
    while i < end {
        let cluster = i as c_uint;
        let b0 = full[i];
        let (cp, step) = if b0 < 0x80 {
            (b0 as u32, 1usize)
        } else if (0xC2..=0xDF).contains(&b0)
            && i + 1 < end
            && (full[i + 1] & 0xC0) == 0x80
        {
            (
                (((b0 & 0x1F) as u32) << 6) | ((full[i + 1] & 0x3F) as u32),
                2,
            )
        } else if (0xE0..=0xEF).contains(&b0)
            && i + 2 < end
            && (full[i + 1] & 0xC0) == 0x80
            && (full[i + 2] & 0xC0) == 0x80
        {
            let v = (((b0 & 0x0F) as u32) << 12)
                | (((full[i + 1] & 0x3F) as u32) << 6)
                | ((full[i + 2] & 0x3F) as u32);
            if (0x0800..=0xFFFF).contains(&v) && !(0xD800..=0xDFFF).contains(&v) {
                (v, 3)
            } else {
                (0xFFFD, 1)
            }
        } else if (0xF0..=0xF4).contains(&b0)
            && i + 3 < end
            && (full[i + 1] & 0xC0) == 0x80
            && (full[i + 2] & 0xC0) == 0x80
            && (full[i + 3] & 0xC0) == 0x80
        {
            let v = (((b0 & 0x07) as u32) << 18)
                | (((full[i + 1] & 0x3F) as u32) << 12)
                | (((full[i + 2] & 0x3F) as u32) << 6)
                | ((full[i + 3] & 0x3F) as u32);
            if (0x10000..=0x10FFFF).contains(&v) {
                (v, 4)
            } else {
                (0xFFFD, 1)
            }
        } else {
            (0xFFFD, 1)
        };
        hb_buffer_add(buffer, cp, cluster);
        i += step;
    }
}

#[no_mangle]
pub unsafe extern "C" fn hb_buffer_add_utf16(
    buffer: *mut hb_buffer_t,
    text: *const u16,
    text_length: c_int,
    item_offset: c_uint,
    item_length: c_int,
) {
    if buffer.is_null() || (*buffer).immutable_singleton || text.is_null() {
        return;
    }
    let total = if text_length >= 0 {
        text_length as usize
    } else {
        let mut n = 0usize;
        while *text.add(n) != 0 {
            n += 1;
        }
        n
    };
    let full = core::slice::from_raw_parts(text, total);
    let start = (item_offset as usize).min(full.len());
    let end = if item_length < 0 {
        full.len()
    } else {
        start.saturating_add(item_length as usize).min(full.len())
    };
    let mut i = start;
    while i < end {
        let cluster = i as c_uint;
        let u = full[i];
        if (0xD800..=0xDBFF).contains(&u) && i + 1 < end && (0xDC00..=0xDFFF).contains(&full[i + 1])
        {
            let cp = 0x10000 + (((u - 0xD800) as u32) << 10) + ((full[i + 1] - 0xDC00) as u32);
            hb_buffer_add(buffer, cp, cluster);
            i += 2;
        } else if (0xD800..=0xDFFF).contains(&u) {
            hb_buffer_add(buffer, 0xFFFD, cluster);
            i += 1;
        } else {
            hb_buffer_add(buffer, u as u32, cluster);
            i += 1;
        }
    }
}

#[no_mangle]
pub unsafe extern "C" fn hb_buffer_add_utf32(
    buffer: *mut hb_buffer_t,
    text: *const u32,
    text_length: c_int,
    item_offset: c_uint,
    item_length: c_int,
) {
    hb_buffer_add_codepoints(buffer, text, text_length, item_offset, item_length);
}

#[no_mangle]
pub unsafe extern "C" fn hb_buffer_add_codepoints(
    buffer: *mut hb_buffer_t,
    text: *const hb_codepoint_t,
    text_length: c_int,
    item_offset: c_uint,
    item_length: c_int,
) {
    if buffer.is_null() || (*buffer).immutable_singleton || text.is_null() {
        return;
    }
    let total = if text_length >= 0 {
        text_length as usize
    } else {
        let mut n = 0usize;
        while *text.add(n) != 0 {
            n += 1;
        }
        n
    };
    let full = core::slice::from_raw_parts(text, total);
    let start = (item_offset as usize).min(full.len());
    let end = if item_length < 0 {
        full.len()
    } else {
        start.saturating_add(item_length as usize).min(full.len())
    };
    for (idx, &cp) in full[start..end].iter().enumerate() {
        let safe_cp = if cp <= 0x10FFFF && !(0xD800..=0xDFFF).contains(&cp) {
            cp
        } else {
            0xFFFD
        };
        hb_buffer_add(buffer, safe_cp, (start + idx) as c_uint);
    }
}

#[no_mangle]
pub unsafe extern "C" fn hb_buffer_guess_segment_properties(buffer: *mut hb_buffer_t) {
    if buffer.is_null() || (*buffer).immutable_singleton {
        return;
    }
    let b = &mut *buffer;
    if b.script == HB_SCRIPT_INVALID {
        let mut guessed = HB_SCRIPT_COMMON;
        for info in &b.infos {
            let sc = script_for_codepoint(info.codepoint);
            if !matches!(sc, HB_SCRIPT_COMMON | HB_SCRIPT_INHERITED | HB_SCRIPT_UNKNOWN) {
                guessed = sc;
                break;
            }
        }
        b.script = if guessed == HB_SCRIPT_COMMON && !b.infos.is_empty() {
            HB_SCRIPT_LATIN
        } else {
            guessed
        };
    }
    if b.direction == HB_DIRECTION_INVALID {
        let dir = script_horizontal_direction(b.script);
        b.direction = if dir == HB_DIRECTION_INVALID {
            HB_DIRECTION_LTR
        } else {
            dir
        };
    }
    if b.language.is_null() {
        b.language = hb_language_get_default();
    }
}

#[no_mangle]
pub unsafe extern "C" fn hb_buffer_get_glyph_infos(
    buffer: *mut hb_buffer_t,
    length: *mut c_uint,
) -> *mut hb_glyph_info_t {
    if buffer.is_null() {
        if !length.is_null() {
            *length = 0;
        }
        return ptr::null_mut();
    }
    let b = &mut *buffer;
    if !length.is_null() {
        *length = b.infos.len() as c_uint;
    }
    if b.infos.is_empty() {
        ptr::null_mut()
    } else {
        b.infos.as_mut_ptr()
    }
}

#[no_mangle]
pub unsafe extern "C" fn hb_buffer_get_glyph_positions(
    buffer: *mut hb_buffer_t,
    length: *mut c_uint,
) -> *mut hb_glyph_position_t {
    if buffer.is_null() {
        if !length.is_null() {
            *length = 0;
        }
        return ptr::null_mut();
    }
    let b = &mut *buffer;
    if !b.have_positions {
        if !length.is_null() {
            *length = 0;
        }
        return ptr::null_mut();
    }
    if !length.is_null() {
        *length = b.positions.len() as c_uint;
    }
    if b.positions.is_empty() {
        ptr::null_mut()
    } else {
        b.positions.as_mut_ptr()
    }
}

#[no_mangle]
pub unsafe extern "C" fn hb_buffer_reverse(buffer: *mut hb_buffer_t) {
    if !buffer.is_null() && !(*buffer).immutable_singleton {
        let b = &mut *buffer;
        b.infos.reverse();
        b.positions.reverse();
    }
}

// ============================================================================
// Feature Parsing & `hb_shape`
// ============================================================================

#[no_mangle]
pub unsafe extern "C" fn hb_feature_from_string(
    str_ptr: *const c_char,
    len: c_int,
    feature: *mut hb_feature_t,
) -> hb_bool_t {
    if str_ptr.is_null() || feature.is_null() {
        return 0;
    }
    let raw = read_str_bytes(str_ptr, len);
    let Ok(mut s) = core::str::from_utf8(raw) else {
        return 0;
    };
    s = s.trim();
    if s.is_empty() {
        return 0;
    }

    let mut value: u32 = 1;
    if let Some(rest) = s.strip_prefix('-') {
        value = 0;
        s = rest.trim_start();
    } else if let Some(rest) = s.strip_prefix('+') {
        value = 1;
        s = rest.trim_start();
    }

    if let Some((lhs, rhs)) = s.split_once('=') {
        s = lhs.trim_end();
        let rhs = rhs.trim();
        value = match rhs {
            "on" | "true" => 1,
            "off" | "false" => 0,
            _ => match rhs.parse::<u32>() {
                Ok(v) => v,
                Err(_) => return 0,
            },
        };
    }

    let mut start: c_uint = 0;
    let mut end: c_uint = c_uint::MAX;
    if let Some((tag_part, range_part)) = s.split_once('[') {
        let Some(inner) = range_part.strip_suffix(']') else {
            return 0;
        };
        s = tag_part;
        if let Some((st, en)) = inner.split_once(':') {
            if !st.trim().is_empty() {
                let Ok(v) = st.trim().parse::<c_uint>() else {
                    return 0;
                };
                start = v;
            }
            if !en.trim().is_empty() {
                let Ok(v) = en.trim().parse::<c_uint>() else {
                    return 0;
                };
                end = v;
            }
        } else if !inner.trim().is_empty() {
            let Ok(v) = inner.trim().parse::<c_uint>() else {
                return 0;
            };
            start = v;
            end = v.saturating_add(1);
        }
    }

    s = s.trim_matches(&['"', '\''][..]);
    if s.is_empty() || s.len() > 4 {
        return 0;
    }
    let mut tb = [b' '; 4];
    for (i, b) in s.bytes().enumerate() {
        tb[i] = b;
    }
    *feature = hb_feature_t {
        tag: hb_tag(tb[0], tb[1], tb[2], tb[3]),
        value,
        start,
        end,
    };
    1
}

#[no_mangle]
pub unsafe extern "C" fn hb_feature_to_string(
    feature: *mut hb_feature_t,
    buf: *mut c_char,
    size: c_uint,
) {
    if feature.is_null() || buf.is_null() || size == 0 {
        return;
    }
    let f = &*feature;
    let mut out = String::new();
    if f.value == 0 {
        out.push('-');
    }
    let tbytes = [
        (f.tag >> 24) as u8,
        (f.tag >> 16) as u8,
        (f.tag >> 8) as u8,
        f.tag as u8,
    ];
    for &b in &tbytes {
        if b != b' ' && b.is_ascii_graphic() {
            out.push(b as char);
        }
    }
    if f.value > 1 {
        use core::fmt::Write;
        let _ = write!(&mut out, "={}", f.value);
    }
    let copy_n = out.len().min((size as usize) - 1);
    ptr::copy_nonoverlapping(out.as_ptr(), buf as *mut u8, copy_n);
    *(buf as *mut u8).add(copy_n) = 0;
}

#[no_mangle]
pub unsafe extern "C" fn hb_shape_full(
    font: *mut hb_font_t,
    buffer: *mut hb_buffer_t,
    features: *const hb_feature_t,
    num_features: c_uint,
    _shaper_list: *const *const c_char,
) -> hb_bool_t {
    if font.is_null() || (*font).face.is_null() || buffer.is_null() || (*buffer).immutable_singleton
    {
        return 0;
    }
    let f = &*font;
    let face = &*f.face;
    let b = &mut *buffer;

    if b.direction == HB_DIRECTION_INVALID || b.script == HB_SCRIPT_INVALID {
        hb_buffer_guess_segment_properties(buffer);
    }

    let mut feat_specs = Vec::new();
    if !features.is_null() && num_features > 0 {
        let slice = core::slice::from_raw_parts(features, num_features as usize);
        for ft in slice {
            feat_specs.push(FeatureSpec {
                tag: ft.tag,
                value: ft.value,
                start: ft.start,
                end: ft.end,
            });
        }
    }

    let mut items: Vec<GlyphItem> = b
        .infos
        .iter()
        .map(|inf| GlyphItem {
            codepoint: inf.codepoint,
            mask: inf.mask,
            cluster: inf.cluster,
            x_advance: 0,
            y_advance: 0,
            x_offset: 0,
            y_offset: 0,
        })
        .collect();

    let is_unicode = b.content_type != 2; // 2 == HB_BUFFER_CONTENT_TYPE_GLYPHS
    shape_items(
        &face.metrics,
        &mut items,
        b.direction,
        f.x_scale,
        f.y_scale,
        &feat_specs,
        is_unicode,
    );

    b.content_type = 2; // HB_BUFFER_CONTENT_TYPE_GLYPHS
    b.have_positions = true;
    b.infos.clear();
    b.positions.clear();
    b.infos.reserve(items.len());
    b.positions.reserve(items.len());
    for it in items {
        b.infos.push(hb_glyph_info_t {
            codepoint: it.codepoint,
            mask: it.mask,
            cluster: it.cluster,
            var1: 0,
            var2: 0,
        });
        b.positions.push(hb_glyph_position_t {
            x_advance: it.x_advance,
            y_advance: it.y_advance,
            x_offset: it.x_offset,
            y_offset: it.y_offset,
            var: 0,
        });
    }
    1
}

#[no_mangle]
pub unsafe extern "C" fn hb_shape(
    font: *mut hb_font_t,
    buffer: *mut hb_buffer_t,
    features: *const hb_feature_t,
    num_features: c_uint,
) {
    let _ = hb_shape_full(font, buffer, features, num_features, ptr::null());
}

// ============================================================================
// `hb-ot.h`: OpenType Layout Inspection
// ============================================================================

#[no_mangle]
pub extern "C" fn hb_ot_font_set_funcs(_font: *mut hb_font_t) {}

#[no_mangle]
pub unsafe extern "C" fn hb_ot_layout_has_glyph_classes(face: *mut hb_face_t) -> hb_bool_t {
    if face.is_null() {
        return 0;
    }
    hb_bool_t::from((*face).metrics.has_glyph_classes())
}

#[no_mangle]
pub unsafe extern "C" fn hb_ot_layout_has_substitution(face: *mut hb_face_t) -> hb_bool_t {
    if face.is_null() {
        return 0;
    }
    hb_bool_t::from((*face).metrics.has_substitution())
}

#[no_mangle]
pub unsafe extern "C" fn hb_ot_layout_has_positioning(face: *mut hb_face_t) -> hb_bool_t {
    if face.is_null() {
        return 0;
    }
    hb_bool_t::from((*face).metrics.has_positioning())
}

// ============================================================================
// `hb-ft.h`: FreeType 2 Bridge (`ports/freetype` ABI)
// ============================================================================

#[repr(C)]
struct FT_Generic {
    data: *mut c_void,
    finalizer: Option<unsafe extern "C" fn(*mut c_void)>,
}

#[repr(C)]
struct FT_BBox {
    xMin: c_long,
    yMin: c_long,
    xMax: c_long,
    yMax: c_long,
}

#[repr(C)]
struct FT_Size_Metrics {
    x_ppem: c_ushort,
    y_ppem: c_ushort,
    x_scale: c_long,
    y_scale: c_long,
    ascender: c_long,
    descender: c_long,
    height: c_long,
    max_advance: c_long,
}

#[repr(C)]
struct FT_SizeRec {
    face: *mut FT_FaceRec,
    generic: FT_Generic,
    metrics: FT_Size_Metrics,
    internal: *mut c_void,
}

#[repr(C)]
pub struct FT_FaceRec {
    num_faces: c_long,
    face_index: c_long,
    face_flags: c_long,
    style_flags: c_long,
    num_glyphs: c_long,
    family_name: *mut c_char,
    style_name: *mut c_char,
    num_fixed_sizes: c_int,
    available_sizes: *mut c_void,
    num_charmaps: c_int,
    charmaps: *mut *mut c_void,
    generic: FT_Generic,
    bbox: FT_BBox,
    units_per_EM: c_ushort,
    ascender: c_short,
    descender: c_short,
    height: c_short,
    max_advance_width: c_short,
    max_advance_height: c_short,
    underline_position: c_short,
    underline_thickness: c_short,
    glyph: *mut c_void,
    size: *mut FT_SizeRec,
    charmap: *mut c_void,
    _mind_priv: *mut c_void,
}

extern "C" {
    fn FT_Reference_Face(face: *mut FT_FaceRec) -> c_int;
    fn FT_Done_Face(face: *mut FT_FaceRec) -> c_int;
    fn FT_Load_Sfnt_Table(
        face: *mut FT_FaceRec,
        tag: c_ulong,
        offset: c_long,
        buffer: *mut c_uchar,
        length: *mut c_ulong,
    ) -> c_int;
}

unsafe extern "C" fn ft_done_face_destroy(user_data: *mut c_void) {
    if !user_data.is_null() {
        let _ = FT_Done_Face(user_data as *mut FT_FaceRec);
    }
}

unsafe extern "C" fn ft_reference_table_cb(
    _face: *mut hb_face_t,
    tag: hb_tag_t,
    user_data: *mut c_void,
) -> *mut hb_blob_t {
    if user_data.is_null() {
        return ptr::null_mut();
    }
    let ft_face = user_data as *mut FT_FaceRec;
    let mut len: c_ulong = 0;
    if FT_Load_Sfnt_Table(ft_face, tag as c_ulong, 0, ptr::null_mut(), &mut len) != 0 || len == 0 {
        return ptr::null_mut();
    }
    let mut buf = alloc::vec![0u8; len as usize];
    let mut got = len;
    if FT_Load_Sfnt_Table(ft_face, tag as c_ulong, 0, buf.as_mut_ptr(), &mut got) != 0 {
        return ptr::null_mut();
    }
    buf.truncate(got as usize);
    Box::into_raw(Box::new(hb_blob_t {
        refcount: 1,
        immutable_singleton: false,
        storage: BlobStorage::Owned(buf),
        user_data: ptr::null_mut(),
        destroy: None,
    }))
}

unsafe fn sync_font_from_ft(font: *mut hb_font_t) {
    if font.is_null() || (*font).ft_face.is_null() {
        return;
    }
    let f = &mut *font;
    let ft = &*f.ft_face;
    let upem = if ft.units_per_EM > 0 {
        ft.units_per_EM as i64
    } else if !f.face.is_null() {
        (*f.face).metrics.upem as i64
    } else {
        1000
    };
    if !ft.size.is_null() {
        let m = &(*ft.size).metrics;
        f.x_ppem = m.x_ppem as c_uint;
        f.y_ppem = m.y_ppem as c_uint;
        if m.x_scale != 0 && m.y_scale != 0 {
            f.x_scale = (((m.x_scale as i64) * upem + 32768) >> 16) as c_int;
            f.y_scale = (((m.y_scale as i64) * upem + 32768) >> 16) as c_int;
        } else if m.x_ppem > 0 && m.y_ppem > 0 {
            f.x_scale = (m.x_ppem as c_int) * 64;
            f.y_scale = (m.y_ppem as c_int) * 64;
        }
    }
}

#[no_mangle]
pub unsafe extern "C" fn hb_ft_face_create(
    ft_face: *mut FT_FaceRec,
    destroy: hb_destroy_func_t,
) -> *mut hb_face_t {
    if ft_face.is_null() {
        if let Some(d) = destroy {
            d(ptr::null_mut());
        }
        return hb_face_get_empty();
    }
    let face = hb_face_create_for_tables(
        Some(ft_reference_table_cb),
        ft_face as *mut c_void,
        destroy,
    );
    if (*ft_face).num_glyphs > 0 && (*face).metrics.num_glyphs == 0 {
        (*face).metrics.num_glyphs = (*ft_face).num_glyphs as u32;
    }
    if (*ft_face).units_per_EM >= 16 {
        (*face).metrics.upem = (*ft_face).units_per_EM as u32;
    }
    face
}

#[no_mangle]
pub unsafe extern "C" fn hb_ft_face_create_cached(ft_face: *mut FT_FaceRec) -> *mut hb_face_t {
    hb_ft_face_create(ft_face, None)
}

#[no_mangle]
pub unsafe extern "C" fn hb_ft_face_create_referenced(ft_face: *mut FT_FaceRec) -> *mut hb_face_t {
    if ft_face.is_null() {
        return hb_face_get_empty();
    }
    let _ = FT_Reference_Face(ft_face);
    hb_ft_face_create(ft_face, Some(ft_done_face_destroy))
}

#[no_mangle]
pub unsafe extern "C" fn hb_ft_font_create(
    ft_face: *mut FT_FaceRec,
    destroy: hb_destroy_func_t,
) -> *mut hb_font_t {
    if ft_face.is_null() {
        if let Some(d) = destroy {
            d(ptr::null_mut());
        }
        return hb_font_get_empty();
    }
    let face = hb_ft_face_create(ft_face, None);
    let font = hb_font_create(face);
    hb_face_destroy(face);
    (*font).ft_face = ft_face;
    (*font).ft_destroy = destroy;
    (*font).ft_load_flags = 0x08; // FT_LOAD_DEFAULT | FT_LOAD_NO_BITMAP
    sync_font_from_ft(font);
    font
}

#[no_mangle]
pub unsafe extern "C" fn hb_ft_font_create_referenced(ft_face: *mut FT_FaceRec) -> *mut hb_font_t {
    if ft_face.is_null() {
        return hb_font_get_empty();
    }
    let _ = FT_Reference_Face(ft_face);
    hb_ft_font_create(ft_face, Some(ft_done_face_destroy))
}

#[no_mangle]
pub unsafe extern "C" fn hb_ft_font_get_face(font: *mut hb_font_t) -> *mut FT_FaceRec {
    if font.is_null() {
        ptr::null_mut()
    } else {
        (*font).ft_face
    }
}

#[no_mangle]
pub unsafe extern "C" fn hb_ft_font_lock_face(font: *mut hb_font_t) -> *mut FT_FaceRec {
    hb_ft_font_get_face(font)
}

#[no_mangle]
pub extern "C" fn hb_ft_font_unlock_face(_font: *mut hb_font_t) {}

#[no_mangle]
pub unsafe extern "C" fn hb_ft_font_set_load_flags(font: *mut hb_font_t, load_flags: c_int) {
    if !font.is_null() && !(*font).immutable_singleton {
        (*font).ft_load_flags = load_flags;
    }
}

#[no_mangle]
pub unsafe extern "C" fn hb_ft_font_get_load_flags(font: *const hb_font_t) -> c_int {
    if font.is_null() {
        0
    } else {
        (*font).ft_load_flags
    }
}

#[no_mangle]
pub unsafe extern "C" fn hb_ft_font_changed(font: *mut hb_font_t) {
    sync_font_from_ft(font);
}

#[no_mangle]
pub unsafe extern "C" fn hb_ft_font_set_funcs(font: *mut hb_font_t) {
    sync_font_from_ft(font);
}
