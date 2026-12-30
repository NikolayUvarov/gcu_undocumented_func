//! Host verification for `264-LBD-0001` & `264-LBD-0002` (`ports/ladybird/`):
//! 1. `ports/ladybird/fetch.py` enforces exact SHA-256 verification and refuses tampered or missing archives.
//! 2. `ports/ladybird/patches/*.patch` are well-formed unified diffs targeting only upstream Ladybird paths.
//! 3. `ports/ladybird/mind_cxxabi_rtti.cpp` cross-compiles and links a C++23 `-frtti` (`typeid` + `dynamic_cast`
//!    across single, multiple, and virtual inheritance) static-PIE ELF passing `check_elf.py` on `x86_64` and `aarch64`.
//! 4. `ports/ladybird/mind_unicode_bridge.cpp` and `ports/ladybird/mind_webview_embed.h` expose the expected C exports.
//! 5. When the pinned upstream Ladybird archive is present in the local cache (`MIND_LADYBIRD_CACHE`,
//!    `~/.cache/mind-ladybird`, or `~/mind-wt/lbd-cache`), verifies clean extraction+patching and that
//!    `ports/ladybird/build.sh` outputs (`js.elf`, `test262-runner.elf`, `headless-browser.elf`) pass
//!    `ports/toolchain/check_elf.py` on `x86_64` and `aarch64`.

use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

const PINNED_COMMIT: &str = "f6c1af9e2bcf3bbc215c1cf9f3d61661f6b286ca";
const PINNED_SHA256: &str = "6c9809766cb480cae4b72b5ac40ea17897ad3c1c86e3b995c5a774fa20cfcac4";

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

fn make_temp_dir(label: &str) -> PathBuf {
    let base = env::temp_dir().join(format!("mind-lbd-host-{}-{}", label, std::process::id()));
    let _ = fs::remove_dir_all(&base);
    fs::create_dir_all(&base).expect("create temp dir");
    base
}

fn find_cached_archive() -> Option<PathBuf> {
    let archive_name = format!("ladybird-{PINNED_COMMIT}.tar.gz");
    let mut dirs = Vec::new();
    if let Ok(custom) = env::var("MIND_LADYBIRD_CACHE") {
        dirs.push(PathBuf::from(custom));
    }
    if let Ok(seed) = env::var("MIND_LADYBIRD_SEED_CACHE") {
        dirs.push(PathBuf::from(seed));
    }
    if let Ok(home) = env::var("HOME") {
        let h = PathBuf::from(home);
        dirs.push(h.join(".cache/mind-ladybird"));
        dirs.push(h.join("mind-wt/lbd-cache"));
    }
    dirs.into_iter()
        .map(|d| d.join(&archive_name))
        .find(|p| p.is_file())
}

#[test]
fn fetch_script_pins_sha256_and_refuses_tampered_archive() {
    let root = repo_root();
    let fetch_py = root.join("ports/ladybird/fetch.py");
    let fetch_src = fs::read_to_string(&fetch_py).expect("read ports/ladybird/fetch.py");
    assert!(fetch_src.contains(PINNED_COMMIT), "fetch.py must pin commit {PINNED_COMMIT}");
    assert!(fetch_src.contains(PINNED_SHA256), "fetch.py must pin SHA-256 {PINNED_SHA256}");

    let tmp = make_temp_dir("tamper");
    let bogus = tmp.join(format!("ladybird-{PINNED_COMMIT}.tar.gz"));
    fs::write(&bogus, b"corrupted archive bytes").expect("write tampered archive");

    let out = Command::new("python3")
        .arg("-B")
        .arg(&fetch_py)
        .arg("--check-archive")
        .arg(&bogus)
        .output()
        .expect("run fetch.py --check-archive");
    assert!(!out.status.success(), "fetch.py must refuse tampered archive");
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(
        stderr.contains("SHA-256 mismatch"),
        "expected SHA-256 mismatch message, got: {stderr}"
    );

    let extract_out = tmp.join("extracted");
    let out2 = Command::new("python3")
        .arg("-B")
        .arg(&fetch_py)
        .arg("--archive")
        .arg(&bogus)
        .arg("--out-dir")
        .arg(&extract_out)
        .output()
        .expect("run fetch.py --archive tampered");
    assert!(!out2.status.success(), "fetch.py --archive must refuse tampered archive");
    assert!(
        !extract_out.join(format!("ladybird-{PINNED_COMMIT}")).exists(),
        "tampered archive must never leave an extracted directory"
    );

    let _ = fs::remove_dir_all(&tmp);
}

