//! Actual trial recovery and session admission against a faulting file adapter (801-EFF-0038).
#![allow(dead_code)]
extern crate alloc;
extern crate self as mind;
pub mod fs {
    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub enum Error { Io, NotFound, NoSpace, Handles, ReadOnly, Conflict }
}
#[path = "../libmind/src/sha256.rs"] mod sha256;
#[path = "../effector/src/session.rs"] mod session;
#[path = "../effector/src/journal.rs"] mod journal;
#[path = "../effector/src/update.rs"] mod update;
#[path = "../effector/src/trial_journal.rs"] mod trial_journal;
use session::{Accepted, Command, Final, Outcome, Session, Time};
use trial_journal::{Error, Files, Gate, Name, Step};
use update::Trial;

#[derive(Clone, Default)]
struct Disk { journal: Option<Vec<u8>>, new: Option<Vec<u8>>, operations: Vec<&'static str>, fault: Option<&'static str> }
fn replace_fault(fault: &str) -> Error {
    match fault {
        "open-missing" => Error::Replace(Step::OpenNew, fs::Error::NotFound),
        "open-io" => Error::Replace(Step::OpenNew, fs::Error::Io),
        "open" => Error::Replace(Step::OpenNew, fs::Error::Handles),
        "write" => Error::Replace(Step::WriteNew, fs::Error::NoSpace),
        "write-io" => Error::Replace(Step::WriteNew, fs::Error::Io),
        "short" => Error::Replace(Step::ShortWrite, fs::Error::Io),
        "flush" => Error::Replace(Step::FlushNew, fs::Error::Io),
        "remove" => Error::Replace(Step::RemoveOld, fs::Error::ReadOnly),
        "promote" => Error::Replace(Step::Promote, fs::Error::Conflict),
        _ => panic!("unknown fault"),
    }
}
impl Files for Disk {
    fn read(&mut self, name: Name, _: usize) -> Result<Option<Vec<u8>>, Error> {
        self.operations.push(if name == Name::Journal { "read-journal" } else { "read-new" });
        if self.fault == Some("read")
            || self.fault == Some("read-new") && name == Name::New
            || self.fault == Some("read-final") && self.operations.contains(&"promote") {
            return Err(Error::Io);
        }
        Ok(if name == Name::Journal { self.journal.clone() } else { self.new.clone() })
    }
    fn write_new(&mut self, bytes: &[u8], mode: trial_journal::WriteMode) -> Result<(), Error> {
        use trial_journal::WriteMode;
        if mode == WriteMode::Reuse {
            self.operations.push("reopen");
            if self.new.as_deref() != Some(&[]) { return Err(Error::Replace(Step::CheckNew, fs::Error::Conflict)); }
            self.operations.push("flush-empty");
            if self.fault == Some("flush-empty") { return Err(replace_fault("flush")); }
        }
        if self.fault == Some("empty") {
            self.new = Some(Vec::new());
            let step = if mode == WriteMode::Recover { Step::WriteEmpty } else { Step::WriteNew };
            return Err(Error::Replace(step, fs::Error::Io));
        }
        self.operations.push("write-new");
        if let Some(fault @ ("open" | "open-io" | "open-missing")) = self.fault { return Err(replace_fault(fault)); }
        self.new = Some(bytes.to_vec());
        if self.fault == Some("bad-new") { self.new.as_mut().unwrap().pop(); }
        if self.fault == Some("short") { self.new.as_mut().unwrap().pop(); return Err(replace_fault("short")); }
        if let Some(fault @ ("write" | "write-io")) = self.fault {
            self.new.as_mut().unwrap().truncate(bytes.len() / 2);
            return Err(replace_fault(fault));
        }
        if self.fault == Some("flush") { return Err(replace_fault("flush")); }
        Ok(())
    }
    fn remove_journal(&mut self) -> Result<(), Error> {
        self.operations.push("remove-journal");
        if self.fault == Some("remove") { return Err(replace_fault("remove")); }
        self.journal = None;
        Ok(())
    }
    fn promote(&mut self) -> Result<(), Error> {
        self.operations.push("promote");
        if self.fault == Some("promote") { return Err(replace_fault("promote")); }
        self.journal = Some(self.new.take().ok_or(Error::Io)?);
        if self.fault == Some("bad-final") { self.journal.as_mut().unwrap().pop(); }
        Ok(())
    }
}

