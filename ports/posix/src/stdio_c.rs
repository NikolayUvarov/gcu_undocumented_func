//! C11 `<stdio.h>` thread-safe buffered `FILE` streams (`stdin`, `stdout`, `stderr`, `fopen`, `fread`, `fwrite`,
//! `fgets`, `fseek`, `fflush`, `fclose`), `VaList`-backed `printf`/`snprintf`/`fprintf`/`dprintf`/`asprintf` and
//! `sscanf` (`650-DEV-0002` Phase A, `650-DEV-0018` Phase B).

use alloc::boxed::Box;
use alloc::ffi::CString;
use alloc::vec::Vec;
use core::ffi::{c_char, c_int, c_long, c_longlong, c_uint, c_ulong, c_ulonglong, c_void, VaList};
use core::ptr;
use core::sync::atomic::{AtomicBool, Ordering};
use crate::errno_c::{error_message, fail_i32, get_errno, set_errno, EBADF, EINVAL, EIO, ENOMEM};
use crate::fd::{
    close, lseek, open_mode, read, rmdir, unlink, write, O_APPEND, O_CREAT, O_RDONLY, O_RDWR, O_TRUNC, O_WRONLY,
    SEEK_CUR, SEEK_SET,
};
use crate::format_c::{parse_spec, render_one, PrintfArg, SpecNeed};
use crate::stdlib_c::malloc;
use crate::string_c::{c_str_slice, c_strlen};
use crate::sync_lock::PosixMutex;

pub const EOF: c_int = -1;
pub const _IOFBF: c_int = 0;
pub const _IOLBF: c_int = 1;
pub const _IONBF: c_int = 2;
pub const BUFSIZ: usize = 4096;

pub struct CFileInner {
    pub fd: c_int,
    pub close_on_drop: bool,
    pub mode: c_int, // _IOFBF, _IOLBF, _IONBF
    pub eof: bool,
    pub err: bool,
    pub unget: Option<u8>,
    pub wbuf: Vec<u8>,
    pub unlink_on_close: Option<CString>,
}

impl CFileInner {
    const fn static_stream(fd: c_int, mode: c_int) -> Self {
        Self {
            fd,
            close_on_drop: false,
            mode,
            eof: false,
            err: false,
            unget: None,
            wbuf: Vec::new(),
            unlink_on_close: None,
        }
    }

    pub unsafe fn flush_write(&mut self) -> c_int {
        if self.wbuf.is_empty() {
            return 0;
        }
        let mut off = 0usize;
        while off < self.wbuf.len() {
            let n = write(self.fd, self.wbuf[off..].as_ptr() as *const c_void, self.wbuf.len() - off);
            if n <= 0 {
                self.err = true;
                self.wbuf.drain(..off);
                return EOF;
            }
            off += n as usize;
        }
        self.wbuf.clear();
        0
    }

    pub unsafe fn write_bytes(&mut self, data: &[u8]) -> usize {
        if data.is_empty() {
            return 0;
        }
        if self.mode == _IONBF {
            let mut off = 0usize;
            while off < data.len() {
                let n = write(self.fd, data[off..].as_ptr() as *const c_void, data.len() - off);
                if n <= 0 {
                    self.err = true;
                    break;
                }
                off += n as usize;
            }
            return off;
        }
        self.wbuf.extend_from_slice(data);
        let should_flush = self.wbuf.len() >= BUFSIZ || (self.mode == _IOLBF && data.contains(&b'\n'));
        if should_flush && self.flush_write() == EOF {
            return 0;
        }
        data.len()
    }

    pub unsafe fn read_byte(&mut self) -> c_int {
        if let Some(b) = self.unget.take() {
            return c_int::from(b);
        }
        let _ = self.flush_write();
        let mut b = 0u8;
        let n = read(self.fd, &mut b as *mut u8 as *mut c_void, 1);
        if n == 1 {
            c_int::from(b)
        } else if n == 0 {
            self.eof = true;
            EOF
        } else {
            self.err = true;
            EOF
        }
    }
}

