// M2 verification: RFC 001 §12 + all 7 variants, defense-in-depth runtime traps, manifest non-authority, IPC & reconcile, and CLI.

use std::collections::HashMap;
use std::fs;
use std::path::PathBuf;
use std::process::Command;

use marain::compile_source;
use marain::eval::{
    make_result_err, make_result_ok, BenchRuntime, CapError, CapHandle, CapPolicy, EffectBinding,
    EvalBudget, EvalError, LaunchError, LaunchPlan, TrapKind, Value,
};
use marain::ipc::{OpOutcome, ReconcileEvidence, ReconcileTracker};
use marain::manifest::{parse_manifest, ManifestError};
use marain::parser::parse_module;
use marain::resolve::resolve_module;
use marain::HOST_BENCH_DISCLAIMER;

fn crate_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

#[test]
fn rfc001_section12_full_example_and_all_seven_variants() {
    let src = fs::read_to_string(crate_root().join("examples/rfc001_sec12.mrn")).expect("read sec12");
    let core = compile_source(&src).expect("sec12 must compile");

    // Variant 1 (RFC 001 §12 table row 1): Remove the `Net` binding -> loader/supervisor refusal BEFORE entrypoint executes!
    {
        let mut rt = BenchRuntime::new(8, 100_000);
        let log_cap = rt.cap_table.grant(1, "Log", CapPolicy::default()).unwrap();
        let mut bindings = HashMap::new();
        bindings.insert(
            "Log".to_string(),
            EffectBinding::HostLogAdapter {
                cap: log_cap,
                error_enum: "LogError".to_string(),
            },
        );
        let plan = LaunchPlan {
            actor_id: 1,
            entry_fn: "agent".to_string(),
            manifest: None,
            bindings,
            budget: EvalBudget::default(),
        };
        assert_eq!(
            rt.launch(&core, &plan),
            Err(LaunchError::MissingEffectBinding {
                effect: "Net".to_string(),
            })
        );
        assert!(rt.log_sink.is_empty(), "entrypoint must not execute when a binding is missing");
    }

    // Variant 2 (RFC 001 §12 table row 2): Keep `DenyNet` without a network cap -> launch succeeds, `fetch` returns `Denied`, zero network actions!
    {
        let mut rt = BenchRuntime::new(8, 100_000);
        let log_cap = rt
            .cap_table
            .grant(
                1,
                "Log",
                CapPolicy {
                    log_prefix: Some("[agent] ".to_string()),
                    max_message_bytes: 128,
                    max_calls: 8,
                    canned_net_response: None,
                },
            )
            .unwrap();
        let mut bindings = HashMap::new();
        bindings.insert(
            "Log".to_string(),
            EffectBinding::HostLogAdapter {
                cap: log_cap,
                error_enum: "LogError".to_string(),
            },
        );
        bindings.insert(
            "Net".to_string(),
            EffectBinding::PureHandler {
                handler_name: "DenyNet".to_string(),
            },
        );
        let plan = LaunchPlan {
            actor_id: 1,
            entry_fn: "agent".to_string(),
            manifest: None,
            bindings,
            budget: EvalBudget::default(),
        };
        let res = rt.launch(&core, &plan).expect("launch ok").expect("eval ok");
        assert_eq!(res, make_result_ok(Value::Unit));
        assert_eq!(
            rt.log_sink,
            vec![
                "[agent] started".to_string(),
                "[agent] network denied by policy".to_string()
            ]
        );
        assert!(rt.net_requests.is_empty(), "no network action may occur under DenyNet");
    }

    // Variant 3 (RFC 001 §12 table row 3): Attach a real Net adapter without a valid Net right (forged handle, wrong interface, wrong owner, or ABA stale generation)!
    {
        let mut rt = BenchRuntime::new(8, 100_000);
        let log_cap = rt.cap_table.grant(1, "Log", CapPolicy::default()).unwrap();
        // Forged/unallocated slot 5:
        let forged_net = CapHandle { slot: 5, generation: 1 };
        let mut bindings = HashMap::new();
        bindings.insert(
            "Log".to_string(),
            EffectBinding::HostLogAdapter {
                cap: log_cap,
                error_enum: "LogError".to_string(),
            },
        );
        bindings.insert(
            "Net".to_string(),
            EffectBinding::HostNetAdapter {
                cap: forged_net,
                error_enum: "NetError".to_string(),
            },
        );
        let plan = LaunchPlan {
            actor_id: 1,
            entry_fn: "agent".to_string(),
            manifest: None,
            bindings,
            budget: EvalBudget::default(),
        };
        assert_eq!(
            rt.launch(&core, &plan).expect("launch"),
            Err(EvalError::CapabilityDenied(CapError::InvalidHandle))
        );
        assert!(rt.net_requests.is_empty());

        // ABA generation check (RFC 001 §11): release slot and re-grant to another actor; old handle generation is rejected!
        let transient = rt.cap_table.grant(1, "Net", CapPolicy::default()).unwrap();
        rt.cap_table.release_slot(transient).unwrap();
        let _reused_slot = rt.cap_table.grant(1, "Net", CapPolicy::default()).unwrap();
        assert_eq!(
            rt.cap_table.check_and_use(transient, 1, "Net", 10),
            Err(CapError::GenerationMismatch)
        );
    }

    // Variant 4 (RFC 001 §12 table row 4): Revoke the log-capability -> write after revocation receives `LogError.Revoked`!
    {
        let mut rt = BenchRuntime::new(8, 100_000);
        let log_cap = rt.cap_table.grant(1, "Log", CapPolicy::default()).unwrap();
        rt.cap_table.revoke(log_cap).unwrap();
        let mut bindings = HashMap::new();
        bindings.insert(
            "Log".to_string(),
            EffectBinding::HostLogAdapter {
                cap: log_cap,
                error_enum: "LogError".to_string(),
            },
        );
        bindings.insert(
            "Net".to_string(),
            EffectBinding::PureHandler {
                handler_name: "DenyNet".to_string(),
            },
        );
        let plan = LaunchPlan {
            actor_id: 1,
            entry_fn: "agent".to_string(),
            manifest: None,
            bindings,
            budget: EvalBudget::default(),
        };
        let res = rt.launch(&core, &plan).expect("launch").expect("eval");
        assert_eq!(
            res,
            make_result_err(Value::Variant {
                enum_name: "AgentError".to_string(),
                variant: "Log".to_string(),
                args: vec![Value::Variant {
                    enum_name: "LogError".to_string(),
                    variant: "Revoked".to_string(),
                    args: Vec::new(),
                }],
            })
        );
        assert!(rt.log_sink.is_empty());
    }

    // Variant 5 (RFC 001 §12 table row 5): Pass a string over `max_message_bytes` -> `LogError.TooLarge` before copying!
    {
        let mut rt = BenchRuntime::new(8, 100_000);
        // "started" is 7 bytes, "network denied by policy" is 24 bytes: set limit to 10 so 1st write succeeds and 2nd returns TooLarge!
        let log_cap = rt
            .cap_table
            .grant(
                1,
                "Log",
                CapPolicy {
                    log_prefix: Some("[p] ".to_string()),
                    max_message_bytes: 10,
                    max_calls: 8,
                    canned_net_response: None,
                },
            )
            .unwrap();
        let mut bindings = HashMap::new();
        bindings.insert(
            "Log".to_string(),
            EffectBinding::HostLogAdapter {
                cap: log_cap,
                error_enum: "LogError".to_string(),
            },
        );
        bindings.insert(
            "Net".to_string(),
            EffectBinding::PureHandler {
                handler_name: "DenyNet".to_string(),
            },
        );
        let plan = LaunchPlan {
            actor_id: 1,
            entry_fn: "agent".to_string(),
            manifest: None,
            bindings,
            budget: EvalBudget::default(),
        };
        let res = rt.launch(&core, &plan).expect("launch").expect("eval");
        assert_eq!(
            res,
            make_result_err(Value::Variant {
                enum_name: "AgentError".to_string(),
                variant: "Log".to_string(),
                args: vec![Value::Variant {
                    enum_name: "LogError".to_string(),
                    variant: "TooLarge".to_string(),
                    args: Vec::new(),
                }],
            })
        );
        assert_eq!(rt.log_sink, vec!["[p] started".to_string()]);
    }

    // Variant 6 (RFC 001 §12 table row 6): Exhaust child budget -> declared refusal; supervisor's remaining reserve is preserved!
    {
        let mut rt = BenchRuntime::new(8, 1_000);
        let log_cap = rt.cap_table.grant(1, "Log", CapPolicy::default()).unwrap();
        let mut bindings = HashMap::new();
        bindings.insert(
            "Log".to_string(),
            EffectBinding::HostLogAdapter {
                cap: log_cap,
                error_enum: "LogError".to_string(),
            },
        );
        bindings.insert(
            "Net".to_string(),
            EffectBinding::PureHandler {
                handler_name: "DenyNet".to_string(),
            },
        );
        let plan = LaunchPlan {
            actor_id: 1,
            entry_fn: "agent".to_string(),
            manifest: None,
            bindings,
            budget: EvalBudget {
                fuel_steps: 4,
                max_call_depth: 16,
                max_heap_objects: 64,
            },
        };
        let res = rt.launch(&core, &plan).expect("launch admitted within 1000 reserve");
        assert_eq!(res, Err(EvalError::BudgetExhausted("CPU step fuel budget exhausted")));
        assert_eq!(rt.supervisor_fuel_reserve, 996, "supervisor reserve must stay isolated");
    }
}

