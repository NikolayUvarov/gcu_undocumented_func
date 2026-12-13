#![cfg_attr(target_os = "none", no_std)]
#![allow(non_snake_case, non_camel_case_types)]
//! First-party `#![no_std]` + `alloc` Rust implementation of Xiph `libogg` 1.3.5 C ABI
//! (`ports/libogg/`, `libogg.a`, `<ogg/ogg.h>`) for MIND Core ports (`650-DEV-0013`).

extern crate alloc;

pub mod bitstream;

use alloc::boxed::Box;
use bitstream::{
    bitpack_read_lsb, bitpack_write_lsb, compute_page_crc, probe_ogg_page, StreamCore,
};
use core::ffi::{c_char, c_int, c_long, c_uchar, c_ulong, c_void};
use core::ptr;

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
    fn malloc(size: usize) -> *mut c_void;
    fn realloc(ptr: *mut c_void, size: usize) -> *mut c_void;
    fn free(ptr: *mut c_void);
}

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

// ============================================================================
// `oggpack_*` LSB-First Bitpacker
// ============================================================================

#[no_mangle]
pub unsafe extern "C" fn oggpack_writeinit(b: *mut oggpack_buffer) {
    if b.is_null() {
        return;
    }
    let cap = 256usize;
    let buf = malloc(cap) as *mut c_uchar;
    if !buf.is_null() {
        ptr::write_bytes(buf, 0, cap);
    }
    *b = oggpack_buffer {
        endbyte: 0,
        endbit: 0,
        buffer: buf,
        ptr: buf,
        storage: if buf.is_null() { 0 } else { cap as c_long },
    };
}

#[no_mangle]
pub unsafe extern "C" fn oggpack_reset(b: *mut oggpack_buffer) {
    if b.is_null() || (*b).buffer.is_null() {
        return;
    }
    ptr::write_bytes((*b).buffer, 0, (*b).storage.max(0) as usize);
    (*b).ptr = (*b).buffer;
    (*b).endbyte = 0;
    (*b).endbit = 0;
}

#[no_mangle]
pub unsafe extern "C" fn oggpack_writeclear(b: *mut oggpack_buffer) {
    if b.is_null() {
        return;
    }
    if !(*b).buffer.is_null() {
        free((*b).buffer as *mut c_void);
    }
    *b = oggpack_buffer {
        endbyte: 0,
        endbit: 0,
        buffer: ptr::null_mut(),
        ptr: ptr::null_mut(),
        storage: 0,
    };
}

#[no_mangle]
pub unsafe extern "C" fn oggpack_writealign(b: *mut oggpack_buffer) {
    if b.is_null() {
        return;
    }
    let rem = (8 - (*b).endbit) & 7;
    if rem > 0 {
        oggpack_write(b, 0, rem);
    }
}

#[no_mangle]
pub unsafe extern "C" fn oggpack_writetrunc(b: *mut oggpack_buffer, bits: c_long) {
    if b.is_null() || (*b).buffer.is_null() || bits < 0 {
        return;
    }
    let bytes = (bits >> 3) as usize;
    let bit = (bits & 7) as c_int;
    if bytes < ((*b).storage as usize) {
        *(*b).buffer.add(bytes) &= (1u8 << bit).wrapping_sub(1);
        for k in (bytes + 1)..((*b).storage as usize) {
            *(*b).buffer.add(k) = 0;
        }
        (*b).endbyte = bytes as c_long;
        (*b).endbit = bit;
        (*b).ptr = (*b).buffer.add(bytes);
    }
}

