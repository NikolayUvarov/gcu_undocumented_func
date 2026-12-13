#![cfg_attr(target_os = "none", no_std)]
#![allow(non_snake_case, non_camel_case_types, non_upper_case_globals)]
//! First-party `#![no_std]` + `alloc` Rust implementation of the Fontconfig 2.15.0 C ABI
//! (`ports/fontconfig/`, `libfontconfig.a`, `<fontconfig/fontconfig.h>`) over `ports/expat` and
//! `ports/freetype` for MIND Core ports (`650-DEV-0013`).

extern crate alloc;

pub mod fc_core;

use alloc::boxed::Box;
use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec::Vec;
use core::ffi::{c_char, c_double, c_int, c_long, c_short, c_uchar, c_uint, c_ulong, c_ushort, c_void};
use core::ptr;
use fc_core::{
    apply_config_substitutions, apply_default_substitutions, font_matches_filter, parse_fc_name,
    prepare_matched_font, project_font_objects, score_font, unparse_fc_name, CharSetData,
    ConfigRules, FcVal, PatternData, XmlConfigBuilder, FC_MONO, FC_PROPORTIONAL, FC_SLANT_ITALIC,
    FC_SLANT_ROMAN, FC_WEIGHT_BOLD, FC_WEIGHT_REGULAR, FC_WIDTH_NORMAL,
};

#[cfg(target_os = "none")]
mod target_rt {
    use core::alloc::{GlobalAlloc, Layout};

    #[allow(clashing_extern_declarations)]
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
    fn fopen(path: *const c_char, mode: *const c_char) -> *mut c_void;
    fn fread(ptr: *mut c_void, size: usize, nmemb: usize, stream: *mut c_void) -> usize;
    fn fseek(stream: *mut c_void, offset: c_long, whence: c_int) -> c_int;
    fn ftell(stream: *mut c_void) -> c_long;
    fn fclose(stream: *mut c_void) -> c_int;
}

#[cfg(target_os = "none")]
#[repr(C)]
struct MindDirent {
    d_ino: u64,
    d_type: u8,
    d_name: [c_char; 256],
}

#[cfg(target_os = "none")]
#[allow(clashing_extern_declarations)]
extern "C" {
    fn opendir(name: *const c_char) -> *mut c_void;
    fn readdir(dirp: *mut c_void) -> *mut MindDirent;
    fn closedir(dirp: *mut c_void) -> c_int;
}

// Expat 2.6 C ABI (`ports/expat`)
type XML_Parser = *mut c_void;
type XML_StartElementHandler =
    Option<unsafe extern "C" fn(*mut c_void, *const c_char, *mut *const c_char)>;
type XML_EndElementHandler = Option<unsafe extern "C" fn(*mut c_void, *const c_char)>;
type XML_CharacterDataHandler = Option<unsafe extern "C" fn(*mut c_void, *const c_char, c_int)>;

#[allow(clashing_extern_declarations)]
extern "C" {
    fn XML_ParserCreate(encoding: *const c_char) -> XML_Parser;
    fn XML_ParserFree(parser: XML_Parser);
    fn XML_SetUserData(parser: XML_Parser, userData: *mut c_void);
    fn XML_SetElementHandler(
        parser: XML_Parser,
        start: XML_StartElementHandler,
        end: XML_EndElementHandler,
    );
    fn XML_SetCharacterDataHandler(parser: XML_Parser, handler: XML_CharacterDataHandler);
    fn XML_Parse(parser: XML_Parser, s: *const c_char, len: c_int, isFinal: c_int) -> c_int;
}

// FreeType 2.13 C ABI (`ports/freetype`)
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
    size: *mut c_void,
    charmap: *mut c_void,
    _mind_priv: *mut c_void,
}

#[allow(clashing_extern_declarations)]
extern "C" {
    fn FT_Init_FreeType(alibrary: *mut *mut c_void) -> c_int;
    fn FT_Done_FreeType(library: *mut c_void) -> c_int;
    fn FT_New_Face(
        library: *mut c_void,
        filepathname: *const c_char,
        face_index: c_long,
        aface: *mut *mut FT_FaceRec,
    ) -> c_int;
    fn FT_Done_Face(face: *mut FT_FaceRec) -> c_int;
    fn FT_Get_Char_Index(face: *mut FT_FaceRec, charcode: c_ulong) -> c_uint;
    fn FT_Get_First_Char(face: *mut FT_FaceRec, agindex: *mut c_uint) -> c_ulong;
    fn FT_Get_Next_Char(
        face: *mut FT_FaceRec,
        char_code: c_ulong,
        agindex: *mut c_uint,
    ) -> c_ulong;
}

pub type FcChar8 = c_uchar;
pub type FcChar32 = u32;
pub type FcBool = c_int;
pub type FcResult = c_int;

pub const FcFalse: FcBool = 0;
pub const FcTrue: FcBool = 1;

pub const FcResultMatch: FcResult = 0;
pub const FcResultNoMatch: FcResult = 1;
pub const FcResultTypeMismatch: FcResult = 2;
pub const FcResultNoId: FcResult = 3;
pub const FcResultOutOfMemory: FcResult = 4;

pub struct FcCharSet {
    pub data: CharSetData,
}

pub struct FcPattern {
    refcount: usize,
    pub data: PatternData,
    // Cached borrowed `FcCharSet` wrappers for `FcPatternGetCharSet`.
    cached_charsets: Vec<Box<FcCharSet>>,
}