#[test]
fn runtime_defense_in_depth_traps_on_bypassed_double_resume_and_use_after_move() {
    // RFC 001 §15.1 ("the runtime does not trust the compiler alone") & §12 variant 7:
    // Parse and resolve WITHOUT running `check_module`, feeding malformed IR straight to `eval_unchecked_module`.

    // 1. Bypassed double `resume` inside a handler clause:
    let double_resume_src = r#"
        effect Choose { fn bit() -> U64 }
        handler Twice for Choose {
            bit(resume) => {
                let first = resume(10)
                let second = resume(20)
                first + second
            }
        }
        fn run() -> {} U64 {
            handle (perform Choose.bit()) with Twice
        }
    "#;
    assert!(
        compile_source(double_resume_src).is_err(),
        "static checker must reject double resume"
    );
    let unchecked_dr = resolve_module(&parse_module(double_resume_src).unwrap()).unwrap();
    let mut rt1 = BenchRuntime::new(4, 10_000);
    assert_eq!(
        rt1.eval_unchecked_module(&unchecked_dr, "run", EvalBudget::default()),
        Err(EvalError::DoubleResume)
    );

    // 2. Bypassed use-after-MOVE of `iso<Bytes>` after IPC `try_send -> Accepted`:
    let bypass_uam_src = r#"
        contract Pipe {
            capacity: 2,
            max_bytes: 64,
            allow_caps: false,
            initial: Open,
            terminal: Closed,
            state Open {
                send Msg(iso<Bytes>) -> Open,
                close -> Closed,
            }
            state Closed {}
        }
        fn run() -> {} U64 {
            let secret = iso_new(b"exclusive")
            match channel_open<Pipe>() {
                ChannelPair(tx, _rx) => {
                    match try_send(tx, "Msg", secret) {
                        Accepted(_tx2, _seq) => {
                            let stolen = iso_into(secret)
                            bytes_len(stolen)
                        },
                        Rejected(_tx1, _orig, _r) => 0,
                    }
                }
            }
        }
    "#;
    assert!(
        compile_source(bypass_uam_src).is_err(),
        "static checker must reject use-after-move"
    );
    let unchecked_uam = resolve_module(&parse_module(bypass_uam_src).unwrap()).unwrap();
    let mut rt2 = BenchRuntime::new(4, 10_000);
    assert!(matches!(
        rt2.eval_unchecked_module(&unchecked_uam, "run", EvalBudget::default()),
        Err(EvalError::UseAfterMove(_))
    ));

    // 3. Bypassed continuation escaping out of its handler clause and invoked outside:
    let escape_cont_src = r#"
        effect Escape { fn grab() -> U64 }
        fn run() -> {} U64 {
            let leaked = handle (0) with Escape {
                grab(resume) => {
                    // Return the continuation itself when `perform` happens!
                    resume
                }
            }
            leaked
        }
    "#;
    assert!(compile_source(escape_cont_src).is_err());

    let invoke_escaped_src = r#"
        effect Escape { fn grab() -> U64 }
        record Boxed { k: U64 }
        fn run() -> {} Boxed {
            let b = handle ({
                let _x = perform Escape.grab()
                Boxed { k: 1 }
            }) with Escape {
                grab(resume) => Boxed { k: resume }
            }
            let call_fn = b.k
            call_fn(99)
        }
    "#;
    assert!(compile_source(invoke_escaped_src).is_err());
    let unchecked_esc = resolve_module(&parse_module(invoke_escaped_src).unwrap()).unwrap();
    let mut rt3 = BenchRuntime::new(4, 10_000);
    assert_eq!(
        rt3.eval_unchecked_module(&unchecked_esc, "run", EvalBudget::default()),
        Err(EvalError::ContinuationEscaped)
    );
}

