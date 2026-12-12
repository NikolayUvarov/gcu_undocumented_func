#![cfg_attr(target_os = "none", no_std)]
#![allow(non_snake_case, non_camel_case_types)]
//! First-party `#![no_std]` + `alloc` Rust embedded SQL engine exporting the standard SQLite 3 C ABI
//! (`ports/sqlite/`, `libsqlite3.a`, `<sqlite3.h>`) for MIND Core ports (`650-DEV-0009`).
//!
//! Safety architecture:
//! - SQL tokenization/parsing (`sql.rs`) and relational query execution + CRC-32 rollback-journaled persistence
//!   (`engine.rs`) are `#![forbid(unsafe_code)]`.
//! - This FFI module bridges C `<sqlite3.h>` handles (`sqlite3*`, `sqlite3_stmt*`, `sqlite3_exec`, parameter
//!   bindings, and column accessors) over `libmind_posix.a`'s unified heap and POSIX file descriptors.

extern crate alloc;

pub mod engine;
pub mod sql;

use alloc::boxed::Box;
use alloc::format;
use alloc::string::String;
use alloc::vec;
use alloc::vec::Vec;
use core::ffi::{c_char, c_double, c_int, c_uint, c_void};
use core::ptr;
use engine::{
    Database, DbError, QueryResult, StorageOps, Value, SQLITE_CANTOPEN, SQLITE_CONSTRAINT, SQLITE_CORRUPT,
    SQLITE_DONE, SQLITE_ERROR, SQLITE_IOERR, SQLITE_MISUSE, SQLITE_NULL, SQLITE_OK, SQLITE_RANGE, SQLITE_READONLY,
    SQLITE_ROW,
};
use sql::{parse_first_statement, Stmt};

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
    fn realloc(ptr: *mut c_void, size: usize) -> *mut c_void;
    fn free(ptr: *mut c_void);
}

pub const SQLITE_ABORT: c_int = 4;
pub const SQLITE_BUSY: c_int = 5;
pub const SQLITE_NOMEM: c_int = 7;

pub const SQLITE_OPEN_READONLY: c_int = 0x0000_0001;
pub const SQLITE_OPEN_READWRITE: c_int = 0x0000_0002;
pub const SQLITE_OPEN_CREATE: c_int = 0x0000_0004;
pub const SQLITE_OPEN_MEMORY: c_int = 0x0000_0080;

const VERSION_CSTR: &[u8] = b"3.46.1\0";
const SOURCE_ID_CSTR: &[u8] = b"2026-12-12 00:00:00 MIND-Core-ports-sqlite-3.46.1\0";
const VERSION_NUMBER: c_int = 3_046_001;
const OOM_MSG_CSTR: &[u8] = b"out of memory\0";
const MISUSE_MSG_CSTR: &[u8] = b"bad parameter or other API misuse\0";

pub type Sqlite3Callback = Option<
    unsafe extern "C" fn(arg: *mut c_void, ncol: c_int, values: *mut *mut c_char, names: *mut *mut c_char) -> c_int,
>;

#[derive(Clone, Copy, Default)]
pub struct PosixStorage;

#[cfg(target_os = "none")]
impl StorageOps for PosixStorage {
    fn read_all(&self, path: &str) -> Result<Option<Vec<u8>>, String> {
        const O_RDONLY: c_int = 0x0000;
        const ENOENT: c_int = 2;

        extern "C" {
            fn open(pathname: *const c_char, flags: c_int, ...) -> c_int;
            fn read(fd: c_int, buf: *mut c_void, count: usize) -> isize;
            fn close(fd: c_int) -> c_int;
            fn __mind_errno_location() -> *mut c_int;
        }

        let mut cpath = Vec::with_capacity(path.len() + 1);
        cpath.extend_from_slice(path.as_bytes());
        cpath.push(0);

        let fd = unsafe { open(cpath.as_ptr() as *const c_char, O_RDONLY, 0u32) };
        if fd < 0 {
            let err = unsafe { *__mind_errno_location() };
            if err == ENOENT {
                return Ok(None);
            }
            return Err(format!("open('{}') failed (errno {})", path, err));
        }

        let mut out = Vec::new();
        let mut chunk = [0u8; 4096];
        loop {
            let n = unsafe { read(fd, chunk.as_mut_ptr() as *mut c_void, chunk.len()) };
            if n < 0 {
                let err = unsafe { *__mind_errno_location() };
                unsafe {
                    close(fd);
                }
                return Err(format!("read('{}') failed (errno {})", path, err));
            }
            if n == 0 {
                break;
            }
            out.extend_from_slice(&chunk[..n as usize]);
        }
        unsafe {
            close(fd);
        }
        Ok(Some(out))
    }