#[test]
fn patches_and_unicode_bridge_inventory_are_well_formed() {
    let root = repo_root();
    let patch_path = root.join("ports/ladybird/patches/0001-mind-platform-and-memory-bounds.patch");
    let patch = fs::read_to_string(&patch_path).expect("read 0001 Ladybird patch");
    assert!(patch.contains("--- a/AK/Platform.h"));
    assert!(patch.contains("+++ b/Libraries/LibGC/HeapRegion.h"));
    assert!(patch.contains("+++ b/Utilities/js.cpp"));
    assert!(patch.contains("+++ b/Utilities/test262-runner.cpp"));
    assert!(patch.contains("AK_OS_MIND"));
    assert!(patch.contains("MIND_REQUEST(MIND_REQUEST_CONSOLE | MIND_REQUEST_FILES, 192)"));

    let bridge = fs::read_to_string(root.join("ports/ladybird/mind_unicode_bridge.cpp"))
        .expect("read mind_unicode_bridge.cpp");
    for required_sym in [
        "unicode_apply_case_mapping",
        "unicode_normalize",
        "unicode_property_matches",
        "unicode_resolve_property",
        "unicode_resolved_property_matches",
        "unicode_code_point_has_identifier_start_property",
        "unicode_code_point_has_identifier_continue_property",
        "unicode_rust_idna_to_ascii",
        "unicode_parse_unicode_locale_id",
        "unicode_canonicalize_unicode_locale_id",
        "unicode_collator_create",
        "unicode_list_format_create",
        "unicode_segmenter_create",
        "unicode_number_format_create",
        "unicode_date_time_format_create_for_pattern_options",
        "unicode_relative_time_format_create",
        "unicode_time_zone_offset",
    ] {
        assert!(
            bridge.contains(required_sym),
            "mind_unicode_bridge.cpp missing required C export {required_sym}"
        );
    }

    let third_party = fs::read_to_string(root.join("THIRD_PARTY.md")).expect("read THIRD_PARTY.md");
    assert!(third_party.contains(PINNED_COMMIT), "THIRD_PARTY.md must record Ladybird commit");
    assert!(third_party.contains(PINNED_SHA256), "THIRD_PARTY.md must record Ladybird SHA-256");
    assert!(root.join("LICENSES/BSD-2-Clause-ladybird.txt").is_file());
    assert!(root.join("docs/ports/ladybird/README.md").is_file());

    let patch3_path = root.join("ports/ladybird/patches/0003-mind-libweb-and-compositor.patch");
    let patch3 = fs::read_to_string(&patch3_path).expect("read 0003 Ladybird patch");
    assert!(patch3.contains("+++ b/Libraries/LibIPC/Rust/src/lib.rs"));
    assert!(patch3.contains("+++ b/Libraries/LibWasm/Engine/build.rs"));
    assert!(patch3.contains("+++ b/Services/Compositor/PaintingSurface.cpp"));
    assert!(patch3.contains("+++ b/Libraries/LibWeb/Loader/ResourceLoader.cpp"));

    let embed_hdr = fs::read_to_string(root.join("ports/ladybird/mind_webview_embed.h"))
        .expect("read mind_webview_embed.h");
    for sym in [
        "mind_web_engine_create",
        "mind_web_engine_destroy",
        "mind_web_engine_resize",
        "mind_web_engine_set_resource_loader",
        "mind_web_engine_set_image_decoder",
        "mind_web_engine_load_url",
        "mind_web_engine_load_html",
        "mind_web_engine_eval_js",
        "mind_web_engine_mouse_move",
        "mind_web_engine_mouse_button",
        "mind_web_engine_mouse_wheel",
        "mind_web_engine_key_event",
        "mind_web_engine_render_bgra",
        "mind_web_engine_render_rgba",
        "mind_web_engine_render_png_file",
        "mind_web_decode_image_rgba",
    ] {
        assert!(embed_hdr.contains(sym), "mind_webview_embed.h missing {sym}");
    }

    for arch in ["x86_64", "aarch64"] {
        let eng_ld = Command::new(root.join("ports/ladybird/build.sh"))
            .arg("--print-engine-ldflags")
            .arg(arch)
            .output()
            .expect("build.sh --print-engine-ldflags");
        assert!(eng_ld.status.success());
        let eng_str = String::from_utf8_lossy(&eng_ld.stdout);
        assert!(eng_str.contains("libladybird_mind_engine.a") && eng_str.contains("-lskia"));

        let img_ld = Command::new(root.join("ports/ladybird/build.sh"))
            .arg("--print-imagedecoder-ldflags")
            .arg(arch)
            .output()
            .expect("build.sh --print-imagedecoder-ldflags");
        assert!(img_ld.status.success());
        let img_str = String::from_utf8_lossy(&img_ld.stdout);
        assert!(img_str.contains("libladybird_mind_imagedecoder.a"));
    }
}