#[test]
fn manifest_requests_needs_only_and_never_creates_rights() {
    let manifest_text = fs::read_to_string(crate_root().join("examples/rfc001_sec12.manifest"))
        .expect("read rfc001_sec12.manifest");
    let mf = parse_manifest(&manifest_text).expect("valid manifest");
    assert_eq!(mf.manifest_version, 1);
    assert_eq!(mf.requires_effects, vec!["Log".to_string(), "Net".to_string()]);

    let src = fs::read_to_string(crate_root().join("examples/rfc001_sec12.mrn")).expect("read sec12");
    let core = compile_source(&src).expect("compile sec12");

    // Launching with the manifest claiming `requires_effects: [Log, Net]` and empty supervisor `bindings` MUST be refused!
    let mut rt = BenchRuntime::new(8, 100_000);
    let plan_no_grants = LaunchPlan {
        actor_id: 1,
        entry_fn: "agent".to_string(),
        manifest: Some(mf.clone()),
        bindings: HashMap::new(),
        budget: EvalBudget::default(),
    };
    assert_eq!(
        rt.launch(&core, &plan_no_grants),
        Err(LaunchError::MissingEffectBinding {
            effect: "Log".to_string()
        })
    );

    // Tampering with the code changes its CodeID, so the pinned manifest refuses launch (`CodeIdMismatch`):
    let tampered_core = compile_source(&src.replace("\"started\"", "\"tampered\"")).unwrap();
    let mut bindings = HashMap::new();
    let log_cap = rt.cap_table.grant(1, "Log", CapPolicy::default()).unwrap();
    bindings.insert(
        "Log".to_string(),
        EffectBinding::HostLogAdapter {
            cap: log_cap,
            error_enum: "LogError".to_string(),
        },
    );
    bindings.insert(
        "Net".to_string(),
        EffectBinding::PureHandler {
            handler_name: "DenyNet".to_string(),
        },
    );
    let plan_tampered = LaunchPlan {
        actor_id: 1,
        entry_fn: "agent".to_string(),
        manifest: Some(mf),
        bindings,
        budget: EvalBudget::default(),
    };
    assert!(matches!(
        rt.launch(&tampered_core, &plan_tampered),
        Err(LaunchError::CodeIdMismatch { .. })
    ));

    // A manifest attempting to embed `grant_capabilities` or `rights` is rejected immediately (`MC-3.1`):
    let forged_manifest = format!("{}\ngrant_capabilities: [Log, Net]\n", manifest_text);
    assert!(matches!(
        parse_manifest(&forged_manifest),
        Err(ManifestError::ForbiddenAuthorityField { .. })
    ));

    // An older/newer `manifest_version` is refused explicitly (`MC-12.4`):
    let wrong_ver = manifest_text.replace("manifest_version: 1", "manifest_version: 2");
    assert_eq!(parse_manifest(&wrong_ver), Err(ManifestError::UnsupportedVersion(2)));
}

