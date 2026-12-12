#![cfg_attr(target_os = "none", no_std)]
#![allow(non_snake_case, non_camel_case_types)]
//! First-party `#![no_std]` + `alloc` Rust implementation of the IJG `libjpeg` 8.0 / `libjpeg-turbo` C ABI
//! (`ports/libjpeg/`, `libjpeg.a`, `<jpeglib.h>`) for MIND Core ports (`650-DEV-0010`).

extern crate alloc;

pub mod codec;

use alloc::boxed::Box;
use alloc::vec;
use alloc::vec::Vec;
use core::ffi::{c_char, c_double, c_int, c_long, c_uint, c_ulong, c_void};
use core::ptr;
use codec::{
    channels_for_colorspace, decode_jpeg_pixels, encode_jpeg_pixels, parse_jpeg_header, EncodeParams, JpegError,
    JCS_GRAYSCALE, JCS_RGB, JCS_YCBCR,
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
    fn fread(ptr: *mut c_void, size: usize, nmemb: usize, stream: *mut c_void) -> usize;
    fn fwrite(ptr: *const c_void, size: usize, nmemb: usize, stream: *mut c_void) -> usize;
    fn fflush(stream: *mut c_void) -> c_int;
    fn exit(status: c_int) -> !;
}

pub const JPEG_HEADER_OK: c_int = 1;
pub const FALSE: c_int = 0;
pub const TRUE: c_int = 1;

const JERR_BAD_J_COLORSPACE: c_int = 5;
const JERR_BAD_STATE: c_int = 10;
const JERR_FILE_WRITE: c_int = 21;
const JERR_INPUT_EOF: c_int = 26;
const JERR_NO_SOI: c_int = 35;
const JERR_SOF_UNSUPPORTED: c_int = 40;
const JWRN_CORRUPT_DATA: c_int = 47;

#[repr(C)]
pub union MsgParm {
    pub i: [c_int; 8],
    pub s: [c_char; 80],
}

#[repr(C)]
pub struct jpeg_common_struct {
    pub err: *mut jpeg_error_mgr,
    pub mem: *mut c_void,
    pub progress: *mut c_void,
    pub client_data: *mut c_void,
    pub is_decompressor: c_int,
    pub global_state: c_int,
}

#[repr(C)]
pub struct jpeg_error_mgr {
    pub error_exit: Option<unsafe extern "C" fn(*mut jpeg_common_struct)>,
    pub emit_message: Option<unsafe extern "C" fn(*mut jpeg_common_struct, c_int)>,
    pub output_message: Option<unsafe extern "C" fn(*mut jpeg_common_struct)>,
    pub format_message: Option<unsafe extern "C" fn(*mut jpeg_common_struct, *mut c_char)>,
    pub reset_error_mgr: Option<unsafe extern "C" fn(*mut jpeg_common_struct)>,
    pub msg_code: c_int,
    pub msg_parm: MsgParm,
    pub trace_level: c_int,
    pub num_warnings: c_long,
    pub jpeg_message_table: *const *const c_char,
    pub last_jpeg_message: c_int,
    pub addon_message_table: *const *const c_char,
    pub first_addon_message: c_int,
    pub last_addon_message: c_int,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct jpeg_component_info {
    pub component_id: c_int,
    pub component_index: c_int,
    pub h_samp_factor: c_int,
    pub v_samp_factor: c_int,
    pub quant_tbl_no: c_int,
    pub dc_tbl_no: c_int,
    pub ac_tbl_no: c_int,
    pub width_in_blocks: c_uint,
    pub height_in_blocks: c_uint,
    pub DCT_h_scaled_size: c_int,
    pub DCT_v_scaled_size: c_int,
    pub downsampled_width: c_uint,
    pub downsampled_height: c_uint,
    pub component_needed: c_int,
}

impl Default for jpeg_component_info {
    fn default() -> Self {
        Self {
            component_id: 0,
            component_index: 0,
            h_samp_factor: 1,
            v_samp_factor: 1,
            quant_tbl_no: 0,
            dc_tbl_no: 0,
            ac_tbl_no: 0,
            width_in_blocks: 0,
            height_in_blocks: 0,
            DCT_h_scaled_size: 8,
            DCT_v_scaled_size: 8,
            downsampled_width: 0,
            downsampled_height: 0,
            component_needed: TRUE,
        }
    }
}

#[repr(C)]
pub struct jpeg_marker_struct {
    pub next: *mut jpeg_marker_struct,
    pub marker: u8,
    pub original_length: c_uint,
    pub data_length: c_uint,
    pub data: *mut u8,
}

#[repr(C)]
pub struct jpeg_destination_mgr {
    pub next_output_byte: *mut u8,
    pub free_in_buffer: usize,
    pub init_destination: Option<unsafe extern "C" fn(*mut jpeg_compress_struct)>,
    pub empty_output_buffer: Option<unsafe extern "C" fn(*mut jpeg_compress_struct) -> c_int>,
    pub term_destination: Option<unsafe extern "C" fn(*mut jpeg_compress_struct)>,
}

#[repr(C)]
pub struct jpeg_source_mgr {
    pub next_input_byte: *const u8,
    pub bytes_in_buffer: usize,
    pub init_source: Option<unsafe extern "C" fn(*mut jpeg_decompress_struct)>,
    pub fill_input_buffer: Option<unsafe extern "C" fn(*mut jpeg_decompress_struct) -> c_int>,
    pub skip_input_data: Option<unsafe extern "C" fn(*mut jpeg_decompress_struct, c_long)>,
    pub resync_to_restart: Option<unsafe extern "C" fn(*mut jpeg_decompress_struct, c_int) -> c_int>,
    pub term_source: Option<unsafe extern "C" fn(*mut jpeg_decompress_struct)>,
}

#[repr(C)]
pub struct jpeg_compress_struct {
    pub err: *mut jpeg_error_mgr,
    pub mem: *mut c_void,
    pub progress: *mut c_void,
    pub client_data: *mut c_void,
    pub is_decompressor: c_int,
    pub global_state: c_int,