#[repr(C)]
pub struct FcObjectSet {
    pub nobject: c_int,
    pub sobject: c_int,
    pub objects: *mut *const c_char,
}

#[repr(C)]
struct ObjectSetBacking {
    pub_set: FcObjectSet,
    strings: Vec<Vec<u8>>,
    ptrs: Vec<*const c_char>,
}

#[repr(C)]
pub struct FcFontSet {
    pub nfont: c_int,
    pub sfont: c_int,
    pub fonts: *mut *mut FcPattern,
}

#[repr(C)]
struct FontSetBacking {
    pub_set: FcFontSet,
    ptrs: Vec<*mut FcPattern>,
}

pub struct FcConfig {
    refcount: usize,
    rules: ConfigRules,
    system_fonts: *mut FcFontSet,
    app_fonts: *mut FcFontSet,
}

static mut CURRENT_CONFIG: *mut FcConfig = ptr::null_mut();

unsafe fn cstr_to_str<'a>(p: *const c_char) -> Option<&'a str> {
    if p.is_null() {
        return None;
    }
    let b = p as *const u8;
    let mut len = 0usize;
    while *b.add(len) != 0 {
        len += 1;
    }
    core::str::from_utf8(core::slice::from_raw_parts(b, len)).ok()
}

unsafe fn fcstr_to_str<'a>(p: *const FcChar8) -> Option<&'a str> {
    cstr_to_str(p as *const c_char)
}

unsafe fn read_file_bytes(path: &str) -> Option<Vec<u8>> {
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
    let mut buf = alloc::vec![0u8; len];
    if len > 0 && fread(buf.as_mut_ptr() as *mut c_void, 1, len, fp) != len {
        let _ = fclose(fp);
        return None;
    }
    let _ = fclose(fp);
    Some(buf)
}

fn list_font_files_in_dir(dir_path: &str) -> Vec<String> {
    let mut out = Vec::new();
    let is_font_ext = |name: &str| -> bool {
        let lower = name.to_ascii_lowercase();
        lower.ends_with(".ttf")
            || lower.ends_with(".ttc")
            || lower.ends_with(".otf")
            || lower.ends_with(".woff")
    };

    #[cfg(not(target_os = "none"))]
    {
        if let Ok(rd) = std::fs::read_dir(dir_path) {
            for ent in rd.flatten() {
                if let Some(name) = ent.file_name().to_str() {
                    if is_font_ext(name) {
                        out.push(ent.path().to_string_lossy().into_owned());
                    }
                }
            }
        }
    }

    #[cfg(target_os = "none")]
    unsafe {
        let mut cdir = Vec::with_capacity(dir_path.len() + 1);
        cdir.extend_from_slice(dir_path.as_bytes());
        cdir.push(0);
        let dp = opendir(cdir.as_ptr() as *const c_char);
        if !dp.is_null() {
            loop {
                let ent = readdir(dp);
                if ent.is_null() {
                    break;
                }
                if let Some(name) = cstr_to_str((*ent).d_name.as_ptr()) {
                    if name != "." && name != ".." && is_font_ext(name) {
                        let sep = if dir_path.ends_with('/') { "" } else { "/" };
                        out.push(format!("{}{}{}", dir_path, sep, name));
                    }
                }
            }
            let _ = closedir(dp);
        }
    }

    out.sort();
    out
}

// ============================================================================
// Expat XML `<fontconfig>` Parser Bridge
// ============================================================================

unsafe extern "C" fn xml_on_start(
    user_data: *mut c_void,
    name: *const c_char,
    atts: *mut *const c_char,
) {
    let builder = &mut *(user_data as *mut XmlConfigBuilder);
    let Some(tag) = cstr_to_str(name) else {
        return;
    };
    let mut pairs = Vec::new();
    if !atts.is_null() {
        let mut i = 0usize;
        while !(*atts.add(i)).is_null() && !(*atts.add(i + 1)).is_null() {
            if let (Some(k), Some(v)) = (cstr_to_str(*atts.add(i)), cstr_to_str(*atts.add(i + 1))) {
                pairs.push((k, v));
            }
            i += 2;
        }
    }
    builder.on_start(tag, &pairs);
}

unsafe extern "C" fn xml_on_end(user_data: *mut c_void, name: *const c_char) {
    let builder = &mut *(user_data as *mut XmlConfigBuilder);
    if let Some(tag) = cstr_to_str(name) {
        builder.on_end(tag);
    }
}

unsafe extern "C" fn xml_on_chars(user_data: *mut c_void, s: *const c_char, len: c_int) {
    if s.is_null() || len <= 0 {
        return;
    }
    let builder = &mut *(user_data as *mut XmlConfigBuilder);
    let bytes = core::slice::from_raw_parts(s as *const u8, len as usize);
    if let Ok(txt) = core::str::from_utf8(bytes) {
        builder.on_text(txt);
    }
}