pub struct CFile {
    pub inner: PosixMutex<CFileInner>,
}

impl CFile {
    const fn static_stream(fd: c_int, mode: c_int) -> Self {
        Self { inner: PosixMutex::new(CFileInner::static_stream(fd, mode)) }
    }
}

static STDIN_OBJ: CFile = CFile::static_stream(0, _IONBF);
static STDOUT_OBJ: CFile = CFile::static_stream(1, _IOLBF);
static STDERR_OBJ: CFile = CFile::static_stream(2, _IONBF);

#[no_mangle]
pub static mut stdin: *mut CFile = ptr::null_mut();
#[no_mangle]
pub static mut stdout: *mut CFile = ptr::null_mut();
#[no_mangle]
pub static mut stderr: *mut CFile = ptr::null_mut();

static OPEN_STREAMS: PosixMutex<Vec<usize>> = PosixMutex::new(Vec::new());
static STDIO_LOCK: PosixMutex<()> = PosixMutex::new(());
static STDIO_READY: AtomicBool = AtomicBool::new(false);

pub unsafe fn init_stdio() {
    if STDIO_READY.load(Ordering::Acquire) {
        return;
    }
    let _g = STDIO_LOCK.lock();
    if !STDIO_READY.load(Ordering::Relaxed) {
        stdin = &raw const STDIN_OBJ as *mut CFile;
        stdout = &raw const STDOUT_OBJ as *mut CFile;
        stderr = &raw const STDERR_OBJ as *mut CFile;
        STDIO_READY.store(true, Ordering::Release);
    }
}

pub unsafe fn flush_all_streams() {
    init_lazy();
    let _ = (*stdout).inner.lock().flush_write();
    let _ = (*stderr).inner.lock().flush_write();
    let list = OPEN_STREAMS.lock();
    for &addr in list.iter() {
        if addr != 0 {
            let _ = (*(addr as *mut CFile)).inner.lock().flush_write();
        }
    }
}

#[inline]
unsafe fn init_lazy() {
    if !STDIO_READY.load(Ordering::Acquire) {
        init_stdio();
    }
}

fn parse_fopen_mode(mode: &str) -> Option<c_int> {
    let plus = mode.contains('+');
    let first = mode.bytes().next()?;
    match (first, plus) {
        (b'r', false) => Some(O_RDONLY),
        (b'r', true) => Some(O_RDWR),
        (b'w', false) => Some(O_WRONLY | O_CREAT | O_TRUNC),
        (b'w', true) => Some(O_RDWR | O_CREAT | O_TRUNC),
        (b'a', false) => Some(O_WRONLY | O_CREAT | O_APPEND),
        (b'a', true) => Some(O_RDWR | O_CREAT | O_APPEND),
        _ => None,
    }
}

#[no_mangle]
pub unsafe extern "C" fn fopen(pathname: *const c_char, mode: *const c_char) -> *mut CFile {
    init_lazy();
    let Some(mstr) = c_str_slice(mode) else {
        set_errno(EINVAL);
        return ptr::null_mut();
    };
    let Some(flags) = parse_fopen_mode(mstr) else {
        set_errno(EINVAL);
        return ptr::null_mut();
    };
    let fd = open_mode(pathname, flags, 0o666);
    if fd < 0 {
        return ptr::null_mut();
    }
    let fp = Box::into_raw(Box::new(CFile {
        inner: PosixMutex::new(CFileInner {
            fd,
            close_on_drop: true,
            mode: _IOFBF,
            eof: false,
            err: false,
            unget: None,
            wbuf: Vec::new(),
            unlink_on_close: None,
        }),
    }));
    OPEN_STREAMS.lock().push(fp as usize);
    fp
}

#[no_mangle]
pub unsafe extern "C" fn fdopen(fd: c_int, mode: *const c_char) -> *mut CFile {
    init_lazy();
    if fd < 0 || c_str_slice(mode).and_then(parse_fopen_mode).is_none() {
        set_errno(EINVAL);
        return ptr::null_mut();
    }
    let fp = Box::into_raw(Box::new(CFile {
        inner: PosixMutex::new(CFileInner {
            fd,
            close_on_drop: true,
            mode: _IOFBF,
            eof: false,
            err: false,
            unget: None,
            wbuf: Vec::new(),
            unlink_on_close: None,
        }),
    }));
    OPEN_STREAMS.lock().push(fp as usize);
    fp
}

