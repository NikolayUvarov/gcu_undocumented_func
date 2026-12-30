// M5 test suite: power-loss fault injection around two-name `MIND-CKP` format-4 checkpoints,
// `Head` compare-and-swap fencing, revocation preservation across crash/restore, pending-effect
// reconciliation without blind repetition, verified `SchemaID` v1 -> v2 migration, incomplete
// dependency refusal, `BuildKey` target/runtime sensitivity & AOT tamper refusal, and replay boundaries.
// NOTE (MC-12.2, MC-12.3, RFC 001 §15): host-bench checks verify M5 persistence, migration, and AOT
// cache rules on a simulated medium only and attest no MIND Core OS or hardware guarantee.

use std::collections::{BTreeMap, HashMap};
use std::fs;
use std::process::Command;

use marain::aot_cache::{compute_artifact_cid, AotCache, AotError, BuildRecipe};
use marain::check::{check_module_with_externals, FnSig};
use marain::compile_source;
use marain::core_ir::{CoreEffectRow, CoreType};
use marain::eval::{CapHandle, Value};
use marain::parser::parse_module;
use marain::resolve::resolve_module;
use marain::state::*;
use marain::HOST_BENCH_DISCLAIMER;

fn record_ty(name: &str) -> CoreType {
    CoreType::Named {
        name: name.to_string(),
        type_args: Vec::new(),
        row_args: Vec::new(),
    }
}

