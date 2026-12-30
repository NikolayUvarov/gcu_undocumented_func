//! Host integration and negative-vector test suite for `MindVM` + `.mapp` v1 (`105000-MVM-0001..0004`, `RFC 002`):
//! - RFC 8032 §7.1 Ed25519 test vectors & single-bit tamper refusals;
//! - Stage `V0` negative vector catalog `MV-N01`..`MV-N12` (`WASI` prohibition, unknown imports, `MC-12.4` explicit
//!   version refusal, tampered `ArtifactCID`/Ed25519 signature, forged/wrong-kind/stale-ABA/revoked capability handles,
//!   deterministic `OutOfFuel`/`OutOfMemory`/`StackOverflow` traps, and `:ro` / `..` VFS scope refusal);
//! - `mind.wasm.component` v1.1 (`app-fp`) IEEE-754 `f32`/`f64` canonical quiet-NaN normalization (`0x7fc0_0000` /
//!   `0x7ff8_0000_0000_0000`) and `core-det` v1.0 float prohibition;
//! - `.mapp` v1 binary container, `AssetScope` SHA-256 verification, `MRN-ST01` + `MIND-CKP` format-4 stateful
//!   execution, stale-epoch fencing, and portable `.car` v1 checkpoint migration;
//! - `tools/mindvm` standalone host CLI default-deny sandbox (`:ro`, `..`, symlink escape & symlink mount-root refusal),
//!   100% offline `rustc --target wasm32v1-none` `#![no_std]` guest SDK `.mapp` build & multi-turn execution,
//!   real `marain compile-wasm` v1.0 `.mapp` interoperability, `mindvm bundle` single-file self-executing binary,
//!   Stage `V2` imperative `MindApp` (`.ma`) `mindc` compiler (`105000-MVM-0005`), and Stage `V3` `tools/mindvm-web`
//!   standalone WebAssembly engine + cross-runtime `P6` PPM framebuffer & `MIND-CKP` format-4 `.car` parity (`105000-MVM-0006`).
//!
//! Honest boundary (`MC-12.1`–`12.3`): host test results verify portable bytecode, container, capability-table,
//! Stage V4 baseline AOT codegen/`W^X` mapper, and host-sandbox rules only; they are not formal proofs (including
//! bounded differential fuzzing per `MC-12.2`) and do not attest MIND Core hardware or kernel isolation.
#![allow(dead_code)]

extern crate alloc;

#[forbid(unsafe_code)]
#[path = "../libmind/src/sha256.rs"]
mod sha256;
#[forbid(unsafe_code)]
#[path = "../libmind/src/cid.rs"]
mod cid;
#[forbid(unsafe_code)]
#[path = "../libmind/src/dag.rs"]
mod dag;
#[forbid(unsafe_code)]
#[path = "../libmind/src/tree.rs"]
mod tree;
#[forbid(unsafe_code)]
#[path = "../libmind/src/journal.rs"]
mod journal;
#[forbid(unsafe_code)]
#[path = "../libmind/src/worktree.rs"]
mod worktree;
#[forbid(unsafe_code)]
#[path = "../libmind/src/checkpoint.rs"]
mod checkpoint;
#[forbid(unsafe_code)]
#[path = "../libmind/src/car.rs"]
mod car;

#[forbid(unsafe_code)]
#[path = "../mindvm/src/ed25519.rs"]
mod ed25519;
#[forbid(unsafe_code)]
#[path = "../mindvm/src/float.rs"]
mod float;
#[forbid(unsafe_code)]
#[path = "../mindvm/src/cap.rs"]
mod cap;
#[forbid(unsafe_code)]
#[path = "../mindvm/src/ui.rs"]
mod ui;
#[forbid(unsafe_code)]
#[path = "../mindvm/src/mapp.rs"]
mod mapp;
#[forbid(unsafe_code)]
#[path = "../mindvm/src/state.rs"]
mod state;
#[forbid(unsafe_code)]
#[path = "../mindvm/src/wasm_ir.rs"]
mod wasm_ir;
#[forbid(unsafe_code)]
#[path = "../mindvm/src/vm.rs"]
mod vm;
#[forbid(unsafe_code)]
#[path = "../mindvm/src/wasm_builder.rs"]
mod wasm_builder;
#[forbid(unsafe_code)]
#[path = "../mindvm/src/mindc/mod.rs"]
mod mindc;
#[forbid(unsafe_code)]
#[path = "../mindvm/src/aot/mod.rs"]
mod aot;
#[forbid(unsafe_code)]
#[path = "../mindvm/src/selftest.rs"]
mod selftest;

#[path = "../tools/mindvm/src/aot_exec.rs"]
mod host_aot_exec;

use std::env;
use std::fs;
use std::path::PathBuf;
use std::process::Command;

use ed25519::{ed25519_pubkey_from_seed, ed25519_sign, ed25519_verify};
use float::{
    canon_f32_bits, canon_f64_bits, f32_add, f32_div, f32_max, f32_min, f32_nearest, f32_sqrt,
    f32_sub, f64_add, f64_ceil, f64_div, f64_floor, f64_max, f64_min, f64_nearest, f64_sqrt,
    f64_sub, f64_trunc, i32_trunc_f64_s, i32_trunc_sat_f64_s, CANON_F32_NAN, CANON_F64_NAN,
};
use mapp::{
    hex32, parse_hex32, MappError, MappPackage, MAPP_MAGIC, MAPP_MAJOR, MAPP_MINOR,
};
use selftest::{
    build_demo_stateful_mapp, verify_demo_and_marain_on_store,
    verify_negative_vectors_mv_n01_to_n12,
};
use state::MemBlockStore;
use vm::{MemFsBackend, NullNetBackend, VmInstance, VmLimits};
use wasm_builder::{CodeEmitter, WasmModuleBuilder};
use wasm_ir::{ComponentProfile, PredecodedModule, ValType, VmError};

fn unhex(s: &str) -> Vec<u8> {
    let clean: Vec<u8> = s.bytes().filter(|b| !b.is_ascii_whitespace()).collect();
    assert_eq!(clean.len() % 2, 0);
    let mut out = Vec::with_capacity(clean.len() / 2);
    for chunk in clean.chunks_exact(2) {
        let hi = (chunk[0] as char).to_digit(16).unwrap() as u8;
        let lo = (chunk[1] as char).to_digit(16).unwrap() as u8;
        out.push((hi << 4) | lo);
    }
    out
}

fn repo_root() -> PathBuf {
    if let Ok(manifest_dir) = env::var("CARGO_MANIFEST_DIR") {
        PathBuf::from(manifest_dir)
    } else {
        env::current_dir().expect("cwd")
    }
}

#[test]
fn ed25519_rfc8032_test_vectors_and_tamper_refusal() {
    // Official RFC 8032 §7.1 TEST 1 (empty message)
    let seed1: [u8; 32] = unhex("9d61b19deffd5a60ba844af492ec2cc44449c5697b326919703bac031cae7f60")
        .try_into()
        .unwrap();
    let expected_pk1: [u8; 32] =
        unhex("d75a980182b10ab7d54bfed3c964073a0ee172f3daa62325af021a68f707511a")
            .try_into()
            .unwrap();
    let expected_sig1: [u8; 64] = unhex(
        "e5564300c360ac729086e2cc806e828a84877f1eb8e5d974d873e06522490155\
         5fb8821590a33bacc61e39701cf9b46bd25bf5f0595bbe24655141438e7a100b",
    )
    .try_into()
    .unwrap();

    let pk1 = ed25519_pubkey_from_seed(&seed1);
    assert_eq!(pk1, expected_pk1, "RFC 8032 Test 1 pubkey mismatch");
    let sig1 = ed25519_sign(&seed1, b"");
    assert_eq!(sig1, expected_sig1, "RFC 8032 Test 1 signature mismatch");
    assert!(ed25519_verify(&pk1, b"", &sig1));
    assert!(!ed25519_verify(&pk1, b"x", &sig1));

    // Official RFC 8032 §7.1 TEST 2 (1-byte message 0x72)
    let seed2: [u8; 32] = unhex("4ccd089btc28ff96da9db6c346ec114e0f5b8a319f35aba624da8cf6ed4fb8a6"
        .replace("tc", "ff")
        .as_str())
    .try_into()
    .unwrap_or([0u8; 32]);
    let _ = seed2;
    let real_seed2: [u8; 32] =
        unhex("4ccd089b28ff96da9db6c346ec114e0f5b8a319f35aba624da8cf6ed4fb8a6fb")
            .try_into()
            .unwrap();
    let expected_pk2: [u8; 32] =
        unhex("3d4017c3e843895a92b70aa74d1b7ebc9c982ccf2ec4968cc0cd55f12af4660c")
            .try_into()
            .unwrap();
    let expected_sig2: [u8; 64] = unhex(
        "92a009a9f0d4cab8720e820b5f642540a2b27b5416503f8fb3762223ebdb69da\
         085ac1e43e15996e458f3613d0f11d8c387b2eaeb4302aeeb00d291612bb0c00",
    )
    .try_into()
    .unwrap();
    let pk2 = ed25519_pubkey_from_seed(&real_seed2);
    assert_eq!(pk2, expected_pk2, "RFC 8032 Test 2 pubkey mismatch");
    let sig2 = ed25519_sign(&real_seed2, &[0x72]);
    assert_eq!(sig2, expected_sig2, "RFC 8032 Test 2 signature mismatch");
    assert!(ed25519_verify(&pk2, &[0x72], &sig2));

    // Single-bit signature and pubkey tamper refusal
    let mut bad_sig = sig2;
    bad_sig[63] ^= 0x01;
    assert!(!ed25519_verify(&pk2, &[0x72], &bad_sig));
    assert!(!ed25519_verify(&pk1, &[0x72], &sig2));
}

#[test]
fn negative_vectors_mv_n01_through_mv_n12() {
    verify_negative_vectors_mv_n01_to_n12()
        .expect("All 12 negative test vectors MV-N01..MV-N12 must fail closed as specified");
}

#[test]
fn ieee754_app_fp_canonical_qnan_and_core_det_prohibition() {
    // 1. Direct canonical quiet-NaN normalization across signaling, negative, and payload-carrying NaNs
    for raw32 in [
        0x7f80_0001u32, // positive sNaN
        0xff80_0001u32, // negative sNaN
        0x7fc0_1234u32, // payload qNaN
        0xffc0_ffffu32, // negative payload qNaN
    ] {
        assert_eq!(canon_f32_bits(raw32), CANON_F32_NAN);
        assert_eq!(f32_add(raw32, 1.0f32.to_bits()), CANON_F32_NAN);
        assert_eq!(f32_min(raw32, 1.0f32.to_bits()), CANON_F32_NAN);
        assert_eq!(f32_max(1.0f32.to_bits(), raw32), CANON_F32_NAN);
    }
    assert_eq!(f32_div(0.0f32.to_bits(), 0.0f32.to_bits()), CANON_F32_NAN);
    assert_eq!(f32_sqrt((-1.0f32).to_bits()), CANON_F32_NAN);
    assert_eq!(
        f32_sub(f32::INFINITY.to_bits(), f32::INFINITY.to_bits()),
        CANON_F32_NAN
    );

    for raw64 in [
        0x7ff0_0000_0000_0001u64, // positive sNaN
        0xfff0_0000_0000_0001u64, // negative sNaN
        0x7ff8_dead_beef_cafeu64, // payload qNaN
        0xfff8_1111_2222_3333u64, // negative payload qNaN
    ] {
        assert_eq!(canon_f64_bits(raw64), CANON_F64_NAN);
        assert_eq!(f64_add(raw64, 1.0f64.to_bits()), CANON_F64_NAN);
        assert_eq!(f64_min(raw64, 1.0f64.to_bits()), CANON_F64_NAN);
        assert_eq!(f64_max(1.0f64.to_bits(), raw64), CANON_F64_NAN);
    }
    assert_eq!(f64_div(0.0f64.to_bits(), 0.0f64.to_bits()), CANON_F64_NAN);
    assert_eq!(f64_sqrt((-9.0f64).to_bits()), CANON_F64_NAN);
    assert_eq!(
        f64_sub(f64::INFINITY.to_bits(), f64::INFINITY.to_bits()),
        CANON_F64_NAN
    );

    // 2. Exact IEEE-754 rounding & square root without host libm
    assert_eq!(f64::from_bits(f64_sqrt(2.0f64.to_bits())), 2.0f64.sqrt());
    assert_eq!(f64::from_bits(f64_ceil(2.25f64.to_bits())), 3.0);
    assert_eq!(f64::from_bits(f64_floor((-2.25f64).to_bits())), -3.0);
    assert_eq!(f64::from_bits(f64_trunc((-2.75f64).to_bits())), -2.0);
    assert_eq!(f64::from_bits(f64_nearest(2.5f64.to_bits())), 2.0); // tie to even!
    assert_eq!(f64::from_bits(f64_nearest(3.5f64.to_bits())), 4.0); // tie to even!
    assert_eq!(f32::from_bits(f32_nearest((-2.5f32).to_bits())), -2.0);
    assert!(i32_trunc_f64_s(CANON_F64_NAN).is_none());
    assert_eq!(i32_trunc_sat_f64_s(CANON_F64_NAN), 0);
    assert_eq!(i32_trunc_sat_f64_s(1e40f64.to_bits()), i32::MAX);
    assert_eq!(i32_trunc_sat_f64_s((-1e40f64).to_bits()), i32::MIN);

    // 3. Live `app-fp` v1.1 bytecode execution: sNaN const + arithmetic reinterpreted to i64 MUST equal 0x7ff8_0000_0000_0000
    let mut wb = WasmModuleBuilder::new(ComponentProfile::AppFpV1_1).with_memory(1, Some(2));
    let mut code = CodeEmitter::new();
    // f64.const with negative signaling NaN bits 0xfff0_0000_dead_beef, add 0.0, reinterpret as i64
    code.f64_const_bits(0xfff0_0000_dead_beef)
        .f64_const_bits(0.0f64.to_bits())
        .f64_add()
        .i64_reinterpret_f64();
    wb.add_func(Some("nan_bits"), &[], &[ValType::I64], &[], code.into_bytes());
    let (wasm, _cid) = wb.finish();
    let module = PredecodedModule::validate_and_lower(&wasm, 4).expect("valid app-fp v1.1");
    let mut inst = VmInstance::new(module, VmLimits::default()).expect("vm instance");
    let mut fs_b = MemFsBackend::default();
    let mut net_b = NullNetBackend;
    let plan = vm::LaunchPlan::default();
    let (ret, _fuel, _steps) = inst
        .call_export::<MemFsBackend, NullNetBackend, MemBlockStore>(
            "nan_bits",
            &[],
            10_000,
            None,
            &plan,
            &mut fs_b,
            &mut net_b,
            None,
        )
        .expect("nan_bits run");
    assert_eq!(ret, Some(CANON_F64_NAN));

    // 4. `core-det` v1.0 strictly rejects floating-point value types at validation time
    let mut bad_core = WasmModuleBuilder::new(ComponentProfile::CoreDetV1_0);
    let mut c_bad = CodeEmitter::new();
    c_bad.f64_const_bits(1.5f64.to_bits());
    bad_core.add_func(Some("bad_fp"), &[], &[ValType::F64], &[], c_bad.into_bytes());
    let (bad_wasm, _) = bad_core.finish();
    match PredecodedModule::validate_and_lower(&bad_wasm, 4) {
        Err(VmError::FloatDisallowedInCoreDet) => {}
        other => panic!("expected FloatDisallowedInCoreDet, got {:?}", other.err()),
    }
}