unsafe fn parse_xml_into_config(cfg: &mut FcConfig, xml_bytes: &[u8]) -> bool {
    let parser = XML_ParserCreate(ptr::null());
    if parser.is_null() {
        return false;
    }
    let mut builder = XmlConfigBuilder::new();
    XML_SetUserData(parser, (&raw mut builder) as *mut c_void);
    XML_SetElementHandler(parser, Some(xml_on_start), Some(xml_on_end));
    XML_SetCharacterDataHandler(parser, Some(xml_on_chars));
    let ok = XML_Parse(
        parser,
        xml_bytes.as_ptr() as *const c_char,
        xml_bytes.len() as c_int,
        1,
    ) != 0;
    XML_ParserFree(parser);
    if !ok {
        return false;
    }

    let dirs = builder.parsed.font_dirs;
    cfg.rules.aliases.extend(builder.parsed.aliases);
    cfg.rules.matches.extend(builder.parsed.matches);
    for d in dirs {
        if !cfg.rules.font_dirs.contains(&d) {
            cfg.rules.font_dirs.push(d.clone());
        }
        let _ = scan_dir_into_fontset(cfg.system_fonts, &cfg.rules, &d);
    }
    true
}

// ============================================================================
// FreeType 2 Font Query (`<fontconfig/fcfreetype.h>`)
// ============================================================================

#[no_mangle]
pub unsafe extern "C" fn FcFreeTypeCharIndex(face: *mut FT_FaceRec, ucs4: FcChar32) -> c_uint {
    if face.is_null() {
        return 0;
    }
    FT_Get_Char_Index(face, ucs4 as c_ulong)
}

#[no_mangle]
pub unsafe extern "C" fn FcFreeTypeCharSet(
    face: *mut FT_FaceRec,
    _blanks: *mut c_void,
) -> *mut FcCharSet {
    let cs = FcCharSetCreate();
    if face.is_null() || cs.is_null() {
        return cs;
    }
    let mut gindex: c_uint = 0;
    let mut code = FT_Get_First_Char(face, &mut gindex);
    let mut guard = 0usize;
    while gindex != 0 && guard < 131_072 {
        let _ = FcCharSetAddChar(cs, code as FcChar32);
        code = FT_Get_Next_Char(face, code, &mut gindex);
        guard += 1;
    }
    cs
}

#[no_mangle]
pub unsafe extern "C" fn FcFreeTypeQueryFace(
    face: *mut FT_FaceRec,
    file: *const FcChar8,
    id: c_uint,
    blanks: *mut c_void,
) -> *mut FcPattern {
    if face.is_null() {
        return ptr::null_mut();
    }
    let f = &*face;
    let mut pat = PatternData::new();

    let fam = cstr_to_str(f.family_name)
        .filter(|s| !s.is_empty())
        .unwrap_or("Unknown");
    let sty = cstr_to_str(f.style_name)
        .filter(|s| !s.is_empty())
        .unwrap_or("Regular");
    pat.add("family", FcVal::from_str_c(fam));
    pat.add("style", FcVal::from_str_c(sty));
    pat.add("fullname", FcVal::from_str_c(&format!("{} {}", fam, sty)));

    let is_italic = (f.style_flags & 1) != 0;
    let is_bold = (f.style_flags & 2) != 0;
    pat.add(
        "slant",
        FcVal::Integer(if is_italic {
            FC_SLANT_ITALIC
        } else {
            FC_SLANT_ROMAN
        }),
    );
    pat.add(
        "weight",
        FcVal::Integer(if is_bold {
            FC_WEIGHT_BOLD
        } else {
            FC_WEIGHT_REGULAR
        }),
    );
    pat.add("width", FcVal::Integer(FC_WIDTH_NORMAL));
    pat.add(
        "spacing",
        FcVal::Integer(if (f.face_flags & 4) != 0 {
            FC_MONO
        } else {
            FC_PROPORTIONAL
        }),
    );
    let is_scalable = (f.face_flags & 1) != 0;
    pat.add("scalable", FcVal::Bool(i32::from(is_scalable)));
    pat.add("outline", FcVal::Bool(i32::from(is_scalable)));
    pat.add("fontformat", FcVal::from_str_c("TrueType"));

    if let Some(fpath) = fcstr_to_str(file) {
        pat.add("file", FcVal::from_str_c(fpath));
    }
    pat.add("index", FcVal::Integer(id as i32));

    let cs_ptr = FcFreeTypeCharSet(face, blanks);
    if !cs_ptr.is_null() {
        pat.add("charset", FcVal::CharSet((*cs_ptr).data.clone()));
        FcCharSetDestroy(cs_ptr);
    }

    Box::into_raw(Box::new(FcPattern {
        refcount: 1,
        data: pat,
        cached_charsets: Vec::new(),
    }))
}

unsafe fn scan_file_into_fontset(
    fs_ptr: *mut FcFontSet,
    rules: &ConfigRules,
    file_path: &str,
) -> bool {
    if fs_ptr.is_null() {
        return false;
    }
    let mut cpath = Vec::with_capacity(file_path.len() + 1);
    cpath.extend_from_slice(file_path.as_bytes());
    cpath.push(0);

    let mut ft_lib: *mut c_void = ptr::null_mut();
    if FT_Init_FreeType(&mut ft_lib) != 0 || ft_lib.is_null() {
        return false;
    }
    let mut face0: *mut FT_FaceRec = ptr::null_mut();
    if FT_New_Face(ft_lib, cpath.as_ptr() as *const c_char, 0, &mut face0) != 0 || face0.is_null() {
        let _ = FT_Done_FreeType(ft_lib);
        return false;
    }
    let total_faces = ((*face0).num_faces.max(1)).min(32);
    let mut added_any = false;

    for idx in 0..total_faces {
        let cur_face = if idx == 0 {
            face0
        } else {
            let mut fnext: *mut FT_FaceRec = ptr::null_mut();
            if FT_New_Face(ft_lib, cpath.as_ptr() as *const c_char, idx, &mut fnext) != 0 {
                continue;
            }
            fnext
        };
        let pat_ptr = FcFreeTypeQueryFace(
            cur_face,
            cpath.as_ptr() as *const FcChar8,
            idx as c_uint,
            ptr::null_mut(),
        );
        let _ = FT_Done_Face(cur_face);
        if !pat_ptr.is_null() {
            apply_config_substitutions(rules, &mut (*pat_ptr).data, 2); // FcMatchScan
            if FcFontSetAdd(fs_ptr, pat_ptr) != 0 {
                added_any = true;
            } else {
                FcPatternDestroy(pat_ptr);
            }
        }
    }
    let _ = FT_Done_FreeType(ft_lib);
    added_any
}

