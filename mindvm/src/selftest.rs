//! Shared `MV-N01`..`MV-N12` negative vector suite, stateful `app-fp` v1.1 multi-capability `.mapp` builder,
//! `core-det` v1.0 Marain component `.mapp` builder, and fast-IR benchmark module (`105000-MVM-0002`..`0004`).

use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec;
use alloc::vec::Vec;

use crate::aot::{
    call_export_aot, compile_mapp_to_maot, compile_module_to_aot, execute_mapp_package_aot,
    AotArch, AotCodeExecutor, AotError, AotImage, AotLaunchError,
};
use crate::cap::{
    pack_handle, CapKind, HostCapTable, VmTrap, ERR_PATH_TRAVERSAL, ERR_READ_ONLY,
};
use crate::checkpoint::{self, Mode as NeedMode};
use crate::dag;
use crate::ed25519::ed25519_pubkey_from_seed;
use crate::float::{CANON_F32_NAN, CANON_F64_NAN};
use crate::mapp::{
    MappAsset, MappError, MappNeed, MappPackage, MappStateSchema,
};
use crate::state::{
    export_checkpoint_car, import_checkpoint_car, CheckpointSession, MemBlockStore, StateError,
};
use crate::vm::{
    execute_mapp_package, FsMountGrant, FsMountMode, LaunchError, LaunchPlan,
    MemFsBackend, NullNetBackend, VmInstance, VmLimits,
};
use crate::wasm_builder::{CodeEmitter, WasmModuleBuilder};
use crate::wasm_ir::{ComponentProfile, PredecodedModule, ValType, VmError};

pub const DEMO_SIGN_SEED: [u8; 32] = [
    0x4d, 0x49, 0x4e, 0x44, 0x56, 0x4d, 0x2d, 0x56, 0x31, 0x2d, 0x53, 0x45, 0x45, 0x44, 0x2d, 0x30,
    0x31, 0x32, 0x33, 0x34, 0x35, 0x36, 0x37, 0x38, 0x39, 0x61, 0x62, 0x63, 0x64, 0x65, 0x66, 0x01,
];
pub const DEMO_STATE_SCHEMA_ID: &str =
    "mapp1:5f1d9c4b8e02a7c134b98d7712e6f045a8b3c1d2e3f405162738495a6b7c8d9e";

