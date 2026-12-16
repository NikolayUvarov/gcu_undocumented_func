//! A developer's release across its restart (751-EFF-0023): the command kept in the private `update` file before the
//! apply and read back after it; the answer from the updater's view: updated and confirmed, waiting on trial, fallen
//! back, or no restart at all.
#![allow(dead_code)]
extern crate alloc;
#[path = "../libmind/src/sha256.rs"] mod sha256;
#[path = "../effector/src/session.rs"] mod session;
use session::{Accepted, Command, Failure, Final, Outcome, Session, Time};
#[path = "../effector/src/update.rs"] mod update;
use update::*;

fn pending() -> Pending {
    Pending {
        id: "20261030120000.000000001_000042".into(), agent_id: "mind_09dca8b4def0f6e6".into(), action: "update_agent".into(), program: "MIND Core".into(),
        payload: r#"{"size":4096,"sha256":"aa","tries":1}"#.into(), expires_unix: Some(1_793_000_000), received_unix: Some(1_792_999_000),
        at_ms: 400_000, boot_unix: Some(1_792_998_700), running: 202610290937, staged: 202610301200,
    }
}

fn view(slot: u8, running: u64, recorded: u8, confirmed: bool, failure: &str) -> View<'_> {
    View { slot, trial: slot != 0, running, recorded, confirmed, staged: 0, failure }
}

#[test]
fn the_command_is_kept_whole_across_the_restart() {
    let p = pending();
    let text = write(&p).unwrap();
    assert!(text.starts_with(HEADER) && text.ends_with("payload {\"size\":4096,\"sha256\":\"aa\",\"tries\":1}\n"), "{text}");
    assert_eq!(read(text.as_bytes()), Some(p.clone()));
    // A payload with a newline or the key's own text stays whole: it is the rest of the file.
    let odd = Pending { payload: "line one\npayload two".into(), program: String::new(), expires_unix: None, received_unix: None, boot_unix: None, ..p.clone() };
    assert_eq!(read(write(&odd).unwrap().as_bytes()), Some(odd));
    assert_eq!(write(&Pending { program: "two\nlines".into(), ..p.clone() }), None);
    // Cut, or not this file's form: not read.
    assert_eq!(read(&text.as_bytes()[..text.len() - 1]), None);
    assert_eq!(read(text.replace("running 202610290937", "running x").as_bytes()), None);
    assert_eq!(read(b"effector-journal 1\n"), None);
}

#[test]
fn a_restart_is_a_lower_uptime_or_another_boot_time() {
    let p = pending();
    assert!(restarted(&p, 30_000, None), "the uptime started again");
    assert!(!restarted(&p, 500_000, Some(1_792_998_701)), "the same boot, the agent alone restarted");
    assert!(restarted(&p, 500_000, Some(1_792_999_400)), "a later boot that took longer than the first one's uptime");
    assert!(!restarted(&p, 500_000, None), "no clock: the uptime decides");
}

#[test]
fn the_answer_follows_the_updaters_view() {
    let p = pending();
    let answer = |v: Verdict| match v { Verdict::Answer { exit_code, stdout, error } => (exit_code, stdout, error), Verdict::Wait => panic!("waits") };
    assert_eq!(answer(verdict(&p, true, Some(&view(b'B', p.staged, b'B', true, "")), None, 3000)), (0, "updated 202610301200, slot B confirmed".into(), ""));
    // On trial, not yet confirmed: it waits, up to the kernel's deadline and the updater's margin.
    assert_eq!(verdict(&p, true, Some(&view(b'B', p.staged, b'B', false, "")), None, 3000), Verdict::Wait);
    assert_eq!(answer(verdict(&p, true, Some(&view(b'B', p.staged, b'B', false, "")), None, CONFIRM_WAIT_MS)).2, "not-confirmed");
    // Back in the old slot: the trial failed and the kernel fell back.
    let (code, stdout, error) = answer(verdict(&p, true, Some(&view(b'A', p.running, b'B', false, "apply: Trial")), None, 3000));
    assert_eq!((code, error), (1, "fell-back"));
    assert_eq!(stdout, "fell back: slot A runs version 202610290937, not 202610301200; the updater: apply: Trial");
    let mut fallback = view(b'A', p.running, b'B', false, "slot B trial accounting incomplete (1 tries left), booted fallback A: check EFI record writes");
    fallback.trial = false;
    fallback.staged = p.staged;
    let (code, text, why) = answer(verdict(&p, true, Some(&fallback), Some(Trial::NoTrial), 0));
    assert_eq!((code, why), (1, "fell-back"));
    assert!(text.contains("trial accounting incomplete") && !text.contains("updated "));
    // No restart since the apply: the agent alone restarted.
    assert_eq!(answer(verdict(&p, false, Some(&view(b'A', p.running, b'B', false, "")), None, 0)).2, "restart");
    // No view yet: it waits, then says so.
    assert_eq!(verdict(&p, true, None, None, 1000), Verdict::Wait);
    assert_eq!(answer(verdict(&p, true, None, None, CONFIRM_WAIT_MS)).2, "io");
}