fn command(id: &str) -> Command<'_> {
    Command { id, agent_id: "mind-test", action: "unknown", program: "", payload: "{}", expires_unix: Some(100) }
}
fn time(ms: u64) -> Time { Time { monotonic_ms: ms, unix_seconds: Some(1) } }
fn accepted(s: &mut Session, ms: u64) {
    let beat = s.heartbeat(ms).unwrap().unwrap();
    s.heartbeat_done(beat, Outcome::Accepted, ms, 0).unwrap();
}
fn encoded(s: &Session) -> Vec<u8> {
    let mut out = Vec::new();
    assert!(journal::write_all(s.journal(), &mut |b| { out.extend_from_slice(b); true }));
    out
}
fn saved(count: usize, done: bool) -> Disk {
    let mut records = Vec::new();
    for i in 0..count {
        let mut s = Session::new("mind-test", &[], 0).unwrap();
        let Accepted::Store(store) = s.receive_with(command(&format!("cmd-{i}")), time(0), Final::Completed).unwrap() else { panic!() };
        records.push(store.record);
    }
    let s = Session::restore("mind-test", &records, &vec![done; count], 0).unwrap();
    Disk { journal: Some(encoded(&s)), ..Disk::default() }
}
fn read_only(d: &Disk) { assert!(d.operations.iter().all(|op| op.starts_with("read-")), "{:?}", d.operations); }

#[test]
fn trial_restores_records_and_torn_tail_without_touching_either_file() {
    let mut disk = saved(2, false);
    disk.journal.as_mut().unwrap().extend_from_slice(b"cut-command deadbeef");
    disk.new = Some(b"stale incomplete rewrite".to_vec());
    let before = disk.clone();
    let mut gate = Gate::new(true);
    let mut s = gate.restore(&mut disk, "mind-test", 0).unwrap();
    assert_eq!(s.record_count(), 2);
    accepted(&mut s, 0);
    for state in [None, Some(Trial::Deciding), Some(Trial::Refused), Some(Trial::NoTrial)] {
        assert!(!gate.observe(state, &mut disk, &mut s).unwrap());
        assert!(s.next_ack(time(1_000_000)).unwrap().is_none());
        assert!(s.poll(1_000_000).unwrap().is_none());
        assert!(!s.runnable(&command("new"), time(1)));
        assert_eq!(s.receive(command("new"), time(1)), Err(session::Error::Busy));
        assert_eq!(gate.rewrite(&mut disk, &s), Err(Error::Held));
    }
    read_only(&disk);
    assert_eq!((&disk.journal, &disk.new), (&before.journal, &before.new));
    assert!(gate.held() && s.journal_held());
}

#[test]
fn confirmed_transition_repairs_once_then_replays_the_exact_saved_answer() {
    let mut disk = saved(2, false);
    disk.journal.as_mut().unwrap().extend_from_slice(b"cut-command abab");
    disk.new = Some(b"old partial rewrite".to_vec());
    let mut gate = Gate::new(true);
    let mut s = gate.restore(&mut disk, "mind-test", 0).unwrap();
    let before: Vec<_> = s.journal().collect();
    accepted(&mut s, 0);
    assert!(gate.observe(Some(Trial::Confirmed), &mut disk, &mut s).unwrap());
    assert!(!gate.held() && !s.journal_held());
    let operations = disk.operations.clone();
    assert!(!gate.observe(Some(Trial::Confirmed), &mut disk, &mut s).unwrap());
    assert_eq!(disk.operations, operations);
    assert_eq!(disk.journal.as_ref().unwrap(), &encoded(&s));
    assert!(disk.new.is_none());
    let ack = s.next_ack(time(1)).unwrap().unwrap();
    assert_eq!(ack.record, before[0].0);
    s.ack_done(ack, Outcome::Accepted, 1, 0).unwrap();
    assert_eq!(s.next_ack(time(2)).unwrap().unwrap().record, before[1].0);
    assert!(!s.runnable(&command("cmd-0"), time(3)));
}