#[test]
fn power_loss_fault_sweep_fencing_retention_gc_and_pending_effect_reconciliation() {
    let mod_src = r#"
        module marain.m5.counter_actor

        record CounterState {
            total: U64,
            last_tag: String,
        }

        fn init_state() -> {} CounterState {
            CounterState { total: 0, last_tag: "init" }
        }
    "#;
    let core = compile_source(mod_src).expect("compile M5 module");
    let state_ty = record_ty("CounterState");

    let mut base_policy = LiveGrantPolicy::default();
    base_policy.grant("store", "mind:blockstore", 1, "checkpoint");
    base_policy.grant("log", "mind:restricted-log", 1, "audit-sink");
    base_policy.grant("telemetry", "mind:telemetry", 1, "optional-sink");

    // -------------------------------------------------------------------------
    // 1. Exhaustive power-loss write-step sweep across multi-checkpoint saves & GC
    // -------------------------------------------------------------------------
    for cut_step in 0..=14 {
        let mut store = SimBlockStore::new(4);
        store.register_code_id(&core.module_code_id);

        // Save initial baseline epoch 1 without fault:
        let mut s1_fields = BTreeMap::new();
        s1_fields.insert("total".to_string(), Value::Int(10));
        s1_fields.insert("last_tag".to_string(), Value::String("e1".to_string()));
        let s1_val = Value::Record {
            name: "CounterState".to_string(),
            fields: s1_fields,
        };
        let dummy_cid = StoreCid::from_raw_block(b"placeholder");
        let mut m1 = CkpManifest::new("mrn.counter", 1, 1, dummy_cid).unwrap();
        m1.add_resource("blockstore").unwrap();
        m1.add_need("store", "mind:blockstore", 1, "checkpoint", CkpMode::Refuse)
            .unwrap();
        m1.add_need("log", "mind:restricted-log", 1, "audit-sink", CkpMode::Refuse)
            .unwrap();
        m1.add_need("telemetry", "mind:telemetry", 1, "optional-sink", CkpMode::Degrade)
            .unwrap();
        m1.sequence = 1;
        let ep1 = save_actor_checkpoint(
            &mut store,
            "counter",
            0,
            &mut m1,
            1,
            &state_ty,
            &core,
            &s1_val,
        )
        .unwrap();
        assert_eq!(ep1, 1);

        // Arm power-loss after `cut_step` store writes while attempting 5 successive checkpoint updates!
        store.arm_power_loss_after_writes(cut_step);
        let mut cur_epoch = 1u64;
        let mut last_acknowledged_total = 10u64;

        for round in 2..=6u64 {
            let next_total = round * 10;
            let mut sf = BTreeMap::new();
            sf.insert("total".to_string(), Value::Int(next_total));
            sf.insert("last_tag".to_string(), Value::String(format!("e{}", round)));
            let sval = Value::Record {
                name: "CounterState".to_string(),
                fields: sf,
            };
            m1.sequence = round;
            match save_actor_checkpoint(
                &mut store,
                "counter",
                cur_epoch,
                &mut m1,
                1,
                &state_ty,
                &core,
                &sval,
            ) {
                Ok(new_ep) => {
                    cur_epoch = new_ep;
                    last_acknowledged_total = next_total;
                }
                Err(CheckpointError::SimulatedPowerLoss) => break,
                Err(other) => panic!("unexpected error during power-loss sweep: {:?}", other),
            }
        }

        // Power restored! Run retention GC (sweeping any half-written orphan state/manifest blocks)
        // and verify zero torn checkpoints: restored state MUST match `last_acknowledged_total` at `cur_epoch`!
        store.clear_power_loss();
        let _swept = store.collect_garbage();
        // With retention_depth = 4 and 2 blocks per checkpoint, at most 8 blocks remain after GC!
        assert!(store.block_count() <= 8);

        let restored = restore_actor_checkpoint(
            &store,
            "counter",
            "mrn.counter",
            1,
            1,
            &state_ty,
            &core,
            &base_policy,
            &[],
        )
        .expect("restore after power cut must never find a torn checkpoint")
        .expect("checkpoint exists");

        assert_eq!(restored.manifest.epoch, cur_epoch);
        if let Value::Record { fields, .. } = &restored.state_value {
            assert_eq!(fields.get("total"), Some(&Value::Int(last_acknowledged_total)));
        } else {
            panic!("expected CounterState record");
        }
    }

    // -------------------------------------------------------------------------
    // 2. Head CAS Fencing, Revocation Preserved Across Crash, and Degrade Mode
    // -------------------------------------------------------------------------
    let mut store = SimBlockStore::new(4);
    store.register_code_id(&core.module_code_id);

    let mut f0 = BTreeMap::new();
    f0.insert("total".to_string(), Value::Int(100));
    f0.insert("last_tag".to_string(), Value::String("v1".to_string()));
    let v0 = Value::Record {
        name: "CounterState".to_string(),
        fields: f0,
    };
    let mut mf = CkpManifest::new("mrn.counter", 1, 1, StoreCid::from_raw_block(b"x")).unwrap();
    mf.add_need("store", "mind:blockstore", 1, "checkpoint", CkpMode::Refuse)
        .unwrap();
    mf.add_need("log", "mind:restricted-log", 1, "audit-sink", CkpMode::Refuse)
        .unwrap();
    mf.add_need("telemetry", "mind:telemetry", 1, "optional-sink", CkpMode::Degrade)
        .unwrap();
    mf.sequence = 1;

    let ep1 =
        save_actor_checkpoint(&mut store, "counter", 0, &mut mf, 1, &state_ty, &core, &v0).unwrap();
    assert_eq!(ep1, 1);

    // Instance B restores epoch 1 and saves epoch 2:
    mf.sequence = 2;
    let ep2 =
        save_actor_checkpoint(&mut store, "counter", 1, &mut mf, 1, &state_ty, &core, &v0).unwrap();
    assert_eq!(ep2, 2);

    // Stale Instance A (still at `from_epoch = 1`) attempts to save -> fenced by two-name CAS (`Fenced`)!
    assert_eq!(
        save_actor_checkpoint(&mut store, "counter", 1, &mut mf, 1, &state_ty, &core, &v0),
        Err(CheckpointError::Fenced {
            expected_epoch: 1,
            current_epoch: 2,
        })
    );

    // Revoking `telemetry` (`Degrade` mode) allows restore with `CkpOffer::Refused` recorded on `telemetry`:
    let mut degraded_policy = base_policy.clone();
    degraded_policy.revoke("telemetry");
    let degraded_restored = restore_actor_checkpoint(
        &store,
        "counter",
        "mrn.counter",
        1,
        1,
        &state_ty,
        &core,
        &degraded_policy,
        &[],
    )
    .unwrap()
    .unwrap();
    assert!(degraded_restored
        .rebound_needs
        .iter()
        .any(|b| b.need.binding == "telemetry" && b.offer == CkpOffer::Refused));

    // Revoking `log` (`Refuse` mode) before or during crash MUST remain revoked on restore (`UnmetNeed`)!
    let mut revoked_policy = base_policy.clone();
    revoked_policy.revoke("log");
    assert_eq!(
        restore_actor_checkpoint(
            &store,
            "counter",
            "mrn.counter",
            1,
            1,
            &state_ty,
            &core,
            &revoked_policy,
            &[],
        ),
        Err(CheckpointError::UnmetNeed {
            binding: "log".to_string(),
            offer: CkpOffer::Refused,
        })
    );

    // -------------------------------------------------------------------------
    // 3. Pending Effects: Unkeyed Blocks Blind Retry; Keyed CAS Reconciles Once
    // -------------------------------------------------------------------------
    let pub_payload_cid = store.put_block(b"published-digest-v1").unwrap();
    let keyed_id = mf
        .begin_effect(
            "publish.digest",
            CkpKey::Publication(CkpPublication {
                name: "reports/latest".to_string(),
                from: 0,
                root: pub_payload_cid,
            }),
        )
        .unwrap();
    let unkeyed_id = mf.begin_effect("actuator.valve", CkpKey::None).unwrap();
    mf.sequence = 3;
    let ep3 =
        save_actor_checkpoint(&mut store, "counter", 2, &mut mf, 1, &state_ty, &core, &v0).unwrap();
    assert_eq!(ep3, 3);

    // Simulate crash right after intent save (before `reports/latest` swap and before `actuator.valve` outcome):
    let mut after_crash = restore_actor_checkpoint(
        &store,
        "counter",
        "mrn.counter",
        1,
        1,
        &state_ty,
        &core,
        &base_policy,
        &[],
    )
    .unwrap()
    .unwrap();
    assert_eq!(after_crash.manifest.pending_effects().len(), 2);

    // Reconciling keyed publications performs the `reports/latest` CAS swap from 0 -> 1 ONCE and settles `keyed_id`:
    let settled = reconcile_keyed_publications(&mut store, &mut after_crash.manifest).unwrap();
    assert_eq!(settled, 1);
    assert_eq!(store.head_one("reports/latest"), (1, Some(pub_payload_cid)));

    // Calling `reconcile_keyed_publications` a second time (simulating crash after swap before outcome save!)
    // sees version 1 == `pub_payload_cid` and NEVER publishes version 2!
    after_crash
        .manifest
        .settle_effect(keyed_id, CkpOutcome::Pending);
    let settled_again =
        reconcile_keyed_publications(&mut store, &mut after_crash.manifest).unwrap();
    assert_eq!(settled_again, 1);
    assert_eq!(store.head_one("reports/latest"), (1, Some(pub_payload_cid)));

    // Meanwhile, unkeyed `actuator.valve` is STILL `Pending` -> blind execution is refused!
    assert_eq!(
        ensure_no_unresolved_pending_effects(&after_crash.manifest),
        Err(CheckpointError::PendingEffectRequiresReconcile {
            effect_id: unkeyed_id,
            what: "actuator.valve".to_string(),
        })
    );
    after_crash
        .manifest
        .settle_effect(unkeyed_id, CkpOutcome::Failed);
    assert!(ensure_no_unresolved_pending_effects(&after_crash.manifest).is_ok());

    // -------------------------------------------------------------------------
    // 4. Raw Memory Dump, Authority-in-State, and Release Fencing Refusals
    // -------------------------------------------------------------------------
    assert_eq!(
        decode_typed_state_block(b"\0asm\x01\0\0\0raw-linear-memory"),
        Err(CheckpointError::RawMemoryDumpProhibited)
    );
    assert_eq!(
        encode_typed_state_block(
            1,
            "mrn1:00",
            &core.module_code_id,
            &Value::Cap(CapHandle {
                slot: 0,
                generation: 1
            })
        ),
        Err(CheckpointError::AuthorityInCheckpointState)
    );

    // Releasing the component fences all subsequent restores in the source store (`Released`):
    let (_rel, rel_ep) = release_actor_checkpoint(&mut store, "counter", 3).unwrap();
    assert_eq!(rel_ep, 4);
    assert_eq!(
        restore_actor_checkpoint(
            &store,
            "counter",
            "mrn.counter",
            1,
            1,
            &state_ty,
            &core,
            &base_policy,
            &[],
        ),
        Err(CheckpointError::Released(4))
    );
}