#[test]
fn ipc_contract_move_queue_full_and_reconcile() {
    let ipc_src =
        fs::read_to_string(crate_root().join("examples/ipc_audit_pipeline.mrn")).expect("read ipc_audit_pipeline");
    let ipc_core = compile_source(&ipc_src).expect("compile ipc_audit_pipeline");
    let mut rt = BenchRuntime::new(4, 50_000);
    let res = rt
        .eval_pure(&ipc_core, "run_pipeline", Vec::new(), EvalBudget::default())
        .expect("eval ipc_audit_pipeline");
    assert_eq!(res, make_result_ok(Value::Int(7)));

    // Pre-commit `QueueFull` and `TooLarge` rejections preserve `original_payload` exclusive `iso<Bytes>` ownership (RFC 001 §7.3)!
    let queue_full_src = r#"
        contract TinyQueue {
            capacity: 1,
            max_bytes: 8,
            allow_caps: false,
            initial: Open,
            terminal: Closed,
            state Open {
                send Item(iso<Bytes>) -> Open,
                close -> Closed,
            }
            state Closed {}
        }

        fn test_rejections() -> {} Result<U64, String> {
            match channel_open<TinyQueue>() {
                ChannelPair(tx0, rx0) => {
                    // 1. Oversized message (> 8 bytes) rejected before commit; original `iso<Bytes>` returned live!
                    let big = iso_new(b"0123456789")
                    match try_send(move tx0, "Item", move big) {
                        Accepted(tx_bad, _) => {
                            let c = channel_close(move tx_bad)
                            drop(c)
                            receiver_close(move rx0)
                            Err("expected TooLarge rejection")
                        },
                        Rejected(tx1, returned_big, reason1) => {
                            let recovered_big = iso_into(move returned_big)
                            if reason1 != "TooLarge" || bytes_len(recovered_big) != 10 {
                                let c = channel_close(move tx1)
                                drop(c)
                                receiver_close(move rx0)
                                return Err("TooLarge did not preserve original payload")
                            }
                            // 2. Fill capacity=1 queue, then verify 2nd send returns `QueueFull` + intact payload!
                            match try_send(move tx1, "Item", iso_new(b"ok1")) {
                                Rejected(tx_e, m_e, r_e) => {
                                    drop(m_e)
                                    let c = channel_close(move tx_e)
                                    drop(c)
                                    receiver_close(move rx0)
                                    Err(r_e)
                                },
                                Accepted(tx2, _) => {
                                    match try_send(move tx2, "Item", iso_new(b"ok2")) {
                                        Accepted(tx_bad2, _) => {
                                            let c = channel_close(move tx_bad2)
                                            drop(c)
                                            receiver_close(move rx0)
                                            Err("expected QueueFull")
                                        },
                                        Rejected(tx3, returned_second, reason2) => {
                                            let b2 = iso_into(move returned_second)
                                            let c = channel_close(move tx3)
                                            drop(c)
                                            receiver_close(move rx0)
                                            if reason2 == "QueueFull" && bytes_len(b2) == 3 {
                                                Ok(bytes_len(recovered_big) + bytes_len(b2))
                                            } else {
                                                Err("QueueFull mismatch")
                                            }
                                        },
                                    }
                                },
                            }
                        },
                    }
                }
            }
        }
    "#;
    let qf_core = compile_source(queue_full_src).expect("compile queue_full");
    let qf_res = rt
        .eval_pure(&qf_core, "test_rejections", Vec::new(), EvalBudget::default())
        .expect("eval queue_full");
    assert_eq!(qf_res, make_result_ok(Value::Int(13)));

    // RFC 001 §7.5 (v0.4) reconciliation invariant: timeout/disconnect alone NEVER returns exclusive ownership!
    let mut tracker = ReconcileTracker::new(2);
    assert!(tracker.can_admit_new_operation());
    let unk1: OpOutcome<u64> = tracker.record_unknown(101, 5001, 7, "DeadlineExceeded");
    assert!(matches!(unk1, OpOutcome::OutcomeUnknown { op_id: 101, .. }));
    assert!(tracker.is_resource_escrowed(5001));

    let timeout_res = tracker.reconcile::<u64>(101, ReconcileEvidence::TimeoutOnly).unwrap();
    assert!(!timeout_res.exclusive_ownership_returned);
    assert!(tracker.is_resource_escrowed(5001));

    let disc_res = tracker
        .reconcile::<u64>(101, ReconcileEvidence::DisconnectedOnly)
        .unwrap();
    assert!(!disc_res.exclusive_ownership_returned);
    assert!(tracker.is_resource_escrowed(5001));

    // Quota exhaustion when a second unresolved op fills `max_unresolved = 2`:
    let _: OpOutcome<u64> = tracker.record_unknown(102, 5002, 7, "PeerFailed");
    assert!(!tracker.can_admit_new_operation());

    // Fencing at a strictly newer epoch excludes prior access and safely returns exclusive ownership:
    let stale_fence = tracker
        .reconcile::<u64>(101, ReconcileEvidence::FencedAtResource { new_epoch: 7 })
        .unwrap();
    assert!(!stale_fence.exclusive_ownership_returned);

    let valid_fence = tracker
        .reconcile::<u64>(101, ReconcileEvidence::FencedAtResource { new_epoch: 8 })
        .unwrap();
    assert!(valid_fence.exclusive_ownership_returned);
    assert_eq!(valid_fence.active_epoch, 8);
    assert!(!tracker.is_resource_escrowed(5001));
    assert!(tracker.can_admit_new_operation());

    // Confirmed non-acceptance before commit also returns exclusive ownership:
    let not_acc = tracker
        .reconcile::<u64>(102, ReconcileEvidence::ConfirmedNotAccepted)
        .unwrap();
    assert!(not_acc.exclusive_ownership_returned);
    assert_eq!(tracker.unresolved_count(), 0);
}