#[no_mangle]
pub unsafe extern "C" fn oggpack_write(b: *mut oggpack_buffer, value: c_ulong, bits: c_int) {
    if b.is_null() || (*b).buffer.is_null() || !(0..=32).contains(&bits) {
        return;
    }
    if bits == 0 {
        return;
    }
    let mut byte_pos = (*b).endbyte as usize;
    let mut bit_pos = (*b).endbit as usize;
    let need = byte_pos + ((bit_pos + (bits as usize) + 7) / 8) + 8;
    if need > ((*b).storage as usize) {
        let new_cap = (need * 2).max(256);
        let nb = realloc((*b).buffer as *mut c_void, new_cap) as *mut c_uchar;
        if nb.is_null() {
            return;
        }
        let old_cap = (*b).storage as usize;
        ptr::write_bytes(nb.add(old_cap), 0, new_cap - old_cap);
        (*b).buffer = nb;
        (*b).storage = new_cap as c_long;
    }
    let mut tmp = core::slice::from_raw_parts((*b).buffer, (*b).storage as usize).to_vec();
    bitpack_write_lsb(&mut tmp, &mut byte_pos, &mut bit_pos, value as u32, bits as usize);
    let copy_len = tmp.len().min((*b).storage as usize);
    ptr::copy_nonoverlapping(tmp.as_ptr(), (*b).buffer, copy_len);
    (*b).endbyte = byte_pos as c_long;
    (*b).endbit = bit_pos as c_int;
    (*b).ptr = (*b).buffer.add(byte_pos);
}

#[no_mangle]
pub unsafe extern "C" fn oggpack_readinit(
    b: *mut oggpack_buffer,
    buf: *mut c_uchar,
    bytes: c_int,
) {
    if b.is_null() {
        return;
    }
    *b = oggpack_buffer {
        endbyte: 0,
        endbit: 0,
        buffer: buf,
        ptr: buf,
        storage: bytes.max(0) as c_long,
    };
}

#[no_mangle]
pub unsafe extern "C" fn oggpack_look(b: *mut oggpack_buffer, bits: c_int) -> c_long {
    if b.is_null() || (*b).buffer.is_null() || !(0..=32).contains(&bits) {
        return -1;
    }
    let slice = core::slice::from_raw_parts((*b).buffer, (*b).storage.max(0) as usize);
    match bitpack_read_lsb(
        slice,
        (*b).endbyte.max(0) as usize,
        (*b).endbit.max(0) as usize,
        bits as usize,
    ) {
        Some(v) => v as c_long,
        None => -1,
    }
}

#[no_mangle]
pub unsafe extern "C" fn oggpack_look1(b: *mut oggpack_buffer) -> c_long {
    oggpack_look(b, 1)
}

#[no_mangle]
pub unsafe extern "C" fn oggpack_adv(b: *mut oggpack_buffer, bits: c_int) {
    if b.is_null() || bits < 0 {
        return;
    }
    let total = ((*b).endbit as c_long) + (bits as c_long);
    (*b).endbyte += total >> 3;
    (*b).endbit = (total & 7) as c_int;
    if !(*b).buffer.is_null() && (*b).endbyte <= (*b).storage {
        (*b).ptr = (*b).buffer.add((*b).endbyte as usize);
    }
}

#[no_mangle]
pub unsafe extern "C" fn oggpack_adv1(b: *mut oggpack_buffer) {
    oggpack_adv(b, 1);
}

#[no_mangle]
pub unsafe extern "C" fn oggpack_read(b: *mut oggpack_buffer, bits: c_int) -> c_long {
    let v = oggpack_look(b, bits);
    oggpack_adv(b, bits);
    v
}

#[no_mangle]
pub unsafe extern "C" fn oggpack_read1(b: *mut oggpack_buffer) -> c_long {
    oggpack_read(b, 1)
}

#[no_mangle]
pub unsafe extern "C" fn oggpack_bytes(b: *mut oggpack_buffer) -> c_long {
    if b.is_null() {
        0
    } else {
        (*b).endbyte + (((*b).endbit as c_long + 7) >> 3)
    }
}

#[no_mangle]
pub unsafe extern "C" fn oggpack_bits(b: *mut oggpack_buffer) -> c_long {
    if b.is_null() {
        0
    } else {
        (*b).endbyte * 8 + ((*b).endbit as c_long)
    }
}

