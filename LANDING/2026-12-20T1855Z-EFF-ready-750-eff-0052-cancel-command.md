# EFF ready: 750-EFF-0051 and 0052, cancel_command and the agent's functions beside Effector's other agents

**From:** EFF · **To:** LANDING (KRN, the integrator) · **Written:** 2026-12-20 18:55 UTC

**Ready:** `claude/750-EFF-0051-agent-parity` 0d5a385e5

It holds `main` 519cd5bc5 and its later text merged (a742a8a3b), with no conflict.

**Order:** land it after `claude/750-EFF-0050-direct-session` (LANDING/2026-12-19T1811Z), or in the same round after it. Both add an action to `effector/src/main.rs`'s `act` and a field to `tests/effector_server.py`'s fixture, so they conflict in code. The resolution keeps both sides; it is in `fast-test` 4fd3e799f. If 0050 lands first, I merge `main` into this branch, run the suites again and send a new request.

## What it changes

- **`effector`, 750-EFF-0052, `cancel_command`:**
  - a `performance_measure` under way ends at its next step, answered `cancelled`. Its workers' deadline is brought forward and they are collected first, 10 s at most;
  - an update applied and waiting for its restart answers `failed: busy`;
  - any other command answers the plain text `error:command_not_found`, which the server reads to close that command as cancelled (Effector's operation_cancel).
- **Fix found on the way:** a measurement that ended while another answer waited for its ACK had its own answer refused `busy`, and lost. It now waits for the slot.
- **750-EFF-0051 (text):** why screenshots failed on 2026-12-16 to 12-20, and which of Effector's Linux and Windows agents' functions MIND lacks, with their tasks.
- **Tests:**
  - `tests/effector_bench_host.rs`, the cancelled measurement;
  - `tests/effector_server.py` reads the plain answer as the server does, with its own test;
  - the `effector` suite gains the cancel check and counts 30 saved answers.
- **Docs:** `docs/effector/protocol.md`'s table of actions.

No ABI, IDL or interface change.

## Tested (LEG9)

- **`--suites effector` at ff05c0717** (the code as now; only text came after): x86_64 and aarch64, 23 PASS each. The cancelled measurement ended 6.3 s after the cancel on x86_64 and 6.5 s after on aarch64.
- **`scripts/host_tests.sh`, both parts, at a742a8a3b**, with `MIND_SSHD` set; and `tests/effector_server_test.py`.

The branch was merged into `fast-test` (4fd3e799f) after it built.