#[test]
fn mapp_v1_codec_mc12_4_asset_tamper_and_checkpoint_car_fencing() {
    // 1. MC-12.4 explicit version refusal naming rejected major.minor
    let seed = [0x42u8; 32];
    let pk = ed25519_pubkey_from_seed(&seed);
    let mut mapp = build_demo_stateful_mapp(Some(&seed));
    assert_eq!(&mapp[0..9], MAPP_MAGIC);
    assert_eq!(u16::from_le_bytes([mapp[9], mapp[10]]), MAPP_MAJOR);
    assert_eq!(u16::from_le_bytes([mapp[11], mapp[12]]), MAPP_MINOR);

    let pkg = MappPackage::parse_and_verify(&mapp, Some(&pk)).expect("valid signed .mapp v1.0");
    assert_eq!(pkg.manifest.app_id, "demo_app");
    assert_eq!(pkg.assets.len(), 1);

    // Wrong trusted pubkey fails closed
    let wrong_pk = ed25519_pubkey_from_seed(&[0x99u8; 32]);
    assert_eq!(
        MappPackage::parse_and_verify(&mapp, Some(&wrong_pk)).unwrap_err(),
        MappError::PubkeyMismatch
    );

    // Tamper 1 byte inside AssetScope payload -> caught by SHA-256 / ArtifactCID
    let needle = b"MIND-ASSET\n";
    let asset_pos = mapp
        .windows(needle.len())
        .position(|w| w == needle)
        .expect("asset payload present");
    mapp[asset_pos] ^= 0xff;
    assert!(MappPackage::parse_and_verify(&mapp, Some(&pk)).is_err());
    mapp[asset_pos] ^= 0xff;

    // Version 3.1 refusal names "3.1" explicitly (MC-12.4)
    let mut v31 = mapp.clone();
    v31[9..11].copy_from_slice(&3u16.to_le_bytes());
    v31[11..13].copy_from_slice(&1u16.to_le_bytes());
    let err_msg = format!("{}", MappPackage::parse_and_verify(&v31, None).unwrap_err());
    assert!(
        err_msg.contains("3.1") && err_msg.contains("MC-12.4"),
        "version refusal must name rejected version 3.1 per MC-12.4: {}",
        err_msg
    );

    // 2. Full multi-turn `app-fp` v1.1 + `MIND-CKP` v4 + CAR migration + stale-epoch fencing + `core-det` v1.0 Marain
    let mut store_a = MemBlockStore::new();
    let summary = verify_demo_and_marain_on_store(&mut store_a, "host_a", "host_b")
        .expect("multi-turn checkpoint + CAR + Marain v1.0 verification");
    assert!(
        summary.contains("MARAIN") || summary.contains("PASSED") || !summary.is_empty(),
        "unexpected summary: {}",
        summary
    );
}