#[test]
fn new_only_is_read_on_trial_and_promoted_before_it_is_rewritten() {
    let mut disk = saved(1, true);
    disk.new = disk.journal.take();
    let before = disk.new.clone();
    let mut gate = Gate::new(true);
    let mut s = gate.restore(&mut disk, "mind-test", 0).unwrap();
    read_only(&disk);
    assert!(disk.journal.is_none());
    assert_eq!(disk.new, before);
    gate.observe(Some(Trial::Confirmed), &mut disk, &mut s).unwrap();
    assert_eq!(&disk.operations[2..], &["promote", "write-new", "remove-journal", "promote"]);
    assert_eq!(disk.journal, before);
}

#[test]
fn current_journal_wins_over_new_and_an_io_error_never_becomes_empty_history() {
    let mut disk = saved(1, false);
    disk.new = Some(b"not a journal".to_vec());
    assert_eq!(Gate::new(true).restore(&mut disk, "mind-test", 0).unwrap().record_count(), 1);
    assert_eq!(disk.operations, ["read-journal"]);
    disk.operations.clear();
    disk.fault = Some("read");
    assert!(matches!(Gate::new(true).restore(&mut disk, "mind-test", 0), Err(Error::Io)));
    assert_eq!(disk.operations, ["read-journal"]);
}

#[test]
fn malformed_and_oversize_history_refuse_without_writes() {
    for bytes in [b"effector-journal 2\n".to_vec(), vec![b'x'; trial_journal::MAX_BYTES + 1]] {
        let mut disk = Disk { journal: Some(bytes), ..Disk::default() };
        assert!(Gate::new(true).restore(&mut disk, "mind-test", 0).is_err());
        read_only(&disk);
    }
}

#[test]
fn full_expired_journal_cannot_evict_or_execute_until_confirmation() {
    let mut disk = saved(session::RECORDS_MAX, true);
    let before = disk.journal.clone();
    let mut gate = Gate::new(true);
    let mut s = gate.restore(&mut disk, "mind-test", 0).unwrap();
    let now = Time { monotonic_ms: 1, unix_seconds: Some(200) };
    let cmd = Command { expires_unix: Some(300), ..command("new") };
    assert!(!s.runnable(&cmd, now));
    assert_eq!(s.receive(cmd, now), Err(session::Error::Busy));
    assert_eq!(disk.journal, before);
    gate.observe(Some(Trial::Confirmed), &mut disk, &mut s).unwrap();
    assert!(s.runnable(&cmd, now));
    let Accepted::Store(store) = s.receive_with(cmd, now, Final::Completed).unwrap() else { panic!() };
    assert!(store.rewrite);
    gate.rewrite(&mut disk, &s).unwrap();
    s.stored(store, true).unwrap();
    assert_eq!(journal::read(disk.journal.as_ref().unwrap(), "mind-test").unwrap().1, session::RECORDS_MAX);
}

#[test]
fn failed_confirmation_maintenance_keeps_admission_held_and_history_recoverable() {
    for fault in ["write", "flush", "remove", "promote"] {
        let mut disk = saved(2, false);
        let before = disk.journal.clone();
        let mut gate = Gate::new(true);
        let mut s = gate.restore(&mut disk, "mind-test", 0).unwrap();
        disk.fault = Some(fault);
        assert_eq!(gate.observe(Some(Trial::Confirmed), &mut disk, &mut s), Err(replace_fault(fault)));
        assert!(gate.held() && s.journal_held());
        assert_eq!(s.receive(command("new"), time(1)), Err(session::Error::Busy));
        disk.fault = None;
        let restored = Gate::new(true).restore(&mut disk, "mind-test", 0).unwrap();
        assert_eq!(encoded(&restored), before.clone().unwrap());
        assert!(gate.observe(Some(Trial::Confirmed), &mut disk, &mut s).unwrap());
        assert_eq!(disk.journal, before);
    }
}

