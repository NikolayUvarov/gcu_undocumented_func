#![cfg_attr(target_os = "none", no_std)]
#![allow(non_snake_case, non_camel_case_types)]
//! First-party `#![no_std]` + `alloc` Rust implementation of Xiph `libvorbis` & `libvorbisfile`
//! 1.3.7 C ABI (`ports/libvorbis/`, `libvorbis.a`, `<vorbis/codec.h>`, `<vorbis/vorbisfile.h>`)
//! over `ports/libogg` for MIND Core ports (`650-DEV-0013`).

extern crate alloc;

pub mod vorbis_core;

use alloc::boxed::Box;
use alloc::format;
use alloc::vec;
use alloc::vec::Vec;
use core::ffi::{c_char, c_double, c_float, c_int, c_long, c_uchar, c_void};
use core::ptr;
use vorbis_core::{
    SynthesisDsp, VorbisSetup, OV_EBADHEADER, OV_EFAULT, OV_EINVAL, OV_ENOSEEK, OV_ENOTVORBIS,
    OV_EOF, OV_EREAD, OV_FALSE,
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

// `ports/libogg` C ABI structs & functions
#[repr(C)]
pub struct oggpack_buffer {
    pub endbyte: c_long,
    pub endbit: c_int,
    pub buffer: *mut c_uchar,
    pub ptr: *mut c_uchar,
    pub storage: c_long,
}

#[repr(C)]
pub struct ogg_page {
    pub header: *mut c_uchar,
    pub header_len: c_long,
    pub body: *mut c_uchar,
    pub body_len: c_long,
}

#[repr(C)]
pub struct ogg_stream_state {
    pub body_data: *mut c_uchar,
    pub body_storage: c_long,
    pub body_fill: c_long,
    pub body_returned: c_long,
    pub lacing_vals: *mut c_int,
    pub granule_vals: *mut i64,
    pub lacing_storage: c_long,
    pub lacing_fill: c_long,
    pub lacing_packet: c_long,
    pub lacing_returned: c_long,
    pub header: [c_uchar; 282],
    pub header_fill: c_int,
    pub e_o_s: c_int,
    pub b_o_s: c_int,
    pub serialno: c_long,
    pub pageno: c_long,
    pub packetno: i64,
    pub granulepos: i64,
    pub _mind_priv: *mut c_void,
}

#[repr(C)]
pub struct ogg_packet {
    pub packet: *mut c_uchar,
    pub bytes: c_long,
    pub b_o_s: c_long,
    pub e_o_s: c_long,
    pub granulepos: i64,
    pub packetno: i64,
}

#[repr(C)]
pub struct ogg_sync_state {
    pub data: *mut c_uchar,
    pub storage: c_int,
    pub fill: c_int,
    pub returned: c_int,
    pub unsynced: c_int,
    pub headerbytes: c_int,
    pub bodybytes: c_int,
}

extern "C" {
    fn ogg_sync_init(oy: *mut ogg_sync_state) -> c_int;
    fn ogg_sync_clear(oy: *mut ogg_sync_state) -> c_int;
    fn ogg_sync_buffer(oy: *mut ogg_sync_state, size: c_long) -> *mut c_char;
    fn ogg_sync_wrote(oy: *mut ogg_sync_state, bytes: c_long) -> c_int;
    fn ogg_sync_pageout(oy: *mut ogg_sync_state, og: *mut ogg_page) -> c_int;
    fn ogg_stream_init(os: *mut ogg_stream_state, serialno: c_int) -> c_int;
    fn ogg_stream_clear(os: *mut ogg_stream_state) -> c_int;
    fn ogg_stream_pagein(os: *mut ogg_stream_state, og: *mut ogg_page) -> c_int;
    fn ogg_stream_packetout(os: *mut ogg_stream_state, op: *mut ogg_packet) -> c_int;
    fn ogg_page_serialno(og: *const ogg_page) -> c_int;
    fn ogg_page_granulepos(og: *const ogg_page) -> i64;
}

// `<vorbis/codec.h>` C ABI structs
#[repr(C)]
pub struct vorbis_info {
    pub version: c_int,
    pub channels: c_int,
    pub rate: c_long,
    pub bitrate_upper: c_long,
    pub bitrate_nominal: c_long,
    pub bitrate_lower: c_long,
    pub bitrate_window: c_long,
    pub codec_setup: *mut c_void,
}

#[repr(C)]
pub struct vorbis_comment {
    pub user_comments: *mut *mut c_char,
    pub comment_lengths: *mut c_int,
    pub comments: c_int,
    pub vendor: *mut c_char,
}

#[repr(C)]
pub struct vorbis_dsp_state {
    pub analysisp: c_int,
    pub vi: *mut vorbis_info,
    pub pcm: *mut *mut c_float,
    pub pcmret: *mut *mut c_float,
    pub pcm_storage: c_int,
    pub pcm_current: c_int,
    pub pcm_returned: c_int,
    pub preextrapolate: c_int,
    pub eofflag: c_int,
    pub lW: c_long,
    pub W: c_long,
    pub nW: c_long,
    pub centerW: c_long,
    pub granulepos: i64,
    pub sequence: i64,
    pub backend_state: *mut c_void,
}

#[repr(C)]
pub struct vorbis_block {
    pub pcm: *mut *mut c_float,
    pub opb: oggpack_buffer,
    pub lW: c_long,
    pub W: c_long,
    pub nW: c_long,
    pub pcmend: c_int,
    pub mode: c_int,
    pub eofflag: c_int,
    pub granulepos: i64,
    pub sequence: i64,
    pub vd: *mut vorbis_dsp_state,
    pub localstore: *mut c_void,
    pub localtop: c_long,
    pub localalloc: c_long,
    pub totaluse: c_long,
    pub reap: *mut c_void,
    pub internal: *mut c_void,
}

struct CommentBacking {
    vendor_c: Vec<u8>,
    entries_c: Vec<Vec<u8>>,
    lengths: Vec<c_int>,
    ptrs: Vec<*mut c_char>,
}

struct DspBacking {
    dsp: SynthesisDsp,
    ch_ptrs: Vec<*mut c_float>,
}

struct BlockBacking {
    decoded: Option<(usize, Vec<Vec<f32>>)>,
}

unsafe fn cstr_to_str<'a>(p: *const c_char) -> Option<&'a str> {
    if p.is_null() {
        return None;
    }
    let b = p as *const u8;
    let mut n = 0usize;
    while *b.add(n) != 0 {
        n += 1;
    }
    core::str::from_utf8(core::slice::from_raw_parts(b, n)).ok()
}

// ============================================================================
// `<vorbis/codec.h>` Implementation
// ============================================================================

#[no_mangle]
pub extern "C" fn vorbis_version_string() -> *const c_char {
    b"MIND Core ports/libvorbis 1.3.7\0".as_ptr() as *const c_char
}

#[no_mangle]
pub unsafe extern "C" fn vorbis_info_init(vi: *mut vorbis_info) {
    if !vi.is_null() {
        ptr::write_bytes(vi, 0, 1);
    }
}

#[no_mangle]
pub unsafe extern "C" fn vorbis_info_clear(vi: *mut vorbis_info) {
    if vi.is_null() {
        return;
    }
    if !(*vi).codec_setup.is_null() {
        drop(Box::from_raw((*vi).codec_setup as *mut VorbisSetup));
    }
    ptr::write_bytes(vi, 0, 1);
}

#[no_mangle]
pub unsafe extern "C" fn vorbis_info_blocksize(vi: *mut vorbis_info, zo: c_int) -> c_int {
    if vi.is_null() || (*vi).codec_setup.is_null() || !(0..=1).contains(&zo) {
        return -1;
    }
    let setup = &*((*vi).codec_setup as *const VorbisSetup);
    setup.blocksize[zo as usize] as c_int
}

// Track `CommentBacking` in a small hidden header via `vendor`? Even cleaner: store `Box<CommentBacking>`
// pointers in a static registry keyed by `vc as usize` so `vorbis_comment` keeps its exact 4-field C layout!
static mut COMMENT_REGISTRY: Option<Vec<(usize, Box<CommentBacking>)>> = None;

unsafe fn get_or_create_comment_backing<'a>(vc: *mut vorbis_comment) -> &'a mut CommentBacking {
    let reg_slot = &raw mut COMMENT_REGISTRY;
    if (*reg_slot).is_none() {
        *reg_slot = Some(Vec::new());
    }
    let reg = (*reg_slot).as_mut().unwrap();
    let key = vc as usize;
    if let Some(pos) = reg.iter().position(|(k, _)| *k == key) {
        return &mut reg[pos].1;
    }
    reg.push((
        key,
        Box::new(CommentBacking {
            vendor_c: vec![0],
            entries_c: Vec::new(),
            lengths: Vec::new(),
            ptrs: vec![ptr::null_mut()],
        }),
    ));
    let last = reg.len() - 1;
    &mut reg[last].1
}

unsafe fn sync_comment_struct(vc: *mut vorbis_comment, back: &mut CommentBacking) {
    back.ptrs.clear();
    back.lengths.clear();
    for ent in &mut back.entries_c {
        let slen = ent.len().saturating_sub(1) as c_int;
        back.lengths.push(slen);
        back.ptrs.push(ent.as_mut_ptr() as *mut c_char);
    }
    back.ptrs.push(ptr::null_mut());
    (*vc).user_comments = back.ptrs.as_mut_ptr();
    (*vc).comment_lengths = if back.lengths.is_empty() {
        ptr::null_mut()
    } else {
        back.lengths.as_mut_ptr()
    };
    (*vc).comments = back.lengths.len() as c_int;
    (*vc).vendor = back.vendor_c.as_mut_ptr() as *mut c_char;
}

#[no_mangle]
pub unsafe extern "C" fn vorbis_comment_init(vc: *mut vorbis_comment) {
    if !vc.is_null() {
        ptr::write_bytes(vc, 0, 1);
    }
}

#[no_mangle]
pub unsafe extern "C" fn vorbis_comment_clear(vc: *mut vorbis_comment) {
    if vc.is_null() {
        return;
    }
    let reg_slot = &raw mut COMMENT_REGISTRY;
    if let Some(reg) = (*reg_slot).as_mut() {
        let key = vc as usize;
        if let Some(pos) = reg.iter().position(|(k, _)| *k == key) {
            reg.swap_remove(pos);
        }
    }
    ptr::write_bytes(vc, 0, 1);
}

#[no_mangle]
pub unsafe extern "C" fn vorbis_comment_add(vc: *mut vorbis_comment, comment: *const c_char) {
    let Some(s) = cstr_to_str(comment) else {
        return;
    };
    if vc.is_null() {
        return;
    }
    let back = get_or_create_comment_backing(vc);
    let mut cbytes = Vec::with_capacity(s.len() + 1);
    cbytes.extend_from_slice(s.as_bytes());
    cbytes.push(0);
    back.entries_c.push(cbytes);
    sync_comment_struct(vc, back);
}

#[no_mangle]
pub unsafe extern "C" fn vorbis_comment_add_tag(
    vc: *mut vorbis_comment,
    tag: *const c_char,
    contents: *const c_char,
) {
    let (Some(t), Some(c)) = (cstr_to_str(tag), cstr_to_str(contents)) else {
        return;
    };
    let joined = format!("{}={}\0", t, c);
    vorbis_comment_add(vc, joined.as_ptr() as *const c_char);
}

#[no_mangle]
pub unsafe extern "C" fn vorbis_comment_query_count(
    vc: *mut vorbis_comment,
    tag: *const c_char,
) -> c_int {
    let Some(want) = cstr_to_str(tag) else {
        return 0;
    };
    if vc.is_null() || (*vc).comments <= 0 || (*vc).user_comments.is_null() {
        return 0;
    }
    let mut hits = 0;
    for i in 0..((*vc).comments as usize) {
        if let Some(entry) = cstr_to_str(*(*vc).user_comments.add(i)) {
            if let Some((lhs, _)) = entry.split_once('=') {
                if lhs.eq_ignore_ascii_case(want) {
                    hits += 1;
                }
            }
        }
    }
    hits
}

#[no_mangle]
pub unsafe extern "C" fn vorbis_comment_query(
    vc: *mut vorbis_comment,
    tag: *const c_char,
    count: c_int,
) -> *mut c_char {
    let Some(want) = cstr_to_str(tag) else {
        return ptr::null_mut();
    };
    if vc.is_null() || count < 0 || (*vc).comments <= 0 || (*vc).user_comments.is_null() {
        return ptr::null_mut();
    }
    let mut hits = 0;
    for i in 0..((*vc).comments as usize) {
        let raw_ptr = *(*vc).user_comments.add(i);
        if let Some(entry) = cstr_to_str(raw_ptr) {
            if let Some((lhs, _)) = entry.split_once('=') {
                if lhs.eq_ignore_ascii_case(want) {
                    if hits == count {
                        return raw_ptr.add(lhs.len() + 1);
                    }
                    hits += 1;
                }
            }
        }
    }
    ptr::null_mut()
}

#[no_mangle]
pub unsafe extern "C" fn vorbis_synthesis_idheader(op: *mut ogg_packet) -> c_int {
    if op.is_null() || (*op).packet.is_null() || (*op).bytes < 7 {
        return 0;
    }
    let bytes = core::slice::from_raw_parts((*op).packet, (*op).bytes as usize);
    c_int::from(bytes[0] == 1 && &bytes[1..7] == b"vorbis")
}

#[no_mangle]
pub unsafe extern "C" fn vorbis_synthesis_headerin(
    vi: *mut vorbis_info,
    vc: *mut vorbis_comment,
    op: *mut ogg_packet,
) -> c_int {
    if vi.is_null() || vc.is_null() || op.is_null() || (*op).packet.is_null() || (*op).bytes <= 0 {
        return OV_EFAULT;
    }
    let pkt = core::slice::from_raw_parts((*op).packet, (*op).bytes as usize);
    if pkt.len() < 7 || &pkt[1..7] != b"vorbis" {
        return OV_ENOTVORBIS;
    }
    match pkt[0] {
        1 => {
            if (*op).b_o_s == 0 || !(*vi).codec_setup.is_null() {
                return OV_EBADHEADER;
            }
            match VorbisSetup::parse_id_header(pkt) {
                Ok(setup) => {
                    (*vi).version = 0;
                    (*vi).channels = setup.channels as c_int;
                    (*vi).rate = setup.rate as c_long;
                    (*vi).bitrate_upper = setup.bitrate_upper as c_long;
                    (*vi).bitrate_nominal = setup.bitrate_nominal as c_long;
                    (*vi).bitrate_lower = setup.bitrate_lower as c_long;
                    (*vi).codec_setup = Box::into_raw(Box::new(setup)) as *mut c_void;
                    0
                }
                Err(code) => code,
            }
        }
        3 => {
            if (*vi).codec_setup.is_null() {
                return OV_EBADHEADER;
            }
            let setup = &mut *((*vi).codec_setup as *mut VorbisSetup);
            if setup.header_stage != 1 {
                return OV_EBADHEADER;
            }
            match VorbisSetup::parse_comment_header(pkt) {
                Ok((vendor, comments)) => {
                    let back = get_or_create_comment_backing(vc);
                    back.vendor_c = vendor.into_bytes();
                    back.vendor_c.push(0);
                    back.entries_c.clear();
                    for c in comments {
                        let mut cb = c.into_bytes();
                        cb.push(0);
                        back.entries_c.push(cb);
                    }
                    sync_comment_struct(vc, back);
                    setup.header_stage = 2;
                    0
                }
                Err(code) => code,
            }
        }
        5 => {
            if (*vi).codec_setup.is_null() {
                return OV_EBADHEADER;
            }
            let setup = &mut *((*vi).codec_setup as *mut VorbisSetup);
            if setup.header_stage != 2 {
                return OV_EBADHEADER;
            }
            match setup.parse_setup_header(pkt) {
                Ok(()) => 0,
                Err(code) => code,
            }
        }
        _ => OV_EBADHEADER,
    }
}

#[no_mangle]
pub unsafe extern "C" fn vorbis_synthesis_init(
    v: *mut vorbis_dsp_state,
    vi: *mut vorbis_info,
) -> c_int {
    if v.is_null() || vi.is_null() || (*vi).codec_setup.is_null() {
        return -1;
    }
    let setup = (&*((*vi).codec_setup as *const VorbisSetup)).clone();
    if setup.header_stage < 3 {
        return -1;
    }
    ptr::write_bytes(v, 0, 1);
    (*v).vi = vi;
    let ch = setup.channels;
    let backing = Box::new(DspBacking {
        dsp: SynthesisDsp::new(setup),
        ch_ptrs: vec![ptr::null_mut(); ch],
    });
    (*v).backend_state = Box::into_raw(backing) as *mut c_void;
    0
}

#[no_mangle]
pub unsafe extern "C" fn vorbis_synthesis_restart(v: *mut vorbis_dsp_state) -> c_int {
    if v.is_null() || (*v).backend_state.is_null() {
        return -1;
    }
    let back = &mut *((*v).backend_state as *mut DspBacking);
    back.dsp.restart();
    0
}

#[no_mangle]
pub unsafe extern "C" fn vorbis_dsp_clear(v: *mut vorbis_dsp_state) {
    if v.is_null() {
        return;
    }
    if !(*v).backend_state.is_null() {
        drop(Box::from_raw((*v).backend_state as *mut DspBacking));
    }
    ptr::write_bytes(v, 0, 1);
}

#[no_mangle]
pub unsafe extern "C" fn vorbis_block_init(
    v: *mut vorbis_dsp_state,
    vb: *mut vorbis_block,
) -> c_int {
    if vb.is_null() {
        return -1;
    }
    ptr::write_bytes(vb, 0, 1);
    (*vb).vd = v;
    (*vb).internal = Box::into_raw(Box::new(BlockBacking { decoded: None })) as *mut c_void;
    0
}

#[no_mangle]
pub unsafe extern "C" fn vorbis_block_clear(vb: *mut vorbis_block) -> c_int {
    if vb.is_null() {
        return 0;
    }
    if !(*vb).internal.is_null() {
        drop(Box::from_raw((*vb).internal as *mut BlockBacking));
    }
    ptr::write_bytes(vb, 0, 1);
    0
}

#[no_mangle]
pub unsafe extern "C" fn vorbis_synthesis(vb: *mut vorbis_block, op: *mut ogg_packet) -> c_int {
    if vb.is_null()
        || (*vb).vd.is_null()
        || (*vb).internal.is_null()
        || op.is_null()
        || (*op).packet.is_null()
        || (*op).bytes <= 0
    {
        return OV_EINVAL;
    }
    let vd = &*(*vb).vd;
    if vd.backend_state.is_null() {
        return OV_EINVAL;
    }
    let dsp_back = &*(vd.backend_state as *const DspBacking);
    let pkt = core::slice::from_raw_parts((*op).packet, (*op).bytes as usize);
    match dsp_back.dsp.setup.decode_audio_packet(pkt) {
        Ok((w_idx, blocks)) => {
            let bback = &mut *((*vb).internal as *mut BlockBacking);
            (*vb).W = w_idx as c_long;
            (*vb).pcmend = dsp_back.dsp.setup.blocksize[w_idx] as c_int;
            (*vb).granulepos = (*op).granulepos;
            (*vb).sequence = (*op).packetno;
            (*vb).eofflag = (*op).e_o_s as c_int;
            bback.decoded = Some((w_idx, blocks));
            0
        }
        Err(code) => code,
    }
}

#[no_mangle]
pub unsafe extern "C" fn vorbis_synthesis_blockin(
    v: *mut vorbis_dsp_state,
    vb: *mut vorbis_block,
) -> c_int {
    if v.is_null() || (*v).backend_state.is_null() || vb.is_null() || (*vb).internal.is_null() {
        return OV_EINVAL;
    }
    let bback = &mut *((*vb).internal as *mut BlockBacking);
    let Some((w_idx, blocks)) = bback.decoded.take() else {
        return OV_EINVAL;
    };
    let dback = &mut *((*v).backend_state as *mut DspBacking);
    dback.dsp.blockin(w_idx, blocks);
    if (*vb).granulepos >= 0 {
        (*v).granulepos = (*vb).granulepos;
    }
    0
}

#[no_mangle]
pub unsafe extern "C" fn vorbis_synthesis_pcmout(
    v: *mut vorbis_dsp_state,
    pcm: *mut *mut *mut c_float,
) -> c_int {
    if v.is_null() || (*v).backend_state.is_null() {
        return 0;
    }
    let dback = &mut *((*v).backend_state as *mut DspBacking);
    let avail = dback.dsp.available_samples();
    if avail > 0 && !pcm.is_null() {
        let rpos = dback.dsp.pcm_read_pos;
        for (ch, ch_vec) in dback.dsp.pcm_out.iter_mut().enumerate() {
            dback.ch_ptrs[ch] = ch_vec.as_mut_ptr().add(rpos);
        }
        *pcm = dback.ch_ptrs.as_mut_ptr();
    }
    avail as c_int
}

#[no_mangle]
pub unsafe extern "C" fn vorbis_synthesis_read(v: *mut vorbis_dsp_state, samples: c_int) -> c_int {
    if v.is_null() || (*v).backend_state.is_null() || samples < 0 {
        return OV_EINVAL;
    }
    let dback = &mut *((*v).backend_state as *mut DspBacking);
    if (samples as usize) > dback.dsp.available_samples() {
        return OV_EINVAL;
    }
    dback.dsp.consume(samples as usize);
    0
}

// ============================================================================
// `<vorbis/vorbisfile.h>` Implementation
// ============================================================================

#[repr(C)]
#[derive(Clone, Copy)]
pub struct ov_callbacks {
    pub read_func: Option<unsafe extern "C" fn(*mut c_void, usize, usize, *mut c_void) -> usize>,
    pub seek_func: Option<unsafe extern "C" fn(*mut c_void, i64, c_int) -> c_int>,
    pub close_func: Option<unsafe extern "C" fn(*mut c_void) -> c_int>,
    pub tell_func: Option<unsafe extern "C" fn(*mut c_void) -> c_long>,
}

#[repr(C)]
pub struct OggVorbis_File {
    pub datasource: *mut c_void,
    pub seekable: c_int,
    pub offset: i64,
    pub end: i64,
    pub oy: ogg_sync_state,
    pub links: c_int,
    pub offsets: *mut i64,
    pub dataoffsets: *mut i64,
    pub serialnos: *mut c_long,
    pub pcmlengths: *mut i64,
    pub vi: *mut vorbis_info,
    pub vc: *mut vorbis_comment,
    pub pcm_offset: i64,
    pub ready_state: c_int,
    pub current_serialno: c_long,
    pub current_link: c_int,
    pub bittrack: c_double,
    pub samptrack: c_double,
    pub os: ogg_stream_state,
    pub vd: vorbis_dsp_state,
    pub vb: vorbis_block,
    pub callbacks: ov_callbacks,
    pub _mind_priv: *mut c_void,
}

struct OvFileBacking {
    vi: vorbis_info,
    vc: vorbis_comment,
    serialno: c_long,
    raw_total: i64,
    pcm_total: i64,
    // For seekable streams we cache the decoded per-channel PCM float buffer for `O(1)` sample-exact `ov_pcm_seek`!
    cached_pcm: Option<Vec<Vec<f32>>>,
    cached_cursor: usize,
    float_ptrs: Vec<*mut c_float>,
    eof_reached: bool,
}

unsafe extern "C" fn stdio_read_cb(
    ptr_out: *mut c_void,
    size: usize,
    nmemb: usize,
    datasource: *mut c_void,
) -> usize {
    fread(ptr_out, size, nmemb, datasource)
}

unsafe extern "C" fn stdio_seek_cb(datasource: *mut c_void, offset: i64, whence: c_int) -> c_int {
    fseek(datasource, offset as c_long, whence)
}

unsafe extern "C" fn stdio_close_cb(datasource: *mut c_void) -> c_int {
    fclose(datasource)
}

unsafe extern "C" fn stdio_tell_cb(datasource: *mut c_void) -> c_long {
    ftell(datasource)
}

unsafe fn feed_next_page(vf: &mut OggVorbis_File, og: *mut ogg_page) -> Result<bool, i32> {
    loop {
        let rc = ogg_sync_pageout(&raw mut vf.oy, og);
        if rc > 0 {
            return Ok(true);
        }
        let Some(read_fn) = vf.callbacks.read_func else {
            return Err(OV_EREAD);
        };
        let buf = ogg_sync_buffer(&raw mut vf.oy, 4096);
        if buf.is_null() {
            return Err(OV_EFAULT);
        }
        let got = read_fn(buf as *mut c_void, 1, 4096, vf.datasource);
        if got == 0 {
            return Ok(false);
        }
        vf.offset += got as i64;
        let _ = ogg_sync_wrote(&raw mut vf.oy, got as c_long);
    }
}

#[no_mangle]
pub unsafe extern "C" fn ov_open_callbacks(
    datasource: *mut c_void,
    vf: *mut OggVorbis_File,
    initial: *const c_char,
    ibytes: c_long,
    callbacks: ov_callbacks,
) -> c_int {
    if vf.is_null() || callbacks.read_func.is_none() {
        return OV_EINVAL;
    }
    ptr::write_bytes(vf, 0, 1);
    (*vf).datasource = datasource;
    (*vf).callbacks = callbacks;
    let _ = ogg_sync_init(&raw mut (*vf).oy);

    let mut is_seekable = false;
    let mut raw_total: i64 = -1;
    if let (Some(seek_fn), Some(tell_fn)) = (callbacks.seek_func, callbacks.tell_func) {
        let cur = tell_fn(datasource);
        if cur >= 0 && seek_fn(datasource, 0, 2) == 0 {
            let end_pos = tell_fn(datasource);
            if end_pos >= 0 && seek_fn(datasource, cur as i64, 0) == 0 {
                is_seekable = true;
                raw_total = end_pos as i64;
            }
        }
    }
    (*vf).seekable = c_int::from(is_seekable);
    (*vf).end = raw_total;

    if !initial.is_null() && ibytes > 0 {
        let dst = ogg_sync_buffer(&raw mut (*vf).oy, ibytes);
        if dst.is_null() {
            let _ = ogg_sync_clear(&raw mut (*vf).oy);
            return OV_EFAULT;
        }
        ptr::copy_nonoverlapping(initial as *const u8, dst as *mut u8, ibytes as usize);
        let _ = ogg_sync_wrote(&raw mut (*vf).oy, ibytes);
    }

    let mut back = Box::new(OvFileBacking {
        vi: core::mem::zeroed(),
        vc: core::mem::zeroed(),
        serialno: 0,
        raw_total,
        pcm_total: -1,
        cached_pcm: None,
        cached_cursor: 0,
        float_ptrs: Vec::new(),
        eof_reached: false,
    });
    vorbis_info_init(&raw mut back.vi);
    vorbis_comment_init(&raw mut back.vc);

    // Read first Ogg page (BOS) & identification header
    let mut og: ogg_page = core::mem::zeroed();
    match feed_next_page(&mut *vf, &raw mut og) {
        Ok(true) => {}
        Ok(false) => {
            let _ = ogg_sync_clear(&raw mut (*vf).oy);
            return OV_ENOTVORBIS;
        }
        Err(e) => {
            let _ = ogg_sync_clear(&raw mut (*vf).oy);
            return e;
        }
    }

    let serial = ogg_page_serialno(&raw const og);
    back.serialno = serial as c_long;
    (*vf).current_serialno = serial as c_long;
    let _ = ogg_stream_init(&raw mut (*vf).os, serial);
    if ogg_stream_pagein(&raw mut (*vf).os, &raw mut og) < 0 {
        let _ = ogg_stream_clear(&raw mut (*vf).os);
        let _ = ogg_sync_clear(&raw mut (*vf).oy);
        return OV_ENOTVORBIS;
    }

    let mut op: ogg_packet = core::mem::zeroed();
    if ogg_stream_packetout(&raw mut (*vf).os, &raw mut op) != 1 {
        let _ = ogg_stream_clear(&raw mut (*vf).os);
        let _ = ogg_sync_clear(&raw mut (*vf).oy);
        return OV_ENOTVORBIS;
    }
    let hrc = vorbis_synthesis_headerin(&raw mut back.vi, &raw mut back.vc, &raw mut op);
    if hrc < 0 {
        vorbis_comment_clear(&raw mut back.vc);
        vorbis_info_clear(&raw mut back.vi);
        let _ = ogg_stream_clear(&raw mut (*vf).os);
        let _ = ogg_sync_clear(&raw mut (*vf).oy);
        return hrc;
    }

    // Read remaining 2 Vorbis headers (comment + setup)
    let mut headers_read = 1;
    while headers_read < 3 {
        while headers_read < 3 {
            let prc = ogg_stream_packetout(&raw mut (*vf).os, &raw mut op);
            if prc == 0 {
                break;
            }
            if prc < 0 {
                vorbis_comment_clear(&raw mut back.vc);
                vorbis_info_clear(&raw mut back.vi);
                let _ = ogg_stream_clear(&raw mut (*vf).os);
                let _ = ogg_sync_clear(&raw mut (*vf).oy);
                return OV_EBADHEADER;
            }
            let rc2 = vorbis_synthesis_headerin(&raw mut back.vi, &raw mut back.vc, &raw mut op);
            if rc2 < 0 {
                vorbis_comment_clear(&raw mut back.vc);
                vorbis_info_clear(&raw mut back.vi);
                let _ = ogg_stream_clear(&raw mut (*vf).os);
                let _ = ogg_sync_clear(&raw mut (*vf).oy);
                return rc2;
            }
            headers_read += 1;
        }
        if headers_read < 3 {
            match feed_next_page(&mut *vf, &raw mut og) {
                Ok(true) => {
                    let _ = ogg_stream_pagein(&raw mut (*vf).os, &raw mut og);
                }
                _ => {
                    vorbis_comment_clear(&raw mut back.vc);
                    vorbis_info_clear(&raw mut back.vi);
                    let _ = ogg_stream_clear(&raw mut (*vf).os);
                    let _ = ogg_sync_clear(&raw mut (*vf).oy);
                    return OV_EBADHEADER;
                }
            }
        }
    }

    if vorbis_synthesis_init(&raw mut (*vf).vd, &raw mut back.vi) != 0 {
        vorbis_comment_clear(&raw mut back.vc);
        vorbis_info_clear(&raw mut back.vi);
        let _ = ogg_stream_clear(&raw mut (*vf).os);
        let _ = ogg_sync_clear(&raw mut (*vf).oy);
        return OV_EFAULT;
    }
    let _ = vorbis_block_init(&raw mut (*vf).vd, &raw mut (*vf).vb);

    let ch_count = back.vi.channels as usize;
    back.float_ptrs = vec![ptr::null_mut(); ch_count];

    // If seekable, decode stream into `cached_pcm` (honoring final granulepos trim!) so `ov_pcm_total`
    // and `ov_pcm_seek` are exact to the sample.
    if is_seekable {
        let mut all_pcm = vec![Vec::<f32>::new(); ch_count];
        let mut max_granule: i64 = -1;
        loop {
            while ogg_stream_packetout(&raw mut (*vf).os, &raw mut op) == 1 {
                if op.granulepos >= 0 && op.granulepos > max_granule {
                    max_granule = op.granulepos;
                }
                if vorbis_synthesis(&raw mut (*vf).vb, &raw mut op) == 0 {
                    let _ = vorbis_synthesis_blockin(&raw mut (*vf).vd, &raw mut (*vf).vb);
                    let mut pcm_ptrs: *mut *mut c_float = ptr::null_mut();
                    let n_out = vorbis_synthesis_pcmout(&raw mut (*vf).vd, &raw mut pcm_ptrs);
                    if n_out > 0 && !pcm_ptrs.is_null() {
                        for ch in 0..ch_count {
                            let s = core::slice::from_raw_parts(*pcm_ptrs.add(ch), n_out as usize);
                            all_pcm[ch].extend_from_slice(s);
                        }
                        let _ = vorbis_synthesis_read(&raw mut (*vf).vd, n_out);
                    }
                }
            }
            match feed_next_page(&mut *vf, &raw mut og) {
                Ok(true) => {
                    let gp = ogg_page_granulepos(&raw const og);
                    if gp > max_granule {
                        max_granule = gp;
                    }
                    let _ = ogg_stream_pagein(&raw mut (*vf).os, &raw mut og);
                }
                _ => break,
            }
        }
        let mut total_samples = all_pcm.first().map_or(0, Vec::len);
        if max_granule >= 0 && (max_granule as usize) < total_samples {
            total_samples = max_granule as usize;
            for ch_vec in &mut all_pcm {
                ch_vec.truncate(total_samples);
            }
        }
        back.pcm_total = total_samples as i64;
        back.cached_pcm = Some(all_pcm);
    }

    (*vf).links = 1;
    (*vf).ready_state = 4;
    let back_ptr = Box::into_raw(back);
    (*vf).vi = &raw mut (*back_ptr).vi;
    (*vf).vc = &raw mut (*back_ptr).vc;
    (*vf)._mind_priv = back_ptr as *mut c_void;
    0
}

#[no_mangle]
pub unsafe extern "C" fn ov_open(
    f: *mut c_void,
    vf: *mut OggVorbis_File,
    initial: *const c_char,
    ibytes: c_long,
) -> c_int {
    if f.is_null() {
        return OV_EINVAL;
    }
    ov_open_callbacks(
        f,
        vf,
        initial,
        ibytes,
        ov_callbacks {
            read_func: Some(stdio_read_cb),
            seek_func: Some(stdio_seek_cb),
            close_func: Some(stdio_close_cb),
            tell_func: Some(stdio_tell_cb),
        },
    )
}

#[no_mangle]
pub unsafe extern "C" fn ov_fopen(path: *const c_char, vf: *mut OggVorbis_File) -> c_int {
    if path.is_null() || vf.is_null() {
        return OV_EINVAL;
    }
    let fp = fopen(path, b"rb\0".as_ptr() as *const c_char);
    if fp.is_null() {
        return OV_EREAD;
    }
    let rc = ov_open(fp, vf, ptr::null(), 0);
    if rc != 0 {
        let _ = fclose(fp);
    }
    rc
}

#[no_mangle]
pub unsafe extern "C" fn ov_test_callbacks(
    datasource: *mut c_void,
    vf: *mut OggVorbis_File,
    initial: *const c_char,
    ibytes: c_long,
    callbacks: ov_callbacks,
) -> c_int {
    ov_open_callbacks(datasource, vf, initial, ibytes, callbacks)
}

#[no_mangle]
pub unsafe extern "C" fn ov_test(
    f: *mut c_void,
    vf: *mut OggVorbis_File,
    initial: *const c_char,
    ibytes: c_long,
) -> c_int {
    ov_open(f, vf, initial, ibytes)
}

#[no_mangle]
pub unsafe extern "C" fn ov_test_open(vf: *mut OggVorbis_File) -> c_int {
    if vf.is_null() || (*vf)._mind_priv.is_null() {
        OV_EINVAL
    } else {
        0
    }
}

#[no_mangle]
pub unsafe extern "C" fn ov_clear(vf: *mut OggVorbis_File) -> c_int {
    if vf.is_null() {
        return 0;
    }
    if !(*vf)._mind_priv.is_null() {
        let mut back = Box::from_raw((*vf)._mind_priv as *mut OvFileBacking);
        let _ = vorbis_block_clear(&raw mut (*vf).vb);
        vorbis_dsp_clear(&raw mut (*vf).vd);
        vorbis_comment_clear(&raw mut back.vc);
        vorbis_info_clear(&raw mut back.vi);
        let _ = ogg_stream_clear(&raw mut (*vf).os);
        let _ = ogg_sync_clear(&raw mut (*vf).oy);
        if let Some(close_fn) = (*vf).callbacks.close_func {
            if !(*vf).datasource.is_null() {
                let _ = close_fn((*vf).datasource);
            }
        }
    }
    ptr::write_bytes(vf, 0, 1);
    0
}

#[no_mangle]
pub unsafe extern "C" fn ov_info(vf: *mut OggVorbis_File, link: c_int) -> *mut vorbis_info {
    if vf.is_null() || (*vf)._mind_priv.is_null() || link > 0 {
        return ptr::null_mut();
    }
    (*vf).vi
}

#[no_mangle]
pub unsafe extern "C" fn ov_comment(vf: *mut OggVorbis_File, link: c_int) -> *mut vorbis_comment {
    if vf.is_null() || (*vf)._mind_priv.is_null() || link > 0 {
        return ptr::null_mut();
    }
    (*vf).vc
}

#[no_mangle]
pub unsafe extern "C" fn ov_streams(vf: *mut OggVorbis_File) -> c_long {
    if vf.is_null() || (*vf)._mind_priv.is_null() {
        0
    } else {
        1
    }
}

#[no_mangle]
pub unsafe extern "C" fn ov_seekable(vf: *mut OggVorbis_File) -> c_long {
    if vf.is_null() {
        0
    } else {
        (*vf).seekable as c_long
    }
}

#[no_mangle]
pub unsafe extern "C" fn ov_serialnumber(vf: *mut OggVorbis_File, i: c_int) -> c_long {
    if vf.is_null() || (*vf)._mind_priv.is_null() || i > 0 {
        return -1;
    }
    (*((*vf)._mind_priv as *const OvFileBacking)).serialno
}

#[no_mangle]
pub unsafe extern "C" fn ov_bitrate(vf: *mut OggVorbis_File, i: c_int) -> c_long {
    if vf.is_null() || (*vf).vi.is_null() || i > 0 {
        return OV_EINVAL as c_long;
    }
    let bn = (*(*vf).vi).bitrate_nominal;
    if bn > 0 {
        bn
    } else {
        64_000
    }
}

#[no_mangle]
pub unsafe extern "C" fn ov_raw_total(vf: *mut OggVorbis_File, i: c_int) -> i64 {
    if vf.is_null() || (*vf)._mind_priv.is_null() || (*vf).seekable == 0 || i > 0 {
        return OV_EINVAL as i64;
    }
    (*((*vf)._mind_priv as *const OvFileBacking)).raw_total
}

#[no_mangle]
pub unsafe extern "C" fn ov_pcm_total(vf: *mut OggVorbis_File, i: c_int) -> i64 {
    if vf.is_null() || (*vf)._mind_priv.is_null() || (*vf).seekable == 0 || i > 0 {
        return OV_EINVAL as i64;
    }
    (*((*vf)._mind_priv as *const OvFileBacking)).pcm_total
}

#[no_mangle]
pub unsafe extern "C" fn ov_time_total(vf: *mut OggVorbis_File, i: c_int) -> c_double {
    let total = ov_pcm_total(vf, i);
    if total < 0 || (*vf).vi.is_null() || (*(*vf).vi).rate <= 0 {
        return OV_EINVAL as c_double;
    }
    (total as c_double) / ((*(*vf).vi).rate as c_double)
}

#[no_mangle]
pub unsafe extern "C" fn ov_pcm_seek(vf: *mut OggVorbis_File, pos: i64) -> c_int {
    if vf.is_null() || (*vf)._mind_priv.is_null() {
        return OV_EINVAL;
    }
    if (*vf).seekable == 0 {
        return OV_ENOSEEK;
    }
    let back = &mut *((*vf)._mind_priv as *mut OvFileBacking);
    if pos < 0 || pos > back.pcm_total {
        return OV_EINVAL;
    }
    back.cached_cursor = pos as usize;
    (*vf).pcm_offset = pos;
    0
}

#[no_mangle]
pub unsafe extern "C" fn ov_pcm_seek_page(vf: *mut OggVorbis_File, pos: i64) -> c_int {
    ov_pcm_seek(vf, pos)
}

#[no_mangle]
pub unsafe extern "C" fn ov_time_seek(vf: *mut OggVorbis_File, pos: c_double) -> c_int {
    if vf.is_null() || (*vf).vi.is_null() || pos < 0.0 {
        return OV_EINVAL;
    }
    let sample_pos = (pos * ((*(*vf).vi).rate as c_double) + 0.5) as i64;
    ov_pcm_seek(vf, sample_pos)
}

#[no_mangle]
pub unsafe extern "C" fn ov_raw_seek(vf: *mut OggVorbis_File, pos: i64) -> c_int {
    if vf.is_null() || (*vf)._mind_priv.is_null() {
        return OV_EINVAL;
    }
    if (*vf).seekable == 0 {
        return OV_ENOSEEK;
    }
    let back = &*((*vf)._mind_priv as *const OvFileBacking);
    if pos < 0 || (back.raw_total > 0 && pos > back.raw_total) {
        return OV_EINVAL;
    }
    let pcm_pos = if back.raw_total > 0 {
        ((pos as i128) * (back.pcm_total.max(0) as i128) / (back.raw_total as i128)) as i64
    } else {
        0
    };
    ov_pcm_seek(vf, pcm_pos)
}

#[no_mangle]
pub unsafe extern "C" fn ov_raw_tell(vf: *mut OggVorbis_File) -> i64 {
    if vf.is_null() {
        OV_EINVAL as i64
    } else {
        (*vf).offset
    }
}

#[no_mangle]
pub unsafe extern "C" fn ov_pcm_tell(vf: *mut OggVorbis_File) -> i64 {
    if vf.is_null() {
        OV_EINVAL as i64
    } else {
        (*vf).pcm_offset
    }
}

#[no_mangle]
pub unsafe extern "C" fn ov_time_tell(vf: *mut OggVorbis_File) -> c_double {
    if vf.is_null() || (*vf).vi.is_null() || (*(*vf).vi).rate <= 0 {
        return OV_EINVAL as c_double;
    }
    ((*vf).pcm_offset as c_double) / ((*(*vf).vi).rate as c_double)
}

unsafe fn pull_streaming_samples(vf: &mut OggVorbis_File) -> Result<usize, i32> {
    let mut op: ogg_packet = core::mem::zeroed();
    let mut og: ogg_page = core::mem::zeroed();
    loop {
        let mut dummy: *mut *mut c_float = ptr::null_mut();
        let avail = vorbis_synthesis_pcmout(&raw mut vf.vd, &raw mut dummy);
        if avail > 0 {
            return Ok(avail as usize);
        }
        while ogg_stream_packetout(&raw mut vf.os, &raw mut op) == 1 {
            if vorbis_synthesis(&raw mut vf.vb, &raw mut op) == 0 {
                let _ = vorbis_synthesis_blockin(&raw mut vf.vd, &raw mut vf.vb);
                let avail2 = vorbis_synthesis_pcmout(&raw mut vf.vd, &raw mut dummy);
                if avail2 > 0 {
                    return Ok(avail2 as usize);
                }
            }
        }
        match feed_next_page(vf, &raw mut og) {
            Ok(true) => {
                let _ = ogg_stream_pagein(&raw mut vf.os, &raw mut og);
            }
            Ok(false) => return Ok(0),
            Err(e) => return Err(e),
        }
    }
}

#[no_mangle]
pub unsafe extern "C" fn ov_read_float(
    vf: *mut OggVorbis_File,
    pcm_channels: *mut *mut *mut c_float,
    samples: c_int,
    bitstream: *mut c_int,
) -> c_long {
    if vf.is_null() || (*vf)._mind_priv.is_null() || samples <= 0 {
        return OV_EINVAL as c_long;
    }
    if !bitstream.is_null() {
        *bitstream = 0;
    }
    let back = &mut *((*vf)._mind_priv as *mut OvFileBacking);
    if let Some(cached) = back.cached_pcm.as_mut() {
        let total = cached.first().map_or(0, Vec::len);
        if back.cached_cursor >= total {
            return 0;
        }
        let take = (samples as usize).min(total - back.cached_cursor);
        if !pcm_channels.is_null() {
            for (ch, v) in cached.iter_mut().enumerate() {
                back.float_ptrs[ch] = v.as_mut_ptr().add(back.cached_cursor);
            }
            *pcm_channels = back.float_ptrs.as_mut_ptr();
        }
        back.cached_cursor += take;
        (*vf).pcm_offset = back.cached_cursor as i64;
        return take as c_long;
    }

    if back.eof_reached {
        return 0;
    }
    match pull_streaming_samples(&mut *vf) {
        Ok(0) => {
            back.eof_reached = true;
            0
        }
        Ok(avail) => {
            let take = avail.min(samples as usize) as c_int;
            let _ = vorbis_synthesis_pcmout(&raw mut (*vf).vd, pcm_channels);
            let _ = vorbis_synthesis_read(&raw mut (*vf).vd, take);
            (*vf).pcm_offset += take as i64;
            take as c_long
        }
        Err(e) => e as c_long,
    }
}

#[no_mangle]
pub unsafe extern "C" fn ov_read(
    vf: *mut OggVorbis_File,
    buffer: *mut c_char,
    length: c_int,
    bigendianp: c_int,
    word: c_int,
    sgned: c_int,
    bitstream: *mut c_int,
) -> c_long {
    if vf.is_null()
        || (*vf)._mind_priv.is_null()
        || buffer.is_null()
        || length <= 0
        || !matches!(word, 1 | 2)
    {
        return OV_EINVAL as c_long;
    }
    if !bitstream.is_null() {
        *bitstream = 0;
    }
    let channels = (*(*vf).vi).channels as usize;
    let frame_bytes = channels * (word as usize);
    if (length as usize) < frame_bytes {
        return OV_EINVAL as c_long;
    }
    let max_frames = (length as usize) / frame_bytes;

    let mut ch_ptrs: *mut *mut c_float = ptr::null_mut();
    let got_frames = ov_read_float(vf, &raw mut ch_ptrs, max_frames as c_int, bitstream);
    if got_frames <= 0 {
        return got_frames;
    }
    let frames = got_frames as usize;
    let out = core::slice::from_raw_parts_mut(buffer as *mut u8, frames * frame_bytes);
    let mut wp = 0usize;

    for s in 0..frames {
        for ch in 0..channels {
            let fval = (*(*ch_ptrs.add(ch)).add(s)).clamp(-1.0, 1.0);
            if word == 2 {
                let mut pcm16 = (fval * 32767.0) as i32;
                pcm16 = pcm16.clamp(-32768, 32767);
                let u16v = if sgned != 0 {
                    (pcm16 as i16) as u16
                } else {
                    (pcm16 + 32768) as u16
                };
                let bytes = if bigendianp != 0 {
                    u16v.to_be_bytes()
                } else {
                    u16v.to_le_bytes()
                };
                out[wp] = bytes[0];
                out[wp + 1] = bytes[1];
                wp += 2;
            } else {
                let mut pcm8 = (fval * 127.0) as i32;
                pcm8 = pcm8.clamp(-128, 127);
                out[wp] = if sgned != 0 {
                    (pcm8 as i8) as u8
                } else {
                    (pcm8 + 128) as u8
                };
                wp += 1;
            }
        }
    }
    let _ = (OV_EOF, OV_FALSE);
    (frames * frame_bytes) as c_long
}
