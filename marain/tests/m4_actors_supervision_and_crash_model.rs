// M4 test suite: exhaustive single-commit-point `MOVE` crash & cancellation state-space checker,
// bounded mailbox back-pressure, epoch fencing, local session-protocol & cyclic-wait refusal,
// supervisor `3`-restarts/60s quarantine, isolated recoverer reserve under sibling overload,
// companion `operation_id` + `OutcomeUnknown` log reconciliation (closing RFC 001 §16 for §12),
// and end-to-end M3 Wasm supervised actor execution.
// NOTE (MC-12.2, MC-12.3, RFC 001 §15): host-bench checks verify M4 actor and fault-injection models
// within stated bounds only and do not attest any MIND Core OS, kernel, or hardware guarantee.

use std::collections::HashMap;
use std::fs;
use std::path::PathBuf;
use std::process::Command;

use marain::actor::*;
use marain::compile_source;
use marain::eval::{make_result_ok, CapPolicy, EffectBinding, Value};
use marain::wasm_emit::compile_module_to_wasm;
use marain::wasm_rt::{decode_and_validate_wasm, WasmRuntime, WasmTrap};
use marain::HOST_BENCH_DISCLAIMER;

fn crate_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

fn make_test_system() -> (ActorSystem, SupervisorId) {
    let mut sys = ActorSystem::new();
    let sup = sys.create_root_supervisor(
        ReservePool {
            fuel: 50_000,
            memory_bytes: 512 * 1024,
        },
        ReservePool {
            fuel: 500_000,
            memory_bytes: 4 * 1024 * 1024,
        },
        ReservePool {
            fuel: 250,
            memory_bytes: 2048,
        },
    );
    (sys, sup)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum CrashPoint {
    BeforeStage,
    AfterStageBeforeCommit,
    AfterCommitInQueue,
    AfterCancelAttempt,
    AfterDequeueBeforeConsume,
    AfterConsumeBeforeReply,
    AfterReply,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum CrashTarget {
    None,
    SenderOnly,
    ReceiverOnly,
    SenderThenReceiver,
    ReceiverThenSender,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum CancelPlan {
    Never,
    WhileQueued,
    AfterDequeue,
    ExpireDeadlineWhileQueued,
    ExpireDeadlineAfterDequeue,
}

fn inject_crash(sys: &mut ActorSystem, target: CrashTarget, sender_id: u32, receiver_id: u32, now_ms: u64) {
    match target {
        CrashTarget::None => {}
        CrashTarget::SenderOnly => {
            let _ = sys.crash_actor(sender_id, now_ms, "InjectedSenderCrash");
            sys.verify_conservation_invariant().unwrap();
        }
        CrashTarget::ReceiverOnly => {
            let _ = sys.crash_actor(receiver_id, now_ms, "InjectedReceiverCrash");
            sys.verify_conservation_invariant().unwrap();
        }
        CrashTarget::SenderThenReceiver => {
            let _ = sys.crash_actor(sender_id, now_ms, "InjectedDualSenderFirst");
            sys.verify_conservation_invariant().unwrap();
            let _ = sys.crash_actor(receiver_id, now_ms + 1, "InjectedDualReceiverSecond");
            sys.verify_conservation_invariant().unwrap();
        }
        CrashTarget::ReceiverThenSender => {
            let _ = sys.crash_actor(receiver_id, now_ms, "InjectedDualReceiverFirst");
            sys.verify_conservation_invariant().unwrap();
            let _ = sys.crash_actor(sender_id, now_ms + 1, "InjectedDualSenderSecond");
            sys.verify_conservation_invariant().unwrap();
        }
    }
}

#[test]
fn exhaustive_state_space_move_commit_and_cancel_crash_model_conserves_ownership() {
    let crash_points = [
        CrashPoint::BeforeStage,
        CrashPoint::AfterStageBeforeCommit,
        CrashPoint::AfterCommitInQueue,
        CrashPoint::AfterCancelAttempt,
        CrashPoint::AfterDequeueBeforeConsume,
        CrashPoint::AfterConsumeBeforeReply,
        CrashPoint::AfterReply,
    ];
    let crash_targets = [
        CrashTarget::None,
        CrashTarget::SenderOnly,
        CrashTarget::ReceiverOnly,
        CrashTarget::SenderThenReceiver,
        CrashTarget::ReceiverThenSender,
    ];
    let cancel_plans = [
        CancelPlan::Never,
        CancelPlan::WhileQueued,
        CancelPlan::AfterDequeue,
        CancelPlan::ExpireDeadlineWhileQueued,
        CancelPlan::ExpireDeadlineAfterDequeue,
    ];

    let mut schedules_verified = 0usize;

    for &cp in &crash_points {
        for &ct in &crash_targets {
            for &cancel_plan in &cancel_plans {
                let (mut sys, sup) = make_test_system();
                let sender = sys
                    .spawn_actor(sup, ActorQuota::default(), RestartPolicy::default())
                    .unwrap();
                let receiver = sys
                    .spawn_actor(sup, ActorQuota::default(), RestartPolicy::default())
                    .unwrap();

                // Mint 3 distinct affine resources:
                // - `r_main`: traverses the phased MOVE / cancel / dequeue / consume pipeline under fault injection;
                // - `r_sender_local`: stays with sender to test sender-crash dead-letter accounting;
                // - `r_queued_bg`: sits queued in receiver's FIFO mailbox ahead/behind to test multi-envelope crash draining!
                let r_main = sys
                    .mint_resource(sender, "main-payload", b"exclusive-payload-main".to_vec())
                    .unwrap();
                let _r_sender_local = sys
                    .mint_resource(sender, "sender-local", b"exclusive-local".to_vec())
                    .unwrap();
                let r_queued_bg = sys
                    .mint_resource(sender, "bg-queued", b"exclusive-bg".to_vec())
                    .unwrap();
                sys.verify_conservation_invariant().unwrap();

                // Enqueue `r_queued_bg` first, then dequeue it into `receiver` so `receiver` also holds a live resource!
                let bg_ticket = sys
                    .send_move(
                        sender,
                        receiver,
                        None,
                        "BgSeed",
                        Value::Int(1),
                        Some(r_queued_bg),
                        10,
                        1_000,
                    )
                    .unwrap();
                sys.verify_conservation_invariant().unwrap();
                let _bg_msg = sys.dequeue_next(receiver).unwrap().unwrap();
                let _ = bg_ticket;
                sys.verify_conservation_invariant().unwrap();

                // Atomic boundary 1: BeforeStage
                if cp == CrashPoint::BeforeStage {
                    inject_crash(&mut sys, ct, sender.actor_id, receiver.actor_id, 100);
                }

                // Stage MOVE send of `r_main`:
                let staged_res = sys.stage_move_send(
                    sender,
                    receiver,
                    None,
                    "Process",
                    Value::String("work".to_string()),
                    Some(r_main),
                    11,
                    500,
                );
                sys.verify_conservation_invariant().unwrap();

                // Atomic boundary 2: AfterStageBeforeCommit
                if cp == CrashPoint::AfterStageBeforeCommit {
                    inject_crash(&mut sys, ct, sender.actor_id, receiver.actor_id, 110);
                }

                let ticket_opt = match staged_res {
                    Err(refused) => {
                        assert_eq!(refused.returned_resource, Some(r_main));
                        None
                    }
                    Ok(staged) => {
                        let committed = sys.commit_staged_send(staged);
                        sys.verify_conservation_invariant().unwrap();
                        match committed {
                            Ok(t) => Some(t),
                            Err(refused) => {
                                assert_eq!(refused.returned_resource, Some(r_main));
                                None
                            }
                        }
                    }
                };

                // Atomic boundary 3: AfterCommitInQueue
                if cp == CrashPoint::AfterCommitInQueue {
                    inject_crash(&mut sys, ct, sender.actor_id, receiver.actor_id, 120);
                }

                // Pre-dequeue cancellation / deadline expiry plans:
                if let Some(ref t) = ticket_opt {
                    match cancel_plan {
                        CancelPlan::WhileQueued => {
                            let _ = sys.cancel_ticket(t.ticket_id);
                            sys.verify_conservation_invariant().unwrap();
                        }
                        CancelPlan::ExpireDeadlineWhileQueued => {
                            let _ = sys.expire_ticket_deadline(t.ticket_id, 600);
                            sys.verify_conservation_invariant().unwrap();
                        }
                        _ => {}
                    }
                }

                // Atomic boundary 4: AfterCancelAttempt (pre-dequeue)
                if cp == CrashPoint::AfterCancelAttempt
                    && matches!(
                        cancel_plan,
                        CancelPlan::WhileQueued | CancelPlan::ExpireDeadlineWhileQueued
                    )
                {
                    inject_crash(&mut sys, ct, sender.actor_id, receiver.actor_id, 130);
                }

                // Attempt receiver dequeue:
                let dequeued_opt = match sys.dequeue_next(receiver) {
                    Ok(msg_opt) => msg_opt,
                    Err(_) => None,
                };
                sys.verify_conservation_invariant().unwrap();

                // Post-dequeue cancellation / deadline expiry plans:
                if let Some(ref t) = ticket_opt {
                    match cancel_plan {
                        CancelPlan::AfterDequeue => {
                            if let Ok(cres) = sys.cancel_ticket(t.ticket_id) {
                                if dequeued_opt.is_some() {
                                    // Once dequeued, cancellation MUST be TooLate and receiver keeps `r_main`!
                                    assert!(matches!(cres, CancelResult::CancelTooLate { .. }));
                                }
                            }
                            sys.verify_conservation_invariant().unwrap();
                        }
                        CancelPlan::ExpireDeadlineAfterDequeue => {
                            let _ = sys.expire_ticket_deadline(t.ticket_id, 600);
                            sys.verify_conservation_invariant().unwrap();
                        }
                        _ => {}
                    }
                }

                if cp == CrashPoint::AfterCancelAttempt
                    && !matches!(
                        cancel_plan,
                        CancelPlan::WhileQueued | CancelPlan::ExpireDeadlineWhileQueued
                    )
                {
                    inject_crash(&mut sys, ct, sender.actor_id, receiver.actor_id, 135);
                }

                // Atomic boundary 5: AfterDequeueBeforeConsume
                if cp == CrashPoint::AfterDequeueBeforeConsume {
                    inject_crash(&mut sys, ct, sender.actor_id, receiver.actor_id, 140);
                }

                // Receiver consumes `r_main` if it is still alive at `receiver.epoch` and acquired `r_main`:
                if let Some(ref msg) = dequeued_opt {
                    if let Some(rid) = msg.acquired_resource {
                        let _ = sys.consume_resource(receiver, rid);
                        sys.verify_conservation_invariant().unwrap();
                    }
                }

                // Atomic boundary 6: AfterConsumeBeforeReply
                if cp == CrashPoint::AfterConsumeBeforeReply {
                    inject_crash(&mut sys, ct, sender.actor_id, receiver.actor_id, 150);
                }

                if let Some(ref t) = ticket_opt {
                    let _ = sys.reply_ticket(receiver, t.ticket_id, Value::Int(99));
                    sys.verify_conservation_invariant().unwrap();
                }

                // Atomic boundary 7: AfterReply
                if cp == CrashPoint::AfterReply {
                    inject_crash(&mut sys, ct, sender.actor_id, receiver.actor_id, 160);
                }

                // Final drain: fail root supervisor to verify every remaining resource across all schedules
                // transitions cleanly with 0 dual-owner states and 0 unaccounted loss!
                sys.fail_supervisor(sup).unwrap();
                sys.verify_conservation_invariant().unwrap();

                // After root supervisor termination, live_owners MUST be 0 for all 3 resources,
                // and each resource MUST sit in either `ConsumedAccounted` or `DeadLetterAccounted`!
                for tracked in sys.resources.values() {
                    assert!(
                        matches!(
                            tracked.location,
                            ResourceLocation::ConsumedAccounted { .. }
                                | ResourceLocation::DeadLetterAccounted { .. }
                        ),
                        "unexpected post-shutdown location: {:?}",
                        tracked
                    );
                }

                schedules_verified += 1;
            }
        }
    }

    assert_eq!(schedules_verified, 7 * 5 * 5);
}

#[test]
fn bounded_mailbox_full_queue_and_message_size_backpressure_preserve_sender_ownership() {
    let (mut sys, sup) = make_test_system();
    let sender = sys
        .spawn_actor(sup, ActorQuota::default(), RestartPolicy::default())
        .unwrap();
    let receiver = sys
        .spawn_actor(
            sup,
            ActorQuota {
                fuel_quota: 20_000,
                memory_quota_bytes: 128 * 1024,
                mailbox_capacity: 2,
                max_message_bytes: 64,
            },
            RestartPolicy::default(),
        )
        .unwrap();

    let r1 = sys.mint_resource(sender, "r1", b"1111".to_vec()).unwrap();
    let r2 = sys.mint_resource(sender, "r2", b"2222".to_vec()).unwrap();
    let r3 = sys.mint_resource(sender, "r3", b"3333".to_vec()).unwrap();
    let r_big = sys
        .mint_resource(sender, "rbig", vec![b'X'; 128])
        .unwrap();

    // 1. Oversized message rejected BEFORE commit; `sender` retains exclusive ownership of `r_big`!
    let too_big = sys
        .send_move(
            sender,
            receiver,
            None,
            "Push",
            Value::Unit,
            Some(r_big),
            1,
            1_000,
        )
        .unwrap_err();
    assert!(matches!(too_big.error, ActorError::MessageTooLarge { .. }));
    assert_eq!(too_big.returned_resource, Some(r_big));
    assert_eq!(
        sys.resources[&r_big].location,
        ResourceLocation::OwnedByActor(sender)
    );
    sys.verify_conservation_invariant().unwrap();

    // 2. Fill bounded FIFO mailbox to capacity (2 messages):
    let _t1 = sys
        .send_move(sender, receiver, None, "Push", Value::Int(1), Some(r1), 2, 1_000)
        .unwrap();
    let _t2 = sys
        .send_move(sender, receiver, None, "Push", Value::Int(2), Some(r2), 3, 1_000)
        .unwrap();
    sys.verify_conservation_invariant().unwrap();

    // 3. 3rd send hits `FullQueue` back-pressure BEFORE commit and returns `r3` cleanly to `sender`!
    let full = sys
        .send_move(sender, receiver, None, "Push", Value::Int(3), Some(r3), 4, 1_000)
        .unwrap_err();
    assert_eq!(
        full,
        SendMoveError {
            error: ActorError::FullQueue {
                target: receiver.actor_id,
                capacity: 2,
            },
            returned_resource: Some(r3),
        }
    );
    assert_eq!(
        sys.resources[&r3].location,
        ResourceLocation::OwnedByActor(sender)
    );
    sys.verify_conservation_invariant().unwrap();

    // 4. Dequeue 1 FIFO message (`r1`), freeing 1 slot; `sender` can now commit `r3`!
    let m1 = sys.dequeue_next(receiver).unwrap().unwrap();
    assert_eq!(m1.seq, 1);
    assert_eq!(m1.acquired_resource, Some(r1));
    let _t3 = sys
        .send_move(sender, receiver, None, "Push", Value::Int(3), Some(r3), 5, 1_000)
        .unwrap();
    sys.verify_conservation_invariant().unwrap();
}

#[test]
fn tickets_commit_boundary_cancellation_and_stale_epoch_fencing() {
    let (mut sys, sup) = make_test_system();
    let caller = sys
        .spawn_actor(sup, ActorQuota::default(), RestartPolicy::default())
        .unwrap();
    let target_v1 = sys
        .spawn_actor(sup, ActorQuota::default(), RestartPolicy::default())
        .unwrap();

    // 1. Pre-commit (in-queue) cancellation reclaims resource cleanly to caller:
    let r_cancel = sys
        .mint_resource(caller, "reclaimable", b"alpha".to_vec())
        .unwrap();
    let t_cancel = sys
        .send_move(
            caller,
            target_v1,
            None,
            "Work",
            Value::Unit,
            Some(r_cancel),
            100,
            5_000,
        )
        .unwrap();
    assert!(matches!(
        sys.resources[&r_cancel].location,
        ResourceLocation::InMailbox { .. }
    ));

    let cancel_res = sys.cancel_ticket(t_cancel.ticket_id).unwrap();
    assert_eq!(
        cancel_res,
        CancelResult::CancelledBeforeCommit {
            reclaimed_to_caller: true,
            resource_id: Some(r_cancel),
        }
    );
    assert_eq!(
        sys.resources[&r_cancel].location,
        ResourceLocation::OwnedByActor(caller)
    );
    assert_eq!(
        sys.ticket_outcome(t_cancel.ticket_id).unwrap(),
        &OpOutcome::NotStarted("CancelledBeforeCommit".to_string())
    );
    assert_eq!(sys.dequeue_next(target_v1).unwrap(), None);
    sys.verify_conservation_invariant().unwrap();

    // 2. Post-dequeue cancellation returns `CancelTooLate`, leaves ownership with receiver, and yields `OutcomeUnknown`:
    let t_late = sys
        .send_move(
            caller,
            target_v1,
            None,
            "Work",
            Value::Unit,
            Some(r_cancel),
            101,
            5_000,
        )
        .unwrap();
    let msg = sys.dequeue_next(target_v1).unwrap().unwrap();
    assert_eq!(msg.acquired_resource, Some(r_cancel));
    assert_eq!(
        sys.resources[&r_cancel].location,
        ResourceLocation::OwnedByActor(target_v1)
    );

    let late_res = sys.cancel_ticket(t_late.ticket_id).unwrap();
    assert_eq!(
        late_res,
        CancelResult::CancelTooLate {
            outcome: OpOutcome::OutcomeUnknown {
                op_id: 101,
                cause: "CancelledAfterCommit".to_string(),
            }
        }
    );
    // Receiver STILL holds exclusive ownership of `r_cancel`!
    assert_eq!(
        sys.resources[&r_cancel].location,
        ResourceLocation::OwnedByActor(target_v1)
    );
    sys.verify_conservation_invariant().unwrap();

    // 3. Crash `target_v1` -> restarts at `epoch = 2`; stale sends & stale replies from `epoch = 1` are fenced!
    sys.crash_actor(target_v1.actor_id, 200, "SimulatedCrash").unwrap();
    let target_v2 = sys.current_instance(target_v1.actor_id).unwrap();
    assert_eq!(target_v2.epoch, 2);

    // Late reply pretending to come from `target_v1` (`epoch = 1`) or from `target_v2` on an `epoch = 1` ticket is rejected with `StaleEpoch`!
    assert_eq!(
        sys.reply_ticket(target_v1, t_late.ticket_id, Value::Int(1)),
        Err(ActorError::StaleEpoch {
            actor_id: target_v1.actor_id,
            expected_epoch: 2,
            found_epoch: 1,
        })
    );
    assert_eq!(
        sys.reply_ticket(target_v2, t_late.ticket_id, Value::Int(1)),
        Err(ActorError::StaleEpoch {
            actor_id: target_v2.actor_id,
            expected_epoch: 2,
            found_epoch: 1,
        })
    );

    // Sending a newly minted resource to stale `target_v1` (`epoch = 1`) is fenced before commit (`StaleEpoch`)!
    let r_fenced = sys
        .mint_resource(caller, "fenced", b"beta".to_vec())
        .unwrap();
    let stale_send = sys
        .send_move(
            caller,
            target_v1,
            None,
            "Work",
            Value::Unit,
            Some(r_fenced),
            102,
            5_000,
        )
        .unwrap_err();
    assert_eq!(
        stale_send,
        SendMoveError {
            error: ActorError::StaleEpoch {
                actor_id: target_v1.actor_id,
                expected_epoch: 2,
                found_epoch: 1,
            },
            returned_resource: Some(r_fenced),
        }
    );
    assert_eq!(
        sys.resources[&r_fenced].location,
        ResourceLocation::OwnedByActor(caller)
    );
    sys.verify_conservation_invariant().unwrap();
}

#[test]
fn session_protocol_sequence_validation_and_cyclic_wait_detection() {
    let (mut sys, sup) = make_test_system();
    let a = sys
        .spawn_actor(sup, ActorQuota::default(), RestartPolicy::default())
        .unwrap();
    let b = sys
        .spawn_actor(sup, ActorQuota::default(), RestartPolicy::default())
        .unwrap();
    let c = sys
        .spawn_actor(sup, ActorQuota::default(), RestartPolicy::default())
        .unwrap();

    // 1. Session state machine: `Idle --Open--> Ready --Write*--> Ready --Commit--> Committed --Close--> Closed`
    let sess = sys.open_protocol_session(SessionProtocol::transactional_stream());
    assert_eq!(sys.session_state(sess), Some("Idle"));

    let payload_res = sys
        .mint_resource(a, "stream-chunk", b"chunk-0".to_vec())
        .unwrap();

    // Out-of-order `Write` before `Open` MUST be rejected before commit and leave `payload_res` with `a`!
    let bad_write = sys
        .send_move(
            a,
            b,
            Some(sess),
            "Write",
            Value::Unit,
            Some(payload_res),
            1,
            5_000,
        )
        .unwrap_err();
    assert_eq!(
        bad_write.error,
        ActorError::Protocol(ProtocolError::InvalidSequence {
            session_id: sess,
            current_state: "Idle".to_string(),
            attempted_op: "Write".to_string(),
        })
    );
    assert_eq!(
        sys.resources[&payload_res].location,
        ResourceLocation::OwnedByActor(a)
    );

    // Valid transition chain: `Open -> Write -> Commit -> Close`
    sys.send_move(a, b, Some(sess), "Open", Value::Unit, None, 2, 5_000)
        .unwrap();
    assert_eq!(sys.session_state(sess), Some("Ready"));
    sys.send_move(
        a,
        b,
        Some(sess),
        "Write",
        Value::Unit,
        Some(payload_res),
        3,
        5_000,
    )
    .unwrap();
    assert_eq!(sys.session_state(sess), Some("Ready"));

    // Out-of-order `Close` before `Commit` refused:
    let bad_close = sys
        .send_move(a, b, Some(sess), "Close", Value::Unit, None, 4, 5_000)
        .unwrap_err();
    assert!(matches!(
        bad_close.error,
        ActorError::Protocol(ProtocolError::InvalidSequence { .. })
    ));

    sys.send_move(a, b, Some(sess), "Commit", Value::Unit, None, 5, 5_000)
        .unwrap();
    assert_eq!(sys.session_state(sess), Some("Committed"));
    sys.send_move(a, b, Some(sess), "Close", Value::Unit, None, 6, 5_000)
        .unwrap();
    assert_eq!(sys.session_state(sess), Some("Closed"));

    // Further calls after `Closed` refused:
    assert!(matches!(
        sys.send_move(a, b, Some(sess), "Open", Value::Unit, None, 7, 5_000),
        Err(SendMoveError {
            error: ActorError::Protocol(ProtocolError::InvalidSequence { .. }),
            ..
        })
    ));

    // 2. Synchronous wait-graph cycle detection (`A -> B -> C -> A` and `A -> B -> A`):
    let t_ab = sys
        .send_move(a, b, None, "RpcAB", Value::Unit, None, 10, 5_000)
        .unwrap();
    let t_bc = sys
        .send_move(b, c, None, "RpcBC", Value::Unit, None, 11, 5_000)
        .unwrap();
    let t_ba = sys
        .send_move(b, a, None, "RpcBA", Value::Unit, None, 12, 5_000)
        .unwrap();
    let t_ca = sys
        .send_move(c, a, None, "RpcCA", Value::Unit, None, 13, 5_000)
        .unwrap();

    sys.begin_sync_wait(a, t_ab.ticket_id).unwrap();
    // Direct 2-actor cycle `B -> A` while `A -> B` refused!
    assert_eq!(
        sys.begin_sync_wait(b, t_ba.ticket_id),
        Err(ActorError::Protocol(ProtocolError::CyclicWait {
            cycle: vec![b.actor_id, a.actor_id, b.actor_id],
        }))
    );

    // Transitive 3-actor cycle: `A -> B` and `B -> C` allowed; `C -> A` refused!
    sys.begin_sync_wait(b, t_bc.ticket_id).unwrap();
    assert_eq!(
        sys.begin_sync_wait(c, t_ca.ticket_id),
        Err(ActorError::Protocol(ProtocolError::CyclicWait {
            cycle: vec![c.actor_id, a.actor_id, b.actor_id, c.actor_id],
        }))
    );
    sys.verify_conservation_invariant().unwrap();
}

#[test]
fn supervision_restart_budget_quarantine_failure_cascade_and_recoverer_reserve() {
    let mut sys = ActorSystem::new();
    let recoverer_reserve = ReservePool {
        fuel: 4_000,
        memory_bytes: 64 * 1024,
    };
    let child_pool = ReservePool {
        fuel: 100_000,
        memory_bytes: 512 * 1024,
    };
    let step_cost = ReservePool {
        fuel: 200,
        memory_bytes: 2048,
    };
    let root_sup = sys.create_root_supervisor(recoverer_reserve, child_pool, step_cost);

    // 1. Partitioned `recoverer_reserve`: spawning children up to 100% of `child_pool` NEVER touches `recoverer_reserve`!
    let heavy_quota = ActorQuota {
        fuel_quota: 40_000,
        memory_quota_bytes: 200 * 1024,
        mailbox_capacity: 4,
        max_message_bytes: 1024,
    };
    let sibling_1 = sys
        .spawn_actor(root_sup, heavy_quota, RestartPolicy::default())
        .unwrap();
    let sibling_2 = sys
        .spawn_actor(root_sup, heavy_quota, RestartPolicy::default())
        .unwrap();
    // Remaining `child_pool` is `(20_000 fuel, 112 KiB)`; spawning a 3rd 40k-fuel child is refused WITHOUT touching `recoverer_reserve`!
    assert_eq!(
        sys.spawn_actor(root_sup, heavy_quota, RestartPolicy::default()),
        Err(ActorError::ChildPoolExhausted {
            supervisor: root_sup
        })
    );
    assert_eq!(sys.supervisors[&root_sup].recoverer_reserve, recoverer_reserve);

    // 2. Sibling CPU & memory overload (`sibling_1` burns 100% of its fuel & memory) leaves `recoverer_reserve` intact
    //    for the supervisor to run recovery, and `3`-restarts/60s transitions to `Quarantined` on the 4th crash!
    assert_eq!(
        sys.overload_and_crash_actor(sibling_1.actor_id, 1_000).unwrap(),
        ActorLifecycle::Running
    );
    assert_eq!(sys.actors[&sibling_1.actor_id].epoch, 2);
    assert_eq!(
        sys.overload_and_crash_actor(sibling_1.actor_id, 15_000).unwrap(),
        ActorLifecycle::Running
    );
    assert_eq!(sys.actors[&sibling_1.actor_id].epoch, 3);
    assert_eq!(
        sys.overload_and_crash_actor(sibling_1.actor_id, 30_000).unwrap(),
        ActorLifecycle::Running
    );
    assert_eq!(sys.actors[&sibling_1.actor_id].epoch, 4);

    // 4th crash inside the 60,000 ms window exhausts the 3-restart budget -> `Quarantined`!
    let fourth = sys.overload_and_crash_actor(sibling_1.actor_id, 45_000).unwrap();
    assert!(matches!(
        fourth,
        ActorLifecycle::Quarantined {
            crashes_in_window: 4,
            ..
        }
    ));
    assert_eq!(sys.actors[&sibling_1.actor_id].epoch, 5);

    // Verify `recoverer_reserve` was charged ONLY the 4 deterministic recovery steps (4 * 200 = 800 fuel),
    // completely insulated from `sibling_1` burning 4 * 40,000 = 160,000 child fuel!
    assert_eq!(
        sys.supervisors[&root_sup].recoverer_reserve.fuel,
        recoverer_reserve.fuel - 4 * step_cost.fuel
    );
    assert_eq!(
        sys.supervisors[&root_sup].recoverer_reserve.memory_bytes,
        recoverer_reserve.memory_bytes - 4 * step_cost.memory_bytes
    );

    // Sending to a quarantined actor is explicitly refused with `ActorQuarantined`:
    let quarantined_inst = sys.current_instance(sibling_1.actor_id).unwrap();
    assert_eq!(
        sys.send_move(
            sibling_2,
            quarantined_inst,
            None,
            "Ping",
            Value::Unit,
            None,
            1,
            5_000
        ),
        Err(SendMoveError {
            error: ActorError::ActorQuarantined(sibling_1.actor_id),
            returned_resource: None,
        })
    );

    // 3. Sliding 60s window aging on `sibling_2`: 3 crashes at t=1s..5s, then 4th crash at t=70s (>60s later) restarts cleanly!
    assert_eq!(
        sys.crash_actor(sibling_2.actor_id, 1_000, "c1").unwrap(),
        ActorLifecycle::Running
    );
    assert_eq!(
        sys.crash_actor(sibling_2.actor_id, 3_000, "c2").unwrap(),
        ActorLifecycle::Running
    );
    assert_eq!(
        sys.crash_actor(sibling_2.actor_id, 5_000, "c3").unwrap(),
        ActorLifecycle::Running
    );
    assert_eq!(
        sys.crash_actor(sibling_2.actor_id, 70_000, "c4_after_window")
            .unwrap(),
        ActorLifecycle::Running
    );

    // 4. Hierarchical supervisor failure cascade (`root_sup -> sub_sup -> leaf_actor`):
    let sub_sup = sys
        .create_child_supervisor(
            root_sup,
            ReservePool {
                fuel: 1_000,
                memory_bytes: 16 * 1024,
            },
            ReservePool {
                fuel: 15_000,
                memory_bytes: 64 * 1024,
            },
            ReservePool {
                fuel: 100,
                memory_bytes: 1024,
            },
        )
        .unwrap();
    let leaf = sys
        .spawn_actor(
            sub_sup,
            ActorQuota {
                fuel_quota: 10_000,
                memory_quota_bytes: 32 * 1024,
                mailbox_capacity: 4,
                max_message_bytes: 512,
            },
            RestartPolicy::default(),
        )
        .unwrap();
    let leaf_res = sys
        .mint_resource(leaf, "leaf-owned", b"sub-tree-data".to_vec())
        .unwrap();

    // Failing `sub_sup` terminates `leaf` and drains `leaf_res` to `DeadLetterAccounted`, while `sibling_2` under `root_sup` stays `Running`!
    sys.fail_supervisor(sub_sup).unwrap();
    assert!(!sys.supervisors[&sub_sup].alive);
    assert!(matches!(
        sys.actors[&leaf.actor_id].lifecycle,
        ActorLifecycle::TerminatedBySupervisor { supervisor } if supervisor == sub_sup
    ));
    assert!(matches!(
        sys.resources[&leaf_res].location,
        ResourceLocation::DeadLetterAccounted { supervisor, .. } if supervisor == sub_sup
    ));
    assert_eq!(
        sys.actors[&sibling_2.actor_id].lifecycle,
        ActorLifecycle::Running
    );
    sys.verify_conservation_invariant().unwrap();
}

#[test]
fn rfc001_sec12_and_sec16_operation_id_deduplication_and_outcome_unknown_reconciliation() {
    // Companion contract `mind:restricted-log-v2` closing RFC 001 §16 line 478 for §12's logging actor:
    let mut log_svc = AuditedLogService::new("[agent] ", 64, 3, 4, 16);
    let actor_id = 7;

    // 1. Pre-commit policy refusal (`DeniedPrefix` / `TooLarge`) -> `NotStarted`, zero quota charged:
    assert_eq!(
        log_svc.submit_append(actor_id, 1, "unprefixed message", false),
        AuditedAppendOutcome::NotStarted(LogRefusal::DeniedPrefix)
    );
    assert_eq!(
        log_svc.reconcile(actor_id, 1),
        ReconcileStatus::ConfirmedNotStarted
    );
    assert!(log_svc.committed_entries.is_empty());

    // 2. Normal commit (`op_id = 2`, `"[agent] started"`) -> `Completed(seq = 1)`:
    assert_eq!(
        log_svc.submit_append(actor_id, 2, "[agent] started", false),
        AuditedAppendOutcome::Completed(LogReceipt {
            seq: 1,
            deduplicated: false,
        })
    );

    // 3. Transport/reply failure AFTER commit (`op_id = 3`, `"[agent] network denied by policy"`)
    //    returns `OutcomeUnknown { op_id: 3 }` instead of misleading `Unavailable`:
    assert_eq!(
        log_svc.submit_append(actor_id, 3, "[agent] network denied by policy", true),
        AuditedAppendOutcome::OutcomeUnknown { op_id: 3 }
    );
    assert_eq!(log_svc.committed_entries.len(), 2);

    // 4. Reconciliation & idempotent retry using `op_id = 3` recover receipt `seq = 2` WITHOUT duplicate log lines!
    assert_eq!(
        log_svc.reconcile(actor_id, 3),
        ReconcileStatus::Committed(LogReceipt {
            seq: 2,
            deduplicated: true,
        })
    );
    assert_eq!(
        log_svc.submit_append(actor_id, 3, "[agent] network denied by policy", false),
        AuditedAppendOutcome::Completed(LogReceipt {
            seq: 2,
            deduplicated: true,
        })
    );
    assert_eq!(
        log_svc.committed_entries.len(),
        2,
        "idempotent retry must never duplicate committed audit log entries"
    );
}

#[test]
fn end_to_end_m3_wasm_actor_supervision_and_cli_sim_actors() {
    let src_path = crate_root().join("examples/m4_supervised_pipeline.mrn");
    let src = fs::read_to_string(&src_path).expect("read m4_supervised_pipeline.mrn");
    let core = compile_source(&src).expect("compile m4 example");
    let wasm = compile_module_to_wasm(&core).expect("emit wasm");
    let comp = decode_and_validate_wasm(&wasm, 64).expect("validate wasm");

    let (mut sys, sup) = make_test_system();
    let worker_v1 = sys
        .spawn_actor(
            sup,
            ActorQuota {
                fuel_quota: 5_000,
                memory_quota_bytes: 128 * 1024,
                mailbox_capacity: 4,
                max_message_bytes: 1024,
            },
            RestartPolicy::default(),
        )
        .unwrap();

    let mut wrt = WasmRuntime::new(8, 16);
    let log_cap = wrt
        .cap_table
        .grant(
            worker_v1.actor_id,
            "Log",
            CapPolicy {
                log_prefix: Some("[sup-worker] ".to_string()),
                max_message_bytes: 128,
                max_calls: 16,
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

    // 1. Healthy supervised Wasm turn executes `handle_batch("job-1", 4) -> Ok(40)`:
    let ok_val = sys
        .execute_wasm_actor_turn(
            &mut wrt,
            &comp,
            worker_v1,
            "handle_batch",
            &[Value::String("job-1".to_string()), Value::Int(4)],
            &bindings,
            100,
        )
        .unwrap();
    assert_eq!(ok_val, make_result_ok(Value::Int(40)));
    assert_eq!(
        wrt.log_sink,
        vec!["[sup-worker] processed:job-1".to_string()]
    );

    // 2. Runaway Wasm turn (`runaway_worker`) hits `WasmTrap::OutOfFuel`, automatically triggering supervisor
    //    crash cleanup, dead-letter drain of any unconsumed resource, and epoch bump `1 -> 2`!
    let doomed_res = sys
        .mint_resource(worker_v1, "unconsumed", b"in-flight".to_vec())
        .unwrap();
    let trap_err = sys
        .execute_wasm_actor_turn(
            &mut wrt,
            &comp,
            worker_v1,
            "runaway_worker",
            &[Value::Int(0)],
            &HashMap::new(),
            250,
        )
        .unwrap_err();
    assert_eq!(
        trap_err,
        ActorError::WasmExecutionTrap {
            actor: worker_v1,
            trap: WasmTrap::OutOfFuel,
        }
    );
    let worker_v2 = sys.current_instance(worker_v1.actor_id).unwrap();
    assert_eq!(worker_v2.epoch, 2);
    assert!(matches!(
        sys.resources[&doomed_res].location,
        ResourceLocation::DeadLetterAccounted { .. }
    ));

    // Re-executing `worker_v2` at `epoch = 2` succeeds cleanly!
    let recovered_val = sys
        .execute_wasm_actor_turn(
            &mut wrt,
            &comp,
            worker_v2,
            "handle_batch",
            &[Value::String("job-2".to_string()), Value::Int(7)],
            &bindings,
            300,
        )
        .unwrap();
    assert_eq!(recovered_val, make_result_ok(Value::Int(70)));
    sys.verify_conservation_invariant().unwrap();

    // 3. CLI `marain sim-actors examples/m4_supervised_pipeline.mrn` end-to-end check:
    let exe = env!("CARGO_BIN_EXE_marain");
    let out = Command::new(exe)
        .arg("sim-actors")
        .arg(&src_path)
        .output()
        .expect("run marain sim-actors");
    assert!(
        out.status.success(),
        "sim-actors failed: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(stdout.contains("OK: M4 supervised actor simulation completed"));
    assert!(stdout.contains("log: [m4-worker] processed:alpha"));
    assert!(stdout.contains("conservation_invariant: verified"));
    assert!(stdout.contains(HOST_BENCH_DISCLAIMER));
}