#[test]
fn absent_and_empty_journals_do_not_create_new_on_trial() {
    for existing in [None, Some(Vec::new()), Some(journal::HEADER.as_bytes().to_vec())] {
        let mut disk = Disk { journal: existing.clone(), ..Disk::default() };
        let mut gate = Gate::new(true);
        let mut s = gate.restore(&mut disk, "mind-test", 0).unwrap();
        assert_eq!(s.record_count(), 0);
        assert_eq!(disk.journal, existing);
        assert!(disk.new.is_none());
        read_only(&disk);
        assert!(gate.observe(Some(Trial::Confirmed), &mut disk, &mut s).unwrap());
        assert!(!s.journal_held());
        assert_eq!(disk.journal, existing.map(|_| journal::HEADER.as_bytes().to_vec()));
    }
}

#[test]
fn ordinary_boot_compacts_and_keeps_done_replay_state() {
    let mut disk = saved(3, true);
    let expected = disk.journal.clone();
    disk.journal.as_mut().unwrap().extend_from_slice(b"partial");
    let s = Gate::new(false).restore(&mut disk, "mind-test", 0).unwrap();
    assert!(!s.journal_held() && !s.busy());
    assert_eq!(disk.journal, expected);
    assert_eq!(&disk.operations[1..], &["write-new", "remove-journal", "promote"]);
}

#[test]
fn ordinary_boot_maintenance_failure_preserves_heartbeat_and_degraded_command_path() {
    for fault in ["write", "flush", "remove", "promote"] {
        let mut disk = saved(1, false);
        let mut gate = Gate::new(false);
        disk.fault = Some(fault);
        let mut s = gate.restore(&mut disk, "mind-test", 0).unwrap();
        assert_eq!(gate.failure(), Some(replace_fault(fault)));
        assert!(!gate.held() && !gate.writable());
        assert!(s.journal_failed() && !s.journal_held());
        accepted(&mut s, 0);
        assert!(s.poll(0).unwrap().is_some(), "the native poll can still dispatch its unjournaled refusal/reboot path");
        assert!(s.next_ack(time(0)).unwrap().is_some(), "the complete saved result is still available");
        assert_eq!(s.receive(command("new"), time(1)), Err(session::Error::Journal));
        disk.fault = None;
        let recovered = Gate::new(true).restore(&mut disk, "mind-test", 0).unwrap();
        assert_eq!(recovered.record_count(), 1);
    }
}

#[test]
fn confirmation_checks_are_periodic_and_heartbeats_continue() {
    let mut disk = saved(1, false);
    let mut gate = Gate::new(true);
    let mut s = gate.restore(&mut disk, "mind-test", 0).unwrap();
    assert!(gate.check_due(0));
    assert!(!gate.check_due(1));
    assert!(!gate.check_due(trial_journal::CHECK_MS - 1));
    assert!(gate.check_due(trial_journal::CHECK_MS));
    accepted(&mut s, 0);
    accepted(&mut s, 30_000);
    assert!(s.registered() && s.journal_held());
    s.stop(30_001);
    accepted(&mut s, 30_001);
    assert!(s.shutdown_done());
    read_only(&disk);
}

#[test]
fn failed_accepted_notice_is_retried_until_init_acknowledges_it() {
    let mut last = Some("started");
    let mut attempts = 0;
    assert!(!trial_journal::notice(&mut last, "accepted", || { attempts += 1; false }));
    assert_eq!(last, Some("started"));
    assert!(trial_journal::notice(&mut last, "accepted", || { attempts += 1; true }));
    assert!(trial_journal::notice(&mut last, "accepted", || { attempts += 1; panic!("already acknowledged") }));
    assert_eq!((last, attempts), (Some("accepted"), 2));
}