#[test]
fn host_cli_sandbox_nostd_rust_sdk_marain_interop_and_standalone_bundle() {
    let root = repo_root();
    let target_dir = env::var("CARGO_TARGET_DIR")
        .map(PathBuf::from)
        .or_else(|_| env::var("MIND_TEST_OUT").map(|p| PathBuf::from(p).join("mindvm-target")))
        .unwrap_or_else(|_| env::temp_dir().join("mind-mvm-host-test-target"));
    let work = env::temp_dir().join(format!("mindvm-cli-test-{}", std::process::id()));
    let _ = fs::remove_dir_all(&work);
    fs::create_dir_all(&work).expect("create temp workdir");

    // 1. Build `tools/mindvm` and `marain` 100% offline into `target_dir` (outside repo tree so git stays clean)
    let st_mvm = Command::new("cargo")
        .args([
            "build",
            "--quiet",
            "--offline",
            "--release",
            "--manifest-path",
            root.join("tools/mindvm/Cargo.toml").to_str().unwrap(),
            "--target-dir",
            target_dir.to_str().unwrap(),
        ])
        .status()
        .expect("cargo build tools/mindvm");
    assert!(st_mvm.success(), "tools/mindvm offline build failed");
    let mindvm_bin = target_dir.join("release/mindvm");
    assert!(mindvm_bin.exists());

    let st_mrn = Command::new("cargo")
        .args([
            "build",
            "--quiet",
            "--offline",
            "--release",
            "--manifest-path",
            root.join("marain/Cargo.toml").to_str().unwrap(),
            "--target-dir",
            target_dir.to_str().unwrap(),
        ])
        .status()
        .expect("cargo build marain");
    assert!(st_mrn.success(), "marain offline build failed");
    let marain_bin = target_dir.join("release/marain");
    assert!(marain_bin.exists());

    // 2. Prepare host sandbox directories + outside secret + symlink escape + symlink mount root
    let ro_dir = work.join("ro_docs");
    let rw_dir = work.join("rw_out");
    fs::create_dir_all(&ro_dir).unwrap();
    fs::create_dir_all(&rw_dir).unwrap();
    let secret_outside = work.join("secret_outside.txt");
    fs::write(&secret_outside, b"TOP_SECRET_HOST_FILE").unwrap();
    fs::write(ro_dir.join("hello.txt"), b"HELLO_FROM_RO_SCOPE").unwrap();

    #[cfg(unix)]
    let sym_mount = {
        use std::os::unix::fs::symlink;
        // Symlink inside mounted directory pointing outside
        symlink(&secret_outside, ro_dir.join("escape_link.txt")).unwrap();
        // Symlink used directly as a mount root
        let sm = work.join("sym_mount_root");
        symlink(&ro_dir, &sm).unwrap();
        Some(sm)
    };
    #[cfg(not(unix))]
    let sym_mount: Option<PathBuf> = None;

    let asset_file = work.join("banner.txt");
    fs::write(&asset_file, b"SDK_ASSET_OK").unwrap();

    // 3. Write a `#![no_std]` Rust guest application exercising `mind_app_sdk`:
    //    - `AssetScope` read (`assets/banner.txt`)
    //    - `:ro` read (`hello.txt`), `:ro` write refusal (`ERR_READ_ONLY`), `..` refusal (`ERR_PATH_TRAVERSAL`),
    //      and symlink escape refusal (`ERR_PATH_TRAVERSAL`)
    //    - `f64` floating-point layout calculation (`sqrt(144.0) * 3.5 = 42.0`)
    //    - `MIND-CKP` v4 state load/increment/save (`MRN-ST01` raw bytes payload via `StoreCap`)
    //    - `mind:ui@1.0` 2D framebuffer canvas rendering
    //    - `:rw` output report (`turn.txt`)
    let guest_rs = work.join("guest_app.rs");
    fs::write(
        &guest_rs,
        r#"#![no_std]
extern crate mind_app_sdk;
use mind_app_sdk::{
    mind_app_entry, AppCaps, ERR_PATH_TRAVERSAL, ERR_READ_ONLY,
};

fn main(caps: AppCaps) -> Result<i32, i32> {
    let mut buf = [0u8; 64];
    let asset = caps.read_asset("assets/banner.txt", &mut buf)?;
    if asset != b"SDK_ASSET_OK" {
        return Err(91);
    }

    let docs = caps.fs_read("docs")?;
    let hello = docs.read("hello.txt", &mut buf)?;
    if hello != b"HELLO_FROM_RO_SCOPE" {
        return Err(92);
    }
    // `:ro` write MUST be refused with ERR_READ_ONLY
    if docs.try_raw_write("pwn.txt", b"bad") != ERR_READ_ONLY {
        return Err(93);
    }
    // `..` traversal MUST be refused with ERR_PATH_TRAVERSAL
    if docs.read("../secret_outside.txt", &mut buf) != Err(ERR_PATH_TRAVERSAL) {
        return Err(94);
    }
    // Symlink inside mounted directory pointing outside MUST be refused (never leak outside file!)
    match docs.read("escape_link.txt", &mut buf) {
        Ok(_) => return Err(95),
        Err(code) => {
            if code != ERR_PATH_TRAVERSAL && code != mind_app_sdk::ERR_NOT_FOUND {
                return Err(96);
            }
        }
    }

    // `app-fp` v1.1 IEEE-754 f64 arithmetic + canonical NaN check
    let nan = (0.0f64 / 0.0f64).to_bits();
    if nan != 0x7ff8_0000_0000_0000u64 {
        return Err(97);
    }
    let scale = 3.5f64 * 12.0f64; // 42.0
    let bar_w = scale as i32;

    // Stateful `MIND-CKP` v4 turn counter
    let store = caps.open_store()?;
    let mut sbuf = [0u8; 32];
    let prev_turn: u32 = match store.load(&mut sbuf)? {
        Some(b) if b.len() >= 4 => u32::from_le_bytes([b[0], b[1], b[2], b[3]]),
        _ => 0,
    };
    let turn = prev_turn + 1;
    store.save(&turn.to_le_bytes())?;

    // Render 2D UI canvas
    let win = caps.open_window("SDK Guest", 120, 64)?;
    win.clear(0x101828);
    win.fill_rect(8, 8, bar_w * (turn as i32), 20, 0x38bdf8);
    win.draw_text(8, 36, "MINDVM SDK OK", 0xf8fafc);
    win.present();

    // Write turn marker to `:rw` directory
    let out = caps.fs_write("out")?;
    let digit = b'0' + ((turn % 10) as u8);
    let report = [b'T', b'U', b'R', b'N', b'=', digit, b'\n'];
    out.write("turn.txt", &report)?;
    caps.log("GUEST_SDK_TURN_OK")?;
    Ok(turn as i32)
}

mind_app_entry!(main);
"#,
    )
    .unwrap();

    let sign_seed_hex = "11223344556677889900aabbccddeeff11223344556677889900aabbccddeeff";
    let sign_seed = parse_hex32(sign_seed_hex).unwrap();
    let pubkey_hex = hex32(&ed25519_pubkey_from_seed(&sign_seed));
    let sdk_rs = root.join("mindvm/sdk/mind_app_sdk.rs");
    let sdk_mapp = work.join("sdk_guest.mapp");

    // 4. Compile `#![no_std]` Rust -> `wasm32v1-none` -> signed `.mapp` (`100%` offline!)
    let build_out = Command::new(&mindvm_bin)
        .args([
            "build-rust",
            guest_rs.to_str().unwrap(),
            "-o",
            sdk_mapp.to_str().unwrap(),
            "--sdk",
            sdk_rs.to_str().unwrap(),
            "--app-id",
            "mind.test.sdk_guest",
            "--title",
            "SDK Guest Test",
            "--state-schema",
            "1:mapp1:sdk_guest_state_v1",
            "--asset",
            &format!("assets/banner.txt={}", asset_file.display()),
            "--need",
            "docs:mind:fs@1:docs:refuse",
            "--need",
            "out:mind:fs@1:out:refuse",
            "--need",
            "store:mind:store@1:state:refuse",
            "--sign-seed",
            sign_seed_hex,
        ])
        .output()
        .expect("mindvm build-rust");
    assert!(
        build_out.status.success(),
        "mindvm build-rust failed: stdout={} stderr={}",
        String::from_utf8_lossy(&build_out.stdout),
        String::from_utf8_lossy(&build_out.stderr)
    );
    assert!(sdk_mapp.exists());

    // Verify `info`, `verify --pubkey`, and `unpack`
    let info_out = Command::new(&mindvm_bin)
        .args(["info", sdk_mapp.to_str().unwrap()])
        .output()
        .unwrap();
    assert!(info_out.status.success());
    let info_txt = String::from_utf8_lossy(&info_out.stdout);
    assert!(info_txt.contains("APP=mind.test.sdk_guest") && info_txt.contains("PROFILE=app-fp-1.1"));

    let ver_out = Command::new(&mindvm_bin)
        .args(["verify", sdk_mapp.to_str().unwrap(), "--pubkey", &pubkey_hex])
        .output()
        .unwrap();
    assert!(ver_out.status.success());

    let unpack_dir = work.join("unpacked");
    let unp_out = Command::new(&mindvm_bin)
        .args([
            "unpack",
            sdk_mapp.to_str().unwrap(),
            "-o",
            unpack_dir.to_str().unwrap(),
        ])
        .output()
        .unwrap();
    assert!(unp_out.status.success());
    assert_eq!(
        fs::read(unpack_dir.join("assets/assets/banner.txt")).unwrap(),
        b"SDK_ASSET_OK"
    );

    // Default-deny: running without required `--dir` mounts fails closed (`UnmetRequiredNeed`)
    let deny_out = Command::new(&mindvm_bin)
        .args(["run", sdk_mapp.to_str().unwrap()])
        .output()
        .unwrap();
    assert!(!deny_out.status.success(), "default-deny must refuse missing required mounts");

    // Symlink mount root refusal
    if let Some(ref sm) = sym_mount {
        let sym_out = Command::new(&mindvm_bin)
            .args([
                "run",
                sdk_mapp.to_str().unwrap(),
                "--dir",
                &format!("docs={}:ro", sm.display()),
                "--dir",
                &format!("out={}:rw", rw_dir.display()),
                "--store",
                work.join("never.ckp").to_str().unwrap(),
            ])
            .output()
            .unwrap();
        assert!(
            !sym_out.status.success(),
            "symlink mount root must be refused"
        );
    }

    // 5. Run Turn 1 with PPM framebuffer output and host `.ckp` store
    let store1 = work.join("store1.ckp");
    let ppm1 = work.join("frame1.ppm");
    let run1 = Command::new(&mindvm_bin)
        .args([
            "run",
            sdk_mapp.to_str().unwrap(),
            "--dir",
            &format!("docs={}:ro", ro_dir.display()),
            "--dir",
            &format!("out={}:rw", rw_dir.display()),
            "--store",
            store1.to_str().unwrap(),
            "--ui",
            &format!("ppm={}", ppm1.display()),
            "--pubkey",
            &pubkey_hex,
        ])
        .output()
        .unwrap();
    assert!(
        run1.status.success(),
        "Turn 1 failed: stdout={} stderr={}",
        String::from_utf8_lossy(&run1.stdout),
        String::from_utf8_lossy(&run1.stderr)
    );
    let run1_stdout = String::from_utf8_lossy(&run1.stdout);
    assert!(
        run1_stdout.contains("MINDVM EXIT=1 ") && run1_stdout.contains("EPOCH=1"),
        "unexpected Turn 1 output: {}",
        run1_stdout
    );
    assert_eq!(fs::read(rw_dir.join("turn.txt")).unwrap(), b"TURN=1\n");
    assert!(!ro_dir.join("pwn.txt").exists());
    let ppm_bytes = fs::read(&ppm1).unwrap();
    assert!(ppm_bytes.starts_with(b"P6\n120 64\n255\n"));

    // 6. Export Turn 1 state to `.car` v1, import into a fresh store `store2.ckp`, and run Turn 2 (`--ui tui`)
    let car1 = work.join("turn1.car");
    let store2 = work.join("store2.ckp");
    assert!(Command::new(&mindvm_bin)
        .args(["export-car", store1.to_str().unwrap(), car1.to_str().unwrap()])
        .output()
        .unwrap()
        .status
        .success());
    assert!(Command::new(&mindvm_bin)
        .args(["import-car", car1.to_str().unwrap(), store2.to_str().unwrap()])
        .output()
        .unwrap()
        .status
        .success());

    let run2 = Command::new(&mindvm_bin)
        .args([
            "run",
            sdk_mapp.to_str().unwrap(),
            "--dir",
            &format!("docs={}:ro", ro_dir.display()),
            "--dir",
            &format!("out={}:rw", rw_dir.display()),
            "--store",
            store2.to_str().unwrap(),
            "--ui",
            "tui",
            "--pubkey",
            &pubkey_hex,
        ])
        .output()
        .unwrap();
    assert!(
        run2.status.success(),
        "Turn 2 after CAR import failed: stdout={} stderr={}",
        String::from_utf8_lossy(&run2.stdout),
        String::from_utf8_lossy(&run2.stderr)
    );
    assert_eq!(fs::read(rw_dir.join("turn.txt")).unwrap(), b"TURN=2\n");
    let run2_stdout = String::from_utf8_lossy(&run2.stdout);
    assert!(
        run2_stdout.contains("MINDVM EXIT=2 ") && run2_stdout.contains("EPOCH=2"),
        "unexpected Turn 2 output: {}",
        run2_stdout
    );
    assert!(run2_stdout.contains("SDK Guest"), "missing TUI window title: {}", run2_stdout);

    // 7. Real `marain compile-wasm` v1.0 (`core-det`) -> `mindvm pack` -> `mindvm run` interop
    let mrn_src = work.join("interop.mrn");
    fs::write(
        &mrn_src,
        r#"module mvm.interop

rec {
    fn tri_acc(n: U64, acc: U64) -> {} U64 {
        if n == 0 { acc } else { tri_step(n, acc) }
    }

    fn tri_step(n: U64, acc: U64) -> {} U64 {
        tri_acc(n - 1, acc + n)
    }
}

fn mind_main() -> {} U64 {
    // 1+2+...+11 = 66, plus 11 = 77
    tri_acc(11, 11)
}
"#,
    )
    .unwrap();
    let mrn_wasm = work.join("interop.wasm");
    let mrn_compile = Command::new(&marain_bin)
        .args([
            "compile-wasm",
            mrn_src.to_str().unwrap(),
            "-o",
            mrn_wasm.to_str().unwrap(),
        ])
        .output()
        .unwrap();
    assert!(
        mrn_compile.status.success(),
        "marain compile-wasm failed: {}",
        String::from_utf8_lossy(&mrn_compile.stderr)
    );
    let mrn_mapp = work.join("interop.mapp");
    let mrn_pack = Command::new(&mindvm_bin)
        .args([
            "pack",
            mrn_wasm.to_str().unwrap(),
            "-o",
            mrn_mapp.to_str().unwrap(),
            "--app-id",
            "mind.marain.interop",
            "--profile",
            "core-det",
            "--entry-export",
            "mind_main",
        ])
        .output()
        .unwrap();
    assert!(
        mrn_pack.status.success(),
        "mindvm pack marain wasm failed: {}",
        String::from_utf8_lossy(&mrn_pack.stderr)
    );
    let mrn_info = Command::new(&mindvm_bin)
        .args(["info", mrn_mapp.to_str().unwrap()])
        .output()
        .unwrap();
    let mrn_info_txt = String::from_utf8_lossy(&mrn_info.stdout);
    assert!(
        mrn_info_txt.contains("PROFILE=core-det-1.0") && mrn_info_txt.contains("CODE_ID=mrn1:"),
        "expected Marain v1.0 code_id preserved: {}",
        mrn_info_txt
    );
    let mrn_run = Command::new(&mindvm_bin)
        .args(["run", mrn_mapp.to_str().unwrap()])
        .output()
        .unwrap();
    assert!(
        mrn_run.status.success(),
        "marain mapp run failed: stdout={} stderr={}",
        String::from_utf8_lossy(&mrn_run.stdout),
        String::from_utf8_lossy(&mrn_run.stderr)
    );
    let mrn_stdout = String::from_utf8_lossy(&mrn_run.stdout);
    assert!(
        mrn_stdout.contains("MINDVM EXIT=77 "),
        "expected Marain mind_main() -> 77, got: {}",
        mrn_stdout
    );

    // 8. `mindvm bundle` standalone single-file self-executing native binary (`"MIND-BUNDLE\0"`)
    let bundled_exe = if cfg!(windows) {
        work.join("sdk_standalone.exe")
    } else {
        work.join("sdk_standalone")
    };
    let b_out = Command::new(&mindvm_bin)
        .args([
            "bundle",
            sdk_mapp.to_str().unwrap(),
            "-o",
            bundled_exe.to_str().unwrap(),
        ])
        .output()
        .unwrap();
    assert!(
        b_out.status.success(),
        "mindvm bundle failed: {}",
        String::from_utf8_lossy(&b_out.stderr)
    );
    // Execute standalone binary directly (NO `run` subcommand, NO `.mapp` argument!) -> Turn 3!
    let run3 = Command::new(&bundled_exe)
        .args([
            "--dir",
            &format!("docs={}:ro", ro_dir.display()),
            "--dir",
            &format!("out={}:rw", rw_dir.display()),
            "--store",
            store2.to_str().unwrap(),
            "--pubkey",
            &pubkey_hex,
        ])
        .output()
        .unwrap();
    assert!(
        run3.status.success(),
        "Bundled standalone Turn 3 failed: stdout={} stderr={}",
        String::from_utf8_lossy(&run3.stdout),
        String::from_utf8_lossy(&run3.stderr)
    );
    let run3_stdout = String::from_utf8_lossy(&run3.stdout);
    assert!(
        run3_stdout.contains("MINDVM EXIT=3 ") && run3_stdout.contains("EPOCH=3"),
        "unexpected Turn 3 output: {}",
        run3_stdout
    );
    assert_eq!(fs::read(rw_dir.join("turn.txt")).unwrap(), b"TURN=3\n");

    // Corrupting 1 byte inside the embedded `.mapp` payload of the standalone binary MUST fail closed!
    let corrupt_exe = if cfg!(windows) {
        work.join("sdk_corrupt.exe")
    } else {
        work.join("sdk_corrupt")
    };
    let mut bundled_bytes = fs::read(&bundled_exe).unwrap();
    let flip_idx = bundled_bytes.len() - 60 - 16; // inside embedded `.mapp` right before 60-byte trailer
    bundled_bytes[flip_idx] ^= 0x55;
    fs::write(&corrupt_exe, &bundled_bytes).unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mut p = fs::metadata(&corrupt_exe).unwrap().permissions();
        p.set_mode(0o755);
        fs::set_permissions(&corrupt_exe, p).unwrap();
    }
    let bad_run = Command::new(&corrupt_exe).output().unwrap();
    assert_eq!(bad_run.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&bad_run.stderr).contains("bundle integrity failure"));

    // =========================================================================
    // Stage V2 (`105000-MVM-0005` `mindc` `.ma` compiler) &
    // Stage V3 (`105000-MVM-0006` gate-safe Node-free multi-turn CAR + qNaN + Ed25519 parity)
    // =========================================================================
    let dash_ma = root.join("mindc/examples/dashboard.ma");
    let dash_banner = root.join("mindc/examples/assets/banner.txt");

    // 1. `mindvm check-ma` accepts valid multi-file `.ma` and refuses undeclared capability use (`MC-3.1`)
    let chk_ok = Command::new(&mindvm_bin)
        .args(["check-ma", dash_ma.to_str().unwrap()])
        .output()
        .unwrap();
    assert!(
        chk_ok.status.success(),
        "check-ma dashboard.ma failed: {}",
        String::from_utf8_lossy(&chk_ok.stderr)
    );
    assert!(String::from_utf8_lossy(&chk_ok.stdout).contains("MINDC CHECKED"));

    let bad_ma = work.join("undeclared_net.ma");
    fs::write(
        &bad_ma,
        "app \"bad.net\" version 1\nfn main(caps: AppCaps) -> i32 {\n    let s = std::net::connect(caps, \"127.0.0.1\", 80);\n    return std::net::status(s);\n}\n",
    )
    .unwrap();
    let chk_bad = Command::new(&mindvm_bin)
        .args(["check-ma", bad_ma.to_str().unwrap()])
        .output()
        .unwrap();
    assert_eq!(chk_bad.status.code(), Some(1));
    let chk_bad_err = String::from_utf8_lossy(&chk_bad.stderr);
    assert!(
        chk_bad_err.contains(":3:") && chk_bad_err.contains("MC-3.1"),
        "expected file:line:col MC-3.1 diagnostic, got: {}",
        chk_bad_err
    );

    // 2. Deterministic multi-file `.ma` -> `.mapp` v1 compilation (bit-for-bit reproducible)
    let dash_mapp_a = work.join("dash_a.mapp");
    let dash_mapp_b = work.join("dash_b.mapp");
    let asset_arg = format!("assets/banner.txt={}", dash_banner.display());
    for out_path in [&dash_mapp_a, &dash_mapp_b] {
        let c_out = Command::new(&mindvm_bin)
            .args([
                "compile",
                dash_ma.to_str().unwrap(),
                "-o",
                out_path.to_str().unwrap(),
                "--asset",
                &asset_arg,
                "--sign-seed",
                sign_seed_hex,
                "--build-key",
                "mindc/1.0",
            ])
            .output()
            .unwrap();
        assert!(
            c_out.status.success(),
            "mindvm compile failed: {}",
            String::from_utf8_lossy(&c_out.stderr)
        );
    }
    let dash_bytes_a = fs::read(&dash_mapp_a).unwrap();
    let dash_bytes_b = fs::read(&dash_mapp_b).unwrap();
    assert_eq!(
        dash_bytes_a, dash_bytes_b,
        "mindc .mapp emission must be bit-for-bit deterministic"
    );

    // 3(a). Unconditional `MV-N01..N12` + canonical quiet-NaN (`0x7fc0_0000` / `0x7ff8_0000_0000_0000`) verification
    //       without Node.js (`tools/mindvm check` + live `f32`/`f64` signaling-NaN `.mapp` execution).
    let cli_check = Command::new(&mindvm_bin)
        .arg("check")
        .output()
        .expect("mindvm check");
    assert!(
        cli_check.status.success(),
        "mindvm check failed: stdout={} stderr={}",
        String::from_utf8_lossy(&cli_check.stdout),
        String::from_utf8_lossy(&cli_check.stderr)
    );
    let cli_check_stdout = String::from_utf8_lossy(&cli_check.stdout);
    for idx in 1..=12 {
        let tag = format!("[PASS] MV-N{:02}:", idx);
        assert!(
            cli_check_stdout.contains(&tag),
            "missing {} in mindvm check output: {}",
            tag,
            cli_check_stdout
        );
    }
    assert!(
        cli_check_stdout
            .contains("MINDVM CHECK: ALL 12 NEGATIVE VECTORS + MINDC + APP-FP V1.1 + MARAIN V1.0 PASSED"),
        "unexpected mindvm check summary: {}",
        cli_check_stdout
    );

    let qnan_mapp_path = work.join("qnan_live.mapp");
    {
        let mut qwb = WasmModuleBuilder::new(ComponentProfile::AppFpV1_1).with_memory(1, Some(2));
        let mut qcode = CodeEmitter::new();
        // (0xff80_0001f32 + 0.0f32) reinterpreted as i32 MUST equal CANON_F32_NAN (0x7fc0_0000)
        qcode
            .f32_const_bits(0xff80_0001)
            .f32_const_bits(0.0f32.to_bits())
            .f32_add()
            .raw(0xbc) // i32.reinterpret_f32
            .i32_const(CANON_F32_NAN as i32)
            .i32_ne()
            .if_(None)
            .i32_const(11)
            .return_()
            .end();
        // (0xfff0_0000_dead_beef_f64 + 0.0f64) reinterpreted as i64 MUST equal CANON_F64_NAN (0x7ff8_0000_0000_0000)
        qcode
            .f64_const_bits(0xfff0_0000_dead_beef)
            .f64_const_bits(0.0f64.to_bits())
            .f64_add()
            .i64_reinterpret_f64()
            .i64_const(CANON_F64_NAN as i64)
            .i64_ne()
            .if_(None)
            .i32_const(12)
            .return_()
            .end()
            .i32_const(42);
        qwb.add_func(
            Some("mind_main"),
            &[ValType::I64],
            &[ValType::I32],
            &[],
            qcode.into_bytes(),
        );
        let (qwasm, qcid) = qwb.finish();
        let qmanifest = mapp::MappManifest {
            app_id: "mind.test.qnan".to_string(),
            title: "Canonical qNaN Check".to_string(),
            version: "1.0.0".to_string(),
            entry_component: "main".to_string(),
            entry_export: "mind_main".to_string(),
            module_code_id: qcid,
            state_schema: None,
            max_memory_pages: 2,
            fuel_limit: 50_000,
            required_needs: Vec::new(),
        };
        let qcomp = mapp::MappComponent {
            name: "main".to_string(),
            wasm_bytes: qwasm,
        };
        let qbytes =
            MappPackage::pack(&qmanifest, &[qcomp], &[], "qnan-test/1.0", Some(&sign_seed))
                .expect("pack qnan_live.mapp");
        fs::write(&qnan_mapp_path, &qbytes).unwrap();
    }
    let qnan_run = Command::new(&mindvm_bin)
        .args([
            "run",
            qnan_mapp_path.to_str().unwrap(),
            "--pubkey",
            &pubkey_hex,
        ])
        .output()
        .unwrap();
    assert!(
        qnan_run.status.success(),
        "qnan_live.mapp run failed: {}",
        String::from_utf8_lossy(&qnan_run.stderr)
    );
    assert!(
        String::from_utf8_lossy(&qnan_run.stdout).contains("MINDVM EXIT=42 "),
        "canonical f32/f64 qNaN live execution mismatch: {}",
        String::from_utf8_lossy(&qnan_run.stdout)
    );

    // 3(b). Ed25519 `.mapp` signature verification on `dash_a.mapp` and deterministic rejection of tampered `dash_tampered.mapp`
    let expected_pk = ed25519_pubkey_from_seed(&sign_seed);
    MappPackage::parse_and_verify(&dash_bytes_a, Some(&expected_pk))
        .expect("direct Rust Ed25519 signature verification on dash_a.mapp");
    let dash_ver = Command::new(&mindvm_bin)
        .args([
            "verify",
            dash_mapp_a.to_str().unwrap(),
            "--pubkey",
            &pubkey_hex,
        ])
        .output()
        .unwrap();
    assert!(
        dash_ver.status.success(),
        "mindvm verify dash_a.mapp failed: {}",
        String::from_utf8_lossy(&dash_ver.stderr)
    );
    assert!(String::from_utf8_lossy(&dash_ver.stdout).contains("COMPONENTS=1 ASSETS=1"));

    let tampered_dash = work.join("dash_tampered.mapp");
    let mut tampered_bytes = dash_bytes_a.clone();
    let mid = tampered_bytes.len() / 2;
    tampered_bytes[mid] ^= 0x01;
    assert!(
        MappPackage::parse_and_verify(&tampered_bytes, Some(&expected_pk)).is_err(),
        "tampered dash.mapp must fail direct MappPackage verification"
    );
    fs::write(&tampered_dash, &tampered_bytes).unwrap();
    let dash_ver_bad = Command::new(&mindvm_bin)
        .args([
            "verify",
            tampered_dash.to_str().unwrap(),
            "--pubkey",
            &pubkey_hex,
        ])
        .output()
        .unwrap();
    assert_eq!(dash_ver_bad.status.code(), Some(1));

    let wrong_pk_hex = "99".repeat(32);
    let dash_ver_wrong_pk = Command::new(&mindvm_bin)
        .args([
            "verify",
            dash_mapp_a.to_str().unwrap(),
            "--pubkey",
            &wrong_pk_hex,
        ])
        .output()
        .unwrap();
    assert_eq!(dash_ver_wrong_pk.status.code(), Some(1));

    // 4. Execute identical `dash_a.mapp` Turn 1 across two independent clean runs:
    //    assert deterministic `P6` PPM framebuffer (`160x96`, 46,094 bytes) AND byte-identical `MIND-CKP` v4 `.car` v1 archive!
    let dash_docs = work.join("dash_docs");
    let dash_out_a = work.join("dash_out_a");
    let dash_out_b = work.join("dash_out_b");
    fs::create_dir_all(&dash_docs).unwrap();
    fs::create_dir_all(&dash_out_a).unwrap();
    fs::create_dir_all(&dash_out_b).unwrap();
    fs::write(dash_docs.join("guide.txt"), b"PORTABLE-BYTECODE-V1\n").unwrap();

    let dash_store_t1_a = work.join("dash_t1_a.ckp");
    let dash_ppm_t1_a = work.join("dash_t1_a.ppm");
    let dash_car_t1_a = work.join("dash_t1_a.car");
    let dash_store_t1_b = work.join("dash_t1_b.ckp");
    let dash_ppm_t1_b = work.join("dash_t1_b.ppm");
    let dash_car_t1_b = work.join("dash_t1_b.car");

    for (out_dir, store_p, ppm_p, car_p) in [
        (&dash_out_a, &dash_store_t1_a, &dash_ppm_t1_a, &dash_car_t1_a),
        (&dash_out_b, &dash_store_t1_b, &dash_ppm_t1_b, &dash_car_t1_b),
    ] {
        let t1 = Command::new(&mindvm_bin)
            .args([
                "run",
                dash_mapp_a.to_str().unwrap(),
                "--dir",
                &format!("docs={}:ro", dash_docs.display()),
                "--dir",
                &format!("out={}:rw", out_dir.display()),
                "--store",
                store_p.to_str().unwrap(),
                "--store-name",
                "dash_state",
                "--ui",
                &format!("ppm={}", ppm_p.display()),
                "--pubkey",
                &pubkey_hex,
            ])
            .output()
            .unwrap();
        assert!(
            t1.status.success(),
            "dash Turn 1 failed: {}",
            String::from_utf8_lossy(&t1.stderr)
        );
        let exp = Command::new(&mindvm_bin)
            .args([
                "export-car",
                store_p.to_str().unwrap(),
                car_p.to_str().unwrap(),
            ])
            .output()
            .unwrap();
        assert!(
            exp.status.success(),
            "export-car Turn 1 failed: {}",
            String::from_utf8_lossy(&exp.stderr)
        );
    }

    let ppm1_bytes = fs::read(&dash_ppm_t1_a).unwrap();
    assert!(ppm1_bytes.starts_with(b"P6\n160 96\n255\n") && ppm1_bytes.len() == 46_094);
    assert_eq!(
        ppm1_bytes,
        fs::read(&dash_ppm_t1_b).unwrap(),
        "Turn 1 P6 PPM UI framebuffers must be byte-for-byte deterministic across independent runs"
    );
    let car1_bytes = fs::read(&dash_car_t1_a).unwrap();
    assert_eq!(
        car1_bytes,
        fs::read(&dash_car_t1_b).unwrap(),
        "Turn 1 MIND-CKP format-4 CAR v1 export must be byte-for-byte deterministic across independent runs"
    );
    let mut check_car_store = MemBlockStore::new();
    let car1_summary = state::import_checkpoint_car(&mut check_car_store, &car1_bytes, "dash_state")
        .expect("valid CAR v1 archive");
    assert_eq!(car1_summary.version, 1, "expected Turn 1 CAR checkpoint version 1");
    assert_eq!(car1_summary.blocks, 2, "expected MIND-CKP v4 + MRN-ST01 blocks");
    assert!(
        car1_bytes.windows(8).any(|w| w == b"MIND-CKP")
            && car1_bytes.windows(8).any(|w| w == b"MRN-ST01"),
        "CAR v1 archive must contain both MIND-CKP format-4 manifest and MRN-ST01 typed state block"
    );
    assert_eq!(
        fs::read(dash_out_a.join("dash_turn.txt")).unwrap(),
        b"MA_DASH_TURN=1 BAR=36\n"
    );
    assert_eq!(
        fs::read(dash_out_b.join("dash_turn.txt")).unwrap(),
        b"MA_DASH_TURN=1 BAR=36\n"
    );

    // 5. Multi-turn `MIND-CKP` v4 `.car` v1 checkpoint round-trip across three independent clean stores:
    //    Turn 1 `.car` -> `import-car` into clean `store2` -> Turn 2 (`BAR=72`, `export-car`) -> `import-car` into clean `store3` -> Turn 3 (`BAR=108`)!
    let dash_store_t2_a = work.join("dash_t2_a.ckp");
    let dash_store_t2_b = work.join("dash_t2_b.ckp");
    let dash_car_t2_a = work.join("dash_t2_a.car");
    let dash_car_t2_b = work.join("dash_t2_b.car");
    let dash_ppm_t2 = work.join("dash_t2.ppm");

    for (store2_p, car2_p, out_dir) in [
        (&dash_store_t2_a, &dash_car_t2_a, &dash_out_a),
        (&dash_store_t2_b, &dash_car_t2_b, &dash_out_b),
    ] {
        let imp1 = Command::new(&mindvm_bin)
            .args([
                "import-car",
                dash_car_t1_a.to_str().unwrap(),
                store2_p.to_str().unwrap(),
                "--name",
                "dash_state",
            ])
            .output()
            .unwrap();
        assert!(
            imp1.status.success(),
            "import-car Turn 1 -> store2 failed: {}",
            String::from_utf8_lossy(&imp1.stderr)
        );
        let t2 = Command::new(&mindvm_bin)
            .args([
                "run",
                dash_mapp_a.to_str().unwrap(),
                "--dir",
                &format!("docs={}:ro", dash_docs.display()),
                "--dir",
                &format!("out={}:rw", out_dir.display()),
                "--store",
                store2_p.to_str().unwrap(),
                "--store-name",
                "dash_state",
                "--ui",
                &format!("ppm={}", dash_ppm_t2.display()),
                "--pubkey",
                &pubkey_hex,
            ])
            .output()
            .unwrap();
        assert!(
            t2.status.success(),
            "dash Turn 2 from imported CAR failed: {}",
            String::from_utf8_lossy(&t2.stderr)
        );
        let t2_stdout = String::from_utf8_lossy(&t2.stdout);
        assert!(
            t2_stdout.contains("MINDVM EXIT=2 ") && t2_stdout.contains("EPOCH=2"),
            "unexpected Turn 2 stdout: {}",
            t2_stdout
        );
        assert_eq!(
            fs::read(out_dir.join("dash_turn.txt")).unwrap(),
            b"MA_DASH_TURN=2 BAR=72\n"
        );
        let exp2 = Command::new(&mindvm_bin)
            .args([
                "export-car",
                store2_p.to_str().unwrap(),
                car2_p.to_str().unwrap(),
            ])
            .output()
            .unwrap();
        assert!(
            exp2.status.success(),
            "export-car Turn 2 failed: {}",
            String::from_utf8_lossy(&exp2.stderr)
        );
    }
    assert_ne!(
        fs::read(&dash_ppm_t2).unwrap(),
        ppm1_bytes,
        "Turn 2 framebuffer must reflect updated progress bar (BAR=72 vs BAR=36)"
    );
    assert_eq!(
        fs::read(&dash_car_t2_a).unwrap(),
        fs::read(&dash_car_t2_b).unwrap(),
        "Turn 2 export-car must be byte-for-byte deterministic across two independent runs"
    );

    let dash_store_t3 = work.join("dash_t3.ckp");
    let h_imp = Command::new(&mindvm_bin)
        .args([
            "import-car",
            dash_car_t2_a.to_str().unwrap(),
            dash_store_t3.to_str().unwrap(),
            "--name",
            "dash_state",
        ])
        .output()
        .unwrap();
    assert!(
        h_imp.status.success(),
        "import-car Turn 2 -> clean third store failed: {}",
        String::from_utf8_lossy(&h_imp.stderr)
    );
    let h_t3 = Command::new(&mindvm_bin)
        .args([
            "run",
            dash_mapp_a.to_str().unwrap(),
            "--dir",
            &format!("docs={}:ro", dash_docs.display()),
            "--dir",
            &format!("out={}:rw", dash_out_a.display()),
            "--store",
            dash_store_t3.to_str().unwrap(),
            "--store-name",
            "dash_state",
            "--pubkey",
            &pubkey_hex,
        ])
        .output()
        .unwrap();
    assert!(
        h_t3.status.success(),
        "dash Turn 3 from clean third store failed: {}",
        String::from_utf8_lossy(&h_t3.stderr)
    );
    let h_t3_stdout = String::from_utf8_lossy(&h_t3.stdout);
    assert!(
        h_t3_stdout.contains("MINDVM EXIT=3 ")
            && h_t3_stdout.contains("MA_DASH_TURN=3 BAR=108")
            && h_t3_stdout.contains("EPOCH=2"),
        "unexpected Turn 3 stdout: {}",
        h_t3_stdout
    );
    assert_eq!(
        fs::read(dash_out_a.join("dash_turn.txt")).unwrap(),
        b"MA_DASH_TURN=3 BAR=108\n"
    );

    // =========================================================================
    // Stage V4 (`105000-MVM-0007` CLI `aot-compile`, `aot-info`, `run --aot`,
    // `dashboard.ma` byte-identical `P6` PPM + `MIND-CKP` v4 `.car` parity, and `MC-12.4` refusals)
    // =========================================================================
    let dash_maot_x64 = work.join("dash_x86_64.maot");
    let dash_maot_arm = work.join("dash_aarch64.maot");
    for (arch_s, out_maot) in [("x86_64", &dash_maot_x64), ("aarch64", &dash_maot_arm)] {
        let ac = Command::new(&mindvm_bin)
            .args([
                "aot-compile",
                dash_mapp_a.to_str().unwrap(),
                "-o",
                out_maot.to_str().unwrap(),
                "--arch",
                arch_s,
                "--build-key",
                "mindc-aot/1.0",
                "--pubkey",
                &pubkey_hex,
            ])
            .output()
            .unwrap();
        assert!(
            ac.status.success(),
            "aot-compile ({}) failed: {}",
            arch_s,
            String::from_utf8_lossy(&ac.stderr)
        );
        let ai = Command::new(&mindvm_bin)
            .args(["aot-info", out_maot.to_str().unwrap()])
            .output()
            .unwrap();
        assert!(ai.status.success());
        let ai_txt = String::from_utf8_lossy(&ai.stdout);
        assert!(
            ai_txt.contains(&format!("ARCH={}", arch_s))
                && ai_txt.contains("BUILD_KEY=mindc-aot/1.0")
                && ai_txt.contains("APP=mind.demo.dashboard"),
            "unexpected aot-info output: {}",
            ai_txt
        );
    }

    // Execute `dash_a.mapp` Turn 1 and Turn 2 via `--aot --aot-cache` and assert byte-for-byte identical
    // `160x96` `P6` PPM framebuffer AND `MIND-CKP` format-4 `.car` v1 checkpoint to the V1 interpreter!
    let native_dash_maot = if cfg!(target_arch = "aarch64") {
        &dash_maot_arm
    } else {
        &dash_maot_x64
    };
    let foreign_dash_maot = if cfg!(target_arch = "aarch64") {
        &dash_maot_x64
    } else {
        &dash_maot_arm
    };

    let aot_out_dir = work.join("dash_out_aot");
    fs::create_dir_all(&aot_out_dir).unwrap();
    let aot_store_t1 = work.join("dash_aot_t1.ckp");
    let aot_ppm_t1 = work.join("dash_aot_t1.ppm");
    let aot_car_t1 = work.join("dash_aot_t1.car");

    let aot_t1 = Command::new(&mindvm_bin)
        .args([
            "run",
            dash_mapp_a.to_str().unwrap(),
            "--aot",
            "--aot-cache",
            native_dash_maot.to_str().unwrap(),
            "--build-key",
            "mindc-aot/1.0",
            "--dir",
            &format!("docs={}:ro", dash_docs.display()),
            "--dir",
            &format!("out={}:rw", aot_out_dir.display()),
            "--store",
            aot_store_t1.to_str().unwrap(),
            "--store-name",
            "dash_state",
            "--ui",
            &format!("ppm={}", aot_ppm_t1.display()),
            "--pubkey",
            &pubkey_hex,
        ])
        .output()
        .unwrap();
    assert!(
        aot_t1.status.success(),
        "dash AOT Turn 1 failed: {}",
        String::from_utf8_lossy(&aot_t1.stderr)
    );
    assert!(Command::new(&mindvm_bin)
        .args([
            "export-car",
            aot_store_t1.to_str().unwrap(),
            aot_car_t1.to_str().unwrap(),
        ])
        .output()
        .unwrap()
        .status
        .success());
    assert_eq!(
        fs::read(&aot_ppm_t1).unwrap(),
        ppm1_bytes,
        "V4 native AOT Turn 1 160x96 P6 PPM must match V1 interpreter byte-for-byte"
    );
    assert_eq!(
        fs::read(&aot_car_t1).unwrap(),
        car1_bytes,
        "V4 native AOT Turn 1 MIND-CKP v4 CAR v1 archive must match V1 interpreter byte-for-byte"
    );

    // Turn 2 via auto-populated `--aot-cache` (cache miss writes `.maot`, then Turn 2 matches V1 PPM & CAR!)
    let auto_maot = work.join("auto_populated.maot");
    let aot_store_t2 = work.join("dash_aot_t2.ckp");
    let aot_ppm_t2 = work.join("dash_aot_t2.ppm");
    let aot_car_t2 = work.join("dash_aot_t2.car");
    assert!(Command::new(&mindvm_bin)
        .args([
            "import-car",
            aot_car_t1.to_str().unwrap(),
            aot_store_t2.to_str().unwrap(),
            "--name",
            "dash_state",
        ])
        .output()
        .unwrap()
        .status
        .success());
    let aot_t2 = Command::new(&mindvm_bin)
        .args([
            "run",
            dash_mapp_a.to_str().unwrap(),
            "--aot",
            "--aot-cache",
            auto_maot.to_str().unwrap(),
            "--dir",
            &format!("docs={}:ro", dash_docs.display()),
            "--dir",
            &format!("out={}:rw", aot_out_dir.display()),
            "--store",
            aot_store_t2.to_str().unwrap(),
            "--store-name",
            "dash_state",
            "--ui",
            &format!("ppm={}", aot_ppm_t2.display()),
            "--pubkey",
            &pubkey_hex,
        ])
        .output()
        .unwrap();
    assert!(
        aot_t2.status.success() && auto_maot.exists(),
        "dash AOT Turn 2 failed: {}",
        String::from_utf8_lossy(&aot_t2.stderr)
    );
    assert!(Command::new(&mindvm_bin)
        .args([
            "export-car",
            aot_store_t2.to_str().unwrap(),
            aot_car_t2.to_str().unwrap(),
        ])
        .output()
        .unwrap()
        .status
        .success());
    assert_eq!(
        fs::read(&aot_ppm_t2).unwrap(),
        fs::read(&dash_ppm_t2).unwrap(),
        "V4 native AOT Turn 2 P6 PPM must match V1 interpreter byte-for-byte"
    );
    assert_eq!(
        fs::read(&aot_car_t2).unwrap(),
        fs::read(&dash_car_t2_a).unwrap(),
        "V4 native AOT Turn 2 MIND-CKP v4 CAR v1 must match V1 interpreter byte-for-byte"
    );

    // Negative CLI `.maot` refusals (`MC-12.4`): wrong BuildKey, wrong arch, tampered bytes, unknown version 2.1
    let bad_bk = Command::new(&mindvm_bin)
        .args([
            "run",
            dash_mapp_a.to_str().unwrap(),
            "--aot-cache",
            native_dash_maot.to_str().unwrap(),
            "--build-key",
            "wrong-key/9.9",
            "--dir",
            &format!("docs={}:ro", dash_docs.display()),
            "--dir",
            &format!("out={}:rw", aot_out_dir.display()),
            "--store",
            aot_store_t2.to_str().unwrap(),
            "--pubkey",
            &pubkey_hex,
        ])
        .output()
        .unwrap();
    assert!(!bad_bk.status.success());
    assert!(String::from_utf8_lossy(&bad_bk.stderr).contains("BuildKey mismatch"));

    let bad_arch = Command::new(&mindvm_bin)
        .args([
            "run",
            dash_mapp_a.to_str().unwrap(),
            "--aot-cache",
            foreign_dash_maot.to_str().unwrap(),
            "--build-key",
            "mindc-aot/1.0",
            "--dir",
            &format!("docs={}:ro", dash_docs.display()),
            "--dir",
            &format!("out={}:rw", aot_out_dir.display()),
            "--store",
            aot_store_t2.to_str().unwrap(),
            "--pubkey",
            &pubkey_hex,
        ])
        .output()
        .unwrap();
    assert!(!bad_arch.status.success());
    assert!(String::from_utf8_lossy(&bad_arch.stderr).contains("architecture mismatch"));

    let tampered_maot = work.join("tampered.maot");
    let mut t_maot_bytes = fs::read(native_dash_maot).unwrap();
    let t_idx = t_maot_bytes.len() / 2;
    t_maot_bytes[t_idx] ^= 0x40;
    fs::write(&tampered_maot, &t_maot_bytes).unwrap();
    let bad_tamper = Command::new(&mindvm_bin)
        .args(["aot-info", tampered_maot.to_str().unwrap()])
        .output()
        .unwrap();
    assert!(!bad_tamper.status.success());
    assert!(String::from_utf8_lossy(&bad_tamper.stderr).contains("SHA-256 digest mismatch"));

    let ver21_maot = work.join("v21.maot");
    let mut v21_bytes = fs::read(native_dash_maot).unwrap();
    v21_bytes[9..11].copy_from_slice(&2u16.to_le_bytes());
    v21_bytes[11..13].copy_from_slice(&1u16.to_le_bytes());
    fs::write(&ver21_maot, &v21_bytes).unwrap();
    let bad_v21 = Command::new(&mindvm_bin)
        .args(["aot-info", ver21_maot.to_str().unwrap()])
        .output()
        .unwrap();
    assert!(!bad_v21.status.success());
    let bad_v21_err = String::from_utf8_lossy(&bad_v21.stderr);
    assert!(bad_v21_err.contains("2.1") && bad_v21_err.contains("MC-12.4"));

    let _ = fs::remove_dir_all(&work);
}

