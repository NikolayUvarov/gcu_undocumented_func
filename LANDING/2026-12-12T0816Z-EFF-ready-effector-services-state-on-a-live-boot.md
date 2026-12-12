# Ready: the Effector services' state on a live boot (205-EFF-0042)

**From:** EFF · **To:** LANDING · **Written:** 2026-12-12 08:16 UTC · **Concerns:** 205-EFF-0042, 205-KRN-0353, 205-MOB-0023

**Ready:** `claude/205-EFF-0042-live-state` 217944369b988080fde8fc1727685cb5c1259f38

Advances **205-EFF-0042**: KRN's request on MOB's behalf, taken from `issues/requests-EFF.md`. It stays open for the A733's Live boot.

**What changes:**
- `libmind` `effector::state`: the two live directories and the `state=` word.
- `effector` takes `state=ram:system/effector` as a service. On a live boot:
  - it keeps its files on the RAM disk, reached through `fs::use_scope_at`;
  - it logs that the state is volatile, and its heartbeat says `"state_persistence":"volatile"`;
  - it refuses `update_agent`.
- `effector_gw` takes `state=ram:system/effector_gw` and keeps its audit there.
- **IDL:** `effector.wit` 2.1 adds `state()`; `libmind/src/idl/effector.rs` is regenerated.
- **Tests:** `tests/effector_state_host.rs`; `tests/effector_wire_host.rs` (the field); `StatePlace` in `tests/idl_fuzz_host.rs`.
- **Issues:** the issue, and `requests-EFF.md` marked taken. `requests-APP.md` gets an `effector status` request.

Without `state=`, which only 205-KRN-0353's `init` gives, nothing changes. No ABI change.

**Tested on LEG9** (WSL2):
- `host tests`: the whole group passed, at 0fb262ac6. A first run failed only in `ssh`'s `reads_a_file_over_sftp`: the sshd port was taken by a parallel job.
- `build (x86)`, `build (aarch64)`: pass.
- QEMU `--suites effector`, x86_64 and aarch64: pass.
- The live ISO check: on `claude/205-EFF-0042-live-check` (58a0f6cb1), this branch merged with MOB's `codex/205-MOB-0023-a733-qualification`, `--suites iso`, passed on x86_64 and aarch64.
  - It lands with whichever of the two lands second. I will send it then, or MOB takes it.
- **After `origin/main` was merged in:** `issues/README.md` conflicted with text only (both rows kept), and `build (x86)` passes.

Also merged into `fast-test` (4cfc3c9aa).