#[test]
fn full_runtime_rewrite_retains_the_step_and_recovers_a_complete_history() {
    for fault in ["open", "write", "short", "flush", "remove", "promote"] {
        let mut disk = saved(session::RECORDS_MAX, true);
        let mut gate = Gate::new(false);
        let mut s = gate.restore(&mut disk, "mind-test", 0).unwrap();
        let old = disk.journal.clone().unwrap();
        let now = Time { monotonic_ms: 1, unix_seconds: Some(200) };
        let cmd = Command { expires_unix: Some(300), ..command("private-command") };
        let Accepted::Store(store) = s.receive_with(cmd, now, Final::Completed).unwrap() else { panic!() };
        assert!(store.rewrite);
        let new = encoded(&s);
        assert_ne!(old, new);
        disk.fault = Some(fault);
        let err = gate.rewrite(&mut disk, &s).unwrap_err();
        assert_eq!(err, replace_fault(fault));
        assert!(!format!("{err:?}").contains("private-command"));
        assert_eq!(gate.failure(), Some(err));
        assert!(!gate.writable());
        let steps = disk.operations.len();
        assert_eq!(gate.rewrite(&mut disk, &s), Err(err));
        assert_eq!(disk.operations.len(), steps);
        assert_eq!(s.stored(store, false), Err(session::Error::Journal));
        assert_eq!(s.receive(command("later"), now), Err(session::Error::Journal));
        assert_eq!(s.record_count(), session::RECORDS_MAX - 1);
        disk.fault = None;
        let recovered = Gate::new(false).restore(&mut disk, "mind-test", 0).unwrap();
        assert_eq!(recovered.record_count(), session::RECORDS_MAX);
        assert_eq!(encoded(&recovered), if fault == "promote" { new } else { old });
    }
}

fn failed_open() -> (Disk, Gate, Box<Session>, session::Store) { failed_with("open-io") }

fn failed_with(fault: &'static str) -> (Disk, Gate, Box<Session>, session::Store) {
    let mut disk = saved(session::RECORDS_MAX, true);
    let mut gate = Gate::new(false);
    let mut s = gate.restore(&mut disk, "mind-test", 0).unwrap();
    accepted(&mut s, 0);
    let now = Time { monotonic_ms: 1, unix_seconds: Some(200) };
    let cmd = Command { expires_unix: Some(300), ..command("run-once") };
    let Accepted::Store(store) = s.dispatch(cmd, now, |_| Some(Final::Completed)).unwrap() else { panic!() };
    assert!(store.rewrite);
    disk.fault = Some(fault);
    assert_eq!(gate.rewrite(&mut disk, &s), Err(replace_fault(fault)));
    assert_eq!(s.stored(store, false), Err(session::Error::Journal));
    disk.operations.clear();
    disk.fault = None;
    (disk, gate, s, store)
}