#[test]
fn deterministic_integer_overflow_traps_and_checked_wrapping_helpers() {
    let src = r#"
        fn overflow_trap(x: U64) -> {} U64 { x + 1 }
        fn div_zero_trap(x: U64) -> {} U64 { x / 0 }
        fn checked_and_wrapping(x: U64) -> {} U64 {
            let wrapped = wrapping_add_u64(x, 2)
            match checked_add_u64(x, 1) {
                None => wrapped + 100,
                Some(v) => v,
            }
        }
    "#;
    let core = compile_source(src).expect("compile arith");
    let mut rt = BenchRuntime::new(2, 10_000);
    assert_eq!(
        rt.eval_pure(&core, "overflow_trap", vec![Value::Int(u64::MAX)], EvalBudget::default()),
        Err(EvalError::Trap(TrapKind::IntegerOverflow))
    );
    assert_eq!(
        rt.eval_pure(&core, "div_zero_trap", vec![Value::Int(42)], EvalBudget::default()),
        Err(EvalError::Trap(TrapKind::DivisionByZero))
    );
    assert_eq!(
        rt.eval_pure(
            &core,
            "checked_and_wrapping",
            vec![Value::Int(u64::MAX)],
            EvalBudget::default()
        ),
        Ok(Value::Int(101))
    );
}