#[no_mangle]
pub unsafe extern "C" fn tmpfile() -> *mut CFile {
    init_lazy();
    let mut tmpl = *b"/ram/.mind_tmp_XXXXXX\0";
    let fd = crate::fs_ext_c::mkstemp(tmpl.as_mut_ptr() as *mut c_char);
    if fd < 0 {
        return ptr::null_mut();
    }
    let unlink_path = CString::new(&tmpl[..tmpl.len() - 1]).ok();
    let fp = Box::into_raw(Box::new(CFile {
        inner: PosixMutex::new(CFileInner {
            fd,
            close_on_drop: true,
            mode: _IOFBF,
            eof: false,
            err: false,
            unget: None,
            wbuf: Vec::new(),
            unlink_on_close: unlink_path,
        }),
    }));
    OPEN_STREAMS.lock().push(fp as usize);
    fp
}

#[no_mangle]
pub unsafe extern "C" fn fflush(stream: *mut CFile) -> c_int {
    init_lazy();
    if stream.is_null() {
        flush_all_streams();
        return 0;
    }
    (*stream).inner.lock().flush_write()
}

#[no_mangle]
pub unsafe extern "C" fn fclose(stream: *mut CFile) -> c_int {
    init_lazy();
    if stream.is_null() {
        set_errno(EBADF);
        return EOF;
    }
    if stream == stdin || stream == stdout || stream == stderr {
        return (*stream).inner.lock().flush_write();
    }
    {
        let mut list = OPEN_STREAMS.lock();
        if let Some(pos) = list.iter().position(|&p| p == (stream as usize)) {
            list.swap_remove(pos);
        }
    }
    let rc1 = (*stream).inner.lock().flush_write();
    let boxed = Box::from_raw(stream);
    let inner = boxed.inner.lock();
    let rc2 = if inner.close_on_drop { close(inner.fd) } else { 0 };
    if let Some(ref cpath) = inner.unlink_on_close {
        let _ = unlink(cpath.as_ptr());
    }
    drop(inner);
    if rc1 == EOF || rc2 < 0 { EOF } else { 0 }
}

#[no_mangle]
pub unsafe extern "C" fn fread(ptr_out: *mut c_void, size: usize, nmemb: usize, stream: *mut CFile) -> usize {
    init_lazy();
    if stream.is_null() || ptr_out.is_null() {
        return 0;
    }
    let Some(total) = size.checked_mul(nmemb).filter(|&t| t > 0) else {
        return 0;
    };
    let mut g = (*stream).inner.lock();
    let _ = g.flush_write();
    let dst = core::slice::from_raw_parts_mut(ptr_out as *mut u8, total);
    let mut done = 0usize;
    if let Some(b) = g.unget.take() {
        dst[0] = b;
        done = 1;
    }
    while done < total {
        let n = read(g.fd, dst[done..].as_mut_ptr() as *mut c_void, total - done);
        if n == 0 {
            g.eof = true;
            break;
        }
        if n < 0 {
            g.err = true;
            break;
        }
        done += n as usize;
    }
    done / size
}

#[no_mangle]
pub unsafe extern "C" fn fwrite(ptr_in: *const c_void, size: usize, nmemb: usize, stream: *mut CFile) -> usize {
    init_lazy();
    if stream.is_null() || ptr_in.is_null() {
        return 0;
    }
    let Some(total) = size.checked_mul(nmemb).filter(|&t| t > 0) else {
        return 0;
    };
    let src = core::slice::from_raw_parts(ptr_in as *const u8, total);
    (*stream).inner.lock().write_bytes(src) / size
}

#[no_mangle]
pub unsafe extern "C" fn fgetc(stream: *mut CFile) -> c_int {
    init_lazy();
    if stream.is_null() { EOF } else { (*stream).inner.lock().read_byte() }
}

