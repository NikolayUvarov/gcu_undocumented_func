// M3 test suite: differential equivalence (M2 CEK evaluator vs M3 Wasm compiler + metered runtime),
// pinned MIND Component ABI & WASI prohibition checks, handle-table security & hard resource quotas,
// and 12,000+ deterministic PRNG binary fuzz mutations across the Wasm decoder and canonical lift/lower validator.
// NOTE (MC-12.2, MC-12.3, RFC 001 §15): host-bench checks verify M3 language/ABI/runtime rules within stated bounds only
// and do not attest any MIND Core OS, kernel, or hardware guarantee.

use std::collections::{BTreeMap, HashMap};
use std::fs;
use std::path::PathBuf;
use std::process::Command;

use marain::compile_source;
use marain::core_ir::CoreType;
use marain::eval::{
    make_result_err, make_result_ok, BenchRuntime, CapHandle, CapPolicy, CapTable, EffectBinding,
    EvalBudget, EvalError, LaunchError, LaunchPlan, TrapKind, Value,
};
use marain::wasm_emit::compile_module_to_wasm;
use marain::wasm_rt::{
    decode_and_validate_wasm, encode_component_meta, lift_value_from_abi, lower_value_to_abi,
    pack_handle, AbiError, AbiLimits, ComponentExportMeta, HostResourceKind, HostResourceTable,
    MindComponentMeta, WasmError, WasmQuotas, WasmRuntime, WasmTrap, COMPONENT_ABI_MAJOR,
    COMPONENT_ABI_MINOR, COMPONENT_CUSTOM_SECTION, MIND_IDL_MAJOR, MIND_IDL_MINOR, WASM_MAGIC,
    WASM_VERSION,
};
use marain::HOST_BENCH_DISCLAIMER;

fn crate_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

fn push_uleb32(out: &mut Vec<u8>, mut val: u32) {
    loop {
        let mut byte = (val & 0x7f) as u8;
        val >>= 7;
        if val != 0 {
            byte |= 0x80;
        }
        out.push(byte);
        if val == 0 {
            break;
        }
    }
}

fn push_wasm_str(out: &mut Vec<u8>, s: &str) {
    push_uleb32(out, s.len() as u32);
    out.extend_from_slice(s.as_bytes());
}

fn push_section(out: &mut Vec<u8>, id: u8, payload: &[u8]) {
    out.push(id);
    push_uleb32(out, payload.len() as u32);
    out.extend_from_slice(payload);
}

fn minimal_meta(abi_major: u16, abi_minor: u16, idl_major: u16, idl_minor: u16) -> MindComponentMeta {
    MindComponentMeta {
        abi_major,
        abi_minor,
        idl_major,
        idl_minor,
        module_code_id: "mrn1:0000000000000000000000000000000000000000000000000000000000000000"
            .to_string(),
        required_needs: Vec::new(),
        records: Vec::new(),
        enums: Vec::new(),
        handlers: Vec::new(),
        exports: vec![ComponentExportMeta {
            name: "noop".to_string(),
            params: Vec::new(),
            ret: CoreType::Unit,
            required_effects: Vec::new(),
        }],
    }
}

// Helper to craft raw Wasm binaries with custom imports, memory flags, or metadata versions.
fn craft_test_wasm(
    meta_opt: Option<&MindComponentMeta>,
    extra_import: Option<(&str, &str)>,
    bounded_memory: bool,
) -> Vec<u8> {
    let mut wasm = Vec::new();
    wasm.extend_from_slice(WASM_MAGIC);
    wasm.extend_from_slice(&WASM_VERSION);

    if let Some(meta) = meta_opt {
        let mut custom = Vec::new();
        push_wasm_str(&mut custom, COMPONENT_CUSTOM_SECTION);
        custom.extend_from_slice(&encode_component_meta(meta));
        push_section(&mut wasm, 0, &custom);
    }

    // Type section (id=1): 1 function type `() -> i64`
    let mut type_sec = Vec::new();
    push_uleb32(&mut type_sec, 1);
    type_sec.push(0x60);
    push_uleb32(&mut type_sec, 0);
    push_uleb32(&mut type_sec, 1);
    type_sec.push(0x7e); // i64
    push_section(&mut wasm, 1, &type_sec);

    let mut num_imports = 0u32;
    if let Some((imp_mod, imp_name)) = extra_import {
        let mut imp_sec = Vec::new();
        push_uleb32(&mut imp_sec, 1);
        push_wasm_str(&mut imp_sec, imp_mod);
        push_wasm_str(&mut imp_sec, imp_name);
        imp_sec.push(0x00); // func import
        push_uleb32(&mut imp_sec, 0); // type_idx 0
        push_section(&mut wasm, 2, &imp_sec);
        num_imports = 1;
    }

    // Function section (id=3): 1 defined function of type 0
    let mut fn_sec = Vec::new();
    push_uleb32(&mut fn_sec, 1);
    push_uleb32(&mut fn_sec, 0);
    push_section(&mut wasm, 3, &fn_sec);

    // Memory section (id=5)
    let mut mem_sec = Vec::new();
    push_uleb32(&mut mem_sec, 1);
    if bounded_memory {
        mem_sec.push(0x01); // has_max
        push_uleb32(&mut mem_sec, 1);
        push_uleb32(&mut mem_sec, 4);
    } else {
        mem_sec.push(0x00); // unbounded!
        push_uleb32(&mut mem_sec, 1);
    }
    push_section(&mut wasm, 5, &mem_sec);

    // Global section (id=6): mutable i32 heap pointer
    let mut glob_sec = Vec::new();
    push_uleb32(&mut glob_sec, 1);
    glob_sec.push(0x7f); // i32
    glob_sec.push(0x01); // mut
    glob_sec.push(0x41); // i32.const
    glob_sec.push(0x20); // 32
    glob_sec.push(0x0b); // end
    push_section(&mut wasm, 6, &glob_sec);

    // Export section (id=7): export `noop` -> defined func
    let mut exp_sec = Vec::new();
    push_uleb32(&mut exp_sec, 1);
    push_wasm_str(&mut exp_sec, "noop");
    exp_sec.push(0x00);
    push_uleb32(&mut exp_sec, num_imports);
    push_section(&mut wasm, 7, &exp_sec);

    // Code section (id=10): `i64.const 0; end`
    let body = vec![0x00, 0x42, 0x00, 0x0b];
    let mut code_sec = Vec::new();
    push_uleb32(&mut code_sec, 1);
    push_uleb32(&mut code_sec, body.len() as u32);
    code_sec.extend_from_slice(&body);
    push_section(&mut wasm, 10, &code_sec);

    wasm
}