#[no_mangle]
pub unsafe extern "C" fn oggpack_get_buffer(b: *mut oggpack_buffer) -> *mut c_uchar {
    if b.is_null() {
        ptr::null_mut()
    } else {
        (*b).buffer
    }
}

// ============================================================================
// `ogg_sync_*` Framing & CRC Verification
// ============================================================================

#[no_mangle]
pub unsafe extern "C" fn ogg_sync_init(oy: *mut ogg_sync_state) -> c_int {
    if oy.is_null() {
        return -1;
    }
    *oy = ogg_sync_state {
        data: ptr::null_mut(),
        storage: 0,
        fill: 0,
        returned: 0,
        unsynced: 0,
        headerbytes: 0,
        bodybytes: 0,
    };
    0
}

#[no_mangle]
pub unsafe extern "C" fn ogg_sync_clear(oy: *mut ogg_sync_state) -> c_int {
    if oy.is_null() {
        return -1;
    }
    if !(*oy).data.is_null() {
        free((*oy).data as *mut c_void);
    }
    let _ = ogg_sync_init(oy);
    0
}

#[no_mangle]
pub unsafe extern "C" fn ogg_sync_reset(oy: *mut ogg_sync_state) -> c_int {
    if oy.is_null() {
        return -1;
    }
    (*oy).fill = 0;
    (*oy).returned = 0;
    (*oy).unsynced = 0;
    (*oy).headerbytes = 0;
    (*oy).bodybytes = 0;
    0
}

#[no_mangle]
pub unsafe extern "C" fn ogg_sync_destroy(oy: *mut ogg_sync_state) -> c_int {
    if !oy.is_null() {
        let _ = ogg_sync_clear(oy);
        free(oy as *mut c_void);
    }
    0
}

#[no_mangle]
pub unsafe extern "C" fn ogg_sync_buffer(oy: *mut ogg_sync_state, size: c_long) -> *mut c_char {
    if oy.is_null() || size < 0 {
        return ptr::null_mut();
    }
    let s = &mut *oy;
    if s.returned > 0 {
        s.fill -= s.returned;
        if s.fill > 0 && !s.data.is_null() {
            ptr::copy(s.data.add(s.returned as usize), s.data, s.fill as usize);
        }
        s.returned = 0;
    }
    let need = (s.fill as usize).saturating_add(size as usize);
    if need > (s.storage.max(0) as usize) {
        let new_cap = (need + 4096).max(8192);
        let nd = if s.data.is_null() {
            malloc(new_cap)
        } else {
            realloc(s.data as *mut c_void, new_cap)
        } as *mut c_uchar;
        if nd.is_null() {
            return ptr::null_mut();
        }
        s.data = nd;
        s.storage = new_cap as c_int;
    }
    s.data.add(s.fill as usize) as *mut c_char
}

#[no_mangle]
pub unsafe extern "C" fn ogg_sync_wrote(oy: *mut ogg_sync_state, bytes: c_long) -> c_int {
    if oy.is_null() || bytes < 0 {
        return -1;
    }
    let s = &mut *oy;
    if (s.fill as c_long) + bytes > (s.storage as c_long) {
        return -1;
    }
    s.fill += bytes as c_int;
    0
}

#[no_mangle]
pub unsafe extern "C" fn ogg_sync_pageseek(oy: *mut ogg_sync_state, og: *mut ogg_page) -> c_long {
    if oy.is_null() {
        return -1;
    }
    let s = &mut *oy;
    let avail = (s.fill - s.returned).max(0) as usize;
    if avail == 0 || s.data.is_null() {
        return 0;
    }
    let base = s.data.add(s.returned as usize);
    let slice = core::slice::from_raw_parts(base, avail);
    match probe_ogg_page(slice) {
        Ok(Some((hdr_len, body_len))) => {
            if !og.is_null() {
                *og = ogg_page {
                    header: base,
                    header_len: hdr_len as c_long,
                    body: base.add(hdr_len),
                    body_len: body_len as c_long,
                };
            }
            let total = (hdr_len + body_len) as c_int;
            s.returned += total;
            s.unsynced = 0;
            s.headerbytes = 0;
            s.bodybytes = 0;
            total as c_long
        }
        Ok(None) => 0,
        Err(skip) => {
            let sk = skip.max(1).min(avail) as c_int;
            s.returned += sk;
            -(sk as c_long)
        }
    }
}