#[no_mangle]
pub unsafe extern "C" fn getc(stream: *mut CFile) -> c_int {
    fgetc(stream)
}

#[no_mangle]
pub unsafe extern "C" fn getchar() -> c_int {
    init_lazy();
    fgetc(stdin)
}

#[no_mangle]
pub unsafe extern "C" fn ungetc(c: c_int, stream: *mut CFile) -> c_int {
    if stream.is_null() || c == EOF {
        return EOF;
    }
    let mut g = (*stream).inner.lock();
    g.unget = Some((c & 0xFF) as u8);
    g.eof = false;
    c & 0xFF
}

#[no_mangle]
pub unsafe extern "C" fn fgets(s: *mut c_char, size: c_int, stream: *mut CFile) -> *mut c_char {
    init_lazy();
    if s.is_null() || size <= 0 || stream.is_null() {
        return ptr::null_mut();
    }
    let max = (size as usize) - 1;
    let mut n = 0usize;
    let mut g = (*stream).inner.lock();
    while n < max {
        let ch = g.read_byte();
        if ch == EOF {
            break;
        }
        *s.add(n) = ch as c_char;
        n += 1;
        if ch as u8 == b'\n' {
            break;
        }
    }
    if n == 0 {
        return ptr::null_mut();
    }
    *s.add(n) = 0;
    s
}

#[no_mangle]
pub unsafe extern "C" fn fputc(c: c_int, stream: *mut CFile) -> c_int {
    init_lazy();
    if stream.is_null() {
        return EOF;
    }
    let b = (c & 0xFF) as u8;
    if (*stream).inner.lock().write_bytes(&[b]) == 1 { c_int::from(b) } else { EOF }
}

#[no_mangle]
pub unsafe extern "C" fn putc(c: c_int, stream: *mut CFile) -> c_int {
    fputc(c, stream)
}

#[no_mangle]
pub unsafe extern "C" fn putchar(c: c_int) -> c_int {
    init_lazy();
    fputc(c, stdout)
}

#[no_mangle]
pub unsafe extern "C" fn fputs(s: *const c_char, stream: *mut CFile) -> c_int {
    init_lazy();
    if s.is_null() || stream.is_null() {
        return EOF;
    }
    let len = c_strlen(s);
    let bytes = core::slice::from_raw_parts(s as *const u8, len);
    if (*stream).inner.lock().write_bytes(bytes) == len { 0 } else { EOF }
}

#[no_mangle]
pub unsafe extern "C" fn puts(s: *const c_char) -> c_int {
    init_lazy();
    if s.is_null() {
        return EOF;
    }
    let len = c_strlen(s);
    let bytes = core::slice::from_raw_parts(s as *const u8, len);
    let mut g = (*stdout).inner.lock();
    if g.write_bytes(bytes) != len || g.write_bytes(b"\n") != 1 {
        EOF
    } else {
        0
    }
}

#[no_mangle]
pub unsafe extern "C" fn fseek(stream: *mut CFile, offset: c_long, whence: c_int) -> c_int {
    init_lazy();
    if stream.is_null() {
        return fail_i32(EBADF);
    }
    let mut g = (*stream).inner.lock();
    if g.flush_write() == EOF {
        return -1;
    }
    let adj = if whence == SEEK_CUR && g.unget.is_some() { -1 } else { 0 };
    g.unget = None;
    if lseek(g.fd, (offset as i64) + adj, whence) < 0 {
        return -1;
    }
    g.eof = false;
    0
}

#[no_mangle]
pub unsafe extern "C" fn ftell(stream: *mut CFile) -> c_long {
    init_lazy();
    if stream.is_null() {
        set_errno(EBADF);
        return -1;
    }
    let mut g = (*stream).inner.lock();
    let _ = g.flush_write();
    let pos = lseek(g.fd, 0, SEEK_CUR);
    if pos < 0 {
        return -1;
    }
    (pos - i64::from(g.unget.is_some())) as c_long
}