unsafe fn scan_dir_into_fontset(
    fs_ptr: *mut FcFontSet,
    rules: &ConfigRules,
    dir_path: &str,
) -> bool {
    let files = list_font_files_in_dir(dir_path);
    let mut ok = true;
    for f in files {
        if !scan_file_into_fontset(fs_ptr, rules, &f) {
            ok = false;
        }
    }
    ok
}

// ============================================================================
// Core Lifecycle & `FcConfig` C ABI
// ============================================================================

#[no_mangle]
pub extern "C" fn FcGetVersion() -> c_int {
    21500
}

#[no_mangle]
pub unsafe extern "C" fn FcConfigCreate() -> *mut FcConfig {
    Box::into_raw(Box::new(FcConfig {
        refcount: 1,
        rules: ConfigRules::default(),
        system_fonts: FcFontSetCreate(),
        app_fonts: FcFontSetCreate(),
    }))
}

#[no_mangle]
pub unsafe extern "C" fn FcConfigReference(config: *mut FcConfig) -> *mut FcConfig {
    let c = if config.is_null() {
        FcConfigGetCurrent()
    } else {
        config
    };
    if !c.is_null() {
        (*c).refcount = (*c).refcount.saturating_add(1);
    }
    c
}

#[no_mangle]
pub unsafe extern "C" fn FcConfigDestroy(config: *mut FcConfig) {
    if config.is_null() {
        return;
    }
    if (*config).refcount > 1 {
        (*config).refcount -= 1;
        return;
    }
    if CURRENT_CONFIG == config {
        CURRENT_CONFIG = ptr::null_mut();
    }
    let c = Box::from_raw(config);
    FcFontSetDestroy(c.system_fonts);
    FcFontSetDestroy(c.app_fonts);
}

#[no_mangle]
pub unsafe extern "C" fn FcInitLoadConfig() -> *mut FcConfig {
    let cfg = FcConfigCreate();
    for candidate in ["/etc/fonts/fonts.conf", "/fonts/fonts.conf"] {
        if let Some(bytes) = read_file_bytes(candidate) {
            let _ = parse_xml_into_config(&mut *cfg, &bytes);
            break;
        }
    }
    cfg
}

#[no_mangle]
pub unsafe extern "C" fn FcInitLoadConfigAndFonts() -> *mut FcConfig {
    let cfg = FcInitLoadConfig();
    for default_dir in ["/fonts", "/usr/share/fonts"] {
        let _ = scan_dir_into_fontset((*cfg).system_fonts, &(*cfg).rules, default_dir);
    }
    cfg
}

#[no_mangle]
pub unsafe extern "C" fn FcInit() -> FcBool {
    if CURRENT_CONFIG.is_null() {
        CURRENT_CONFIG = FcInitLoadConfigAndFonts();
    }
    FcBool::from(!CURRENT_CONFIG.is_null())
}

#[no_mangle]
pub unsafe extern "C" fn FcFini() {
    let cur = CURRENT_CONFIG;
    CURRENT_CONFIG = ptr::null_mut();
    if !cur.is_null() {
        FcConfigDestroy(cur);
    }
}

#[no_mangle]
pub unsafe extern "C" fn FcInitReinitialize() -> FcBool {
    FcFini();
    FcInit()
}

#[no_mangle]
pub unsafe extern "C" fn FcConfigSetCurrent(config: *mut FcConfig) -> FcBool {
    if config.is_null() {
        return FcFalse;
    }
    if CURRENT_CONFIG != config {
        let old = CURRENT_CONFIG;
        (*config).refcount = (*config).refcount.saturating_add(1);
        CURRENT_CONFIG = config;
        if !old.is_null() {
            FcConfigDestroy(old);
        }
    }
    FcTrue
}

#[no_mangle]
pub unsafe extern "C" fn FcConfigGetCurrent() -> *mut FcConfig {
    if CURRENT_CONFIG.is_null() {
        let _ = FcInit();
    }
    CURRENT_CONFIG
}

unsafe fn resolve_cfg<'a>(config: *mut FcConfig) -> Option<&'a mut FcConfig> {
    let ptr_c = if config.is_null() {
        FcConfigGetCurrent()
    } else {
        config
    };
    if ptr_c.is_null() {
        None
    } else {
        Some(&mut *ptr_c)
    }
}

#[no_mangle]
pub unsafe extern "C" fn FcConfigParseAndLoad(
    config: *mut FcConfig,
    file: *const FcChar8,
    _complain: FcBool,
) -> FcBool {
    let (Some(cfg), Some(path)) = (resolve_cfg(config), fcstr_to_str(file)) else {
        return FcFalse;
    };
    let Some(bytes) = read_file_bytes(path) else {
        return FcFalse;
    };
    FcBool::from(parse_xml_into_config(cfg, &bytes))
}