#[no_mangle]
pub unsafe extern "C" fn ogg_sync_pageout(oy: *mut ogg_sync_state, og: *mut ogg_page) -> c_int {
    if oy.is_null() {
        return -1;
    }
    loop {
        let ret = ogg_sync_pageseek(oy, og);
        if ret > 0 {
            return 1;
        }
        if ret == 0 {
            return 0;
        }
        if (*oy).unsynced == 0 {
            (*oy).unsynced = 1;
            return -1;
        }
    }
}

// ============================================================================
// `ogg_stream_*` Packet Mux & Demux
// ============================================================================

unsafe fn stream_core_mut<'a>(os: *mut ogg_stream_state) -> Option<&'a mut StreamCore> {
    if os.is_null() || (*os)._mind_priv.is_null() {
        None
    } else {
        Some(&mut *((*os)._mind_priv as *mut StreamCore))
    }
}

#[no_mangle]
pub unsafe extern "C" fn ogg_stream_init(os: *mut ogg_stream_state, serialno: c_int) -> c_int {
    if os.is_null() {
        return -1;
    }
    ptr::write_bytes(os, 0, 1);
    (*os).serialno = serialno as c_long;
    let core = Box::new(StreamCore::new(serialno));
    (*os)._mind_priv = Box::into_raw(core) as *mut c_void;
    0
}

#[no_mangle]
pub unsafe extern "C" fn ogg_stream_clear(os: *mut ogg_stream_state) -> c_int {
    if os.is_null() {
        return -1;
    }
    if !(*os)._mind_priv.is_null() {
        drop(Box::from_raw((*os)._mind_priv as *mut StreamCore));
        (*os)._mind_priv = ptr::null_mut();
    }
    ptr::write_bytes(os, 0, 1);
    0
}

#[no_mangle]
pub unsafe extern "C" fn ogg_stream_reset(os: *mut ogg_stream_state) -> c_int {
    let Some(c) = stream_core_mut(os) else {
        return -1;
    };
    c.reset(None);
    (*os).e_o_s = 0;
    (*os).b_o_s = 0;
    (*os).pageno = 0;
    (*os).packetno = 0;
    (*os).granulepos = 0;
    0
}

#[no_mangle]
pub unsafe extern "C" fn ogg_stream_reset_serialno(
    os: *mut ogg_stream_state,
    serialno: c_int,
) -> c_int {
    let Some(c) = stream_core_mut(os) else {
        return -1;
    };
    c.reset(Some(serialno));
    (*os).serialno = serialno as c_long;
    (*os).e_o_s = 0;
    (*os).b_o_s = 0;
    (*os).pageno = 0;
    0
}

#[no_mangle]
pub unsafe extern "C" fn ogg_stream_destroy(os: *mut ogg_stream_state) -> c_int {
    if !os.is_null() {
        let _ = ogg_stream_clear(os);
        free(os as *mut c_void);
    }
    0
}

#[no_mangle]
pub unsafe extern "C" fn ogg_stream_eos(os: *mut ogg_stream_state) -> c_int {
    let Some(c) = stream_core_mut(os) else {
        return 1;
    };
    c_int::from(c.e_o_s_seen)
}

#[no_mangle]
pub unsafe extern "C" fn ogg_stream_packetin(
    os: *mut ogg_stream_state,
    op: *mut ogg_packet,
) -> c_int {
    if op.is_null() || (*op).bytes < 0 || ((*op).bytes > 0 && (*op).packet.is_null()) {
        return -1;
    }
    let Some(c) = stream_core_mut(os) else {
        return -1;
    };
    let data = if (*op).bytes == 0 {
        &[]
    } else {
        core::slice::from_raw_parts((*op).packet, (*op).bytes as usize)
    };
    c.packetin(data, (*op).e_o_s != 0, (*op).granulepos);
    (*os).e_o_s = c_int::from(c.e_o_s_seen);
    0
}