#[test]
fn cli_commands_check_fmt_codeid_and_run_work_and_print_disclaimer() {
    let bin = env!("CARGO_BIN_EXE_marain");
    let sec12_path = crate_root().join("examples/rfc001_sec12.mrn");
    let manifest_path = crate_root().join("examples/rfc001_sec12.manifest");

    let check_out = Command::new(bin).arg("check").arg(&sec12_path).output().unwrap();
    assert!(check_out.status.success(), "marain check failed");
    let check_stdout = String::from_utf8_lossy(&check_out.stdout);
    assert!(check_stdout.contains("module_code_id: mrn1:"));
    assert!(check_stdout.contains(HOST_BENCH_DISCLAIMER));

    let cid_out = Command::new(bin).arg("code-id").arg(&sec12_path).output().unwrap();
    assert!(cid_out.status.success());
    let cid_stdout = String::from_utf8_lossy(&cid_out.stdout);
    assert!(cid_stdout.contains("agent\tmrn1:"));

    let fmt_out = Command::new(bin).arg("fmt").arg(&sec12_path).output().unwrap();
    assert!(fmt_out.status.success());
    let fmt_stdout = String::from_utf8(fmt_out.stdout).unwrap();
    let reparsed = compile_source(&fmt_stdout).expect("formatted output must compile");
    let orig = compile_source(&fs::read_to_string(&sec12_path).unwrap()).unwrap();
    assert_eq!(orig.module_code_id, reparsed.module_code_id);

    // Running with `--manifest` alone (no `--grant-log` / `--deny-net`) MUST fail because rights never come from the manifest!
    let denied_run = Command::new(bin)
        .args(["run", sec12_path.to_str().unwrap(), "--manifest", manifest_path.to_str().unwrap()])
        .output()
        .unwrap();
    assert!(!denied_run.status.success());

    // Running with explicit `--grant-log` and `--deny-net DenyNet` succeeds and prints log + disclaimer:
    let ok_run = Command::new(bin)
        .args([
            "run",
            sec12_path.to_str().unwrap(),
            "--manifest",
            manifest_path.to_str().unwrap(),
            "--grant-log",
            "--deny-net",
            "DenyNet",
        ])
        .output()
        .unwrap();
    assert!(
        ok_run.status.success(),
        "marain run failed: {}",
        String::from_utf8_lossy(&ok_run.stderr)
    );
    let run_stdout = String::from_utf8_lossy(&ok_run.stdout);
    assert!(run_stdout.contains("log: [agent] started"));
    assert!(run_stdout.contains("log: [agent] network denied by policy"));
    assert!(run_stdout.contains(HOST_BENCH_DISCLAIMER));
}