#[no_mangle]
pub unsafe extern "C" fn rewind(stream: *mut CFile) {
    if !stream.is_null() {
        init_lazy();
        let mut g = (*stream).inner.lock();
        let _ = g.flush_write();
        g.unget = None;
        let _ = lseek(g.fd, 0, SEEK_SET);
        g.eof = false;
        g.err = false;
    }
}

#[no_mangle]
pub unsafe extern "C" fn feof(stream: *mut CFile) -> c_int {
    if stream.is_null() { 0 } else { c_int::from((*stream).inner.lock().eof) }
}

#[no_mangle]
pub unsafe extern "C" fn ferror(stream: *mut CFile) -> c_int {
    if stream.is_null() { 0 } else { c_int::from((*stream).inner.lock().err) }
}

#[no_mangle]
pub unsafe extern "C" fn clearerr(stream: *mut CFile) {
    if !stream.is_null() {
        let mut g = (*stream).inner.lock();
        g.eof = false;
        g.err = false;
    }
}

#[no_mangle]
pub unsafe extern "C" fn fileno(stream: *mut CFile) -> c_int {
    init_lazy();
    if stream.is_null() { fail_i32(EBADF) } else { (*stream).inner.lock().fd }
}

#[no_mangle]
pub unsafe extern "C" fn setvbuf(stream: *mut CFile, _buf: *mut c_char, mode: c_int, _size: usize) -> c_int {
    init_lazy();
    if stream.is_null() || !matches!(mode, _IOFBF | _IOLBF | _IONBF) {
        return -1;
    }
    (*stream).inner.lock().mode = mode;
    0
}

#[no_mangle]
pub unsafe extern "C" fn remove(pathname: *const c_char) -> c_int {
    if unlink(pathname) == 0 || rmdir(pathname) == 0 { 0 } else { -1 }
}

#[no_mangle]
pub unsafe extern "C" fn perror(s: *const c_char) {
    init_lazy();
    let msg = error_message(get_errno());
    let msg_text = &msg[..msg.len().saturating_sub(1)];
    let mut g = (*stderr).inner.lock();
    if !s.is_null() && *s != 0 {
        let prefix = core::slice::from_raw_parts(s as *const u8, c_strlen(s));
        let _ = g.write_bytes(prefix);
        let _ = g.write_bytes(b": ");
    }
    let _ = g.write_bytes(msg_text);
    let _ = g.write_bytes(b"\n");
}

unsafe fn format_valist(fmt_ptr: *const c_char, mut ap: VaList<'_>) -> Vec<u8> {
    let mut out = Vec::new();
    if fmt_ptr.is_null() {
        return out;
    }
    let fmt = core::slice::from_raw_parts(fmt_ptr as *const u8, c_strlen(fmt_ptr));
    let mut i = 0usize;
    while i < fmt.len() {
        if fmt[i] != b'%' {
            out.push(fmt[i]);
            i += 1;
            continue;
        }
        i += 1;
        if i < fmt.len() && fmt[i] == b'%' {
            out.push(b'%');
            i += 1;
            continue;
        }
        let Some(mut spec) = parse_spec(fmt, i) else {
            out.push(b'%');
            continue;
        };
        if spec.width_star {
            let w: c_int = ap.next_arg();
            if w < 0 {
                spec.left_align = true;
                spec.width = w.unsigned_abs() as usize;
            } else {
                spec.width = w as usize;
            }
        }
        if spec.prec_star {
            let p: c_int = ap.next_arg();
            spec.precision = (p >= 0).then_some(p as usize);
        }
        match spec.need {
            SpecNeed::SignedInt => render_one(&spec, PrintfArg::Signed(i64::from(ap.next_arg::<c_int>())), &mut out),
            SpecNeed::SignedLong => render_one(&spec, PrintfArg::Signed(ap.next_arg::<c_long>() as i64), &mut out),
            SpecNeed::SignedLongLong => render_one(&spec, PrintfArg::Signed(ap.next_arg::<c_longlong>()), &mut out),
            SpecNeed::UnsignedInt => render_one(&spec, PrintfArg::Unsigned(u64::from(ap.next_arg::<c_uint>())), &mut out),
            SpecNeed::UnsignedLong => render_one(&spec, PrintfArg::Unsigned(ap.next_arg::<c_ulong>() as u64), &mut out),
            SpecNeed::UnsignedLongLong => render_one(&spec, PrintfArg::Unsigned(ap.next_arg::<c_ulonglong>()), &mut out),
            SpecNeed::Float => render_one(&spec, PrintfArg::Float(ap.next_arg::<f64>()), &mut out),
            SpecNeed::Ptr => render_one(&spec, PrintfArg::Unsigned(ap.next_arg::<*const c_void>() as usize as u64), &mut out),
            SpecNeed::Char => render_one(&spec, PrintfArg::Char((ap.next_arg::<c_int>() & 0xFF) as u8), &mut out),
            SpecNeed::Str => {
                let sp = ap.next_arg::<*const c_char>();
                if sp.is_null() {
                    render_one(&spec, PrintfArg::Str(None), &mut out);
                } else {
                    let max = spec.precision.unwrap_or(usize::MAX);
                    let len = crate::string_c::strnlen(sp, max);
                    let sl = core::slice::from_raw_parts(sp as *const u8, len);
                    render_one(&spec, PrintfArg::Str(Some(sl)), &mut out);
                }
            }
        }
        i = spec.end_idx;
    }
    out
}

