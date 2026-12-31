//! Host deterministic, ELF64 W^X/MINDREQ2, Cortex-A53 843419, and diagnostic tests for `mrc` (`650-DEV-0022`).
//! Compiled directly by `scripts/host_tests.sh --part files` via `rustc --edition=2021 --test tests/mrc_host.rs`.

extern crate alloc;

#[path = "../mrc/src/lib.rs"]
#[allow(dead_code, unused_imports, unused_attributes)]
mod mrc;

#[path = "../libmind/src/request_note.rs"]
#[allow(dead_code)]
mod request_note;

#[path = "../libmind/src/elf_note.rs"]
#[allow(dead_code)]
mod elf_note;

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use mrc::elf::{PF_R, PF_W, PF_X, PT_GNU_STACK, PT_LOAD, PT_NOTE};
use mrc::{
    compile, inspect_elf, sha256_hex, Arch, CompileOptions, SourceFile, LIBMIND_CORE_SOURCE,
};

fn repo_root() -> PathBuf {
    let exe_dir = Path::new(file!())
        .parent()
        .and_then(Path::parent)
        .unwrap_or_else(|| Path::new("."));
    if exe_dir.as_os_str().is_empty() {
        PathBuf::from(".")
    } else {
        exe_dir.to_path_buf()
    }
}

fn verify_loader_and_wx_invariants(elf_bytes: &[u8], expected_arch: Arch, expected_flags: u32, expected_mem: u32) {
    let summary = inspect_elf(elf_bytes).expect("inspect_elf must accept mrc output");
    assert_eq!(summary.arch, expected_arch);
    assert_eq!(summary.request_flags, expected_flags);
    assert_eq!(summary.request_memory_mib, expected_mem);
    assert_eq!(summary.request_more, 0);
    assert_eq!(summary.stack_bytes, 262_144);

    // Every PT_LOAD segment must strictly obey W^X (never writable and executable simultaneously, MC-3.3).
    let mut saw_ro = false;
    let mut saw_rx = false;
    let mut saw_rw = false;
    let mut saw_note = false;
    let mut saw_stack = false;
    for seg in &summary.segments {
        match seg.p_type {
            PT_LOAD => {
                assert_ne!(seg.flags & (PF_W | PF_X), PF_W | PF_X, "W^X violation in PT_LOAD");
                if seg.flags == PF_R {
                    saw_ro = true;
                } else if seg.flags == (PF_R | PF_X) {
                    saw_rx = true;
                    assert!(summary.entry >= seg.vaddr && summary.entry < seg.vaddr + seg.memsz);
                } else if seg.flags == (PF_R | PF_W) {
                    saw_rw = true;
                } else {
                    panic!("unexpected PT_LOAD flags: {:#x}", seg.flags);
                }
            }
            PT_NOTE => saw_note = true,
            PT_GNU_STACK => {
                assert_eq!(seg.flags & PF_X, 0, "PT_GNU_STACK must never be executable");
                saw_stack = true;
            }
            _ => {}
        }
    }
    assert!(saw_ro && saw_rx && saw_rw && saw_note && saw_stack);

    // Cross-check with `libmind`'s exact `elf_requests` strict PT_NOTE parser used by `loader`!
    let mut read_fn = |at: usize, out: &mut [u8]| -> usize {
        let n = out.len().min(elf_bytes.len().saturating_sub(at));
        out[..n].copy_from_slice(&elf_bytes[at..at + n]);
        n
    };
    let (l_flags, l_mem, l_more) =
        elf_note::elf_requests(&mut read_fn).expect("libmind::elf_requests must accept PT_NOTE MINDREQ2");
    assert_eq!((l_flags, l_mem, l_more), (expected_flags, expected_mem, 0));
}