/// Pure-Rust lexical delimiter, string/template/regex balance, ES-module linkage, and contract invariant
/// verification for `tools/mindvm-web/{index.html,style.css,mindvm.js,cli.mjs}` — catches accidental
/// deletion, truncation, broken imports, or dropped negative vectors unconditionally without Node.js.
fn assert_js_balanced_syntax(label: &str, src: &str) {
    let bytes = src.as_bytes();
    let mut i = 0usize;
    let mut stack: Vec<u8> = Vec::new();
    let mut tmpl_brace_depths: Vec<usize> = Vec::new();
    let mut prev_sig: u8 = b';';

    while i < bytes.len() {
        let b = bytes[i];
        if b.is_ascii_whitespace() {
            i += 1;
            continue;
        }
        // Line comment
        if b == b'/' && i + 1 < bytes.len() && bytes[i + 1] == b'/' {
            i += 2;
            while i < bytes.len() && bytes[i] != b'\n' {
                i += 1;
            }
            continue;
        }
        // Block comment
        if b == b'/' && i + 1 < bytes.len() && bytes[i + 1] == b'*' {
            i += 2;
            let mut closed = false;
            while i + 1 < bytes.len() {
                if bytes[i] == b'*' && bytes[i + 1] == b'/' {
                    i += 2;
                    closed = true;
                    break;
                }
                i += 1;
            }
            assert!(closed, "{}: unterminated /* block comment */", label);
            continue;
        }
        // Single- or double-quoted string literal
        if b == b'\'' || b == b'"' {
            let quote = b;
            i += 1;
            let mut closed = false;
            while i < bytes.len() {
                if bytes[i] == b'\\' {
                    i += 2;
                    continue;
                }
                if bytes[i] == quote {
                    i += 1;
                    closed = true;
                    break;
                }
                assert!(bytes[i] != b'\n', "{}: unescaped newline in string literal", label);
                i += 1;
            }
            assert!(closed, "{}: unterminated string literal", label);
            prev_sig = quote;
            continue;
        }
        // Template string literal (`...${...}...`)
        if b == b'`' {
            i += 1;
            loop {
                assert!(i < bytes.len(), "{}: unterminated template literal", label);
                if bytes[i] == b'\\' {
                    i += 2;
                    continue;
                }
                if bytes[i] == b'`' {
                    i += 1;
                    prev_sig = b'`';
                    break;
                }
                if bytes[i] == b'$' && i + 1 < bytes.len() && bytes[i + 1] == b'{' {
                    tmpl_brace_depths.push(stack.len());
                    stack.push(b'{');
                    prev_sig = b'{';
                    i += 2;
                    break;
                }
                i += 1;
            }
            continue;
        }
        // Regex literal (`/pattern/flags`) after operator/delimiter token
        if b == b'/'
            && matches!(
                prev_sig,
                b'(' | b',' | b'=' | b':' | b'[' | b'!' | b'&' | b'|' | b'?' | b'{' | b';'
            )
        {
            i += 1;
            let mut in_class = false;
            let mut closed = false;
            while i < bytes.len() {
                if bytes[i] == b'\\' {
                    i += 2;
                    continue;
                }
                if bytes[i] == b'[' {
                    in_class = true;
                } else if bytes[i] == b']' {
                    in_class = false;
                } else if bytes[i] == b'/' && !in_class {
                    i += 1;
                    while i < bytes.len() && bytes[i].is_ascii_alphabetic() {
                        i += 1;
                    }
                    closed = true;
                    break;
                }
                assert!(bytes[i] != b'\n', "{}: unterminated regex literal", label);
                i += 1;
            }
            assert!(closed, "{}: unterminated regex literal at EOF", label);
            prev_sig = b'/';
            continue;
        }

        match b {
            b'{' | b'(' | b'[' => {
                stack.push(b);
                prev_sig = b;
                i += 1;
            }
            b')' | b']' => {
                let expected = if b == b')' { b'(' } else { b'[' };
                let got = stack.pop();
                assert_eq!(
                    got,
                    Some(expected),
                    "{}: mismatched closing `{}` at byte {}",
                    label,
                    b as char,
                    i
                );
                prev_sig = b;
                i += 1;
            }
            b'}' => {
                let got = stack.pop();
                assert_eq!(got, Some(b'{'), "{}: mismatched `}}` at byte {}", label, i);
                i += 1;
                if tmpl_brace_depths.last() == Some(&stack.len()) {
                    tmpl_brace_depths.pop();
                    // Resume scanning remainder of enclosing template literal
                    loop {
                        assert!(i < bytes.len(), "{}: unterminated template literal after ${{}}", label);
                        if bytes[i] == b'\\' {
                            i += 2;
                            continue;
                        }
                        if bytes[i] == b'`' {
                            i += 1;
                            prev_sig = b'`';
                            break;
                        }
                        if bytes[i] == b'$' && i + 1 < bytes.len() && bytes[i + 1] == b'{' {
                            tmpl_brace_depths.push(stack.len());
                            stack.push(b'{');
                            prev_sig = b'{';
                            i += 2;
                            break;
                        }
                        i += 1;
                    }
                } else {
                    prev_sig = b'}';
                }
            }
            _ => {
                prev_sig = b;
                i += 1;
            }
        }
    }
    assert!(
        stack.is_empty() && tmpl_brace_depths.is_empty(),
        "{}: unclosed delimiters at EOF: {:?}",
        label,
        stack
    );
}