#[test]
fn deep_parameterized_cap_handler_zero_shot_abort_freeze_and_owner_transfer() {
    let src = r#"
        effect Log {
            fn write(msg: String) -> Result<Unit, String>
        }

        effect Gate {
            fn check(n: U64) -> U64
        }

        handler CapBackedLog(sink: Cap<Log>) for Log {
            write(msg, resume) => match cap_invoke(borrow(sink), "Log", msg) {
                Ok(_bytes) => resume(Ok(())),
                Err(code) => resume(Err(code)),
            }
        }

        fn run_with_cap(sink: Cap<Log>, x: U64) -> {} Result<U64, String> {
            // Also verify `freeze(iso<Bytes>) -> val<Bytes>` allows safe immutable sharing without `move`:
            let owned = iso_new(b"immutable-header")
            let shared: val<Bytes> = freeze(move owned)
            let copy_a = val_get(shared)
            let copy_b = val_get(shared)
            let bonus = bytes_len(copy_a) + bytes_len(copy_b)

            handle ({
                match perform Log.write("step-1") {
                    Err(e) => return Err(e),
                    Ok(()) => (),
                }
                // Branch-consistent inline handler: resumes when `n <= 10`, else explicitly drops `resume` (0-shot abort!).
                let res: Result<U64, String> = handle ({
                    let a = perform Gate.check(x)
                    let b = perform Gate.check(x + 1)
                    a + b + bonus
                }) with Gate {
                    return(v) => Ok(v),
                    check(n, resume) => if n <= 10 {
                        resume(n * 10)
                    } else {
                        drop(resume)
                        Err("aborted_above_threshold")
                    }
                }
                match perform Log.write("step-2") {
                    Err(e) => Err(e),
                    Ok(()) => res,
                }
            }) with CapBackedLog(move sink)
        }
    "#;

    let core = compile_source(src).expect("compile deep handler example");
    let mut rt = BenchRuntime::new(8, 50_000);
    let actor1_cap = rt
        .cap_table
        .grant(
            1,
            "Log",
            CapPolicy {
                log_prefix: Some("[cap] ".to_string()),
                max_message_bytes: 64,
                max_calls: 8,
                canned_net_response: None,
            },
        )
        .unwrap();

    // 1. Deep resumption across two `Log.write` calls and two `Gate.check` calls (`x = 3` -> `30 + 40 + 32 = 102`):
    let ok_val = rt
        .eval_pure(
            &core,
            "run_with_cap",
            vec![Value::Cap(actor1_cap), Value::Int(3)],
            EvalBudget::default(),
        )
        .expect("eval deep handler");
    assert_eq!(ok_val, make_result_ok(Value::Int(102)));
    assert_eq!(rt.log_sink, vec!["[cap] step-1".to_string(), "[cap] step-2".to_string()]);

    // 2. Zero-shot abort (`x = 20` > 10): second `Gate.check(21)` never runs, outer `Log.write("step-2")` still runs!
    let abort_val = rt
        .eval_pure(
            &core,
            "run_with_cap",
            vec![Value::Cap(actor1_cap), Value::Int(20)],
            EvalBudget::default(),
        )
        .expect("eval 0-shot abort");
    assert_eq!(
        abort_val,
        make_result_err(Value::String("aborted_above_threshold".to_string()))
    );
    assert_eq!(rt.log_sink.len(), 4);

    // 3. Cross-actor ownership enforcement: transferring `actor1_cap` from actor 1 to actor 2 causes actor 1's use to trap with `WrongOwner`!
    rt.cap_table.transfer_owner(actor1_cap, 1, 2).unwrap();
    assert_eq!(
        rt.eval_pure(
            &core,
            "run_with_cap",
            vec![Value::Cap(actor1_cap), Value::Int(1)],
            EvalBudget::default(),
        ),
        Err(EvalError::CapabilityDenied(CapError::WrongOwner))
    );
}