    pub dest: *mut jpeg_destination_mgr,

    pub image_width: c_uint,
    pub image_height: c_uint,
    pub input_components: c_int,
    pub in_color_space: c_int,
    pub input_gamma: c_double,

    pub data_precision: c_int,
    pub num_components: c_int,
    pub jpeg_color_space: c_int,
    pub comp_info: *mut jpeg_component_info,

    pub arith_code: c_int,
    pub optimize_coding: c_int,
    pub CCIR601_sampling: c_int,
    pub smoothing_factor: c_int,
    pub dct_method: c_int,

    pub restart_interval: c_uint,
    pub restart_in_rows: c_int,

    pub write_JFIF_header: c_int,
    pub JFIF_major_version: u8,
    pub JFIF_minor_version: u8,
    pub density_unit: u8,
    pub X_density: u16,
    pub Y_density: u16,
    pub write_Adobe_marker: c_int,

    pub next_scanline: c_uint,
    pub progressive_mode: c_int,
    pub max_h_samp_factor: c_int,
    pub max_v_samp_factor: c_int,

    pub _mind_priv: *mut c_void,
}

#[repr(C)]
pub struct jpeg_decompress_struct {
    pub err: *mut jpeg_error_mgr,
    pub mem: *mut c_void,
    pub progress: *mut c_void,
    pub client_data: *mut c_void,
    pub is_decompressor: c_int,
    pub global_state: c_int,

    pub src: *mut jpeg_source_mgr,

    pub image_width: c_uint,
    pub image_height: c_uint,
    pub num_components: c_int,
    pub jpeg_color_space: c_int,

    pub out_color_space: c_int,
    pub scale_num: c_uint,
    pub scale_denom: c_uint,
    pub output_gamma: c_double,
    pub buffered_image: c_int,
    pub raw_data_out: c_int,
    pub dct_method: c_int,
    pub do_fancy_upsampling: c_int,
    pub do_block_smoothing: c_int,
    pub quantize_colors: c_int,
    pub dither_mode: c_int,
    pub two_pass_quantize: c_int,
    pub desired_number_of_colors: c_int,

    pub output_width: c_uint,
    pub output_height: c_uint,
    pub out_color_components: c_int,
    pub output_components: c_int,
    pub rec_outbuf_height: c_int,

    pub output_scanline: c_uint,
    pub input_scan_number: c_int,
    pub output_scan_number: c_int,

    pub saw_JFIF_marker: u8,
    pub JFIF_major_version: u8,
    pub JFIF_minor_version: u8,
    pub density_unit: u8,
    pub X_density: u16,
    pub Y_density: u16,
    pub saw_Adobe_marker: u8,
    pub Adobe_transform: u8,

    pub comp_info: *mut jpeg_component_info,
    pub marker_list: *mut jpeg_marker_struct,

    pub max_h_samp_factor: c_int,
    pub max_v_samp_factor: c_int,