    fn write_all(&self, path: &str, data: &[u8]) -> Result<(), String> {
        const O_WRONLY: c_int = 0x0001;
        const O_CREAT: c_int = 0x0040;
        const O_TRUNC: c_int = 0x0200;

        extern "C" {
            fn open(pathname: *const c_char, flags: c_int, ...) -> c_int;
            fn write(fd: c_int, buf: *const c_void, count: usize) -> isize;
            fn fsync(fd: c_int) -> c_int;
            fn close(fd: c_int) -> c_int;
            fn __mind_errno_location() -> *mut c_int;
        }

        let mut cpath = Vec::with_capacity(path.len() + 1);
        cpath.extend_from_slice(path.as_bytes());
        cpath.push(0);

        let fd = unsafe { open(cpath.as_ptr() as *const c_char, O_WRONLY | O_CREAT | O_TRUNC, 0o666u32) };
        if fd < 0 {
            let err = unsafe { *__mind_errno_location() };
            return Err(format!("open('{}') for write failed (errno {})", path, err));
        }

        let mut off = 0usize;
        while off < data.len() {
            let n = unsafe { write(fd, data[off..].as_ptr() as *const c_void, data.len() - off) };
            if n <= 0 {
                let err = unsafe { *__mind_errno_location() };
                unsafe {
                    close(fd);
                }
                return Err(format!("write('{}') failed (errno {})", path, err));
            }
            off += n as usize;
        }

        unsafe {
            let _ = fsync(fd);
            close(fd);
        }
        Ok(())
    }

    fn remove(&self, path: &str) {
        extern "C" {
            fn unlink(pathname: *const c_char) -> c_int;
        }
        let mut cpath = Vec::with_capacity(path.len() + 1);
        cpath.extend_from_slice(path.as_bytes());
        cpath.push(0);
        unsafe {
            let _ = unlink(cpath.as_ptr() as *const c_char);
        }
    }
}

#[cfg(not(target_os = "none"))]
impl StorageOps for PosixStorage {
    fn read_all(&self, path: &str) -> Result<Option<Vec<u8>>, String> {
        match std::fs::read(path) {
            Ok(bytes) => Ok(Some(bytes)),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
            Err(e) => Err(format!("read('{}') failed: {}", path, e)),
        }
    }

    fn write_all(&self, path: &str, data: &[u8]) -> Result<(), String> {
        std::fs::write(path, data).map_err(|e| format!("write('{}') failed: {}", path, e))
    }

    fn remove(&self, path: &str) {
        let _ = std::fs::remove_file(path);
    }
}

fn make_cstr_bytes(s: &str) -> Vec<u8> {
    let mut out = Vec::with_capacity(s.len() + 1);
    for &b in s.as_bytes() {
        out.push(if b == 0 { b'?' } else { b });
    }
    out.push(0);
    out
}

unsafe fn cstr_to_str<'a>(ptr: *const c_char) -> Option<&'a str> {
    if ptr.is_null() {
        return None;
    }
    let mut len = 0usize;
    while *ptr.add(len) != 0 {
        len += 1;
    }
    let bytes = core::slice::from_raw_parts(ptr as *const u8, len);
    core::str::from_utf8(bytes).ok()
}

pub struct sqlite3 {
    db: Database<PosixStorage>,
    errmsg_cstr: Vec<u8>,
    busy_ms: c_int,
    open_stmts: usize,
    closing: bool,
    unusable: bool,
}

impl sqlite3 {
    fn new(db: Database<PosixStorage>) -> Self {
        let errmsg_cstr = make_cstr_bytes(&db.last_errmsg);
        Self {
            db,
            errmsg_cstr,
            busy_ms: 0,
            open_stmts: 0,
            closing: false,
            unusable: false,
        }
    }

    fn set_error(&mut self, code: c_int, msg: impl Into<String>) -> c_int {
        let err = DbError::new(code, msg);
        self.db.record_error(&err);
        self.errmsg_cstr = make_cstr_bytes(&self.db.last_errmsg);
        code
    }

    fn clear_error(&mut self) {
        self.db.clear_error();
        self.errmsg_cstr = make_cstr_bytes(&self.db.last_errmsg);
    }
}

struct CachedCell {
    /// Raw bytes length (excluding any trailing NUL added for `sqlite3_column_text`).
    byte_len: usize,
    /// Backing buffer with a trailing NUL appended so `buf.as_ptr()` is valid for both `blob` and `text`.
    buf_with_nul: Vec<u8>,
}

pub struct sqlite3_stmt {
    db: *mut sqlite3,
    sql_cstr: Vec<u8>,
    stmt: Option<Stmt>,
    param_names_cstr: Vec<Option<Vec<u8>>>,
    bindings: Vec<Value>,
    col_names_cstr: Vec<Vec<u8>>,
    result: Option<QueryResult>,
    row_idx: usize,
    has_row: bool,
    done: bool,
    cell_cache: Vec<Option<CachedCell>>,
}

impl sqlite3_stmt {
    fn current_cell(&self, col: c_int) -> Option<&Value> {
        if !self.has_row || col < 0 {
            return None;
        }
        let res = self.result.as_ref()?;
        let row = res.rows.get(self.row_idx)?;
        row.get(col as usize)
    }