/// Constructs a rich stateful `app-fp` v1.1 `.mapp` package exercising:
/// 1. `f64` layout math (`sqrt(225.0) + 12.5 * 2.0 == 40.0`) + canonical quiet-NaN normalization (`0.0 / 0.0 == 0x7ff8_0000_0000_0000`);
/// 2. Packaged read-only `AssetScope` (`assets/banner.txt`) verified by SHA-256;
/// 3. VFS `:ro` (`docs/welcome.txt` read succeeds; write to `docs/hack.txt` refused with `ERR_READ_ONLY`; `../escape.txt` refused with `ERR_PATH_TRAVERSAL`);
/// 4. VFS `:rw` (`out/turn.txt` writes `"TURN=<N> LAYOUT=40\n"`);
/// 5. `mind:ui@1.0` 2D framebuffer window (`160x96`), background clear, header bar, 8x8 glyph text draw, and `present()`;
/// 6. `mind:store@1.0` `MIND-CKP` format-4 + `MRN-ST01` `SchemaID` state load, turn increment (`turn = prev + 1`), and atomic commit!
/// Returns the new `turn` number (`1` on Turn 1, `2` on Turn 2, ...) as the guest exit code.
pub fn build_demo_stateful_mapp(sign_seed: Option<&[u8; 32]>) -> Vec<u8> {
    use ValType::*;
    let mut b = WasmModuleBuilder::new(ComponentProfile::AppFpV1_1).with_memory(2, Some(8));

    let fn_log = b.add_import("mind:console@1.0", "log", &[I64, I32, I32], &[I32]);
    let fn_scope_open = b.add_import(
        "mind:fs@1.0",
        "scope_open",
        &[I64, I32, I32, I32],
        &[I64],
    );
    let fn_asset_read = b.add_import(
        "mind:fs@1.0",
        "asset_read",
        &[I64, I32, I32, I32, I32],
        &[I32],
    );
    let fn_read_file = b.add_import(
        "mind:fs@1.0",
        "read_file",
        &[I64, I32, I32, I32, I32],
        &[I32],
    );
    let fn_write_file = b.add_import(
        "mind:fs@1.0",
        "write_file",
        &[I64, I32, I32, I32, I32],
        &[I32],
    );
    let fn_store_open = b.add_import("mind:store@1.0", "open", &[I64], &[I64]);
    let fn_load_state = b.add_import("mind:store@1.0", "load_state", &[I64, I32, I32], &[I32]);
    let fn_save_state = b.add_import("mind:store@1.0", "save_state", &[I64, I32, I32], &[I32]);
    let fn_open_win = b.add_import(
        "mind:ui@1.0",
        "open_window",
        &[I64, I32, I32, I32, I32],
        &[I64],
    );
    let fn_ui_clear = b.add_import("mind:ui@1.0", "clear", &[I64, I32], &[I32]);
    let fn_ui_rect = b.add_import(
        "mind:ui@1.0",
        "fill_rect",
        &[I64, I32, I32, I32, I32, I32],
        &[I32],
    );
    let fn_ui_text = b.add_import(
        "mind:ui@1.0",
        "draw_text",
        &[I64, I32, I32, I32, I32, I32],
        &[I32],
    );
    let fn_ui_present = b.add_import("mind:ui@1.0", "present", &[I64], &[I32]);

    // Static strings in guest linear memory (starting at offset 64).
    let (p_asset, l_asset) = b.add_data(64, b"assets/banner.txt");
    let (p_docs, l_docs) = b.add_data(96, b"docs");
    let (p_out, l_out) = b.add_data(112, b"out");
    let (p_welcome, l_welcome) = b.add_data(128, b"welcome.txt");
    let (p_hack, l_hack) = b.add_data(160, b"hack.txt");
    let (p_escape, l_escape) = b.add_data(176, b"../escape.txt");
    let (p_turn_path, l_turn_path) = b.add_data(208, b"turn.txt");
    let (p_title, l_title) = b.add_data(224, b"MINDVM DEMO");
    let (p_turn_tpl, l_turn_tpl) = b.add_data(256, b"TURN=0 LAYOUT=40\n");

    // Scratch buffers in linear memory:
    // 512..640: asset read buffer
    // 640..768: welcome.txt read buffer
    // 768..800: 16-byte state payload `[turn: u64 LE, accum: u64 LE]`

    // Locals of `mind_main(caps: i64) -> i32`:
    // 0: caps (i64)
    // 1: docs_ro (i64)
    // 2: out_rw (i64)
    // 3: store_cap (i64)
    // 4: win_cap (i64)
    // 5: layout_i32 (i32)
    // 6: turn (i32)
    let mut c = CodeEmitter::new();

    // 1) `app-fp` v1.1 math: `sqrt(225.0) + 12.5 * 2.0 == 40.0` AND `0.0 / 0.0` canonical NaN check!
    c.f64_const(225.0)
        .f64_sqrt()
        .f64_const(12.5)
        .f64_const(2.0)
        .f64_mul()
        .f64_add()
        .i32_trunc_f64_s()
        .local_set(5);
    c.local_get(5)
        .i32_const(40)
        .i32_ne()
        .if_(None)
        .i32_const(-101)
        .return_()
        .end();

    // Verify `0.0 / 0.0` produces exact canonical quiet-NaN `0x7ff8_0000_0000_0000` on every ISA!
    c.f64_const(0.0)
        .f64_const(0.0)
        .f64_div()
        .i64_reinterpret_f64()
        .i64_const(CANON_F64_NAN as i64)
        .raw(0x52) // i64.ne
        .if_(None)
        .i32_const(-102)
        .return_()
        .end();

    // 2) Read packaged asset `assets/banner.txt` (11 bytes: `"MIND-ASSET\n"`).
    c.local_get(0)
        .i32_const(p_asset)
        .i32_const(l_asset)
        .i32_const(512)
        .i32_const(64)
        .call(fn_asset_read)
        .i32_const(11)
        .i32_ne()
        .if_(None)
        .i32_const(-103)
        .return_()
        .end();

    // 3) Open `:ro` scope `"docs"` (`writable = 0`), read `"welcome.txt"`, verify `:ro` write and `..` escape are refused!
    c.local_get(0)
        .i32_const(p_docs)
        .i32_const(l_docs)
        .i32_const(0)
        .call(fn_scope_open)
        .local_tee(1)
        .i64_const(0)
        .i64_lt_s()
        .if_(None)
        .i32_const(-104)
        .return_()
        .end();

    c.local_get(1)
        .i32_const(p_welcome)
        .i32_const(l_welcome)
        .i32_const(640)
        .i32_const(64)
        .call(fn_read_file)
        .i32_const(0)
        .i32_lt_s()
        .if_(None)
        .i32_const(-105)
        .return_()
        .end();

    // Write on `:ro` handle MUST return `ERR_READ_ONLY` (-4).
    c.local_get(1)
        .i32_const(p_hack)
        .i32_const(l_hack)
        .i32_const(512)
        .i32_const(4)
        .call(fn_write_file)
        .i32_const(ERR_READ_ONLY)
        .i32_ne()
        .if_(None)
        .i32_const(-106)
        .return_()
        .end();

    // `../escape.txt` read MUST return `ERR_PATH_TRAVERSAL` (-5).
    c.local_get(1)
        .i32_const(p_escape)
        .i32_const(l_escape)
        .i32_const(640)
        .i32_const(32)
        .call(fn_read_file)
        .i32_const(ERR_PATH_TRAVERSAL)
        .i32_ne()
        .if_(None)
        .i32_const(-107)
        .return_()
        .end();

    // 4) Open `mind:store@1.0`, load state `[turn_u64, sum_u64]` at 768, increment turn, and save atomically!
    c.local_get(0)
        .call(fn_store_open)
        .local_tee(3)
        .i64_const(0)
        .i64_lt_s()
        .if_(None)
        .i32_const(-108)
        .return_()
        .end();

    c.local_get(3)
        .i32_const(768)
        .i32_const(16)
        .call(fn_load_state)
        .i32_const(0)
        .i32_gt_s()
        .if_(Some(I32))
        .i32_const(768)
        .i32_load(0)
        .i32_const(1)
        .i32_add()
        .else_()
        .i32_const(1)
        .end()
        .local_set(6);

    // Store `[turn as u64, (turn * 40) as u64]` at 768..784 and commit checkpoint!
    c.i32_const(768)
        .local_get(6)
        .i64_extend_i32_u()
        .i64_store(0);
    c.i32_const(768)
        .local_get(6)
        .local_get(5)
        .i32_mul()
        .i64_extend_i32_u()
        .i64_store(8);
    c.local_get(3)
        .i32_const(768)
        .i32_const(16)
        .call(fn_save_state)
        .i32_const(0)
        .i32_lt_s()
        .if_(None)
        .i32_const(-109)
        .return_()
        .end();

    // Patch ASCII digit `'0' + (turn % 10)` into `"TURN=0 LAYOUT=40\n"` at `p_turn_tpl + 5`.
    c.i32_const(p_turn_tpl + 5)
        .i32_const(b'0' as i32)
        .local_get(6)
        .i32_add()
        .i32_store8(0);

    // 5) Open `:rw` scope `"out"`, verify `../escape.txt` write is ALSO refused (`ERR_PATH_TRAVERSAL`), then write `"turn.txt"`!
    c.local_get(0)
        .i32_const(p_out)
        .i32_const(l_out)
        .i32_const(1)
        .call(fn_scope_open)
        .local_tee(2)
        .i64_const(0)
        .i64_lt_s()
        .if_(None)
        .i32_const(-110)
        .return_()
        .end();

    c.local_get(2)
        .i32_const(p_escape)
        .i32_const(l_escape)
        .i32_const(p_turn_tpl)
        .i32_const(l_turn_tpl)
        .call(fn_write_file)
        .i32_const(ERR_PATH_TRAVERSAL)
        .i32_ne()
        .if_(None)
        .i32_const(-111)
        .return_()
        .end();

    c.local_get(2)
        .i32_const(p_turn_path)
        .i32_const(l_turn_path)
        .i32_const(p_turn_tpl)
        .i32_const(l_turn_tpl)
        .call(fn_write_file)
        .i32_const(l_turn_tpl)
        .i32_ne()
        .if_(None)
        .i32_const(-112)
        .return_()
        .end();

    // Log status line to `mind:console@1.0`.
    c.local_get(0)
        .i32_const(p_turn_tpl)
        .i32_const(l_turn_tpl)
        .call(fn_log)
        .drop_();

    // 6) Render 2D UI canvas (`160x96`) and call `present()`.
    c.local_get(0)
        .i32_const(p_title)
        .i32_const(l_title)
        .i32_const(160)
        .i32_const(96)
        .call(fn_open_win)
        .local_tee(4)
        .i64_const(0)
        .i64_lt_s()
        .if_(None)
        .i32_const(-113)
        .return_()
        .end();
    c.local_get(4).i32_const(0x101824).call(fn_ui_clear).drop_();
    c.local_get(4)
        .i32_const(0)
        .i32_const(0)
        .i32_const(160)
        .i32_const(20)
        .i32_const(0x28589c)
        .call(fn_ui_rect)
        .drop_();
    c.local_get(4)
        .i32_const(8)
        .i32_const(6)
        .i32_const(p_title)
        .i32_const(l_title)
        .i32_const(0xf0f4ff)
        .call(fn_ui_text)
        .drop_();
    c.local_get(4)
        .i32_const(8)
        .i32_const(36)
        .i32_const(p_turn_tpl)
        .i32_const(l_turn_tpl - 1)
        .i32_const(0x7ee0a0)
        .call(fn_ui_text)
        .drop_();
    c.local_get(4).call(fn_ui_present).drop_();

    // Return `turn` (1, 2, ...).
    c.local_get(6);

    b.add_func(
        Some("mind_main"),
        &[I64],
        &[I32],
        &[I64, I64, I64, I64, I32, I32],
        c.into_bytes(),
    );

    let needs = vec![
        MappNeed {
            binding: "docs".to_string(),
            interface: "mind:fs".to_string(),
            major: 1,
            resource: "docs:ro".to_string(),
            mode: NeedMode::Refuse,
        },
        MappNeed {
            binding: "out".to_string(),
            interface: "mind:fs".to_string(),
            major: 1,
            resource: "out:rw".to_string(),
            mode: NeedMode::Refuse,
        },
        MappNeed {
            binding: "store".to_string(),
            interface: "mind:store".to_string(),
            major: 1,
            resource: "checkpoint/demo_app".to_string(),
            mode: NeedMode::Refuse,
        },
        MappNeed {
            binding: "ui".to_string(),
            interface: "mind:ui".to_string(),
            major: 1,
            resource: "window".to_string(),
            mode: NeedMode::Degrade,
        },
    ];
    let assets = vec![MappAsset::new("assets/banner.txt", b"MIND-ASSET\n".to_vec()).unwrap()];
    b.pack_single_mapp(
        "demo_app",
        "MindVM Stateful Demo",
        "mind_main",
        Some(MappStateSchema {
            version: 1,
            schema_id: DEMO_STATE_SCHEMA_ID.to_string(),
        }),
        8,
        1_000_000,
        needs,
        assets,
        sign_seed,
    )
    .expect("valid demo .mapp")
}