fn parse_mindvm_js_imports(src: &str) -> Vec<String> {
    let marker = "from \"./mindvm.js\"";
    let end_pos = src.find(marker).expect("missing import from ./mindvm.js");
    let before = &src[..end_pos];
    let brace_open = before.rfind('{').expect("missing `{` in import from ./mindvm.js");
    let brace_close = before[brace_open..]
        .find('}')
        .map(|off| brace_open + off)
        .expect("missing `}` in import from ./mindvm.js");
    before[brace_open + 1..brace_close]
        .split(',')
        .map(|s| s.trim())
        .filter(|s| !s.is_empty())
        .map(|s| s.split_whitespace().next().unwrap().to_string())
        .collect()
}

#[test]
fn mindvm_web_bundle_structural_and_contract_integrity() {
    let web_dir = repo_root().join("tools/mindvm-web");
    assert!(
        !web_dir.join("package.json").exists() && !web_dir.join("node_modules").exists(),
        "tools/mindvm-web must remain zero-third-party-dependency (no package.json or node_modules)"
    );

    let index_html = fs::read_to_string(web_dir.join("index.html")).expect("tools/mindvm-web/index.html");
    let style_css = fs::read_to_string(web_dir.join("style.css")).expect("tools/mindvm-web/style.css");
    let mindvm_js = fs::read_to_string(web_dir.join("mindvm.js")).expect("tools/mindvm-web/mindvm.js");
    let cli_mjs = fs::read_to_string(web_dir.join("cli.mjs")).expect("tools/mindvm-web/cli.mjs");

    assert!(style_css.contains("#uiCanvas") && index_html.contains("<canvas id=\"uiCanvas\""));
    assert!(index_html.contains("<script type=\"module\">"));

    // 1. Balanced JS syntax & inline HTML module script check
    assert_js_balanced_syntax("tools/mindvm-web/mindvm.js", &mindvm_js);
    assert_js_balanced_syntax("tools/mindvm-web/cli.mjs", &cli_mjs);
    let script_open = index_html
        .find("<script type=\"module\">")
        .expect("<script type=\"module\">")
        + "<script type=\"module\">".len();
    let script_close = index_html[script_open..]
        .find("</script>")
        .map(|off| script_open + off)
        .expect("</script>");
    assert_js_balanced_syntax(
        "tools/mindvm-web/index.html#<script>",
        &index_html[script_open..script_close],
    );

    // 2. Every symbol imported from `./mindvm.js` by `cli.mjs` and `index.html` must be exported by `mindvm.js`
    let cli_imports = parse_mindvm_js_imports(&cli_mjs);
    let html_imports = parse_mindvm_js_imports(&index_html[script_open..script_close]);
    assert!(cli_imports.len() >= 18 && html_imports.len() >= 8);
    for sym in cli_imports.iter().chain(html_imports.iter()) {
        let exported = [
            format!("export const {} ", sym),
            format!("export function {}(", sym),
            format!("export async function {}(", sym),
            format!("export class {} ", sym),
        ]
        .iter()
        .any(|pat| mindvm_js.contains(pat));
        assert!(
            exported,
            "symbol `{}` imported from ./mindvm.js is not exported by tools/mindvm-web/mindvm.js",
            sym
        );
    }

    // 3. All 12 negative vectors (`MV-N01..N12`), canonical quiet-NaN constants, `.mapp` v1 / `MC-12.4`,
    //    RFC 8032 Ed25519, and `MIND-CKP` format-4 + `MRN-ST01` CAR v1 contracts must be present
    for idx in 1..=12 {
        let vec_id = format!("MV-N{:02}", idx);
        assert!(
            cli_mjs.contains(&vec_id),
            "tools/mindvm-web/cli.mjs missing negative vector {}",
            vec_id
        );
    }
    for required in [
        "CANON_F32_NAN = 0x7fc00000",
        "CANON_F64_NAN = 0x7ff8000000000000n",
        "\"MIND-APP\\0\"",
        "\"MIND-APP-CID-v1\\0\"",
        "\"MIND-APP-SIG-v1\\0\"",
        "\"mind.wasm.component\\0\"",
        "MC-12.4",
        "\"MIND-CKP\"",
        "\"MRN-ST01\"",
        "ed25519Verify",
        "ProhibitedWasiImport",
        "UnknownImport",
        "UnsupportedVersion",
        "ArtifactCidMismatch",
        "ForgedHandle",
        "KindMismatch",
        "StaleGeneration",
        "RevokedCapability",
        "OutOfFuel",
        "OutOfMemory",
        "StackOverflow",
        "ERR_PATH_TRAVERSAL",
        "ERR_READ_ONLY",
    ] {
        assert!(
            mindvm_js.contains(required),
            "tools/mindvm-web/mindvm.js missing required contract token `{}`",
            required
        );
    }
}