#[test]
fn verified_schema_id_v1_to_v2_migration_incompatible_refusal_and_incomplete_dependency() {
    let src_v1 = r#"
        module marain.m5.plan_v1
        record PlanState {
            steps_done: U64,
            goal: String,
        }
        fn dummy() -> {} U64 { 1 }
    "#;
    let dep_cid = "mrn1:1111111111111111111111111111111111111111111111111111111111111111";
    let src_v2 = r#"
        module marain.m5.plan_v2
        import Dep = "mrn1:1111111111111111111111111111111111111111111111111111111111111111"
        record PlanState {
            steps_done: U64,
            goal: String,
            priority_tier: U64,
        }
        fn dummy() -> {} U64 { Dep.tier_default() }
    "#;

    let mod_v1 = compile_source(src_v1).unwrap();
    let mut ext_v2 = HashMap::new();
    ext_v2.insert(
        (dep_cid.to_string(), "tier_default".to_string()),
        FnSig {
            type_arity: 0,
            row_arity: 0,
            params: Vec::new(),
            effects: CoreEffectRow::pure(),
            ret: CoreType::U64,
        },
    );
    let mut mod_v2 = resolve_module(&parse_module(src_v2).unwrap()).unwrap();
    check_module_with_externals(&mut mod_v2, &ext_v2).unwrap();
    assert_eq!(mod_v2.dependencies, vec![dep_cid.to_string()]);
    let state_ty = record_ty("PlanState");

    let schema_id_v1 = compute_schema_id(&state_ty, Some(&mod_v1)).unwrap();
    let schema_id_v2 = compute_schema_id(&state_ty, Some(&mod_v2)).unwrap();
    assert_ne!(
        schema_id_v1, schema_id_v2,
        "adding a field MUST change content-addressed SchemaID"
    );

    // Non-serializable state containing `Cap<Log>` MUST be rejected by `compute_schema_id`:
    assert!(matches!(
        compute_schema_id(&CoreType::Cap("Log".to_string()), Some(&mod_v1)),
        Err(CheckpointError::NonSerializableType(_))
    ));

    let mut store = SimBlockStore::new(4);
    store.register_code_id(&mod_v1.module_code_id);
    store.register_code_id(&mod_v2.module_code_id);
    store.register_code_id(dep_cid);

    let mut policy = LiveGrantPolicy::default();
    policy.grant("store", "mind:blockstore", 1, "checkpoint");

    // Save v1 state:
    let mut f1 = BTreeMap::new();
    f1.insert("steps_done".to_string(), Value::Int(7));
    f1.insert("goal".to_string(), Value::String("index-docs".to_string()));
    let val_v1 = Value::Record {
        name: "PlanState".to_string(),
        fields: f1,
    };
    let mut mf = CkpManifest::new("mrn.planner", 1, 1, StoreCid::from_raw_block(b"init")).unwrap();
    mf.add_need("store", "mind:blockstore", 1, "checkpoint", CkpMode::Refuse)
        .unwrap();
    mf.sequence = 5;
    save_actor_checkpoint(&mut store, "planner", 0, &mut mf, 1, &state_ty, &mod_v1, &val_v1)
        .unwrap();

    // 1. Restoring v1 checkpoint under `mod_v2` WITHOUT a migrator fails closed (`IncompatibleSchema`):
    assert_eq!(
        restore_actor_checkpoint(
            &store,
            "planner",
            "mrn.planner",
            1,
            2,
            &state_ty,
            &mod_v2,
            &policy,
            &[],
        ),
        Err(CheckpointError::IncompatibleSchema {
            found_ver: 1,
            found_schema_id: schema_id_v1.clone(),
            expected_ver: 2,
            expected_schema_id: schema_id_v2.clone(),
        })
    );

    // 2. Registering a pure bounded v1 -> v2 migrator upgrades and type-checks the state cleanly:
    fn migrate_v1_to_v2(old: &Value, max_fuel: u64) -> Result<Value, String> {
        if max_fuel < 10 {
            return Err("migrator fuel exhausted".to_string());
        }
        let Value::Record { name, fields } = old else {
            return Err("expected PlanState record".to_string());
        };
        let mut next = fields.clone();
        next.insert("priority_tier".to_string(), Value::Int(2));
        Ok(Value::Record {
            name: name.clone(),
            fields: next,
        })
    }

    let migrators = vec![SchemaMigrator {
        from_ver: 1,
        from_schema_id: schema_id_v1.clone(),
        to_ver: 2,
        to_schema_id: schema_id_v2.clone(),
        max_fuel: 1_000,
        transform: migrate_v1_to_v2,
    }];

    let upgraded = restore_actor_checkpoint(
        &store,
        "planner",
        "mrn.planner",
        1,
        2,
        &state_ty,
        &mod_v2,
        &policy,
        &migrators,
    )
    .expect("verified schema migration succeeds")
    .unwrap();
    assert_eq!(upgraded.migrated_from, Some((1, schema_id_v1)));
    if let Value::Record { fields, .. } = &upgraded.state_value {
        assert_eq!(fields.get("steps_done"), Some(&Value::Int(7)));
        assert_eq!(fields.get("priority_tier"), Some(&Value::Int(2)));
    } else {
        panic!("expected upgraded PlanState record");
    }

    // 3. Evicting an imported dependency `CodeID` from retention fails closed (`IncompleteDependency`):
    store.evict_code_id(dep_cid);
    assert_eq!(
        restore_actor_checkpoint(
            &store,
            "planner",
            "mrn.planner",
            1,
            2,
            &state_ty,
            &mod_v2,
            &policy,
            &migrators,
        ),
        Err(CheckpointError::IncompleteDependency(dep_cid.to_string()))
    );
}