    fn ensure_cached_cell(&mut self, col: usize) -> Option<&CachedCell> {
        if !self.has_row {
            return None;
        }
        let res = self.result.as_ref()?;
        let row = res.rows.get(self.row_idx)?;
        let val = row.get(col)?;
        if matches!(val, Value::Null) {
            return None;
        }
        if col >= self.cell_cache.len() {
            self.cell_cache.resize_with(col + 1, || None);
        }
        if self.cell_cache[col].is_none() {
            let raw: Vec<u8> = match val {
                Value::Null => return None,
                Value::Blob(b) => b.clone(),
                Value::Text(s) => s.as_bytes().to_vec(),
                other => other.to_text_string().into_bytes(),
            };
            let byte_len = raw.len();
            let mut buf_with_nul = Vec::with_capacity(byte_len + 1);
            buf_with_nul.extend_from_slice(&raw);
            buf_with_nul.push(0);
            self.cell_cache[col] = Some(CachedCell { byte_len, buf_with_nul });
        }
        self.cell_cache[col].as_ref()
    }
}

#[no_mangle]
pub extern "C" fn sqlite3_libversion() -> *const c_char {
    VERSION_CSTR.as_ptr() as *const c_char
}

#[no_mangle]
pub extern "C" fn sqlite3_sourceid() -> *const c_char {
    SOURCE_ID_CSTR.as_ptr() as *const c_char
}

#[no_mangle]
pub extern "C" fn sqlite3_libversion_number() -> c_int {
    VERSION_NUMBER
}

#[no_mangle]
pub extern "C" fn sqlite3_threadsafe() -> c_int {
    0
}

#[no_mangle]
pub extern "C" fn sqlite3_initialize() -> c_int {
    SQLITE_OK
}

#[no_mangle]
pub extern "C" fn sqlite3_shutdown() -> c_int {
    SQLITE_OK
}

#[no_mangle]
pub unsafe extern "C" fn sqlite3_malloc(n: c_int) -> *mut c_void {
    if n <= 0 {
        return ptr::null_mut();
    }
    malloc(n as usize)
}

#[no_mangle]
pub unsafe extern "C" fn sqlite3_malloc64(n: u64) -> *mut c_void {
    if n == 0 || n > (usize::MAX as u64) {
        return ptr::null_mut();
    }
    malloc(n as usize)
}

#[no_mangle]
pub unsafe extern "C" fn sqlite3_realloc(p: *mut c_void, n: c_int) -> *mut c_void {
    if n <= 0 {
        if !p.is_null() {
            free(p);
        }
        return ptr::null_mut();
    }
    if p.is_null() {
        malloc(n as usize)
    } else {
        realloc(p, n as usize)
    }
}

#[no_mangle]
pub unsafe extern "C" fn sqlite3_free(p: *mut c_void) {
    if !p.is_null() {
        free(p);
    }
}

#[no_mangle]
pub unsafe extern "C" fn sqlite3_open(filename: *const c_char, ppDb: *mut *mut sqlite3) -> c_int {
    sqlite3_open_v2(filename, ppDb, SQLITE_OPEN_READWRITE | SQLITE_OPEN_CREATE, ptr::null())
}

#[no_mangle]
pub unsafe extern "C" fn sqlite3_open_v2(
    filename: *const c_char,
    ppDb: *mut *mut sqlite3,
    flags: c_int,
    _zVfs: *const c_char,
) -> c_int {
    if ppDb.is_null() {
        return SQLITE_MISUSE;
    }
    *ppDb = ptr::null_mut();

    let readonly = (flags & SQLITE_OPEN_READONLY) != 0;
    let readwrite = (flags & SQLITE_OPEN_READWRITE) != 0;
    if readonly == readwrite {
        return SQLITE_MISUSE;
    }
    let allow_create = !readonly && (flags & SQLITE_OPEN_CREATE) != 0;

    let path_str = if filename.is_null() || (flags & SQLITE_OPEN_MEMORY) != 0 {
        ":memory:"
    } else {
        match cstr_to_str(filename) {
            Some(s) => s,
            None => return SQLITE_CANTOPEN,
        }
    };

    match Database::open(PosixStorage, path_str, readonly, allow_create) {
        Ok(db) => {
            let handle = Box::new(sqlite3::new(db));
            *ppDb = Box::into_raw(handle);
            SQLITE_OK
        }
        Err(err) => {
            // Mirror SQLite 3's contract: return an errored handle in `*ppDb` so `sqlite3_errmsg(db)` works
            // before the caller closes it with `sqlite3_close(db)`.
            if let Ok(fallback) = Database::open(PosixStorage, ":memory:", true, false) {
                let mut handle = Box::new(sqlite3::new(fallback));
                handle.unusable = true;
                handle.set_error(err.code, err.msg);
                *ppDb = Box::into_raw(handle);
            }
            err.code
        }
    }
}