// Deterministic SplitMix64 PRNG for reproducible fuzzing without third-party crates.
struct SplitMix64 {
    state: u64,
}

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

    fn gen_range(&mut self, upper: usize) -> usize {
        if upper == 0 {
            0
        } else {
            (self.next_u64() as usize) % upper
        }
    }
}

fn eval_both_pure(src: &str, entry: &str, args: Vec<Value>) -> (Result<Value, EvalError>, Result<Value, WasmTrap>) {
    let core = compile_source(src).expect("Marain source must type-check");
    let wasm_bytes = compile_module_to_wasm(&core).expect("Marain Core IR must compile to Wasm");
    let comp = decode_and_validate_wasm(&wasm_bytes, 64).expect("Emitted Wasm must pass validator");
    assert_eq!(comp.meta.module_code_id, core.module_code_id);

    let mut m2 = BenchRuntime::new(8, 100_000);
    let r2 = m2.eval_pure(&core, entry, args.clone(), EvalBudget::default());

    let mut m3 = WasmRuntime::new(8, 64);
    let r3 = m3.invoke_export(
        &comp,
        1,
        entry,
        &args,
        &HashMap::new(),
        WasmQuotas::default(),
    );
    (r2, r3)
}

#[test]
fn differential_equivalence_m2_vs_m3_wasm_across_core_and_rfc_sec12() {
    // 1. Arithmetic, checked/wrapping intrinsics, records, enums, nested pattern matching, lists, mutual recursion, and affine `iso<Bytes>`:
    let rich_src = r#"
        record Pair {
            left: U64,
            right: String,
        }

        enum Expr {
            Lit(U64),
            Add(U64, U64),
            Tag(Pair),
        }

        rec {
            fn is_even(n: U64) -> {} Bool {
                if n == 0 { true } else { is_odd(n - 1) }
            }

            fn is_odd(n: U64) -> {} Bool {
                if n == 0 { false } else { is_even(n - 1) }
            }
        }

        fn eval_expr(e: Expr) -> {} Result<String, String> {
            match e {
                Lit(n) => {
                    if is_even(n) { Ok("even") } else { Ok("odd") }
                },
                Add(a, b) => {
                    match checked_add_u64(a, b) {
                        Some(sum) => {
                            let w = wrapping_add_u64(sum, 5)
                            if w > 10 { Ok("sum_big") } else { Ok("sum_small") }
                        },
                        None => Err("overflow_handled"),
                    }
                },
                Tag(p) => {
                    let k = p.left
                    let label = p.right
                    Ok(string_concat(label, if k == 7 { ":lucky" } else { ":other" }))
                },
            }
        }

        fn run_suite(seed: U64) -> {} Result<String, String> {
            let buf = iso_new(b"marain-m3")
            let peek_len = bytes_len(iso_read(borrow(buf)))
            let frozen = freeze(move buf)
            let raw = val_get(frozen)
            let dropped_iso = iso_new(b"affine-drop-cleanly")
            drop(move dropped_iso)
            let _unused = bytes_len(raw) + peek_len

            let l0 = list_empty<U64>()
            let l1 = match list_push(l0, seed, 3) { Ok(v) => v, Err(e) => return Err(e) }
            let l2 = match list_push(l1, peek_len, 3) { Ok(v) => v, Err(e) => return Err(e) }
            let quota_hit = match list_push(l2, 99, 2) {
                Err(_q) => 1,
                Ok(_bad) => return Err("list quota missed"),
            }
            let first = match list_get(borrow(l2), 0) { Some(v) => v, None => 0 }
            let second = match list_get(borrow(l2), 1) { Some(v) => v, None => 0 }
            let total = first + second + quota_hit

            let msg1 = match eval_expr(Add(total, 4)) { Ok(s) => s, Err(e) => return Err(e) }
            let msg2 = match eval_expr(Tag(Pair { left: 7, right: msg1 })) { Ok(s) => s, Err(e) => return Err(e) }
            let msg3 = match eval_expr(Lit(total)) { Ok(s) => s, Err(e) => return Err(e) }
            Ok(string_concat(msg2, string_concat("/", msg3)))
        }

        fn trap_overflow(x: U64) -> {} U64 {
            x + 18446744073709551615
        }

        fn trap_div_zero(x: U64, y: U64) -> {} U64 {
            x / y
        }
    "#;

    let (m2_ok, m3_ok) = eval_both_pure(rich_src, "run_suite", vec![Value::Int(10)]);
    assert_eq!(m2_ok.expect("M2 ok"), m3_ok.expect("M3 ok"));

    let (m2_ovf, m3_ovf) = eval_both_pure(rich_src, "trap_overflow", vec![Value::Int(5)]);
    assert_eq!(m2_ovf, Err(EvalError::Trap(TrapKind::IntegerOverflow)));
    assert_eq!(m3_ovf, Err(WasmTrap::IntegerOverflow));

    let (m2_div, m3_div) = eval_both_pure(
        rich_src,
        "trap_div_zero",
        vec![Value::Int(42), Value::Int(0)],
    );
    assert_eq!(m2_div, Err(EvalError::Trap(TrapKind::DivisionByZero)));
    assert_eq!(m3_div, Err(WasmTrap::DivisionByZero));

    // 2. Capabilities (`Cap<Log>`) passed explicitly across M2 vs M3 ABI:
    let cap_src = r#"
        effect Log { fn write(msg: String) -> Result<Unit, String> }
        fn audit_twice(cap: Cap<Log>, msg: String) -> {} Result<Unit, String> {
            match cap_invoke(borrow(cap), "Log", msg) {
                Err(e) => Err(e),
                Ok(_b1) => match cap_invoke(borrow(cap), "Log", string_concat(msg, ":done")) {
                    Err(e) => Err(e),
                    Ok(_b2) => Ok(()),
                },
            }
        }
    "#;
    let cap_core = compile_source(cap_src).unwrap();
    let cap_wasm = compile_module_to_wasm(&cap_core).unwrap();
    let cap_comp = decode_and_validate_wasm(&cap_wasm, 64).unwrap();

    let policy = CapPolicy {
        log_prefix: Some("[cap] ".to_string()),
        max_message_bytes: 64,
        max_calls: 3,
        canned_net_response: None,
    };
    let mut m2_rt = BenchRuntime::new(4, 50_000);
    let c2 = m2_rt.cap_table.grant(1, "Log", policy.clone()).unwrap();
    let mut m3_rt = WasmRuntime::new(4, 16);
    let c3 = m3_rt.cap_table.grant(1, "Log", policy).unwrap();

    let v2_first = m2_rt
        .eval_pure(
            &cap_core,
            "audit_twice",
            vec![Value::Cap(c2), Value::String("boot".to_string())],
            EvalBudget::default(),
        )
        .unwrap();
    let v3_first = m3_rt
        .invoke_export(
            &cap_comp,
            1,
            "audit_twice",
            &[Value::Cap(c3), Value::String("boot".to_string())],
            &HashMap::new(),
            WasmQuotas::default(),
        )
        .unwrap();
    assert_eq!(v2_first, v3_first);
    assert_eq!(m2_rt.log_sink, m3_rt.log_sink);

    // Second invocation consumes call #3 and hits `QuotaExceeded` on call #4 identically!
    let v2_second = m2_rt
        .eval_pure(
            &cap_core,
            "audit_twice",
            vec![Value::Cap(c2), Value::String("next".to_string())],
            EvalBudget::default(),
        )
        .unwrap();
    let v3_second = m3_rt
        .invoke_export(
            &cap_comp,
            1,
            "audit_twice",
            &[Value::Cap(c3), Value::String("next".to_string())],
            &HashMap::new(),
            WasmQuotas::default(),
        )
        .unwrap();
    assert_eq!(v2_second, v3_second);
    assert_eq!(m2_rt.log_sink, m3_rt.log_sink);

    // 3. Full RFC 001 §12 example (`examples/rfc001_sec12.mrn`) differential equivalence across M2 and M3!
    let sec12_src =
        fs::read_to_string(crate_root().join("examples/rfc001_sec12.mrn")).expect("read sec12");
    let sec12_core = compile_source(&sec12_src).expect("check sec12");
    let sec12_wasm = compile_module_to_wasm(&sec12_core).expect("compile sec12 to wasm");
    let sec12_comp = decode_and_validate_wasm(&sec12_wasm, 64).expect("validate sec12 wasm");
    assert_eq!(
        sec12_comp.meta.required_needs,
        vec!["Log".to_string(), "Net".to_string()]
    );

    // 3a. Missing supervisor effect bindings refused before running Wasm (`required_needs` grant zero rights!):
    let mut m2_ungranted = BenchRuntime::new(4, 50_000);
    let r2_ungranted = m2_ungranted.launch(
        &sec12_core,
        &LaunchPlan {
            actor_id: 7,
            entry_fn: "agent".to_string(),
            manifest: None,
            bindings: HashMap::new(),
            budget: EvalBudget::default(),
        },
    );
    let mut m3_ungranted = WasmRuntime::new(4, 16);
    let r3_ungranted = m3_ungranted.invoke_export(
        &sec12_comp,
        7,
        "agent",
        &[],
        &HashMap::new(),
        WasmQuotas::default(),
    );
    assert_eq!(
        r2_ungranted,
        Err(LaunchError::MissingEffectBinding {
            effect: "Log".to_string()
        })
    );
    assert_eq!(
        r3_ungranted,
        Err(WasmTrap::MissingEffectBinding("Log".to_string()))
    );

    // 3b. Variant 1: `Log` granted + `Net` bound to pure handler `DenyNet` -> `Err(Network(Denied))`, 1 log entry:
    {
        let mut m2 = BenchRuntime::new(8, 50_000);
        let l2 = m2
            .cap_table
            .grant(
                7,
                "Log",
                CapPolicy {
                    log_prefix: Some("[agent] ".to_string()),
                    max_message_bytes: 128,
                    max_calls: 8,
                    canned_net_response: None,
                },
            )
            .unwrap();
        let mut b2 = HashMap::new();
        b2.insert(
            "Log".to_string(),
            EffectBinding::HostLogAdapter {
                cap: l2,
                error_enum: "LogError".to_string(),
            },
        );
        b2.insert(
            "Net".to_string(),
            EffectBinding::PureHandler {
                handler_name: "DenyNet".to_string(),
            },
        );
        let res2 = m2
            .launch(
                &sec12_core,
                &LaunchPlan {
                    actor_id: 7,
                    entry_fn: "agent".to_string(),
                    manifest: None,
                    bindings: b2,
                    budget: EvalBudget::default(),
                },
            )
            .unwrap()
            .unwrap();

        let mut m3 = WasmRuntime::new(8, 32);
        let l3 = m3
            .cap_table
            .grant(
                7,
                "Log",
                CapPolicy {
                    log_prefix: Some("[agent] ".to_string()),
                    max_message_bytes: 128,
                    max_calls: 8,
                    canned_net_response: None,
                },
            )
            .unwrap();
        let mut b3 = HashMap::new();
        b3.insert(
            "Log".to_string(),
            EffectBinding::HostLogAdapter {
                cap: l3,
                error_enum: "LogError".to_string(),
            },
        );
        b3.insert(
            "Net".to_string(),
            EffectBinding::PureHandler {
                handler_name: "DenyNet".to_string(),
            },
        );
        let res3 = m3
            .invoke_export(&sec12_comp, 7, "agent", &[], &b3, WasmQuotas::default())
            .unwrap();

        assert_eq!(res2, res3);
        assert_eq!(m2.log_sink, m3.log_sink);
        assert_eq!(
            m3.log_sink,
            vec![
                "[agent] started".to_string(),
                "[agent] network denied by policy".to_string()
            ]
        );
    }

    // 3c. Variant 2: Both `Log` and `Net` granted -> `Ok(())`, `[agent] started`, `[agent] fetched`:
    {
        let mut m2 = BenchRuntime::new(8, 50_000);
        let l2 = m2
            .cap_table
            .grant(
                7,
                "Log",
                CapPolicy {
                    log_prefix: Some("[agent] ".to_string()),
                    max_message_bytes: 128,
                    max_calls: 8,
                    canned_net_response: None,
                },
            )
            .unwrap();
        let n2 = m2
            .cap_table
            .grant(
                7,
                "Net",
                CapPolicy {
                    log_prefix: None,
                    max_message_bytes: 128,
                    max_calls: 4,
                    canned_net_response: Some(b"ok-body".to_vec()),
                },
            )
            .unwrap();
        let mut b2 = HashMap::new();
        b2.insert(
            "Log".to_string(),
            EffectBinding::HostLogAdapter {
                cap: l2,
                error_enum: "LogError".to_string(),
            },
        );
        b2.insert(
            "Net".to_string(),
            EffectBinding::HostNetAdapter {
                cap: n2,
                error_enum: "NetError".to_string(),
            },
        );
        let res2 = m2
            .launch(
                &sec12_core,
                &LaunchPlan {
                    actor_id: 7,
                    entry_fn: "agent".to_string(),
                    manifest: None,
                    bindings: b2,
                    budget: EvalBudget::default(),
                },
            )
            .unwrap()
            .unwrap();

        let mut m3 = WasmRuntime::new(8, 32);
        let l3 = m3
            .cap_table
            .grant(
                7,
                "Log",
                CapPolicy {
                    log_prefix: Some("[agent] ".to_string()),
                    max_message_bytes: 128,
                    max_calls: 8,
                    canned_net_response: None,
                },
            )
            .unwrap();
        let n3 = m3
            .cap_table
            .grant(
                7,
                "Net",
                CapPolicy {
                    log_prefix: None,
                    max_message_bytes: 128,
                    max_calls: 4,
                    canned_net_response: Some(b"ok-body".to_vec()),
                },
            )
            .unwrap();
        let mut b3 = HashMap::new();
        b3.insert(
            "Log".to_string(),
            EffectBinding::HostLogAdapter {
                cap: l3,
                error_enum: "LogError".to_string(),
            },
        );
        b3.insert(
            "Net".to_string(),
            EffectBinding::HostNetAdapter {
                cap: n3,
                error_enum: "NetError".to_string(),
            },
        );
        let res3 = m3
            .invoke_export(&sec12_comp, 7, "agent", &[], &b3, WasmQuotas::default())
            .unwrap();

        assert_eq!(res2, make_result_ok(Value::Unit));
        assert_eq!(res2, res3);
        assert_eq!(m2.log_sink, m3.log_sink);
        assert_eq!(m2.net_requests, m3.net_requests);
    }

    // 3d. Variant 3: Inline `agent_with_denied_net` (`{Log}` only; `Net` discharged inside guest Wasm via `push_handler`/`pop_handler`):
    {
        let mut m2 = BenchRuntime::new(8, 50_000);
        let l2 = m2
            .cap_table
            .grant(
                7,
                "Log",
                CapPolicy {
                    log_prefix: Some("[inline] ".to_string()),
                    max_message_bytes: 128,
                    max_calls: 8,
                    canned_net_response: None,
                },
            )
            .unwrap();
        let mut b2 = HashMap::new();
        b2.insert(
            "Log".to_string(),
            EffectBinding::HostLogAdapter {
                cap: l2,
                error_enum: "LogError".to_string(),
            },
        );
        let res2 = m2
            .launch(
                &sec12_core,
                &LaunchPlan {
                    actor_id: 7,
                    entry_fn: "agent_with_denied_net".to_string(),
                    manifest: None,
                    bindings: b2,
                    budget: EvalBudget::default(),
                },
            )
            .unwrap()
            .unwrap();

        let mut m3 = WasmRuntime::new(8, 32);
        let l3 = m3
            .cap_table
            .grant(
                7,
                "Log",
                CapPolicy {
                    log_prefix: Some("[inline] ".to_string()),
                    max_message_bytes: 128,
                    max_calls: 8,
                    canned_net_response: None,
                },
            )
            .unwrap();
        let mut b3 = HashMap::new();
        b3.insert(
            "Log".to_string(),
            EffectBinding::HostLogAdapter {
                cap: l3,
                error_enum: "LogError".to_string(),
            },
        );
        let res3 = m3
            .invoke_export(
                &sec12_comp,
                7,
                "agent_with_denied_net",
                &[],
                &b3,
                WasmQuotas::default(),
            )
            .unwrap();

        assert_eq!(res2, res3);
        assert_eq!(m2.log_sink, m3.log_sink);
        assert_eq!(
            m3.log_sink,
            vec![
                "[inline] started".to_string(),
                "[inline] network denied by policy".to_string()
            ]
        );
    }
}