#[no_mangle]
pub unsafe extern "C" fn FcConfigParseAndLoadFromMemory(
    config: *mut FcConfig,
    buffer: *const FcChar8,
    _complain: FcBool,
) -> FcBool {
    let (Some(cfg), Some(xml_str)) = (resolve_cfg(config), fcstr_to_str(buffer)) else {
        return FcFalse;
    };
    FcBool::from(parse_xml_into_config(cfg, xml_str.as_bytes()))
}

#[no_mangle]
pub unsafe extern "C" fn FcConfigAppFontAddFile(
    config: *mut FcConfig,
    file: *const FcChar8,
) -> FcBool {
    let (Some(cfg), Some(path)) = (resolve_cfg(config), fcstr_to_str(file)) else {
        return FcFalse;
    };
    FcBool::from(scan_file_into_fontset(cfg.app_fonts, &cfg.rules, path))
}

#[no_mangle]
pub unsafe extern "C" fn FcConfigAppFontAddDir(
    config: *mut FcConfig,
    dir: *const FcChar8,
) -> FcBool {
    let (Some(cfg), Some(path)) = (resolve_cfg(config), fcstr_to_str(dir)) else {
        return FcFalse;
    };
    FcBool::from(scan_dir_into_fontset(cfg.app_fonts, &cfg.rules, path))
}

#[no_mangle]
pub unsafe extern "C" fn FcConfigAppFontClear(config: *mut FcConfig) {
    let Some(cfg) = resolve_cfg(config) else {
        return;
    };
    FcFontSetDestroy(cfg.app_fonts);
    cfg.app_fonts = FcFontSetCreate();
}

#[no_mangle]
pub unsafe extern "C" fn FcConfigGetFonts(
    config: *mut FcConfig,
    set: c_int,
) -> *mut FcFontSet {
    let Some(cfg) = resolve_cfg(config) else {
        return ptr::null_mut();
    };
    if set == 1 {
        cfg.app_fonts
    } else {
        cfg.system_fonts
    }
}

#[no_mangle]
pub unsafe extern "C" fn FcConfigSubstitute(
    config: *mut FcConfig,
    p: *mut FcPattern,
    kind: c_int,
) -> FcBool {
    if p.is_null() {
        return FcFalse;
    }
    let Some(cfg) = resolve_cfg(config) else {
        return FcFalse;
    };
    apply_config_substitutions(&cfg.rules, &mut (*p).data, kind);
    FcTrue
}

#[no_mangle]
pub unsafe extern "C" fn FcDefaultSubstitute(pattern: *mut FcPattern) {
    if !pattern.is_null() {
        apply_default_substitutions(&mut (*pattern).data);
    }
}

// ============================================================================
// `FcPattern`, `FcCharSet`, `FcObjectSet`, `FcFontSet` C ABI
// ============================================================================

#[no_mangle]
pub extern "C" fn FcPatternCreate() -> *mut FcPattern {
    Box::into_raw(Box::new(FcPattern {
        refcount: 1,
        data: PatternData::new(),
        cached_charsets: Vec::new(),
    }))
}

#[no_mangle]
pub unsafe extern "C" fn FcPatternDuplicate(p: *const FcPattern) -> *mut FcPattern {
    if p.is_null() {
        return ptr::null_mut();
    }
    Box::into_raw(Box::new(FcPattern {
        refcount: 1,
        data: (*p).data.clone(),
        cached_charsets: Vec::new(),
    }))
}

#[no_mangle]
pub unsafe extern "C" fn FcPatternReference(p: *mut FcPattern) {
    if !p.is_null() {
        (*p).refcount = (*p).refcount.saturating_add(1);
    }
}

#[no_mangle]
pub unsafe extern "C" fn FcPatternDestroy(p: *mut FcPattern) {
    if p.is_null() {
        return;
    }
    if (*p).refcount > 1 {
        (*p).refcount -= 1;
        return;
    }
    drop(Box::from_raw(p));
}

#[no_mangle]
pub unsafe extern "C" fn FcPatternDel(p: *mut FcPattern, object: *const c_char) -> FcBool {
    let Some(obj) = cstr_to_str(object) else {
        return FcFalse;
    };
    if p.is_null() {
        return FcFalse;
    }
    FcBool::from((*p).data.del(obj))
}

#[no_mangle]
pub unsafe extern "C" fn FcPatternAddInteger(
    p: *mut FcPattern,
    object: *const c_char,
    i: c_int,
) -> FcBool {
    let Some(obj) = cstr_to_str(object) else {
        return FcFalse;
    };
    if p.is_null() {
        return FcFalse;
    }
    (*p).data.add(obj, FcVal::Integer(i));
    FcTrue
}

#[no_mangle]
pub unsafe extern "C" fn FcPatternAddDouble(
    p: *mut FcPattern,
    object: *const c_char,
    d: c_double,
) -> FcBool {
    let Some(obj) = cstr_to_str(object) else {
        return FcFalse;
    };
    if p.is_null() {
        return FcFalse;
    }
    (*p).data.add(obj, FcVal::Double(d));
    FcTrue
}

#[no_mangle]
pub unsafe extern "C" fn FcPatternAddString(
    p: *mut FcPattern,
    object: *const c_char,
    s: *const FcChar8,
) -> FcBool {
    let (Some(obj), Some(val)) = (cstr_to_str(object), fcstr_to_str(s)) else {
        return FcFalse;
    };
    if p.is_null() {
        return FcFalse;
    }
    (*p).data.add(obj, FcVal::from_str_c(val));
    FcTrue
}