#[no_mangle]
pub unsafe extern "C" fn sqlite3_close(db: *mut sqlite3) -> c_int {
    if db.is_null() {
        return SQLITE_OK;
    }
    let handle = &mut *db;
    if handle.open_stmts > 0 {
        return handle.set_error(SQLITE_BUSY, "unable to close due to unfinalized statements");
    }
    drop(Box::from_raw(db));
    SQLITE_OK
}

#[no_mangle]
pub unsafe extern "C" fn sqlite3_close_v2(db: *mut sqlite3) -> c_int {
    if db.is_null() {
        return SQLITE_OK;
    }
    let handle = &mut *db;
    if handle.open_stmts == 0 {
        drop(Box::from_raw(db));
    } else {
        handle.closing = true;
    }
    SQLITE_OK
}

#[no_mangle]
pub unsafe extern "C" fn sqlite3_errcode(db: *mut sqlite3) -> c_int {
    if db.is_null() {
        return SQLITE_NOMEM;
    }
    (*db).db.last_errcode
}

#[no_mangle]
pub unsafe extern "C" fn sqlite3_extended_errcode(db: *mut sqlite3) -> c_int {
    sqlite3_errcode(db)
}

#[no_mangle]
pub unsafe extern "C" fn sqlite3_errmsg(db: *mut sqlite3) -> *const c_char {
    if db.is_null() {
        return OOM_MSG_CSTR.as_ptr() as *const c_char;
    }
    (*db).errmsg_cstr.as_ptr() as *const c_char
}

#[no_mangle]
pub extern "C" fn sqlite3_errstr(rc: c_int) -> *const c_char {
    let bytes: &'static [u8] = match rc {
        SQLITE_OK => b"not an error\0",
        SQLITE_ERROR => b"SQL logic error\0",
        SQLITE_ABORT => b"callback requested query abort\0",
        SQLITE_BUSY => b"database is locked\0",
        SQLITE_NOMEM => OOM_MSG_CSTR,
        SQLITE_READONLY => b"attempt to write a readonly database\0",
        SQLITE_IOERR => b"disk I/O error\0",
        SQLITE_CORRUPT => b"database disk image is malformed\0",
        SQLITE_CANTOPEN => b"unable to open database file\0",
        SQLITE_CONSTRAINT => b"constraint failed\0",
        SQLITE_MISUSE => MISUSE_MSG_CSTR,
        SQLITE_RANGE => b"column index out of range\0",
        SQLITE_ROW => b"another row available\0",
        SQLITE_DONE => b"no more rows available\0",
        _ => b"unknown error\0",
    };
    bytes.as_ptr() as *const c_char
}

#[no_mangle]
pub unsafe extern "C" fn sqlite3_busy_timeout(db: *mut sqlite3, ms: c_int) -> c_int {
    if db.is_null() {
        return SQLITE_MISUSE;
    }
    (*db).busy_ms = ms.max(0);
    SQLITE_OK
}

#[no_mangle]
pub unsafe extern "C" fn sqlite3_get_autocommit(db: *mut sqlite3) -> c_int {
    if db.is_null() {
        return 0;
    }
    c_int::from(!(*db).db.in_transaction())
}

#[no_mangle]
pub unsafe extern "C" fn sqlite3_last_insert_rowid(db: *mut sqlite3) -> i64 {
    if db.is_null() {
        return 0;
    }
    (*db).db.last_rowid
}

#[no_mangle]
pub unsafe extern "C" fn sqlite3_changes(db: *mut sqlite3) -> c_int {
    sqlite3_changes64(db) as c_int
}

#[no_mangle]
pub unsafe extern "C" fn sqlite3_changes64(db: *mut sqlite3) -> i64 {
    if db.is_null() {
        return 0;
    }
    (*db).db.last_changes
}

#[no_mangle]
pub unsafe extern "C" fn sqlite3_total_changes(db: *mut sqlite3) -> c_int {
    sqlite3_total_changes64(db) as c_int
}

#[no_mangle]
pub unsafe extern "C" fn sqlite3_total_changes64(db: *mut sqlite3) -> i64 {
    if db.is_null() {
        return 0;
    }
    (*db).db.total_changes
}

#[no_mangle]
pub unsafe extern "C" fn sqlite3_prepare(
    db: *mut sqlite3,
    zSql: *const c_char,
    nByte: c_int,
    ppStmt: *mut *mut sqlite3_stmt,
    pzTail: *mut *const c_char,
) -> c_int {
    sqlite3_prepare_v3(db, zSql, nByte, 0, ppStmt, pzTail)
}

#[no_mangle]
pub unsafe extern "C" fn sqlite3_prepare_v2(
    db: *mut sqlite3,
    zSql: *const c_char,
    nByte: c_int,
    ppStmt: *mut *mut sqlite3_stmt,
    pzTail: *mut *const c_char,
) -> c_int {
    sqlite3_prepare_v3(db, zSql, nByte, 0, ppStmt, pzTail)
}

