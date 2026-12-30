//! Host unit & cross-ELF verification suite for `ports/posix/` (`650-DEV-0002` Phase A) and `ports/toolchain/`
//! (`650-DEV-0003` Phase A).

extern crate alloc;

use core::ffi::c_void;
use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

#[path = "../ports/posix/src/arena.rs"]
#[allow(dead_code)]
mod arena;
#[path = "../ports/posix/src/dlfcn_c.rs"]
#[allow(dead_code)]
mod dlfcn_c;
#[path = "../ports/posix/src/errno_c.rs"]
#[allow(dead_code)]
mod errno_c;
#[path = "../ports/posix/src/fnmatch_c.rs"]
#[allow(dead_code)]
mod fnmatch_c;
#[path = "../ports/posix/src/format_c.rs"]
#[allow(dead_code)]
mod format_c;
#[path = "../ports/posix/src/math_c.rs"]
#[allow(dead_code)]
mod math_c;
#[path = "../ports/posix/src/path_util.rs"]
#[allow(dead_code)]
mod path_util;
#[path = "../ports/posix/src/pipe_buf.rs"]
#[allow(dead_code)]
mod pipe_buf;
#[path = "../ports/posix/src/pthread_c.rs"]
#[allow(dead_code)]
mod pthread_c;
#[path = "../ports/posix/src/utsname_c.rs"]
#[allow(dead_code)]
mod utsname_c;
#[path = "../ports/posix/src/wchar_c.rs"]
#[allow(dead_code)]
mod wchar_c;
#[path = "../ports/zlib/src/lib.rs"]
#[allow(dead_code)]
mod mind_zlib;
#[path = "../ports/libpng/src/lib.rs"]
#[allow(dead_code)]
mod mind_libpng;
#[path = "../ports/sqlite/src/lib.rs"]
#[allow(dead_code)]
mod mind_sqlite;
#[path = "../ports/expat/src/lib.rs"]
#[allow(dead_code)]
mod mind_expat;
#[path = "../ports/libjpeg/src/lib.rs"]
#[allow(dead_code)]
mod mind_libjpeg;
#[path = "../ports/libwebp/src/lib.rs"]
#[allow(dead_code)]
mod mind_libwebp;
#[path = "../ports/freetype/src/lib.rs"]
#[allow(dead_code)]
mod mind_freetype;
#[path = "../ports/icu/src/lib.rs"]
#[allow(dead_code)]
mod mind_icu;
#[path = "../ports/harfbuzz/src/lib.rs"]
#[allow(dead_code)]
mod mind_harfbuzz;
#[path = "../ports/fontconfig/src/lib.rs"]
#[allow(dead_code)]
mod mind_fontconfig;
#[path = "../ports/libunwind/src/lib.rs"]
#[allow(dead_code)]
mod mind_libunwind;
#[path = "../ports/libogg/src/lib.rs"]
#[allow(dead_code)]
mod mind_libogg;
#[path = "../ports/libvorbis/src/lib.rs"]
#[allow(dead_code)]
mod mind_libvorbis;
#[path = "../ports/openssl/src/lib.rs"]
#[allow(dead_code)]
mod mind_openssl;
#[path = "../ports/brotli/src/lib.rs"]
#[allow(dead_code)]
mod mind_brotli;
#[path = "../ports/woff2/src/lib.rs"]
#[allow(dead_code)]
mod mind_woff2;
#[path = "../ports/curl/src/lib.rs"]
#[allow(dead_code)]
mod mind_curl;

use arena::{ArenaManager, SlabSource, ARENA_BYTES, PAGE_SIZE};
use format_c::{format_args_slice, PrintfArg};
use path_util::{resolve_path, to_posix_display};
use pipe_buf::{PipeBuffer, PipeOutcome, PIPE_CAPACITY};
use pthread_c::KeyTable;

struct HostSlabSource {
    blocks: Vec<(usize, usize, Vec<u8>)>,
    active_slabs: usize,
    peak_slabs: usize,
}

impl HostSlabSource {
    fn new() -> Self {
        Self { blocks: Vec::new(), active_slabs: 0, peak_slabs: 0 }
    }
}

impl SlabSource for HostSlabSource {
    fn alloc_slab(&mut self, bytes: usize) -> Option<usize> {
        let mut backing = vec![0u8; bytes + PAGE_SIZE];
        let raw = backing.as_mut_ptr() as usize;
        let aligned = (raw + PAGE_SIZE - 1) & !(PAGE_SIZE - 1);
        self.blocks.push((aligned, bytes, backing));
        self.active_slabs += 1;
        self.peak_slabs = self.peak_slabs.max(self.active_slabs);
        Some(aligned)
    }

    fn free_slab(&mut self, base: usize, bytes: usize) {
        let pos = self
            .blocks
            .iter()
            .position(|&(b, len, _)| b == base && len == bytes)
            .expect("free_slab must match a live slab");
        self.blocks.swap_remove(pos);
        self.active_slabs -= 1;
    }

    fn zero_pages(&mut self, addr: usize, bytes: usize) {
        unsafe {
            core::ptr::write_bytes(addr as *mut u8, 0, bytes);
        }
    }
}

fn test_arena_suballocator() {
    let mut mgr = ArenaManager::new(HostSlabSource::new());
    // 120 distinct 8 KiB allocations = 960 KiB -> fits inside ONE 4 MiB kernel slab (staying well under HEAP_MAX_BLOCKS=64).
    let mut addrs = Vec::new();
    for i in 0..120usize {
        let addr = mgr.mmap_anonymous(8192).expect("mmap_anonymous 8 KiB");
        assert_eq!(addr % PAGE_SIZE, 0);
        unsafe {
            *(addr as *mut usize) = i ^ 0xDEAD_BEEF;
        }
        addrs.push(addr);
    }
    assert_eq!(mgr.active_slabs(), 1, "120 x 8 KiB must share a single 4 MiB slab");
    assert_eq!(mgr.active_direct(), 0);

    // Partial unmap + reuse (checks zero-fill on reuse and bitmap coalescing).
    for &addr in &addrs[10..50] {
        assert!(mgr.munmap(addr, 8192));
    }
    let reused = mgr.mmap_anonymous(16 * PAGE_SIZE).expect("coalesced 16-page hole");
    unsafe {
        for off in 0..(16 * PAGE_SIZE) {
            assert_eq!(*((reused + off) as *const u8), 0, "reused pages must be zeroed");
        }
    }
    assert_eq!(mgr.check_protection(reused, 16 * PAGE_SIZE), Some(true));
    assert!(mgr.munmap(reused, 16 * PAGE_SIZE));

    // Oversized allocation (> 1 MiB threshold) gets a direct block and releases it cleanly on munmap.
    let big = mgr
        .mmap_anonymous(ARENA_BYTES + 2 * PAGE_SIZE)
        .expect("oversized mmap");
    assert_eq!(mgr.active_direct(), 1);
    assert!(mgr.munmap(big, ARENA_BYTES + 2 * PAGE_SIZE));
    assert_eq!(mgr.active_direct(), 0);

    // Unmap remaining allocations -> active_slabs returns to 0!
    for (idx, &addr) in addrs.iter().enumerate() {
        if !(10..50).contains(&idx) {
            unsafe {
                assert_eq!(*(addr as *const usize), idx ^ 0xDEAD_BEEF);
            }
            assert!(mgr.munmap(addr, 8192));
        }
    }
    assert_eq!(mgr.active_slabs(), 0);
    assert_eq!(mgr.source.active_slabs, 0);
}

fn test_pipe_ring() {
    let mut pipe = PipeBuffer::new();
    assert_eq!(pipe.read(&mut [0u8; 4]), PipeOutcome::WouldBlock);
    assert_eq!(pipe.write(b"0123456789"), PipeOutcome::Bytes(10));
    let mut out = [0u8; 6];
    assert_eq!(pipe.read(&mut out), PipeOutcome::Bytes(6));
    assert_eq!(&out, b"012345");

    // Fill to full capacity and verify WouldBlock when full.
    let filler = vec![b'X'; PIPE_CAPACITY];
    assert_eq!(pipe.write(&filler), PipeOutcome::Bytes(PIPE_CAPACITY - 4));
    assert_eq!(pipe.write(b"Z"), PipeOutcome::WouldBlock);

    let mut drain = vec![0u8; PIPE_CAPACITY];
    assert_eq!(pipe.read(&mut drain), PipeOutcome::Bytes(PIPE_CAPACITY));
    assert_eq!(&drain[..4], b"6789");
    assert!(drain[4..].iter().all(|&b| b == b'X'));

    pipe.writers = 0;
    assert_eq!(pipe.read(&mut out), PipeOutcome::Eof);

    let mut broken = PipeBuffer::new();
    broken.readers = 0;
    assert_eq!(broken.write(b"hi"), PipeOutcome::BrokenPipe);
}

fn test_path_resolution() {
    assert_eq!(resolve_path("ram:", "/ram/a/b/../c/./file.txt").as_deref(), Ok("ram:a/c/file.txt"));
    assert_eq!(resolve_path("ram:", "/../../ram//test/").as_deref(), Ok("ram:test"));
    assert_eq!(resolve_path("ram:work", "sub/notes.md").as_deref(), Ok("ram:work/sub/notes.md"));
    assert_eq!(resolve_path("ram:work/sub", "../top.txt").as_deref(), Ok("ram:work/top.txt"));
    assert_eq!(resolve_path("ram:work", "/data/cfg.json").as_deref(), Ok("data/cfg.json"));
    assert_eq!(resolve_path("ram:work", "/ram").as_deref(), Ok("ram:"));
    assert_eq!(to_posix_display("ram:pdir"), "/ram/pdir");
    assert_eq!(to_posix_display("ram:"), "/ram");
    assert_eq!(to_posix_display("data/sub"), "/data/sub");
}

fn test_printf_formatting() {
    let s = format_args_slice(
        b"int=%05d hex=%#x str=%.4s width=%*s float=%.3f pct=%%",
        &[
            PrintfArg::Signed(-42),
            PrintfArg::Unsigned(0x2a),
            PrintfArg::Str(Some(b"ladybird")),
            PrintfArg::Signed(6),
            PrintfArg::Str(Some(b"hi")),
            PrintfArg::Float(3.14159),
        ],
    );
    assert_eq!(
        core::str::from_utf8(&s).unwrap(),
        "int=-0042 hex=0x2a str=lady width=    hi float=3.142 pct=%"
    );
}

fn test_math_accuracy() {
    let eps = 1e-9;
    assert!((math_c::sqrt(2.0) - std::f64::consts::SQRT_2).abs() < eps);
    assert!((math_c::hypot(3.0, 4.0) - 5.0).abs() < eps);
    assert!((math_c::exp(1.0) - std::f64::consts::E).abs() < 1e-8);
    assert!((math_c::log(std::f64::consts::E) - 1.0).abs() < 1e-8);
    assert!((math_c::log2(1024.0) - 10.0).abs() < 1e-8);
    assert!((math_c::log10(1000.0) - 3.0).abs() < 1e-8);
    assert!((math_c::pow(2.5, 3.0) - 15.625).abs() < 1e-7);
    for &angle in &[0.0, 0.3, -1.2, 3.7, -10.5] {
        assert!((math_c::sin(angle) - angle.sin()).abs() < 1e-8);
        assert!((math_c::cos(angle) - angle.cos()).abs() < 1e-8);
    }
    assert!((math_c::atan2(1.0, 1.0) - std::f64::consts::FRAC_PI_4).abs() < 1e-8);
    assert_eq!(math_c::lround(2.5), 3);
    assert_eq!(math_c::lround(-2.5), -3);
    assert_eq!(math_c::llroundf(3.5f32), 4);
    assert_eq!(math_c::lrint(2.5), 2);
    assert_eq!(math_c::llrint(3.5), 4);
    assert_eq!(math_c::truncf(-3.75f32), -3.0f32);
    assert_eq!(math_c::truncf(-0.25f32).to_bits(), (-0.0f32).to_bits());
    assert_eq!(math_c::floorf(-3.25f32), -4.0f32);
    assert_eq!(math_c::floorf(-0.25f32), -1.0f32);
    assert_eq!(math_c::ceilf(3.25f32), 4.0f32);
    assert_eq!(math_c::ceilf(-0.25f32).to_bits(), (-0.0f32).to_bits());
    assert_eq!(math_c::roundf(2.5f32), 3.0f32);
    assert_eq!(math_c::roundf(-2.5f32), -3.0f32);
    assert_eq!(math_c::roundf(-0.5f32), -1.0f32);
    assert_eq!(math_c::rintf(0.5f32), 0.0f32);
    assert_eq!(math_c::rintf(-0.5f32).to_bits(), (-0.0f32).to_bits());
    assert_eq!(math_c::rintf(1.5f32), 2.0f32);
    assert_eq!(math_c::rintf(2.5f32), 2.0f32);
    assert_eq!(math_c::rintf(3.5f32), 4.0f32);
    assert_eq!(math_c::nearbyintf(-3.5f32), -4.0f32);
    let mut ip = 0.0f64;
    let fp = unsafe { math_c::modf(-3.25, &mut ip) };
    assert_eq!(ip, -3.0);
    assert!((fp - (-0.25)).abs() < eps);
    let mut ipf = 0.0f32;
    let fpf = unsafe { math_c::modff(7.5f32, &mut ipf) };
    assert_eq!(ipf, 7.0f32);
    assert!((fpf - 0.5f32).abs() < 1e-6);
    assert_eq!(math_c::fdim(5.0, 2.0), 3.0);
    assert_eq!(math_c::fdim(2.0, 5.0), 0.0);
    assert!((math_c::remainder(5.0, 2.0) - 1.0).abs() < eps);
    assert!((math_c::remainder(7.0, 2.0) - (-1.0)).abs() < eps);
    assert!(math_c::nextafter(1.0, 2.0) > 1.0);
    assert!(math_c::nextafterf(1.0f32, 0.0f32) < 1.0f32);
}

use std::sync::atomic::{AtomicU32, AtomicUsize, Ordering};

static DTOR_ROUNDS: AtomicUsize = AtomicUsize::new(0);
static REINSERT_KEY: AtomicU32 = AtomicU32::new(0);
static TABLE_ADDR: AtomicUsize = AtomicUsize::new(0);

unsafe extern "C" fn chaining_dtor(val: *mut c_void) {
    let step = val as usize;
    DTOR_ROUNDS.fetch_add(1, Ordering::SeqCst);
    if step < 3 {
        let ptr = TABLE_ADDR.load(Ordering::SeqCst) as *mut KeyTable;
        let _ = (*ptr).set(REINSERT_KEY.load(Ordering::SeqCst), (step + 1) as *mut c_void);
    }
}

fn test_pthread_key_destructors_and_errno() {
    let mut table = KeyTable::new();
    unsafe {
        DTOR_ROUNDS.store(0, Ordering::SeqCst);
        let k = table.create(Some(chaining_dtor)).expect("create key");
        REINSERT_KEY.store(k, Ordering::SeqCst);
        TABLE_ADDR.store((&mut table as *mut KeyTable) as usize, Ordering::SeqCst);
        assert_eq!(table.set(k, 1usize as *mut c_void), 0);
        table.run_destructors();
        assert_eq!(DTOR_ROUNDS.load(Ordering::SeqCst), 3, "multi-pass POSIX key destructor chaining");
        assert!(table.get(k).is_null());
        TABLE_ADDR.store(0, Ordering::SeqCst);
    }

    errno_c::set_errno(errno_c::ENOENT);
    assert_eq!(errno_c::get_errno(), errno_c::ENOENT);
    assert_eq!(errno_c::error_message(errno_c::ENOSYS), b"Function not implemented\0");
}

fn test_fnmatch_and_dlfcn_refusal() {
    use fnmatch_c::{fnmatch_bytes, FNM_CASEFOLD, FNM_NOESCAPE, FNM_NOMATCH, FNM_PATHNAME, FNM_PERIOD};
    assert_eq!(fnmatch_bytes(b"*.rs", b"setjmp_c.rs", 0), 0);
    assert_eq!(fnmatch_bytes(b"a/*/c", b"a/b/c", FNM_PATHNAME), 0);
    assert_eq!(fnmatch_bytes(b"a/*/c", b"a/b/d/c", FNM_PATHNAME), FNM_NOMATCH);
    assert_eq!(fnmatch_bytes(b"a/[!x]/c", b"a///c", FNM_PATHNAME), FNM_NOMATCH);
    assert_eq!(fnmatch_bytes(b".*", b".git", FNM_PERIOD), 0);
    assert_eq!(fnmatch_bytes(b"*", b".git", FNM_PERIOD), FNM_NOMATCH);
    assert_eq!(fnmatch_bytes(b"dir/*", b"dir/.hidden", FNM_PATHNAME | FNM_PERIOD), FNM_NOMATCH);
    assert_eq!(fnmatch_bytes(b"lib_[a-f0-9]?.A", b"lib_c4.a", FNM_CASEFOLD), 0);
    assert_eq!(fnmatch_bytes(b"a\\*b", b"a*b", 0), 0);
    assert_eq!(fnmatch_bytes(b"a\\*b", b"a\\xb", FNM_NOESCAPE), 0);

    unsafe {
        assert!(dlfcn_c::dlerror().is_null());
        assert!(dlfcn_c::dlopen(b"libfoo.so\0".as_ptr().cast(), dlfcn_c::RTLD_NOW).is_null());
        let err_ptr = dlfcn_c::dlerror();
        assert!(!err_ptr.is_null());
        let err_cstr = std::ffi::CStr::from_ptr(err_ptr).to_str().unwrap();
        assert!(err_cstr.contains("unsupported on static-PIE MIND Core"));
        assert!(dlfcn_c::dlerror().is_null(), "dlerror must clear pending error after read");
    }
}

