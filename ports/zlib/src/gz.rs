//! `<zlib.h>` `gzFile` buffered gzip file I/O (`gzopen`, `gzdopen`, `gzread`, `gzwrite`, `gzputc`, `gzgetc`,
//! `gzputs`, `gzgets`, `gzprintf`, `gzflush`, `gzseek`, `gztell`, `gzeof`, `gzerror`, `gzclose`) over POSIX file
//! descriptors (`650-DEV-0007`).

use alloc::boxed::Box;
use alloc::collections::VecDeque;
use alloc::vec::Vec;
use core::ffi::{c_char, c_int, c_uint, c_void, VaList};
use core::ptr;
use super::deflate_stream::{DeflateCore, DeflateStatus, Z_FINISH, Z_NO_FLUSH, Z_SYNC_FLUSH};
use super::inflate_stream::{InflateCore, InflateStatus, WrapMode};
use super::{Z_DATA_ERROR, Z_ERRNO, Z_OK, Z_STREAM_ERROR};

const O_RDONLY: c_int = 0x0000;
const O_WRONLY: c_int = 0x0001;
const O_CREAT: c_int = 0x0040;
const O_TRUNC: c_int = 0x0200;
const O_APPEND: c_int = 0x0400;
const SEEK_SET: c_int = 0;
const SEEK_CUR: c_int = 1;