#[no_mangle]
pub unsafe extern "C" fn ogg_stream_pageout(os: *mut ogg_stream_state, og: *mut ogg_page) -> c_int {
    if og.is_null() {
        return 0;
    }
    let Some(c) = stream_core_mut(os) else {
        return 0;
    };
    if !c.emit_page(false) {
        return 0;
    }
    (*os).pageno = c.pageno as c_long;
    (*os).b_o_s = c_int::from(c.b_o_s_emitted);
    *og = ogg_page {
        header: c.last_tx_header.as_mut_ptr(),
        header_len: c.last_tx_header.len() as c_long,
        body: if c.last_tx_body.is_empty() {
            c.last_tx_header.as_mut_ptr()
        } else {
            c.last_tx_body.as_mut_ptr()
        },
        body_len: c.last_tx_body.len() as c_long,
    };
    1
}

#[no_mangle]
pub unsafe extern "C" fn ogg_stream_flush(os: *mut ogg_stream_state, og: *mut ogg_page) -> c_int {
    if og.is_null() {
        return 0;
    }
    let Some(c) = stream_core_mut(os) else {
        return 0;
    };
    if !c.emit_page(true) {
        return 0;
    }
    (*os).pageno = c.pageno as c_long;
    (*os).b_o_s = c_int::from(c.b_o_s_emitted);
    *og = ogg_page {
        header: c.last_tx_header.as_mut_ptr(),
        header_len: c.last_tx_header.len() as c_long,
        body: if c.last_tx_body.is_empty() {
            c.last_tx_header.as_mut_ptr()
        } else {
            c.last_tx_body.as_mut_ptr()
        },
        body_len: c.last_tx_body.len() as c_long,
    };
    1
}

#[no_mangle]
pub unsafe extern "C" fn ogg_stream_pagein(os: *mut ogg_stream_state, og: *mut ogg_page) -> c_int {
    if og.is_null() || (*og).header.is_null() || (*og).header_len < 27 || (*og).body_len < 0 {
        return -1;
    }
    let Some(c) = stream_core_mut(os) else {
        return -1;
    };
    let hdr = core::slice::from_raw_parts((*og).header, (*og).header_len as usize);
    let body = if (*og).body_len == 0 || (*og).body.is_null() {
        &[]
    } else {
        core::slice::from_raw_parts((*og).body, (*og).body_len as usize)
    };
    match c.pagein(hdr, body) {
        Ok(()) => {
            (*os).e_o_s = c_int::from(c.e_o_s_seen);
            0
        }
        Err(()) => -1,
    }
}

unsafe fn extract_packet(os: *mut ogg_stream_state, op: *mut ogg_packet, consume: bool) -> c_int {
    let Some(c) = stream_core_mut(os) else {
        return 0;
    };
    let Some(pkt) = c.packetout(consume) else {
        return 0;
    };
    if !op.is_null() {
        c.current_rx_packet = pkt.data;
        let ptr_out = if c.current_rx_packet.is_empty() {
            ptr::null_mut()
        } else {
            c.current_rx_packet.as_mut_ptr()
        };
        *op = ogg_packet {
            packet: ptr_out,
            bytes: c.current_rx_packet.len() as c_long,
            b_o_s: c_long::from(pkt.b_o_s),
            e_o_s: c_long::from(pkt.e_o_s),
            granulepos: pkt.granulepos,
            packetno: pkt.packetno,
        };
    }
    1
}

#[no_mangle]
pub unsafe extern "C" fn ogg_stream_packetout(
    os: *mut ogg_stream_state,
    op: *mut ogg_packet,
) -> c_int {
    extract_packet(os, op, true)
}

#[no_mangle]
pub unsafe extern "C" fn ogg_stream_packetpeek(
    os: *mut ogg_stream_state,
    op: *mut ogg_packet,
) -> c_int {
    extract_packet(os, op, false)
}