#[test]
fn a142_resume_before_or_after_ack_without_dispatching_twice() {
    for ack in [None, Some(Outcome::Accepted), Some(Outcome::Permanent), Some(Outcome::Retry)] {
        let (mut disk, mut gate, mut s, store) = failed_open();
        let t = Time { monotonic_ms: 20_000, unix_seconds: Some(201) };
        if let Some(outcome) = ack {
            let a = s.next_ack(time(2)).unwrap().unwrap();
            assert_eq!(a.record, store.record);
            s.ack_done(a, outcome, 3, 0).unwrap();
        }
        let done = matches!(ack, Some(Outcome::Accepted | Outcome::Permanent));
        let next = Command { expires_unix: Some(300), ..command("later") };
        assert_eq!(s.dispatch(next, t, |_| panic!("admitted under failure")), Err(session::Error::Journal));
        disk.fault = Some("open-io");
        assert_eq!(gate.recover_open(&mut disk, &mut s, 8, 8), Err(replace_fault("open-io")));
        assert!(!gate.writable() && s.journal_failed());
        disk.fault = None;
        disk.operations.clear();
        assert_eq!(gate.recover_open(&mut disk, &mut s, 8, 8), Ok(true));
        assert_eq!(disk.operations, ["read-journal", "write-new", "read-new", "remove-journal", "promote", "read-journal"]);
        assert!(gate.writable() && !s.journal_failed());
        assert_eq!(s.record_count(), session::RECORDS_MAX);
        assert_eq!(s.answered(store.record.id), done);
        assert_eq!(s.busy(), !done);
        assert_eq!(s.runnable(&next, t), done);
        assert_eq!(s.stored(store, true), Err(session::Error::Stale));
        disk.operations.clear();
        assert_eq!(gate.recover_open(&mut disk, &mut s, 8, 8), Ok(false));
        assert!(disk.operations.is_empty());
        let restart = Gate::new(true).restore(&mut disk, "mind-test", 0).unwrap();
        assert_eq!(encoded(&restart), encoded(&s));
        assert_eq!(restart.answered(store.record.id), done);
        let cmd = Command { expires_unix: Some(300), ..command("run-once") };
        assert_eq!(s.dispatch(cmd, t, |_| panic!("dispatched twice")).unwrap(),
                   if done { Accepted::Replay } else { Accepted::InProgress });
        assert_eq!(s.next_ack(t).unwrap().unwrap().record, store.record);
    }
}

#[test]
fn a142_missing_parent_waits_for_exact_history_before_resuming() {
    let (mut disk, mut gate, mut s, store) = failed_with("open-missing");
    let saved = disk.journal.take().unwrap();
    assert_eq!(gate.recover_open(&mut disk, &mut s, 8, 8), Err(Error::Replace(Step::ReadOld, fs::Error::NotFound)));
    assert_eq!(disk.operations, ["read-journal"]);
    let mut different = saved.clone();
    different.extend_from_slice(b"truncated");
    disk.journal = Some(different);
    assert!(gate.recover_open(&mut disk, &mut s, 8, 8).is_err());
    assert_eq!(disk.operations, ["read-journal", "read-journal"]);
    assert!(s.journal_failed() && !gate.writable());
    disk.journal = Some(saved);
    disk.fault = Some("open-missing");
    assert_eq!(gate.recover_open(&mut disk, &mut s, 8, 8), Err(replace_fault("open-missing")));
    assert!(s.journal_failed() && !gate.writable());
    assert!(disk.new.is_none());
    disk.fault = None;
    assert_eq!(gate.recover_open(&mut disk, &mut s, 8, 8), Ok(true));
    assert!(gate.writable() && !s.journal_failed());
    let restored = Gate::new(true).restore(&mut disk, "mind-test", 0).unwrap();
    assert_eq!(encoded(&restored), encoded(&s));
    assert_eq!(s.next_ack(time(20_000)).unwrap().unwrap().record, store.record);
}

#[test]
fn changed_or_unavailable_source_never_gets_replaced() {
    for case in ["missing", "unreadable", "truncated", "other", "changed-ack", "tail"] {
        let (mut disk, mut gate, mut s, _) = failed_open();
        match case {
            "missing" => disk.journal = None,
            "unreadable" => disk.fault = Some("read"),
            "truncated" => { disk.journal.as_mut().unwrap().pop(); }
            "other" => disk.journal = saved(session::RECORDS_MAX - 1, true).journal,
            "changed-ack" => disk.journal = saved(session::RECORDS_MAX, false).journal,
            _ => disk.journal.as_mut().unwrap().extend_from_slice(b"torn tail"),
        }
        let before = disk.journal.clone();
        assert!(gate.recover_open(&mut disk, &mut s, 8, 8).is_err(), "{case}");
        assert!(s.journal_failed() && !gate.writable());
        assert_eq!(disk.journal, before);
        read_only(&disk);
    }
}