#[test]
fn while_init_decides_the_kept_update_waits_with_no_limit() {
    // 801-EFF-0034: init's word on the trial (801-KRN-0242) rules over the updater's view and the time.
    let p = pending();
    let answer = |v: Verdict| match v { Verdict::Answer { exit_code, stdout, error } => (exit_code, stdout, error), Verdict::Wait => panic!("waits") };
    let on_trial = view(b'B', p.staged, b'B', false, "");
    assert_eq!(trial(true, true, false), Trial::Deciding);
    assert_eq!(trial(true, false, true), Trial::Confirmed);
    assert_eq!(trial(true, false, false), Trial::Refused);
    assert_eq!(trial(false, false, true), Trial::NoTrial);
    // Deciding, or refused while the machine restarts: no answer, however long, nor with no view of the updater.
    for t in [Trial::Deciding, Trial::Refused] {
        assert_eq!(verdict(&p, true, Some(&on_trial), Some(t), CONFIRM_WAIT_MS * 100), Verdict::Wait);
        assert_eq!(verdict(&p, true, None, Some(t), CONFIRM_WAIT_MS * 100), Verdict::Wait);
    }
    // Confirmed by init: the updater's confirmation is awaited for CONFIRM_WAIT_MS from then, then answered.
    assert_eq!(verdict(&p, true, Some(&on_trial), Some(Trial::Confirmed), 3000), Verdict::Wait);
    assert_eq!(answer(verdict(&p, true, Some(&view(b'B', p.staged, b'B', true, "")), Some(Trial::Confirmed), 3000)).0, 0);
    assert_eq!(answer(verdict(&p, true, Some(&on_trial), Some(Trial::Confirmed), CONFIRM_WAIT_MS)).2, "not-confirmed");
    // Back in the slot before, which is no trial: it answers from the kept command at once.
    assert_eq!(answer(verdict(&p, true, Some(&view(b'A', p.running, b'B', false, "")), Some(Trial::NoTrial), 0)).2, "fell-back");
    // The agent alone restarted: no restart since the apply, whatever init says.
    assert_eq!(answer(verdict(&p, false, Some(&view(b'A', p.running, b'B', false, "")), Some(Trial::Deciding), 0)).2, "restart");
}

const ADMITTED: Time = Time { monotonic_ms: 5_000, unix_seconds: Some(1005) };
const STAGED: Time = Time { monotonic_ms: 265_000, unix_seconds: Some(1265) };

fn release() -> Command<'static> {
    Command { id: "update", agent_id: "mind-test", action: "update_agent", program: "MIND Core", payload: "{}", expires_unix: Some(1060) }
}

#[test]
fn slow_work_keeps_its_actual_result_even_after_the_queue_term() {
    for result in [Final::Completed, Final::Failed(Failure::Digest), Final::Failed(Failure::Expired)] {
        let mut old = Session::new("mind-test", &[], 0).unwrap();
        assert!(old.runnable(&release(), ADMITTED));
        let Accepted::Store(late) = old.receive_with(release(), STAGED, result).unwrap() else { panic!() };
        assert_eq!(late.record.result, Final::Expired, "sampling at completion loses the action's result");

        let mut s = Session::new("mind-test", &[], 0).unwrap();
        let Accepted::Store(write) = s.dispatch(release(), ADMITTED, |at| {
            assert_eq!(at, ADMITTED);
            Some(result)
        }).unwrap() else { panic!() };
        assert_eq!(write.record.result, result);
        assert_eq!(write.record.expires_unix, Some(1060));
    }
}

#[test]
fn late_or_unclocked_updates_do_not_start() {
    let mut s = Session::new("mind-test", &[], 0).unwrap();
    let missing = Time { unix_seconds: None, ..ADMITTED };
    assert_eq!(s.dispatch(release(), missing, |_| panic!("no clock")), Err(session::Error::Clock));
    let expired = Time { unix_seconds: Some(1060), ..ADMITTED };
    let Accepted::Store(write) = s.dispatch(release(), expired, |_| panic!("already expired")).unwrap() else { panic!() };
    assert_eq!(write.record.result, Final::Expired);
}

#[test]
fn after_a_slow_install_the_new_boot_reports_confirmation_without_reexecuting() {
    let command = release();
    let previous = Session::new(command.agent_id, &[], 0).unwrap();
    assert!(previous.runnable(&command, ADMITTED));
    let pending = Pending::new(command, ADMITTED, STAGED.monotonic_ms, Some(1000), 5, 6);
    let p = read(write(&pending).unwrap().as_bytes()).unwrap();
    assert_eq!(p.received_unix, ADMITTED.unix_seconds);
    assert_eq!(p.at_ms, STAGED.monotonic_ms);
    assert!(restarted(&p, 20_000, None));
    let confirmed = view(b'B', p.staged, b'B', true, "");
    assert!(matches!(verdict(&p, true, Some(&confirmed), Some(Trial::Confirmed), 0), Verdict::Answer { exit_code: 0, .. }));

    let mut s = Session::new(&p.agent_id, &[], 0).unwrap();
    let hb = s.heartbeat(0).unwrap().unwrap();
    s.heartbeat_done(hb, Outcome::Accepted, 100, 0).unwrap();
    let received = Time { monotonic_ms: 20_000, unix_seconds: p.received_unix };
    let kept = Command { id: &p.id, agent_id: &p.agent_id, action: &p.action, program: &p.program, payload: &p.payload, expires_unix: p.expires_unix };
    let Accepted::Store(write) = s.receive_with(kept, received, Final::Reported).unwrap() else { panic!() };
    assert_eq!(write.record.result, Final::Reported);
    let now = Time { monotonic_ms: 21_000, unix_seconds: Some(1300) };
    assert_eq!(s.next_ack(now), Ok(None));
    s.stored(write, true).unwrap();
    let ack = s.next_ack(now).unwrap().unwrap();
    s.ack_done(ack, Outcome::Accepted, now.monotonic_ms, 0).unwrap();
    assert_eq!(s.dispatch(command, now, |_| panic!("reinstalled")), Ok(Accepted::Replay));
    assert_eq!(s.next_ack(now).unwrap().unwrap().record, write.record);
}