    pub _mind_priv: *mut c_void,
}

enum BuiltinDest {
    None,
    Stdio(*mut c_void),
    Mem {
        outbuffer: *mut *mut u8,
        outsize: *mut c_ulong,
    },
}

struct CompressPriv {
    quality: i32,
    comp_array: [jpeg_component_info; 4],
    builtin_dest: BuiltinDest,
    dest_mgr: jpeg_destination_mgr,
    dest_scratch: Vec<u8>,
    scanline_buf: Vec<u8>,
}

enum BuiltinSrc {
    None,
    Stdio(*mut c_void),
    Mem(Vec<u8>),
}

struct SavedMarkerBox {
    _node: Box<jpeg_marker_struct>,
    _payload: Box<[u8]>,
}

struct DecompressPriv {
    comp_array: [jpeg_component_info; 4],
    builtin_src: BuiltinSrc,
    src_mgr: jpeg_source_mgr,
    src_scratch: Vec<u8>,
    raw_stream: Vec<u8>,
    decoded_pixels: Vec<u8>,
    save_mask: [bool; 256],
    save_limit: usize,
    saved_markers: Vec<SavedMarkerBox>,
}

unsafe extern "C" fn default_error_exit(cinfo: *mut jpeg_common_struct) {
    if !cinfo.is_null() && !(*cinfo).err.is_null() {
        if let Some(out_fn) = (*(*cinfo).err).output_message {
            out_fn(cinfo);
        }
    }
    exit(1);
}

unsafe extern "C" fn default_emit_message(cinfo: *mut jpeg_common_struct, msg_level: c_int) {
    if !cinfo.is_null() && !(*cinfo).err.is_null() && msg_level < 0 {
        (*(*cinfo).err).num_warnings += 1;
    }
}

unsafe extern "C" fn default_output_message(_cinfo: *mut jpeg_common_struct) {}

unsafe extern "C" fn default_format_message(cinfo: *mut jpeg_common_struct, buffer: *mut c_char) {
    if buffer.is_null() {
        return;
    }
    let code = if !cinfo.is_null() && !(*cinfo).err.is_null() {
        (*(*cinfo).err).msg_code
    } else {
        0
    };
    let msg: &[u8] = match code {
        JERR_NO_SOI => b"Not a JPEG file: does not start with 0xFF 0xD8\0",
        JERR_INPUT_EOF => b"Premature end of JPEG file\0",
        JERR_SOF_UNSUPPORTED => b"Unsupported JPEG process / SOF marker\0",
        JERR_BAD_J_COLORSPACE => b"Unsupported JPEG color space\0",
        JWRN_CORRUPT_DATA => b"Corrupt JPEG entropy or marker data\0",
        _ => b"JPEG processing error\0",
    };
    ptr::copy_nonoverlapping(msg.as_ptr(), buffer as *mut u8, msg.len());
}

unsafe extern "C" fn default_reset_error_mgr(cinfo: *mut jpeg_common_struct) {
    if !cinfo.is_null() && !(*cinfo).err.is_null() {
        (*(*cinfo).err).num_warnings = 0;
        (*(*cinfo).err).msg_code = 0;
    }
}

unsafe fn trigger_error(common: *mut jpeg_common_struct, code: c_int) -> ! {
    if !common.is_null() && !(*common).err.is_null() {
        (*(*common).err).msg_code = code;
        if let Some(cb) = (*(*common).err).error_exit {
            cb(common);
        }
    }
    exit(1);
}

fn map_jpeg_err(e: &JpegError) -> c_int {
    match e {
        JpegError::NotJpeg => JERR_NO_SOI,
        JpegError::Truncated => JERR_INPUT_EOF,
        JpegError::Corrupt(_) => JWRN_CORRUPT_DATA,
        JpegError::Unsupported(_) => JERR_SOF_UNSUPPORTED,
    }
}

#[no_mangle]
pub unsafe extern "C" fn jpeg_std_error(err: *mut jpeg_error_mgr) -> *mut jpeg_error_mgr {
    if err.is_null() {
        return ptr::null_mut();
    }
    ptr::write_bytes(err, 0, 1);
    (*err).error_exit = Some(default_error_exit);
    (*err).emit_message = Some(default_emit_message);
    (*err).output_message = Some(default_output_message);
    (*err).format_message = Some(default_format_message);
    (*err).reset_error_mgr = Some(default_reset_error_mgr);
    err
}

#[no_mangle]
pub unsafe extern "C" fn jpeg_CreateCompress(cinfo: *mut jpeg_compress_struct, _version: c_int, _structsize: usize) {
    if cinfo.is_null() {
        return;
    }
    let saved_err = (*cinfo).err;
    let saved_client = (*cinfo).client_data;
    ptr::write_bytes(cinfo, 0, 1);
    (*cinfo).err = saved_err;
    (*cinfo).client_data = saved_client;
    (*cinfo).is_decompressor = FALSE;
    (*cinfo).global_state = 100;
    (*cinfo).input_gamma = 1.0;
    (*cinfo).data_precision = 8;

    let mut priv_box = Box::new(CompressPriv {
        quality: 75,
        comp_array: [jpeg_component_info::default(); 4],
        builtin_dest: BuiltinDest::None,
        dest_mgr: jpeg_destination_mgr {
            next_output_byte: ptr::null_mut(),
            free_in_buffer: 0,
            init_destination: None,
            empty_output_buffer: None,
            term_destination: None,
        },
        dest_scratch: Vec::new(),
        scanline_buf: Vec::new(),
    });
    (*cinfo).comp_info = priv_box.comp_array.as_mut_ptr();
    (*cinfo)._mind_priv = Box::into_raw(priv_box) as *mut c_void;
}

#[no_mangle]
pub unsafe extern "C" fn jpeg_CreateDecompress(
    cinfo: *mut jpeg_decompress_struct,
    _version: c_int,
    _structsize: usize,
) {
    if cinfo.is_null() {
        return;
    }
    let saved_err = (*cinfo).err;
    let saved_client = (*cinfo).client_data;
    ptr::write_bytes(cinfo, 0, 1);
    (*cinfo).err = saved_err;
    (*cinfo).client_data = saved_client;
    (*cinfo).is_decompressor = TRUE;
    (*cinfo).global_state = 200;
    (*cinfo).scale_num = 1;
    (*cinfo).scale_denom = 1;
    (*cinfo).output_gamma = 1.0;
    (*cinfo).do_fancy_upsampling = TRUE;
    (*cinfo).do_block_smoothing = TRUE;
    (*cinfo).rec_outbuf_height = 1;

    let mut priv_box = Box::new(DecompressPriv {
        comp_array: [jpeg_component_info::default(); 4],
        builtin_src: BuiltinSrc::None,
        src_mgr: jpeg_source_mgr {
            next_input_byte: ptr::null(),
            bytes_in_buffer: 0,
            init_source: None,
            fill_input_buffer: None,
            skip_input_data: None,
            resync_to_restart: Some(jpeg_resync_to_restart),
            term_source: None,
        },
        src_scratch: Vec::new(),
        raw_stream: Vec::new(),
        decoded_pixels: Vec::new(),
        save_mask: [false; 256],
        save_limit: 0xFFFF,
        saved_markers: Vec::new(),
    });
    (*cinfo).comp_info = priv_box.comp_array.as_mut_ptr();
    (*cinfo)._mind_priv = Box::into_raw(priv_box) as *mut c_void;
}

#[no_mangle]
pub unsafe extern "C" fn jpeg_destroy_compress(cinfo: *mut jpeg_compress_struct) {
    if cinfo.is_null() {
        return;
    }
    if !(*cinfo)._mind_priv.is_null() {
        drop(Box::from_raw((*cinfo)._mind_priv as *mut CompressPriv));
        (*cinfo)._mind_priv = ptr::null_mut();
    }
    (*cinfo).comp_info = ptr::null_mut();
    (*cinfo).dest = ptr::null_mut();
    (*cinfo).global_state = 0;
}

#[no_mangle]
pub unsafe extern "C" fn jpeg_destroy_decompress(cinfo: *mut jpeg_decompress_struct) {
    if cinfo.is_null() {
        return;
    }
    if !(*cinfo)._mind_priv.is_null() {
        drop(Box::from_raw((*cinfo)._mind_priv as *mut DecompressPriv));
        (*cinfo)._mind_priv = ptr::null_mut();
    }
    (*cinfo).comp_info = ptr::null_mut();
    (*cinfo).marker_list = ptr::null_mut();
    (*cinfo).src = ptr::null_mut();
    (*cinfo).global_state = 0;
}

#[no_mangle]
pub unsafe extern "C" fn jpeg_destroy(cinfo: *mut jpeg_common_struct) {
    if cinfo.is_null() {
        return;
    }
    if (*cinfo).is_decompressor != 0 {
        jpeg_destroy_decompress(cinfo as *mut jpeg_decompress_struct);
    } else {
        jpeg_destroy_compress(cinfo as *mut jpeg_compress_struct);
    }
}

#[no_mangle]
pub unsafe extern "C" fn jpeg_abort_compress(cinfo: *mut jpeg_compress_struct) {
    if cinfo.is_null() || (*cinfo)._mind_priv.is_null() {
        return;
    }
    let p = &mut *((*cinfo)._mind_priv as *mut CompressPriv);
    p.scanline_buf.clear();
    (*cinfo).global_state = 100;
}

#[no_mangle]
pub unsafe extern "C" fn jpeg_abort_decompress(cinfo: *mut jpeg_decompress_struct) {
    if cinfo.is_null() || (*cinfo)._mind_priv.is_null() {
        return;
    }
    let p = &mut *((*cinfo)._mind_priv as *mut DecompressPriv);
    p.raw_stream.clear();
    p.decoded_pixels.clear();
    p.saved_markers.clear();
    (*cinfo).marker_list = ptr::null_mut();
    (*cinfo).global_state = 200;
}

#[no_mangle]
pub unsafe extern "C" fn jpeg_abort(cinfo: *mut jpeg_common_struct) {
    if cinfo.is_null() {
        return;
    }
    if (*cinfo).is_decompressor != 0 {
        jpeg_abort_decompress(cinfo as *mut jpeg_decompress_struct);
    } else {
        jpeg_abort_compress(cinfo as *mut jpeg_compress_struct);
    }
}

#[no_mangle]
pub unsafe extern "C" fn jpeg_stdio_dest(cinfo: *mut jpeg_compress_struct, outfile: *mut c_void) {
    if cinfo.is_null() || (*cinfo)._mind_priv.is_null() {
        return;
    }
    let p = &mut *((*cinfo)._mind_priv as *mut CompressPriv);
    p.builtin_dest = BuiltinDest::Stdio(outfile);
    p.dest_scratch = vec![0u8; 4096];
    p.dest_mgr.next_output_byte = p.dest_scratch.as_mut_ptr();
    p.dest_mgr.free_in_buffer = p.dest_scratch.len();
    (*cinfo).dest = &mut p.dest_mgr;
}

#[no_mangle]
pub unsafe extern "C" fn jpeg_mem_dest(
    cinfo: *mut jpeg_compress_struct,
    outbuffer: *mut *mut u8,
    outsize: *mut c_ulong,
) {
    if cinfo.is_null() || (*cinfo)._mind_priv.is_null() {
        return;
    }
    if outbuffer.is_null() || outsize.is_null() {
        trigger_error(cinfo as *mut jpeg_common_struct, JERR_BAD_STATE);
    }
    let p = &mut *((*cinfo)._mind_priv as *mut CompressPriv);
    p.builtin_dest = BuiltinDest::Mem { outbuffer, outsize };
    p.dest_scratch = vec![0u8; 4096];
    p.dest_mgr.next_output_byte = p.dest_scratch.as_mut_ptr();
    p.dest_mgr.free_in_buffer = p.dest_scratch.len();
    (*cinfo).dest = &mut p.dest_mgr;
}

#[no_mangle]
pub unsafe extern "C" fn jpeg_stdio_src(cinfo: *mut jpeg_decompress_struct, infile: *mut c_void) {
    if cinfo.is_null() || (*cinfo)._mind_priv.is_null() {
        return;
    }
    let p = &mut *((*cinfo)._mind_priv as *mut DecompressPriv);
    p.builtin_src = BuiltinSrc::Stdio(infile);
    p.src_scratch.clear();
    p.src_mgr.next_input_byte = ptr::null();
    p.src_mgr.bytes_in_buffer = 0;
    (*cinfo).src = &mut p.src_mgr;
}

#[no_mangle]
pub unsafe extern "C" fn jpeg_mem_src(
    cinfo: *mut jpeg_decompress_struct,
    inbuffer: *const u8,
    insize: c_ulong,
) {
    if cinfo.is_null() || (*cinfo)._mind_priv.is_null() {
        return;
    }
    if inbuffer.is_null() || insize == 0 {
        trigger_error(cinfo as *mut jpeg_common_struct, JERR_INPUT_EOF);
    }
    let slice = core::slice::from_raw_parts(inbuffer, insize as usize);
    let p = &mut *((*cinfo)._mind_priv as *mut DecompressPriv);
    p.builtin_src = BuiltinSrc::Mem(slice.to_vec());
    p.src_mgr.next_input_byte = inbuffer;
    p.src_mgr.bytes_in_buffer = insize as usize;
    (*cinfo).src = &mut p.src_mgr;
}

#[no_mangle]
pub unsafe extern "C" fn jpeg_set_defaults(cinfo: *mut jpeg_compress_struct) {
    if cinfo.is_null() || (*cinfo)._mind_priv.is_null() {
        return;
    }
    (*cinfo).data_precision = 8;
    (*cinfo).density_unit = 0;
    (*cinfo).X_density = 1;
    (*cinfo).Y_density = 1;
    (*cinfo).JFIF_major_version = 1;
    (*cinfo).JFIF_minor_version = 1;
    jpeg_default_colorspace(cinfo);
    jpeg_set_quality(cinfo, 75, TRUE);
}

#[no_mangle]
pub unsafe extern "C" fn jpeg_default_colorspace(cinfo: *mut jpeg_compress_struct) {
    if cinfo.is_null() {
        return;
    }
    let jcs = match (*cinfo).in_color_space {
        JCS_GRAYSCALE => JCS_GRAYSCALE,
        _ => JCS_YCBCR,
    };
    jpeg_set_colorspace(cinfo, jcs);
}

#[no_mangle]
pub unsafe extern "C" fn jpeg_set_colorspace(cinfo: *mut jpeg_compress_struct, colorspace: c_int) {
    if cinfo.is_null() || (*cinfo)._mind_priv.is_null() {
        return;
    }
    let p = &mut *((*cinfo)._mind_priv as *mut CompressPriv);
    (*cinfo).jpeg_color_space = colorspace;
    (*cinfo).write_JFIF_header = TRUE;
    if colorspace == JCS_GRAYSCALE {
        (*cinfo).num_components = 1;
        p.comp_array[0] = jpeg_component_info {
            component_id: 1,
            component_index: 0,
            h_samp_factor: 1,
            v_samp_factor: 1,
            quant_tbl_no: 0,
            dc_tbl_no: 0,
            ac_tbl_no: 0,
            ..Default::default()
        };
    } else {
        (*cinfo).num_components = 3;
        p.comp_array[0] = jpeg_component_info {
            component_id: 1,
            component_index: 0,
            h_samp_factor: 2,
            v_samp_factor: 2,
            quant_tbl_no: 0,
            dc_tbl_no: 0,
            ac_tbl_no: 0,
            ..Default::default()
        };
        p.comp_array[1] = jpeg_component_info {
            component_id: 2,
            component_index: 1,
            h_samp_factor: 1,
            v_samp_factor: 1,
            quant_tbl_no: 1,
            dc_tbl_no: 1,
            ac_tbl_no: 1,
            ..Default::default()
        };
        p.comp_array[2] = jpeg_component_info {
            component_id: 3,
            component_index: 2,
            h_samp_factor: 1,
            v_samp_factor: 1,
            quant_tbl_no: 1,
            dc_tbl_no: 1,
            ac_tbl_no: 1,
            ..Default::default()
        };
    }
}

#[no_mangle]
pub unsafe extern "C" fn jpeg_set_quality(cinfo: *mut jpeg_compress_struct, quality: c_int, _force_baseline: c_int) {
    if cinfo.is_null() || (*cinfo)._mind_priv.is_null() {
        return;
    }
    let p = &mut *((*cinfo)._mind_priv as *mut CompressPriv);
    p.quality = quality.clamp(1, 100);
}

#[no_mangle]
pub unsafe extern "C" fn jpeg_simple_progression(cinfo: *mut jpeg_compress_struct) {
    if !cinfo.is_null() {
        (*cinfo).progressive_mode = TRUE;
    }
}

#[no_mangle]
pub unsafe extern "C" fn jpeg_start_compress(cinfo: *mut jpeg_compress_struct, _write_all_tables: c_int) {
    if cinfo.is_null() || (*cinfo)._mind_priv.is_null() {
        return;
    }
    let Some(in_ch) = channels_for_colorspace((*cinfo).in_color_space) else {
        trigger_error(cinfo as *mut jpeg_common_struct, JERR_BAD_J_COLORSPACE);
    };
    if (*cinfo).image_width == 0 || (*cinfo).image_height == 0 {
        trigger_error(cinfo as *mut jpeg_common_struct, JERR_BAD_STATE);
    }
    (*cinfo).input_components = in_ch as c_int;
    (*cinfo).next_scanline = 0;
    (*cinfo).global_state = 101;
    let p = &mut *((*cinfo)._mind_priv as *mut CompressPriv);
    p.scanline_buf.clear();
    p.scanline_buf
        .reserve(((*cinfo).image_width as usize) * ((*cinfo).image_height as usize) * in_ch);
}

#[no_mangle]
pub unsafe extern "C" fn jpeg_write_scanlines(
    cinfo: *mut jpeg_compress_struct,
    scanlines: *mut *mut u8,
    num_lines: c_uint,
) -> c_uint {
    if cinfo.is_null() || (*cinfo)._mind_priv.is_null() || scanlines.is_null() {
        return 0;
    }
    if (*cinfo).global_state != 101 {
        trigger_error(cinfo as *mut jpeg_common_struct, JERR_BAD_STATE);
    }
    let Some(in_ch) = channels_for_colorspace((*cinfo).in_color_space) else {
        trigger_error(cinfo as *mut jpeg_common_struct, JERR_BAD_J_COLORSPACE);
    };
    let row_bytes = ((*cinfo).image_width as usize) * in_ch;
    let remaining = (*cinfo).image_height.saturating_sub((*cinfo).next_scanline);
    let take = num_lines.min(remaining);
    let p = &mut *((*cinfo)._mind_priv as *mut CompressPriv);
    for i in 0..take as usize {
        let row_ptr = *scanlines.add(i);
        if row_ptr.is_null() {
            break;
        }
        let slice = core::slice::from_raw_parts(row_ptr as *const u8, row_bytes);
        p.scanline_buf.extend_from_slice(slice);
        (*cinfo).next_scanline += 1;
    }
    take
}

#[no_mangle]
pub unsafe extern "C" fn jpeg_finish_compress(cinfo: *mut jpeg_compress_struct) {
    if cinfo.is_null() || (*cinfo)._mind_priv.is_null() {
        return;
    }
    if (*cinfo).global_state != 101 || (*cinfo).next_scanline < (*cinfo).image_height {
        trigger_error(cinfo as *mut jpeg_common_struct, JERR_BAD_STATE);
    }
    let p = &mut *((*cinfo)._mind_priv as *mut CompressPriv);
    let luma_samp = (
        p.comp_array[0].h_samp_factor.clamp(1, 2) as u8,
        p.comp_array[0].v_samp_factor.clamp(1, 2) as u8,
    );
    let params = EncodeParams {
        width: (*cinfo).image_width,
        height: (*cinfo).image_height,
        in_color_space: (*cinfo).in_color_space,
        jpeg_color_space: (*cinfo).jpeg_color_space,
        quality: p.quality,
        progressive: (*cinfo).progressive_mode != 0,
        restart_interval: (*cinfo).restart_interval as u16,
        write_jfif: (*cinfo).write_JFIF_header != 0,
        density_unit: (*cinfo).density_unit,
        x_density: (*cinfo).X_density,
        y_density: (*cinfo).Y_density,
        luma_samp,
    };

    let encoded = match encode_jpeg_pixels(&params, &p.scanline_buf) {
        Ok(b) => b,
        Err(e) => trigger_error(cinfo as *mut jpeg_common_struct, map_jpeg_err(&e)),
    };
    p.scanline_buf.clear();

    match p.builtin_dest {
        BuiltinDest::Stdio(fp) => {
            if fp.is_null()
                || fwrite(encoded.as_ptr() as *const c_void, 1, encoded.len(), fp) != encoded.len()
                || fflush(fp) != 0
            {
                trigger_error(cinfo as *mut jpeg_common_struct, JERR_FILE_WRITE);
            }
        }
        BuiltinDest::Mem { outbuffer, outsize } => {
            // Allocate output buffer with `malloc` when `*outbuffer == NULL` or too small, matching libjpeg contract.
            if (*outbuffer).is_null() || (*outsize as usize) < encoded.len() {
                let raw = malloc(encoded.len().max(1)) as *mut u8;
                if raw.is_null() {
                    trigger_error(cinfo as *mut jpeg_common_struct, JERR_BAD_STATE);
                }
                *outbuffer = raw;
            }
            ptr::copy_nonoverlapping(encoded.as_ptr(), *outbuffer, encoded.len());
            *outsize = encoded.len() as c_ulong;
        }
        BuiltinDest::None => {
            // Custom `jpeg_destination_mgr` callback stream.
            if (*cinfo).dest.is_null() {
                trigger_error(cinfo as *mut jpeg_common_struct, JERR_BAD_STATE);
            }
            let dmgr = &mut *(*cinfo).dest;
            if let Some(init_fn) = dmgr.init_destination {
                init_fn(cinfo);
            }
            let mut off = 0usize;
            while off < encoded.len() {
                if dmgr.free_in_buffer == 0 {
                    let Some(empty_fn) = dmgr.empty_output_buffer else {
                        trigger_error(cinfo as *mut jpeg_common_struct, JERR_FILE_WRITE);
                    };
                    if empty_fn(cinfo) == 0 || dmgr.free_in_buffer == 0 {
                        trigger_error(cinfo as *mut jpeg_common_struct, JERR_FILE_WRITE);
                    }
                }
                let n = (encoded.len() - off).min(dmgr.free_in_buffer);
                ptr::copy_nonoverlapping(encoded[off..].as_ptr(), dmgr.next_output_byte, n);
                dmgr.next_output_byte = dmgr.next_output_byte.add(n);
                dmgr.free_in_buffer -= n;
                off += n;
            }
            if let Some(term_fn) = dmgr.term_destination {
                term_fn(cinfo);
            }
        }
    }

    (*cinfo).global_state = 100;
}

unsafe fn slurp_input_stream(cinfo: *mut jpeg_decompress_struct) -> Vec<u8> {
    let p = &mut *((*cinfo)._mind_priv as *mut DecompressPriv);
    match &p.builtin_src {
        BuiltinSrc::Mem(bytes) => bytes.clone(),
        BuiltinSrc::Stdio(fp_ref) => {
            let fp = *fp_ref;
            if fp.is_null() {
                trigger_error(cinfo as *mut jpeg_common_struct, JERR_INPUT_EOF);
            }
            let mut out = Vec::new();
            let mut chunk = [0u8; 4096];
            loop {
                let n = fread(chunk.as_mut_ptr() as *mut c_void, 1, chunk.len(), fp);
                if n == 0 {
                    break;
                }
                out.extend_from_slice(&chunk[..n]);
            }
            out
        }
        BuiltinSrc::None => {
            if (*cinfo).src.is_null() {
                trigger_error(cinfo as *mut jpeg_common_struct, JERR_BAD_STATE);
            }
            let smgr = &mut *(*cinfo).src;
            if let Some(init_fn) = smgr.init_source {
                init_fn(cinfo);
            }
            let mut out = Vec::new();
            loop {
                if smgr.bytes_in_buffer > 0 && !smgr.next_input_byte.is_null() {
                    let chunk = core::slice::from_raw_parts(smgr.next_input_byte, smgr.bytes_in_buffer);
                    out.extend_from_slice(chunk);
                    smgr.next_input_byte = smgr.next_input_byte.add(smgr.bytes_in_buffer);
                    smgr.bytes_in_buffer = 0;
                    if out.len() >= 2 && out.ends_with(&[0xFF, 0xD9]) {
                        break;
                    }
                }
                let Some(fill_fn) = smgr.fill_input_buffer else {
                    break;
                };
                if fill_fn(cinfo) == 0 || smgr.bytes_in_buffer == 0 {
                    break;
                }
                // Detect synthetic EOI (`FF D9`) returned by standard EOF fillers.
                if smgr.bytes_in_buffer == 2
                    && *smgr.next_input_byte == 0xFF
                    && *smgr.next_input_byte.add(1) == 0xD9
                    && out.is_empty()
                {
                    break;
                }
            }
            if let Some(term_fn) = smgr.term_source {
                term_fn(cinfo);
            }
            out
        }
    }
}

#[no_mangle]
pub unsafe extern "C" fn jpeg_save_markers(
    cinfo: *mut jpeg_decompress_struct,
    marker_code: c_int,
    length_limit: c_uint,
) {
    if cinfo.is_null() || (*cinfo)._mind_priv.is_null() {
        return;
    }
    let p = &mut *((*cinfo)._mind_priv as *mut DecompressPriv);
    if (0..256).contains(&marker_code) {
        p.save_mask[marker_code as usize] = length_limit > 0;
        p.save_limit = length_limit as usize;
    }
}

#[no_mangle]
pub unsafe extern "C" fn jpeg_read_header(cinfo: *mut jpeg_decompress_struct, _require_image: c_int) -> c_int {
    if cinfo.is_null() || (*cinfo)._mind_priv.is_null() {
        return 0;
    }
    let bytes = slurp_input_stream(cinfo);
    let p = &mut *((*cinfo)._mind_priv as *mut DecompressPriv);
    let info = match parse_jpeg_header(&bytes, &p.save_mask, p.save_limit) {
        Ok(i) => i,
        Err(e) => trigger_error(cinfo as *mut jpeg_common_struct, map_jpeg_err(&e)),
    };
    p.raw_stream = bytes;

    (*cinfo).image_width = info.width;
    (*cinfo).image_height = info.height;
    (*cinfo).num_components = info.num_components as c_int;
    (*cinfo).jpeg_color_space = info.jpeg_color_space;
    (*cinfo).out_color_space = if info.num_components == 1 { JCS_GRAYSCALE } else { JCS_RGB };
    (*cinfo).saw_JFIF_marker = u8::from(info.saw_jfif);
    (*cinfo).JFIF_major_version = info.jfif_major;
    (*cinfo).JFIF_minor_version = info.jfif_minor;
    (*cinfo).density_unit = info.density_unit;
    (*cinfo).X_density = info.x_density;
    (*cinfo).Y_density = info.y_density;
    (*cinfo).saw_Adobe_marker = u8::from(info.saw_adobe);
    (*cinfo).Adobe_transform = info.adobe_transform;
    (*cinfo).max_h_samp_factor = c_int::from(info.max_h);
    (*cinfo).max_v_samp_factor = c_int::from(info.max_v);

    for (i, cs) in info.comps.iter().enumerate() {
        p.comp_array[i] = jpeg_component_info {
            component_id: c_int::from(cs.id),
            component_index: i as c_int,
            h_samp_factor: c_int::from(cs.h_samp),
            v_samp_factor: c_int::from(cs.v_samp),
            quant_tbl_no: c_int::from(cs.q_tbl),
            ..Default::default()
        };
    }

    // Build linked list of saved markers (`marker_list`) if requested via `jpeg_save_markers`.
    p.saved_markers.clear();
    let mut head: *mut jpeg_marker_struct = ptr::null_mut();
    for m in info.markers.into_iter().rev() {
        let mut payload = m.data.into_boxed_slice();
        let len = payload.len() as c_uint;
        let data_ptr = payload.as_mut_ptr();
        let mut node = Box::new(jpeg_marker_struct {
            next: head,
            marker: m.marker,
            original_length: len,
            data_length: len,
            data: data_ptr,
        });
        head = &mut *node;
        p.saved_markers.push(SavedMarkerBox { _node: node, _payload: payload });
    }
    (*cinfo).marker_list = head;
    (*cinfo).global_state = 202;
    JPEG_HEADER_OK
}

#[no_mangle]
pub unsafe extern "C" fn jpeg_calc_output_dimensions(cinfo: *mut jpeg_decompress_struct) {
    if cinfo.is_null() {
        return;
    }
    let Some(ch) = channels_for_colorspace((*cinfo).out_color_space) else {
        trigger_error(cinfo as *mut jpeg_common_struct, JERR_BAD_J_COLORSPACE);
    };
    (*cinfo).output_width = (*cinfo).image_width;
    (*cinfo).output_height = (*cinfo).image_height;
    (*cinfo).out_color_components = ch as c_int;
    (*cinfo).output_components = ch as c_int;
    (*cinfo).rec_outbuf_height = 1;
}

#[no_mangle]
pub unsafe extern "C" fn jpeg_start_decompress(cinfo: *mut jpeg_decompress_struct) -> c_int {
    if cinfo.is_null() || (*cinfo)._mind_priv.is_null() {
        return FALSE;
    }
    if (*cinfo).global_state != 202 {
        trigger_error(cinfo as *mut jpeg_common_struct, JERR_BAD_STATE);
    }
    jpeg_calc_output_dimensions(cinfo);
    let p = &mut *((*cinfo)._mind_priv as *mut DecompressPriv);
    let (_, pixels) = match decode_jpeg_pixels(&p.raw_stream, (*cinfo).out_color_space) {
        Ok(res) => res,
        Err(e) => trigger_error(cinfo as *mut jpeg_common_struct, map_jpeg_err(&e)),
    };
    p.decoded_pixels = pixels;
    (*cinfo).output_scanline = 0;
    (*cinfo).input_scan_number = 1;
    (*cinfo).output_scan_number = 1;
    (*cinfo).global_state = 205;
    TRUE
}

#[no_mangle]
pub unsafe extern "C" fn jpeg_read_scanlines(
    cinfo: *mut jpeg_decompress_struct,
    scanlines: *mut *mut u8,
    max_lines: c_uint,
) -> c_uint {
    if cinfo.is_null() || (*cinfo)._mind_priv.is_null() || scanlines.is_null() {
        return 0;
    }
    if (*cinfo).global_state != 205 {
        trigger_error(cinfo as *mut jpeg_common_struct, JERR_BAD_STATE);
    }
    let row_bytes = ((*cinfo).output_width as usize) * ((*cinfo).output_components as usize);
    let remaining = (*cinfo).output_height.saturating_sub((*cinfo).output_scanline);
    let take = max_lines.min(remaining);
    let p = &*((*cinfo)._mind_priv as *const DecompressPriv);
    for i in 0..take as usize {
        let dst = *scanlines.add(i);
        if dst.is_null() {
            break;
        }
        let y = (*cinfo).output_scanline as usize;
        let src_off = y * row_bytes;
        ptr::copy_nonoverlapping(p.decoded_pixels[src_off..].as_ptr(), dst, row_bytes);
        (*cinfo).output_scanline += 1;
    }
    take
}

#[no_mangle]
pub unsafe extern "C" fn jpeg_finish_decompress(cinfo: *mut jpeg_decompress_struct) -> c_int {
    if cinfo.is_null() || (*cinfo)._mind_priv.is_null() {
        return FALSE;
    }
    let p = &mut *((*cinfo)._mind_priv as *mut DecompressPriv);
    p.decoded_pixels.clear();
    p.raw_stream.clear();
    (*cinfo).global_state = 200;
    TRUE
}

#[no_mangle]
pub unsafe extern "C" fn jpeg_resync_to_restart(_cinfo: *mut jpeg_decompress_struct, _desired: c_int) -> c_int {
    TRUE
}