/// Constructs a `core-det` v1.0 (`abi_major = 1, abi_minor = 0`) Marain component `.mapp`
/// using `mind:host@1.0` affine `iso_new` -> `iso_read` -> `iso_into` + `charge_fuel`.
pub fn build_marain_v1_0_mapp() -> Vec<u8> {
    use ValType::*;
    let mut b = WasmModuleBuilder::new(ComponentProfile::CoreDetV1_0)
        .with_code_id("mrn1:0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef")
        .with_memory(1, Some(4));

    let fn_charge = b.add_import("mind:host@1.0", "charge_fuel", &[I64], &[]);
    let fn_iso_new = b.add_import("mind:host@1.0", "iso_new", &[I64, I32, I32], &[I64]);
    let fn_iso_read = b.add_import("mind:host@1.0", "iso_read", &[I64, I32, I32], &[I64]);
    let fn_iso_into = b.add_import("mind:host@1.0", "iso_into", &[I64, I32, I32], &[I64]);

    let mut c = CodeEmitter::new();
    // Charge 5 fuel units, allocate affine iso(41), read(41), consume into(41) -> 41 + 41 - 5 = 77!
    c.i64_const(5).call(fn_charge);
    c.i64_const(41)
        .i32_const(0)
        .i32_const(0)
        .call(fn_iso_new)
        .local_set(1);
    c.local_get(1)
        .i32_const(0)
        .i32_const(0)
        .call(fn_iso_read)
        .local_get(1)
        .i32_const(0)
        .i32_const(0)
        .call(fn_iso_into)
        .i64_add()
        .i64_const(5)
        .i64_sub();

    b.add_func(Some("policy_eval"), &[I64], &[I64], &[I64], c.into_bytes());
    b.pack_single_mapp(
        "marain_policy",
        "Marain v1.0 Policy Component",
        "policy_eval",
        None,
        4,
        100_000,
        Vec::new(),
        Vec::new(),
        Some(&DEMO_SIGN_SEED),
    )
    .expect("valid Marain v1.0 .mapp")
}

/// Constructs a tight `i64` + `f64` loop benchmark `.mapp` running `iterations` iterations.
/// Each loop body executes 8 `FastOp`s (zero host calls).
pub fn build_bench_mapp(iterations: i32) -> Vec<u8> {
    use ValType::*;
    let mut b = WasmModuleBuilder::new(ComponentProfile::AppFpV1_1).with_memory(1, Some(4));
    // Locals: 0 = caps (i64), 1 = counter (i32), 2 = acc (f64)
    let mut c = CodeEmitter::new();
    c.i32_const(iterations).local_set(1);
    c.f64_const(1.0).local_set(2);
    c.block(None)
        .loop_(None)
        .local_get(1)
        .i32_eqz()
        .br_if(1)
        .local_get(2)
        .f64_const(1.000_001)
        .f64_mul()
        .f64_const(0.5)
        .f64_add()
        .local_set(2)
        .local_get(1)
        .i32_const(1)
        .i32_sub()
        .local_set(1)
        .br(0)
        .end()
        .end();
    c.local_get(2).i32_trunc_f64_s();

    b.add_func(
        Some("mind_main"),
        &[I64],
        &[I32],
        &[I32, F64],
        c.into_bytes(),
    );
    b.pack_single_mapp(
        "bench_app",
        "MindVM Fast-IR Benchmark",
        "mind_main",
        None,
        4,
        100_000_000,
        Vec::new(),
        Vec::new(),
        None,
    )
    .expect("valid bench .mapp")
}