#[test]
fn no_open_retry_on_unknown_or_changed_vfs_shutdown_trial_or_startup() {
    let (mut disk, mut gate, mut s, _) = failed_open();
    for (initial, pid) in [(0,0),(0,8),(8,0),(8,9)] {
        assert_eq!(gate.recover_open(&mut disk, &mut s, initial, pid), Ok(false));
    }
    assert_eq!(Gate::new(true).recover_open(&mut disk, &mut s, 8, 8), Ok(false));
    s.stop(10);
    assert_eq!(gate.recover_open(&mut disk, &mut s, 8, 8), Ok(false));
    assert!(disk.operations.is_empty());
    disk.fault = Some("open-io");
    let mut gate = Gate::new(false);
    let mut startup = gate.restore(&mut disk, "mind-test", 0).unwrap();
    assert!(startup.journal_failed());
    disk.operations.clear();
    assert_eq!(gate.recover_open(&mut disk, &mut startup, 8, 8), Ok(false));
    assert!(disk.operations.is_empty());
}

#[test]
fn boot_206_recovery_write_io_keeps_the_previous_history_and_refuses_to_dispatch() {
    for first in ["open-io", "open-missing"] {
        let (mut disk, mut gate, mut s, _) = failed_with(first);
        let original = disk.journal.clone();
        disk.fault = Some("write-io");
        let error = replace_fault("write-io");
        assert_eq!(gate.recover_open(&mut disk, &mut s, 8, 8), Err(error));
        assert_eq!(gate.failure(), Some(error));
        assert_eq!(disk.operations, ["read-journal", "write-new"]);
        assert_eq!(disk.journal, original);
        assert!(!disk.new.as_ref().unwrap().is_empty());
        disk.fault = None;
        disk.operations.clear();
        assert_eq!(gate.recover_open(&mut disk, &mut s, 8, 8), Ok(false));
        assert!(disk.operations.is_empty());
        assert_eq!(s.dispatch(command("later"), time(20_000), |_| panic!("admitted")), Err(session::Error::Journal));
        let restored = Gate::new(true).restore(&mut disk, "mind-test", 0).unwrap();
        assert_eq!(Some(encoded(&restored)), original);
        assert_eq!(disk.operations, ["read-journal"]);
    }
}

#[test]
fn once_replacement_is_uncertain_do_not_start_over() {
    for fault in ["open", "write", "short", "flush", "bad-new", "remove", "promote", "bad-final"] {
        let (mut disk, mut gate, mut s, _) = failed_open();
        disk.fault = Some(fault);
        assert!(gate.recover_open(&mut disk, &mut s, 8, 8).is_err(), "{fault}");
        if fault == "bad-new" { assert!(!disk.operations.contains(&"remove-journal")); }
        disk.operations.clear();
        disk.fault = None;
        assert_eq!(gate.recover_open(&mut disk, &mut s, 8, 8), Ok(false));
        assert!(disk.operations.is_empty());
        assert!(s.journal_failed() && !gate.writable());
    }
}

#[test]
fn a152_identifies_recovery_reads_and_mismatches_without_replaying_an_action() {
    for (fault, step, error) in [
        ("read", Step::ReadOld, fs::Error::Io),
        ("read-new", Step::ReadNew, fs::Error::Io),
        ("bad-new", Step::CheckNew, fs::Error::Conflict),
        ("read-final", Step::ReadFinal, fs::Error::Io),
        ("bad-final", Step::CheckFinal, fs::Error::Conflict),
    ] {
        let (mut disk, mut gate, mut s, _) = failed_open();
        let old = disk.journal.clone();
        disk.fault = Some(fault);
        let failure = gate.recover_open(&mut disk, &mut s, 8, 8);
        assert_eq!(failure, Err(Error::Replace(step, error)));
        assert!(!format!("{failure:?}").contains("run-once"));
        assert!(s.journal_failed() && !gate.writable());
        let replaced = matches!(step, Step::ReadFinal | Step::CheckFinal);
        assert_eq!(disk.operations.contains(&"remove-journal"), replaced);
        if !replaced { assert_eq!(disk.journal, old); }
        disk.operations.clear();
        disk.fault = None;
        let retry = step == Step::ReadOld;
        assert_eq!(gate.recover_open(&mut disk, &mut s, 8, 8), Ok(retry));
        assert_eq!(gate.writable(), retry);
        assert_eq!(s.journal_failed(), !retry);
        if !retry { assert!(disk.operations.is_empty()); }
    }
}

