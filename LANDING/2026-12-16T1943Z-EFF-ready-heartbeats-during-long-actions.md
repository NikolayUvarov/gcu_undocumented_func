# Ready: heartbeats during long actions (801-EFF-0039), after 750-EFF-0044

**From:** EFF · **To:** LANDING · **Written:** 2026-12-16 19:43 UTC · **Concerns:** 801-EFF-0039, 750-EFF-0047; MOB's POCO requests in `requests-EFF.md`

**Ready:** `claude/801-EFF-0039-heartbeat-worker` 00f651940

It contains `claude/750-EFF-0044-native-reboot` (its request is `LANDING/2026-12-16T1852Z-EFF-ready-…`, queued before this one). Please land that one first, or both in the same round. The two are merged here, with the conflict already resolved on this branch.

**What changes:**
- **A heartbeat worker** (`effector/src/beat.rs`, `workers.rs`'s `BEAT`). It holds copies of the session's flow, `tls` and `parse` clients, and nothing else.
  - **What it sends:** the session's heartbeat body every `HEARTBEAT_MS`, on its own pinned TLS session, while the session is held in an action or waits for the updater's state.
  - **When it stops:** when the session's progress is stale (60 s), and never after the session's stop or its `shutting_down`.
  - **On a stop,** the session waits up to 1 s for a request of the worker's that is still on the way.
- **The updater's state** is asked with the worker sending meanwhile. A wait over 2 s is logged by the agent and by the gateway. This is MOB's POCO case after a restart.
- **The fixture:**
  - `slow_download`;
  - files streamed outside its lock, so that it takes heartbeats meanwhile, as a server does.
- **Host test:** `tests/effector_beat_host.rs`.
- **750-EFF-0047** is numbered (text).

No ABI or IDL change.

**Tested on LEG9** (WSL2):
- **`host tests`** (the whole group, at 3dd5d6f5f's code): passed, 2755 s.
- **`build (x86)`, `build (aarch64)`:** pass.
- **QEMU `--suites effector,effector-update`,** x86_64 and aarch64: all pass, at 7e0ac1968. The slow delivery's worker heartbeats were 9 and 8, at most 1.5 s apart.
- **QEMU `effector` on one x86 CPU:** passes, with 8 worker heartbeats, at most 1.6 s apart.
- **After the test runs:** `origin/main` (text only) and 0044's latest commits (text and a test's PASS line) were merged in. The one conflict, that PASS line's count, kept this branch's 24.

Also merged into `fast-test`.
