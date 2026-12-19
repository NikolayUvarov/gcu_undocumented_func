// M6 host artifact sync & equivalence tests (`404-MRN-0011`):
// verifies that `mrnpilot/marain_src/{orchestrator,supervisor}.wasm` match deterministic compilation
// of `mrnpilot/marain_src/{orchestrator,supervisor}.mrn` byte-for-byte, match their pinned CodeIDs
// and SHA-256 ArtifactCIDs, and produce identical results and fault traps across M2 CEK and M3 Wasm.
// NOTE (MC-12.2, MC-12.3, RFC 001 §15): host-bench tests verify M0-M6 language/compiler/runtime rules
// within stated bounds only and do not attest any MIND Core OS, kernel, or hardware guarantee.

use std::collections::HashMap;
use std::fs;
use std::path::PathBuf;

use marain::compile_source;
use marain::eval::{
    make_result_err, make_result_ok, BenchRuntime, CapPolicy, EffectBinding, EvalBudget, Value,
};
use marain::sha256::sha256;
use marain::wasm_emit::compile_module_to_wasm;
use marain::wasm_rt::{decode_and_validate_wasm, WasmQuotas, WasmRuntime, WasmTrap};

const ORCHESTRATOR_CODE_ID: &str =
    "mrn1:26bbc2caf8d4b8d4c2869126ad73eb686c10e922abc31e8e60ce5691140aa212";
const ORCHESTRATOR_WASM_SHA256: &str =
    "08f116796e7ac2ce3de1e2ae1a04292a8249f3ef97824dbee3378963aba79b47";

const SUPERVISOR_CODE_ID: &str =
    "mrn1:0979a650d3939f48e34914faec60ae3d3718b6aad0e87ee2ff0b3a5be2c389ce";
const SUPERVISOR_WASM_SHA256: &str =
    "bd7206405013f13a6dabd8ea7995f9dd4407685b355a5e54f6d55e939948d940";

fn to_hex(bytes: &[u8]) -> String {
    let mut s = String::with_capacity(bytes.len() * 2);
    for b in bytes {
        use std::fmt::Write;
        let _ = write!(&mut s, "{:02x}", b);
    }
    s
}

fn repo_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .expect("marain crate lives under repository root")
        .to_path_buf()
}

#[test]
fn m6_pilot_wasm_artifacts_are_reproducible_and_byte_for_byte_synced() {
    let root = repo_root();

    let orch_src =
        fs::read_to_string(root.join("mrnpilot/marain_src/orchestrator.mrn")).expect("orchestrator.mrn");
    let orch_wasm_disk =
        fs::read(root.join("mrnpilot/marain_src/orchestrator.wasm")).expect("orchestrator.wasm");
    let orch_core = compile_source(&orch_src).expect("compile orchestrator.mrn");
    let orch_wasm_fresh =
        compile_module_to_wasm(&orch_core).expect("compile orchestrator.mrn to wasm");
    assert_eq!(
        orch_wasm_fresh, orch_wasm_disk,
        "orchestrator.wasm on disk must match `marain compile-wasm` output byte-for-byte"
    );
    assert_eq!(to_hex(&sha256(&orch_wasm_disk)), ORCHESTRATOR_WASM_SHA256);
    let orch_decoded = decode_and_validate_wasm(&orch_wasm_disk, 16).expect("decode orchestrator.wasm");
    assert_eq!(orch_decoded.meta.module_code_id, ORCHESTRATOR_CODE_ID);
    assert_eq!(orch_decoded.meta.required_needs, vec!["Log".to_string()]);

    let sup_src =
        fs::read_to_string(root.join("mrnpilot/marain_src/supervisor.mrn")).expect("supervisor.mrn");
    let sup_wasm_disk =
        fs::read(root.join("mrnpilot/marain_src/supervisor.wasm")).expect("supervisor.wasm");
    let sup_core = compile_source(&sup_src).expect("compile supervisor.mrn");
    let sup_wasm_fresh = compile_module_to_wasm(&sup_core).expect("compile supervisor.mrn to wasm");
    assert_eq!(
        sup_wasm_fresh, sup_wasm_disk,
        "supervisor.wasm on disk must match `marain compile-wasm` output byte-for-byte"
    );
    assert_eq!(to_hex(&sha256(&sup_wasm_disk)), SUPERVISOR_WASM_SHA256);
    let sup_decoded = decode_and_validate_wasm(&sup_wasm_disk, 16).expect("decode supervisor.wasm");
    assert_eq!(sup_decoded.meta.module_code_id, SUPERVISOR_CODE_ID);
    assert_eq!(sup_decoded.meta.required_needs, vec!["Log".to_string()]);
}

