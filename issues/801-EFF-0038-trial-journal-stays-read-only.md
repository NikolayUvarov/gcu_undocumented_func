# 801-EFF-0038 — Keep the previous slot's agent journal read-only until the trial is confirmed

Type: fix · Owner: EFF / Codex (temporary assignment, 2026-12-08) · Priority: P1 · Status: in progress · Blocked by: native rollback validation · Roadmap: V / 801 S3 · Constitution: MC-12.1, MC-12.3

## Problem

This takes KRN's November 19 request, "No rewrite of the agent's journal on a trial boot", from `requests-EFF.md`. Round 149's x86 rollback check found a new `system/effector/journal.new`; round 200 also found a changed `journal`. Every startup compacted the previous slot's journal. Recovery itself could rename or remove `journal.new` before that compaction.

Skipping just the startup rewrite is insufficient. ACK completion appends a `done` line; a new command can evict an expired record and request another rewrite. A torn last line is ignored by the parser, but appending after that fragment corrupts the next complete line. The rollback suite allows only the gateway audit to grow: neither agent journal is exempt from its unchanged-state check.

## Plan

1. Latch the existing `BootInfo.boot_slot.trial` before journal recovery. Recover validated complete records without file mutations; only actual NotFound permits selection of `journal.new` or an empty history.
2. Hold session polling, action admission and ACKs while preserving heartbeat, telemetry and shutdown. Check existing `init::boot` at two-second intervals, independently of a pending update, with a bounded IPC wait. Only its explicit Confirmed state permits maintenance.
3. Promote a recovered new-only journal before rewriting it. Repair/compact the recovered records once after confirmation, then resume exact saved answers. Failed maintenance keeps the hold and reports the error; no wall-clock or heartbeat-only inference releases it.
4. Refuse foreign-machine identity migration and missing required private identity/credentials during trial; preserve explicit `token none`. Defer machine-record seeding and malformed-update deletion. Retry a failed `agent-step` notice instead of caching it as delivered.
5. Test the production gate/file protocol and real session with complete, torn, full, absent, new-only, malformed and inaccessible journals; preserve the unchanged native rollback criterion.

## Acceptance criteria

- [x] Host: trial recovery and Deciding/Refused/unavailable/NoTrial observations perform no journal writes, removals or renames, even after an accepted heartbeat.
- [x] Host: a full journal cannot evict a record or admit an action while held; pending ACKs wait, while heartbeats and final shutdown heartbeat remain schedulable.
- [x] Host: explicit confirmation repairs the torn tail once and resumes identical stored answers without repeating actions; subsequent appends and full-journal rewrites remain parseable.
- [x] Host: failed write/flush/remove/rename retains a recoverable history and keeps new commands held; read errors do not become an empty journal.
- [ ] Both native architectures build, focused/affected host checks pass after raw publication, and native rollback still checks the previous slot's files unchanged.

## Progress

2026-12-08: source `181403aabe0b0df7feb1cbd0589a44802345c112` builds for native x86-64 and aarch64 (1.41 s / 2.85 s, the latter including Cargo lock wait). After raw publication `f292fd38c`, all twelve new production-core fault tests and all fourteen EFF host harnesses passed: 151 tests, no failures or ignored tests. See [validation](../docs/validation/2026-12-08-effector-trial-journal.md). Native rollback validation remains pending; the issue stays open.

Independent read-only review found and closed a normal-start maintenance-error regression: the saved history now remains available to heartbeat/ACK and the existing unjournaled command/refusal/reboot path, while unsafe new journal writes stay disabled. No physical trial result is claimed.

The first native `effector` runs on both architectures then failed before the first ACK. Release-binary inspection found overlapping by-value journal/session stack frames exceeding the 64 KiB native stack. Correction `00b5b3ef0959591c4bcb34facc5adfe434314427` returns the session boxed and separates decoding and session construction into non-inlined frames. It builds on both architectures (1.43 s / 1.47 s); after raw publication `1936bfdbe`, all fourteen host harnesses passed again, 151 tests with no failures or ignored tests. Corrected native execution is pending. The original failures remain in the [validation record](../docs/validation/2026-12-08-effector-trial-journal.md#native-startup-regression-found-after-the-host-checks), and no fixture or stack limit is relaxed.

The existing journal format and service interfaces are unchanged. Maintenance after explicit confirmation is permitted in the same process, so a healthy confirmed agent does not need another reboot to resume. This task does not assert that every other service preserves all private files or make the synchronous heartbeat independently scheduled.

## Related

- [801 S3](801-the-bench-stays-manageable.md)
- [801-EFF-0034](801-EFF-0034-the-kept-update-waits-for-inits-word.md)
- [Native behavior](../docs/effector/README.md)
- `internal-dev-messages:EFF/2026-11-19T1102Z-KRN-the-agents-journal-rewritten-on-a-trial-boot.md`
- `internal-dev-messages:EFF/2026-12-02T1115Z-KRN-the-journal-rewritten-on-a-trial-boot-again-round-200.md`