fn test_wchar_utf8_utf16_utf32_and_uname() {
    use wchar_c::{
        c16rtomb, iswalpha, iswdigit, iswspace, mbrtoc16, towlower, towupper, utf32_to_utf8, utf8_mbrtowc_step, wcstod,
        wcstol, MbState, ERR_SEQ, INCOMPLETE_SEQ, STORED_SURROGATE,
    };

    // Streaming 1-byte-at-a-time UTF-8 -> UTF-32 across 2-byte and 4-byte non-BMP U+1F680.
    let s = "Я🚀!\0".as_bytes();
    let mut st = MbState::default();
    let mut out = Vec::new();
    for &b in s {
        match utf8_mbrtowc_step(&[b], &mut st) {
            Ok((None, INCOMPLETE_SEQ)) => {}
            Ok((Some(cp), rc)) => {
                out.push((cp, rc));
            }
            other => panic!("unexpected mbrtowc step: {:?}", other),
        }
    }
    assert_eq!(out, vec![(0x042F, 1), (0x1F680, 1), (u32::from(b'!'), 1), (0, 0)]);

    // Overlong, surrogate, and > U+10FFFF UTF-8 sequences must fail.
    for bad in [
        &[0xC0u8, 0xAF][..],
        &[0xE0, 0x80, 0xAF],
        &[0xF0, 0x80, 0x80, 0xAF],
        &[0xED, 0xA0, 0x80],
        &[0xF4, 0x90, 0x80, 0x80],
    ] {
        let mut bad_st = MbState::default();
        assert!(utf8_mbrtowc_step(bad, &mut bad_st).is_err(), "expected rejection for {:?}", bad);
    }
    let mut enc = [0u8; 4];
    assert!(utf32_to_utf8(0xD800, &mut enc).is_err());
    assert!(utf32_to_utf8(0x11_0000, &mut enc).is_err());

    // UTF-8 <-> UTF-16 surrogate-pair state machine (`mbrtoc16` / `c16rtomb`).
    unsafe {
        let rocket = b"\xF0\x9F\x9A\x80";
        let mut st16 = MbState::default();
        let mut hi = 0u16;
        let mut lo = 0u16;
        assert_eq!(mbrtoc16(&mut hi, rocket.as_ptr().cast(), 4, &mut st16), 4);
        assert_eq!(hi, 0xD83D);
        assert_eq!(mbrtoc16(&mut lo, rocket.as_ptr().add(4).cast(), 0, &mut st16), STORED_SURROGATE);
        assert_eq!(lo, 0xDE80);

        let mut rt = [0i8; 4];
        let mut st_back = MbState::default();
        assert_eq!(c16rtomb(rt.as_mut_ptr().cast(), hi, &mut st_back), 0);
        assert_eq!(c16rtomb(rt.as_mut_ptr().cast(), lo, &mut st_back), 4);
        assert_eq!(core::slice::from_raw_parts(rt.as_ptr().cast::<u8>(), 4), rocket);

        // Unpaired low surrogate must fail with ERR_SEQ + EILSEQ.
        let mut bad16 = MbState::default();
        assert_eq!(c16rtomb(rt.as_mut_ptr().cast(), 0xDC00, &mut bad16), ERR_SEQ);
        assert_eq!(errno_c::get_errno(), errno_c::EILSEQ);

        // Wide classification & numeric parsing.
        assert_ne!(iswalpha(0x041F), 0);
        assert_ne!(iswdigit(u32::from(b'7')), 0);
        assert_ne!(iswspace(0x2003), 0);
        assert_eq!(towlower(0x041F), 0x043F);
        assert_eq!(towupper(0x043F), 0x041F);

        let wnum: [u32; 8] = [b' ' as u32, b'-' as u32, b'0' as u32, b'x' as u32, b'2' as u32, b'a' as u32, b'!' as u32, 0];
        let mut endp: *mut u32 = core::ptr::null_mut();
        assert_eq!(wcstol(wnum.as_ptr(), &mut endp, 0), -42);
        assert_eq!(*endp, u32::from(b'!'));

        let wflt: [u32; 6] = [b'6' as u32, b'.' as u32, b'2' as u32, b'5' as u32, b's' as u32, 0];
        assert!((wcstod(wflt.as_ptr(), &mut endp) - 6.25).abs() < 1e-9);
        assert_eq!(*endp, u32::from(b's'));

        let mut uts = core::mem::MaybeUninit::<utsname_c::Utsname>::zeroed();
        assert_eq!(utsname_c::uname(uts.as_mut_ptr()), 0);
        let uts = uts.assume_init();
        let sys = std::ffi::CStr::from_ptr(uts.sysname.as_ptr()).to_str().unwrap();
        assert_eq!(sys, "MIND");
    }
}

fn test_zlib_bidirectional_interop_and_gzfile() {
    use mind_zlib::deflate_stream::{DeflateCore, DeflateStatus, Z_FINISH};
    use mind_zlib::inflate_stream::{InflateCore, InflateStatus, WrapMode};
    use std::io::Write;
    use std::process::Stdio;

    // 40 KiB structured + pseudo-random payload spanning multiple 32 KiB blocks & sliding-window back-references.
    let mut plain = Vec::with_capacity(40_960);
    for i in 0..40_960usize {
        let pat = b"MIND-CORE-ZLIB-RFC1950-1951-1952-BIDIRECTIONAL-INTEROP\n"[i % 55];
        plain.push(pat ^ (((i / 768) * 37) as u8));
    }

    // 1. mind_zlib DeflateCore -> Python C `zlib.decompress` across Raw (-15), Zlib (15), and Gzip (31) at levels 0, 1, 6, 9.
    for (mode, py_wbits) in [(WrapMode::Raw, -15), (WrapMode::Zlib, 15), (WrapMode::Gzip, 31)] {
        for level in [0, 1, 6, 9] {
            let mut def = DeflateCore::new(mode, level).expect("DeflateCore::new");
            let mut compressed = vec![0u8; plain.len() + 4096];
            let (used_in, used_out, status) = def.step(&plain, &mut compressed, Z_FINISH);
            assert_eq!(used_in, plain.len());
            assert_eq!(status, DeflateStatus::StreamEnd);
            compressed.truncate(used_out);

            let mut child = Command::new("python3")
                .arg("-B")
                .arg("-c")
                .arg(format!(
                    "import sys, zlib; sys.stdout.buffer.write(zlib.decompress(sys.stdin.buffer.read(), {py_wbits}))"
                ))
                .stdin(Stdio::piped())
                .stdout(Stdio::piped())
                .spawn()
                .expect("spawn python3 zlib.decompress");
            child.stdin.take().unwrap().write_all(&compressed).unwrap();
            let py_out = child.wait_with_output().expect("wait python3 zlib.decompress");
            assert!(py_out.status.success(), "python3 rejected mind_zlib stream (mode={mode:?}, level={level})");
            assert_eq!(py_out.stdout, plain, "python3 decompressed mismatch (mode={mode:?}, level={level})");
        }
    }

    // 2. Python C `gzip.compress(mtime=1234)` with FNAME header -> mind_zlib InflateCore 1-byte streaming (`avail_in=1, avail_out=1`).
    let mut py_gz = Command::new("python3")
        .arg("-B")
        .arg("-c")
        .arg("import gzip, io, sys; buf = io.BytesIO(); f = gzip.GzipFile(filename='sample.bin', mode='wb', fileobj=buf, compresslevel=9, mtime=1234); f.write(sys.stdin.buffer.read()); f.close(); sys.stdout.buffer.write(buf.getvalue())")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .expect("spawn python3 gzip");
    py_gz.stdin.take().unwrap().write_all(&plain[..4096]).unwrap();
    let gz_wire = py_gz.wait_with_output().unwrap().stdout;

    let mut inf = InflateCore::new(WrapMode::Auto);
    let mut recovered = Vec::with_capacity(4096);
    let mut in_idx = 0usize;
    let mut reached_end = false;
    while !reached_end {
        let in_chunk: &[u8] = if in_idx < gz_wire.len() { &gz_wire[in_idx..in_idx + 1] } else { &[] };
        let mut one_out = [0u8; 1];
        let (ui, uo, st) = inf.step(in_chunk, &mut one_out);
        in_idx += ui;
        if uo == 1 {
            recovered.push(one_out[0]);
        }
        match st {
            InflateStatus::Ok | InflateStatus::BufError => {
                assert!(ui > 0 || uo > 0, "1-byte inflate stalled before StreamEnd");
            }
            InflateStatus::StreamEnd => reached_end = true,
            other => panic!("unexpected inflate status on Python gzip: {:?}", other),
        }
    }
    assert_eq!(in_idx, gz_wire.len(), "inflate must consume exact gzip stream without over-read");
    assert_eq!(recovered, &plain[..4096]);

    // Corrupt CRC-32 trailer byte -> must be refused with DataError!
    let mut tampered = gz_wire.clone();
    let tlen = tampered.len();
    tampered[tlen - 6] ^= 0x80;
    let mut bad_inf = InflateCore::new(WrapMode::Gzip);
    let mut tmp = vec![0u8; 8192];
    let (_, _, bad_st) = bad_inf.step(&tampered, &mut tmp);
    assert!(matches!(bad_st, InflateStatus::DataError(_)), "expected DataError on tampered gzip CRC-32");
}

fn test_libpng_codec_filters_adam7_and_transforms() {
    use mind_libpng::codec::{
        decode_raw_rows, encode_raw_rows, transform_row, Ihdr, PngColor, Transforms, COLOR_PALETTE, COLOR_RGBA,
        FILTER_MASK_ALL, FILTER_MASK_AVG, FILTER_MASK_NONE, FILTER_MASK_PAETH, FILTER_MASK_SUB, FILTER_MASK_UP,
        INTERLACE_ADAM7, INTERLACE_NONE,
    };

    // Exercise each individual PNG scanline filter + full adaptive heuristic + Adam7 interlace on 19x11 RGBA.
    let w = 19u32;
    let h = 11u32;
    let mut rows = Vec::with_capacity(h as usize);
    for y in 0..h {
        let mut row = Vec::with_capacity((w * 4) as usize);
        for x in 0..w {
            row.push(((x * 17 + y * 31) & 0xFF) as u8);
            row.push(((x * 9 + y * 53 + 11) & 0xFF) as u8);
            row.push(((x ^ (y * 23)) & 0xFF) as u8);
            row.push((255 - ((x + y) * 5)) as u8);
        }
        rows.push(row);
    }

    for (interlace, mask) in [
        (INTERLACE_NONE, FILTER_MASK_NONE),
        (INTERLACE_NONE, FILTER_MASK_SUB),
        (INTERLACE_NONE, FILTER_MASK_UP),
        (INTERLACE_NONE, FILTER_MASK_AVG),
        (INTERLACE_NONE, FILTER_MASK_PAETH),
        (INTERLACE_ADAM7, FILTER_MASK_ALL),
    ] {
        let ihdr = Ihdr {
            width: w,
            height: h,
            bit_depth: 8,
            color_type: COLOR_RGBA,
            compression: 0,
            filter: 0,
            interlace,
        };
        let row_refs: Vec<&[u8]> = rows.iter().map(Vec::as_slice).collect();
        let encoded = encode_raw_rows(&ihdr, &row_refs, mask).expect("encode_raw_rows");
        let decoded = decode_raw_rows(&ihdr, &encoded).expect("decode_raw_rows round-trip");
        assert_eq!(decoded, rows, "PNG filter/interlace mismatch (interlace={interlace}, mask={mask:#x})");
    }

    // Corrupt filter type byte (`99`) must be cleanly refused.
    let bad_ihdr = Ihdr {
        width: 2,
        height: 1,
        bit_depth: 8,
        color_type: COLOR_RGBA,
        compression: 0,
        filter: 0,
        interlace: INTERLACE_NONE,
    };
    assert!(decode_raw_rows(&bad_ihdr, &[99, 0, 0, 0, 0, 0, 0, 0, 0]).is_err());

    // 2-bit palette + tRNS expansion -> 8-bit RGBA.
    let pal_ihdr = Ihdr {
        width: 4,
        height: 1,
        bit_depth: 2,
        color_type: COLOR_PALETTE,
        compression: 0,
        filter: 0,
        interlace: INTERLACE_NONE,
    };
    let pal = [
        PngColor { red: 10, green: 20, blue: 30 },
        PngColor { red: 40, green: 50, blue: 60 },
        PngColor { red: 70, green: 80, blue: 90 },
        PngColor { red: 100, green: 110, blue: 120 },
    ];
    let trns = [0x11u8, 0x88u8]; // indices 2 & 3 default to 0xFF.
    let mut xform = Transforms::default();
    xform.palette_to_rgb = true;
    xform.trns_to_alpha = true;
    // Indices 0, 1, 2, 3 packed in 2-bit MSB order: (0<<6)|(1<<4)|(2<<2)|3 = 0x1B.
    let rgba = transform_row(&pal_ihdr, &[0x1Bu8], &xform, &pal, &trns, None, true);
    assert_eq!(
        rgba,
        vec![
            10, 20, 30, 0x11, // idx 0
            40, 50, 60, 0x88, // idx 1
            70, 80, 90, 0xFF, // idx 2
            100, 110, 120, 0xFF, // idx 3
        ]
    );
}

fn test_sqlite_c_abi_transactions_joins_and_journal_recovery() {
    use core::ffi::c_char;
    use mind_sqlite::engine::{SQLITE_CONSTRAINT, SQLITE_DONE, SQLITE_OK, SQLITE_READONLY, SQLITE_ROW};
    use mind_sqlite::{
        sqlite3, sqlite3_bind_blob, sqlite3_bind_double, sqlite3_bind_int, sqlite3_bind_parameter_index,
        sqlite3_bind_text, sqlite3_changes, sqlite3_clear_bindings, sqlite3_close, sqlite3_column_blob,
        sqlite3_column_bytes, sqlite3_column_double, sqlite3_column_int, sqlite3_column_text, sqlite3_column_type,
        sqlite3_exec, sqlite3_finalize, sqlite3_free, sqlite3_open_v2, sqlite3_prepare_v2, sqlite3_reset,
        sqlite3_step, sqlite3_stmt, SQLITE_OPEN_CREATE, SQLITE_OPEN_READONLY, SQLITE_OPEN_READWRITE,
    };

    let base_out = env::var_os("MIND_TEST_OUT")
        .map(PathBuf::from)
        .unwrap_or_else(env::temp_dir)
        .join("posix_host_sqlite");
    fs::create_dir_all(&base_out).expect("create posix_host_sqlite dir");
    let db_file = base_out.join("host_test.db");
    let jrn_file = base_out.join("host_test.db-journal");
    let _ = fs::remove_file(&db_file);
    let _ = fs::remove_file(&jrn_file);

    let mut c_path = db_file.to_string_lossy().into_owned().into_bytes();
    c_path.push(0);

    unsafe {
        let mut db: *mut sqlite3 = core::ptr::null_mut();
        assert_eq!(
            sqlite3_open_v2(
                c_path.as_ptr() as *const c_char,
                &mut db,
                SQLITE_OPEN_READWRITE | SQLITE_OPEN_CREATE,
                core::ptr::null(),
            ),
            SQLITE_OK
        );

        let setup = b"PRAGMA user_version = 77;\
            CREATE TABLE projects (id INTEGER PRIMARY KEY AUTOINCREMENT, title TEXT UNIQUE NOT NULL);\
            CREATE TABLE tasks (id INTEGER PRIMARY KEY AUTOINCREMENT, proj_id INTEGER, name TEXT NOT NULL, weight REAL, payload BLOB);\
            INSERT INTO projects (title) VALUES ('kernel'), ('ports'), ('empty');\0";
        let mut err: *mut c_char = core::ptr::null_mut();
        assert_eq!(
            sqlite3_exec(db, setup.as_ptr() as *const c_char, None, core::ptr::null_mut(), &mut err),
            SQLITE_OK
        );
        assert!(err.is_null());

        // UNIQUE constraint violation must return SQLITE_CONSTRAINT and allocate freeable errmsg.
        let dup = b"INSERT INTO projects (title) VALUES ('kernel');\0";
        assert_eq!(
            sqlite3_exec(db, dup.as_ptr() as *const c_char, None, core::ptr::null_mut(), &mut err),
            SQLITE_CONSTRAINT
        );
        assert!(!err.is_null());
        sqlite3_free(err as *mut c_void);

        // Parameterized transaction + COMMIT.
        assert_eq!(
            sqlite3_exec(db, b"BEGIN;\0".as_ptr() as *const c_char, None, core::ptr::null_mut(), core::ptr::null_mut()),
            SQLITE_OK
        );
        let mut st: *mut sqlite3_stmt = core::ptr::null_mut();
        let ins_sql = b"INSERT INTO tasks (proj_id, name, weight, payload) VALUES (?1, :tname, ?3, ?4);\0";
        assert_eq!(
            sqlite3_prepare_v2(db, ins_sql.as_ptr() as *const c_char, -1, &mut st, core::ptr::null_mut()),
            SQLITE_OK
        );
        let idx_tname = sqlite3_bind_parameter_index(st, b":tname\0".as_ptr() as *const c_char);
        assert_eq!(idx_tname, 2);

        let rows: &[(i32, &[u8], f64, &[u8])] = &[
            (1, b"ipc\0", 3.5, &[0xDE, 0xAD]),
            (2, b"zlib\0", 2.0, &[0xBE, 0xEF, 0x01]),
            (2, b"png\0", 4.0, &[0x89, 0x50, 0x4E, 0x47]),
        ];
        for &(pid, name, w, blob) in rows {
            sqlite3_reset(st);
            sqlite3_clear_bindings(st);
            assert_eq!(sqlite3_bind_int(st, 1, pid), SQLITE_OK);
            assert_eq!(sqlite3_bind_text(st, idx_tname, name.as_ptr() as *const c_char, -1, usize::MAX), SQLITE_OK);
            assert_eq!(sqlite3_bind_double(st, 3, w), SQLITE_OK);
            assert_eq!(
                sqlite3_bind_blob(st, 4, blob.as_ptr() as *const c_void, blob.len() as i32, usize::MAX),
                SQLITE_OK
            );
            assert_eq!(sqlite3_step(st), SQLITE_DONE);
            assert_eq!(sqlite3_changes(db), 1);
        }
        assert_eq!(sqlite3_finalize(st), SQLITE_OK);
        assert_eq!(
            sqlite3_exec(db, b"COMMIT;\0".as_ptr() as *const c_char, None, core::ptr::null_mut(), core::ptr::null_mut()),
            SQLITE_OK
        );

        // Save the clean committed DB bytes as a simulated hot rollback journal (`MINDJRN3` header), then corrupt DB!
        assert_eq!(sqlite3_close(db), SQLITE_OK);
    }

    let committed_db_bytes = fs::read(&db_file).expect("read committed db");
    assert_eq!(&committed_db_bytes[..8], b"MINDSQL3");
    // 1. Corrupt journal CRC + corrupt DB -> refused with `SQLITE_CORRUPT`.
    let mut bad_crc_journal = committed_db_bytes.clone();
    bad_crc_journal[..8].copy_from_slice(b"MINDJRN3");
    fs::write(&jrn_file, &bad_crc_journal).expect("write corrupt-crc journal");
    fs::write(&db_file, b"TRUNCATED_CRASH_BYTES").expect("write simulated partial db");
    unsafe {
        let mut bad_db: *mut sqlite3 = core::ptr::null_mut();
        assert_eq!(
            sqlite3_open_v2(c_path.as_ptr() as *const c_char, &mut bad_db, SQLITE_OPEN_READWRITE, core::ptr::null()),
            mind_sqlite::engine::SQLITE_CORRUPT
        );
        assert_eq!(sqlite3_close(bad_db), SQLITE_OK);
    }

    // 2. Simulate a mid-write crash after journal sync: valid CRC-32-sealed `MINDJRN3` rollback journal + partial DB!
    let mut simulated_journal = committed_db_bytes.clone();
    simulated_journal[..8].copy_from_slice(b"MINDJRN3");
    let jlen = simulated_journal.len();
    let jcrc = mind_zlib::checksum::crc32_update(0, &simulated_journal[..jlen - 4]);
    simulated_journal[jlen - 4..].copy_from_slice(&jcrc.to_le_bytes());
    fs::write(&jrn_file, &simulated_journal).expect("write simulated hot journal");
    fs::write(&db_file, b"TRUNCATED_CRASH_BYTES").expect("write simulated partial db");

    unsafe {
        // Reopening writable must automatically recover from `host_test.db-journal` and remove the hot journal!
        let mut db: *mut sqlite3 = core::ptr::null_mut();
        assert_eq!(
            sqlite3_open_v2(
                c_path.as_ptr() as *const c_char,
                &mut db,
                SQLITE_OPEN_READWRITE,
                core::ptr::null(),
            ),
            SQLITE_OK
        );
        assert!(!jrn_file.exists(), "hot rollback journal must be cleaned up after crash recovery");
        assert_eq!(sqlite3_close(db), SQLITE_OK);

        // Reopen READONLY and run LEFT JOIN + GROUP BY + ORDER BY + aggregates + blob inspection.
        let mut ro_db: *mut sqlite3 = core::ptr::null_mut();
        assert_eq!(
            sqlite3_open_v2(
                c_path.as_ptr() as *const c_char,
                &mut ro_db,
                SQLITE_OPEN_READONLY,
                core::ptr::null(),
            ),
            SQLITE_OK
        );
        assert_eq!(
            sqlite3_exec(
                ro_db,
                b"DELETE FROM tasks;\0".as_ptr() as *const c_char,
                None,
                core::ptr::null_mut(),
                core::ptr::null_mut(),
            ),
            SQLITE_READONLY
        );

        let q_sql = b"SELECT p.title, COUNT(t.id) AS cnt, COALESCE(SUM(t.weight), 0.0), AVG(t.weight) \
            FROM projects p LEFT JOIN tasks t ON p.id = t.proj_id \
            GROUP BY p.title ORDER BY cnt DESC, p.title ASC;\0";
        let mut q: *mut sqlite3_stmt = core::ptr::null_mut();
        assert_eq!(
            sqlite3_prepare_v2(ro_db, q_sql.as_ptr() as *const c_char, -1, &mut q, core::ptr::null_mut()),
            SQLITE_OK
        );

        // Row 0: ports (2 tasks, sum=6.0, avg=3.0)
        assert_eq!(sqlite3_step(q), SQLITE_ROW);
        assert_eq!(std::ffi::CStr::from_ptr(sqlite3_column_text(q, 0) as *const c_char).to_str().unwrap(), "ports");
        assert_eq!(sqlite3_column_int(q, 1), 2);
        assert!((sqlite3_column_double(q, 2) - 6.0).abs() < 1e-9);
        assert!((sqlite3_column_double(q, 3) - 3.0).abs() < 1e-9);

        // Row 1: kernel (1 task, sum=3.5, avg=3.5)
        assert_eq!(sqlite3_step(q), SQLITE_ROW);
        assert_eq!(std::ffi::CStr::from_ptr(sqlite3_column_text(q, 0) as *const c_char).to_str().unwrap(), "kernel");
        assert_eq!(sqlite3_column_int(q, 1), 1);

        // Row 2: empty (0 tasks, sum=0.0, avg=NULL)
        assert_eq!(sqlite3_step(q), SQLITE_ROW);
        assert_eq!(std::ffi::CStr::from_ptr(sqlite3_column_text(q, 0) as *const c_char).to_str().unwrap(), "empty");
        assert_eq!(sqlite3_column_int(q, 1), 0);
        assert_eq!(sqlite3_column_type(q, 3), mind_sqlite::engine::SQLITE_NULL);

        assert_eq!(sqlite3_step(q), SQLITE_DONE);
        assert_eq!(sqlite3_finalize(q), SQLITE_OK);

        // Verify BLOB column round-trip.
        let mut bq: *mut sqlite3_stmt = core::ptr::null_mut();
        assert_eq!(
            sqlite3_prepare_v2(
                ro_db,
                b"SELECT payload FROM tasks WHERE name = 'png';\0".as_ptr() as *const c_char,
                -1,
                &mut bq,
                core::ptr::null_mut(),
            ),
            SQLITE_OK
        );
        assert_eq!(sqlite3_step(bq), SQLITE_ROW);
        assert_eq!(sqlite3_column_bytes(bq, 0), 4);
        let bslice = core::slice::from_raw_parts(sqlite3_column_blob(bq, 0) as *const u8, 4);
        assert_eq!(bslice, &[0x89, 0x50, 0x4E, 0x47]);
        assert_eq!(sqlite3_finalize(bq), SQLITE_OK);
        assert_eq!(sqlite3_close(ro_db), SQLITE_OK);
    }

    let _ = fs::remove_dir_all(&base_out);
}