#[test]
fn build_key_target_runtime_dependency_sensitivity_and_aot_tamper_refusal() {
    let src_a = r#"
        module marain.m5.aot_demo
        fn compute(x: U64) -> {} U64 { x + 42 }
    "#;
    let mod_a = compile_source(src_a).unwrap();

    let recipe_x86 = BuildRecipe::for_module(&mod_a, "x86_64-unknown-mind", "release-O2");
    let recipe_x86_dup = BuildRecipe::for_module(&mod_a, "x86_64-unknown-mind", "release-O2");
    let recipe_a64 = BuildRecipe::for_module(&mod_a, "aarch64-unknown-mind", "release-O2");
    let mut recipe_new_rt = recipe_x86.clone();
    recipe_new_rt.abi_profile = "mind.wasm.component@1.1+idl@0.2".to_string();
    let mut recipe_new_compiler = recipe_x86.clone();
    recipe_new_compiler.compiler_version = "marainc-0.2.0".to_string();
    let mut recipe_dep_changed = recipe_x86.clone();
    recipe_dep_changed.dependency_closure.push(
        "mrn1:bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb".to_string(),
    );

    // 1. Determinism + sensitivity across target ISA, runtime/ABI, compiler version, and dependency closure:
    assert_eq!(recipe_x86.build_key(), recipe_x86_dup.build_key());
    assert_ne!(recipe_x86.build_key(), recipe_a64.build_key());
    assert_ne!(recipe_x86.build_key(), recipe_new_rt.build_key());
    assert_ne!(recipe_x86.build_key(), recipe_new_compiler.build_key());
    assert_ne!(recipe_x86.build_key(), recipe_dep_changed.build_key());

    // 2. Reproducible build & cache verification:
    let mut cache = AotCache::new();
    let art1 = cache.build_and_store(&mod_a, recipe_x86.clone()).unwrap();
    let art2 = cache.build_and_store(&mod_a, recipe_x86_dup).unwrap();
    assert_eq!(art1.artifact_cid, art2.artifact_cid);
    assert_eq!(art1.wasm_bytes, art2.wasm_bytes);

    let (_loaded, comp) = cache
        .load_verified(
            &art1.build_key,
            "x86_64-unknown-mind",
            &recipe_x86.abi_profile,
            64,
        )
        .expect("verified cache hit");
    assert_eq!(comp.meta.module_code_id, mod_a.module_code_id);

    // Wrong target platform rejected even if `CodeID` matches (`RFC 001 §8.3`):
    assert!(matches!(
        cache.load_verified(
            &art1.build_key,
            "aarch64-unknown-mind",
            &recipe_x86.abi_profile,
            64
        ),
        Err(AotError::TargetOrAbiIncompatible { .. })
    ));

    // 3. Artifact substitution / byte tampering under an existing `BuildKey` is caught & refused!
    let mut tampered_bytes = art1.wasm_bytes.clone();
    let last = tampered_bytes.len() - 1;
    tampered_bytes[last] ^= 0x01;
    let forged_cid = compute_artifact_cid(&tampered_bytes);
    cache.overwrite_raw_bytes_unchecked(&art1.build_key, tampered_bytes);

    assert_eq!(
        cache.load_verified(
            &art1.build_key,
            "x86_64-unknown-mind",
            &recipe_x86.abi_profile,
            64
        ),
        Err(AotError::ArtifactTampered {
            build_key: art1.build_key.clone(),
            expected_artifact_cid: art1.artifact_cid.clone(),
            actual_artifact_cid: forged_cid,
        })
    );

    // 4. End-to-end CLI `marain build-aot` and `marain verify-aot` bundle tamper check:
    let exe = env!("CARGO_BIN_EXE_marain");
    let src_path = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("examples/m4_supervised_pipeline.mrn");
    let bundle_path =
        std::env::temp_dir().join(format!("marain_m5_test_{}.aot", std::process::id()));
    let _ = fs::remove_file(&bundle_path);

    let build_out = Command::new(exe)
        .arg("build-aot")
        .arg(&src_path)
        .arg("--target")
        .arg("aarch64-unknown-mind")
        .arg("-o")
        .arg(&bundle_path)
        .output()
        .expect("run marain build-aot");
    assert!(build_out.status.success());
    assert!(String::from_utf8_lossy(&build_out.stdout).contains(HOST_BENCH_DISCLAIMER));

    let verify_ok = Command::new(exe)
        .arg("verify-aot")
        .arg(&bundle_path)
        .arg("--target")
        .arg("aarch64-unknown-mind")
        .output()
        .expect("run marain verify-aot");
    assert!(verify_ok.status.success());

    // Flip 1 byte in the on-disk bundle -> `verify-aot` MUST exit nonzero!
    let mut raw_bundle = fs::read(&bundle_path).unwrap();
    let mid = raw_bundle.len() / 2;
    raw_bundle[mid] ^= 0x55;
    fs::write(&bundle_path, &raw_bundle).unwrap();
    let verify_bad = Command::new(exe)
        .arg("verify-aot")
        .arg(&bundle_path)
        .arg("--target")
        .arg("aarch64-unknown-mind")
        .output()
        .expect("run marain verify-aot on tampered bundle");
    let _ = fs::remove_file(&bundle_path);
    assert!(!verify_bad.status.success());
}