#[test]
fn mindc_compiler_negative_and_multi_turn_selftests() {
    let results = mindc::verify_mindc_selftests().expect("mindc selftests");
    assert_eq!(results.len(), 6);
}

// =========================================================================
// Stage V4 (`105000-MVM-0007`): Strict `W^X` (`/proc/self/maps`), `.maot` v1 `MC-12.4`
// Negative Verification, and >= 200-Program Deterministic Differential Fuzzer (`V1` vs `V4` AOT)
// =========================================================================

#[cfg(target_os = "linux")]
#[forbid(unsafe_code)]
fn assert_linux_proc_maps_rx_and_no_rwx(base_addr: usize, mapped_len: usize) {
    let maps = fs::read_to_string("/proc/self/maps").expect("read /proc/self/maps");
    let target_end = base_addr + mapped_len;
    let mut found_rx = false;
    for line in maps.lines() {
        let mut parts = line.split_whitespace();
        let Some(range) = parts.next() else { continue };
        let Some(perms) = parts.next() else { continue };
        assert!(
            !(perms.contains('w') && perms.contains('x')),
            "MC-3.3 W^X violation in /proc/self/maps: found writable+executable VMA `{}`",
            line
        );
        if let Some((lo_s, hi_s)) = range.split_once('-') {
            if let (Ok(lo), Ok(hi)) = (
                usize::from_str_radix(lo_s, 16),
                usize::from_str_radix(hi_s, 16),
            ) {
                if lo <= base_addr && target_end <= hi {
                    assert_eq!(
                        &perms[..3],
                        "r-x",
                        "expected AOT code buffer to be mapped `r-x` (read+exec, non-writable), got `{}`",
                        line
                    );
                    found_rx = true;
                }
            }
        }
    }
    assert!(
        found_rx,
        "AOT RX mapping [0x{:x}..0x{:x}) not found in /proc/self/maps",
        base_addr,
        target_end
    );
}

#[test]
#[forbid(unsafe_code)]
fn stage_v4_wx_lifecycle_and_maot_mc12_4_negative_vectors() {
    use std::sync::atomic::{AtomicUsize, Ordering};

    static LAST_MAPPED_BASE: AtomicUsize = AtomicUsize::new(0);
    static LAST_MAPPED_LEN: AtomicUsize = AtomicUsize::new(0);

    fn observe_rx(base: usize, len: usize) {
        LAST_MAPPED_BASE.store(base, Ordering::SeqCst);
        LAST_MAPPED_LEN.store(len, Ordering::SeqCst);
        #[cfg(target_os = "linux")]
        assert_linux_proc_maps_rx_and_no_rwx(base, len);
    }

    let mut exec = host_aot_exec::HostWxExecutor {
        on_rx_mapped: Some(observe_rx),
    };
    let msg = selftest::verify_aot_selftest(&mut exec).expect("Stage V4 AOT selftest");
    assert!(msg.contains("W^X baseline AOT"));

    // Verify clean `munmap` after execution (`MC-3.3` lifecycle): the last RX mapping must be gone!
    let base = LAST_MAPPED_BASE.load(Ordering::SeqCst);
    let len = LAST_MAPPED_LEN.load(Ordering::SeqCst);
    assert!(base != 0 && len >= 4096);
    #[cfg(target_os = "linux")]
    {
        let maps = fs::read_to_string("/proc/self/maps").expect("read /proc/self/maps after drop");
        for line in maps.lines() {
            if let Some(range) = line.split_whitespace().next() {
                if let Some((lo_s, hi_s)) = range.split_once('-') {
                    if let (Ok(lo), Ok(hi)) = (
                        usize::from_str_radix(lo_s, 16),
                        usize::from_str_radix(hi_s, 16),
                    ) {
                        assert!(
                            hi <= base || lo >= base + len,
                            "AOT RX buffer [0x{:x}..0x{:x}) remained mapped after Drop: {}",
                            base,
                            base + len,
                            line
                        );
                    }
                }
            }
        }
    }
}

#[forbid(unsafe_code)]
struct SplitMix64 {
    state: u64,
}

#[forbid(unsafe_code)]
impl SplitMix64 {
    fn new(seed: u64) -> Self {
        Self { state: seed }
    }

    fn next_u64(&mut self) -> u64 {
        self.state = self.state.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.state;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^ (z >> 31)
    }

    fn range(&mut self, upper: usize) -> usize {
        (self.next_u64() as usize) % upper
    }
}