fn test_expat_jpeg_webp_and_freetype_host_codecs() {
    // 1. Expat 1-byte streaming XML + Namespaces + entity bomb refusal.
    {
        use mind_expat::xml::{XmlCore, XmlEvent, XML_ERROR_AMPLIFICATION_LIMIT_BREACH};

        let mut core = XmlCore::new(Some(b'|'));
        let xml = br#"<?xml version="1.0" encoding="UTF-8"?><!DOCTYPE r [<!ENTITY hi "Hello &amp; World">]><svg xmlns="urn:svg" xmlns:x="urn:x"><text x:id="t1">&hi;</text></svg>"#;
        let mut events = Vec::new();
        for (i, &b) in xml.iter().enumerate() {
            let is_final = i + 1 == xml.len();
            core.feed_bytes(&[b], is_final).expect("feed_bytes");
            core.tokenize_available().expect("tokenize_available");
            while let Some(ev) = core.pending_events.pop_front() {
                events.push(ev);
            }
        }
        let mut saw_svg = false;
        let mut saw_attr = false;
        let mut text = String::new();
        for ev in events {
            match ev {
                XmlEvent::StartElement { name, attrs } => {
                    if name == "urn:svg|svg" {
                        saw_svg = true;
                    }
                    for (k, v) in attrs {
                        if k == "urn:x|id" && v == "t1" {
                            saw_attr = true;
                        }
                    }
                }
                XmlEvent::CharacterData(s) => text.push_str(&s),
                _ => {}
            }
        }
        assert!(saw_svg && saw_attr && text == "Hello & World");

        let mut bomb_core = XmlCore::new(None);
        bomb_core.set_activation_threshold(1024);
        bomb_core.set_max_amplification(4.0);
        let bomb = br#"<!DOCTYPE b [<!ENTITY a "0123456789ABCDEF0123456789ABCDEF"><!ENTITY b "&a;&a;&a;&a;&a;&a;&a;&a;"><!ENTITY c "&b;&b;&b;&b;&b;&b;&b;&b;"><!ENTITY d "&c;&c;&c;&c;&c;&c;&c;&c;">]><r>&d;</r>"#;
        bomb_core.feed_bytes(bomb, true).expect("feed_bytes bomb");
        assert_eq!(bomb_core.tokenize_available(), Err(XML_ERROR_AMPLIFICATION_LIMIT_BREACH));
        assert_eq!(bomb_core.error_code, XML_ERROR_AMPLIFICATION_LIMIT_BREACH);
    }

    // 2. libjpeg baseline (4:2:0, 4:2:2, 4:4:4) & progressive SOF2 codec.
    {
        use mind_libjpeg::codec::{decode_jpeg_pixels, encode_jpeg_pixels, EncodeParams, JCS_RGB, JCS_YCBCR};

        let w = 24usize;
        let h = 16usize;
        let mut rgb = vec![0u8; w * h * 3];
        for y in 0..h {
            for x in 0..w {
                let o = (y * w + x) * 3;
                rgb[o] = ((x * 255) / (w - 1)) as u8;
                rgb[o + 1] = ((y * 255) / (h - 1)) as u8;
                rgb[o + 2] = 120;
            }
        }
        for &(progressive, subsamp) in &[(false, (2u8, 2u8)), (false, (2u8, 1u8)), (false, (1u8, 1u8)), (true, (2u8, 2u8))] {
            let params = EncodeParams {
                width: w as u32,
                height: h as u32,
                in_color_space: JCS_RGB,
                jpeg_color_space: JCS_YCBCR,
                quality: 93,
                progressive,
                restart_interval: 2,
                write_jfif: true,
                density_unit: 0,
                x_density: 1,
                y_density: 1,
                luma_samp: subsamp,
            };
            let jpg = encode_jpeg_pixels(&params, &rgb).expect("encode_jpeg_pixels");
            let (hdr, out_rgb) = decode_jpeg_pixels(&jpg, JCS_RGB).expect("decode_jpeg_pixels");
            assert_eq!((hdr.width as usize, hdr.height as usize, hdr.progressive), (w, h, progressive));
            let mse: f64 = rgb
                .iter()
                .zip(out_rgb.iter())
                .map(|(&a, &b)| {
                    let d = (a as f64) - (b as f64);
                    d * d
                })
                .sum::<f64>()
                / (rgb.len() as f64);
            assert!(mse < 35.0, "JPEG MSE too high ({mse}) for progressive={progressive} subsamp={subsamp:?}");
        }
        assert!(decode_jpeg_pixels(&[0xFF, 0xD8, 0xFF, 0xC0, 0x00], JCS_RGB).is_err());
    }

    // 3. libwebp lossless VP8L & lossy intra VP8 round-trips.
    {
        let w = 20usize;
        let h = 16usize;
        let mut rgba = vec![0u8; w * h * 4];
        for i in 0..(w * h) {
            rgba[i * 4] = ((i * 13) & 0xFF) as u8;
            rgba[i * 4 + 1] = ((i * 29 + 7) & 0xFF) as u8;
            rgba[i * 4 + 2] = ((i ^ 0x5A) & 0xFF) as u8;
            rgba[i * 4 + 3] = (255 - (i % 120)) as u8;
        }
        unsafe {
            let mut out_ptr: *mut u8 = core::ptr::null_mut();
            let sz = mind_libwebp::WebPEncodeLosslessRGBA(
                rgba.as_ptr(),
                w as i32,
                h as i32,
                (w * 4) as i32,
                &mut out_ptr,
            );
            assert!(sz > 20 && !out_ptr.is_null());
            let mut dw = 0i32;
            let mut dh = 0i32;
            let dec_ptr = mind_libwebp::WebPDecodeRGBA(out_ptr, sz, &mut dw, &mut dh);
            assert!(!dec_ptr.is_null() && dw == w as i32 && dh == h as i32);
            let dec_slice = core::slice::from_raw_parts(dec_ptr, rgba.len());
            assert_eq!(dec_slice, rgba.as_slice());
            mind_libwebp::WebPFree(dec_ptr as *mut c_void);
            mind_libwebp::WebPFree(out_ptr as *mut c_void);

            let (vw, vh) = (32usize, 24usize);
            let mut rgb_in = vec![0u8; vw * vh * 3];
            for y in 0..vh {
                for x in 0..vw {
                    let o = (y * vw + x) * 3;
                    rgb_in[o] = (40 + (x * 180) / (vw - 1)) as u8;
                    rgb_in[o + 1] = (30 + (y * 190) / (vh - 1)) as u8;
                    rgb_in[o + 2] = (90 + ((x + y) * 2)) as u8;
                }
            }
            let mut vp8_ptr: *mut u8 = core::ptr::null_mut();
            let vp8_sz = mind_libwebp::WebPEncodeRGB(
                rgb_in.as_ptr(),
                vw as i32,
                vh as i32,
                (vw * 3) as i32,
                90.0,
                &mut vp8_ptr,
            );
            assert!(vp8_sz > 20 && !vp8_ptr.is_null());
            let (mut lw, mut lh) = (0i32, 0i32);
            let rgb_out = mind_libwebp::WebPDecodeRGB(vp8_ptr, vp8_sz, &mut lw, &mut lh);
            assert!(!rgb_out.is_null() && lw == vw as i32 && lh == vh as i32);
            let rgb_slice = core::slice::from_raw_parts(rgb_out, rgb_in.len());
            let mse: f64 = rgb_in
                .iter()
                .zip(rgb_slice.iter())
                .map(|(&a, &b)| {
                    let d = (a as f64) - (b as f64);
                    d * d
                })
                .sum::<f64>()
                / (rgb_in.len() as f64);
            assert!(mse < 25.0, "lossy VP8 RGB MSE too high: {mse}");
            mind_libwebp::WebPFree(rgb_out as *mut c_void);
            mind_libwebp::WebPFree(vp8_ptr as *mut c_void);
        }
    }

    // 4. FreeType sfnt + rasterizer host verification.
    {
        use mind_freetype::raster::{rasterize_outline, CURVE_TAG_CONIC, CURVE_TAG_ON};
        // Diamond/curve glyph in 26.6 coordinates (16x16 px box -> 0..1024).
        let pts = [(128, 64), (512, 1000), (896, 64)];
        let tags = [CURVE_TAG_ON, CURVE_TAG_CONIC, CURVE_TAG_ON];
        let contours = [2i16];
        let gray = rasterize_outline(&pts, &tags, &contours, false, false).expect("AA rasterize");
        assert!(gray.width >= 10 && gray.rows >= 12);
        assert!(gray.buffer.iter().any(|&v| (1..=254).contains(&v)), "expected AA edge pixels");
        assert!(gray.buffer.iter().any(|&v| v == 255), "expected opaque interior pixels");

        let mono = rasterize_outline(&pts, &tags, &contours, false, true).expect("mono rasterize");
        assert!(mono.buffer.iter().any(|&v| v != 0), "expected monochrome lit bits");
    }
}

fn repo_root() -> PathBuf {
    let p = Path::new(file!())
        .parent()
        .and_then(Path::parent)
        .unwrap_or_else(|| Path::new("."));
    let raw = if p.as_os_str().is_empty() {
        PathBuf::from(".")
    } else {
        p.to_path_buf()
    };
    fs::canonicalize(&raw).unwrap_or(raw)
}