#[no_mangle]
pub unsafe extern "C" fn vsnprintf(dst: *mut c_char, size: usize, format: *const c_char, ap: VaList<'_>) -> c_int {
    let rendered = format_valist(format, ap);
    if !dst.is_null() && size > 0 {
        let copy_len = rendered.len().min(size - 1);
        if copy_len > 0 {
            ptr::copy_nonoverlapping(rendered.as_ptr() as *const c_char, dst, copy_len);
        }
        *dst.add(copy_len) = 0;
    }
    rendered.len() as c_int
}

#[no_mangle]
pub unsafe extern "C" fn vsprintf(dst: *mut c_char, format: *const c_char, ap: VaList<'_>) -> c_int {
    vsnprintf(dst, usize::MAX / 2, format, ap)
}

#[no_mangle]
pub unsafe extern "C" fn snprintf(dst: *mut c_char, size: usize, format: *const c_char, args: ...) -> c_int {
    vsnprintf(dst, size, format, args)
}

#[no_mangle]
pub unsafe extern "C" fn sprintf(dst: *mut c_char, format: *const c_char, args: ...) -> c_int {
    vsprintf(dst, format, args)
}

#[no_mangle]
pub unsafe extern "C" fn vfprintf(stream: *mut CFile, format: *const c_char, ap: VaList<'_>) -> c_int {
    init_lazy();
    if stream.is_null() {
        set_errno(EBADF);
        return -1;
    }
    let rendered = format_valist(format, ap);
    if (*stream).inner.lock().write_bytes(&rendered) == rendered.len() {
        rendered.len() as c_int
    } else {
        set_errno(EIO);
        -1
    }
}

#[no_mangle]
pub unsafe extern "C" fn vprintf(format: *const c_char, ap: VaList<'_>) -> c_int {
    init_lazy();
    vfprintf(stdout, format, ap)
}

#[no_mangle]
pub unsafe extern "C" fn fprintf(stream: *mut CFile, format: *const c_char, args: ...) -> c_int {
    vfprintf(stream, format, args)
}

#[no_mangle]
pub unsafe extern "C" fn printf(format: *const c_char, args: ...) -> c_int {
    init_lazy();
    vfprintf(stdout, format, args)
}

#[no_mangle]
pub unsafe extern "C" fn dprintf(fd: c_int, format: *const c_char, args: ...) -> c_int {
    let rendered = format_valist(format, args);
    let mut off = 0usize;
    while off < rendered.len() {
        let n = write(fd, rendered[off..].as_ptr() as *const c_void, rendered.len() - off);
        if n <= 0 {
            return -1;
        }
        off += n as usize;
    }
    rendered.len() as c_int
}