#[test]
fn compiles_hello_and_about_for_x86_64_and_aarch64() {
    let hello_src = r#"
#![no_std]
#![no_main]

use mind::console;

mind::request!(mind::REQUEST_CONSOLE);
mind::about!("hello-stage4 — minimal on-target native program (650-DEV-0022)");

pub fn main() {
    console::println("hello from mrc stage 4!");
}
"#;

    for arch in [Arch::X86_64, Arch::Aarch64] {
        let opts = CompileOptions::with_default_libmind(arch);
        let out = compile(&[SourceFile { name: "hello.rs", content: hello_src }], &opts)
            .expect("hello.rs must compile");
        verify_loader_and_wx_invariants(&out.elf_bytes, arch, 1, 0);

        let summary = inspect_elf(&out.elf_bytes).unwrap();
        assert_eq!(
            summary.about.as_deref(),
            Some("hello-stage4 — minimal on-target native program (650-DEV-0022)")
        );

        // Verify `libmind::elf_note::section(".mind_about")` finds the identical text.
        let mut read_fn = |at: usize, buf: &mut [u8]| -> usize {
            let n = buf.len().min(out.elf_bytes.len().saturating_sub(at));
            buf[..n].copy_from_slice(&out.elf_bytes[at..at + n]);
            n
        };
        let (off, sz) = elf_note::section(&mut read_fn, ".mind_about").expect(".mind_about section present");
        assert_eq!(
            &out.elf_bytes[off..off + sz],
            b"hello-stage4 \xe2\x80\x94 minimal on-target native program (650-DEV-0022)"
        );
    }
}

#[test]
fn compiles_multifile_arithmetic_loops_structs_arrays_slices_and_vfs() {
    let math_src = r#"
pub const SEED_OFFSET: u64 = 1000;

pub struct Acc {
    pub total: u64,
    pub count: u32,
    pub tag: u8,
}

pub fn fib(n: u64) -> u64 {
    if n <= 1 {
        return n;
    }
    return fib(n - 1) + fib(n - 2);
}

pub fn step(acc: &mut Acc, delta: u64) {
    acc.total += delta;
    acc.count += 1;
}

pub fn signed_mix(a: i64, b: i64) -> i64 {
    let q: i64 = a / b;
    let r: i64 = a % b;
    return (q * 10) + r;
}
"#;

    let app_src = r#"
#![no_std]
#![no_main]

mod math;
use mind::abi;
use mind::console;
use mind::sys;
use mind::vfs;

mind::request!(abi::REQUEST_CONSOLE | abi::REQUEST_FILES, memory: 16);
mind::about!("stage4-app — multi-file libmind + VFS + arithmetic verification (650-DEV-0022)");

fn sum_bytes(data: &[u8]) -> u64 {
    let mut s: u64 = 0;
    let mut i: usize = 0;
    while i < data.len() {
        if data[i] == b'!' {
            break;
        }
        s += data[i] as u64;
        i += 1;
    }
    return s;
}

pub fn main() -> u64 {
    if abi::ABI_VERSION != 57 {
        return 99;
    }
    let mut arg_buf: [u8; 64] = [0u8; 64];
    let alen: usize = sys::copy_args(&mut arg_buf);
    let arg_slice: &[u8] = &arg_buf[0..alen];

    let mut acc: math::Acc = math::Acc {
        total: math::SEED_OFFSET,
        count: 0,
        tag: b'M',
    };
    math::step(&mut acc, math::fib(12));
    math::step(&mut acc, 193);

    let sm: i64 = math::signed_mix(-59, 3);
    let up: u64 = sys::uptime_ms();

    let mut in_buf: [u8; 128] = [0u8; 128];
    let got: i64 = vfs::read_file(b"ram", b"in.txt", &mut in_buf);
    if got > 0 {
        let valid: &[u8] = &in_buf[0..(got as usize)];
        if valid == b"mind-stage4-vfs-payload" {
            let _ = vfs::write_file(b"ram", b"out.txt", b"STAGE4-VFS-OK\n");
        }
    }

    console::print("ABI=");
    console::print_u64(sys::boot_abi_version());
    console::print(" ARG=");
    console::print_bytes(arg_slice);
    console::print(" ACC=");
    console::print_u64(acc.total);
    console::print(" SM=");
    console::print_i64(sm);
    console::print(" SUM=");
    console::print_u64(sum_bytes(b"ABC!Z"));
    console::print(" UP=");
    console::println_u64(up);
    return 0;
}
"#;

    for arch in [Arch::X86_64, Arch::Aarch64] {
        // Compile with default embedded libmind vs explicit external libmind.rs and different path prefixes.
        let opts_default = CompileOptions::with_default_libmind(arch);
        let out1 = compile(
            &[
                SourceFile { name: "/host/build/tree/app.rs", content: app_src },
                SourceFile { name: "/host/build/tree/math.rs", content: math_src },
            ],
            &opts_default,
        )
        .expect("multi-file program must compile with default libmind");

        let opts_target_paths = CompileOptions {
            arch,
            libmind_source: Some(SourceFile {
                name: "ram:src/libmind.rs",
                content: LIBMIND_CORE_SOURCE,
            }),
            allow_user_intrinsics: false,
        };
        let out2 = compile(
            &[
                SourceFile { name: "data/stage4/app.rs", content: app_src },
                SourceFile { name: "data/stage4/math.rs", content: math_src },
            ],
            &opts_target_paths,
        )
        .expect("multi-file program must compile with target VFS paths");

        // Must be byte-for-byte identical (`MC-9.1`).
        assert_eq!(out1.sha256, out2.sha256, "SHA-256 mismatch for {}", arch.as_str());
        assert_eq!(
            out1.elf_bytes,
            out2.elf_bytes,
            "byte-for-byte image mismatch between host and target paths for {}",
            arch.as_str()
        );
        verify_loader_and_wx_invariants(&out1.elf_bytes, arch, 1 | 32, 16);
        assert_eq!(sha256_hex(&out1.sha256).len(), 64);
    }
}

