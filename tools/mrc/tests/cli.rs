// Integration tests for the host `tools/mrc` CLI binary (650-DEV-0022).

use std::fs;
use std::process::Command;

#[test]
fn cli_dump_libmind_build_both_archs_and_inspect() {
    let bin = env!("CARGO_BIN_EXE_mrc");
    let tmp = std::env::temp_dir().join(format!("mind-tools-mrc-cli-{}", std::process::id()));
    let _ = fs::remove_dir_all(&tmp);
    fs::create_dir_all(&tmp).unwrap();

    let lib_path = tmp.join("libmind.rs");
    let app_path = tmp.join("app.rs");
    let util_path = tmp.join("util.rs");
    let x86_elf = tmp.join("app-x86_64.elf");
    let a64_elf = tmp.join("app-aarch64.elf");

    // 1. dump-libmind
    let dump = Command::new(bin)
        .args(["dump-libmind", "-o", lib_path.to_str().unwrap()])
        .output()
        .unwrap();
    assert!(dump.status.success(), "stderr: {}", String::from_utf8_lossy(&dump.stderr));
    assert!(lib_path.metadata().unwrap().len() > 4000);

    // 2. Write multi-file program
    fs::write(&util_path, "pub fn triple(x: u64) -> u64 { return x * 3; }\n").unwrap();
    fs::write(
        &app_path,
        "#![no_std]\n#![no_main]\nmod util;\nmind::request!(mind::REQUEST_CONSOLE);\npub fn main() {\n    mind::console::println_u64(util::triple(14));\n}\n",
    )
    .unwrap();

    // 3. Build for x86_64 and aarch64
    for (arch, out_elf) in [("x86_64", &x86_elf), ("aarch64", &a64_elf)] {
        let b1 = Command::new(bin)
            .args([
                "build",
                "--arch",
                arch,
                "--lib",
                lib_path.to_str().unwrap(),
                app_path.to_str().unwrap(),
                util_path.to_str().unwrap(),
                "-o",
                out_elf.to_str().unwrap(),
            ])
            .output()
            .unwrap();
        assert!(b1.status.success(), "build failed: {}", String::from_utf8_lossy(&b1.stderr));
        let stdout1 = String::from_utf8_lossy(&b1.stdout);
        assert!(stdout1.contains(&format!("ARCH={}", arch)), "stdout: {}", stdout1);

        let bytes1 = fs::read(out_elf).unwrap();

        // Build again without `--lib` (embedded default libmind) -> must match byte-for-byte!
        let out2_path = tmp.join(format!("app2-{}.elf", arch));
        let b2 = Command::new(bin)
            .args([
                "build",
                "--arch",
                arch,
                app_path.to_str().unwrap(),
                util_path.to_str().unwrap(),
                "-o",
                out2_path.to_str().unwrap(),
            ])
            .output()
            .unwrap();
        assert!(b2.status.success());
        let bytes2 = fs::read(&out2_path).unwrap();
        assert_eq!(bytes1, bytes2, "embedded vs --lib libmind.rs differed on {}", arch);

        // Inspect ELF64
        let insp = Command::new(bin)
            .args(["inspect", out_elf.to_str().unwrap()])
            .output()
            .unwrap();
        assert!(insp.status.success());
        let insp_out = String::from_utf8_lossy(&insp.stdout);
        assert!(insp_out.contains("MINDREQ2 FLAGS=0x00000001"));
        assert!(insp_out.contains("PT_LOAD R-X"));
    }

    let _ = fs::remove_dir_all(&tmp);
}