#[test]
fn bounded_list_and_rfc_sec3_polymorphic_effect_map() {
    let src = r#"
        effect Counter {
            fn bump(v: U64) -> U64
        }

        rec {
            fn map_loop<T, U, effect e>(
                xs: List<T>,
                f: fn(T) -> {e} U,
                idx: U64,
                acc: List<U>,
                bound: U64,
            ) -> {e} Result<List<U>, String> {
                if idx >= list_len(borrow(xs)) {
                    Ok(acc)
                } else {
                    match list_get(borrow(xs), idx) {
                        None => Ok(acc),
                        Some(item) => {
                            let mapped = f(item)
                            match list_push(acc, mapped, bound) {
                                Err(e) => Err(e),
                                Ok(next_acc) => map_loop<T, U, {e}>(xs, f, idx + 1, next_acc, bound),
                            }
                        }
                    }
                }
            }
        }

        fn map_bounded<T, U, effect e>(xs: List<T>, f: fn(T) -> {e} U, bound: U64) -> {e} Result<List<U>, String> {
            map_loop<T, U, {e}>(xs, f, 0, list_empty<U>(), bound)
        }

        fn run_list_demo() -> {} Result<U64, String> {
            let l0 = list_empty<U64>()
            let l1 = match list_push(l0, 10, 3) { Ok(v) => v, Err(e) => return Err(e) }
            let l2 = match list_push(l1, 20, 3) { Ok(v) => v, Err(e) => return Err(e) }
            // Exceeding bound=2 on a 3rd push must return `Err("ListQuotaExceeded")`:
            let overflow_check = match list_push(l2, 30, 2) {
                Err(_e) => 1,
                Ok(_bad) => return Err("expected ListQuotaExceeded"),
            }
            let mapped_res = handle (
                map_bounded<U64, U64, {Counter}>(l2, |x: U64| -> {Counter} U64 { perform Counter.bump(x) }, 4)
            ) with Counter {
                bump(v, resume) => resume(v + 5),
            }
            match mapped_res {
                Err(e) => Err(e),
                Ok(out_list) => {
                    let a = match list_get(borrow(out_list), 0) { Some(v) => v, None => 0 }
                    let b = match list_get(borrow(out_list), 1) { Some(v) => v, None => 0 }
                    Ok(a + b + overflow_check)
                }
            }
        }
    "#;

    let core = compile_source(src).expect("compile polymorphic map & list");
    let mut rt = BenchRuntime::new(2, 50_000);
    let res = rt
        .eval_pure(&core, "run_list_demo", Vec::new(), EvalBudget::default())
        .expect("eval list demo");
    // (10 + 5) + (20 + 5) + 1 = 41
    assert_eq!(res, make_result_ok(Value::Int(41)));
}