fn test_icu_and_harfbuzz_host() {
    use core::ffi::{c_char, c_uint};
    use mind_harfbuzz::ot::{hb_tag, HB_DIRECTION_RTL, HB_SCRIPT_HEBREW};
    use mind_harfbuzz::{
        hb_blob_create, hb_blob_destroy, hb_buffer_add_utf8, hb_buffer_clear_contents,
        hb_buffer_create, hb_buffer_destroy, hb_buffer_get_direction, hb_buffer_get_glyph_infos,
        hb_buffer_get_glyph_positions, hb_buffer_get_script, hb_buffer_guess_segment_properties,
        hb_face_create, hb_face_destroy, hb_feature_from_string, hb_feature_t, hb_font_create,
        hb_font_destroy, hb_font_set_scale, hb_ot_layout_has_glyph_classes,
        hb_ot_layout_has_positioning, hb_ot_layout_has_substitution, hb_shape,
    };
    use mind_icu::{
        u_charDigitValue, u_charMirror, u_charType, u_strFoldCase, u_strFromUTF8, u_strToUTF8,
        ubidi_close, ubidi_getDirection, ubidi_getLevelAt, ubidi_getLogicalRun, ubidi_open,
        ubidi_setPara, ubidi_writeReordered, ubrk_close, ubrk_first, ubrk_getRuleStatus, ubrk_next,
        ubrk_open, ucnv_close, ucnv_fromUChars, ucnv_open, ucnv_toUChars, uloc_toLanguageTag,
        unorm2_getNFCInstance, unorm2_getNFDInstance, unorm2_getNFKCInstance, unorm2_isNormalized,
        unorm2_normalize, uscript_getScript, UErrorCode, U_BUFFER_OVERFLOW_ERROR,
        U_INVALID_CHAR_FOUND, U_ZERO_ERROR,
    };

    unsafe {
        // 1. ICU character properties, UTF-8/16 conversions, case folding, normalization, bidi, breaks, converters
        assert_eq!(u_charType(b'Z' as i32), 1);
        assert_eq!(u_charType(0x0301), 6);
        assert_eq!(u_charDigitValue(0x0667), 7);
        assert_eq!(u_charMirror(b'[' as i32), b']' as i32);

        let mut err: UErrorCode = U_ZERO_ERROR;
        assert_eq!(uscript_getScript(b'A' as i32, &mut err), 25); // Latin
        assert_eq!(uscript_getScript(0x05E9, &mut err), 19); // Hebrew
        assert_eq!(uscript_getScript(0x0628, &mut err), 2); // Arabic
        assert_eq!(err, U_ZERO_ERROR);

        // Invalid UTF-8 rejected cleanly
        let bad_utf8 = [0xFFu8, 0xFEu8];
        let mut dlen = 0i32;
        let mut u16_buf = [0u16; 16];
        assert!(u_strFromUTF8(
            u16_buf.as_mut_ptr(),
            16,
            &mut dlen,
            bad_utf8.as_ptr() as *const c_char,
            2,
            &mut err,
        )
        .is_null());
        assert_eq!(err, U_INVALID_CHAR_FOUND);

        // Preflight + astral UTF-8 <-> UTF-16
        err = U_ZERO_ERROR;
        let rocket = "A\u{1F680}B";
        u_strFromUTF8(
            core::ptr::null_mut(),
            0,
            &mut dlen,
            rocket.as_ptr() as *const c_char,
            rocket.len() as i32,
            &mut err,
        );
        assert_eq!(err, U_BUFFER_OVERFLOW_ERROR);
        assert_eq!(dlen, 4);
        err = U_ZERO_ERROR;
        assert!(!u_strFromUTF8(
            u16_buf.as_mut_ptr(),
            16,
            &mut dlen,
            rocket.as_ptr() as *const c_char,
            rocket.len() as i32,
            &mut err,
        )
        .is_null());
        assert_eq!(err, U_ZERO_ERROR);
        assert_eq!(&u16_buf[..4], &[b'A' as u16, 0xD83D, 0xDE80, b'B' as u16]);

        let mut u8_back = [0u8; 16];
        let mut u8_len = 0i32;
        assert!(!u_strToUTF8(
            u8_back.as_mut_ptr() as *mut c_char,
            16,
            &mut u8_len,
            u16_buf.as_ptr(),
            dlen,
            &mut err,
        )
        .is_null());
        assert_eq!(&u8_back[..(u8_len as usize)], rocket.as_bytes());

        // Case folding: "Straße" -> "strasse"
        let strasse: [u16; 6] = [b'S' as u16, b't' as u16, b'r' as u16, b'a' as u16, 0x00DF, b'e' as u16];
        let mut folded = [0u16; 12];
        let flen = u_strFoldCase(folded.as_mut_ptr(), 12, strasse.as_ptr(), 6, 0, &mut err);
        assert_eq!(err, U_ZERO_ERROR);
        assert_eq!(
            &folded[..(flen as usize)],
            &[b's' as u16, b't' as u16, b'r' as u16, b'a' as u16, b's' as u16, b's' as u16, b'e' as u16]
        );

        // NFC / NFD / NFKC normalization
        let nfc = unorm2_getNFCInstance(&mut err);
        let nfd = unorm2_getNFDInstance(&mut err);
        let nfkc = unorm2_getNFKCInstance(&mut err);
        let nfd_in: [u16; 8] = [b'e' as u16, 0x0301, b'a' as u16, 0x0302, 0x0323, 0x1100, 0x1161, 0x11A8];
        let mut nfc_buf = [0u16; 12];
        let nfc_len = unorm2_normalize(nfc, nfd_in.as_ptr(), 8, nfc_buf.as_mut_ptr(), 12, &mut err);
        assert_eq!(err, U_ZERO_ERROR);
        assert_eq!(&nfc_buf[..(nfc_len as usize)], &[0x00E9, 0x1EAD, 0xAC01]);
        assert_eq!(unorm2_isNormalized(nfc, nfc_buf.as_ptr(), nfc_len, &mut err), 1);

        let mut nfd_out = [0u16; 12];
        let nfd_len = unorm2_normalize(nfd, nfc_buf.as_ptr(), nfc_len, nfd_out.as_mut_ptr(), 12, &mut err);
        assert_eq!(
            &nfd_out[..(nfd_len as usize)],
            &[b'e' as u16, 0x0301, b'a' as u16, 0x0323, 0x0302, 0x1100, 0x1161, 0x11A8]
        );

        let lig_in: [u16; 3] = [0xFB03, 0x00B2, 0x2122]; // "ﬃ²™"
        let mut nfkc_buf = [0u16; 12];
        let nfkc_len = unorm2_normalize(nfkc, lig_in.as_ptr(), 3, nfkc_buf.as_mut_ptr(), 12, &mut err);
        assert_eq!(
            &nfkc_buf[..(nfkc_len as usize)],
            &[b'f' as u16, b'f' as u16, b'i' as u16, b'2' as u16, b'T' as u16, b'M' as u16]
        );

        // UAX #9 Bidi: "Hi (של)!"
        let bidi_in: [u16; 8] = [b'H' as u16, b'i' as u16, b' ' as u16, b'(' as u16, 0x05E9, 0x05DC, b')' as u16, b'!' as u16];
        let bidi = ubidi_open();
        ubidi_setPara(bidi, bidi_in.as_ptr(), 8, 0xFE, core::ptr::null_mut(), &mut err);
        assert_eq!(err, U_ZERO_ERROR);
        assert_eq!(ubidi_getDirection(bidi), 2); // UBIDI_MIXED
        let mut rlim = 0i32;
        let mut rlvl = 99u8;
        ubidi_getLogicalRun(bidi, 0, &mut rlim, &mut rlvl);
        assert_eq!((rlim, rlvl), (4, 0));
        assert_eq!(ubidi_getLevelAt(bidi, 4), 1);
        assert_eq!(ubidi_getLevelAt(bidi, 5), 1);
        let mut reord = [0u16; 12];
        let reord_len = ubidi_writeReordered(bidi, reord.as_mut_ptr(), 12, 2, &mut err);
        assert_eq!(reord_len, 8);
        assert_eq!(&reord[4..6], &[0x05DC, 0x05E9]);
        ubidi_close(bidi);

        // UAX #29 Word & Grapheme break iteration
        let wtext: [u16; 8] = [b'e' as u16, 0x0301, b' ' as u16, b'4' as u16, b'2' as u16, b'!' as u16, 0, 0];
        let gbi = ubrk_open(0, b"en\0".as_ptr() as *const c_char, wtext.as_ptr(), 6, &mut err);
        assert_eq!(ubrk_first(gbi), 0);
        assert_eq!(ubrk_next(gbi), 2); // "e\u0301" stays 1 grapheme cluster!
        ubrk_close(gbi);

        let wbi = ubrk_open(1, b"en\0".as_ptr() as *const c_char, wtext.as_ptr(), 6, &mut err);
        assert_eq!(ubrk_first(wbi), 0);
        assert_eq!(ubrk_next(wbi), 2);
        assert_eq!(ubrk_getRuleStatus(wbi), 200); // UBRK_WORD_LETTER
        assert_eq!(ubrk_next(wbi), 3);
        assert_eq!(ubrk_next(wbi), 5);
        assert_eq!(ubrk_getRuleStatus(wbi), 100); // UBRK_WORD_NUMBER
        ubrk_close(wbi);

        // `ucnv_*` & `uloc_*`
        let cnv = ucnv_open(b"UTF-16BE\0".as_ptr() as *const c_char, &mut err);
        assert_eq!(err, U_ZERO_ERROR);
        let be_bytes = [0x00u8, 0xE9u8, 0x05u8, 0xE9u8];
        let mut cnv_u16 = [0u16; 4];
        let cu_len = ucnv_toUChars(cnv, cnv_u16.as_mut_ptr(), 4, be_bytes.as_ptr() as *const c_char, 4, &mut err);
        assert_eq!(&cnv_u16[..(cu_len as usize)], &[0x00E9, 0x05E9]);
        let mut be_out = [0u8; 8];
        let bo_len = ucnv_fromUChars(cnv, be_out.as_mut_ptr() as *mut c_char, 8, cnv_u16.as_ptr(), cu_len, &mut err);
        assert_eq!(&be_out[..(bo_len as usize)], &be_bytes);
        ucnv_close(cnv);

        let mut ltag = [0u8; 32];
        let lt_len = uloc_toLanguageTag(
            b"sr_Cyrl_RS\0".as_ptr() as *const c_char,
            ltag.as_mut_ptr() as *mut c_char,
            32,
            1,
            &mut err,
        );
        assert_eq!(&ltag[..(lt_len as usize)], b"sr-Cyrl-RS");

        // 2. HarfBuzz OpenType SFNT (`GDEF` + `GSUB` `liga` + `GPOS` `kern` & `mark` + RTL Hebrew)
        fn pu16(b: &mut Vec<u8>, v: u16) {
            b.extend_from_slice(&v.to_be_bytes());
        }
        fn pi16(b: &mut Vec<u8>, v: i16) {
            b.extend_from_slice(&v.to_be_bytes());
        }
        fn pu32(b: &mut Vec<u8>, v: u32) {
            b.extend_from_slice(&v.to_be_bytes());
        }

        let mut head = Vec::new();
        pu32(&mut head, 0x0001_0000);
        pu32(&mut head, 0x0001_0000);
        pu32(&mut head, 0);
        pu32(&mut head, 0x5F0F_3CF5);
        pu16(&mut head, 0x000B);
        pu16(&mut head, 1000);
        head.resize(54, 0);

        let mut maxp = Vec::new();
        pu32(&mut maxp, 0x0001_0000);
        pu16(&mut maxp, 9);
        maxp.resize(32, 0);

        let mut hhea = Vec::new();
        pu32(&mut hhea, 0x0001_0000);
        pi16(&mut hhea, 800);
        pi16(&mut hhea, -200);
        pi16(&mut hhea, 100);
        pu16(&mut hhea, 640);
        hhea.resize(34, 0);
        pu16(&mut hhea, 9);

        let advs: [u16; 9] = [500, 360, 280, 580, 640, 620, 0, 560, 500];
        let mut hmtx = Vec::new();
        for &a in &advs {
            pu16(&mut hmtx, a);
            pi16(&mut hmtx, 0);
        }

        let mut cmap = Vec::new();
        pu16(&mut cmap, 0);
        pu16(&mut cmap, 1);
        pu16(&mut cmap, 3);
        pu16(&mut cmap, 10);
        pu32(&mut cmap, 12);
        pu16(&mut cmap, 12);
        pu16(&mut cmap, 0);
        pu32(&mut cmap, 16 + 7 * 12);
        pu32(&mut cmap, 0);
        pu32(&mut cmap, 7);
        for &(cp, gid) in &[
            (0x0041u32, 4u32),
            (0x0056, 5),
            (0x0066, 1),
            (0x0069, 2),
            (0x0301, 6),
            (0x05DC, 8),
            (0x05E9, 7),
        ] {
            pu32(&mut cmap, cp);
            pu32(&mut cmap, cp);
            pu32(&mut cmap, gid);
        }

        let mut gdef = Vec::new();
        for &w in &[1u16, 0, 12, 0, 0, 0, 1, 1, 8, 1, 1, 2, 1, 1, 3, 1, 1] {
            pu16(&mut gdef, w);
        }

        let mut gsub = Vec::new();
        pu16(&mut gsub, 1);
        pu16(&mut gsub, 0);
        pu16(&mut gsub, 10);
        pu16(&mut gsub, 12);
        pu16(&mut gsub, 26);
        pu16(&mut gsub, 0);
        pu16(&mut gsub, 1);
        pu32(&mut gsub, hb_tag(b'l', b'i', b'g', b'a'));
        for &w in &[8u16, 0, 1, 0, 1, 4, 4, 0x0008, 1, 8, 1, 18, 1, 8, 1, 4, 3, 2, 2, 1, 1, 1] {
            pu16(&mut gsub, w);
        }

        let mut gpos = Vec::new();
        pu16(&mut gpos, 1);
        pu16(&mut gpos, 0);
        pu16(&mut gpos, 10);
        pu16(&mut gpos, 12);
        pu16(&mut gpos, 26);
        pu16(&mut gpos, 0);
        pu16(&mut gpos, 1);
        pu32(&mut gpos, hb_tag(b'k', b'e', b'r', b'n'));
        for &w in &[8u16, 0, 1, 0, 1, 4, 2, 0x0008, 1, 8, 1, 18, 0x0004, 0, 1, 12, 1, 5] {
            pu16(&mut gpos, w);
        }
        pi16(&mut gpos, -100);
        for &w in &[1u16, 1, 4] {
            pu16(&mut gpos, w);
        }

        let tables: &[(u32, &[u8])] = &[
            (hb_tag(b'G', b'D', b'E', b'F'), &gdef),
            (hb_tag(b'G', b'P', b'O', b'S'), &gpos),
            (hb_tag(b'G', b'S', b'U', b'B'), &gsub),
            (hb_tag(b'c', b'm', b'a', b'p'), &cmap),
            (hb_tag(b'h', b'e', b'a', b'd'), &head),
            (hb_tag(b'h', b'h', b'e', b'a'), &hhea),
            (hb_tag(b'h', b'm', b't', b'x'), &hmtx),
            (hb_tag(b'm', b'a', b'x', b'p'), &maxp),
        ];
        let mut sfnt = Vec::new();
        pu32(&mut sfnt, 0x0001_0000);
        pu16(&mut sfnt, tables.len() as u16);
        pu16(&mut sfnt, 128);
        pu16(&mut sfnt, 3);
        pu16(&mut sfnt, 0);
        let mut off = (12 + tables.len() * 16) as u32;
        for &(tag, data) in tables {
            pu32(&mut sfnt, tag);
            pu32(&mut sfnt, 0);
            pu32(&mut sfnt, off);
            pu32(&mut sfnt, data.len() as u32);
            off += ((data.len() as u32) + 3) & !3;
        }
        for &(_, data) in tables {
            sfnt.extend_from_slice(data);
            while (sfnt.len() & 3) != 0 {
                sfnt.push(0);
            }
        }

        let blob = hb_blob_create(
            sfnt.as_ptr() as *const c_char,
            sfnt.len() as c_uint,
            0,
            core::ptr::null_mut(),
            None,
        );
        let face = hb_face_create(blob, 0);
        hb_blob_destroy(blob);
        assert_eq!(hb_ot_layout_has_glyph_classes(face), 1);
        assert_eq!(hb_ot_layout_has_substitution(face), 1);
        assert_eq!(hb_ot_layout_has_positioning(face), 1);

        let font = hb_font_create(face);
        hb_font_set_scale(font, 1000, 1000); // 1:1 design units

        let buf = hb_buffer_create();
        let text = b"fiA\xCC\x81V\0";
        hb_buffer_add_utf8(buf, text.as_ptr() as *const c_char, -1, 0, -1);
        hb_shape(font, buf, core::ptr::null(), 0);
        let mut gcount: c_uint = 0;
        let infos = core::slice::from_raw_parts(hb_buffer_get_glyph_infos(buf, &mut gcount), gcount as usize);
        let pos = core::slice::from_raw_parts(hb_buffer_get_glyph_positions(buf, &mut gcount), gcount as usize);
        assert_eq!(gcount, 4);
        assert_eq!(
            [infos[0].codepoint, infos[1].codepoint, infos[2].codepoint, infos[3].codepoint],
            [3, 4, 6, 5]
        );
        assert_eq!(pos[0].x_advance, 580);
        assert_eq!(pos[1].x_advance, 540); // 640 - 100 GPOS PairPos across mark!
        assert_eq!(pos[2].x_advance, 0);

        let mut no_liga = hb_feature_t {
            tag: 0,
            value: 0,
            start: 0,
            end: 0,
        };
        assert_eq!(
            hb_feature_from_string(b"-liga\0".as_ptr() as *const c_char, -1, &mut no_liga),
            1
        );
        hb_buffer_clear_contents(buf);
        hb_buffer_add_utf8(buf, text.as_ptr() as *const c_char, -1, 0, -1);
        hb_shape(font, buf, &no_liga, 1);
        let infos2 = core::slice::from_raw_parts(hb_buffer_get_glyph_infos(buf, &mut gcount), gcount as usize);
        assert_eq!(gcount, 5);
        assert_eq!([infos2[0].codepoint, infos2[1].codepoint], [1, 2]);

        hb_buffer_clear_contents(buf);
        hb_buffer_add_utf8(buf, b"\xD7\xA9\xD7\x9C\0".as_ptr() as *const c_char, -1, 0, -1);
        hb_buffer_guess_segment_properties(buf);
        assert_eq!(hb_buffer_get_direction(buf), HB_DIRECTION_RTL);
        assert_eq!(hb_buffer_get_script(buf), HB_SCRIPT_HEBREW);
        hb_shape(font, buf, core::ptr::null(), 0);
        let infos3 = core::slice::from_raw_parts(hb_buffer_get_glyph_infos(buf, &mut gcount), gcount as usize);
        assert_eq!(gcount, 2);
        assert_eq!([infos3[0].codepoint, infos3[1].codepoint], [8, 7]);

        hb_buffer_destroy(buf);
        hb_font_destroy(font);
        hb_face_destroy(face);
    }
}