#[test]
fn aarch64_multi_page_text_passes_cortex_a53_843419_checker() {
    // Generate a large program with 40 functions and distinct string literals so `.text` spans multiple 4 KiB pages
    // and exercises `avoid_a53_843419_page_tail` around page offsets `0xFF8` and `0xFFC` (`000-KRN-0454`).
    let mut src = String::from("#![no_std]\n#![no_main]\nmind::request!(mind::REQUEST_CONSOLE);\n");
    for i in 0..40 {
        src.push_str(&format!(
            "fn worker_{i}(x: u64) -> u64 {{\n    mind::console::print(\"segment-literal-{i}-padding-bytes\");\n    let mut v: u64 = x + {i};\n    let mut k: u64 = 0;\n    while k < 5 {{\n        v = (v * 33) ^ (k + {i});\n        k += 1;\n    }}\n    return v;\n}}\n"
        ));
    }
    src.push_str("pub fn main() {\n    let mut acc: u64 = 1;\n");
    for i in 0..40 {
        src.push_str(&format!("    acc ^= worker_{i}(acc);\n"));
    }
    src.push_str("    mind::console::println_u64(acc);\n}\n");

    let opts = CompileOptions::with_default_libmind(Arch::Aarch64);
    let out = compile(&[SourceFile { name: "stress_a53.rs", content: &src }], &opts)
        .expect("multi-page aarch64 stress program must compile");
    assert!(out.text_bytes > 12 * 1024, "expected >12 KiB .text, got {}", out.text_bytes);
    verify_loader_and_wx_invariants(&out.elf_bytes, Arch::Aarch64, 1, 0);

    let root = repo_root();
    let check_a53 = root.join("scripts/check_a53.py");
    let tmp_dir = std::env::temp_dir().join(format!("mind-mrc-a53-{}", std::process::id()));
    let _ = fs::remove_dir_all(&tmp_dir);
    fs::create_dir_all(&tmp_dir).expect("create temp dir");
    let elf_path = tmp_dir.join("stress_a53.elf");
    fs::write(&elf_path, &out.elf_bytes).expect("write stress_a53.elf");

    let status = Command::new("python3")
        .arg(&check_a53)
        .arg(&elf_path)
        .output()
        .expect("invoke scripts/check_a53.py");
    let _ = fs::remove_dir_all(&tmp_dir);
    assert!(
        status.status.success(),
        "scripts/check_a53.py rejected mrc aarch64 output:\nstdout: {}\nstderr: {}",
        String::from_utf8_lossy(&status.stdout),
        String::from_utf8_lossy(&status.stderr)
    );
}