#[no_mangle]
pub unsafe extern "C" fn sqlite3_prepare_v3(
    db: *mut sqlite3,
    zSql: *const c_char,
    nByte: c_int,
    _prepFlags: c_uint,
    ppStmt: *mut *mut sqlite3_stmt,
    pzTail: *mut *const c_char,
) -> c_int {
    if !ppStmt.is_null() {
        *ppStmt = ptr::null_mut();
    }
    if !pzTail.is_null() {
        *pzTail = zSql;
    }
    if db.is_null() || ppStmt.is_null() {
        return SQLITE_MISUSE;
    }
    let handle = &mut *db;
    if handle.unusable {
        return handle.db.last_errcode;
    }
    if zSql.is_null() {
        return handle.set_error(SQLITE_MISUSE, "NULL SQL pointer passed to sqlite3_prepare");
    }

    let sql_bytes: &[u8] = if nByte < 0 {
        let mut len = 0usize;
        while *zSql.add(len) != 0 {
            len += 1;
        }
        core::slice::from_raw_parts(zSql as *const u8, len)
    } else {
        let max_len = nByte as usize;
        let raw = core::slice::from_raw_parts(zSql as *const u8, max_len);
        let len = raw.iter().position(|&b| b == 0).unwrap_or(max_len);
        &raw[..len]
    };

    let Ok(sql_str) = core::str::from_utf8(sql_bytes) else {
        return handle.set_error(SQLITE_ERROR, "invalid UTF-8 in SQL text");
    };

    let parsed = match parse_first_statement(sql_str) {
        Ok(p) => p,
        Err(msg) => return handle.set_error(SQLITE_ERROR, msg),
    };

    if !pzTail.is_null() {
        *pzTail = zSql.add(parsed.next_offset);
    }

    handle.clear_error();

    let Some(ast) = parsed.stmt else {
        // Comment-only or whitespace-only SQL sets `*ppStmt = NULL` and returns `SQLITE_OK`.
        return SQLITE_OK;
    };

    let used_slice = &sql_str[..parsed.next_offset];
    let param_count = parsed.param_names.len();
    let param_names_cstr = parsed
        .param_names
        .into_iter()
        .map(|opt| opt.map(|name| make_cstr_bytes(&name)))
        .collect();

    let stmt_box = Box::new(sqlite3_stmt {
        db,
        sql_cstr: make_cstr_bytes(used_slice.trim()),
        stmt: Some(ast),
        param_names_cstr,
        bindings: vec![Value::Null; param_count],
        col_names_cstr: Vec::new(),
        result: None,
        row_idx: 0,
        has_row: false,
        done: false,
        cell_cache: Vec::new(),
    });

    handle.open_stmts += 1;
    *ppStmt = Box::into_raw(stmt_box);
    SQLITE_OK
}

#[no_mangle]
pub unsafe extern "C" fn sqlite3_sql(pStmt: *mut sqlite3_stmt) -> *const c_char {
    if pStmt.is_null() {
        return ptr::null();
    }
    (*pStmt).sql_cstr.as_ptr() as *const c_char
}

#[no_mangle]
pub unsafe extern "C" fn sqlite3_db_handle(pStmt: *mut sqlite3_stmt) -> *mut sqlite3 {
    if pStmt.is_null() {
        return ptr::null_mut();
    }
    (*pStmt).db
}

#[no_mangle]
pub unsafe extern "C" fn sqlite3_step(pStmt: *mut sqlite3_stmt) -> c_int {
    if pStmt.is_null() {
        return SQLITE_MISUSE;
    }
    let st = &mut *pStmt;
    let handle = &mut *st.db;

    if st.done {
        // Stepping again after `SQLITE_DONE` without `sqlite3_reset` implicitly restarts in `prepare_v2/v3`.
        st.result = None;
        st.row_idx = 0;
        st.has_row = false;
        st.done = false;
        st.cell_cache.clear();
    }

    if st.result.is_some() {
        st.cell_cache.clear();
        if st.has_row {
            st.row_idx += 1;
        }
        let total_rows = st.result.as_ref().map_or(0, |r| r.rows.len());
        if st.row_idx < total_rows {
            st.has_row = true;
            handle.clear_error();
            return SQLITE_ROW;
        }
        st.has_row = false;
        st.done = true;
        handle.clear_error();
        return SQLITE_DONE;
    }

    let Some(ref ast) = st.stmt else {
        st.done = true;
        return SQLITE_DONE;
    };

    match handle.db.execute_stmt(ast, &st.bindings) {
        Ok(Some(res)) => {
            st.col_names_cstr = res.columns.iter().map(|c| make_cstr_bytes(c)).collect();
            let has_first = !res.rows.is_empty();
            st.result = Some(res);
            st.row_idx = 0;
            st.cell_cache.clear();
            handle.clear_error();
            if has_first {
                st.has_row = true;
                st.done = false;
                SQLITE_ROW
            } else {
                st.has_row = false;
                st.done = true;
                SQLITE_DONE
            }
        }
        Ok(None) => {
            st.col_names_cstr.clear();
            st.result = None;
            st.has_row = false;
            st.done = true;
            st.cell_cache.clear();
            handle.clear_error();
            SQLITE_DONE
        }
        Err(err) => {
            st.has_row = false;
            st.done = true;
            st.cell_cache.clear();
            handle.set_error(err.code, err.msg)
        }
    }
}