#[no_mangle]
pub unsafe extern "C" fn vasprintf(strp: *mut *mut c_char, format: *const c_char, ap: VaList<'_>) -> c_int {
    if strp.is_null() {
        return -1;
    }
    let rendered = format_valist(format, ap);
    let out = malloc(rendered.len() + 1) as *mut c_char;
    if out.is_null() {
        set_errno(ENOMEM);
        return -1;
    }
    ptr::copy_nonoverlapping(rendered.as_ptr() as *const c_char, out, rendered.len());
    *out.add(rendered.len()) = 0;
    *strp = out;
    rendered.len() as c_int
}

#[no_mangle]
pub unsafe extern "C" fn asprintf(strp: *mut *mut c_char, format: *const c_char, args: ...) -> c_int {
    vasprintf(strp, format, args)
}

#[no_mangle]
pub unsafe extern "C" fn sscanf(input: *const c_char, format: *const c_char, mut ap: ...) -> c_int {
    if input.is_null() || format.is_null() {
        return EOF;
    }
    let mut sp = input as *const u8;
    let mut fp = format as *const u8;
    let mut matched = 0;

    while *fp != 0 {
        if (*fp).is_ascii_whitespace() {
            while (*fp).is_ascii_whitespace() {
                fp = fp.add(1);
            }
            while (*sp).is_ascii_whitespace() {
                sp = sp.add(1);
            }
            continue;
        }
        if *fp != b'%' {
            if *sp != *fp {
                break;
            }
            sp = sp.add(1);
            fp = fp.add(1);
            continue;
        }
        fp = fp.add(1);
        if *fp == b'%' {
            if *sp != b'%' {
                break;
            }
            sp = sp.add(1);
            fp = fp.add(1);
            continue;
        }
        let mut is_long = false;
        if *fp == b'l' {
            is_long = true;
            fp = fp.add(1);
            if *fp == b'l' {
                fp = fp.add(1);
            }
        }
        match *fp {
            b'd' | b'i' => {
                while (*sp).is_ascii_whitespace() {
                    sp = sp.add(1);
                }
                let mut end: *mut c_char = ptr::null_mut();
                let base = if *fp == b'i' { 0 } else { 10 };
                let v = crate::stdlib_c::strtoll(sp as *const c_char, &mut end, base);
                if end as *const u8 == sp {
                    break;
                }
                sp = end as *const u8;
                if is_long {
                    *(ap.next_arg::<*mut i64>()) = v;
                } else {
                    *(ap.next_arg::<*mut c_int>()) = v as c_int;
                }
                matched += 1;
            }
            b'u' | b'x' | b'X' => {
                while (*sp).is_ascii_whitespace() {
                    sp = sp.add(1);
                }
                let mut end: *mut c_char = ptr::null_mut();
                let base = if *fp == b'u' { 10 } else { 16 };
                let v = crate::stdlib_c::strtoull(sp as *const c_char, &mut end, base);
                if end as *const u8 == sp {
                    break;
                }
                sp = end as *const u8;
                if is_long {
                    *(ap.next_arg::<*mut u64>()) = v;
                } else {
                    *(ap.next_arg::<*mut c_uint>()) = v as c_uint;
                }
                matched += 1;
            }
            b's' => {
                while (*sp).is_ascii_whitespace() {
                    sp = sp.add(1);
                }
                if *sp == 0 {
                    break;
                }
                let out = ap.next_arg::<*mut u8>();
                let mut k = 0usize;
                while *sp != 0 && !(*sp).is_ascii_whitespace() {
                    *out.add(k) = *sp;
                    k += 1;
                    sp = sp.add(1);
                }
                *out.add(k) = 0;
                matched += 1;
            }
            b'c' => {
                if *sp == 0 {
                    break;
                }
                *(ap.next_arg::<*mut u8>()) = *sp;
                sp = sp.add(1);
                matched += 1;
            }
            _ => break,
        }
        fp = fp.add(1);
    }
    matched
}