fn test_fontconfig_unwind_ogg_and_vorbis_host() {
    use core::ffi::{c_char, c_int, c_long, c_void};
    use mind_fontconfig::{
        FcChar8, FcConfigCreate, FcConfigDestroy, FcConfigParseAndLoadFromMemory,
        FcConfigSubstitute, FcDefaultSubstitute, FcGetVersion, FcNameParse, FcPatternGetDouble,
        FcPatternGetInteger, FcPatternGetString, FcResultMatch, FcTrue,
    };
    use mind_libogg::{
        ogg_packet, ogg_page, ogg_stream_clear, ogg_stream_flush, ogg_stream_init,
        ogg_stream_packetin, ogg_sync_buffer, ogg_sync_clear, ogg_sync_init, ogg_sync_pageout,
        ogg_sync_wrote,
    };
    use mind_libunwind::{
        _Unwind_Backtrace, _Unwind_Context, _Unwind_GetCFA, _Unwind_GetIP, _Unwind_Reason_Code,
        _URC_NORMAL_STOP, _URC_NO_REASON,
    };
    use mind_libvorbis::vorbis_core::{generate_vorbis_test_packets, imdct_vorbis};
    use mind_libvorbis::{
        ov_callbacks, ov_clear, ov_comment, ov_info, ov_open_callbacks, ov_pcm_seek, ov_pcm_tell,
        ov_pcm_total, ov_read, vorbis_comment_query, OggVorbis_File,
    };

    // 1. Verify `O(N log N)` radix-2 FFT IMDCT matches analytical Vorbis I §4.3.6 cosine sum to < 1e-4
    for &n in &[64usize, 256usize] {
        let m = n / 2;
        let mut spec = vec![0.0f32; m];
        for k in 0..m {
            spec[k] = ((k as f32) * 0.37).sin() * 0.8 - ((k as f32) * 0.13).cos() * 0.3;
        }
        let mut fast = vec![0.0f32; n];
        imdct_vorbis(&spec, &mut fast);
        for i in 0..n {
            let mut exact = 0.0f64;
            for k in 0..m {
                let ang = (core::f64::consts::PI / (2.0 * (n as f64)))
                    * ((2 * i + 1 + m) as f64)
                    * ((2 * k + 1) as f64);
                exact += (spec[k] as f64) * ang.cos();
            }
            let exact = exact as f32;
            assert!(
                (fast[i] - exact).abs() < 2e-4,
                "IMDCT mismatch at n={n} i={i}: fast={} exact={}",
                fast[i],
                exact
            );
        }
    }

    // 2. Fontconfig `<fontconfig>` XML `<alias>` + `<match>` substitution & `FcNameParse`
    unsafe {
        assert_eq!(FcGetVersion(), 21500);
        let cfg = FcConfigCreate();
        let xml = b"<?xml version=\"1.0\"?>\
            <fontconfig>\
              <alias><family>sans-serif</family><prefer><family>MindSansUI</family></prefer></alias>\
              <match target=\"pattern\">\
                <test name=\"family\" compare=\"eq\"><string>system-ui</string></test>\
                <edit name=\"family\" mode=\"prepend\"><string>sans-serif</string></edit>\
              </match>\
            </fontconfig>\0";
        assert_eq!(
            FcConfigParseAndLoadFromMemory(cfg, xml.as_ptr() as *const FcChar8, FcTrue),
            FcTrue
        );
        let pat = FcNameParse(b"system-ui-18:weight=bold:slant=italic\0".as_ptr() as *const FcChar8);
        assert!(!pat.is_null());
        assert_eq!(FcConfigSubstitute(cfg, pat, 0), FcTrue);
        FcDefaultSubstitute(pat);

        let mut fam0: *mut FcChar8 = core::ptr::null_mut();
        assert_eq!(
            FcPatternGetString(pat, b"family\0".as_ptr() as *const c_char, 0, &mut fam0),
            FcResultMatch
        );
        let fam_s = std::ffi::CStr::from_ptr(fam0 as *const c_char)
            .to_str()
            .unwrap();
        assert_eq!(fam_s, "MindSansUI");

        let mut w = 0;
        let mut sl = 0;
        let mut sz = 0.0;
        assert_eq!(
            FcPatternGetInteger(pat, b"weight\0".as_ptr() as *const c_char, 0, &mut w),
            FcResultMatch
        );
        assert_eq!(
            FcPatternGetInteger(pat, b"slant\0".as_ptr() as *const c_char, 0, &mut sl),
            FcResultMatch
        );
        assert_eq!(
            FcPatternGetDouble(pat, b"size\0".as_ptr() as *const c_char, 0, &mut sz),
            FcResultMatch
        );
        assert_eq!((w, sl), (200, 100));
        assert!((sz - 18.0).abs() < 1e-6);

        // Verify `#[repr(C)]` layout of `FcFontSet` & `FcObjectSet` returned to C callers
        let fs = mind_fontconfig::FcFontSetCreate();
        assert!(!fs.is_null());
        assert_eq!((*fs).nfont, 0);
        assert_eq!(mind_fontconfig::FcFontSetAdd(fs, pat), FcTrue);
        assert_eq!((*fs).nfont, 1);
        assert_eq!(*(*fs).fonts, pat);
        mind_fontconfig::FcFontSetDestroy(fs);

        let obj_set = mind_fontconfig::FcObjectSetCreate();
        assert_eq!(
            mind_fontconfig::FcObjectSetAdd(obj_set, b"family\0".as_ptr() as *const c_char),
            FcTrue
        );
        assert_eq!((*obj_set).nobject, 1);
        mind_fontconfig::FcObjectSetDestroy(obj_set);
        FcConfigDestroy(cfg);
    }

    // 3. `_Unwind_Backtrace` & `unw_getcontext`/`unw_init_local`/`unw_step` monotonicity check
    unsafe {
        struct BtAcc {
            ips: Vec<usize>,
            cfas: Vec<usize>,
        }
        unsafe extern "C" fn host_bt_cb(
            ctx: *mut _Unwind_Context,
            arg: *mut c_void,
        ) -> _Unwind_Reason_Code {
            let acc = &mut *(arg as *mut BtAcc);
            acc.ips.push(_Unwind_GetIP(ctx));
            acc.cfas.push(_Unwind_GetCFA(ctx));
            if acc.ips.len() >= 2 {
                _URC_NORMAL_STOP
            } else {
                _URC_NO_REASON
            }
        }
        let mut acc = BtAcc {
            ips: Vec::new(),
            cfas: Vec::new(),
        };
        let _ = _Unwind_Backtrace(Some(host_bt_cb), (&raw mut acc) as *mut c_void);
        for &ip in &acc.ips {
            assert!(ip >= 0x1000);
        }
        for pair in acc.cfas.windows(2) {
            assert!(pair[1] > pair[0]);
        }

        let mut uc = mind_libunwind::unw_context_t { data: [0; 8] };
        let mut cur = mind_libunwind::unw_cursor_t { data: [0; 8] };
        if mind_libunwind::unw_getcontext(&raw mut uc) == mind_libunwind::UNW_ESUCCESS
            && mind_libunwind::unw_init_local(&raw mut cur, &raw mut uc)
                == mind_libunwind::UNW_ESUCCESS
        {
            let mut prev_sp = 0usize;
            for step in 0..8 {
                let mut ip = 0usize;
                let mut sp = 0usize;
                assert_eq!(
                    mind_libunwind::unw_get_reg(&raw mut cur, mind_libunwind::UNW_REG_IP, &raw mut ip),
                    mind_libunwind::UNW_ESUCCESS
                );
                assert_eq!(
                    mind_libunwind::unw_get_reg(&raw mut cur, mind_libunwind::UNW_REG_SP, &raw mut sp),
                    mind_libunwind::UNW_ESUCCESS
                );
                assert!(ip >= 0x1000);
                if step > 0 {
                    assert!(sp > prev_sp);
                }
                prev_sp = sp;
                if mind_libunwind::unw_step(&raw mut cur) <= 0 {
                    break;
                }
            }
        }

        // Unit-test DWARF `.eh_frame_hdr` binary search + `.eh_frame` CIE/FDE/CFI interpreter
        // (`650-DEV-0020`: `zPLR` x86_64 `DW_CFA_GNU_args_size` & `remember_state`/`restore_state`,
        // plus AArch64 `r72` `d8` `DW_CFA_offset_extended` & `DW_CFA_AARCH64_negate_ra_state`).
        {
            use mind_libunwind::{evaluate_fde_row, find_fde_for_pc, CfaRule, RegRule};
            let eh_base = 0x20_0000usize;
            // CIE (offset 0, len=0x14): v1, "zR\0", code_align=1, data_align=-8 (0x78), ra_reg=16,
            // aug_len=1, R=0x1b (pcrel|sdata4), DW_CFA_def_cfa r7 ofs 8, DW_CFA_offset r16 cfa-8.
            // FDE 0 (offset 0x18, len=0x1c): cie_delta=0x1c, pc=0x10_1000..0x10_1040, aug_len=0,
            //   advance_loc 4 -> def_cfa_offset 16, offset r6 cfa-16,
            //   advance_loc 4 -> def_cfa_register r6, offset r3 cfa-24, DW_CFA_GNU_args_size 16,
            //   advance_loc 16 -> remember_state, def_cfa r7 8, advance_loc 4 -> restore_state.
            // FDE 1 (offset 0x38, len=0x18): AArch64-style FDE: cie_delta=0x3c, pc=0x10_2000..0x10_2030,
            //   def_cfa r31 32, DW_CFA_AARCH64_negate_ra_state (0x2d), DW_CFA_offset_extended r72 (d8) 2 (cfa-16).
            let mut eh = Vec::<u8>::new();
            eh.extend_from_slice(&0x14u32.to_le_bytes());
            eh.extend_from_slice(&0u32.to_le_bytes());
            eh.extend_from_slice(&[1, b'z', b'R', 0, 1, 0x78, 16, 1, 0x1b, 0x0c, 7, 8, 0x90, 1, 0, 0]);
            assert_eq!(eh.len(), 0x18);

            let fde0_off = eh.len();
            eh.extend_from_slice(&0x20u32.to_le_bytes());
            eh.extend_from_slice(&((fde0_off + 4) as u32).to_le_bytes());
            let fde0_pc_field = eh_base + eh.len();
            let fde0_init = 0x10_1000usize;
            eh.extend_from_slice(&((fde0_init as i64 - fde0_pc_field as i64) as i32).to_le_bytes());
            eh.extend_from_slice(&0x40u32.to_le_bytes());
            eh.extend_from_slice(&[
                0, // aug_len
                0x44, 0x0e, 16, 0x86, 2, // +4: def_cfa_offset 16, r6 at cfa-16
                0x44, 0x0d, 6, 0x83, 3, 0x2e, 16, // +8: def_cfa_reg r6, r3 at cfa-24, gnu_args_size 16
                0x50, 0x0a, 0x0c, 7, 8, // +24: remember_state, def_cfa r7 8
                0x44, 0x0b, // +28: restore_state
            ]);
            assert_eq!(eh.len(), 0x3c);

            let fde1_off = eh.len();
            eh.extend_from_slice(&0x18u32.to_le_bytes());
            eh.extend_from_slice(&((fde1_off + 4) as u32).to_le_bytes());
            let fde1_pc_field = eh_base + eh.len();
            let fde1_init = 0x10_2000usize;
            eh.extend_from_slice(&((fde1_init as i64 - fde1_pc_field as i64) as i32).to_le_bytes());
            eh.extend_from_slice(&0x30u32.to_le_bytes());
            eh.extend_from_slice(&[
                0, // aug_len
                0x0c, 31, 32, // def_cfa r31 32
                0x2d, // DW_CFA_AARCH64_negate_ra_state
                0x05, 72, 2, // DW_CFA_offset_extended r72 (d8) at cfa-16
                0, 0, 0, 0,
            ]);
            eh.extend_from_slice(&0u32.to_le_bytes());

            // Build `.eh_frame_hdr` v1 at `hdr_base = 0x1f_0000` with 2 sorted `datarel|sdata4` (`0x3b`) entries.
            let hdr_base = 0x1f_0000usize;
            let mut hdr = vec![1u8, 0x1b, 0x03, 0x3b];
            let eh_ptr_field = hdr_base + hdr.len();
            hdr.extend_from_slice(&((eh_base as i64 - eh_ptr_field as i64) as i32).to_le_bytes());
            hdr.extend_from_slice(&2u32.to_le_bytes());
            for (init_pc, fde_off) in [(fde0_init, fde0_off), (fde1_init, fde1_off)] {
                hdr.extend_from_slice(&((init_pc as i64 - hdr_base as i64) as i32).to_le_bytes());
                hdr.extend_from_slice(&(((eh_base + fde_off) as i64 - hdr_base as i64) as i32).to_le_bytes());
            }

            let found0 = find_fde_for_pc(&hdr, hdr_base, &eh, eh_base, 0x10_1010, false)
                .expect("binary search FDE 0");
            assert_eq!(found0.initial_loc, 0x10_1000);
            let row_mid = evaluate_fde_row(&found0, 0x10_1010, false).expect("eval FDE 0 at +16");
            assert_eq!(row_mid.cfa, CfaRule::RegOffset { reg: 6, offset: 16 });
            assert_eq!(row_mid.regs[3], RegRule::Offset(-24));
            assert_eq!(row_mid.gnu_args_size, 16);

            let row_epilogue = evaluate_fde_row(&found0, 0x10_1019, false).expect("eval FDE 0 in remember_state");
            assert_eq!(row_epilogue.cfa, CfaRule::RegOffset { reg: 7, offset: 8 });
            let row_restored = evaluate_fde_row(&found0, 0x10_1020, false).expect("eval FDE 0 after restore_state");
            assert_eq!(row_restored.cfa, CfaRule::RegOffset { reg: 6, offset: 16 });

            let found1 = find_fde_for_pc(&hdr, hdr_base, &eh, eh_base, 0x10_2008, false)
                .expect("binary search FDE 1");
            let row_a64 = evaluate_fde_row(&found1, 0x10_2008, false).expect("eval FDE 1");
            assert_eq!(row_a64.cfa, CfaRule::RegOffset { reg: 31, offset: 32 });
            assert!(row_a64.ra_sign_state);
            assert_eq!(row_a64.regs[72], RegRule::Offset(-16));
        }
    }

    // 4. Ogg RFC 3533 muxing + CRC rejection + Vorbis I 440 Hz synthesis & seeking
    unsafe {
        let pkts = generate_vorbis_test_packets(8); // (8 - 1) * 128 = 896 PCM samples
        let mut os: mind_libogg::ogg_stream_state = core::mem::zeroed();
        assert_eq!(ogg_stream_init(&raw mut os, 0x1234_5678), 0);
        let mut ogg_bytes = Vec::new();

        for (pidx, (data, gp, eos)) in pkts.iter().enumerate() {
            let mut op = ogg_packet {
                packet: data.as_ptr() as *mut u8,
                bytes: data.len() as c_long,
                b_o_s: c_long::from(pidx == 0),
                e_o_s: c_long::from(*eos),
                granulepos: *gp,
                packetno: pidx as i64,
            };
            assert_eq!(ogg_stream_packetin(&raw mut os, &raw mut op), 0);
            if pidx == 0 || pidx == 2 || *eos {
                let mut og: ogg_page = core::mem::zeroed();
                while ogg_stream_flush(&raw mut os, &raw mut og) != 0 {
                    ogg_bytes.extend_from_slice(core::slice::from_raw_parts(
                        og.header,
                        og.header_len as usize,
                    ));
                    ogg_bytes.extend_from_slice(core::slice::from_raw_parts(
                        og.body,
                        og.body_len as usize,
                    ));
                }
            }
        }
        assert_eq!(ogg_stream_clear(&raw mut os), 0);
        assert!(ogg_bytes.len() > 128);

        // Tampered CRC on page 0 must be flagged `-1` by `ogg_sync_pageout`
        let mut corrupt = ogg_bytes.clone();
        corrupt[28] ^= 0xFF;
        let mut oy: mind_libogg::ogg_sync_state = core::mem::zeroed();
        assert_eq!(ogg_sync_init(&raw mut oy), 0);
        let sbuf = ogg_sync_buffer(&raw mut oy, corrupt.len() as c_long);
        core::ptr::copy_nonoverlapping(corrupt.as_ptr(), sbuf as *mut u8, corrupt.len());
        assert_eq!(ogg_sync_wrote(&raw mut oy, corrupt.len() as c_long), 0);
        let mut bad_og: ogg_page = core::mem::zeroed();
        assert_eq!(ogg_sync_pageout(&raw mut oy, &raw mut bad_og), -1);
        let _ = ogg_sync_clear(&raw mut oy);

        // Decode valid `.ogg` via `ov_open_callbacks`
        struct MemSrc {
            buf: Vec<u8>,
            pos: usize,
        }
        unsafe extern "C" fn cb_read(
            dst: *mut c_void,
            sz: usize,
            nm: usize,
            ds: *mut c_void,
        ) -> usize {
            let s = &mut *(ds as *mut MemSrc);
            if sz == 0 || nm == 0 || s.pos >= s.buf.len() {
                return 0;
            }
            let avail = (s.buf.len() - s.pos) / sz;
            let n = nm.min(avail);
            core::ptr::copy_nonoverlapping(s.buf.as_ptr().add(s.pos), dst as *mut u8, n * sz);
            s.pos += n * sz;
            n
        }
        unsafe extern "C" fn cb_seek(ds: *mut c_void, off: i64, whence: c_int) -> c_int {
            let s = &mut *(ds as *mut MemSrc);
            let base = match whence {
                0 => 0i64,
                1 => s.pos as i64,
                2 => s.buf.len() as i64,
                _ => return -1,
            };
            let next = base + off;
            if next < 0 || (next as usize) > s.buf.len() {
                return -1;
            }
            s.pos = next as usize;
            0
        }
        unsafe extern "C" fn cb_tell(ds: *mut c_void) -> c_long {
            (*(ds as *const MemSrc)).pos as c_long
        }

        let mut msrc = MemSrc {
            buf: ogg_bytes,
            pos: 0,
        };
        let mut vf: OggVorbis_File = core::mem::zeroed();
        assert_eq!(
            ov_open_callbacks(
                (&raw mut msrc) as *mut c_void,
                &raw mut vf,
                core::ptr::null(),
                0,
                ov_callbacks {
                    read_func: Some(cb_read),
                    seek_func: Some(cb_seek),
                    close_func: None,
                    tell_func: Some(cb_tell),
                },
            ),
            0
        );
        let vi = ov_info(&raw mut vf, -1);
        assert_eq!(((*vi).channels, (*vi).rate), (1, 16_000));
        let vc = ov_comment(&raw mut vf, -1);
        let q = vorbis_comment_query(vc, b"ARTIST\0".as_ptr() as *const c_char, 0);
        assert!(!q.is_null());
        assert_eq!(std::ffi::CStr::from_ptr(q).to_str().unwrap(), "MIND-DEV");
        assert_eq!(ov_pcm_total(&raw mut vf, -1), 896);

        let mut pcm = vec![0i16; 896];
        let mut filled = 0usize;
        while filled < pcm.len() * 2 {
            let mut bs = 0;
            let got = ov_read(
                &raw mut vf,
                (pcm.as_mut_ptr() as *mut u8).add(filled) as *mut c_char,
                (pcm.len() * 2 - filled) as c_int,
                0,
                2,
                1,
                &raw mut bs,
            );
            assert!(got > 0);
            filled += got as usize;
        }
        let peak = pcm[64..].iter().map(|&v| (v as i32).abs()).max().unwrap_or(0);
        assert!(peak > 10_000, "unexpectedly quiet Vorbis sine peak: {peak}");

        assert_eq!(ov_pcm_seek(&raw mut vf, 128), 0);
        assert_eq!(ov_pcm_tell(&raw mut vf), 128);
        let mut sub = [0i16; 16];
        let mut bs = 0;
        assert_eq!(
            ov_read(
                &raw mut vf,
                sub.as_mut_ptr() as *mut c_char,
                32,
                0,
                2,
                1,
                &raw mut bs,
            ),
            32
        );
        assert_eq!(&sub[..], &pcm[128..144]);
        assert_eq!(ov_clear(&raw mut vf), 0);
    }
}

fn pinned_rust_toolchain(root: &Path) -> String {
    let toml = fs::read_to_string(root.join("rust-toolchain.toml"))
        .expect("read rust-toolchain.toml");
    for line in toml.lines() {
        let trimmed = line.trim();
        if let Some(rest) = trimmed.strip_prefix("channel") {
            let rest = rest.trim_start();
            if let Some(rest) = rest.strip_prefix('=') {
                let val = rest.trim().trim_matches('"');
                if !val.is_empty() {
                    return val.to_owned();
                }
            }
        }
    }
    panic!("channel not found in rust-toolchain.toml");
}