extern "C" {
    fn open(pathname: *const c_char, flags: c_int, ...) -> c_int;
    fn close(fd: c_int) -> c_int;
    fn read(fd: c_int, buf: *mut c_void, count: usize) -> isize;
    fn write(fd: c_int, buf: *const c_void, count: usize) -> isize;
    fn lseek(fd: c_int, offset: i64, whence: c_int) -> i64;
    fn vsnprintf(dst: *mut c_char, size: usize, format: *const c_char, ap: VaList<'_>) -> c_int;
}

enum GzMode {
    Read {
        inflater: InflateCore,
        transparent: Option<bool>,
        raw_in: Vec<u8>,
        raw_pos: usize,
        raw_len: usize,
        plain_buf: VecDeque<u8>,
        eof_reached: bool,
    },
    Write {
        deflater: DeflateCore,
    },
}

pub struct GzState {
    fd: c_int,
    close_fd: bool,
    pos: i64,
    err: c_int,
    err_msg: &'static [u8],
    mode: GzMode,
}

fn parse_gz_mode(mode_ptr: *const c_char) -> Option<(bool, bool, i32)> {
    if mode_ptr.is_null() {
        return None;
    }
    let mut is_write = false;
    let mut is_append = false;
    let mut saw_rw = false;
    let mut level = 6i32;
    let mut i = 0usize;
    unsafe {
        while *mode_ptr.add(i) != 0 {
            let b = *mode_ptr.add(i) as u8;
            match b {
                b'r' => {
                    is_write = false;
                    saw_rw = true;
                }
                b'w' => {
                    is_write = true;
                    saw_rw = true;
                }
                b'a' => {
                    is_write = true;
                    is_append = true;
                    saw_rw = true;
                }
                b'0'..=b'9' => level = i32::from(b - b'0'),
                b'f' | b'h' | b'R' | b'F' | b'T' | b'b' | b'+' => {}
                _ => {}
            }
            i += 1;
        }
    }
    saw_rw.then_some((is_write, is_append, level))
}

unsafe fn write_all_fd(fd: c_int, mut data: &[u8]) -> bool {
    while !data.is_empty() {
        let n = write(fd, data.as_ptr().cast(), data.len());
        if n <= 0 {
            return false;
        }
        data = &data[n as usize..];
    }
    true
}

impl GzState {
    unsafe fn fill_read_plain(&mut self, want: usize) -> bool {
        let GzMode::Read {
            inflater,
            transparent,
            raw_in,
            raw_pos,
            raw_len,
            plain_buf,
            eof_reached,
        } = &mut self.mode
        else {
            return false;
        };

        while plain_buf.len() < want && !*eof_reached {
            if *raw_pos >= *raw_len {
                let got = read(self.fd, raw_in.as_mut_ptr().cast(), raw_in.len());
                if got < 0 {
                    self.err = Z_ERRNO;
                    self.err_msg = b"gzread I/O error\0";
                    return false;
                }
                if got == 0 {
                    *eof_reached = true;
                    break;
                }
                *raw_pos = 0;
                *raw_len = got as usize;
            }

            if transparent.is_none() {
                if *raw_len - *raw_pos >= 2 {
                    let is_gz = raw_in[*raw_pos] == 0x1F && raw_in[*raw_pos + 1] == 0x8B;
                    *transparent = Some(!is_gz);
                } else {
                    *transparent = Some(raw_in[*raw_pos] != 0x1F);
                }
            }

            if *transparent == Some(true) {
                while *raw_pos < *raw_len && plain_buf.len() < want.max(4096) {
                    plain_buf.push_back(raw_in[*raw_pos]);
                    *raw_pos += 1;
                }
            } else {
                let mut tmp_out = [0u8; 4096];
                let (used_in, used_out, status) =
                    inflater.step(&raw_in[*raw_pos..*raw_len], &mut tmp_out);
                *raw_pos += used_in;
                for &b in &tmp_out[..used_out] {
                    plain_buf.push_back(b);
                }
                match status {
                    InflateStatus::Ok => {}
                    InflateStatus::StreamEnd => {
                        *eof_reached = true;
                        break;
                    }
                    InflateStatus::BufError => {
                        if *raw_pos >= *raw_len {
                            continue;
                        }
                    }
                    InflateStatus::NeedDict | InflateStatus::DataError(_) => {
                        self.err = Z_DATA_ERROR;
                        self.err_msg = b"gzread corrupt gzip data\0";
                        return false;
                    }
                }
            }
        }
        true
    }

    unsafe fn write_plain(&mut self, mut src: &[u8], flush: i32) -> bool {
        let GzMode::Write { deflater } = &mut self.mode else {
            return false;
        };
        let mut out_chunk = [0u8; 4096];
        loop {
            let (used_in, used_out, status) = deflater.step(src, &mut out_chunk, flush);
            src = &src[used_in..];
            self.pos += used_in as i64;
            if used_out > 0 && !write_all_fd(self.fd, &out_chunk[..used_out]) {
                self.err = Z_ERRNO;
                self.err_msg = b"gzwrite I/O error\0";
                return false;
            }
            match status {
                DeflateStatus::StreamEnd => break,
                DeflateStatus::StreamError => {
                    self.err = Z_STREAM_ERROR;
                    return false;
                }
                _ => {
                    if src.is_empty() && used_out < out_chunk.len() && flush != Z_FINISH {
                        break;
                    }
                }
            }
        }
        true
    }
}

unsafe fn open_gz_with_fd(fd: c_int, mode: *const c_char, close_fd: bool) -> *mut GzState {
    if fd < 0 {
        return ptr::null_mut();
    }
    let Some((is_write, _is_append, level)) = parse_gz_mode(mode) else {
        return ptr::null_mut();
    };
    let gz_mode = if is_write {
        let Some(deflater) = DeflateCore::new(WrapMode::Gzip, level) else {
            return ptr::null_mut();
        };
        GzMode::Write { deflater }
    } else {
        GzMode::Read {
            inflater: InflateCore::new(WrapMode::Gzip),
            transparent: None,
            raw_in: alloc::vec![0u8; 4096],
            raw_pos: 0,
            raw_len: 0,
            plain_buf: VecDeque::with_capacity(4096),
            eof_reached: false,
        }
    };
    Box::into_raw(Box::new(GzState {
        fd,
        close_fd,
        pos: 0,
        err: Z_OK,
        err_msg: b"\0",
        mode: gz_mode,
    }))
}

#[cfg_attr(target_os = "none", no_mangle)]
pub unsafe extern "C" fn gzopen(path: *const c_char, mode: *const c_char) -> *mut GzState {
    if path.is_null() {
        return ptr::null_mut();
    }
    let Some((is_write, is_append, _)) = parse_gz_mode(mode) else {
        return ptr::null_mut();
    };
    let flags = if !is_write {
        O_RDONLY
    } else if is_append {
        O_WRONLY | O_CREAT | O_APPEND
    } else {
        O_WRONLY | O_CREAT | O_TRUNC
    };
    let fd = open(path, flags, 0o644u32);
    if fd < 0 {
        return ptr::null_mut();
    }
    let st = open_gz_with_fd(fd, mode, true);
    if st.is_null() {
        let _ = close(fd);
    }
    st
}

#[cfg_attr(target_os = "none", no_mangle)]
pub unsafe extern "C" fn gzopen64(path: *const c_char, mode: *const c_char) -> *mut GzState {
    gzopen(path, mode)
}

#[cfg_attr(target_os = "none", no_mangle)]
pub unsafe extern "C" fn gzdopen(fd: c_int, mode: *const c_char) -> *mut GzState {
    open_gz_with_fd(fd, mode, true)
}

#[cfg_attr(target_os = "none", no_mangle)]
pub unsafe extern "C" fn gzread(file: *mut GzState, buf: *mut c_void, len: c_uint) -> c_int {
    if file.is_null() || (buf.is_null() && len > 0) {
        return -1;
    }
    let st = &mut *file;
    if !matches!(st.mode, GzMode::Read { .. }) {
        st.err = Z_STREAM_ERROR;
        return -1;
    }
    let want = len as usize;
    if want == 0 {
        return 0;
    }
    if !st.fill_read_plain(want) && st.err != Z_OK {
        return -1;
    }
    let GzMode::Read { plain_buf, .. } = &mut st.mode else {
        return -1;
    };
    let take = want.min(plain_buf.len());
    let dst = core::slice::from_raw_parts_mut(buf as *mut u8, take);
    for slot in dst.iter_mut() {
        *slot = plain_buf.pop_front().unwrap();
    }
    st.pos += take as i64;
    take as c_int
}

#[cfg_attr(target_os = "none", no_mangle)]
pub unsafe extern "C" fn gzwrite(file: *mut GzState, buf: *const c_void, len: c_uint) -> c_int {
    if file.is_null() || (buf.is_null() && len > 0) {
        return 0;
    }
    let st = &mut *file;
    if !matches!(st.mode, GzMode::Write { .. }) {
        st.err = Z_STREAM_ERROR;
        return 0;
    }
    if len == 0 {
        return 0;
    }
    let slice = core::slice::from_raw_parts(buf as *const u8, len as usize);
    if st.write_plain(slice, Z_NO_FLUSH) {
        len as c_int
    } else {
        0
    }
}

#[cfg_attr(target_os = "none", no_mangle)]
pub unsafe extern "C" fn gzputc(file: *mut GzState, c: c_int) -> c_int {
    let b = (c & 0xFF) as u8;
    if gzwrite(file, (&b as *const u8).cast(), 1) == 1 {
        c_int::from(b)
    } else {
        -1
    }
}

#[cfg_attr(target_os = "none", no_mangle)]
pub unsafe extern "C" fn gzgetc(file: *mut GzState) -> c_int {
    let mut b = 0u8;
    if gzread(file, (&mut b as *mut u8).cast(), 1) == 1 {
        c_int::from(b)
    } else {
        -1
    }
}

#[cfg_attr(target_os = "none", no_mangle)]
pub unsafe extern "C" fn gzputs(file: *mut GzState, s: *const c_char) -> c_int {
    if file.is_null() || s.is_null() {
        return -1;
    }
    let mut len = 0usize;
    while *s.add(len) != 0 {
        len += 1;
    }
    if len == 0 {
        return 0;
    }
    let wrote = gzwrite(file, s.cast(), len as c_uint);
    if wrote == (len as c_int) { wrote } else { -1 }
}

#[cfg_attr(target_os = "none", no_mangle)]
pub unsafe extern "C" fn gzgets(file: *mut GzState, buf: *mut c_char, len: c_int) -> *mut c_char {
    if file.is_null() || buf.is_null() || len <= 0 {
        return ptr::null_mut();
    }
    let max = (len as usize) - 1;
    let mut k = 0usize;
    while k < max {
        let ch = gzgetc(file);
        if ch < 0 {
            break;
        }
        *buf.add(k) = ch as c_char;
        k += 1;
        if ch == (b'\n' as c_int) {
            break;
        }
    }
    if k == 0 {
        return ptr::null_mut();
    }
    *buf.add(k) = 0;
    buf
}

#[cfg_attr(target_os = "none", no_mangle)]
pub unsafe extern "C" fn gzprintf(file: *mut GzState, format: *const c_char, args: ...) -> c_int {
    if file.is_null() || format.is_null() {
        return 0;
    }
    let mut buf = [0 as c_char; 2048];
    let n = vsnprintf(buf.as_mut_ptr(), buf.len(), format, args);
    if n <= 0 {
        return n;
    }
    let len = (n as usize).min(buf.len() - 1);
    gzwrite(file, buf.as_ptr().cast(), len as c_uint)
}

#[cfg_attr(target_os = "none", no_mangle)]
pub unsafe extern "C" fn gzflush(file: *mut GzState, flush: c_int) -> c_int {
    if file.is_null() {
        return Z_STREAM_ERROR;
    }
    let st = &mut *file;
    if matches!(st.mode, GzMode::Write { .. }) {
        let fl = if flush == Z_FINISH { Z_FINISH } else { Z_SYNC_FLUSH };
        if !st.write_plain(&[], fl) {
            return st.err;
        }
    }
    Z_OK
}

#[cfg_attr(target_os = "none", no_mangle)]
pub unsafe extern "C" fn gztell(file: *mut GzState) -> i64 {
    if file.is_null() { -1 } else { (*file).pos }
}

#[cfg_attr(target_os = "none", no_mangle)]
pub unsafe extern "C" fn gztell64(file: *mut GzState) -> i64 {
    gztell(file)
}

#[cfg_attr(target_os = "none", no_mangle)]
pub unsafe extern "C" fn gzseek(file: *mut GzState, offset: i64, whence: c_int) -> i64 {
    if file.is_null() {
        return -1;
    }
    let st = &mut *file;
    let target = match whence {
        SEEK_SET => offset,
        SEEK_CUR => st.pos.saturating_add(offset),
        _ => return -1,
    };
    if target < 0 {
        return -1;
    }
    match &mut st.mode {
        GzMode::Write { .. } => {
            if target < st.pos {
                return -1;
            }
            let mut rem = (target - st.pos) as usize;
            let zeros = [0u8; 256];
            while rem > 0 {
                let take = rem.min(zeros.len());
                if !st.write_plain(&zeros[..take], Z_NO_FLUSH) {
                    return -1;
                }
                rem -= take;
            }
            st.pos
        }
        GzMode::Read {
            inflater,
            transparent,
            raw_pos,
            raw_len,
            plain_buf,
            eof_reached,
            ..
        } => {
            if target < st.pos {
                if lseek(st.fd, 0, SEEK_SET) < 0 {
                    return -1;
                }
                inflater.reset(WrapMode::Gzip);
                *transparent = None;
                *raw_pos = 0;
                *raw_len = 0;
                plain_buf.clear();
                *eof_reached = false;
                st.pos = 0;
                st.err = Z_OK;
            }
            let mut skip = (target - st.pos) as usize;
            let mut discard = [0u8; 512];
            while skip > 0 {
                let chunk = skip.min(discard.len());
                let got = gzread(file, discard.as_mut_ptr().cast(), chunk as c_uint);
                if got <= 0 {
                    return -1;
                }
                skip -= got as usize;
            }
            (*file).pos
        }
    }
}

#[cfg_attr(target_os = "none", no_mangle)]
pub unsafe extern "C" fn gzseek64(file: *mut GzState, offset: i64, whence: c_int) -> i64 {
    gzseek(file, offset, whence)
}

#[cfg_attr(target_os = "none", no_mangle)]
pub unsafe extern "C" fn gzrewind(file: *mut GzState) -> c_int {
    if gzseek(file, 0, SEEK_SET) == 0 { 0 } else { -1 }
}

#[cfg_attr(target_os = "none", no_mangle)]
pub unsafe extern "C" fn gzeof(file: *mut GzState) -> c_int {
    if file.is_null() {
        return 0;
    }
    match &(*file).mode {
        GzMode::Read { plain_buf, eof_reached, .. } => c_int::from(*eof_reached && plain_buf.is_empty()),
        GzMode::Write { .. } => 0,
    }
}

#[cfg_attr(target_os = "none", no_mangle)]
pub unsafe extern "C" fn gzerror(file: *mut GzState, errnum: *mut c_int) -> *const c_char {
    if file.is_null() {
        return ptr::null();
    }
    if !errnum.is_null() {
        *errnum = (*file).err;
    }
    (*file).err_msg.as_ptr().cast()
}

#[cfg_attr(target_os = "none", no_mangle)]
pub unsafe extern "C" fn gzclose(file: *mut GzState) -> c_int {
    if file.is_null() {
        return Z_STREAM_ERROR;
    }
    let mut boxed = Box::from_raw(file);
    let mut rc = Z_OK;
    if matches!(boxed.mode, GzMode::Write { .. }) && !boxed.write_plain(&[], Z_FINISH) {
        rc = boxed.err;
    }
    if boxed.close_fd && close(boxed.fd) != 0 && rc == Z_OK {
        rc = Z_ERRNO;
    }
    rc
}
