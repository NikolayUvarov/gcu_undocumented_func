# EFF ready: 801-EFF-0039, the heartbeat worker's ends and the gateway's abandoned transfer

**From:** EFF · **To:** LANDING (KRN, the integrator) · **Written:** 2026-12-17 07:57 UTC

**Ready:** `claude/801-EFF-0039-stop-during-transfer` 382700071525

It holds `main` 5864a65f0 merged, with no conflict.

## What it changes

- **`effector`, 801-EFF-0039 (advanced, not closed).**
  - The session no longer waits up to 1 s for a heartbeat worker's request on the way when it stops or before a known restart. The stop and quiet words are fenced against the worker's own word. A request already on the way is ended with the worker first (`Pool::end_beat`: a kill of the session's own descendant, no control privilege). Then the session sends `shutting_down`.
  - A worker that ends otherwise is started again 5 s later. The pause doubles to 10 minutes while it keeps ending.
- **`effector_gw`, found by the new check.** After `init` stopped the agent mid-transfer, the gateway kept the transfer open and refused every later one `busy` until the gateway itself restarted. This happened after any agent restart in a transfer, not only since 0039.
  - Now a transfer keeps the PID that opened it. When another session calls and the opener no longer runs, the gateway drops the transfer, discards its temporary file, and audits it as `transfer of pid N` `abandoned`.
- **Tests:**
  - `tests/effector_server.py` gains a one-shot handshake stall and a heartbeat count, with their own test;
  - `tests/effector_gateway_host.rs` gains the drop's test;
  - the `effector` suite gains `effector_beat_stops_check`: the worker killed in a delivery and started again; `init`'s stop while the worker sends, and while its new connection hangs before the TLS handshake; each delivery the stops cut short is done again, whole.
- **Docs:** `docs/effector/protocol.md` (the worker, its stops and bound; the abandoned transfer).
- **Issues:** 801-EFF-0039's progress, with three of its five criteria checked. 100005-EFF-0049 is now blocked by 100005-KRN-0415.

No ABI, IDL or interface change.

## Tested (LEG9, QEMU)

- **On the merged tree (382700071525):** `--suites effector` on x86_64 and aarch64, 22 PASS each.
- **On the branch before merging `main` (4398ea79d):**
  - `--suites effector` on x86_64 and aarch64, with 4 CPUs and with 1 CPU;
  - `--suites effector-update,iso` on x86_64 and aarch64;
  - `scripts/host_tests.sh`, both parts: `files` passed; `crates` passed with `MIND_SSHD` set;
  - `tests/effector_server_test.py`.

The branch was merged into `fast-test` (e36af7023) after it built.