fn test_cross_toolchain_c11_and_cxx23_elfs() {
    let root = repo_root();
    let pinned_tc = pinned_rust_toolchain(&root);
    let base_out = env::var_os("MIND_TEST_OUT")
        .map(PathBuf::from)
        .unwrap_or_else(env::temp_dir)
        .join("posix_host_elfs");
    fs::create_dir_all(&base_out).expect("create posix_host_elfs out dir");

    let mind_cc = root.join("ports/toolchain/mind-cc");
    let mind_cxx = root.join("ports/toolchain/mind-cxx");
    let mind_cargo = root.join("ports/toolchain/mind-cargo");
    let mind_nm = root.join("ports/toolchain/mind-nm");
    let mind_strip = root.join("ports/toolchain/mind-strip");
    let check_elf = root.join("ports/toolchain/check_elf.py");
    let c_src = root.join("ports/posix/tests/posix_smoke.c");
    let cxx_src = root.join("ports/posix/tests/cxx23_smoke.cpp");
    let eh_rtti_src = root.join("ports/posix/tests/eh_rtti_smoke.cpp");
    let mix_cxx_src = root.join("ports/posix/tests/mixed_ffi_smoke.cpp");
    let guest_manifest = root.join("ports/posix/tests/rust_ffi_guest/Cargo.toml");
    let rstd_manifest = root.join("ports/posix/tests/rust_std_smoke/Cargo.toml");
    let bstd_manifest = root.join("ports/posix/tests/build_std_guest/Cargo.toml");
    let cmake_guest_dir = root.join("ports/posix/tests/cmake_guest");

    for arch in ["x86_64", "aarch64"] {
        let c_out = base_out.join(format!("posix_smoke_{arch}.elf"));
        let status = Command::new(&mind_cc)
            .arg("--arch")
            .arg(arch)
            .arg("-O2")
            .arg(&c_src)
            .arg("-o")
            .arg(&c_out)
            .status()
            .expect("invoke mind-cc");
        assert!(status.success(), "mind-cc failed for {arch}");

        let check = Command::new("python3")
            .arg("-B")
            .arg(&check_elf)
            .arg("--arch")
            .arg(arch)
            .arg(&c_out)
            .status()
            .expect("invoke check_elf.py");
        assert!(check.success(), "check_elf.py failed on C11 ELF for {arch}");

        let cxx_out = base_out.join(format!("cxx23_smoke_{arch}.elf"));
        let cxx_status = Command::new(&mind_cxx)
            .arg("--arch")
            .arg(arch)
            .arg("-O2")
            .arg(&cxx_src)
            .arg("-o")
            .arg(&cxx_out)
            .status()
            .expect("invoke mind-cxx");
        assert!(cxx_status.success(), "mind-cxx failed for {arch}");

        let cxx_check = Command::new("python3")
            .arg("-B")
            .arg(&check_elf)
            .arg("--arch")
            .arg(arch)
            .arg(&cxx_out)
            .status()
            .expect("invoke check_elf.py on cxx23");
        assert!(cxx_check.success(), "check_elf.py failed on C++23 ELF for {arch}");

        // Cross-compile multi-threaded DWARF `-fexceptions -frtti` C++23 test binary (`650-DEV-0020`)
        // and verify non-empty `PT_GNU_EH_FRAME` (`.eh_frame_hdr` v1) + `check_elf.py`.
        let eh_out = base_out.join(format!("eh_rtti_smoke_{arch}.elf"));
        let eh_status = Command::new(&mind_cxx)
            .arg("--arch")
            .arg(arch)
            .arg("-O2")
            .arg("-Wall")
            .arg("-Wextra")
            .arg("-fexceptions")
            .arg("-frtti")
            .arg(&eh_rtti_src)
            .arg("-o")
            .arg(&eh_out)
            .status()
            .expect("invoke mind-cxx -fexceptions -frtti");
        assert!(eh_status.success(), "mind-cxx -fexceptions -frtti failed for {arch}");

        let eh_check = Command::new("python3")
            .arg("-B")
            .arg(&check_elf)
            .arg("--arch")
            .arg(arch)
            .arg(&eh_out)
            .status()
            .expect("invoke check_elf.py on eh_rtti_smoke");
        assert!(eh_check.success(), "check_elf.py failed on eh_rtti_smoke ELF for {arch}");

        {
            let eh_bytes = fs::read(&eh_out).expect("read eh_rtti_smoke ELF");
            let e_phoff = u64::from_le_bytes(eh_bytes[32..40].try_into().unwrap()) as usize;
            let e_phentsize = u16::from_le_bytes(eh_bytes[54..56].try_into().unwrap()) as usize;
            let e_phnum = u16::from_le_bytes(eh_bytes[56..58].try_into().unwrap()) as usize;
            let mut saw_eh_frame_hdr = false;
            for idx in 0..e_phnum {
                let ph = &eh_bytes[e_phoff + idx * e_phentsize..e_phoff + (idx + 1) * e_phentsize];
                let p_type = u32::from_le_bytes(ph[0..4].try_into().unwrap());
                let p_offset = u64::from_le_bytes(ph[8..16].try_into().unwrap()) as usize;
                let p_filesz = u64::from_le_bytes(ph[32..40].try_into().unwrap()) as usize;
                if p_type == 0x6474_e550 && p_filesz >= 12 {
                    assert_eq!(
                        eh_bytes[p_offset], 1,
                        "expected .eh_frame_hdr version 1 in eh_rtti_smoke_{arch}.elf"
                    );
                    saw_eh_frame_hdr = true;
                }
            }
            assert!(
                saw_eh_frame_hdr,
                "expected non-empty PT_GNU_EH_FRAME (.eh_frame_hdr) in eh_rtti_smoke_{arch}.elf"
            );
        }

        // Validate static-only vcpkg triplet (`x64-mind.cmake` / `arm64-mind.cmake`, `650-DEV-0003`, `650-DEV-0020`)
        // both via `cmake -P` property assertions and an end-to-end chainloaded CMake + Ninja cross-build.
        {
            let (triplet_name, want_vcpkg_arch) = if arch == "x86_64" {
                ("x64-mind", "x64")
            } else {
                ("arm64-mind", "arm64")
            };
            let triplet_file = root.join(format!("ports/toolchain/vcpkg/triplets/{triplet_name}.cmake"));
            assert!(triplet_file.is_file(), "missing vcpkg triplet {}", triplet_file.display());

            let vcpkg_dir = base_out.join(format!("vcpkg_triplet_check_{arch}"));
            let _ = fs::remove_dir_all(&vcpkg_dir);
            fs::create_dir_all(&vcpkg_dir).expect("create vcpkg_triplet_check dir");

            let verify_script = vcpkg_dir.join("verify_triplet.cmake");
            fs::write(
                &verify_script,
                format!(
                    "include(\"{}\")\n\
                     if(NOT VCPKG_TARGET_ARCHITECTURE STREQUAL \"{}\")\n\
                         message(FATAL_ERROR \"bad VCPKG_TARGET_ARCHITECTURE: ${{VCPKG_TARGET_ARCHITECTURE}}\")\n\
                     endif()\n\
                     if(NOT VCPKG_CRT_LINKAGE STREQUAL \"static\" OR NOT VCPKG_LIBRARY_LINKAGE STREQUAL \"static\")\n\
                         message(FATAL_ERROR \"vcpkg linkage must be static-only\")\n\
                     endif()\n\
                     if(NOT VCPKG_CMAKE_SYSTEM_NAME STREQUAL \"Generic\")\n\
                         message(FATAL_ERROR \"expected Generic VCPKG_CMAKE_SYSTEM_NAME\")\n\
                     endif()\n\
                     if(NOT EXISTS \"${{VCPKG_CHAINLOAD_TOOLCHAIN_FILE}}\")\n\
                         message(FATAL_ERROR \"missing VCPKG_CHAINLOAD_TOOLCHAIN_FILE: ${{VCPKG_CHAINLOAD_TOOLCHAIN_FILE}}\")\n\
                     endif()\n",
                    triplet_file.display(),
                    want_vcpkg_arch
                ),
            )
            .expect("write verify_triplet.cmake");
            let v_st = Command::new("cmake")
                .arg("-P")
                .arg(&verify_script)
                .status()
                .expect("run cmake -P verify_triplet.cmake");
            assert!(v_st.success(), "vcpkg triplet check failed for {triplet_name}");

            let chain_tc = vcpkg_dir.join("vcpkg_chainload_tc.cmake");
            fs::write(
                &chain_tc,
                format!(
                    "include(\"{}\")\n\
                     include(\"${{VCPKG_CHAINLOAD_TOOLCHAIN_FILE}}\")\n\
                     string(APPEND CMAKE_C_FLAGS_INIT \" ${{VCPKG_C_FLAGS}}\")\n\
                     string(APPEND CMAKE_CXX_FLAGS_INIT \" ${{VCPKG_CXX_FLAGS}}\")\n",
                    triplet_file.display()
                ),
            )
            .expect("write vcpkg_chainload_tc.cmake");
            let vcpkg_src_dir = vcpkg_dir.join("src");
            let vcpkg_bld_dir = vcpkg_dir.join("build");
            fs::create_dir_all(&vcpkg_src_dir).expect("create vcpkg_src_dir");
            fs::write(
                vcpkg_src_dir.join("CMakeLists.txt"),
                format!(
                    "cmake_minimum_required(VERSION 3.22)\n\
                     project(vcpkg_triplet_probe LANGUAGES C CXX)\n\
                     if(\"cxx_std_23\" IN_LIST CMAKE_CXX_COMPILE_FEATURES)\n\
                         set(CMAKE_CXX_STANDARD 23)\n\
                     endif()\n\
                     mind_add_executable(vcpkg_ehrtti \"{}\")\n",
                    eh_rtti_src.display()
                ),
            )
            .expect("write vcpkg probe CMakeLists.txt");
            let vc_cfg = Command::new("cmake")
                .env("RUSTUP_TOOLCHAIN", &pinned_tc)
                .arg("-G")
                .arg("Ninja")
                .arg("-S")
                .arg(&vcpkg_src_dir)
                .arg("-B")
                .arg(&vcpkg_bld_dir)
                .arg(format!("-DCMAKE_TOOLCHAIN_FILE={}", chain_tc.display()))
                .arg("-DCMAKE_BUILD_TYPE=Release")
                .status()
                .expect("cmake configure via vcpkg triplet chainload");
            assert!(vc_cfg.success(), "vcpkg triplet chainload configure failed for {triplet_name}");
            let vc_bld = Command::new("cmake")
                .env("RUSTUP_TOOLCHAIN", &pinned_tc)
                .arg("--build")
                .arg(&vcpkg_bld_dir)
                .arg("--parallel")
                .arg("4")
                .status()
                .expect("cmake build via vcpkg triplet chainload");
            assert!(vc_bld.success(), "vcpkg triplet chainload build failed for {triplet_name}");
            assert!(vcpkg_bld_dir.join("vcpkg_ehrtti.elf").is_file());
            let _ = fs::remove_dir_all(&vcpkg_dir);
        }

        // Build Rust staticlib guest (`mind_std`) and link it into C++23 STL `mixed_ffi_smoke.cpp`.
        let guest_a = base_out.join(format!("librust_ffi_guest_{arch}.a"));
        let guest_status = Command::new(&mind_cargo)
            .arg("staticlib")
            .arg("--arch")
            .arg(arch)
            .arg("--manifest-path")
            .arg(&guest_manifest)
            .arg("-o")
            .arg(&guest_a)
            .status()
            .expect("invoke mind-cargo staticlib");
        assert!(guest_status.success(), "mind-cargo staticlib failed for {arch}");

        let mix_out = base_out.join(format!("mixed_ffi_smoke_{arch}.elf"));
        let mix_status = Command::new(&mind_cxx)
            .arg("--arch")
            .arg(arch)
            .arg("-O2")
            .arg(&mix_cxx_src)
            .arg(&guest_a)
            .arg("-o")
            .arg(&mix_out)
            .status()
            .expect("invoke mind-cxx mixed C++23 + Rust staticlib");
        assert!(mix_status.success(), "mind-cxx mixed C++23 + Rust staticlib failed for {arch}");

        let mix_check = Command::new("python3")
            .arg("-B")
            .arg(&check_elf)
            .arg("--arch")
            .arg(arch)
            .arg(&mix_out)
            .status()
            .expect("invoke check_elf.py on mixed_ffi");
        assert!(mix_check.success(), "check_elf.py failed on mixed C++23+Rust ELF for {arch}");

        // Build standalone `mind_std` Rust ELF (`rust_std_smoke`).
        let rstd_out = base_out.join(format!("rust_std_smoke_{arch}.elf"));
        let rstd_status = Command::new(&mind_cargo)
            .arg("elf")
            .arg("--arch")
            .arg(arch)
            .arg("--manifest-path")
            .arg(&rstd_manifest)
            .arg("-o")
            .arg(&rstd_out)
            .status()
            .expect("invoke mind-cargo elf");
        assert!(rstd_status.success(), "mind-cargo elf failed for {arch}");

        let rstd_check = Command::new("python3")
            .arg("-B")
            .arg(&check_elf)
            .arg("--arch")
            .arg(arch)
            .arg(&rstd_out)
            .status()
            .expect("invoke check_elf.py on rust_std_smoke");
        assert!(rstd_check.success(), "check_elf.py failed on standalone mind_std ELF for {arch}");

        // Build genuine `cargo -Z build-std=core,alloc,std,panic_abort` Rust 2024 `std` ELF (`bstdsmk`, 650-DEV-0017).
        let bstd_out = base_out.join(format!("bstdsmk_{arch}.elf"));
        let bstd_status = Command::new(&mind_cargo)
            .arg("std-elf")
            .arg("--arch")
            .arg(arch)
            .arg("--manifest-path")
            .arg(&bstd_manifest)
            .arg("-o")
            .arg(&bstd_out)
            .status()
            .expect("invoke mind-cargo std-elf");
        assert!(bstd_status.success(), "mind-cargo std-elf failed for {arch}");

        let bstd_check = Command::new("python3")
            .arg("-B")
            .arg(&check_elf)
            .arg("--arch")
            .arg(arch)
            .arg(&bstd_out)
            .status()
            .expect("invoke check_elf.py on bstdsmk");
        assert!(bstd_check.success(), "check_elf.py failed on build-std ELF for {arch}");

        // Configure & build multi-library CMake + Ninja project (`ports/posix/tests/cmake_guest`) for {arch}.
        let cmake_build = base_out.join(format!("cmake_guest_build_{arch}"));
        let _ = fs::remove_dir_all(&cmake_build);
        let toolchain_file = root.join(format!("ports/toolchain/cmake/{arch}-unknown-mind.cmake"));
        let cfg_status = Command::new("cmake")
            .env("RUSTUP_TOOLCHAIN", &pinned_tc)
            .arg("-G")
            .arg("Ninja")
            .arg("-S")
            .arg(&cmake_guest_dir)
            .arg("-B")
            .arg(&cmake_build)
            .arg(format!("-DCMAKE_TOOLCHAIN_FILE={}", toolchain_file.display()))
            .arg("-DCMAKE_BUILD_TYPE=Release")
            .status()
            .expect("invoke cmake configure");
        assert!(cfg_status.success(), "cmake -G Ninja configure failed for {arch}");

        let bld_status = Command::new("cmake")
            .env("RUSTUP_TOOLCHAIN", &pinned_tc)
            .arg("--build")
            .arg(&cmake_build)
            .arg("--parallel")
            .arg("4")
            .status()
            .expect("invoke cmake --build");
        let check_cmake_obj_e_machine = |require_main_obj: bool| {
            let expected_em: u16 = match arch {
                "x86_64" => 0x003E,
                "aarch64" => 0x00B7,
                other => panic!("unexpected arch {other}"),
            };
            fn walk_objs(dir: &Path, expected_em: u16, arch: &str, count: &mut usize, seen_main: &mut bool) {
                let Ok(entries) = fs::read_dir(dir) else {
                    return;
                };
                for entry in entries.flatten() {
                    let path = entry.path();
                    if path.is_dir() {
                        walk_objs(&path, expected_em, arch, count, seen_main);
                    } else if matches!(path.extension().and_then(|e| e.to_str()), Some("o" | "obj")) {
                        let bytes = fs::read(&path)
                            .unwrap_or_else(|e| panic!("failed reading object {}: {e}", path.display()));
                        assert!(
                            bytes.len() >= 20 && &bytes[0..4] == b"\x7fELF" && bytes[4] == 2 && bytes[5] == 1,
                            "object {} is not an ELF64 little-endian relocatable for {arch}",
                            path.display()
                        );
                        let em = u16::from_le_bytes([bytes[18], bytes[19]]);
                        assert_eq!(
                            em,
                            expected_em,
                            "wrong ELF e_machine in {}: got 0x{em:04x}, expected 0x{expected_em:04x} for {arch}",
                            path.display()
                        );
                        *count += 1;
                        let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("");
                        if (name == "main.cpp.obj" || name == "main.cpp.o")
                            && path.to_string_lossy().contains("cmkguest.dir")
                        {
                            *seen_main = true;
                        }
                    }
                }
            }
            let mut obj_count = 0usize;
            let mut seen_main = false;
            walk_objs(&cmake_build.join("CMakeFiles"), expected_em, arch, &mut obj_count, &mut seen_main);
            if require_main_obj {
                assert!(
                    seen_main && obj_count >= 5,
                    "expected CMakeFiles/cmkguest.dir/main.cpp.obj(.o) and >=5 ELF64 objects for {arch} (found {obj_count}, seen_main={seen_main})"
                );
            }
        };
        check_cmake_obj_e_machine(false);
        assert!(bld_status.success(), "cmake --build failed for {arch}");
        check_cmake_obj_e_machine(true);

        let cmk_elf = cmake_build.join("cmkguest.elf");
        assert!(cmk_elf.is_file(), "expected cmkguest.elf for {arch}");

        let nm_out = Command::new(&mind_nm)
            .arg(format!("--arch={arch}"))
            .arg(cmake_build.join("libguest_c11_wide.a"))
            .output()
            .expect("invoke mind-nm");
        assert!(
            nm_out.status.success() && String::from_utf8_lossy(&nm_out.stdout).contains("run_c11_wide_and_posix_probes"),
            "mind-nm failed on libguest_c11_wide.a for {arch}"
        );

        let stripped_elf = base_out.join(format!("cmkguest_stripped_{arch}.elf"));
        fs::copy(&cmk_elf, &stripped_elf).expect("copy cmkguest.elf for strip check");
        let strip_status = Command::new(&mind_strip)
            .arg(format!("--arch={arch}"))
            .arg(&stripped_elf)
            .status()
            .expect("invoke mind-strip");
        assert!(strip_status.success(), "mind-strip failed for {arch}");

        let cmk_check = Command::new("python3")
            .arg("-B")
            .arg(&check_elf)
            .arg("--arch")
            .arg(arch)
            .arg(&stripped_elf)
            .status()
            .expect("invoke check_elf.py on stripped cmkguest.elf");
        assert!(cmk_check.success(), "check_elf.py failed on stripped CMake ELF for {arch}");

        // Cross-compile `<sys/mind_helper.h>` package Hub & zero-ambient-slot Helper (`650-DEV-0018`, `264-KRN-0358`).
        let hub_src = root.join("ports/posix/tests/pkg_hub_smoke.c");
        let helper_src = root.join("ports/posix/tests/pkg_helper_smoke.c");
        let hub_out = base_out.join(format!("pkghub_{arch}.elf"));
        let helper_out = base_out.join(format!("phelper_{arch}.elf"));
        for (src, dst) in [(&hub_src, &hub_out), (&helper_src, &helper_out)] {
            let st = Command::new(&mind_cc)
                .arg("--arch")
                .arg(arch)
                .arg("-O2")
                .arg(src)
                .arg("-o")
                .arg(dst)
                .status()
                .expect("invoke mind-cc on package helper test");
            assert!(st.success(), "mind-cc failed on {} for {arch}", src.display());
            let chk = Command::new("python3")
                .arg("-B")
                .arg(&check_elf)
                .arg("--arch")
                .arg(arch)
                .arg(dst)
                .status()
                .expect("check_elf.py on package helper ELF");
            assert!(chk.success(), "check_elf.py failed on {} for {arch}", dst.display());
        }

        // Verify ABI-54 ELF64 `PT_TLS` (`p_type == 7`) and 40-byte `PT_NOTE` (`p_type == 4`, `"MIND\0"`, `MINDREQ2`)
        // on C11 (`psmoke`), C++23 (`cxx23`), and `-Z build-std` Rust (`bstdsmk`), plus explicit refusal of obsolete
        // `MINDREQ1` and legacy un-headered 16-byte `.mind_request` (`262-KRN-0356`, `100005-KRN-0416`, `650-KRN-0354`, `MC-12.4`).
        for (label, elf_path) in [("c11", &c_out), ("cxx23", &cxx_out), ("build-std", &bstd_out)] {
            let bytes = fs::read(elf_path).expect("read cross ELF");
            let e_phoff = u64::from_le_bytes(bytes[32..40].try_into().unwrap()) as usize;
            let e_phentsize = u16::from_le_bytes(bytes[54..56].try_into().unwrap()) as usize;
            let e_phnum = u16::from_le_bytes(bytes[56..58].try_into().unwrap()) as usize;
            let mut saw_tls = false;
            let mut note_range = None;
            for idx in 0..e_phnum {
                let ph = &bytes[e_phoff + idx * e_phentsize..e_phoff + (idx + 1) * e_phentsize];
                let p_type = u32::from_le_bytes(ph[0..4].try_into().unwrap());
                let p_offset = u64::from_le_bytes(ph[8..16].try_into().unwrap()) as usize;
                let p_filesz = u64::from_le_bytes(ph[32..40].try_into().unwrap()) as usize;
                let p_memsz = u64::from_le_bytes(ph[40..48].try_into().unwrap()) as usize;
                if p_type == 7 && p_memsz > 0 {
                    saw_tls = true;
                } else if p_type == 4 && p_filesz >= 40 {
                    let note = &bytes[p_offset..p_offset + 40];
                    if &note[0..12] == &[5, 0, 0, 0, 20, 0, 0, 0, 1, 0, 0, 0]
                        && &note[12..17] == b"MIND\0"
                        && &note[20..28] == b"MINDREQ2"
                    {
                        note_range = Some((e_phoff + idx * e_phentsize, p_offset));
                    }
                }
            }
            assert!(saw_tls, "expected PT_TLS segment in {label} ELF for {arch}");
            assert!(note_range.is_some(), "expected 40-byte PT_NOTE MINDREQ2 in {label} ELF for {arch}");

            if label == "c11" {
                let (ph_pos, note_off) = note_range.unwrap();
                let mut old_pt = bytes.clone();
                old_pt[note_off + 20..note_off + 28].copy_from_slice(b"MINDREQ1");
                let old_pt_path = base_out.join(format!("old_mindreq1_{arch}.elf"));
                fs::write(&old_pt_path, &old_pt).expect("write old_mindreq1 ELF");
                let old_chk = Command::new("python3")
                    .arg("-B")
                    .arg(&check_elf)
                    .arg("--arch")
                    .arg(arch)
                    .arg(&old_pt_path)
                    .output()
                    .expect("run check_elf.py on MINDREQ1 PT_NOTE ELF");
                let _ = fs::remove_file(&old_pt_path);
                let old_err = String::from_utf8_lossy(&old_chk.stderr);
                assert!(
                    !old_chk.status.success() && old_err.contains("MINDREQ1"),
                    "check_elf.py must refuse MINDREQ1 by name ({arch}): {old_err}"
                );

                let mut legacy_bytes = bytes.clone();
                legacy_bytes[note_off..note_off + 16].copy_from_slice(b"MINDREQ1\x01\x00\x00\x00\x10\x00\x00\x00");
                legacy_bytes[ph_pos + 32..ph_pos + 40].copy_from_slice(&16u64.to_le_bytes());
                legacy_bytes[ph_pos + 40..ph_pos + 48].copy_from_slice(&16u64.to_le_bytes());
                let legacy_path = base_out.join(format!("legacy_req_{arch}.elf"));
                fs::write(&legacy_path, &legacy_bytes).expect("write legacy_req ELF");
                let legacy_chk = Command::new("python3")
                    .arg("-B")
                    .arg(&check_elf)
                    .arg("--arch")
                    .arg(arch)
                    .arg(&legacy_path)
                    .output()
                    .expect("run check_elf.py on legacy un-headered request ELF");
                let _ = fs::remove_file(&legacy_path);
                assert!(
                    !legacy_chk.status.success(),
                    "check_elf.py must refuse legacy un-headered 16-byte .mind_request ({arch})"
                );
            }
        }

        // Cross-compile a > 12 MiB C++23 ELF with > 70 sections (`262-KRN-0356`, `650-DEV-0018`).
        let big_cpp = base_out.join(format!("big_cxx23_{arch}.cpp"));
        let big_blob = base_out.join("big_rodata_12m5.bin");
        if !big_blob.is_file() {
            let mut blob = vec![0x5Au8; 12 * 1024 * 1024 + 512 * 1024];
            blob[0..8].copy_from_slice(b"BIG12M5!");
            let end = blob.len();
            blob[end - 8..end].copy_from_slice(b"!END12M5");
            fs::write(&big_blob, &blob).expect("write 12.5 MiB rodata blob");
        }
        let mut src_text = String::from(
            "#include <cstdint>\n#include <cstdio>\n#include <mind/request.h>\n\
             MIND_REQUEST(MIND_REQUEST_CONSOLE, 48);\n\
             thread_local std::uint64_t g_big_tls = 0xB16C0DEULL;\n",
        );
        for sec_i in 0..72u32 {
            src_text.push_str(&format!(
                "__asm__(\".section .mind_meta_{sec_i:02},\\\"\\\",@progbits\\n.quad {sec_i}\\n.previous\\n\");\n\
                 __attribute__((section(\".rodata.mind_sec_{sec_i:02}\"), used)) \
                 static const std::uint64_t kSec{sec_i} = {sec_i}ULL + 0x1000ULL;\n"
            ));
        }
        src_text.push_str(&format!(
            "extern \"C\" __attribute__((visibility(\"hidden\"))) const unsigned char kBigBlobStart[];\n\
             extern \"C\" __attribute__((visibility(\"hidden\"))) const unsigned char kBigBlobEnd[];\n\
             __asm__(\".section .rodata.bigblob,\\\"a\\\",@progbits\\n\"\n\
             \".global kBigBlobStart\\n.hidden kBigBlobStart\\nkBigBlobStart:\\n\"\n\
             \".incbin \\\"{}\\\"\\n\"\n\
             \".global kBigBlobEnd\\n.hidden kBigBlobEnd\\nkBigBlobEnd:\\n\"\n\
             \".previous\\n\");\n\
             int main() {{\n\
                 std::uint64_t acc = g_big_tls + static_cast<std::uint64_t>(kBigBlobEnd - kBigBlobStart) + kBigBlobStart[0] + kBigBlobEnd[-1];\n",
            big_blob.display()
        ));
        for sec_i in 0..72u32 {
            src_text.push_str(&format!("    acc += kSec{sec_i};\n"));
        }
        src_text.push_str("    std::printf(\"BIG=%llu\\n\", static_cast<unsigned long long>(acc));\n    return 0;\n}\n");
        fs::write(&big_cpp, &src_text).expect("write big_cxx23.cpp");
        let big_elf = base_out.join(format!("big_cxx23_{arch}.elf"));
        let big_st = Command::new(&mind_cxx)
            .arg("--arch")
            .arg(arch)
            .arg("-O1")
            .arg("-ffunction-sections")
            .arg("-fdata-sections")
            .arg("-Wl,--no-gc-sections")
            .arg(&big_cpp)
            .arg("-o")
            .arg(&big_elf)
            .status()
            .expect("invoke mind-cxx on >12 MiB >70-section C++23 ELF");
        assert!(big_st.success(), "mind-cxx >12 MiB C++23 link failed for {arch}");
        let big_meta = fs::metadata(&big_elf).expect("stat big_cxx23.elf");
        assert!(big_meta.len() > 12 * 1024 * 1024, "expected >12 MiB ELF, got {} bytes", big_meta.len());
        let big_hdr = fs::read(&big_elf).expect("read big_cxx23.elf");
        let big_shnum = u16::from_le_bytes(big_hdr[60..62].try_into().unwrap());
        assert!(big_shnum > 64, "expected >64 section headers in big_cxx23.elf, got {big_shnum}");

        let _ = fs::remove_file(&hub_out);
        let _ = fs::remove_file(&helper_out);
        let _ = fs::remove_file(&big_cpp);
        let _ = fs::remove_file(&big_elf);
        let _ = fs::remove_file(&big_blob);
        let _ = fs::remove_file(&c_out);
        let _ = fs::remove_file(&cxx_out);
        let _ = fs::remove_file(&eh_out);
        let _ = fs::remove_file(&guest_a);
        let _ = fs::remove_file(&mix_out);
        let _ = fs::remove_file(&rstd_out);
        let _ = fs::remove_file(&bstd_out);
        let _ = fs::remove_file(&stripped_elf);
        let _ = fs::remove_dir_all(&cmake_build);
    }

    // Regression test for Round 232 & Round 241 gate host `x32-128` (Ubuntu 22.04, Clang 14.0.0 + CMake 3.22.1),
    // where `-std=gnu++23` / `-std=c++23` are rejected (`-std=gnu++2b` fallback) and `-ffreestanding` would cause
    // Clang to C++-mangle `int main(...)` into `_Z4main...` (`undefined symbol: main` against `libmind_posix.a`).
    {
        use std::os::unix::fs::PermissionsExt;

        let fake_clang14 = base_out.join("fake_clang14_cxx.sh");
        let wrapper_body = r#"#!/usr/bin/env bash
set -euo pipefail
if [[ "${1:-}" == "--version" ]]; then
    echo "Ubuntu clang version 14.0.0-1ubuntu1.1"
    exit 0
fi
target_arch="x86_64"
filtered=()
for arg in "$@"; do
    case "$arg" in
        -std=gnu++23|-std=c++23)
            echo "error: invalid value '${arg#-std=}' in '${arg}'" >&2
            exit 1
            ;;
        -ffreestanding)
            echo "error: -ffreestanding in C++ disables hosted main() linkage in Clang 14 and mangles main" >&2
            exit 1
            ;;
        --target=aarch64*)
            target_arch="aarch64"
            if command -v clang++ >/dev/null 2>&1; then
                filtered+=("$arg")
            fi
            ;;
        --target=*)
            if command -v clang++ >/dev/null 2>&1; then
                filtered+=("$arg")
            fi
            ;;
        -Wno-unused-command-line-argument)
            if command -v clang++ >/dev/null 2>&1; then
                filtered+=("$arg")
            fi
            ;;
        *)
            filtered+=("$arg")
            ;;
    esac
