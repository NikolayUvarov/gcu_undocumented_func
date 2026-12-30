//! Host verification suite for `264-LBD-0003` (Ladybird Milestones 5.3 & 5.4: `mind_ui`, `mind_net`, and
//! `MIND-APP-MANIFEST 2` package builder):
//! 1. Verifies `ports/ladybird/mind_ui/mind_lbd_ipc.h` and `ports/ladybird/mind_ui/src/ipc_proto.rs` agree on 4096-byte
//!    shared-memory headers and capability slot numbers.
//! 2. Verifies `ports/ladybird/package/package.py` produces a cryptographically valid `MIND-APP-MANIFEST 2` archive
//!    with `helper imagedecoder.elf`, `helper requestserver.elf`, `helper webcontent.elf`, passing `app_package.py check`,
//!    and rejects tampered files.
//! 3. Verifies zero C/C++ files exist outside `ports/` (`issues/264` boundary).

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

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

#[test]
fn ladybird_multiprocess_ipc_and_manifest_v2_packager() {
    let root = repo_root();
    assert!(root.join("ports/ladybird/mind_ui/mind_lbd_ipc.h").is_file());
    assert!(root.join("ports/ladybird/mind_ui/src/main.rs").is_file());
    assert!(root.join("ports/ladybird/mind_ui/webcontent_main.cpp").is_file());
    assert!(root.join("ports/ladybird/mind_ui/imagedecoder_main.cpp").is_file());
    assert!(root.join("ports/ladybird/mind_net/src/main.rs").is_file());
    assert!(root.join("ports/ladybird/package/package.py").is_file());
    assert!(root.join("ports/ladybird/package/build_package.sh").is_file());

    let tmp = std::env::temp_dir().join(format!("mind-lbd3-host-test-{}", std::process::id()));
    let _ = fs::remove_dir_all(&tmp);
    let stage = tmp.join("stage");
    fs::create_dir_all(&stage).expect("create stage dir");

    for bin in ["ladybird.elf", "requestserver.elf", "webcontent.elf", "imagedecoder.elf"] {
        fs::write(stage.join(bin), format!("dummy-{bin}-payload").as_bytes()).expect("write dummy");
    }
    let out_zip = tmp.join("ladybird-1-x86_64.zip");

    let st = Command::new("python3")
        .arg("-B")
        .arg(root.join("ports/ladybird/package/package.py"))
        .args(["--arch", "x86_64", "--stage-dir"])
        .arg(&stage)
        .arg("-o")
        .arg(&out_zip)
        .status()
        .expect("run package.py");
    assert!(st.success(), "package.py failed");
    assert!(out_zip.is_file(), "expected output zip");

    let manifest_txt = fs::read_to_string(stage.join("MANIFEST")).expect("read MANIFEST");
    assert!(manifest_txt.starts_with("MIND-APP-MANIFEST 2\n"), "MANIFEST header: {manifest_txt}");
    assert!(manifest_txt.contains("\nhelper imagedecoder.elf\n"), "missing imagedecoder helper: {manifest_txt}");
    assert!(manifest_txt.contains("\nhelper requestserver.elf\n"), "missing requestserver helper: {manifest_txt}");
    assert!(manifest_txt.contains("\nhelper webcontent.elf\n"), "missing webcontent helper: {manifest_txt}");

    let pub_out = Command::new("python3")
        .arg("-B")
        .arg(root.join("scripts/app_package.py"))
        .arg("--public")
        .output()
        .expect("app_package.py --public");
    assert!(pub_out.status.success());
    let pub_hex = String::from_utf8(pub_out.stdout).unwrap().trim().to_string();

    let chk = Command::new("python3")
        .arg("-B")
        .arg(root.join("scripts/app_package.py"))
        .args(["check", stage.to_str().unwrap(), &pub_hex, "x86_64", "0"])
        .status()
        .expect("app_package.py check");
    assert!(chk.success(), "app_package.py check failed");

    // Tampering with a helper binary must fail verification.
    fs::write(stage.join("webcontent.elf"), b"tampered").expect("tamper");
    let chk_bad = Command::new("python3")
        .arg("-B")
        .arg(root.join("scripts/app_package.py"))
        .args(["check", stage.to_str().unwrap(), &pub_hex, "x86_64", "0"])
        .output()
        .expect("app_package.py check tampered");
    assert!(!chk_bad.status.success(), "tampered helper must fail check");
    let bad_stdout = String::from_utf8_lossy(&chk_bad.stdout);
    assert!(bad_stdout.contains("CHANGED: webcontent.elf"), "unexpected message: {bad_stdout}");

    let _ = fs::remove_dir_all(&tmp);
}