#[test]
fn malformed_sources_and_bad_elfs_produce_clear_diagnostics() {
    let opts = CompileOptions::with_default_libmind(Arch::X86_64);
    let cases: &[(&str, &str)] = &[
        ("pub fn main() { let x: u64 = 1 }", "expected `;`"),
        ("pub fn main() { let s: &str = \"unterminated; }", "unterminated string"),
        ("fn helper() -> u64 { return 1; }", "no `fn main()`"),
        ("pub fn main() { let y: u64 = unknown_var; }", "unresolved identifier `unknown_var`"),
        ("pub fn main() { let x: u64 = true; }", "type mismatch"),
        ("pub fn main() { let x: u64 = 5; x = 6; }", "cannot assign to immutable"),
        ("pub fn main() { let a: [u8; 4] = [0u8; 4]; let s: &mut [u8] = &mut a; }", "cannot take `&mut` borrow of an immutable"),
        ("pub fn main() { if 42 { } }", "type mismatch: expected `bool`"),
        ("pub fn main() { break; }", "`break` outside"),
        ("struct A { b: B } struct B { a: A } pub fn main() {}", "recursive struct"),
        ("const A: u64 = B; const B: u64 = A; pub fn main() {}", "cyclic constant"),
        ("const Z: u64 = 10 / 0; pub fn main() {}", "division by zero"),
        ("mod missing_file; pub fn main() {}", "unresolved module declaration"),
        ("pub fn main() { __mrc_mem_write_u32(0x1000, 1); }", "restricted to the `mind` core library"),
    ];

    for (bad_src, expected_substr) in cases {
        let err = compile(&[SourceFile { name: "bad.rs", content: bad_src }], &opts)
            .expect_err(&format!("expected failure for: {}", bad_src));
        let rendered = err.to_string();
        assert!(
            rendered.contains(expected_substr),
            "expected diagnostic containing {:?}, got {:?} for source:\n{}",
            expected_substr,
            rendered,
            bad_src
        );
    }

    // Verify `inspect_elf` explicitly refuses `MINDREQ1` (`MC-12.4`) and `PF_W | PF_X` (`MC-3.3` W^X).
    let valid = compile(
        &[SourceFile { name: "ok.rs", content: "pub fn main() {}" }],
        &opts,
    )
    .unwrap()
    .elf_bytes;

    let mut mindreq1 = valid.clone();
    let pos = mindreq1
        .windows(8)
        .position(|w| w == b"MINDREQ2")
        .expect("MINDREQ2 magic in valid ELF");
    mindreq1[pos..pos + 8].copy_from_slice(b"MINDREQ1");
    let err_note = inspect_elf(&mindreq1).expect_err("MINDREQ1 must be refused");
    assert!(err_note.contains("MINDREQ1"), "unexpected error: {}", err_note);

    let mut wx = valid.clone();
    // PHDR 1 (`.text`) flags sit at offset `64 + 56 + 4 = 124`. Set PF_R | PF_W | PF_X (7).
    wx[124..128].copy_from_slice(&7u32.to_le_bytes());
    let err_wx = inspect_elf(&wx).expect_err("W+X segment must be refused");
    assert!(err_wx.contains("W^X"), "unexpected error: {}", err_wx);
}