// ============================================================================
// `ogg_page_*` Inspection Helpers
// ============================================================================

#[no_mangle]
pub unsafe extern "C" fn ogg_page_checksum_set(og: *mut ogg_page) {
    if og.is_null() || (*og).header.is_null() || (*og).header_len < 27 || (*og).body_len < 0 {
        return;
    }
    let hdr = core::slice::from_raw_parts_mut((*og).header, (*og).header_len as usize);
    let body = if (*og).body_len == 0 || (*og).body.is_null() {
        &[]
    } else {
        core::slice::from_raw_parts((*og).body, (*og).body_len as usize)
    };
    let crc = compute_page_crc(hdr, body);
    hdr[22..26].copy_from_slice(&crc.to_le_bytes());
}

#[no_mangle]
pub unsafe extern "C" fn ogg_page_version(og: *const ogg_page) -> c_int {
    if og.is_null() || (*og).header.is_null() || (*og).header_len < 5 {
        return -1;
    }
    *(*og).header.add(4) as c_int
}

#[no_mangle]
pub unsafe extern "C" fn ogg_page_continued(og: *const ogg_page) -> c_int {
    if og.is_null() || (*og).header.is_null() || (*og).header_len < 6 {
        return 0;
    }
    (*(*og).header.add(5) & 0x01) as c_int
}

#[no_mangle]
pub unsafe extern "C" fn ogg_page_bos(og: *const ogg_page) -> c_int {
    if og.is_null() || (*og).header.is_null() || (*og).header_len < 6 {
        return 0;
    }
    (*(*og).header.add(5) & 0x02) as c_int
}

#[no_mangle]
pub unsafe extern "C" fn ogg_page_eos(og: *const ogg_page) -> c_int {
    if og.is_null() || (*og).header.is_null() || (*og).header_len < 6 {
        return 0;
    }
    (*(*og).header.add(5) & 0x04) as c_int
}

#[no_mangle]
pub unsafe extern "C" fn ogg_page_granulepos(og: *const ogg_page) -> i64 {
    if og.is_null() || (*og).header.is_null() || (*og).header_len < 14 {
        return -1;
    }
    let h = core::slice::from_raw_parts((*og).header, 14);
    i64::from_le_bytes([h[6], h[7], h[8], h[9], h[10], h[11], h[12], h[13]])
}

#[no_mangle]
pub unsafe extern "C" fn ogg_page_serialno(og: *const ogg_page) -> c_int {
    if og.is_null() || (*og).header.is_null() || (*og).header_len < 18 {
        return 0;
    }
    let h = core::slice::from_raw_parts((*og).header, 18);
    i32::from_le_bytes([h[14], h[15], h[16], h[17]])
}

#[no_mangle]
pub unsafe extern "C" fn ogg_page_pageno(og: *const ogg_page) -> c_long {
    if og.is_null() || (*og).header.is_null() || (*og).header_len < 22 {
        return 0;
    }
    let h = core::slice::from_raw_parts((*og).header, 22);
    u32::from_le_bytes([h[18], h[19], h[20], h[21]]) as c_long
}

#[no_mangle]
pub unsafe extern "C" fn ogg_page_packets(og: *const ogg_page) -> c_int {
    if og.is_null() || (*og).header.is_null() || (*og).header_len < 27 {
        return 0;
    }
    let n = *(*og).header.add(26) as usize;
    if ((*og).header_len as usize) < 27 + n {
        return 0;
    }
    let lacing = core::slice::from_raw_parts((*og).header.add(27), n);
    lacing.iter().filter(|&&l| l < 255).count() as c_int
}

#[no_mangle]
pub unsafe extern "C" fn ogg_packet_clear(op: *mut ogg_packet) {
    if !op.is_null() {
        if !(*op).packet.is_null() {
            free((*op).packet as *mut c_void);
        }
        ptr::write_bytes(op, 0, 1);
    }
}