#[test]
fn nondeterminism_replay_log_prevents_repeated_physical_actions_and_refuses_gaps() {
    let mut log = ReplayLog::new("marain-replay-v1", 8);

    // Secrets / bearer capability handles MUST NOT enter the replay log (`RFC 001 §10`):
    assert_eq!(
        log.record_observation(
            1,
            "CapLeak",
            Value::Cap(CapHandle {
                slot: 1,
                generation: 1
            })
        ),
        Err(ReplayError::SecretOrCapabilityInLog)
    );

    log.record_observation(101, "Clock.now_ms", Value::Int(12_345))
        .unwrap();
    log.record_observation(
        102,
        "Log.write",
        Value::String("recorded-ok".to_string()),
    )
    .unwrap();
    log.record_redacted(103, "SecretPrompt.read").unwrap();

    // Semantics profile mismatch refused upfront:
    assert!(matches!(
        ReplayRunner::start(&log, "marain-replay-v99"),
        Err(ReplayError::ProfileMismatch { .. })
    ));

    let mut runner = ReplayRunner::start(&log, "marain-replay-v1").unwrap();
    // Recorded observations replay deterministically without live physical calls:
    assert_eq!(
        runner.next_recorded_effect("Clock.now_ms"),
        Ok(Value::Int(12_345))
    );
    assert_eq!(
        runner.next_recorded_effect("Log.write"),
        Ok(Value::String("recorded-ok".to_string()))
    );

    // Any direct physical/network invocation during replay is prohibited (`0` repeated physical actions!):
    assert_eq!(
        runner.attempt_live_physical_action("Actuator.fire"),
        Err(ReplayError::LiveActionProhibitedInReplay {
            effect_label: "Actuator.fire".to_string()
        })
    );

    // Redacted entry explicitly states boundary and refuses full replay beyond redaction:
    assert_eq!(
        runner.next_recorded_effect("SecretPrompt.read"),
        Err(ReplayError::RedactedEntry {
            seq: 3,
            effect_label: "SecretPrompt.read".to_string(),
        })
    );

    // Sequence gap detection:
    let mut gapped = log.clone();
    gapped.entries.remove(0); // removes seq=1, leaving seq=2 first!
    let mut gap_runner = ReplayRunner::start(&gapped, "marain-replay-v1").unwrap();
    assert_eq!(
        gap_runner.next_recorded_effect("Log.write"),
        Err(ReplayError::SequenceGap {
            expected_seq: 1,
            found_seq: 2,
        })
    );
}