#[no_mangle]
pub unsafe extern "C" fn sqlite3_reset(pStmt: *mut sqlite3_stmt) -> c_int {
    if pStmt.is_null() {
        return SQLITE_OK;
    }
    let st = &mut *pStmt;
    st.result = None;
    st.row_idx = 0;
    st.has_row = false;
    st.done = false;
    st.cell_cache.clear();
    SQLITE_OK
}

#[no_mangle]
pub unsafe extern "C" fn sqlite3_clear_bindings(pStmt: *mut sqlite3_stmt) -> c_int {
    if pStmt.is_null() {
        return SQLITE_MISUSE;
    }
    let st = &mut *pStmt;
    for slot in &mut st.bindings {
        *slot = Value::Null;
    }
    SQLITE_OK
}

#[no_mangle]
pub unsafe extern "C" fn sqlite3_finalize(pStmt: *mut sqlite3_stmt) -> c_int {
    if pStmt.is_null() {
        return SQLITE_OK;
    }
    let db_ptr = (*pStmt).db;
    drop(Box::from_raw(pStmt));
    if !db_ptr.is_null() {
        let handle = &mut *db_ptr;
        handle.open_stmts = handle.open_stmts.saturating_sub(1);
        if handle.closing && handle.open_stmts == 0 {
            drop(Box::from_raw(db_ptr));
            return SQLITE_OK;
        }
    }
    SQLITE_OK
}

unsafe fn bind_slot(pStmt: *mut sqlite3_stmt, idx: c_int, value: Value) -> c_int {
    if pStmt.is_null() {
        return SQLITE_MISUSE;
    }
    let st = &mut *pStmt;
    let handle = &mut *st.db;
    if idx < 1 || (idx as usize) > st.bindings.len() {
        return handle.set_error(SQLITE_RANGE, "column/parameter index out of range");
    }
    st.bindings[(idx as usize) - 1] = value;
    handle.clear_error();
    SQLITE_OK
}

unsafe fn run_custom_dtor(ptr: *const c_void, dtor_raw: usize) {
    // `SQLITE_STATIC` = 0, `SQLITE_TRANSIENT` = usize::MAX (`(void(*)(void*))-1`).
    if !ptr.is_null() && dtor_raw != 0 && dtor_raw != usize::MAX {
        let f: unsafe extern "C" fn(*mut c_void) = core::mem::transmute(dtor_raw);
        f(ptr as *mut c_void);
    }
}

#[no_mangle]
pub unsafe extern "C" fn sqlite3_bind_null(pStmt: *mut sqlite3_stmt, idx: c_int) -> c_int {
    bind_slot(pStmt, idx, Value::Null)
}

#[no_mangle]
pub unsafe extern "C" fn sqlite3_bind_int(pStmt: *mut sqlite3_stmt, idx: c_int, val: c_int) -> c_int {
    bind_slot(pStmt, idx, Value::Integer(i64::from(val)))
}

#[no_mangle]
pub unsafe extern "C" fn sqlite3_bind_int64(pStmt: *mut sqlite3_stmt, idx: c_int, val: i64) -> c_int {
    bind_slot(pStmt, idx, Value::Integer(val))
}

#[no_mangle]
pub unsafe extern "C" fn sqlite3_bind_double(pStmt: *mut sqlite3_stmt, idx: c_int, val: c_double) -> c_int {
    bind_slot(pStmt, idx, Value::Real(val))
}

#[no_mangle]
pub unsafe extern "C" fn sqlite3_bind_text(
    pStmt: *mut sqlite3_stmt,
    idx: c_int,
    val: *const c_char,
    n: c_int,
    dtor: usize,
) -> c_int {
    if val.is_null() {
        return bind_slot(pStmt, idx, Value::Null);
    }
    let len = if n < 0 {
        let mut l = 0usize;
        while *val.add(l) != 0 {
            l += 1;
        }
        l
    } else {
        n as usize
    };
    let slice = core::slice::from_raw_parts(val as *const u8, len);
    let text = String::from_utf8_lossy(slice).into_owned();
    run_custom_dtor(val as *const c_void, dtor);
    bind_slot(pStmt, idx, Value::Text(text))
}