#[no_mangle]
pub unsafe extern "C" fn FcPatternAddBool(
    p: *mut FcPattern,
    object: *const c_char,
    b: FcBool,
) -> FcBool {
    let Some(obj) = cstr_to_str(object) else {
        return FcFalse;
    };
    if p.is_null() {
        return FcFalse;
    }
    (*p).data.add(obj, FcVal::Bool(b));
    FcTrue
}

#[no_mangle]
pub unsafe extern "C" fn FcPatternAddCharSet(
    p: *mut FcPattern,
    object: *const c_char,
    c: *const FcCharSet,
) -> FcBool {
    let Some(obj) = cstr_to_str(object) else {
        return FcFalse;
    };
    if p.is_null() || c.is_null() {
        return FcFalse;
    }
    (*p).data.add(obj, FcVal::CharSet((*c).data.clone()));
    FcTrue
}

#[no_mangle]
pub unsafe extern "C" fn FcPatternGetInteger(
    p: *const FcPattern,
    object: *const c_char,
    n: c_int,
    i: *mut c_int,
) -> FcResult {
    if p.is_null() || i.is_null() || n < 0 {
        return FcResultNoMatch;
    }
    let Some(obj) = cstr_to_str(object) else {
        return FcResultNoMatch;
    };
    let Some(list) = (*p).data.get_list(obj) else {
        return FcResultNoMatch;
    };
    let Some(v) = list.get(n as usize) else {
        return FcResultNoId;
    };
    match *v {
        FcVal::Integer(iv) => {
            *i = iv;
            FcResultMatch
        }
        FcVal::Double(dv) => {
            *i = dv as c_int;
            FcResultMatch
        }
        _ => FcResultTypeMismatch,
    }
}

#[no_mangle]
pub unsafe extern "C" fn FcPatternGetDouble(
    p: *const FcPattern,
    object: *const c_char,
    n: c_int,
    d: *mut c_double,
) -> FcResult {
    if p.is_null() || d.is_null() || n < 0 {
        return FcResultNoMatch;
    }
    let Some(obj) = cstr_to_str(object) else {
        return FcResultNoMatch;
    };
    let Some(list) = (*p).data.get_list(obj) else {
        return FcResultNoMatch;
    };
    let Some(v) = list.get(n as usize) else {
        return FcResultNoId;
    };
    if let Some(dv) = v.as_f64() {
        *d = dv;
        FcResultMatch
    } else {
        FcResultTypeMismatch
    }
}

#[no_mangle]
pub unsafe extern "C" fn FcPatternGetString(
    p: *const FcPattern,
    object: *const c_char,
    n: c_int,
    s: *mut *mut FcChar8,
) -> FcResult {
    if p.is_null() || s.is_null() || n < 0 {
        return FcResultNoMatch;
    }
    let Some(obj) = cstr_to_str(object) else {
        return FcResultNoMatch;
    };
    let Some(list) = (*p).data.get_list(obj) else {
        return FcResultNoMatch;
    };
    let Some(v) = list.get(n as usize) else {
        return FcResultNoId;
    };
    match v {
        FcVal::StringC(bytes) => {
            *s = bytes.as_ptr() as *mut FcChar8;
            FcResultMatch
        }
        _ => FcResultTypeMismatch,
    }
}

#[no_mangle]
pub unsafe extern "C" fn FcPatternGetBool(
    p: *const FcPattern,
    object: *const c_char,
    n: c_int,
    b: *mut FcBool,
) -> FcResult {
    if p.is_null() || b.is_null() || n < 0 {
        return FcResultNoMatch;
    }
    let Some(obj) = cstr_to_str(object) else {
        return FcResultNoMatch;
    };
    let Some(list) = (*p).data.get_list(obj) else {
        return FcResultNoMatch;
    };
    let Some(v) = list.get(n as usize) else {
        return FcResultNoId;
    };
    match *v {
        FcVal::Bool(bv) => {
            *b = bv;
            FcResultMatch
        }
        _ => FcResultTypeMismatch,
    }
}

#[no_mangle]
pub unsafe extern "C" fn FcPatternGetCharSet(
    p: *const FcPattern,
    object: *const c_char,
    n: c_int,
    c: *mut *mut FcCharSet,
) -> FcResult {
    if p.is_null() || c.is_null() || n < 0 {
        return FcResultNoMatch;
    }
    let Some(obj) = cstr_to_str(object) else {
        return FcResultNoMatch;
    };
    let pat_mut = &mut *(p as *mut FcPattern);
    let Some(list) = pat_mut.data.get_list(obj) else {
        return FcResultNoMatch;
    };
    let Some(v) = list.get(n as usize) else {
        return FcResultNoId;
    };
    match v {
        FcVal::CharSet(cs_data) => {
            let mut boxed = Box::new(FcCharSet {
                data: cs_data.clone(),
            });
            let out_ptr = boxed.as_mut() as *mut FcCharSet;
            pat_mut.cached_charsets.push(boxed);
            *c = out_ptr;
            FcResultMatch
        }
        _ => FcResultTypeMismatch,
    }
}

#[no_mangle]
pub unsafe extern "C" fn FcNameParse(name: *const FcChar8) -> *mut FcPattern {
    let Some(spec) = fcstr_to_str(name) else {
        return ptr::null_mut();
    };
    Box::into_raw(Box::new(FcPattern {
        refcount: 1,
        data: parse_fc_name(spec),
        cached_charsets: Vec::new(),
    }))
}