/// Runs all twelve Stage V0 negative test vectors (`MV-N01`..`MV-N12`), returning `(id, description)`
/// for every verified refusal/trap or `Err(failure_reason)`.
pub fn verify_negative_vectors_mv_n01_to_n12() -> Result<Vec<(&'static str, String)>, String> {
    use ValType::*;
    let mut results = Vec::with_capacity(12);
    let plan = LaunchPlan {
        mounts: vec![FsMountGrant {
            alias: "ro_docs".to_string(),
            mode: FsMountMode::ReadOnly,
        }],
        allow_ui: true,
        ..LaunchPlan::default()
    };

    // MV-N01: Implicit WASI import (`wasi_snapshot_preview1::fd_write`)
    {
        let mut b = WasmModuleBuilder::new(ComponentProfile::AppFpV1_1);
        b.add_import(
            "wasi_snapshot_preview1",
            "fd_write",
            &[I32, I32, I32, I32],
            &[I32],
        );
        let mut c = CodeEmitter::new();
        c.i32_const(0);
        b.add_func(Some("mind_main"), &[I64], &[I32], &[], c.into_bytes());
        let mapp = b
            .pack_single_mapp("n01", "n01", "mind_main", None, 4, 10_000, vec![], vec![], None)
            .unwrap();
        let mut fs = MemFsBackend::new(1);
        let mut net = NullNetBackend;
        match execute_mapp_package::<_, _, MemBlockStore>(&mapp, None, &plan, &mut fs, &mut net, None) {
            Err(LaunchError::Wasm(VmError::ProhibitedWasiImport { module, name })) => {
                results.push(("MV-N01", format!("refused WASI `{}::{}`", module, name)));
            }
            other => return Err(format!("MV-N01 unexpected: {:?}", other)),
        }
    }

    // MV-N02: Unknown / unauthorized host import (`env::system`)
    {
        let mut b = WasmModuleBuilder::new(ComponentProfile::AppFpV1_1);
        b.add_import("env", "system", &[I32], &[I32]);
        let mut c = CodeEmitter::new();
        c.i32_const(0);
        b.add_func(Some("mind_main"), &[I64], &[I32], &[], c.into_bytes());
        let mapp = b
            .pack_single_mapp("n02", "n02", "mind_main", None, 4, 10_000, vec![], vec![], None)
            .unwrap();
        let mut fs = MemFsBackend::new(1);
        let mut net = NullNetBackend;
        match execute_mapp_package::<_, _, MemBlockStore>(&mapp, None, &plan, &mut fs, &mut net, None) {
            Err(LaunchError::Wasm(VmError::UnknownImport { module, name })) => {
                results.push(("MV-N02", format!("refused unknown import `{}::{}`", module, name)));
            }
            other => return Err(format!("MV-N02 unexpected: {:?}", other)),
        }
    }

    // MV-N03: Bad `.mapp` magic and unsupported `.mapp` version (`2.0` -> `MC-12.4`)
    {
        let mut mapp = build_bench_mapp(1);
        mapp[9..11].copy_from_slice(&2u16.to_le_bytes());
        mapp[11..13].copy_from_slice(&0u16.to_le_bytes());
        match MappPackage::parse_and_verify(&mapp, None) {
            Err(e @ MappError::UnsupportedVersion { major: 2, minor: 0 }) => {
                let msg = e.to_string();
                if !msg.contains("2.0") || !msg.contains("MC-12.4") {
                    return Err(format!("MV-N03 missing MC-12.4 version text: {}", msg));
                }
                let mut bad_magic = mapp;
                bad_magic[0] = b'X';
                if MappPackage::parse_and_verify(&bad_magic, None) != Err(MappError::BadMagic) {
                    return Err("MV-N03 failed to reject bad magic".to_string());
                }
                results.push(("MV-N03", msg));
            }
            other => return Err(format!("MV-N03 unexpected: {:?}", other)),
        }
    }

    // MV-N04: Tampered `ArtifactCID` & tampered Ed25519 signature
    {
        let pubkey = ed25519_pubkey_from_seed(&DEMO_SIGN_SEED);
        let signed = build_demo_stateful_mapp(Some(&DEMO_SIGN_SEED));
        if MappPackage::parse_and_verify(&signed, Some(&pubkey)).is_err() {
            return Err("MV-N04 valid signed package failed verify".to_string());
        }
        // Flip 1 bit in Section 0x01/0x02 body -> ArtifactCidMismatch
        let mut tampered_body = signed.clone();
        tampered_body[40] ^= 0x01;
        if MappPackage::parse_and_verify(&tampered_body, Some(&pubkey))
            != Err(MappError::ArtifactCidMismatch)
        {
            return Err("MV-N04 failed to detect tampered body CID".to_string());
        }
        // Flip 1 bit in final Ed25519 signature byte -> InvalidSignature
        let mut tampered_sig = signed;
        let last = tampered_sig.len() - 1;
        tampered_sig[last] ^= 0x01;
        match MappPackage::parse_and_verify(&tampered_sig, Some(&pubkey)) {
            Err(MappError::InvalidSignature) => {
                results.push((
                    "MV-N04",
                    "refused tampered ArtifactCID and invalid Ed25519 signature".to_string(),
                ));
            }
            other => return Err(format!("MV-N04 unexpected sig result: {:?}", other)),
        }
    }

    // MV-N05: Forged capability handle (`0x0000_0001_0000_0077`)
    {
        let mut b = WasmModuleBuilder::new(ComponentProfile::AppFpV1_1);
        let fn_log = b.add_import("mind:console@1.0", "log", &[I64, I32, I32], &[I32]);
        let mut c = CodeEmitter::new();
        c.i64_const(pack_handle(0x77, 1) as i64)
            .i32_const(0)
            .i32_const(0)
            .call(fn_log);
        b.add_func(Some("mind_main"), &[I64], &[I32], &[], c.into_bytes());
        let mapp = b
            .pack_single_mapp("n05", "n05", "mind_main", None, 4, 10_000, vec![], vec![], None)
            .unwrap();
        let mut fs = MemFsBackend::new(1);
        let mut net = NullNetBackend;
        match execute_mapp_package::<_, _, MemBlockStore>(&mapp, None, &plan, &mut fs, &mut net, None) {
            Err(LaunchError::Trap(VmTrap::ForgedHandle)) => {
                results.push(("MV-N05", "trapped forged capability handle".to_string()));
            }
            other => return Err(format!("MV-N05 unexpected: {:?}", other)),
        }
    }

    // MV-N06: Wrong handle kind (passing `UiWindow` handle to `mind:fs@1.0::read_file`)
    {
        let mut b = WasmModuleBuilder::new(ComponentProfile::AppFpV1_1);
        let fn_win = b.add_import(
            "mind:ui@1.0",
            "open_window",
            &[I64, I32, I32, I32, I32],
            &[I64],
        );
        let fn_read = b.add_import(
            "mind:fs@1.0",
            "read_file",
            &[I64, I32, I32, I32, I32],
            &[I32],
        );
        let (pt, lt) = b.add_data(32, b"win");
        let mut c = CodeEmitter::new();
        c.local_get(0)
            .i32_const(pt)
            .i32_const(lt)
            .i32_const(64)
            .i32_const(64)
            .call(fn_win)
            .i32_const(pt)
            .i32_const(lt)
            .i32_const(128)
            .i32_const(16)
            .call(fn_read);
        b.add_func(Some("mind_main"), &[I64], &[I32], &[], c.into_bytes());
        let mapp = b
            .pack_single_mapp("n06", "n06", "mind_main", None, 4, 10_000, vec![], vec![], None)
            .unwrap();
        let mut fs = MemFsBackend::new(1);
        let mut net = NullNetBackend;
        match execute_mapp_package::<_, _, MemBlockStore>(&mapp, None, &plan, &mut fs, &mut net, None) {
            Err(LaunchError::Trap(VmTrap::KindMismatch { .. })) => {
                results.push(("MV-N06", "trapped wrong capability handle kind".to_string()));
            }
            other => return Err(format!("MV-N06 unexpected: {:?}", other)),
        }
    }

    // MV-N07: Stale / ABA generation handle after `cap_close` and slot reuse at `gen + 1`
    {
        let mut b = WasmModuleBuilder::new(ComponentProfile::AppFpV1_1);
        let fn_scope = b.add_import(
            "mind:fs@1.0",
            "scope_open",
            &[I64, I32, I32, I32],
            &[I64],
        );
        let fn_close = b.add_import("mind:app@1.0", "cap_close", &[I64], &[I32]);
        let fn_read = b.add_import(
            "mind:fs@1.0",
            "read_file",
            &[I64, I32, I32, I32, I32],
            &[I32],
        );
        let (pa, la) = b.add_data(32, b"ro_docs");
        let (pf, lf) = b.add_data(48, b"a.txt");
        let mut c = CodeEmitter::new();
        // Open handle h1 -> close h1 -> open handle h2 (reuses same slot at gen+1!) -> attempt read with stale h1!
        c.local_get(0)
            .i32_const(pa)
            .i32_const(la)
            .i32_const(0)
            .call(fn_scope)
            .local_tee(1)
            .call(fn_close)
            .drop_();
        c.local_get(0)
            .i32_const(pa)
            .i32_const(la)
            .i32_const(0)
            .call(fn_scope)
            .drop_();
        c.local_get(1)
            .i32_const(pf)
            .i32_const(lf)
            .i32_const(128)
            .i32_const(16)
            .call(fn_read);
        b.add_func(Some("mind_main"), &[I64], &[I32], &[I64], c.into_bytes());
        let mapp = b
            .pack_single_mapp("n07", "n07", "mind_main", None, 4, 10_000, vec![], vec![], None)
            .unwrap();
        let mut fs = MemFsBackend::new(1);
        let mut net = NullNetBackend;
        match execute_mapp_package::<_, _, MemBlockStore>(&mapp, None, &plan, &mut fs, &mut net, None) {
            Err(LaunchError::Trap(VmTrap::StaleGeneration)) => {
                results.push(("MV-N07", "trapped stale/ABA handle generation".to_string()));
            }
            other => return Err(format!("MV-N07 unexpected: {:?}", other)),
        }
    }

    // MV-N08: Revoked capability handle (`HostCapTable::revoke` mid-session)
    {
        let mut b = WasmModuleBuilder::new(ComponentProfile::AppFpV1_1);
        let fn_log = b.add_import("mind:console@1.0", "log", &[I64, I32, I32], &[I32]);
        let mut c = CodeEmitter::new();
        c.local_get(0).i32_const(0).i32_const(0).call(fn_log);
        b.add_func(Some("mind_main"), &[I64], &[I32], &[], c.into_bytes());
        let (wasm, _) = b.finish();
        let module = PredecodedModule::validate_and_lower(&wasm, 4).unwrap();
        let mut inst = VmInstance::new(module, VmLimits::default()).unwrap();
        let root_h = inst.root_caps_handle;
        assert!(inst.caps.revoke(root_h));
        let mut fs = MemFsBackend::new(0);
        let mut net = NullNetBackend;
        match inst.call_export::<_, _, MemBlockStore>(
            "mind_main",
            &[root_h],
            10_000,
            None,
            &plan,
            &mut fs,
            &mut net,
            None,
        ) {
            Err(LaunchError::Trap(VmTrap::RevokedCapability)) => {
                // Also verify direct table check
                let mut tbl = HostCapTable::new(8);
                let h = tbl.mint(1, CapKind::StoreCap, 0, 10).unwrap();
                tbl.revoke(h);
                assert_eq!(tbl.validate(h, 1, CapKind::StoreCap, 1), Err(VmTrap::RevokedCapability));
                results.push(("MV-N08", "trapped revoked capability handle".to_string()));
            }
            other => return Err(format!("MV-N08 unexpected: {:?}", other)),
        }
    }

    // MV-N09: Deterministic `OutOfFuel` on infinite loop
    {
        let mut b = WasmModuleBuilder::new(ComponentProfile::AppFpV1_1);
        let mut c = CodeEmitter::new();
        c.loop_(None).br(0).end().i32_const(0);
        b.add_func(Some("mind_main"), &[I64], &[I32], &[], c.into_bytes());
        let mapp = b
            .pack_single_mapp("n09", "n09", "mind_main", None, 4, 250, vec![], vec![], None)
            .unwrap();
        let mut fs = MemFsBackend::new(1);
        let mut net = NullNetBackend;
        match execute_mapp_package::<_, _, MemBlockStore>(&mapp, None, &plan, &mut fs, &mut net, None) {
            Err(LaunchError::Trap(VmTrap::OutOfFuel)) => {
                results.push(("MV-N09", "trapped OutOfFuel at exact budget 250".to_string()));
            }
            other => return Err(format!("MV-N09 unexpected: {:?}", other)),
        }
    }

    // MV-N10: `OutOfMemory` page ceiling on `memory.grow` past `max_memory_pages`
    {
        let mut b = WasmModuleBuilder::new(ComponentProfile::AppFpV1_1).with_memory(1, Some(16));
        let mut c = CodeEmitter::new();
        c.i32_const(4).memory_grow(); // 1 + 4 = 5 pages > manifest ceiling 2 pages!
        b.add_func(Some("mind_main"), &[I64], &[I32], &[], c.into_bytes());
        let mapp = b
            .pack_single_mapp("n10", "n10", "mind_main", None, 2, 10_000, vec![], vec![], None)
            .unwrap();
        let mut fs = MemFsBackend::new(1);
        let mut net = NullNetBackend;
        match execute_mapp_package::<_, _, MemBlockStore>(&mapp, None, &plan, &mut fs, &mut net, None) {
            Err(LaunchError::Trap(VmTrap::OutOfMemory)) => {
                results.push(("MV-N10", "trapped OutOfMemory exceeding 2-page ceiling".to_string()));
            }
            other => return Err(format!("MV-N10 unexpected: {:?}", other)),
        }
    }

    // MV-N11: `StackOverflow` on unbounded recursion exceeding `max_call_depth`
    {
        let mut b = WasmModuleBuilder::new(ComponentProfile::AppFpV1_1);
        let mut c = CodeEmitter::new();
        c.local_get(0).call(0); // recursive self-call
        b.add_func(Some("mind_main"), &[I64], &[I32], &[], c.into_bytes());
        let mapp = b
            .pack_single_mapp("n11", "n11", "mind_main", None, 2, 500_000, vec![], vec![], None)
            .unwrap();
        let mut small_stack_plan = plan.clone();
        small_stack_plan.limits.max_call_depth = 32;
        let mut fs = MemFsBackend::new(1);
        let mut net = NullNetBackend;
        match execute_mapp_package::<_, _, MemBlockStore>(
            &mapp,
            None,
            &small_stack_plan,
            &mut fs,
            &mut net,
            None,
        ) {
            Err(LaunchError::Trap(VmTrap::StackOverflow)) => {
                results.push(("MV-N11", "trapped StackOverflow at call depth 32".to_string()));
            }
            other => return Err(format!("MV-N11 unexpected: {:?}", other)),
        }
    }

    // MV-N12: Directory traversal (`..`, `/abs`, `\`) and `:ro` write refusal
    {
        let mut b = WasmModuleBuilder::new(ComponentProfile::AppFpV1_1);
        let fn_scope = b.add_import(
            "mind:fs@1.0",
            "scope_open",
            &[I64, I32, I32, I32],
            &[I64],
        );
        let fn_read = b.add_import(
            "mind:fs@1.0",
            "read_file",
            &[I64, I32, I32, I32, I32],
            &[I32],
        );
        let fn_write = b.add_import(
            "mind:fs@1.0",
            "write_file",
            &[I64, I32, I32, I32, I32],
            &[I32],
        );
        let (pa, la) = b.add_data(32, b"ro_docs");
        let (p_trav, l_trav) = b.add_data(48, b"../etc/passwd");
        let (p_abs, l_abs) = b.add_data(64, b"/etc/passwd");
        let (p_ok, l_ok) = b.add_data(80, b"note.txt");
        let mut c = CodeEmitter::new();
        // Attempt opening `:ro` as writable -> must return ERR_READ_ONLY (-4)
        c.local_get(0)
            .i32_const(pa)
            .i32_const(la)
            .i32_const(1)
            .call(fn_scope)
            .i64_const(ERR_READ_ONLY as i64)
            .raw(0x52) // i64.ne
            .if_(None)
            .i32_const(-1)
            .return_()
            .end();
        // Open `:ro` for read
        c.local_get(0)
            .i32_const(pa)
            .i32_const(la)
            .i32_const(0)
            .call(fn_scope)
            .local_set(1);
        // `../etc/passwd` -> ERR_PATH_TRAVERSAL (-5)
        c.local_get(1)
            .i32_const(p_trav)
            .i32_const(l_trav)
            .i32_const(256)
            .i32_const(32)
            .call(fn_read)
            .i32_const(ERR_PATH_TRAVERSAL)
            .i32_ne()
            .if_(None)
            .i32_const(-2)
            .return_()
            .end();
        // `/etc/passwd` -> ERR_PATH_TRAVERSAL (-5)
        c.local_get(1)
            .i32_const(p_abs)
            .i32_const(l_abs)
            .i32_const(256)
            .i32_const(32)
            .call(fn_read)
            .i32_const(ERR_PATH_TRAVERSAL)
            .i32_ne()
            .if_(None)
            .i32_const(-3)
            .return_()
            .end();
        // Write through `FsReadScope` -> ERR_READ_ONLY (-4)
        c.local_get(1)
            .i32_const(p_ok)
            .i32_const(l_ok)
            .i32_const(pa)
            .i32_const(la)
            .call(fn_write)
            .i32_const(ERR_READ_ONLY)
            .i32_ne()
            .if_(None)
            .i32_const(-4)
            .return_()
            .end();
        c.i32_const(0);

        b.add_func(Some("mind_main"), &[I64], &[I32], &[I64], c.into_bytes());
        let mapp = b
            .pack_single_mapp("n12", "n12", "mind_main", None, 4, 10_000, vec![], vec![], None)
            .unwrap();
        let mut fs = MemFsBackend::new(1);
        let mut net = NullNetBackend;
        match execute_mapp_package::<_, _, MemBlockStore>(&mapp, None, &plan, &mut fs, &mut net, None) {
            Ok(out) if out.exit_code == 0 && out.audit_refusals == 4 => {
                results.push((
                    "MV-N12",
                    "refused `..`, `/abs`, and `:ro` VFS writes (4 audited refusals)".to_string(),
                ));
            }
            other => return Err(format!("MV-N12 unexpected: {:?}", other)),
        }
    }

    // Also verify `f32` non-canonical signaling NaN (`0x7f80_0001`) normalizes to `CANON_F32_NAN` (`0x7fc0_0000`).
    {
        let mut b = WasmModuleBuilder::new(ComponentProfile::AppFpV1_1);
        let mut c = CodeEmitter::new();
        c.i32_const(0x7f80_0001)
            .f32_reinterpret_i32()
            .f32_const_bits(0.0f32.to_bits())
            .f32_add()
            .i32_reinterpret_f32();
        b.add_func(Some("mind_main"), &[I64], &[I32], &[], c.into_bytes());
        let mapp = b
            .pack_single_mapp("nan32", "nan32", "mind_main", None, 2, 10_000, vec![], vec![], None)
            .unwrap();
        let mut fs = MemFsBackend::new(1);
        let mut net = NullNetBackend;
        let out =
            execute_mapp_package::<_, _, MemBlockStore>(&mapp, None, &plan, &mut fs, &mut net, None)
                .map_err(|e| format!("f32 NaN check failed: {}", e))?;
        if (out.exit_code as u32) != CANON_F32_NAN {
            return Err(format!(
                "f32 NaN not canonicalized: 0x{:08x}",
                out.exit_code as u32
            ));
        }
    }

    Ok(results)
}