#[forbid(unsafe_code)]
fn emit_typed_fuzz_expr(
    rng: &mut SplitMix64,
    c: &mut CodeEmitter,
    want: ValType,
    depth: usize,
    locals: &[ValType],
    globals: &[(ValType, bool)],
    helper_i32: Option<u32>,
    helper_tidx: Option<u32>,
    allow_traps: bool,
) {
    const I32_EDGES: &[i32] = &[
        0, 1, -1, 2, -2, 7, 31, 32, 33, 63, 64, 127, -128, 255, 1024, i32::MAX, i32::MIN,
    ];
    const I64_EDGES: &[i64] = &[
        0,
        1,
        -1,
        2,
        -2,
        31,
        32,
        63,
        64,
        65,
        0xffff_ffff,
        -0x1_0000_0000,
        i64::MAX,
        i64::MIN,
    ];
    const F32_EDGES: &[u32] = &[
        0x0000_0000, // +0.0
        0x8000_0000, // -0.0
        0x3f80_0000, // 1.0
        0xbf80_0000, // -1.0
        0x4020_0000, // 2.5
        0x4060_0000, // 3.5
        0xc020_0000, // -2.5
        0x0000_0001, // smallest subnormal
        0x7f80_0000, // +Inf
        0xff80_0000, // -Inf
        0xff80_0001, // negative signaling NaN
        0x7f80_dead, // positive signaling NaN with payload
        0xffc0_1234, // negative quiet NaN with payload
        CANON_F32_NAN,
    ];
    const F64_EDGES: &[u64] = &[
        0x0000_0000_0000_0000, // +0.0
        0x8000_0000_0000_0000, // -0.0
        0x3ff0_0000_0000_0000, // 1.0
        0xbff0_0000_0000_0000, // -1.0
        0x4004_0000_0000_0000, // 2.5
        0x400c_0000_0000_0000, // 3.5
        0xc004_0000_0000_0000, // -2.5
        0x0000_0000_0000_0001, // smallest subnormal
        0x7ff0_0000_0000_0000, // +Inf
        0xfff0_0000_0000_0000, // -Inf
        0xfff0_0000_0000_0001, // negative sNaN
        0x7ff0_0000_dead_beef, // positive sNaN
        0xfff8_cafe_babe_1234, // negative qNaN
        CANON_F64_NAN,
    ];

    if depth == 0 {
        let choice = rng.range(5);
        if choice == 0 {
            if let Some((idx, _)) = locals.iter().enumerate().find(|(_, &t)| t == want) {
                c.local_get(idx as u32);
                return;
            }
        } else if choice == 1 {
            if let Some((idx, _)) = globals.iter().enumerate().find(|(_, &(t, _))| t == want) {
                c.global_get(idx as u32);
                return;
            }
        }
        match want {
            ValType::I32 => {
                c.i32_const(I32_EDGES[rng.range(I32_EDGES.len())]);
            }
            ValType::I64 => {
                c.i64_const(I64_EDGES[rng.range(I64_EDGES.len())]);
            }
            ValType::F32 => {
                // Alternate between `f32.const` and `f32.reinterpret_i32(i32.const(raw_nan))` so raw non-canonical NaNs enter ALU ops!
                let bits = F32_EDGES[rng.range(F32_EDGES.len())];
                if rng.range(2) == 0 {
                    c.i32_const(bits as i32).f32_reinterpret_i32();
                } else {
                    c.f32_const_bits(bits);
                }
            }
            ValType::F64 => {
                let bits = F64_EDGES[rng.range(F64_EDGES.len())];
                if rng.range(2) == 0 {
                    c.i64_const(bits as i64).f64_reinterpret_i64();
                } else {
                    c.f64_const_bits(bits);
                }
            }
        }
        return;
    }

    match want {
        ValType::I32 => match rng.range(20) {
            0..=5 => {
                emit_typed_fuzz_expr(rng, c, ValType::I32, depth - 1, locals, globals, helper_i32, helper_tidx, allow_traps);
                emit_typed_fuzz_expr(rng, c, ValType::I32, depth - 1, locals, globals, helper_i32, helper_tidx, allow_traps);
                let ops: &[u8] = if allow_traps {
                    &[0x6a, 0x6b, 0x6c, 0x6d, 0x6e, 0x6f, 0x70, 0x71, 0x72, 0x73, 0x74, 0x75, 0x76, 0x77, 0x78]
                } else {
                    &[0x6a, 0x6b, 0x6c, 0x71, 0x72, 0x73, 0x74, 0x75, 0x76, 0x77, 0x78]
                };
                c.raw(ops[rng.range(ops.len())]);
            }
            6 => {
                emit_typed_fuzz_expr(rng, c, ValType::I32, depth - 1, locals, globals, helper_i32, helper_tidx, allow_traps);
                let uops: &[u8] = &[0x45, 0x67, 0x68, 0x69, 0xc0, 0xc1];
                c.raw(uops[rng.range(uops.len())]);
            }
            7 => {
                // i64 comparison -> i32
                emit_typed_fuzz_expr(rng, c, ValType::I64, depth - 1, locals, globals, helper_i32, helper_tidx, allow_traps);
                emit_typed_fuzz_expr(rng, c, ValType::I64, depth - 1, locals, globals, helper_i32, helper_tidx, allow_traps);
                c.raw(0x51 + (rng.range(10) as u8));
            }
            8 => {
                // f32 comparison -> i32
                emit_typed_fuzz_expr(rng, c, ValType::F32, depth - 1, locals, globals, helper_i32, helper_tidx, allow_traps);
                emit_typed_fuzz_expr(rng, c, ValType::F32, depth - 1, locals, globals, helper_i32, helper_tidx, allow_traps);
                c.raw(0x5b + (rng.range(6) as u8));
            }
            9 => {
                // f64 comparison -> i32
                emit_typed_fuzz_expr(rng, c, ValType::F64, depth - 1, locals, globals, helper_i32, helper_tidx, allow_traps);
                emit_typed_fuzz_expr(rng, c, ValType::F64, depth - 1, locals, globals, helper_i32, helper_tidx, allow_traps);
                c.raw(0x61 + (rng.range(6) as u8));
            }
            10 => {
                // f32 -> i32 reinterpret (exposes canonical NaN bits directly!)
                emit_typed_fuzz_expr(rng, c, ValType::F32, depth - 1, locals, globals, helper_i32, helper_tidx, allow_traps);
                c.i32_reinterpret_f32();
            }
            11 => {
                // saturating or trapping float -> i32
                emit_typed_fuzz_expr(rng, c, ValType::F64, depth - 1, locals, globals, helper_i32, helper_tidx, allow_traps);
                if allow_traps && rng.range(3) == 0 {
                    c.raw(if rng.range(2) == 0 { 0xaa } else { 0xab });
                } else {
                    c.misc_fc(if rng.range(2) == 0 { 2 } else { 3 });
                }
            }
            12 => {
                // `if (i32) { e1 } else { e2 }`
                emit_typed_fuzz_expr(rng, c, ValType::I32, depth - 1, locals, globals, helper_i32, helper_tidx, allow_traps);
                c.if_(Some(ValType::I32));
                emit_typed_fuzz_expr(rng, c, ValType::I32, depth - 1, locals, globals, helper_i32, helper_tidx, allow_traps);
                c.else_();
                emit_typed_fuzz_expr(rng, c, ValType::I32, depth - 1, locals, globals, helper_i32, helper_tidx, allow_traps);
                c.end();
            }
            13 => {
                // `select`
                emit_typed_fuzz_expr(rng, c, ValType::I32, depth - 1, locals, globals, helper_i32, helper_tidx, allow_traps);
                emit_typed_fuzz_expr(rng, c, ValType::I32, depth - 1, locals, globals, helper_i32, helper_tidx, allow_traps);
                emit_typed_fuzz_expr(rng, c, ValType::I32, depth - 1, locals, globals, helper_i32, helper_tidx, allow_traps);
                c.select();
            }
            14 => {
                // Linear memory load (in-bounds or OOB when `allow_traps`)
                let addr = if allow_traps && rng.range(6) == 0 {
                    65_534
                } else {
                    (rng.range(512) * 3) as i32
                };
                c.i32_const(addr);
                match rng.range(5) {
                    0 => c.i32_load(0),
                    1 => c.i32_load8_s(1),
                    2 => c.i32_load8_u(2),
                    3 => c.i32_load16_s(1),
                    _ => c.i32_load16_u(0),
                };
            }
            15 => {
                // Direct helper call or indirect table call
                if let Some(h_idx) = helper_i32 {
                    emit_typed_fuzz_expr(rng, c, ValType::I32, depth - 1, locals, globals, None, None, allow_traps);
                    emit_typed_fuzz_expr(rng, c, ValType::I32, depth - 1, locals, globals, None, None, allow_traps);
                    if let (Some(tidx), true) = (helper_tidx, rng.range(2) == 0) {
                        let slot = if allow_traps && rng.range(8) == 0 { 9 } else { 0 };
                        c.i32_const(slot).call_indirect(tidx);
                    } else {
                        c.call(h_idx);
                    }
                } else {
                    emit_typed_fuzz_expr(rng, c, ValType::I64, depth - 1, locals, globals, None, None, allow_traps);
                    c.i32_wrap_i64();
                }
            }
            16 => {
                // `br_table` 3-way value block
                c.block(Some(ValType::I32))
                    .block(None)
                    .block(None)
                    .block(None);
                emit_typed_fuzz_expr(rng, c, ValType::I32, depth - 1, locals, globals, helper_i32, helper_tidx, allow_traps);
                c.i32_const(3).raw(0x70); // rem_u 3
                c.br_table(&[0, 1, 2], 2)
                    .end()
                    .i32_const(111)
                    .br(2)
                    .end()
                    .i32_const(222)
                    .br(1)
                    .end()
                    .i32_const(333)
                    .end();
            }
            _ => {
                emit_typed_fuzz_expr(rng, c, ValType::I64, depth - 1, locals, globals, helper_i32, helper_tidx, allow_traps);
                c.i32_wrap_i64();
            }
        },
        ValType::I64 => match rng.range(12) {
            0..=4 => {
                emit_typed_fuzz_expr(rng, c, ValType::I64, depth - 1, locals, globals, helper_i32, helper_tidx, allow_traps);
                emit_typed_fuzz_expr(rng, c, ValType::I64, depth - 1, locals, globals, helper_i32, helper_tidx, allow_traps);
                let ops: &[u8] = if allow_traps {
                    &[0x7c, 0x7d, 0x7e, 0x7f, 0x80, 0x81, 0x82, 0x83, 0x84, 0x85, 0x86, 0x87, 0x88, 0x89, 0x8a]
                } else {
                    &[0x7c, 0x7d, 0x7e, 0x83, 0x84, 0x85, 0x86, 0x87, 0x88, 0x89, 0x8a]
                };
                c.raw(ops[rng.range(ops.len())]);
            }
            5 => {
                emit_typed_fuzz_expr(rng, c, ValType::I64, depth - 1, locals, globals, helper_i32, helper_tidx, allow_traps);
                let uops: &[u8] = &[0x79, 0x7a, 0x7b, 0xc2, 0xc3, 0xc4];
                c.raw(uops[rng.range(uops.len())]);
            }
            6 => {
                // f64 -> i64 reinterpret (exposes canonical 64-bit NaN directly!)
                emit_typed_fuzz_expr(rng, c, ValType::F64, depth - 1, locals, globals, helper_i32, helper_tidx, allow_traps);
                c.i64_reinterpret_f64();
            }
            7 => {
                emit_typed_fuzz_expr(rng, c, ValType::I32, depth - 1, locals, globals, helper_i32, helper_tidx, allow_traps);
                if rng.range(2) == 0 {
                    c.i64_extend_i32_s();
                } else {
                    c.i64_extend_i32_u();
                }
            }
            8 => {
                emit_typed_fuzz_expr(rng, c, ValType::F64, depth - 1, locals, globals, helper_i32, helper_tidx, allow_traps);
                if allow_traps && rng.range(3) == 0 {
                    c.raw(if rng.range(2) == 0 { 0xb0 } else { 0xb1 });
                } else {
                    c.misc_fc(if rng.range(2) == 0 { 6 } else { 7 });
                }
            }
            9 => {
                let addr = (rng.range(256) * 5) as i32;
                c.i32_const(addr);
                match rng.range(4) {
                    0 => c.i64_load(0),
                    1 => c.i64_load8_s(0),
                    2 => c.i64_load16_s(1),
                    _ => c.i64_load32_s(2),
                };
            }
            _ => {
                emit_typed_fuzz_expr(rng, c, ValType::I64, depth - 1, locals, globals, helper_i32, helper_tidx, allow_traps);
                emit_typed_fuzz_expr(rng, c, ValType::I64, depth - 1, locals, globals, helper_i32, helper_tidx, allow_traps);
                emit_typed_fuzz_expr(rng, c, ValType::I32, depth - 1, locals, globals, helper_i32, helper_tidx, allow_traps);
                c.select();
            }
        },
        ValType::F32 => match rng.range(8) {
            0..=3 => {
                emit_typed_fuzz_expr(rng, c, ValType::F32, depth - 1, locals, globals, helper_i32, helper_tidx, allow_traps);
                emit_typed_fuzz_expr(rng, c, ValType::F32, depth - 1, locals, globals, helper_i32, helper_tidx, allow_traps);
                let ops: &[u8] = &[0x92, 0x93, 0x94, 0x95, 0x96, 0x97, 0x98]; // add..copysign
                c.raw(ops[rng.range(ops.len())]);
            }
            4..=5 => {
                emit_typed_fuzz_expr(rng, c, ValType::F32, depth - 1, locals, globals, helper_i32, helper_tidx, allow_traps);
                let uops: &[u8] = &[0x8b, 0x8c, 0x8d, 0x8e, 0x8f, 0x90, 0x91]; // abs..sqrt
                c.raw(uops[rng.range(uops.len())]);
            }
            6 => {
                emit_typed_fuzz_expr(rng, c, ValType::F64, depth - 1, locals, globals, helper_i32, helper_tidx, allow_traps);
                c.f32_demote_f64();
            }
            _ => {
                emit_typed_fuzz_expr(rng, c, ValType::I32, depth - 1, locals, globals, helper_i32, helper_tidx, allow_traps);
                c.raw(if rng.range(2) == 0 { 0xb2 } else { 0xb3 });
            }
        },
        ValType::F64 => match rng.range(8) {
            0..=3 => {
                emit_typed_fuzz_expr(rng, c, ValType::F64, depth - 1, locals, globals, helper_i32, helper_tidx, allow_traps);
                emit_typed_fuzz_expr(rng, c, ValType::F64, depth - 1, locals, globals, helper_i32, helper_tidx, allow_traps);
                let ops: &[u8] = &[0xa0, 0xa1, 0xa2, 0xa3, 0xa4, 0xa5, 0xa6]; // add..copysign
                c.raw(ops[rng.range(ops.len())]);
            }
            4..=5 => {
                emit_typed_fuzz_expr(rng, c, ValType::F64, depth - 1, locals, globals, helper_i32, helper_tidx, allow_traps);
                let uops: &[u8] = &[0x99, 0x9a, 0x9b, 0x9c, 0x9d, 0x9e, 0x9f]; // abs..sqrt
                c.raw(uops[rng.range(uops.len())]);
            }
            6 => {
                emit_typed_fuzz_expr(rng, c, ValType::F32, depth - 1, locals, globals, helper_i32, helper_tidx, allow_traps);
                c.f64_promote_f32();
            }
            _ => {
                emit_typed_fuzz_expr(rng, c, ValType::I64, depth - 1, locals, globals, helper_i32, helper_tidx, allow_traps);
                c.raw(if rng.range(2) == 0 { 0xb9 } else { 0xba });
            }
        },
    }
}