#[no_mangle]
pub unsafe extern "C" fn sqlite3_bind_blob(
    pStmt: *mut sqlite3_stmt,
    idx: c_int,
    val: *const c_void,
    n: c_int,
    dtor: usize,
) -> c_int {
    if n < 0 {
        run_custom_dtor(val, dtor);
        if pStmt.is_null() {
            return SQLITE_MISUSE;
        }
        return (*(*pStmt).db).set_error(SQLITE_MISUSE, "negative blob length");
    }
    if val.is_null() {
        return bind_slot(pStmt, idx, Value::Null);
    }
    let slice = core::slice::from_raw_parts(val as *const u8, n as usize);
    let vec_bytes = slice.to_vec();
    run_custom_dtor(val, dtor);
    bind_slot(pStmt, idx, Value::Blob(vec_bytes))
}

#[no_mangle]
pub unsafe extern "C" fn sqlite3_bind_parameter_count(pStmt: *mut sqlite3_stmt) -> c_int {
    if pStmt.is_null() {
        return 0;
    }
    (*pStmt).bindings.len() as c_int
}

#[no_mangle]
pub unsafe extern "C" fn sqlite3_bind_parameter_index(pStmt: *mut sqlite3_stmt, zName: *const c_char) -> c_int {
    if pStmt.is_null() || zName.is_null() {
        return 0;
    }
    let Some(want) = cstr_to_str(zName) else {
        return 0;
    };
    let st = &*pStmt;
    for (i, opt) in st.param_names_cstr.iter().enumerate() {
        if let Some(bytes) = opt {
            let candidate = &bytes[..bytes.len().saturating_sub(1)];
            if candidate == want.as_bytes() {
                return (i + 1) as c_int;
            }
        }
    }
    0
}

#[no_mangle]
pub unsafe extern "C" fn sqlite3_bind_parameter_name(pStmt: *mut sqlite3_stmt, idx: c_int) -> *const c_char {
    if pStmt.is_null() || idx < 1 {
        return ptr::null();
    }
    let st = &*pStmt;
    match st.param_names_cstr.get((idx as usize) - 1) {
        Some(Some(bytes)) => bytes.as_ptr() as *const c_char,
        _ => ptr::null(),
    }
}

#[no_mangle]
pub unsafe extern "C" fn sqlite3_column_count(pStmt: *mut sqlite3_stmt) -> c_int {
    if pStmt.is_null() {
        return 0;
    }
    let st = &*pStmt;
    if !st.col_names_cstr.is_empty() {
        return st.col_names_cstr.len() as c_int;
    }
    match &st.stmt {
        Some(Stmt::Select { items, .. }) => items.len() as c_int,
        _ => 0,
    }
}

#[no_mangle]
pub unsafe extern "C" fn sqlite3_data_count(pStmt: *mut sqlite3_stmt) -> c_int {
    if pStmt.is_null() || !(*pStmt).has_row {
        return 0;
    }
    (*pStmt).col_names_cstr.len() as c_int
}

#[no_mangle]
pub unsafe extern "C" fn sqlite3_column_name(pStmt: *mut sqlite3_stmt, iCol: c_int) -> *const c_char {
    if pStmt.is_null() || iCol < 0 {
        return ptr::null();
    }
    let st = &*pStmt;
    match st.col_names_cstr.get(iCol as usize) {
        Some(bytes) => bytes.as_ptr() as *const c_char,
        None => ptr::null(),
    }
}

#[no_mangle]
pub unsafe extern "C" fn sqlite3_column_type(pStmt: *mut sqlite3_stmt, iCol: c_int) -> c_int {
    if pStmt.is_null() {
        return SQLITE_NULL;
    }
    match (*pStmt).current_cell(iCol) {
        Some(v) => v.sqlite_type(),
        None => SQLITE_NULL,
    }
}

#[no_mangle]
pub unsafe extern "C" fn sqlite3_column_int64(pStmt: *mut sqlite3_stmt, iCol: c_int) -> i64 {
    if pStmt.is_null() {
        return 0;
    }
    match (*pStmt).current_cell(iCol) {
        Some(v) => v.as_i64(),
        None => 0,
    }
}

#[no_mangle]
pub unsafe extern "C" fn sqlite3_column_int(pStmt: *mut sqlite3_stmt, iCol: c_int) -> c_int {
    sqlite3_column_int64(pStmt, iCol) as c_int
}

#[no_mangle]
pub unsafe extern "C" fn sqlite3_column_double(pStmt: *mut sqlite3_stmt, iCol: c_int) -> c_double {
    if pStmt.is_null() {
        return 0.0;
    }
    match (*pStmt).current_cell(iCol) {
        Some(v) => v.as_f64(),
        None => 0.0,
    }
}

#[no_mangle]
pub unsafe extern "C" fn sqlite3_column_bytes(pStmt: *mut sqlite3_stmt, iCol: c_int) -> c_int {
    if pStmt.is_null() || iCol < 0 {
        return 0;
    }
    match (*pStmt).ensure_cached_cell(iCol as usize) {
        Some(cell) => cell.byte_len as c_int,
        None => 0,
    }
}