#[test]
fn cli_compile_wasm_emits_valid_component_binary() {
    let exe = env!("CARGO_BIN_EXE_marain");
    let src_path = crate_root().join("examples/rfc001_sec12.mrn");
    let out_wasm = std::env::temp_dir().join(format!("marain_m3_sec12_{}.wasm", std::process::id()));
    let _ = fs::remove_file(&out_wasm);

    let output = Command::new(exe)
        .arg("compile-wasm")
        .arg(&src_path)
        .arg("-o")
        .arg(&out_wasm)
        .output()
        .expect("run marain compile-wasm");
    assert!(
        output.status.success(),
        "compile-wasm failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(stdout.contains("mind.wasm.component v1.0, IDL v0.2"));
    assert!(stdout.contains(HOST_BENCH_DISCLAIMER));

    let bytes = fs::read(&out_wasm).expect("read emitted .wasm");
    let _ = fs::remove_file(&out_wasm);
    assert_eq!(&bytes[0..4], WASM_MAGIC);
    assert_eq!(&bytes[4..8], &WASM_VERSION);
    let decoded = decode_and_validate_wasm(&bytes, 64).expect("valid emitted component");
    assert_eq!(
        decoded.meta.required_needs,
        vec!["Log".to_string(), "Net".to_string()]
    );
}

#[test]
fn wasm_validator_rejects_wasi_unknown_imports_and_bad_abi_versions() {
    let good_meta = minimal_meta(
        COMPONENT_ABI_MAJOR,
        COMPONENT_ABI_MINOR,
        MIND_IDL_MAJOR,
        MIND_IDL_MINOR,
    );

    // Baseline sanity check: clean minimal crafted binary passes validation (and fails if profile max_allowed_pages < 4).
    let clean = craft_test_wasm(Some(&good_meta), None, true);
    assert!(decode_and_validate_wasm(&clean, 64).is_ok());
    assert_eq!(
        decode_and_validate_wasm(&clean, 2),
        Err(WasmError::MemoryLimitTooLarge {
            max_pages: 4,
            limit: 2
        })
    );

    // 1. Implicit WASI imports MUST be rejected at validation time (RFC 001 §11, §16):
    for (wasi_mod, wasi_fn) in [
        ("wasi_snapshot_preview1", "fd_write"),
        ("wasi:cli/environment@0.2.0", "get-environment"),
        ("WASI_UNSTABLE", "proc_exit"),
        ("mind:host@1.0", "wasi_ambient_clock"),
    ] {
        let bad = craft_test_wasm(Some(&good_meta), Some((wasi_mod, wasi_fn)), true);
        assert_eq!(
            decode_and_validate_wasm(&bad, 64),
            Err(WasmError::ProhibitedWasiImport {
                module: wasi_mod.to_string(),
                name: wasi_fn.to_string(),
            })
        );
    }

    // 2. Unknown / unauthorized host imports MUST be rejected:
    for (imp_mod, imp_fn) in [
        ("env", "syscall"),
        ("mind:host@1.0", "raw_phys_mem_map"),
        ("mind:fs@1.0", "open_ambient"),
    ] {
        let bad = craft_test_wasm(Some(&good_meta), Some((imp_mod, imp_fn)), true);
        assert_eq!(
            decode_and_validate_wasm(&bad, 64),
            Err(WasmError::UnknownOrUnauthorizedImport {
                module: imp_mod.to_string(),
                name: imp_fn.to_string(),
            })
        );
    }

    // 3. Missing `mind.component` custom section MUST be rejected:
    let no_meta = craft_test_wasm(None, None, true);
    assert_eq!(
        decode_and_validate_wasm(&no_meta, 64),
        Err(WasmError::MissingComponentMetadata)
    );

    // 4. Unsupported `mind.wasm.component` ABI version refused explicitly (`MC-12.4`):
    let bad_abi = minimal_meta(2, 0, MIND_IDL_MAJOR, MIND_IDL_MINOR);
    let wasm_bad_abi = craft_test_wasm(Some(&bad_abi), None, true);
    assert_eq!(
        decode_and_validate_wasm(&wasm_bad_abi, 64),
        Err(WasmError::UnsupportedComponentAbiVersion { major: 2, minor: 0 })
    );

    // 5. Unsupported MIND IDL version refused explicitly (`MC-12.4`):
    let bad_idl = minimal_meta(COMPONENT_ABI_MAJOR, COMPONENT_ABI_MINOR, 0, 9);
    let wasm_bad_idl = craft_test_wasm(Some(&bad_idl), None, true);
    assert_eq!(
        decode_and_validate_wasm(&wasm_bad_idl, 64),
        Err(WasmError::UnsupportedIdlVersion { major: 0, minor: 9 })
    );

    // 6. Unbounded linear memory refused at validation time:
    let unbounded = craft_test_wasm(Some(&good_meta), None, false);
    assert_eq!(
        decode_and_validate_wasm(&unbounded, 64),
        Err(WasmError::UnboundedMemory)
    );
}

#[test]
fn wasm_handle_security_and_resource_quota_exhaustion() {
    // Program testing capabilities, affine `iso<Bytes>`, CPU fuel loops, memory growth, and call-stack depth:
    let src = r#"
        effect Log { fn write(msg: String) -> Result<Unit, String> }

        fn use_cap(c: Cap<Log>) -> {} Result<Unit, String> {
            match cap_invoke(borrow(c), "Log", "probe") {
                Ok(_b) => Ok(()),
                Err(e) => Err(e),
            }
        }

        fn bounce_cap(c: Cap<Log>) -> {} Cap<Log> {
            move c
        }

        fn read_secret(box_h: iso<Bytes>) -> {} U64 {
            let b = iso_into(move box_h)
            bytes_len(b)
        }

        rec {
            fn spin_forever(n: U64) -> {} U64 {
                spin_forever(wrapping_add_u64(n, 1))
            }

            fn grow_memory_forever(s: String) -> {} U64 {
                let bigger = string_concat(s, s)
                grow_memory_forever(bigger)
            }

            fn deep_non_tail(n: U64) -> {} U64 {
                if n == 0 {
                    0
                } else {
                    wrapping_add_u64(1, deep_non_tail(n - 1))
                }
            }
        }
    "#;
    let core = compile_source(src).unwrap();
    let wasm_bytes = compile_module_to_wasm(&core).unwrap();
    let comp = decode_and_validate_wasm(&wasm_bytes, 64).unwrap();

    let mut rt = WasmRuntime::new(8, 16);
    let log_cap = rt
        .cap_table
        .grant(
            1,
            "Log",
            CapPolicy {
                log_prefix: Some("[sec] ".to_string()),
                max_message_bytes: 64,
                max_calls: 8,
                canned_net_response: None,
            },
        )
        .unwrap();
    let net_cap = rt
        .cap_table
        .grant(1, "Net", CapPolicy::default())
        .unwrap();

    // 1. Valid capability succeeds:
    assert_eq!(
        rt.invoke_export(
            &comp,
            1,
            "use_cap",
            &[Value::Cap(log_cap)],
            &HashMap::new(),
            WasmQuotas::default()
        ),
        Ok(make_result_ok(Value::Unit))
    );

    // 2. Forged capability handle (unallocated slot 6 or out-of-range slot 999) traps with `ForgedHandle`:
    let forged = CapHandle {
        slot: 6,
        generation: 1,
    };
    assert_eq!(
        rt.invoke_export(
            &comp,
            1,
            "use_cap",
            &[Value::Cap(forged)],
            &HashMap::new(),
            WasmQuotas::default()
        ),
        Err(WasmTrap::ForgedHandle)
    );

    // 3. Corrupted handle kind (`Cap<Net>` passed to `Cap<Log>` operation) traps with `KindMismatch`:
    assert_eq!(
        rt.invoke_export(
            &comp,
            1,
            "use_cap",
            &[Value::Cap(net_cap)],
            &HashMap::new(),
            WasmQuotas::default()
        ),
        Err(WasmTrap::KindMismatch)
    );

    // 4. Wrong actor owner (`actor_id = 2` attempting to use actor 1's `log_cap`) traps with `WrongOwner`:
    assert_eq!(
        rt.invoke_export(
            &comp,
            2,
            "use_cap",
            &[Value::Cap(log_cap)],
            &HashMap::new(),
            WasmQuotas::default()
        ),
        Err(WasmTrap::WrongOwner)
    );

    // 5. Revoked capability between bind/grant and call:
    //    - In-contract `cap_invoke` refuses cleanly with `Ok(Err("Revoked"))` (matching M2 & RFC 001 §12);
    //    - Crossing the component ABI return boundary with a revoked handle traps with `WasmTrap::RevokedCapability`!
    let stale_before_revoke = log_cap;
    rt.cap_table.revoke(log_cap).unwrap();
    assert_eq!(
        rt.invoke_export(
            &comp,
            1,
            "use_cap",
            &[Value::Cap(stale_before_revoke)],
            &HashMap::new(),
            WasmQuotas::default()
        ),
        Ok(make_result_err(Value::String("Revoked".to_string())))
    );
    assert_eq!(
        rt.invoke_export(
            &comp,
            1,
            "bounce_cap",
            &[Value::Cap(stale_before_revoke)],
            &HashMap::new(),
            WasmQuotas::default()
        ),
        Err(WasmTrap::RevokedCapability)
    );

    // Releasing & re-allocating the slot bumps generation; old `stale_before_revoke` handle now traps with `StaleGeneration`!
    rt.cap_table.release_slot(log_cap).unwrap();
    let reused = rt.cap_table.grant(1, "Log", CapPolicy::default()).unwrap();
    assert_eq!(reused.slot, stale_before_revoke.slot);
    assert_ne!(reused.generation, stale_before_revoke.generation);
    assert_eq!(
        rt.invoke_export(
            &comp,
            1,
            "use_cap",
            &[Value::Cap(stale_before_revoke)],
            &HashMap::new(),
            WasmQuotas::default()
        ),
        Err(WasmTrap::StaleGeneration)
    );

    // 6. HostResourceTable (`iso<T>` vs `Linear`) generation & kind defense-in-depth:
    let raw_iso = rt
        .resources
        .alloc(1, HostResourceKind::Iso, Value::Bytes(b"top-secret".to_vec()))
        .unwrap();
    assert_eq!(
        rt.resources.peek(raw_iso, 1, HostResourceKind::Linear),
        Err(WasmTrap::KindMismatch)
    );
    assert_eq!(
        rt.resources.peek(raw_iso, 2, HostResourceKind::Iso),
        Err(WasmTrap::WrongOwner)
    );
    let _consumed = rt
        .resources
        .consume(raw_iso, 1, HostResourceKind::Iso)
        .unwrap();
    // Immediate reuse after consume without reallocation -> `UseAfterMove`!
    assert_eq!(
        rt.resources.consume(raw_iso, 1, HostResourceKind::Iso),
        Err(WasmTrap::UseAfterMove)
    );
    // ABA reallocation of the same slot -> old handle rejected with `StaleGeneration`!
    let _aba_new = rt
        .resources
        .alloc(1, HostResourceKind::Iso, Value::Bytes(b"new-occupant".to_vec()))
        .unwrap();
    assert_eq!(
        rt.resources.peek(raw_iso, 1, HostResourceKind::Iso),
        Err(WasmTrap::StaleGeneration)
    );

    // 7. Hard CPU `fuel` quota traps infinite loop deterministically (`WasmTrap::OutOfFuel`):
    assert_eq!(
        rt.invoke_export(
            &comp,
            1,
            "spin_forever",
            &[Value::Int(0)],
            &HashMap::new(),
            WasmQuotas {
                fuel: 2_500,
                max_memory_pages: 4,
                max_heap_bytes: 256 * 1024,
                max_call_depth: 50_000,
                abi_limits: AbiLimits::default(),
            }
        ),
        Err(WasmTrap::OutOfFuel)
    );

    // 8. Hard linear-memory page quota (`max_memory_pages: 1` = 64 KiB) traps runaway string doubling (`WasmTrap::OutOfMemory`):
    assert_eq!(
        rt.invoke_export(
            &comp,
            1,
            "grow_memory_forever",
            &[Value::String("0123456789abcdef".to_string())],
            &HashMap::new(),
            WasmQuotas {
                fuel: 5_000_000,
                max_memory_pages: 1,
                max_heap_bytes: 65_536,
                max_call_depth: 256,
                abi_limits: AbiLimits::default(),
            }
        ),
        Err(WasmTrap::OutOfMemory)
    );

    // 9. Hard call-frame depth quota (`max_call_depth: 16`) traps deep recursion (`WasmTrap::StackOverflow`):
    assert_eq!(
        rt.invoke_export(
            &comp,
            1,
            "deep_non_tail",
            &[Value::Int(64)],
            &HashMap::new(),
            WasmQuotas {
                fuel: 200_000,
                max_memory_pages: 4,
                max_heap_bytes: 256 * 1024,
                max_call_depth: 16,
                abi_limits: AbiLimits::default(),
            }
        ),
        Err(WasmTrap::StackOverflow)
    );
}

#[test]
fn fuzz_wasm_decoder_and_abi_lift_lower_10000_mutations() {
    let mut rng = SplitMix64::new(0x4d41_5241_494e_4d33);

    // -------------------------------------------------------------------------
    // Part A: Explicit adversarial canonical ABI boundary vectors (RFC 001 §15.1)
    // -------------------------------------------------------------------------
    let limits = AbiLimits {
        max_total_bytes: 4096,
        max_string_bytes: 256,
        max_list_len: 32,
        max_nesting_depth: 8,
        max_handles: 4,
    };
    let mut caps = CapTable::new(8);
    let live_log_cap = caps.grant(1, "Log", CapPolicy::default()).unwrap();
    let revoked_cap = caps.grant(1, "Net", CapPolicy::default()).unwrap();
    caps.revoke(revoked_cap).unwrap();

    let mut resources = HostResourceTable::new(8);
    let raw_iso = resources
        .alloc(1, HostResourceKind::Iso, Value::Bytes(b"payload".to_vec()))
        .unwrap();
    let iso_slot = (raw_iso & 0xffff_ffff) as u32;
    let iso_gen = (raw_iso >> 32) as u32;

    // A1. Round-trip valid composite value with record, variant, list, and string, plus typed capability:
    let mut rec_fields = BTreeMap::new();
    rec_fields.insert("tag".to_string(), Value::String("audit".to_string()));
    rec_fields.insert(
        "items".to_string(),
        Value::List(vec![Value::Int(1), Value::Int(2)]),
    );
    let valid_val = make_result_ok(Value::Record {
        name: "Envelope".to_string(),
        fields: rec_fields,
    });
    let valid_wire = lower_value_to_abi(&valid_val, 1, &mut resources, &limits).expect("lower ok");
    let lifted =
        lift_value_from_abi(&valid_wire, None, 1, &mut caps, &resources, &limits).expect("lift ok");
    assert_eq!(lifted, valid_val);

    let cap_wire =
        lower_value_to_abi(&Value::Cap(live_log_cap), 1, &mut resources, &limits).expect("lower cap");
    // Untyped lift of a capability (`expected_ty = None`) MUST be rejected so capabilities cannot slip across untyped schemas:
    assert!(matches!(
        lift_value_from_abi(&cap_wire, None, 1, &mut caps, &resources, &limits),
        Err(AbiError::KindMismatch { .. })
    ));
    let lifted_cap = lift_value_from_abi(
        &cap_wire,
        Some(&CoreType::Cap("Log".to_string())),
        1,
        &mut caps,
        &resources,
        &limits,
    )
    .expect("typed cap lift");
    assert_eq!(lifted_cap, Value::Cap(live_log_cap));

    // A2. Oversized `u32::MAX` string/bytes/list length headers rejected BEFORE allocating memory!
    let mut huge_str = vec![0x04];
    huge_str.extend_from_slice(&u32::MAX.to_le_bytes());
    assert!(matches!(
        lift_value_from_abi(&huge_str, None, 1, &mut caps, &resources, &limits),
        Err(AbiError::LengthExceedsLimit { .. })
    ));

    let mut huge_bytes = vec![0x05];
    huge_bytes.extend_from_slice(&u32::MAX.to_le_bytes());
    assert!(matches!(
        lift_value_from_abi(&huge_bytes, None, 1, &mut caps, &resources, &limits),
        Err(AbiError::LengthExceedsLimit { .. })
    ));

    let mut huge_list = vec![0x06];
    huge_list.extend_from_slice(&u32::MAX.to_le_bytes());
    assert!(matches!(
        lift_value_from_abi(&huge_list, None, 1, &mut caps, &resources, &limits),
        Err(AbiError::LengthExceedsLimit { .. })
    ));

    // A3. Deep nesting exceeding `max_nesting_depth = 8` rejected cleanly without stack overflow:
    let mut deep_wire = Vec::new();
    for _ in 0..20 {
        deep_wire.push(0x06); // List of length 1
        deep_wire.extend_from_slice(&1u32.to_le_bytes());
    }
    deep_wire.push(0x01); // Unit at bottom
    assert_eq!(
        lift_value_from_abi(&deep_wire, None, 1, &mut caps, &resources, &limits),
        Err(AbiError::NestingDepthExceeded { depth: 9, max: 8 })
    );

    // A4. Invalid UTF-8 sequences (lone continuation, 0xff, overlong encoding, UTF-16 surrogate):
    for bad_utf8 in [
        &[0xff, 0xfe][..],
        &[0x80][..],
        &[0xc0, 0xaf][..],
        &[0xed, 0xa0, 0x80][..],
    ] {
        let mut wire = vec![0x04];
        wire.extend_from_slice(&(bad_utf8.len() as u32).to_le_bytes());
        wire.extend_from_slice(bad_utf8);
        assert_eq!(
            lift_value_from_abi(&wire, None, 1, &mut caps, &resources, &limits),
            Err(AbiError::InvalidUtf8)
        );
    }

    // A5. Non-canonical Bool byte (`2`), integer range overflow (`U8` receiving `256`), and authority inside `val<T>`:
    assert_eq!(
        lift_value_from_abi(&[0x02, 0x02], None, 1, &mut caps, &resources, &limits),
        Err(AbiError::MalformedBool(2))
    );
    let mut u8_ovf = vec![0x03];
    u8_ovf.extend_from_slice(&256u64.to_le_bytes());
    assert_eq!(
        lift_value_from_abi(
            &u8_ovf,
            Some(&CoreType::U8),
            1,
            &mut caps,
            &resources,
            &limits
        ),
        Err(AbiError::IntOutOfRange)
    );
    let mut smuggled_cap = vec![0x0B, 0x0A]; // Val(Cap(...))
    smuggled_cap.extend_from_slice(&live_log_cap.slot.to_le_bytes());
    smuggled_cap.extend_from_slice(&live_log_cap.generation.to_le_bytes());
    assert_eq!(
        lift_value_from_abi(&smuggled_cap, None, 1, &mut caps, &resources, &limits),
        Err(AbiError::AuthorityInsideVal)
    );

    // A6. Handle kind/owner/generation/revocation checks at the lift boundary:
    let mut bad_gen_cap = vec![0x0A];
    bad_gen_cap.extend_from_slice(&live_log_cap.slot.to_le_bytes());
    bad_gen_cap.extend_from_slice(&(live_log_cap.generation + 99).to_le_bytes());
    assert_eq!(
        lift_value_from_abi(
            &bad_gen_cap,
            Some(&CoreType::Cap("Log".to_string())),
            1,
            &mut caps,
            &resources,
            &limits
        ),
        Err(AbiError::GenerationMismatch)
    );

    let mut revoked_wire = vec![0x0A];
    revoked_wire.extend_from_slice(&revoked_cap.slot.to_le_bytes());
    revoked_wire.extend_from_slice(&revoked_cap.generation.to_le_bytes());
    assert_eq!(
        lift_value_from_abi(
            &revoked_wire,
            Some(&CoreType::Cap("Net".to_string())),
            1,
            &mut caps,
            &resources,
            &limits
        ),
        Err(AbiError::RevokedHandle)
    );

    let mut cap_kind_mismatch = vec![0x0A];
    cap_kind_mismatch.extend_from_slice(&live_log_cap.slot.to_le_bytes());
    cap_kind_mismatch.extend_from_slice(&live_log_cap.generation.to_le_bytes());
    assert!(matches!(
        lift_value_from_abi(
            &cap_kind_mismatch,
            Some(&CoreType::Cap("Net".to_string())),
            1,
            &mut caps,
            &resources,
            &limits
        ),
        Err(AbiError::KindMismatch { .. })
    ));

    let mut iso_wire = vec![0x09];
    iso_wire.extend_from_slice(&iso_slot.to_le_bytes());
    iso_wire.extend_from_slice(&iso_gen.to_le_bytes());
    assert_eq!(
        lift_value_from_abi(
            &iso_wire,
            Some(&CoreType::Iso(Box::new(CoreType::Bytes))),
            1,
            &mut caps,
            &resources,
            &limits
        ),
        Ok(Value::Iso {
            id: iso_slot,
            generation: iso_gen
        })
    );
    assert_eq!(
        lift_value_from_abi(
            &iso_wire,
            Some(&CoreType::Iso(Box::new(CoreType::Bytes))),
            2, // wrong actor!
            &mut caps,
            &resources,
            &limits
        ),
        Err(AbiError::WrongOwner)
    );
    let _ = pack_handle(iso_slot, iso_gen);

    // -------------------------------------------------------------------------
    // Part B: 6,000 Deterministic PRNG Fuzz Mutations on ABI `lift_value_from_abi`
    // -------------------------------------------------------------------------
    let mut abi_mutations = 0usize;
    let mut abi_rejected = 0usize;
    for iter in 0..6_000 {
        let mut mutated = if iter % 5 == 0 {
            let len = rng.gen_range(96);
            (0..len).map(|_| (rng.next_u64() & 0xff) as u8).collect::<Vec<u8>>()
        } else {
            valid_wire.clone()
        };

        let ops = 1 + rng.gen_range(4);
        for _ in 0..ops {
            if mutated.is_empty() {
                mutated.push((rng.next_u64() & 0xff) as u8);
                continue;
            }
            match rng.gen_range(5) {
                0 => {
                    // Bit flip
                    let idx = rng.gen_range(mutated.len());
                    let bit = 1u8 << (rng.gen_range(8) as u8);
                    mutated[idx] ^= bit;
                }
                1 => {
                    // Byte overwrite (including 0xff / 0x80 / 0x00 extremes)
                    let idx = rng.gen_range(mutated.len());
                    mutated[idx] = match rng.gen_range(4) {
                        0 => 0xff,
                        1 => 0x80,
                        2 => 0x00,
                        _ => (rng.next_u64() & 0xff) as u8,
                    };
                }
                2 => {
                    // Truncation
                    let new_len = rng.gen_range(mutated.len());
                    mutated.truncate(new_len);
                }
                3 => {
                    // Inflate a 4-byte length slice to 0x7fff_ffff
                    let idx = rng.gen_range(mutated.len());
                    for (off, b) in 0x7fff_ffffu32.to_le_bytes().iter().enumerate() {
                        if idx + off < mutated.len() {
                            mutated[idx + off] = *b;
                        }
                    }
                }
                _ => {
                    // Splice trailing or middle garbage byte
                    let idx = rng.gen_range(mutated.len() + 1);
                    mutated.insert(idx, (rng.next_u64() & 0xff) as u8);
                }
            }
        }

        let expected = match iter % 4 {
            0 => None,
            1 => Some(CoreType::U8),
            2 => Some(CoreType::String),
            _ => Some(CoreType::Cap("Log".to_string())),
        };
        if lift_value_from_abi(&mutated, expected.as_ref(), 1, &mut caps, &resources, &limits)
            .is_err()
        {
            abi_rejected += 1;
        }
        abi_mutations += 1;
    }

    // -------------------------------------------------------------------------
    // Part C: 6,000 Deterministic PRNG Fuzz Mutations on Wasm Binary Decoder & Metered Executor
    // -------------------------------------------------------------------------
    let seed_src =
        fs::read_to_string(crate_root().join("examples/rfc001_sec12.mrn")).expect("read sec12");
    let seed_wasm =
        compile_module_to_wasm(&compile_source(&seed_src).unwrap()).expect("compile seed wasm");

    let mut wasm_mutations = 0usize;
    let mut wasm_rejected = 0usize;
    for iter in 0..6_000 {
        let mut mutated = if iter % 6 == 0 {
            let len = rng.gen_range(128);
            (0..len).map(|_| (rng.next_u64() & 0xff) as u8).collect::<Vec<u8>>()
        } else {
            seed_wasm.clone()
        };

        let ops = 1 + rng.gen_range(5);
        for _ in 0..ops {
            if mutated.is_empty() {
                mutated.push((rng.next_u64() & 0xff) as u8);
                continue;
            }
            match rng.gen_range(5) {
                0 => {
                    let idx = rng.gen_range(mutated.len());
                    mutated[idx] ^= 1u8 << (rng.gen_range(8) as u8);
                }
                1 => {
                    let idx = rng.gen_range(mutated.len());
                    mutated[idx] = (rng.next_u64() & 0xff) as u8;
                }
                2 => {
                    let new_len = rng.gen_range(mutated.len());
                    mutated.truncate(new_len);
                }
                3 => {
                    // Inject overlong/malformed LEB128 chain `0x80 * 6`
                    let idx = rng.gen_range(mutated.len());
                    for off in 0..6 {
                        if idx + off < mutated.len() {
                            mutated[idx + off] = 0x80;
                        }
                    }
                }
                _ => {
                    let idx = rng.gen_range(mutated.len() + 1);
                    mutated.insert(idx, (rng.next_u64() & 0xff) as u8);
                }
            }
        }

        match decode_and_validate_wasm(&mutated, 64) {
            Err(_) => {
                wasm_rejected += 1;
            }
            Ok(valid_comp) => {
                // Any mutated binary that still passes structural validation MUST execute safely
                // inside tight sandboxed quotas without host panic or unbounded allocation!
                let mut sandbox = WasmRuntime::new(4, 8);
                let _ = sandbox.invoke_export(
                    &valid_comp,
                    1,
                    "agent_with_denied_net",
                    &[],
                    &HashMap::new(),
                    WasmQuotas {
                        fuel: 500,
                        max_memory_pages: 2,
                        max_heap_bytes: 65_536,
                        max_call_depth: 16,
                        abi_limits: limits.clone(),
                    },
                );
            }
        }
        wasm_mutations += 1;
    }

    assert_eq!(abi_mutations + wasm_mutations, 12_000);
    assert!(abi_rejected > 5_000, "ABI fuzzer must reject malformed inputs");
    assert!(wasm_rejected > 5_000, "Wasm fuzzer must reject malformed binaries");
}