/// Executes the full multi-capability `app-fp` v1.1 + `MIND-CKP` v4 two-turn + stale-epoch fencing + CAR check
/// AND `core-det` v1.0 Marain component check against any provided `checkpoint::Store + dag::Blocks + car::Store`
/// (e.g. live `SLOT_BLOCKSTORE` on MIND Core, or `MemBlockStore` on host!).
pub fn verify_demo_and_marain_on_store<
    S: checkpoint::Store + dag::Blocks + crate::car::Store,
>(
    store: &mut S,
    live_store_name: &str,
    imported_store_name: &str,
) -> Result<String, String> {
    let pubkey = ed25519_pubkey_from_seed(&DEMO_SIGN_SEED);
    let demo_mapp = build_demo_stateful_mapp(Some(&DEMO_SIGN_SEED));
    let pkg = MappPackage::parse_and_verify(&demo_mapp, Some(&pubkey))
        .map_err(|e| format!("demo verify: {}", e))?;

    let mut fs = MemFsBackend::new(2);
    fs.insert_file(0, "welcome.txt", b"Hello MindVM!\n".to_vec());
    let mut net = NullNetBackend;
    let plan = LaunchPlan {
        mounts: vec![
            FsMountGrant {
                alias: "docs".to_string(),
                mode: FsMountMode::ReadOnly,
            },
            FsMountGrant {
                alias: "out".to_string(),
                mode: FsMountMode::ReadWrite,
            },
        ],
        store_name: Some(live_store_name.to_string()),
        allow_console: true,
        allow_ui: true,
        allow_clock: true,
        ..LaunchPlan::default()
    };

    // Stale-epoch reader opened before Turn 1 (`epoch = 0`).
    let held = plan.held_need_bindings();
    let mut stale_session =
        CheckpointSession::open(store, live_store_name, &pkg.manifest, &held)
            .map_err(|e| format!("open stale: {}", e))?;

    // Turn 1
    let r1 = execute_mapp_package(
        &demo_mapp,
        Some(&pubkey),
        &plan,
        &mut fs,
        &mut net,
        Some(store),
    )
    .map_err(|e| format!("Turn 1 failed: {}", e))?;
    if r1.exit_code != 1 || r1.committed_epoch != Some(1) {
        return Err(format!(
            "Turn 1 unexpected exit={} epoch={:?}",
            r1.exit_code, r1.committed_epoch
        ));
    }
    if fs.get_file(1, "turn.txt") != Some(b"TURN=1 LAYOUT=40\n") {
        return Err("Turn 1 wrong out/turn.txt".to_string());
    }
    if r1.windows.len() != 1 || !r1.windows[0].to_ppm().starts_with(b"P6\n160 96\n255\n") {
        return Err("Turn 1 missing valid 160x96 P6 PPM canvas".to_string());
    }

    // Stale session commit from epoch 0 MUST be fenced (`MC-6.12`)!
    match stale_session.commit(store, &pkg.manifest, &[9, 9, 9, 9]) {
        Err(StateError::Fenced) => {}
        other => return Err(format!("expected StateError::Fenced, got {:?}", other)),
    }

    // Turn 2 restores Turn 1 from `MIND-CKP` v4 and advances to Turn 2 (`epoch = 2`)!
    let r2 = execute_mapp_package(
        &demo_mapp,
        Some(&pubkey),
        &plan,
        &mut fs,
        &mut net,
        Some(store),
    )
    .map_err(|e| format!("Turn 2 failed: {}", e))?;
    if r2.exit_code != 2 || r2.committed_epoch != Some(2) {
        return Err(format!(
            "Turn 2 unexpected exit={} epoch={:?}",
            r2.exit_code, r2.committed_epoch
        ));
    }
    if fs.get_file(1, "turn.txt") != Some(b"TURN=2 LAYOUT=40\n") {
        return Err("Turn 2 wrong out/turn.txt".to_string());
    }

    // Export CAR v1 from `live_store_name`, import into `imported_store_name`, and run Turn 3!
    let car_bytes = export_checkpoint_car(store, live_store_name)
        .map_err(|e| format!("export-car failed: {}", e))?;
    let imp = import_checkpoint_car(store, &car_bytes, imported_store_name)
        .map_err(|e| format!("import-car failed: {}", e))?;
    let mut plan3 = plan.clone();
    plan3.store_name = Some(imported_store_name.to_string());
    let r3 = execute_mapp_package(
        &demo_mapp,
        Some(&pubkey),
        &plan3,
        &mut fs,
        &mut net,
        Some(store),
    )
    .map_err(|e| format!("Turn 3 after CAR import failed: {}", e))?;
    if r3.exit_code != 3 || fs.get_file(1, "turn.txt") != Some(b"TURN=3 LAYOUT=40\n") {
        return Err(format!("Turn 3 unexpected exit={}", r3.exit_code));
    }

    // Execute `core-det` v1.0 Marain component `.mapp`!
    let marain_mapp = build_marain_v1_0_mapp();
    let mrn_out = execute_mapp_package::<_, _, S>(
        &marain_mapp,
        Some(&pubkey),
        &LaunchPlan::default(),
        &mut fs,
        &mut net,
        None,
    )
    .map_err(|e| format!("Marain v1.0 component failed: {}", e))?;
    if mrn_out.return_bits != Some(77) {
        return Err(format!(
            "Marain v1.0 unexpected return_bits: {:?}",
            mrn_out.return_bits
        ));
    }

    Ok(format!(
        "app-fp v1.1 ({}B .mapp, turns 1->2->3, fenced stale epoch, {}B CAR {} blocks) + core-det v1.0 Marain ({}B .mapp -> 77)",
        demo_mapp.len(),
        car_bytes.len(),
        imp.blocks,
        marain_mapp.len()
    ))
}