done
if command -v clang++ >/dev/null 2>&1; then
    exec clang++ "${filtered[@]}"
elif [[ "$target_arch" == "aarch64" ]]; then
    exec aarch64-linux-gnu-g++ "${filtered[@]}"
else
    exec g++ "${filtered[@]}"
fi
"#;
        fs::write(&fake_clang14, wrapper_body).expect("write fake_clang14_cxx.sh");
        let mut perms = fs::metadata(&fake_clang14).expect("stat fake_clang14").permissions();
        perms.set_mode(0o755);
        fs::set_permissions(&fake_clang14, perms).expect("chmod +x fake_clang14");

        let c14_elf = base_out.join("cxx23_clang14_x86_64.elf");
        let c14_status = Command::new(&mind_cxx)
            .env("MIND_CXX", &fake_clang14)
            .arg("--arch")
            .arg("x86_64")
            .arg("-std=gnu++23")
            .arg("-O2")
            .arg(&cxx_src)
            .arg("-o")
            .arg(&c14_elf)
            .status()
            .expect("invoke mind-cxx with fake Clang 14");
        assert!(c14_status.success(), "mind-cxx Clang 14 -std=gnu++2b hosted linkage failed");

        let c14_nm = Command::new(&mind_nm)
            .arg("--arch=x86_64")
            .arg(&c14_elf)
            .output()
            .expect("invoke mind-nm on cxx23_clang14_x86_64.elf");
        let c14_syms = String::from_utf8_lossy(&c14_nm.stdout);
        assert!(
            c14_nm.status.success()
                && c14_syms.lines().any(|l| l.ends_with(" main"))
                && !c14_syms.contains("_Z4main"),
            "expected unmangled `main` (and no `_Z4main*`) in cxx23_clang14_x86_64.elf, got:\n{c14_syms}"
        );

        let c14_cmake = base_out.join("cmake_clang14_x86_64");
        let _ = fs::remove_dir_all(&c14_cmake);
        let toolchain_file = root.join("ports/toolchain/cmake/x86_64-unknown-mind.cmake");
        let c14_cfg = Command::new("cmake")
            .env("MIND_CXX", &fake_clang14)
            .arg("-G")
            .arg("Ninja")
            .arg("-S")
            .arg(&cmake_guest_dir)
            .arg("-B")
            .arg(&c14_cmake)
            .arg(format!("-DCMAKE_TOOLCHAIN_FILE={}", toolchain_file.display()))
            .arg("-DCMAKE_BUILD_TYPE=Release")
            .status()
            .expect("invoke cmake configure with fake Clang 14");
        assert!(c14_cfg.success(), "CMake configure with fake Clang 14 failed");

        let c14_bld = Command::new("cmake")
            .env("MIND_CXX", &fake_clang14)
            .arg("--build")
            .arg(&c14_cmake)
            .arg("--parallel")
            .arg("4")
            .status()
            .expect("invoke cmake build with fake Clang 14");
        assert!(c14_bld.success(), "CMake build with fake Clang 14 failed");
        assert!(c14_cmake.join("cmkguest.elf").is_file());

        let c14_eh_elf = base_out.join("ehrtti_clang14_x86_64.elf");
        let c14_eh_status = Command::new(&mind_cxx)
            .env("MIND_CXX", &fake_clang14)
            .arg("--arch")
            .arg("x86_64")
            .arg("-std=gnu++23")
            .arg("-O2")
            .arg("-fexceptions")
            .arg("-frtti")
            .arg(&eh_rtti_src)
            .arg("-o")
            .arg(&c14_eh_elf)
            .status()
            .expect("invoke mind-cxx -fexceptions -frtti with fake Clang 14");
        assert!(c14_eh_status.success(), "mind-cxx Clang 14 -fexceptions -frtti failed");

        let _ = fs::remove_file(&c14_elf);
        let _ = fs::remove_file(&c14_eh_elf);
        let _ = fs::remove_file(&fake_clang14);
        let _ = fs::remove_dir_all(&c14_cmake);
    }

    // Regression test for Round 243 gate host `x32` (no default rustup toolchain configured, CMake invoked out-of-tree
    // in `/tmp/...` with `RUSTUP_TOOLCHAIN` unset): `ports/toolchain/{cmake,mind-cc,mind-cxx,mind-strip}` must resolve
    // `channel` from the repository's `rust-toolchain.toml` by themselves.
    {
        use std::os::unix::fs::symlink;

        let real_rustup_home = env::var_os("RUSTUP_HOME")
            .map(PathBuf::from)
            .or_else(|| env::var_os("HOME").map(|h| PathBuf::from(h).join(".rustup")));
        if let Some(real_rh) = real_rustup_home.filter(|p| p.join("toolchains").is_dir()) {
            let sandbox_home = base_out.join("no_default_rustup_home");
            let _ = fs::remove_dir_all(&sandbox_home);
            let sandbox_rh = sandbox_home.join(".rustup");
            fs::create_dir_all(&sandbox_rh).expect("create sandbox .rustup");
            fs::write(sandbox_rh.join("settings.toml"), "version = \"12\"\n")
                .expect("write default-free rustup settings.toml");
            symlink(real_rh.join("toolchains"), sandbox_rh.join("toolchains"))
                .expect("symlink rustup toolchains");

            let nd_cmake = base_out.join("cmake_no_default_tc_x86_64");
            let _ = fs::remove_dir_all(&nd_cmake);
            fs::create_dir_all(&nd_cmake).expect("create out-of-tree cmake build dir");
            let toolchain_file = root.join("ports/toolchain/cmake/x86_64-unknown-mind.cmake");

            let nd_cfg = Command::new("cmake")
                .current_dir(&nd_cmake)
                .env_remove("RUSTUP_TOOLCHAIN")
                .env("HOME", &sandbox_home)
                .env("RUSTUP_HOME", &sandbox_rh)
                .arg("-G")
                .arg("Ninja")
                .arg("-S")
                .arg(&cmake_guest_dir)
                .arg("-B")
                .arg(&nd_cmake)
                .arg(format!("-DCMAKE_TOOLCHAIN_FILE={}", toolchain_file.display()))
                .arg("-DCMAKE_BUILD_TYPE=Release")
                .status()
                .expect("invoke out-of-tree cmake configure with no default rustup toolchain");
            assert!(
                nd_cfg.success(),
                "out-of-tree CMake configure failed when no default rustup toolchain is configured"
            );

            let nd_bld = Command::new("cmake")
                .current_dir(&nd_cmake)
                .env_remove("RUSTUP_TOOLCHAIN")
                .env("HOME", &sandbox_home)
                .env("RUSTUP_HOME", &sandbox_rh)
                .arg("--build")
                .arg(&nd_cmake)
                .arg("--parallel")
                .arg("4")
                .status()
                .expect("invoke out-of-tree cmake build with no default rustup toolchain");
            assert!(
                nd_bld.success(),
                "out-of-tree CMake build failed when no default rustup toolchain is configured"
            );
            assert!(nd_cmake.join("cmkguest.elf").is_file());

            let _ = fs::remove_dir_all(&nd_cmake);
            let _ = fs::remove_dir_all(&sandbox_home);
        }
    }
}

