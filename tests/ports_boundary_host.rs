//! Tree-boundary guard for issue `264` and `650-DEV-0002` / `650-DEV-0003`:
//! 1. Zero `.c`, `.cc`, `.cpp`, `.cxx`, `.C`, `.h`, `.hh`, `.hpp`, `.hxx` files may exist in any OS directory
//!    (`kernel/`, `bootloader/`, `common/`, `libmind/`, services, drivers, applications). They are allowed ONLY under
//!    `ports/` and the non-OS firmware/reference/bring-up/host-test directories (`devices/rp2-link/`,
//!    `nrl/reference/`, `tools/`, `tests/`) that are never built into a MIND Core OS image.
//! 2. `02_build.sh` and `scripts/build_aarch64.sh` remain pure Rust and never invoke `ports/`, `mind-cc`, `mind-cxx`,
//!    or a C/C++ compiler.

use std::fs;
use std::path::{Path, PathBuf};

const C_EXTENSIONS: &[&str] = &["c", "cc", "cpp", "cxx", "C", "h", "hh", "hpp", "hxx"];

const ALLOWED_PREFIXES: &[&str] = &[
    "ports/",
    "devices/rp2-link/",
    "nrl/reference/",
    "tools/",
    "tests/",
];

const SKIP_DIRS: &[&str] = &[
    ".git",
    "target",
    "usb_root",
    "usb_root-kernel",
    "aarch64_root",
    "aarch64_root-kernel",
    "dist",
    "proprietary",
    "node_modules",
];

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

fn scan_dir(root: &Path, dir: &Path, violations: &mut Vec<String>) {
    let entries = fs::read_dir(dir).unwrap_or_else(|e| panic!("read_dir {}: {}", dir.display(), e));
    for entry in entries {
        let entry = entry.expect("dir entry");
        let path = entry.path();
        let file_name = entry.file_name();
        let name = file_name.to_string_lossy();
        let ft = entry.file_type().expect("file_type");
        if ft.is_dir() {
            if SKIP_DIRS.contains(&name.as_ref()) {
                continue;
            }
            scan_dir(root, &path, violations);
        } else if ft.is_file() {
            let rel = path
                .strip_prefix(root)
                .unwrap_or(&path)
                .to_string_lossy()
                .replace('\\', "/");
            // Issue 264: Ladybird port files in `ports/` and `docs/` stay strictly inside `ports/ladybird/` and `docs/ports/ladybird/`.
            if (rel.starts_with("ports/") || rel.starts_with("docs/"))
                && rel.to_ascii_lowercase().contains("ladybird")
                && !rel.starts_with("ports/ladybird/")
                && !rel.starts_with("docs/ports/ladybird/")
            {
                violations.push(format!("ladybird file outside ports/ladybird/ or docs/ports/ladybird/ (issue 264): {rel}"));
                continue;
            }
            let Some(ext) = path.extension().and_then(|s| s.to_str()) else {
                continue;
            };
            if !C_EXTENSIONS.contains(&ext) {
                continue;
            }
            if !ALLOWED_PREFIXES.iter().any(|prefix| rel.starts_with(prefix)) {
                violations.push(rel);
            }
        }
    }
}

fn assert_os_stays_pure_rust(root: &Path) {
    let mut violations = Vec::new();
    scan_dir(root, root, &mut violations);
    violations.sort();
    assert!(
        violations.is_empty(),
        "C/C++/header files found outside `ports/` (violates issue 264 boundary): {:?}",
        violations
    );

    assert!(
        root.join("ports/posix/Cargo.toml").is_file(),
        "expected ports/posix/Cargo.toml to exist"
    );
    assert!(
        root.join("ports/toolchain/mind-cc").is_file(),
        "expected ports/toolchain/mind-cc to exist"
    );

    for script_rel in ["02_build.sh", "scripts/build_aarch64.sh"] {
        let content = fs::read_to_string(root.join(script_rel))
            .unwrap_or_else(|e| panic!("failed reading {}: {}", script_rel, e));
        for forbidden in ["ports/", "mind-cc", "mind-cxx", "libmind_posix"] {
            assert!(
                !content.contains(forbidden),
                "{} must stay pure Rust and never reference `{}` (issue 264)",
                script_rel,
                forbidden
            );
        }
    }
}

#[test]
fn os_tree_stays_pure_rust_and_ports_isolated() {
    let root = repo_root();
    assert_os_stays_pure_rust(&root);
}

#[cfg(not(test))]
fn main() {
    let root = repo_root();
    assert_os_stays_pure_rust(&root);
    println!("ports_boundary_host: PASS");
}