pub struct CoreSelfTestReport {
    pub negative_results: Vec<(&'static str, String)>,
    pub showcase_mapp_bytes: usize,
    pub showcase_ppm_bytes: usize,
    pub marain_v1_result: i64,
    pub summary: String,
}

pub fn build_showcase_stateful_mapp(sign_seed: Option<&[u8; 32]>) -> Vec<u8> {
    build_demo_stateful_mapp(sign_seed)
}

pub fn verify_showcase_two_turns_and_fencing<
    S: checkpoint::Store + dag::Blocks + crate::car::Store,
>(
    store: &mut S,
    base_store_name: &str,
    mapp_bytes: &[u8],
    sign_seed: &[u8; 32],
) -> Result<(), String> {
    let pubkey = ed25519_pubkey_from_seed(sign_seed);
    let pkg = MappPackage::parse_and_verify(mapp_bytes, Some(&pubkey))
        .map_err(|e| format!("showcase verify: {}", e))?;
    let mut fs = MemFsBackend::new(2);
    fs.insert_file(0, "welcome.txt", b"Hello MIND Core!\n".to_vec());
    let mut net = NullNetBackend;
    let plan = LaunchPlan {
        mounts: vec![
            FsMountGrant {
                alias: "docs".to_string(),
                mode: FsMountMode::ReadOnly,
            },
            FsMountGrant {
                alias: "out".to_string(),
                mode: FsMountMode::ReadWrite,
            },
        ],
        store_name: Some(base_store_name.to_string()),
        allow_console: true,
        allow_ui: true,
        allow_clock: true,
        ..LaunchPlan::default()
    };
    let held = plan.held_need_bindings();
    let mut stale = CheckpointSession::open(store, base_store_name, &pkg.manifest, &held)
        .map_err(|e| format!("open stale: {}", e))?;

    let r1 = execute_mapp_package(
        mapp_bytes,
        Some(&pubkey),
        &plan,
        &mut fs,
        &mut net,
        Some(store),
    )
    .map_err(|e| format!("live Turn 1: {}", e))?;
    if r1.exit_code != 1 {
        return Err(format!("live Turn 1 exit={}", r1.exit_code));
    }
    if stale.commit(store, &pkg.manifest, &[1, 2, 3, 4]) != Err(StateError::Fenced) {
        return Err("live store failed to fence stale epoch 0".to_string());
    }
    let r2 = execute_mapp_package(
        mapp_bytes,
        Some(&pubkey),
        &plan,
        &mut fs,
        &mut net,
        Some(store),
    )
    .map_err(|e| format!("live Turn 2: {}", e))?;
    if r2.exit_code != 2 {
        return Err(format!("live Turn 2 exit={}", r2.exit_code));
    }
    Ok(())
}

pub fn run_all_core_selftests() -> Result<CoreSelfTestReport, String> {
    let negative_results = verify_negative_vectors_mv_n01_to_n12()?;
    let mut mem_store = MemBlockStore::new();
    let summary = verify_demo_and_marain_on_store(&mut mem_store, "demo_live", "demo_migrated")?;
    let demo_mapp = build_demo_stateful_mapp(Some(&DEMO_SIGN_SEED));
    let ppm_len = 14 + 160 * 96 * 3;
    Ok(CoreSelfTestReport {
        negative_results,
        showcase_mapp_bytes: demo_mapp.len(),
        showcase_ppm_bytes: ppm_len,
        marain_v1_result: 77,
        summary,
    })
}

/// Verifies Stage V4 `.maot` v1 `MC-12.4` refusals, deterministic `x86_64` & `aarch64` codegen,
/// and live native `RW -> RX` differential execution parity against the `V1` safe interpreter.
pub fn verify_aot_selftest<EX: AotCodeExecutor>(executor: &mut EX) -> Result<String, String> {
    use ValType::*;
    let native_arch = AotArch::native().ok_or_else(|| "unsupported native AOT arch".to_string())?;
    let other_arch = match native_arch {
        AotArch::X86_64 => AotArch::Aarch64,
        AotArch::Aarch64 => AotArch::X86_64,
    };

    let pubkey = ed25519_pubkey_from_seed(&DEMO_SIGN_SEED);
    let demo_mapp = build_demo_stateful_mapp(Some(&DEMO_SIGN_SEED));
    let demo_pkg = MappPackage::parse_and_verify(&demo_mapp, Some(&pubkey))
        .map_err(|e| format!("aot demo parse: {}", e))?;

    // 1. Deterministic cross-ISA `.maot` v1 codegen for both `x86_64` and `aarch64`.
    let (_img_x64_a, maot_x64_a) =
        compile_mapp_to_maot(&demo_mapp, Some(&pubkey), AotArch::X86_64, Some("selftest/1.0"))
            .map_err(|e| format!("x86_64 maot compile: {}", e))?;
    let (_img_x64_b, maot_x64_b) =
        compile_mapp_to_maot(&demo_mapp, Some(&pubkey), AotArch::X86_64, Some("selftest/1.0"))
            .map_err(|e| format!("x86_64 maot compile 2: {}", e))?;
    if maot_x64_a != maot_x64_b {
        return Err("non-deterministic x86_64 .maot emission".to_string());
    }

    let (_img_arm_a, maot_arm_a) =
        compile_mapp_to_maot(&demo_mapp, Some(&pubkey), AotArch::Aarch64, Some("selftest/1.0"))
            .map_err(|e| format!("aarch64 maot compile: {}", e))?;
    let (_img_arm_b, maot_arm_b) =
        compile_mapp_to_maot(&demo_mapp, Some(&pubkey), AotArch::Aarch64, Some("selftest/1.0"))
            .map_err(|e| format!("aarch64 maot compile 2: {}", e))?;
    if maot_arm_a != maot_arm_b {
        return Err("non-deterministic aarch64 .maot emission".to_string());
    }

    let native_maot = match native_arch {
        AotArch::X86_64 => &maot_x64_a,
        AotArch::Aarch64 => &maot_arm_a,
    };
    let foreign_maot = match other_arch {
        AotArch::X86_64 => &maot_x64_a,
        AotArch::Aarch64 => &maot_arm_a,
    };

    // 2. `.maot` v1 negative checks (`MC-12.4` version, magic, digest tamper, BuildKey, arch).
    let mut bad_ver = native_maot.clone();
    bad_ver[9..11].copy_from_slice(&2u16.to_le_bytes());
    bad_ver[11..13].copy_from_slice(&3u16.to_le_bytes());
    match AotImage::parse_and_verify(&bad_ver) {
        Err(e @ AotError::UnsupportedVersion { major: 2, minor: 3 }) => {
            let s = e.to_string();
            if !s.contains("2.3") || !s.contains("MC-12.4") {
                return Err(format!("missing MC-12.4 version text: {}", s));
            }
        }
        other => return Err(format!("expected UnsupportedVersion(2,3), got {:?}", other)),
    }

    let mut bad_magic = native_maot.clone();
    bad_magic[0] ^= 0xff;
    if AotImage::parse_and_verify(&bad_magic) != Err(AotError::BadMagic) {
        return Err("failed to reject bad .maot magic".to_string());
    }

    let mut tampered = native_maot.clone();
    let mid = tampered.len() / 2;
    tampered[mid] ^= 0x01;
    if AotImage::parse_and_verify(&tampered) != Err(AotError::DigestMismatch) {
        return Err("failed to reject tampered .maot code bytes".to_string());
    }

    let parsed_native = AotImage::parse_and_verify(native_maot)
        .map_err(|e| format!("parse native maot: {}", e))?;
    match parsed_native.verify_against_package(&demo_pkg, native_arch, "wrong-build-key") {
        Err(AotError::BuildKeyMismatch { .. }) => {}
        other => return Err(format!("expected BuildKeyMismatch, got {:?}", other)),
    }
    let parsed_foreign = AotImage::parse_and_verify(foreign_maot)
        .map_err(|e| format!("parse foreign maot: {}", e))?;
    match parsed_foreign.verify_against_package(&demo_pkg, native_arch, "selftest/1.0") {
        Err(AotError::ArchMismatch { .. }) => {}
        other => return Err(format!("expected ArchMismatch, got {:?}", other)),
    }

    // 3. Multi-instruction + edge-case differential check (`V1` interpreter vs `V4` native AOT):
    //    Covers `clz`/`ctz`/`popcnt`, shifts/rotates >= 32/64, `MIN % -1 == 0`, `f32`/`f64` sNaN/`-NaN`/`0/0`/`Inf-Inf`,
    //    `nearest`/`sqrt`/`min(-0,+0)`/`trunc_sat`, `br_table`, direct `call`, `call_indirect`, and memory `grow`/`copy`/`fill`.
    {
        let mut wb = WasmModuleBuilder::new(ComponentProfile::AppFpV1_1)
            .with_memory(1, Some(4))
            .with_table(2, Some(2));
        let g0 = wb.add_global(I64, true, 100);

        // Helper fn 0: `(a: i32, b: i32) -> i32`: exercises `br_table`, `clz`, `ctz`, `popcnt`, `rotl`, `rem_s(MIN, -1)`
        let mut c0 = CodeEmitter::new();
        c0.block(Some(I32))
            .block(None)
            .block(None)
            .local_get(0)
            .br_table(&[0, 1], 1)
            .end()
            // case 0: clz(0x0080_0000)=8 + ctz(0x0080_0000)=23 + popcnt(0x0f0f)=8 + (MIN % -1)=0 => 39
            .i32_const(0x0080_0000)
            .raw(0x67) // i32.clz
            .i32_const(0x0080_0000)
            .raw(0x68) // i32.ctz
            .i32_add()
            .i32_const(0x0f0f)
            .raw(0x69) // i32.popcnt
            .i32_add()
            .i32_const(i32::MIN)
            .i32_const(-1)
            .i32_rem_s()
            .i32_add()
            .br(1)
            .end()
            // case >=1: rotl(1, 35) == 8 + b
            .i32_const(1)
            .i32_const(35)
            .raw(0x77) // i32.rotl
            .local_get(1)
            .i32_add()
            .end();
        let fn_helper = wb.add_func(None, &[I32, I32], &[I32], &[], c0.into_bytes());
        let helper_tidx = wb.intern_type(&[I32, I32], &[I32]);
        wb.add_elem(0, vec![fn_helper]);

        // Entry fn 1: `check_all() -> i64`
        let mut cm = CodeEmitter::new();
        // Grow memory by 1 page (1 -> 2), fill 16 bytes at 65536 with 0x5A, copy to 65568, load back
        cm.i32_const(1).memory_grow().drop_();
        cm.i32_const(65536).i32_const(0x5A).i32_const(16).memory_fill();
        cm.i32_const(65568).i32_const(65536).i32_const(16).memory_copy();

        // Check f32 `-sNaN` (`0xff80_0001`) + `0.0` -> `0x7fc0_0000` and `f32.neg(NaN)` -> `0x7fc0_0000`
        cm.i32_const(0xff80_0001u32 as i32)
            .f32_reinterpret_i32()
            .f32_const_bits(0.0f32.to_bits())
            .f32_add()
            .f32_neg()
            .i32_reinterpret_f32()
            .i32_const(CANON_F32_NAN as i32)
            .i32_ne()
            .if_(None)
            .i64_const(-901)
            .return_()
            .end();

        // Check f64 `Inf - Inf` -> `0x7ff8_0000_0000_0000`
        cm.f64_const(f64::INFINITY)
            .f64_const(f64::INFINITY)
            .f64_sub()
            .f64_neg()
            .i64_reinterpret_f64()
            .i64_const(CANON_F64_NAN as i64)
            .i64_ne()
            .if_(None)
            .i64_const(-902)
            .return_()
            .end();

        // Direct call(0, 0) = 39 + indirect call_indirect(1, 4, table[0]) = 12 + mem[65570]=90 + global(100) + nearest(2.5)=2 => 243
        cm.i32_const(0)
            .i32_const(0)
            .call(fn_helper)
            .i32_const(1)
            .i32_const(4)
            .i32_const(0)
            .call_indirect(helper_tidx)
            .i32_add()
            .i32_const(65570)
            .i32_load8_u(0)
            .i32_add()
            .f64_const(2.5)
            .f64_nearest()
            .misc_fc(2) // i32.trunc_sat_f64_s
            .i32_add()
            .i64_extend_i32_s()
            .global_get(g0)
            .i64_add()
            .local_tee(0)
            .global_set(g0);
        cm.local_get(0);
        wb.add_func(Some("check_all"), &[], &[I64], &[I64], cm.into_bytes());

        let (wasm, _) = wb.finish();
        let module1 = PredecodedModule::validate_and_lower(&wasm, 4).unwrap();
        let module2 = module1.clone();
        let aot_img = compile_module_to_aot(
            &module2,
            "aot.diff",
            "main",
            "check_all",
            [0x11; 32],
            "selftest/1.0",
            native_arch,
        )
        .map_err(|e| format!("compile diff module: {}", e))?;

        let plan = LaunchPlan::default();
        let mut v1_inst = VmInstance::new(module1, VmLimits::default()).unwrap();
        let mut v4_inst = VmInstance::new(module2, VmLimits::default()).unwrap();
        let mut fs1 = MemFsBackend::default();
        let mut fs2 = MemFsBackend::default();
        let mut net1 = NullNetBackend;
        let mut net2 = NullNetBackend;

        let r_v1 = v1_inst
            .call_export::<_, _, MemBlockStore>(
                "check_all",
                &[],
                50_000,
                None,
                &plan,
                &mut fs1,
                &mut net1,
                None,
            )
            .map_err(|e| format!("v1 diff run: {}", e))?;
        let r_v4 = call_export_aot::<_, _, MemBlockStore, _>(
            &mut v4_inst,
            &aot_img,
            executor,
            "check_all",
            &[],
            50_000,
            None,
            &plan,
            &mut fs2,
            &mut net2,
            None,
        )
        .map_err(|e| format!("v4 diff run: {}", e))?;

        if r_v1 != r_v4 || r_v1.0 != Some(243) {
            return Err(format!("V1 vs V4 return/fuel/steps mismatch: v1={:?} v4={:?}", r_v1, r_v4));
        }
        if v1_inst.memory != v4_inst.memory || v1_inst.globals != v4_inst.globals {
            return Err("V1 vs V4 linear memory or globals diverged".to_string());
        }
    }

    // 4. Verify trap parity (`IntegerOverflow` on `i32::MIN / -1`, `DivisionByZero`, `MemoryOutOfBounds`, `OutOfFuel`, `StackOverflow`).
    for (label, trap_expected, fuel, max_depth, build_fn) in [
        (
            "div_ovf",
            VmTrap::IntegerOverflow,
            10_000u64,
            32u32,
            (|b: &mut WasmModuleBuilder| {
                let mut c = CodeEmitter::new();
                c.i32_const(i32::MIN).i32_const(-1).i32_div_s();
                b.add_func(Some("f"), &[], &[I32], &[], c.into_bytes());
            }) as fn(&mut WasmModuleBuilder),
        ),
        ("div_zero", VmTrap::DivisionByZero, 10_000, 32, |b| {
            let mut c = CodeEmitter::new();
            c.i64_const(99).i64_const(0).i64_div_s();
            b.add_func(Some("f"), &[], &[I64], &[], c.into_bytes());
        }),
        ("mem_oob", VmTrap::MemoryOutOfBounds, 10_000, 32, |b| {
            let mut c = CodeEmitter::new();
            c.i32_const(65_534).i32_load(0);
            b.add_func(Some("f"), &[], &[I32], &[], c.into_bytes());
        }),
        ("fuel", VmTrap::OutOfFuel, 60, 32, |b| {
            let mut c = CodeEmitter::new();
            c.loop_(None).br(0).end().i32_const(0);
            b.add_func(Some("f"), &[], &[I32], &[], c.into_bytes());
        }),
        ("depth", VmTrap::StackOverflow, 50_000, 12, |b| {
            let mut c = CodeEmitter::new();
            c.call(0);
            b.add_func(Some("f"), &[], &[I32], &[I64, I64], c.into_bytes());
        }),
    ] {
        let mut wb = WasmModuleBuilder::new(ComponentProfile::AppFpV1_1).with_memory(1, Some(2));
        build_fn(&mut wb);
        let (wasm, _) = wb.finish();
        let m1 = PredecodedModule::validate_and_lower(&wasm, 2).unwrap();
        let m2 = m1.clone();
        let img = compile_module_to_aot(&m2, "trap.t", "main", "f", [0x22; 32], "t/1", native_arch)
            .map_err(|e| format!("{}: {}", label, e))?;
        let mut lim = VmLimits::default();
        lim.max_call_depth = max_depth;
        let mut i1 = VmInstance::new(m1, lim).unwrap();
        let mut i2 = VmInstance::new(m2, lim).unwrap();
        let plan = LaunchPlan {
            limits: lim,
            ..LaunchPlan::default()
        };
        let mut fs = MemFsBackend::default();
        let mut net = NullNetBackend;
        let e1 = i1.call_export::<_, _, MemBlockStore>("f", &[], fuel, None, &plan, &mut fs, &mut net, None);
        let e2 = call_export_aot::<_, _, MemBlockStore, _>(
            &mut i2, &img, executor, "f", &[], fuel, None, &plan, &mut fs, &mut net, None,
        );
        match (e1, e2) {
            (
                Err(LaunchError::Trap(t1)),
                Err(AotLaunchError::Launch(LaunchError::Trap(t2))),
            ) if t1 == trap_expected && t2 == trap_expected => {}
            other => return Err(format!("trap parity mismatch on {}: {:?}", label, other)),
        }
    }

    // 5. Full stateful 2-turn `demo_app` parity (`160x96` P6 PPM + `MIND-CKP` v4 CAR v1) between V1 and V4 cached `.maot`!
    {
        let plan = LaunchPlan {
            mounts: vec![
                FsMountGrant {
                    alias: "docs".to_string(),
                    mode: FsMountMode::ReadOnly,
                },
                FsMountGrant {
                    alias: "out".to_string(),
                    mode: FsMountMode::ReadWrite,
                },
            ],
            store_name: Some("aot_demo_st".to_string()),
            allow_console: true,
            allow_ui: true,
            allow_clock: true,
            ..LaunchPlan::default()
        };
        let mut fs_v1 = MemFsBackend::new(2);
        fs_v1.insert_file(0, "welcome.txt", b"Hello AOT!\n".to_vec());
        let mut fs_v4 = fs_v1.clone();
        let mut st_v1 = MemBlockStore::new();
        let mut st_v4 = MemBlockStore::new();
        let mut net = NullNetBackend;

        for turn in 1..=2 {
            let o1 = execute_mapp_package(
                &demo_mapp,
                Some(&pubkey),
                &plan,
                &mut fs_v1,
                &mut net,
                Some(&mut st_v1),
            )
            .map_err(|e| format!("v1 demo turn {}: {}", turn, e))?;
            let (o4, _) = execute_mapp_package_aot(
                &demo_mapp,
                Some(native_maot),
                false,
                Some("selftest/1.0"),
                Some(&pubkey),
                &plan,
                &mut fs_v4,
                &mut net,
                Some(&mut st_v4),
                executor,
            )
            .map_err(|e| format!("v4 demo turn {}: {}", turn, e))?;

            if o1.exit_code != turn
                || o1.exit_code != o4.exit_code
                || o1.fuel_used != o4.fuel_used
                || o1.steps_executed != o4.steps_executed
                || o1.committed_epoch != o4.committed_epoch
                || o1.windows[0].to_ppm() != o4.windows[0].to_ppm()
            {
                return Err(format!("demo turn {} V1 vs V4 parity mismatch", turn));
            }
        }
        let car_v1 = export_checkpoint_car(&mut st_v1, "aot_demo_st").unwrap();
        let car_v4 = export_checkpoint_car(&mut st_v4, "aot_demo_st").unwrap();
        if car_v1 != car_v4 {
            return Err("demo V1 vs V4 MIND-CKP v4 CAR bytes differed".to_string());
        }
    }

    Ok(format!(
        "Stage V4 {} W^X baseline AOT ({}B x86_64 .maot, {}B aarch64 .maot, MC-12.4 refusals + V1 parity)",
        native_arch,
        maot_x64_a.len(),
        maot_arm_a.len()
    ))
}