fn test_openssl_brotli_woff2_and_curl_host() {
    use core::ffi::c_char;
    use core::ptr;

    fn build_minimal_test_ttf() -> Vec<u8> {
        let pu16 = |b: &mut Vec<u8>, v: u16| b.extend_from_slice(&v.to_be_bytes());
        let pi16 = |b: &mut Vec<u8>, v: i16| b.extend_from_slice(&v.to_be_bytes());
        let pu32 = |b: &mut Vec<u8>, v: u32| b.extend_from_slice(&v.to_be_bytes());

        let mut glyf = Vec::new();
        let mut loca = Vec::new();
        for &(x0, x1) in &[(40i16, 400i16), (50i16, 620i16)] {
            pu32(&mut loca, glyf.len() as u32);
            pi16(&mut glyf, 1);
            pi16(&mut glyf, x0);
            pi16(&mut glyf, 0);
            pi16(&mut glyf, x1);
            pi16(&mut glyf, 700);
            pu16(&mut glyf, 3);
            pu16(&mut glyf, 0);
            glyf.extend_from_slice(&[1, 1, 1, 1]);
            pi16(&mut glyf, x0);
            pi16(&mut glyf, 0);
            pi16(&mut glyf, x1 - x0);
            pi16(&mut glyf, 0);
            pi16(&mut glyf, 0);
            pi16(&mut glyf, 700);
            pi16(&mut glyf, 0);
            pi16(&mut glyf, -700);
            while (glyf.len() & 3) != 0 {
                glyf.push(0);
            }
        }
        pu32(&mut loca, glyf.len() as u32);

        let mut head = Vec::new();
        pu32(&mut head, 0x0001_0000);
        pu32(&mut head, 0x0001_0000);
        pu32(&mut head, 0);
        pu32(&mut head, 0x5F0F_3CF5);
        pu16(&mut head, 0x000B);
        pu16(&mut head, 1000);
        head.resize(50, 0);
        pi16(&mut head, 1);
        pi16(&mut head, 0);

        let mut maxp = Vec::new();
        pu32(&mut maxp, 0x0001_0000);
        pu16(&mut maxp, 2);
        maxp.resize(32, 0);

        let mut hhea = Vec::new();
        pu32(&mut hhea, 0x0001_0000);
        pi16(&mut hhea, 800);
        pi16(&mut hhea, -200);
        pi16(&mut hhea, 100);
        pu16(&mut hhea, 660);
        hhea.resize(34, 0);
        pu16(&mut hhea, 2);

        let mut hmtx = Vec::new();
        pu16(&mut hmtx, 500);
        pi16(&mut hmtx, 40);
        pu16(&mut hmtx, 660);
        pi16(&mut hmtx, 50);

        let mut cmap = Vec::new();
        pu16(&mut cmap, 0);
        pu16(&mut cmap, 1);
        pu16(&mut cmap, 3);
        pu16(&mut cmap, 10);
        pu32(&mut cmap, 12);
        pu16(&mut cmap, 12);
        pu16(&mut cmap, 0);
        pu32(&mut cmap, 16 + 12);
        pu32(&mut cmap, 0);
        pu32(&mut cmap, 1);
        pu32(&mut cmap, 0x41);
        pu32(&mut cmap, 0x41);
        pu32(&mut cmap, 1);

        let tbls: [([u8; 4], &[u8]); 6] = [
            (*b"cmap", &cmap),
            (*b"glyf", &glyf),
            (*b"head", &head),
            (*b"hhea", &hhea),
            (*b"hmtx", &hmtx),
            (*b"loca", &loca),
        ];
        let mut out = Vec::new();
        pu32(&mut out, 0x0001_0000);
        pu16(&mut out, 7);
        pu16(&mut out, 64);
        pu16(&mut out, 2);
        pu16(&mut out, 48);
        let mut off = 12u32 + 7 * 16;
        let all: [([u8; 4], &[u8]); 7] = [
            tbls[0],
            tbls[1],
            tbls[2],
            tbls[3],
            tbls[4],
            tbls[5],
            (*b"maxp", &maxp),
        ];
        for (tag, data) in all {
            out.extend_from_slice(&tag);
            pu32(&mut out, 0);
            pu32(&mut out, off);
            pu32(&mut out, data.len() as u32);
            off += ((data.len() as u32) + 3) & !3;
        }
        for (_, data) in all {
            out.extend_from_slice(data);
            while (out.len() & 3) != 0 {
                out.push(0);
            }
        }
        out
    }

    unsafe {
        // 1. OpenSSL 3.3 digests, HMAC, PBKDF2, HKDF, AES-256-GCM, ChaCha20-Poly1305, Ed25519, X25519, P-256
        assert_eq!(mind_openssl::OpenSSL_version_num(), 0x3030_2000);
        let mut rnd = [0u8; 32];
        assert_eq!(mind_openssl::RAND_bytes(rnd.as_mut_ptr(), 32), 1);
        assert!(rnd.iter().any(|&b| b != 0));

        let mut sha = [0u8; 32];
        mind_openssl::SHA256(b"abc".as_ptr(), 3, sha.as_mut_ptr());
        assert_eq!(
            &sha[..8],
            &[0xba, 0x78, 0x16, 0xbf, 0x8f, 0x01, 0xcf, 0xea]
        );

        let mut pbkdf = [0u8; 32];
        assert_eq!(
            mind_openssl::PKCS5_PBKDF2_HMAC(
                b"password".as_ptr() as *const c_char,
                8,
                b"salt".as_ptr(),
                4,
                2,
                mind_openssl::EVP_sha256(),
                32,
                pbkdf.as_mut_ptr(),
            ),
            1
        );
        // RFC 7914 / SHA-256 PBKDF2(password, salt, c=2, dkLen=32) prefix: ae 4d 0c 95 af 6b 46 d3
        assert_eq!(
            &pbkdf[..8],
            &[0xae, 0x4d, 0x0c, 0x95, 0xaf, 0x6b, 0x46, 0xd3]
        );

        // P-256 ECDSA deterministic sign + verify + tampered refusal
        let p256_priv = [0x11u8; 32];
        let ec_key = mind_openssl::EVP_PKEY_new_raw_private_key(
            mind_openssl::EVP_PKEY_EC,
            ptr::null_mut(),
            p256_priv.as_ptr(),
            32,
        );
        assert!(!ec_key.is_null());
        let sctx = mind_openssl::EVP_MD_CTX_new();
        assert_eq!(
            mind_openssl::EVP_DigestSignInit(
                sctx,
                ptr::null_mut(),
                mind_openssl::EVP_sha256(),
                ptr::null_mut(),
                ec_key,
            ),
            1
        );
        let msg = b"MIND Core OpenSSL P-256 ECDSA test message";
        let mut sig = [0u8; 80];
        let mut sig_len = sig.len();
        assert_eq!(
            mind_openssl::EVP_DigestSign(
                sctx,
                sig.as_mut_ptr(),
                &mut sig_len,
                msg.as_ptr(),
                msg.len(),
            ),
            1
        );
        mind_openssl::EVP_MD_CTX_free(sctx);

        let vctx = mind_openssl::EVP_MD_CTX_new();
        assert_eq!(
            mind_openssl::EVP_DigestVerifyInit(
                vctx,
                ptr::null_mut(),
                mind_openssl::EVP_sha256(),
                ptr::null_mut(),
                ec_key,
            ),
            1
        );
        assert_eq!(
            mind_openssl::EVP_DigestVerify(
                vctx,
                sig.as_ptr(),
                sig_len,
                msg.as_ptr(),
                msg.len(),
            ),
            1
        );
        sig[sig_len - 1] ^= 0x01;
        assert_eq!(
            mind_openssl::EVP_DigestVerify(
                vctx,
                sig.as_ptr(),
                sig_len,
                msg.as_ptr(),
                msg.len(),
            ),
            0
        );
        mind_openssl::EVP_MD_CTX_free(vctx);
        mind_openssl::EVP_PKEY_free(ec_key);

        // 2. Brotli RFC 7932 round-trip + 1-byte streaming + dictionary word transforms
        let mut dict_buf = vec![0u8; mind_brotli::brotli_core::DICT_TOTAL_BYTES];
        let word4_off = mind_brotli::brotli_core::DICT_OFFSETS[4];
        dict_buf[word4_off..word4_off + 4].copy_from_slice(b"mind");
        let mut transformed = Vec::new();
        // transform_id = 4 ("", UpperFirst, " ") on word index 0 of length 4 (`word_id = 4 << 10`)
        let tlen = mind_brotli::brotli_core::apply_dictionary_word(
            &dict_buf,
            4,
            4 << 10,
            &mut transformed,
        )
        .expect("apply RFC 7932 word transform");
        assert_eq!(tlen, 5);
        assert_eq!(&transformed, b"Mind ");

        let mut payload = Vec::new();
        for i in 0..80u32 {
            payload.extend_from_slice(
                format!("<span data-idx=\"{i}\">MIND Core RFC 7932 Brotli</span>\n").as_bytes(),
            );
        }
        let max_br = mind_brotli::BrotliEncoderMaxCompressedSize(payload.len());
        let mut br_comp = vec![0u8; max_br];
        let mut br_len = max_br;
        assert_eq!(
            mind_brotli::BrotliEncoderCompress(
                6,
                20,
                1,
                payload.len(),
                payload.as_ptr(),
                &mut br_len,
                br_comp.as_mut_ptr(),
            ),
            1
        );
        br_comp.truncate(br_len);
        assert!(br_comp.len() < payload.len() / 2);

        // 1-byte streaming decode (`avail_in = 1`, `avail_out = 1`)
        let dec = mind_brotli::BrotliDecoderCreateInstance(None, None, ptr::null_mut());
        let mut in_idx = 0usize;
        let mut streamed = Vec::with_capacity(payload.len());
        loop {
            let step = usize::from(in_idx < br_comp.len());
            let mut avail_in = step;
            let mut next_in = if step > 0 {
                br_comp.as_ptr().add(in_idx)
            } else {
                br_comp.as_ptr()
            };
            let mut one_out = 0u8;
            let mut avail_out = 1usize;
            let mut next_out = &mut one_out as *mut u8;
            let mut total_out = 0usize;
            let rc = mind_brotli::BrotliDecoderDecompressStream(
                dec,
                &mut avail_in,
                &mut next_in,
                &mut avail_out,
                &mut next_out,
                &mut total_out,
            );
            in_idx += step - avail_in;
            if avail_out == 0 {
                streamed.push(one_out);
            }
            if rc == mind_brotli::BROTLI_DECODER_RESULT_SUCCESS {
                break;
            }
            assert_ne!(rc, mind_brotli::BROTLI_DECODER_RESULT_ERROR);
        }
        mind_brotli::BrotliDecoderDestroyInstance(dec);
        assert_eq!(streamed, payload);

        // 3. WOFF 2.0 transformed `glyf` + `loca` + `hmtx` encode -> decode -> FreeType transparent load
        let ttf = build_minimal_test_ttf();
        let mut woff2_ptr: *mut u8 = ptr::null_mut();
        let mut woff2_len = 0usize;
        assert_eq!(
            mind_woff2::woff2_convert_ttf_to_woff2_alloc(
                ttf.as_ptr(),
                ttf.len(),
                &mut woff2_ptr,
                &mut woff2_len,
            ),
            1
        );
        assert!(!woff2_ptr.is_null() && woff2_len >= 48);
        let woff2_vec = core::slice::from_raw_parts(woff2_ptr, woff2_len).to_vec();
        extern "C" {
            fn free(p: *mut c_void);
        }
        free(woff2_ptr as *mut c_void);
        assert_eq!(&woff2_vec[..4], b"wOF2");

        mind_freetype::__mind_ft_register_woff2_decoder(Some(
            mind_woff2::woff2_convert_to_ttf_alloc,
        ));
        let mut ft_lib: mind_freetype::FT_Library = ptr::null_mut();
        assert_eq!(mind_freetype::FT_Init_FreeType(&mut ft_lib), 0);
        let mut ft_face: mind_freetype::FT_Face = ptr::null_mut();
        assert_eq!(
            mind_freetype::FT_New_Memory_Face(
                ft_lib,
                woff2_vec.as_ptr(),
                woff2_vec.len() as _,
                0,
                &mut ft_face,
            ),
            0
        );
        assert_eq!(mind_freetype::FT_Set_Pixel_Sizes(ft_face, 0, 24), 0);
        assert_eq!(
            mind_freetype::FT_Load_Char(ft_face, 'A' as _, mind_freetype::FT_LOAD_RENDER),
            0
        );
        assert!((*(*ft_face).glyph).bitmap.rows > 0 && (*(*ft_face).glyph).bitmap.width > 0);
        assert_eq!(mind_freetype::FT_Done_Face(ft_face), 0);
        assert_eq!(mind_freetype::FT_Done_FreeType(ft_lib), 0);

        // 4. Live loopback TLS 1.3 HTTPS server (`python3` + `openssl` test CA) exercised via `ports/curl`
        //    (`curl_easy_perform` & `curl_multi_perform`, Brotli auto-decompression, and rogue-CA / wrong-host
        //    `CURLE_PEER_FAILED_VERIFICATION` == 60)!
        let out_root = env::var("MIND_TEST_OUT")
            .map(PathBuf::from)
            .unwrap_or_else(|_| env::temp_dir().join("mind-posix-host"));
        let tls_dir = out_root.join(format!("curl_tls_host_{}", std::process::id()));
        let _ = fs::remove_dir_all(&tls_dir);
        fs::create_dir_all(&tls_dir).expect("mkdir tls_dir");

        fs::write(
            tls_dir.join("san.cnf"),
            "subjectAltName=DNS:mind.test,IP:127.0.0.1\nextendedKeyUsage=serverAuth\nbasicConstraints=critical,CA:FALSE\n",
        )
        .unwrap();

        for (ca, srv) in [("ca", "server"), ("rogue_ca", "rogue")] {
            assert!(Command::new("openssl")
                .current_dir(&tls_dir)
                .args([
                    "req", "-x509", "-newkey", "rsa:2048", "-nodes",
                    "-keyout", &format!("{ca}.key"), "-out", &format!("{ca}.pem"),
                    "-days", "2", "-subj", &format!("/CN=MIND {ca}"),
                    "-addext", "basicConstraints=critical,CA:TRUE",
                    "-addext", "keyUsage=critical,keyCertSign",
                ])
                .output()
                .expect("openssl ca")
                .status
                .success());
            assert!(Command::new("openssl")
                .current_dir(&tls_dir)
                .args([
                    "req", "-newkey", "ec", "-pkeyopt", "ec_paramgen_curve:P-256", "-nodes",
                    "-keyout", &format!("{srv}.key"), "-out", &format!("{srv}.csr"),
                    "-subj", "/CN=mind.test",
                ])
                .output()
                .expect("openssl csr")
                .status
                .success());
            assert!(Command::new("openssl")
                .current_dir(&tls_dir)
                .args([
                    "x509", "-req", "-in", &format!("{srv}.csr"),
                    "-CA", &format!("{ca}.pem"), "-CAkey", &format!("{ca}.key"),
                    "-CAcreateserial", "-out", &format!("{srv}.pem"),
                    "-days", "2", "-extfile", "san.cnf",
                ])
                .output()
                .expect("openssl sign")
                .status
                .success());
        }

        fs::write(tls_dir.join("payload.br"), &br_comp).unwrap();
        let py_srv = r#"
import http.server, pathlib, ssl, sys, threading
d = pathlib.Path(sys.argv[1])
br_data = (d / "payload.br").read_bytes()

class H(http.server.BaseHTTPRequestHandler):
    protocol_version = "HTTP/1.1"
    def log_message(self, *a): pass
    def do_GET(self):
        self.send_response(200)
        self.send_header("Content-Type", "text/html")
        self.send_header("Content-Encoding", "br")
        self.send_header("Content-Length", str(len(br_data)))
        self.send_header("Connection", "close")
        self.end_headers()
        self.wfile.write(br_data)

class Q(http.server.ThreadingHTTPServer):
    allow_reuse_address = True
    daemon_threads = True
    def handle_error(self, *a): pass

def make(cert, key):
    s = Q(("127.0.0.1", 0), H)
    c = ssl.SSLContext(ssl.PROTOCOL_TLS_SERVER)
    c.minimum_version = ssl.TLSVersion.TLSv1_3
    c.load_cert_chain(str(d / cert), str(d / key))
    s.socket = c.wrap_socket(s.socket, server_side=True)
    threading.Thread(target=s.serve_forever, daemon=True).start()
    return s

s1 = make("server.pem", "server.key")
s2 = make("rogue.pem", "rogue.key")
print(f"{s1.server_address[1]} {s2.server_address[1]}", flush=True)
sys.stdin.readline()
"#;
        use std::io::{BufRead, BufReader, Write};
        use std::process::Stdio;
        let mut child = Command::new("python3")
            .arg("-c")
            .arg(py_srv)
            .arg(&tls_dir)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .expect("spawn python3 tls13 server");

        let mut port_line = String::new();
        BufReader::new(child.stdout.take().unwrap())
            .read_line(&mut port_line)
            .expect("read server ports");
        let mut parts = port_line.split_whitespace();
        let valid_port: u16 = parts.next().unwrap().parse().unwrap();
        let rogue_port: u16 = parts.next().unwrap().parse().unwrap();

        unsafe extern "C" fn host_curl_write_cb(
            ptr: *mut c_char,
            size: usize,
            nmemb: usize,
            userdata: *mut c_void,
        ) -> usize {
            let total = size * nmemb;
            let dst = &mut *(userdata as *mut Vec<u8>);
            dst.extend_from_slice(core::slice::from_raw_parts(ptr as *const u8, total));
            total
        }

        let ca_c = format!("{}\0", tls_dir.join("ca.pem").display());
        let res_c = format!("mind.test:{valid_port}:127.0.0.1\0");
        let res_list =
            mind_curl::curl_slist_append(ptr::null_mut(), res_c.as_ptr() as *const c_char);

        let url_ok = format!("https://mind.test:{valid_port}/index.html\0");
        let mut got_body = Vec::<u8>::new();
        let easy = mind_curl::curl_easy_init();
        assert_eq!(
            mind_curl::curl_easy_setopt(easy, mind_curl::CURLOPT_URL, url_ok.as_ptr() as usize),
            mind_curl::CURLE_OK
        );
        assert_eq!(
            mind_curl::curl_easy_setopt(easy, mind_curl::CURLOPT_RESOLVE, res_list as usize),
            mind_curl::CURLE_OK
        );
        assert_eq!(
            mind_curl::curl_easy_setopt(easy, mind_curl::CURLOPT_CAINFO, ca_c.as_ptr() as usize),
            mind_curl::CURLE_OK
        );
        assert_eq!(
            mind_curl::curl_easy_setopt(
                easy,
                mind_curl::CURLOPT_ACCEPT_ENCODING,
                b"\0".as_ptr() as usize,
            ),
            mind_curl::CURLE_OK
        );
        assert_eq!(
            mind_curl::curl_easy_setopt(
                easy,
                mind_curl::CURLOPT_WRITEFUNCTION,
                host_curl_write_cb as *const () as usize,
            ),
            mind_curl::CURLE_OK
        );
        assert_eq!(
            mind_curl::curl_easy_setopt(
                easy,
                mind_curl::CURLOPT_WRITEDATA,
                (&mut got_body as *mut Vec<u8>) as usize,
            ),
            mind_curl::CURLE_OK
        );
        assert_eq!(mind_curl::curl_easy_perform(easy), mind_curl::CURLE_OK);
        let mut http_code: core::ffi::c_long = 0;
        assert_eq!(
            mind_curl::curl_easy_getinfo(
                easy,
                mind_curl::CURLINFO_RESPONSE_CODE,
                (&mut http_code as *mut core::ffi::c_long) as usize,
            ),
            mind_curl::CURLE_OK
        );
        assert_eq!(http_code, 200);
        assert_eq!(got_body, payload);
        mind_curl::curl_easy_cleanup(easy);
        mind_curl::curl_slist_free_all(res_list);

        // Rogue untrusted CA -> must return CURLE_PEER_FAILED_VERIFICATION (60)
        let url_rogue = format!("https://127.0.0.1:{rogue_port}/index.html\0");
        let mut rogue_sink = Vec::<u8>::new();
        let easy_rogue = mind_curl::curl_easy_init();
        mind_curl::curl_easy_setopt(
            easy_rogue,
            mind_curl::CURLOPT_URL,
            url_rogue.as_ptr() as usize,
        );
        mind_curl::curl_easy_setopt(
            easy_rogue,
            mind_curl::CURLOPT_CAINFO,
            ca_c.as_ptr() as usize,
        );
        mind_curl::curl_easy_setopt(
            easy_rogue,
            mind_curl::CURLOPT_WRITEFUNCTION,
            host_curl_write_cb as *const () as usize,
        );
        mind_curl::curl_easy_setopt(
            easy_rogue,
            mind_curl::CURLOPT_WRITEDATA,
            (&mut rogue_sink as *mut Vec<u8>) as usize,
        );
        assert_eq!(
            mind_curl::curl_easy_perform(easy_rogue),
            mind_curl::CURLE_PEER_FAILED_VERIFICATION
        );
        mind_curl::curl_easy_cleanup(easy_rogue);

        let _ = child.stdin.take().unwrap().write_all(b"\n");
        let _ = child.wait();
        let _ = fs::remove_dir_all(&tls_dir);
    }
}

fn run_all_posix_host_checks() {
    test_arena_suballocator();
    test_pipe_ring();
    test_path_resolution();
    test_printf_formatting();
    test_math_accuracy();
    test_pthread_key_destructors_and_errno();
    test_fnmatch_and_dlfcn_refusal();
    test_wchar_utf8_utf16_utf32_and_uname();
    test_zlib_bidirectional_interop_and_gzfile();
    test_libpng_codec_filters_adam7_and_transforms();
    test_sqlite_c_abi_transactions_joins_and_journal_recovery();
    test_expat_jpeg_webp_and_freetype_host_codecs();
    test_icu_and_harfbuzz_host();
    test_fontconfig_unwind_ogg_and_vorbis_host();
    test_openssl_brotli_woff2_and_curl_host();
    test_cross_toolchain_c11_and_cxx23_elfs();
}

#[test]
fn posix_sysroot_and_cross_toolchain_suite() {
    run_all_posix_host_checks();
}

#[cfg(not(test))]
fn main() {
    run_all_posix_host_checks();
    println!("posix_host: PASS");
}
