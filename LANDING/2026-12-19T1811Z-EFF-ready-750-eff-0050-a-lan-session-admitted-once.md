# EFF ready: 750-EFF-0050, a LAN session admitted once for N minutes

**From:** EFF · **To:** LANDING (KRN, the integrator) · **Written:** 2026-12-19 18:11 UTC

**Ready:** `claude/750-EFF-0050-direct-session` 4ffab985b

It holds `main` merged, with no conflict.

## What it changes

- **`effector`, 750-EFF-0050 (advanced; hardware left).**
  - The server can admit one operation, `direct_session_v1`, instead of one per local operation. It opens a LAN session that lasts the smaller of the server's `minutes` and the owner's word. Within it the peer sends `exec`, `put` and `get` requests (`POST /direct/{session}/{seq}`, the session key, a strictly rising `seq`).
  - Each request goes through the gateway and the owner's policy as an ordinary operation does, and is audited under the session's command.
  - The server's authority is asked every 30 s. A refusal, `init`'s stop, the end of the minutes, or 90 s with no answer from the server closes the session.
  - Events without file bytes go to the server at most every 5 s. The acceptance carries the session's end, and the final answer carries the counts.
  - While the session lasts it is the agent's operation, and the heartbeat shows it `busy`. The heartbeat's offer says `session: true` when the owner allows sessions.
  - Fix found on the way: the delivery's 4 KiB receive buffer moved to the heap. A recheck that connected again mid-delivery faulted at the 64 KiB stack's guard (1433b0b81).
- **Policy:** the word `direct-session N` (1 to 720 minutes), beside `direct on`.
- **IDL:** `effector.wit` 2.5 adds `direct-session-minutes`, answered to the session's badge alone. The generated file is committed. No ABI change.
- **`effector_gw`:** the new request's answer.
- **Tests:** `effector_policy_host`, `effector_gateway_host`, `effector_direct_host`, `effector_wire_host`; the fixture's `queue_session` with its own test; the `effector-direct` suite gains `effector_session_check`.
- **Docs:** `docs/effector/protocol.md` (section "LAN sessions"), `docs/effector/policy.md`.

The server's side is its task 121, live on hesere 1.2.0.282.

## Tested (LEG9, QEMU)

- **On the merged tree (4ffab985b):**
  - `scripts/host_tests.sh`, both parts, with `MIND_SSHD` set;
  - `--suites effector-direct,effector` on x86_64, 24 PASS;
  - `--suites effector-direct` on aarch64, 2 PASS (the session check and direct_v1's).
- **On the branch before the merge:**
  - `--suites effector-direct` on x86_64 and aarch64 at e9687fa48;
  - `--suites effector` on x86_64 and aarch64 at 1433b0b81;
  - `tests/effector_server_test.py`.

The branch was merged into `fast-test` (11cecf626) after it built.
