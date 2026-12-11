#![no_std]
//! Ported-style Rust `staticlib` guest linked directly into a C++23 executable (`mixed_ffi_smoke.cpp`) over
//! `mind_std` + `libmind_posix.a` (650-DEV-0004).

use mind_std::collections::{BTreeMap, HashMap};
use mind_std::ffi::{c_char, c_void, CStr, CString};
use mind_std::fs::{self, File};
use mind_std::io::{BufWriter, Read, Write};
use mind_std::net::TcpStream;
use mind_std::prelude::*;
use mind_std::sync::{Mutex, OnceLock};
use mind_std::time::Instant;

type CxxCallback = unsafe extern "C" fn(key: *const c_char, value: i64, ctx: *mut c_void) -> u32;

static ACCUM_CALLS: OnceLock<Mutex<u64>> = OnceLock::new();

#[no_mangle]
pub unsafe extern "C" fn rust_guest_process_kv(
    in_path: *const c_char,
    out_path: *const c_char,
    cb: Option<CxxCallback>,
    cb_ctx: *mut c_void,
    summary_out: *mut *mut c_char,
) -> i32 {
    if in_path.is_null() || out_path.is_null() || summary_out.is_null() {
        return -1;
    }
    let Some(cb_fn) = cb else {
        return -2;
    };
    let (Ok(in_str), Ok(out_str)) = (CStr::from_ptr(in_path).to_str(), CStr::from_ptr(out_path).to_str()) else {
        return -3;
    };

    let t0 = Instant::now();
    let Ok(text) = fs::read_to_string(in_str) else {
        return -4;
    };

    let mut hash_map: HashMap<String, i64> = HashMap::new();
    let mut ordered: BTreeMap<String, i64> = BTreeMap::new();
    for raw_line in text.lines() {
        let line = raw_line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let Some((k, v)) = line.split_once('=') else {
            return -5;
        };
        let Ok(num) = v.trim().parse::<i64>() else {
            return -6;
        };
        hash_map.insert(String::from(k.trim()), num);
        ordered.insert(String::from(k.trim()), num);
    }

    if hash_map.len() != ordered.len() || hash_map.is_empty() {
        return -7;
    }

    let mut total_score: u64 = 0;
    for (k, &v) in ordered.iter() {
        if hash_map.get(k.as_str()) != Some(&v) {
            return -8;
        }
        let Ok(ck) = CString::new(k.as_str()) else {
            return -9;
        };
        let score = cb_fn(ck.as_ptr(), v, cb_ctx);
        total_score += u64::from(score);
    }

    let calls_mtx = ACCUM_CALLS.get_or_init(|| Mutex::new(0));
    if let Ok(mut g) = calls_mtx.lock() {
        *g += 1;
    }

    let Ok(file) = File::create(out_str) else {
        return -10;
    };
    let mut writer = BufWriter::new(file);
    let elapsed_ns = t0.elapsed().as_nanos();
    if writeln!(writer, "ENTRIES={} SCORE={} ELAPSED_NS={}", ordered.len(), total_score, elapsed_ns).is_err()
        || writer.flush().is_err()
    {
        return -11;
    }

    // Allocate a C string via `malloc` in `libmind_posix.a` that C++ reads and `free()`s across the FFI boundary.
    let summary = mind_std::format!("OK:{}:{}", ordered.len(), total_score);
    let raw_buf = mind_std::pal::malloc(summary.len() + 1) as *mut u8;
    if raw_buf.is_null() {
        return -12;
    }
    core::ptr::copy_nonoverlapping(summary.as_ptr(), raw_buf, summary.len());
    *raw_buf.add(summary.len()) = 0;
    *summary_out = raw_buf as *mut c_char;
    0
}

#[no_mangle]
pub unsafe extern "C" fn rust_guest_tcp_ping(host: *const c_char, port: u16) -> i32 {
    if host.is_null() {
        return -1;
    }
    let Ok(host_str) = CStr::from_ptr(host).to_str() else {
        return -2;
    };
    let Ok(mut stream) = TcpStream::connect((host_str, port)) else {
        return -3;
    };
    let _ = stream.set_nodelay(true);
    if stream.write_all(b"PING mix_ffi\n").is_err() {
        return -4;
    }
    let mut reply = [0u8; 64];
    let Ok(n) = stream.read(&mut reply) else {
        return -5;
    };
    if n >= 13 && &reply[..13] == b"PONG mix_ffi\n" {
        0
    } else {
        -6
    }
}