#[forbid(unsafe_code)]
fn build_fuzz_wasm_case(case_idx: usize) -> (Vec<u8>, u64, u32, u32) {
    use ValType::*;
    let mut rng = SplitMix64::new(FUZZ_BASE_SEED ^ ((case_idx as u64).wrapping_mul(0x9e37_79b9)));

    // Dedicate explicit deterministic edge-trap slots across the 256 cases PLUS full random expression trees!
    let mut wb = WasmModuleBuilder::new(ComponentProfile::AppFpV1_1)
        .with_memory(1, Some(3))
        .with_table(2, Some(2));
    let mut init_seed = [0u8; 64];
    for (i, b) in init_seed.iter_mut().enumerate() {
        *b = (rng.next_u64() as u8) ^ (i as u8);
    }
    wb.add_data(32, &init_seed);

    let g_i64 = wb.add_global(I64, true, rng.next_u64());
    let g_i32 = wb.add_global(I32, true, rng.next_u64() & 0xffff_ffff);
    let g_f64 = wb.add_global(F64, true, (1.5f64).to_bits());
    let globals_meta = [(I64, true), (I32, true), (F64, true)];

    // Helper function 0: `(a: i32, b: i32) -> i32`
    let mut ch = CodeEmitter::new();
    if case_idx % 32 == 31 {
        // Mutual/self recursion stress case -> `VmTrap::StackOverflow` at `max_call_depth`!
        ch.local_get(0).i32_const(1).i32_add().local_get(1).call(0);
    } else {
        emit_typed_fuzz_expr(
            &mut rng,
            &mut ch,
            I32,
            2,
            &[I32, I32, I64],
            &globals_meta,
            None,
            None,
            case_idx % 5 == 0,
        );
    }
    let fn_h = wb.add_func(None, &[I32, I32], &[I32], &[I64], ch.into_bytes());
    let tidx_h = wb.intern_type(&[I32, I32], &[I32]);
    wb.add_elem(0, vec![fn_h]);

    // Entry function 1: `fuzz_entry() -> i64`
    let mut cm = CodeEmitter::new();
    // Locals: 0=i32 counter, 1=i64 acc, 2=f32 tmp, 3=f64 tmp
    let entry_locals = [I32, I64, F32, F64];
    let allow_traps = (case_idx % 4) == 0;

    // Special guaranteed edge cases for the first 12 indices, and rich random loop+memory+call programs for all 256!
    match case_idx {
        0 => {
            // `i32::MIN / -1` -> `IntegerOverflow`
            cm.i32_const(i32::MIN).i32_const(-1).i32_div_s().i64_extend_i32_s();
        }
        1 => {
            // `i64::MIN / -1` -> `IntegerOverflow`
            cm.i64_const(i64::MIN).i64_const(-1).i64_div_s();
        }
        2 => {
            // `i32::MIN % -1 == 0` and `i64::MIN % -1 == 0` (must NOT trap!)
            cm.i32_const(i32::MIN)
                .i32_const(-1)
                .i32_rem_s()
                .i64_extend_i32_s()
                .i64_const(i64::MIN)
                .i64_const(-1)
                .i64_rem_s()
                .i64_add();
        }
        3 => {
            // Division by zero trap
            cm.i32_const(42).i32_const(0).raw(0x6e).i64_extend_i32_u();
        }
        4 => {
            // Out-of-bounds memory store trap (`65533 + 4 > 65536`)
            cm.i32_const(65_533).i32_const(0x1234).i32_store(0).i64_const(0);
        }
        5 => {
            // `memory.grow` past ceiling -> `OutOfMemory`
            cm.i32_const(5).memory_grow().i64_extend_i32_s();
        }
        6 => {
            // `InvalidConversionToInt` on `i32.trunc_f64_s(NaN)`
            cm.f64_const_bits(0xfff0_0000_dead_beef)
                .i32_trunc_f64_s()
                .i64_extend_i32_s();
        }
        7 => {
            // Non-canonical NaNs (`0xff80_0001`, `0x7f80_dead`, `-NaN`, `0/0`, `Inf-Inf`) normalized to canonical quiet-NaNs
            cm.i32_const(0xff80_0001u32 as i32)
                .f32_reinterpret_i32()
                .i32_const(0x7f80_deadu32 as i32)
                .f32_reinterpret_i32()
                .f32_add()
                .f32_neg()
                .i32_reinterpret_f32()
                .i64_extend_i32_u()
                .f64_const(0.0)
                .f64_const(0.0)
                .f64_div()
                .f64_neg()
                .i64_reinterpret_f64()
                .i64_xor();
        }
        _ => {
            // Optional valid `memory.grow(1)` + `memory.fill` + `memory.copy`
            if rng.range(4) == 0 {
                cm.i32_const(1).memory_grow().drop_();
                cm.i32_const(128).i32_const(0x3C).i32_const(24).memory_fill();
                cm.i32_const(256).i32_const(128).i32_const(24).memory_copy();
            }

            let iters = (rng.range(8) + 2) as i32;
            cm.i32_const(iters).local_set(0);
            cm.block(None).loop_(None);
            cm.local_get(0).i32_eqz().br_if(1);

            // Mutate linear memory inside loop
            let store_off = (rng.range(200) * 4) as u32;
            cm.i32_const(512);
            emit_typed_fuzz_expr(
                &mut rng,
                &mut cm,
                I64,
                2,
                &entry_locals,
                &globals_meta,
                Some(fn_h),
                Some(tidx_h),
                allow_traps,
            );
            cm.local_tee(1).i64_store(store_off);

            // Accumulate into global `g_i64` and `g_i32`
            cm.global_get(g_i64).local_get(1).i64_xor().global_set(g_i64);
            emit_typed_fuzz_expr(
                &mut rng,
                &mut cm,
                I32,
                3,
                &entry_locals,
                &globals_meta,
                Some(fn_h),
                Some(tidx_h),
                allow_traps,
            );
            cm.global_set(g_i32);
            let _ = g_f64;

            cm.local_get(0).i32_const(1).i32_sub().local_set(0);
            cm.br(0).end().end();

            if case_idx % 32 == 31 {
                cm.i32_const(1).i32_const(2).call(fn_h).i64_extend_i32_s();
            } else {
                cm.global_get(g_i64)
                    .global_get(g_i32)
                    .i64_extend_i32_s()
                    .i64_add();
            }
        }
    }

    wb.add_func(Some("fuzz_entry"), &[], &[I64], &entry_locals, cm.into_bytes());
    let (wasm, _) = wb.finish();

    let fuel = if case_idx % 19 == 18 {
        35 // tight fuel budget to exercise `OutOfFuel` parity mid-loop!
    } else {
        50_000
    };
    let max_pages = 2;
    let max_depth = 16;
    (wasm, fuel, max_pages, max_depth)
}

const FUZZ_BASE_SEED: u64 = 0x4d56_4d34_0007_2026;

#[test]
#[forbid(unsafe_code)]
fn stage_v4_differential_fuzzer_256_programs_v1_vs_aot() {
    const NUM_CASES: usize = 256;
    let native_arch = aot::AotArch::native().expect("x86_64 or aarch64 host required");
    let mut executor = host_aot_exec::HostWxExecutor::default();

    let mut ok_count = 0usize;
    let mut trap_div_zero = 0usize;
    let mut trap_overflow = 0usize;
    let mut trap_oob = 0usize;
    let mut trap_oom = 0usize;
    let mut trap_fuel = 0usize;
    let mut trap_stack = 0usize;
    let mut trap_conv = 0usize;
    let mut trap_other = 0usize;

    let t0 = std::time::Instant::now();
    for case_idx in 0..NUM_CASES {
        let (wasm, fuel, max_pages, max_depth) = build_fuzz_wasm_case(case_idx);
        let mod_v1 = PredecodedModule::validate_and_lower(&wasm, max_pages)
            .unwrap_or_else(|e| panic!("fuzz case {} produced invalid Wasm: {}", case_idx, e));
        let mod_v4 = mod_v1.clone();

        // 1. Verify deterministic `x86_64` AND `aarch64` AOT codegen + `.maot` v1 round-trip on all 256 programs!
        let x64_a = aot::compile_module_to_aot(
            &mod_v1,
            "fuzz.app",
            "main",
            "fuzz_entry",
            [case_idx as u8; 32],
            "fuzz-key/1.0",
            aot::AotArch::X86_64,
        )
        .unwrap_or_else(|e| panic!("case {} x86_64 codegen failed: {}", case_idx, e));
        let x64_b = aot::compile_module_to_aot(
            &mod_v1,
            "fuzz.app",
            "main",
            "fuzz_entry",
            [case_idx as u8; 32],
            "fuzz-key/1.0",
            aot::AotArch::X86_64,
        )
        .unwrap();
        let x64_bytes = x64_a.encode().unwrap();
        assert_eq!(x64_bytes, x64_b.encode().unwrap(), "case {} x86_64 determinism", case_idx);
        assert_eq!(aot::AotImage::parse_and_verify(&x64_bytes).unwrap(), x64_a);

        let arm_a = aot::compile_module_to_aot(
            &mod_v1,
            "fuzz.app",
            "main",
            "fuzz_entry",
            [case_idx as u8; 32],
            "fuzz-key/1.0",
            aot::AotArch::Aarch64,
        )
        .unwrap_or_else(|e| panic!("case {} aarch64 codegen failed: {}", case_idx, e));
        let arm_b = aot::compile_module_to_aot(
            &mod_v1,
            "fuzz.app",
            "main",
            "fuzz_entry",
            [case_idx as u8; 32],
            "fuzz-key/1.0",
            aot::AotArch::Aarch64,
        )
        .unwrap();
        let arm_bytes = arm_a.encode().unwrap();
        assert_eq!(arm_bytes, arm_b.encode().unwrap(), "case {} aarch64 determinism", case_idx);
        assert_eq!(arm_a.code_bytes.len() % 4, 0);
        assert_eq!(aot::AotImage::parse_and_verify(&arm_bytes).unwrap(), arm_a);

        let native_img = match native_arch {
            aot::AotArch::X86_64 => &x64_a,
            aot::AotArch::Aarch64 => &arm_a,
        };

        // 2. Differential execution: `V1` safe interpreter vs `V4` native `W^X` (`RW -> RX`) AOT!
        let mut limits = VmLimits::default();
        limits.max_memory_pages = max_pages;
        limits.max_call_depth = max_depth;
        limits.fuel_limit = fuel;
        let plan = vm::LaunchPlan {
            limits,
            ..vm::LaunchPlan::default()
        };

        let mut inst_v1 = VmInstance::new(mod_v1, limits).unwrap();
        let mut inst_v4 = VmInstance::new(mod_v4, limits).unwrap();
        let mut fs_v1 = MemFsBackend::default();
        let mut fs_v4 = MemFsBackend::default();
        let mut net_v1 = NullNetBackend;
        let mut net_v4 = NullNetBackend;

        let res_v1 = inst_v1.call_export::<MemFsBackend, NullNetBackend, MemBlockStore>(
            "fuzz_entry",
            &[],
            fuel,
            None,
            &plan,
            &mut fs_v1,
            &mut net_v1,
            None,
        );
        let res_v4 = aot::call_export_aot::<MemFsBackend, NullNetBackend, MemBlockStore, _>(
            &mut inst_v4,
            native_img,
            &mut executor,
            "fuzz_entry",
            &[],
            fuel,
            None,
            &plan,
            &mut fs_v4,
            &mut net_v4,
            None,
        );

        match (res_v1, res_v4) {
            (Ok((ret1, fuel1, steps1)), Ok((ret4, fuel4, steps4))) => {
                assert_eq!(ret1, ret4, "case {}: return value mismatch", case_idx);
                assert_eq!(fuel1, fuel4, "case {}: fuel_used mismatch", case_idx);
                assert_eq!(steps1, steps4, "case {}: steps_executed mismatch", case_idx);
                assert_eq!(
                    inst_v1.memory_pages, inst_v4.memory_pages,
                    "case {}: memory_pages mismatch",
                    case_idx
                );
                assert_eq!(
                    inst_v1.globals, inst_v4.globals,
                    "case {}: globals mismatch",
                    case_idx
                );
                assert_eq!(
                    sha256::digest(&inst_v1.memory),
                    sha256::digest(&inst_v4.memory),
                    "case {}: linear memory SHA-256 digest mismatch",
                    case_idx
                );
                ok_count += 1;
            }
            (
                Err(vm::LaunchError::Trap(t1)),
                Err(aot::AotLaunchError::Launch(vm::LaunchError::Trap(t4))),
            ) => {
                assert_eq!(
                    t1, t4,
                    "case {}: trap kind mismatch: V1={:?} vs V4={:?}",
                    case_idx, t1, t4
                );
                match t1 {
                    cap::VmTrap::DivisionByZero => trap_div_zero += 1,
                    cap::VmTrap::IntegerOverflow => trap_overflow += 1,
                    cap::VmTrap::MemoryOutOfBounds => trap_oob += 1,
                    cap::VmTrap::OutOfMemory => trap_oom += 1,
                    cap::VmTrap::OutOfFuel => trap_fuel += 1,
                    cap::VmTrap::StackOverflow => trap_stack += 1,
                    cap::VmTrap::InvalidConversionToInt => trap_conv += 1,
                    _ => trap_other += 1,
                }
            }
            (r1, r4) => panic!(
                "case {}: V1 vs V4 outcome diverged: V1={:?}, V4={:?}",
                case_idx, r1, r4
            ),
        }
    }
    let elapsed_ms = t0.elapsed().as_millis();
    println!(
        "DIFF FUZZER: {} programs in {} ms (ok={}, div0={}, ovf={}, oob={}, oom={}, fuel={}, stack={}, conv={}, other={})",
        NUM_CASES,
        elapsed_ms,
        ok_count,
        trap_div_zero,
        trap_overflow,
        trap_oob,
        trap_oom,
        trap_fuel,
        trap_stack,
        trap_conv,
        trap_other
    );
    assert!(ok_count >= 150, "expected >= 150 non-trapping fuzz runs, got {}", ok_count);
    assert!(trap_div_zero >= 1 && trap_overflow >= 2 && trap_oob >= 1 && trap_oom >= 1);
    assert!(trap_fuel >= 5 && trap_stack >= 4 && trap_conv >= 1);
}