#[no_mangle]
pub unsafe extern "C" fn sqlite3_column_text(pStmt: *mut sqlite3_stmt, iCol: c_int) -> *const u8 {
    if pStmt.is_null() || iCol < 0 {
        return ptr::null();
    }
    match (*pStmt).ensure_cached_cell(iCol as usize) {
        Some(cell) => cell.buf_with_nul.as_ptr(),
        None => ptr::null(),
    }
}

#[no_mangle]
pub unsafe extern "C" fn sqlite3_column_blob(pStmt: *mut sqlite3_stmt, iCol: c_int) -> *const c_void {
    if pStmt.is_null() || iCol < 0 {
        return ptr::null();
    }
    match (*pStmt).ensure_cached_cell(iCol as usize) {
        Some(cell) if cell.byte_len > 0 => cell.buf_with_nul.as_ptr() as *const c_void,
        _ => ptr::null(),
    }
}

unsafe fn write_malloc_errmsg(errmsg: *mut *mut c_char, text: &str) {
    if errmsg.is_null() {
        return;
    }
    let bytes = make_cstr_bytes(text);
    let buf = sqlite3_malloc(bytes.len() as c_int) as *mut u8;
    if !buf.is_null() {
        ptr::copy_nonoverlapping(bytes.as_ptr(), buf, bytes.len());
        *errmsg = buf as *mut c_char;
    }
}

#[no_mangle]
pub unsafe extern "C" fn sqlite3_exec(
    db: *mut sqlite3,
    sql: *const c_char,
    callback: Sqlite3Callback,
    arg: *mut c_void,
    errmsg: *mut *mut c_char,
) -> c_int {
    if !errmsg.is_null() {
        *errmsg = ptr::null_mut();
    }
    if db.is_null() {
        return SQLITE_MISUSE;
    }
    if sql.is_null() {
        return SQLITE_OK;
    }

    let mut cur = sql;
    while *cur != 0 {
        let mut stmt: *mut sqlite3_stmt = ptr::null_mut();
        let mut tail: *const c_char = ptr::null();
        let rc = sqlite3_prepare_v2(db, cur, -1, &mut stmt, &mut tail);
        if rc != SQLITE_OK {
            write_malloc_errmsg(errmsg, &(*db).db.last_errmsg);
            return rc;
        }

        if !stmt.is_null() {
            loop {
                let step_rc = sqlite3_step(stmt);
                if step_rc == SQLITE_ROW {
                    if let Some(cb) = callback {
                        let ncol = sqlite3_column_count(stmt) as usize;
                        let mut col_names_buf: Vec<Vec<u8>> = Vec::with_capacity(ncol);
                        let mut col_vals_buf: Vec<Option<Vec<u8>>> = Vec::with_capacity(ncol);
                        for i in 0..ncol {
                            let cname_ptr = sqlite3_column_name(stmt, i as c_int);
                            let cname = cstr_to_str(cname_ptr).unwrap_or("");
                            col_names_buf.push(make_cstr_bytes(cname));

                            if sqlite3_column_type(stmt, i as c_int) == SQLITE_NULL {
                                col_vals_buf.push(None);
                            } else {
                                let tptr = sqlite3_column_text(stmt, i as c_int);
                                let tlen = sqlite3_column_bytes(stmt, i as c_int).max(0) as usize;
                                let mut v = Vec::with_capacity(tlen + 1);
                                if !tptr.is_null() && tlen > 0 {
                                    v.extend_from_slice(core::slice::from_raw_parts(tptr, tlen));
                                }
                                v.push(0);
                                col_vals_buf.push(Some(v));
                            }
                        }

                        let mut name_ptrs: Vec<*mut c_char> =
                            col_names_buf.iter_mut().map(|b| b.as_mut_ptr() as *mut c_char).collect();
                        let mut val_ptrs: Vec<*mut c_char> = col_vals_buf
                            .iter_mut()
                            .map(|opt| match opt {
                                Some(b) => b.as_mut_ptr() as *mut c_char,
                                None => ptr::null_mut(),
                            })
                            .collect();

                        let cb_rc = cb(arg, ncol as c_int, val_ptrs.as_mut_ptr(), name_ptrs.as_mut_ptr());
                        if cb_rc != 0 {
                            sqlite3_finalize(stmt);
                            let code = (*db).set_error(SQLITE_ABORT, "query aborted");
                            write_malloc_errmsg(errmsg, "query aborted");
                            return code;
                        }
                    }
                } else if step_rc == SQLITE_DONE {
                    break;
                } else {
                    sqlite3_finalize(stmt);
                    write_malloc_errmsg(errmsg, &(*db).db.last_errmsg);
                    return step_rc;
                }
            }
            sqlite3_finalize(stmt);
        }

        if tail.is_null() || tail == cur {
            break;
        }
        cur = tail;
    }

    (*db).clear_error();
    SQLITE_OK
}