#[no_mangle]
pub unsafe extern "C" fn FcNameUnparse(pat: *mut FcPattern) -> *mut FcChar8 {
    if pat.is_null() {
        return ptr::null_mut();
    }
    let bytes = unparse_fc_name(&(*pat).data);
    let raw = malloc(bytes.len()) as *mut FcChar8;
    if raw.is_null() {
        return ptr::null_mut();
    }
    ptr::copy_nonoverlapping(bytes.as_ptr(), raw, bytes.len());
    raw
}

#[no_mangle]
pub extern "C" fn FcCharSetCreate() -> *mut FcCharSet {
    Box::into_raw(Box::new(FcCharSet {
        data: CharSetData::new(),
    }))
}

#[no_mangle]
pub unsafe extern "C" fn FcCharSetDestroy(fcs: *mut FcCharSet) {
    if !fcs.is_null() {
        drop(Box::from_raw(fcs));
    }
}

#[no_mangle]
pub unsafe extern "C" fn FcCharSetCopy(src: *mut FcCharSet) -> *mut FcCharSet {
    if src.is_null() {
        return ptr::null_mut();
    }
    Box::into_raw(Box::new(FcCharSet {
        data: (*src).data.clone(),
    }))
}

#[no_mangle]
pub unsafe extern "C" fn FcCharSetAddChar(fcs: *mut FcCharSet, ucs4: FcChar32) -> FcBool {
    if fcs.is_null() {
        return FcFalse;
    }
    FcBool::from((*fcs).data.add_char(ucs4))
}

#[no_mangle]
pub unsafe extern "C" fn FcCharSetHasChar(fcs: *const FcCharSet, ucs4: FcChar32) -> FcBool {
    if fcs.is_null() {
        return FcFalse;
    }
    FcBool::from((*fcs).data.has_char(ucs4))
}

#[no_mangle]
pub unsafe extern "C" fn FcCharSetCount(a: *const FcCharSet) -> FcChar32 {
    if a.is_null() {
        0
    } else {
        (*a).data.count()
    }
}

#[no_mangle]
pub unsafe extern "C" fn FcCharSetSubtractCount(
    a: *const FcCharSet,
    b: *const FcCharSet,
) -> FcChar32 {
    if a.is_null() {
        return 0;
    }
    if b.is_null() {
        return (*a).data.count();
    }
    (*a).data.subtract_count(&(*b).data)
}

#[no_mangle]
pub extern "C" fn FcObjectSetCreate() -> *mut FcObjectSet {
    let b = Box::new(ObjectSetBacking {
        pub_set: FcObjectSet {
            nobject: 0,
            sobject: 0,
            objects: ptr::null_mut(),
        },
        strings: Vec::new(),
        ptrs: Vec::new(),
    });
    Box::into_raw(b) as *mut FcObjectSet
}

#[no_mangle]
pub unsafe extern "C" fn FcObjectSetAdd(os: *mut FcObjectSet, object: *const c_char) -> FcBool {
    let Some(s) = cstr_to_str(object) else {
        return FcFalse;
    };
    if os.is_null() {
        return FcFalse;
    }
    let back = &mut *(os as *mut ObjectSetBacking);
    let mut cbytes = Vec::with_capacity(s.len() + 1);
    cbytes.extend_from_slice(s.as_bytes());
    cbytes.push(0);
    back.strings.push(cbytes);
    back.ptrs.clear();
    for st in &back.strings {
        back.ptrs.push(st.as_ptr() as *const c_char);
    }
    back.pub_set.nobject = back.ptrs.len() as c_int;
    back.pub_set.sobject = back.ptrs.capacity() as c_int;
    back.pub_set.objects = back.ptrs.as_mut_ptr();
    FcTrue
}

#[no_mangle]
pub unsafe extern "C" fn FcObjectSetDestroy(os: *mut FcObjectSet) {
    if !os.is_null() {
        drop(Box::from_raw(os as *mut ObjectSetBacking));
    }
}

#[no_mangle]
pub unsafe extern "C" fn FcObjectSetBuild(first: *const c_char, mut args: ...) -> *mut FcObjectSet {
    let os = FcObjectSetCreate();
    if os.is_null() {
        return ptr::null_mut();
    }
    let mut cur = first;
    while !cur.is_null() {
        let _ = FcObjectSetAdd(os, cur);
        cur = args.next_arg::<*const c_char>();
    }
    os
}

#[no_mangle]
pub extern "C" fn FcFontSetCreate() -> *mut FcFontSet {
    let b = Box::new(FontSetBacking {
        pub_set: FcFontSet {
            nfont: 0,
            sfont: 0,
            fonts: ptr::null_mut(),
        },
        ptrs: Vec::new(),
    });
    Box::into_raw(b) as *mut FcFontSet
}

#[no_mangle]
pub unsafe extern "C" fn FcFontSetAdd(s: *mut FcFontSet, font: *mut FcPattern) -> FcBool {
    if s.is_null() || font.is_null() {
        return FcFalse;
    }
    let back = &mut *(s as *mut FontSetBacking);
    back.ptrs.push(font);
    back.pub_set.nfont = back.ptrs.len() as c_int;
    back.pub_set.sfont = back.ptrs.capacity() as c_int;
    back.pub_set.fonts = back.ptrs.as_mut_ptr();
    FcTrue
}