fn empty_after_open() -> (Disk, Gate, Box<Session>, session::Store) {
    let (mut disk, mut gate, mut s, store) = failed_open();
    disk.fault = Some("empty");
    assert_eq!(gate.recover_open(&mut disk, &mut s, 8, 8), Err(Error::Replace(Step::WriteEmpty, fs::Error::Io)));
    assert!(s.journal_failed() && !gate.writable());
    disk.fault = None;
    disk.operations.clear();
    (disk, gate, s, store)
}

#[test]
fn boot_206_empty_recovery_keeps_ack_state_and_does_not_rerun() {
    for ack in [None, Some(Outcome::Accepted), Some(Outcome::Permanent), Some(Outcome::Retry)] {
        let (mut disk, mut gate, mut s, store) = empty_after_open();
        if let Some(outcome) = ack {
            let a = s.next_ack(time(2)).unwrap().unwrap();
            s.ack_done(a, outcome, 3, 0).unwrap();
        }
        for (old, pid) in [(0, 8), (8, 0), (8, 9)] {
            assert_eq!(gate.recover_open(&mut disk, &mut s, old, pid), Ok(false));
        }
        assert!(disk.operations.is_empty());
        assert_eq!(gate.recover_open(&mut disk, &mut s, 8, 8), Ok(true));
        assert_eq!(disk.operations, ["read-journal", "reopen", "flush-empty", "write-new", "read-new", "remove-journal", "promote", "read-journal"]);
        assert_eq!(disk.journal, Some(encoded(&s)));
        let done = matches!(ack, Some(Outcome::Accepted | Outcome::Permanent));
        assert_eq!(s.answered(store.record.id), done);
        assert_eq!(s.busy(), !done);
        assert!(gate.writable() && !s.journal_failed());
        let restart = Gate::new(true).restore(&mut disk, "mind-test", 0).unwrap();
        assert_eq!(encoded(&restart), encoded(&s));
        assert_eq!(restart.answered(store.record.id), done);
        let cmd = Command { expires_unix: Some(300), ..command("run-once") };
        let expected = if done { Accepted::Replay } else { Accepted::InProgress };
        assert_eq!(s.dispatch(cmd, time(30_000), |_| panic!("replayed")), Ok(expected));
        assert_eq!(s.next_ack(time(30_000)).unwrap().unwrap().record, store.record);
    }
}

#[test]
fn boot_206_no_second_attempt_after_another_fault_or_change() {
    for cause in ["empty", "missing", "partial", "history", "read", "flush-empty", "write-io", "flush", "read-new", "bad-new"] {
        let (mut disk, mut gate, mut s, _) = empty_after_open();
        match cause {
            "missing" => disk.new = None,
            "partial" => disk.new = Some(vec![7]),
            "history" => disk.journal = saved(3, true).journal,
            other => disk.fault = Some(other),
        }
        let prior = disk.journal.clone();
        let scratch = disk.new.clone();
        assert!(gate.recover_open(&mut disk, &mut s, 8, 8).is_err(), "{cause}");
        if matches!(cause, "missing" | "partial" | "history" | "read" | "flush-empty") {
            assert!(!disk.operations.contains(&"write-new"));
            assert_eq!(disk.new, scratch);
        }
        assert_eq!(disk.journal, prior);
        disk.operations.clear();
        disk.fault = None;
        assert_eq!(gate.recover_open(&mut disk, &mut s, 8, 8), Ok(false));
        assert!(disk.operations.is_empty() && s.journal_failed() && !gate.writable());
    }
    let (mut disk, mut gate, mut s, _) = empty_after_open();
    s.stop(4);
    assert_eq!(gate.recover_open(&mut disk, &mut s, 8, 8), Ok(false));
    assert!(disk.operations.is_empty());
}