#[test]
fn m6_pilot_orchestrator_and_supervisor_match_m2_cek_and_trap_bounds() {
    let root = repo_root();
    let orch_src =
        fs::read_to_string(root.join("mrnpilot/marain_src/orchestrator.mrn")).expect("orchestrator.mrn");
    let orch_wasm =
        fs::read(root.join("mrnpilot/marain_src/orchestrator.wasm")).expect("orchestrator.wasm");
    let orch_core = compile_source(&orch_src).expect("compile orchestrator");
    let orch_comp = decode_and_validate_wasm(&orch_wasm, 16).expect("decode orchestrator");

    // Verify 3 cognitive turns across M2 CEK and M3 Wasm: LocalNnd, SummarizeFirst, RejectBudget.
    let cases = [
        // (step_id, prompt_tokens, max_budget, model_rev, expected_digest, expected_audit)
        (1u64, 400u64, 1000u64, 7u64, 100_000 + 7_000 + 6_000 + 1, "[m6] route=local_nnd"),
        (2u64, 700u64, 1000u64, 7u64, 200_000 + 7_000 + 3_000 + 2, "[m6] route=summarize_first"),
        (3u64, 1250u64, 1000u64, 7u64, 300_000 + 7_000 + 2_500 + 3, "[m6] route=reject_over_budget"),
    ];

    let mut wasm_rt = WasmRuntime::new(8, 8);
    let log_cap = wasm_rt
        .cap_table
        .grant(
            1,
            "Log",
            CapPolicy {
                max_message_bytes: 128,
                max_calls: 16,
                log_prefix: Some("[m6] ".to_string()),
                canned_net_response: None,
            },
        )
        .expect("grant log cap");
    let mut bindings = HashMap::new();
    bindings.insert(
        "Log".to_string(),
        EffectBinding::HostLogAdapter {
            cap: log_cap,
            error_enum: "LogError".to_string(),
        },
    );

    for (idx, &(step_id, prompt_tokens, max_budget, model_rev, expected_digest, expected_audit)) in
        cases.iter().enumerate()
    {
        let args = vec![
            Value::Int(step_id),
            Value::Int(prompt_tokens),
            Value::Int(max_budget),
            Value::Int(model_rev),
        ];

        // M3 Wasm pure + effectful
        let pure_res = wasm_rt
            .invoke_export(
                &orch_comp,
                1,
                "fast_route_pure",
                &args,
                &HashMap::new(),
                WasmQuotas::default(),
            )
            .expect("fast_route_pure");
        assert_eq!(pure_res, Value::Int(expected_digest));

        // M2 CEK differential parity on pure cognitive routing
        let mut cek = BenchRuntime::new(4, 50_000);
        let cek_pure = cek
            .eval_pure(&orch_core, "fast_route_pure", args.clone(), EvalBudget::default())
            .expect("cek fast_route_pure");
        assert_eq!(cek_pure, pure_res);

        let turn_res = wasm_rt
            .invoke_export(
                &orch_comp,
                1,
                "plan_cognitive_turn",
                &args,
                &bindings,
                WasmQuotas::default(),
            )
            .expect("plan_cognitive_turn");
        assert_eq!(turn_res, make_result_ok(Value::Int(expected_digest)));
        assert_eq!(wasm_rt.log_sink[idx], expected_audit);
    }

    // Revoking `log_cap` between bind and call returns `Err(LogError::Revoked)` cleanly!
    wasm_rt.cap_table.revoke(log_cap).expect("revoke log cap");
    let revoked_res = wasm_rt
        .invoke_export(
            &orch_comp,
            1,
            "plan_cognitive_turn",
            &[Value::Int(4), Value::Int(300), Value::Int(1000), Value::Int(7)],
            &bindings,
            WasmQuotas::default(),
        )
        .expect("revoked turn returns typed Err");
    assert_eq!(
        revoked_res,
        make_result_err(Value::Variant {
            enum_name: "LogError".to_string(),
            variant: "Revoked".to_string(),
            args: Vec::new(),
        })
    );

    // Verify supervisor component: 3 restarts admitted (epochs 2, 3, 4), 4th crash quarantined (0),
    // plus `fault_infinite_loop` -> `OutOfFuel` and `fault_exhaust_memory` -> `OutOfMemory`.
    let sup_wasm =
        fs::read(root.join("mrnpilot/marain_src/supervisor.wasm")).expect("supervisor.wasm");
    let sup_comp = decode_and_validate_wasm(&sup_wasm, 16).expect("decode supervisor");
    let sup_cap = wasm_rt
        .cap_table
        .grant(
            2,
            "Log",
            CapPolicy {
                max_message_bytes: 128,
                max_calls: 16,
                log_prefix: Some("[sup] ".to_string()),
                canned_net_response: None,
            },
        )
        .expect("grant sup cap");
    let mut sup_bindings = HashMap::new();
    sup_bindings.insert(
        "Log".to_string(),
        EffectBinding::HostLogAdapter {
            cap: sup_cap,
            error_enum: "LogError".to_string(),
        },
    );

    let mut epoch = 1u64;
    for crash_num in 1..=3u64 {
        let res = wasm_rt
            .invoke_export(
                &sup_comp,
                2,
                "evaluate_restart",
                &[Value::Int(crash_num), Value::Int(3), Value::Int(epoch)],
                &sup_bindings,
                WasmQuotas::default(),
            )
            .expect("evaluate_restart");
        assert_eq!(res, make_result_ok(Value::Int(epoch + 1)));
        epoch += 1;
    }
    assert_eq!(epoch, 4);

    let quarantine_res = wasm_rt
        .invoke_export(
            &sup_comp,
            2,
            "evaluate_restart",
            &[Value::Int(4), Value::Int(3), Value::Int(epoch)],
            &sup_bindings,
            WasmQuotas::default(),
        )
        .expect("quarantine");
    assert_eq!(quarantine_res, make_result_ok(Value::Int(0)));

    let loop_trap = wasm_rt.invoke_export(
        &sup_comp,
        2,
        "fault_infinite_loop",
        &[Value::Int(0)],
        &HashMap::new(),
        WasmQuotas {
            fuel: 1_500,
            ..WasmQuotas::default()
        },
    );
    assert_eq!(loop_trap, Err(WasmTrap::OutOfFuel));

    let mem_trap = wasm_rt.invoke_export(
        &sup_comp,
        2,
        "fault_exhaust_memory",
        &[Value::Int(0)],
        &HashMap::new(),
        WasmQuotas {
            fuel: 100_000,
            max_memory_pages: 1,
            max_heap_bytes: 65_536,
            ..WasmQuotas::default()
        },
    );
    assert_eq!(mem_trap, Err(WasmTrap::OutOfMemory));
}