#[test]
fn itanium_rtti_runtime_cross_compiles_for_x86_64_and_aarch64() {
    let root = repo_root();
    let tmp = make_temp_dir("rtti");
    let guest_cpp = tmp.join("rtti_guest.cpp");
    fs::write(
        &guest_cpp,
        r#"
#include <mind/request.h>
#include <typeinfo>
#include <cstring>

MIND_REQUEST(MIND_REQUEST_CONSOLE, 32);
MIND_ABOUT("Itanium RTTI host smoke guest");

struct BaseA { virtual ~BaseA() = default; int a = 1; };
struct BaseB { virtual ~BaseB() = default; int b = 2; };
struct Derived : BaseA, virtual BaseB { int d = 3; };
struct Unrelated : BaseA { int u = 4; };

int main() {
    Derived obj;
    BaseA* pa = &obj;
    BaseB* pb = dynamic_cast<BaseB*>(pa);
    Derived* pd = dynamic_cast<Derived*>(pb);
    Unrelated* pu = dynamic_cast<Unrelated*>(pa);
    if (!pb || pd != &obj || pu != nullptr)
        return 1;
    return std::strlen(typeid(*pa).name()) > 0 ? 0 : 2;
}
"#,
    )
    .expect("write rtti_guest.cpp");

    for arch in ["x86_64", "aarch64"] {
        let out_elf = tmp.join(format!("rtti_{arch}.elf"));
        let status = Command::new(root.join("ports/toolchain/mind-cxx"))
            .arg(format!("--target={arch}-unknown-mind"))
            .arg("-O2")
            .arg("-frtti")
            .arg(&guest_cpp)
            .arg(root.join("ports/ladybird/mind_cxxabi_rtti.cpp"))
            .arg("-o")
            .arg(&out_elf)
            .status()
            .expect("invoke mind-cxx with -frtti");
        assert!(status.success(), "mind-cxx -frtti failed for {arch}");

        let check = Command::new("python3")
            .arg("-B")
            .arg(root.join("ports/toolchain/check_elf.py"))
            .arg("--quiet")
            .arg("--arch")
            .arg(arch)
            .arg(&out_elf)
            .status()
            .expect("invoke check_elf.py");
        assert!(check.success(), "check_elf.py failed on RTTI ELF for {arch}");
    }

    let _ = fs::remove_dir_all(&tmp);
}

#[test]
fn cached_ladybird_archive_builds_valid_mind_elfs() {
    let root = repo_root();
    let Some(archive) = find_cached_archive() else {
        eprintln!(
            "SKIP cached Ladybird ELF build check: {} not in local cache",
            PINNED_COMMIT
        );
        return;
    };

    let check_arch = Command::new("python3")
        .arg("-B")
        .arg(root.join("ports/ladybird/fetch.py"))
        .arg("--check-archive")
        .arg(&archive)
        .status()
        .expect("verify cached archive sha256");
    assert!(check_arch.success(), "cached Ladybird archive failed SHA-256 verification");

    let tmp_extract = make_temp_dir("patchcheck");
    let extract_ok = Command::new("python3")
        .arg("-B")
        .arg(root.join("ports/ladybird/fetch.py"))
        .arg("--archive")
        .arg(&archive)
        .arg("--out-dir")
        .arg(&tmp_extract)
        .status()
        .expect("extract and apply all patches cleanly");
    let _ = fs::remove_dir_all(&tmp_extract);
    assert!(extract_ok.success(), "fetch.py clean extraction + 0001/0002/0003 patch application failed");

    let abi_src = fs::read_to_string(root.join("common/abi.rs")).expect("read common/abi.rs");
    let repo_abi = abi_src
        .lines()
        .find_map(|line| {
            let trimmed = line.trim();
            let rest = trimmed.strip_prefix("pub const ABI_VERSION: u32 =")?;
            Some(rest.trim().trim_end_matches(';').trim().to_string())
        })
        .expect("parse ABI_VERSION from common/abi.rs");

    for arch in ["x86_64", "aarch64"] {
        let js_elf = root.join(format!("ports/target/ladybird/{arch}/js.elf"));
        let t262_elf = root.join(format!("ports/target/ladybird/{arch}/test262-runner.elf"));
        let headless_elf = root.join(format!("ports/target/ladybird/{arch}/headless-browser.elf"));
        let stamped_abi = fs::read_to_string(root.join(format!("ports/target/ladybird/{arch}/.abi_version")))
            .unwrap_or_default();
        let required_archives = [
            "libladybird_mind_engine.a",
            "libladybird_mind_engine_rust.a",
            "libladybird_mind_imagedecoder.a",
            "libladybird_mind_imagedecoder_rust.a",
        ];
        let archives_ok = required_archives
            .iter()
            .all(|a| root.join(format!("ports/target/ladybird/{arch}/{a}")).is_file());
        if !js_elf.is_file()
            || !t262_elf.is_file()
            || !headless_elf.is_file()
            || !archives_ok
            || stamped_abi.trim() != repo_abi
        {
            let status = Command::new(root.join("ports/ladybird/build.sh"))
                .arg(arch)
                .status()
                .expect("run ports/ladybird/build.sh");
            assert!(status.success(), "ports/ladybird/build.sh {arch} failed");
        }
        for archive_file in required_archives {
            let p = root.join(format!("ports/target/ladybird/{arch}/{archive_file}"));
            assert!(p.is_file(), "missing expected archive {}", p.display());
        }
        for bin in [&js_elf, &t262_elf, &headless_elf] {
            let ok = Command::new("python3")
                .arg("-B")
                .arg(root.join("ports/toolchain/check_elf.py"))
                .arg("--quiet")
                .arg("--arch")
                .arg(arch)
                .arg(bin)
                .status()
                .expect("check_elf.py on Ladybird binary");
            assert!(ok.success(), "check_elf.py failed for {}", bin.display());
        }
    }
}