#[no_mangle]
pub unsafe extern "C" fn FcFontSetDestroy(s: *mut FcFontSet) {
    if s.is_null() {
        return;
    }
    let back = Box::from_raw(s as *mut FontSetBacking);
    for p in back.ptrs {
        FcPatternDestroy(p);
    }
}

unsafe fn collect_all_fonts(cfg: &FcConfig) -> Vec<*mut FcPattern> {
    let mut all = Vec::new();
    for fs_ptr in [cfg.app_fonts, cfg.system_fonts] {
        if !fs_ptr.is_null() {
            let n = (*fs_ptr).nfont.max(0) as usize;
            if n > 0 && !(*fs_ptr).fonts.is_null() {
                let slice = core::slice::from_raw_parts((*fs_ptr).fonts, n);
                all.extend_from_slice(slice);
            }
        }
    }
    all
}

#[no_mangle]
pub unsafe extern "C" fn FcFontList(
    config: *mut FcConfig,
    p: *mut FcPattern,
    os: *mut FcObjectSet,
) -> *mut FcFontSet {
    let out = FcFontSetCreate();
    let Some(cfg) = resolve_cfg(config) else {
        return out;
    };
    let empty_pat = PatternData::new();
    let filter = if p.is_null() {
        &empty_pat
    } else {
        &(*p).data
    };
    let obj_names: Option<Vec<String>> = if os.is_null() {
        None
    } else {
        let n = (*os).nobject.max(0) as usize;
        let mut names = Vec::with_capacity(n);
        if n > 0 && !(*os).objects.is_null() {
            for k in 0..n {
                if let Some(s) = cstr_to_str(*(*os).objects.add(k)) {
                    names.push(s.to_string());
                }
            }
        }
        Some(names)
    };

    for fptr in collect_all_fonts(cfg) {
        if fptr.is_null() {
            continue;
        }
        let fdata = &(*fptr).data;
        if font_matches_filter(filter, fdata) {
            let projected = project_font_objects(fdata, obj_names.as_deref());
            let new_pat = Box::into_raw(Box::new(FcPattern {
                refcount: 1,
                data: projected,
                cached_charsets: Vec::new(),
            }));
            let _ = FcFontSetAdd(out, new_pat);
        }
    }
    out
}

#[no_mangle]
pub unsafe extern "C" fn FcFontMatch(
    config: *mut FcConfig,
    p: *mut FcPattern,
    result: *mut FcResult,
) -> *mut FcPattern {
    if p.is_null() {
        if !result.is_null() {
            *result = FcResultNoMatch;
        }
        return ptr::null_mut();
    }
    let Some(cfg) = resolve_cfg(config) else {
        if !result.is_null() {
            *result = FcResultNoMatch;
        }
        return ptr::null_mut();
    };
    let candidates = collect_all_fonts(cfg);
    let mut best: Option<(*mut FcPattern, (u32, u32, u32, u32, u32))> = None;
    for fptr in candidates {
        if fptr.is_null() {
            continue;
        }
        let sc = score_font(&(*p).data, &(*fptr).data);
        if best.is_none_or(|(_, bsc)| sc < bsc) {
            best = Some((fptr, sc));
        }
    }
    let Some((winner, _)) = best else {
        if !result.is_null() {
            *result = FcResultNoMatch;
        }
        return ptr::null_mut();
    };
    if !result.is_null() {
        *result = FcResultMatch;
    }
    let matched_data = prepare_matched_font(&cfg.rules, &(*p).data, &(*winner).data);
    Box::into_raw(Box::new(FcPattern {
        refcount: 1,
        data: matched_data,
        cached_charsets: Vec::new(),
    }))
}

#[no_mangle]
pub unsafe extern "C" fn FcFontSort(
    config: *mut FcConfig,
    p: *mut FcPattern,
    trim: FcBool,
    csp: *mut *mut FcCharSet,
    result: *mut FcResult,
) -> *mut FcFontSet {
    if p.is_null() {
        if !result.is_null() {
            *result = FcResultNoMatch;
        }
        return ptr::null_mut();
    }
    let Some(cfg) = resolve_cfg(config) else {
        if !result.is_null() {
            *result = FcResultNoMatch;
        }
        return ptr::null_mut();
    };
    let mut scored: Vec<(*mut FcPattern, (u32, u32, u32, u32, u32))> = collect_all_fonts(cfg)
        .into_iter()
        .filter(|fp| !fp.is_null())
        .map(|fp| (fp, score_font(&(*p).data, &(*fp).data)))
        .collect();

    if scored.is_empty() {
        if !result.is_null() {
            *result = FcResultNoMatch;
        }
        return ptr::null_mut();
    }
    scored.sort_by_key(|&(_, sc)| sc);

    let out = FcFontSetCreate();
    let mut union_cs = CharSetData::new();
    for (idx, (fptr, _)) in scored.into_iter().enumerate() {
        let fdata = &(*fptr).data;
        let mut keep = true;
        if let Some(FcVal::CharSet(fcs)) = fdata.get_list("charset").and_then(|l| l.first()) {
            let added = union_cs.union_with(fcs);
            if trim != 0 && idx > 0 && !added {
                keep = false;
            }
        }
        if keep {
            let dup = FcPatternDuplicate(fptr);
            let _ = FcFontSetAdd(out, dup);
        }
    }
    if !csp.is_null() {
        *csp = Box::into_raw(Box::new(FcCharSet { data: union_cs }));
    }
    if !result.is_null() {
        *result = FcResultMatch;
    }
    out
}
