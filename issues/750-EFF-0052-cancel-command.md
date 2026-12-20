# 750-EFF-0052 — `cancel_command`

**Type:** session · **Owner:** `EFF` · **Priority:** P1 · **Status:** in progress (2026-12-20) · **Blocked by:** — · **Main task:** [750](750-effector-agent.md) (for [750-EFF-0051](750-EFF-0051-the-agents-functions-beside-the-other-agents.md)) · **Constitution:** MC-6.6, MC-6.7, MC-12.1

## Problem

- The Effector server sends `cancel_command` with the ID of the command to cancel. It sends it even while the agent is busy (`at_capacity=1`).
- MIND's agent answered it `denied`, so:
  - a measurement under way ran to its end;
  - a command the server sent but the agent never got stayed `sent` until the server's timeout.

## Plan

How the server reads the answer (sst-test-deploy `server/commands.go`, operation_cancel): the plain text `error:command_not_found` or `error:command_not_running` closes the named command as `cancelled`. Any other answer leaves the named command as it is.

1. **A `performance_measure` under way:**
   - it ends at its next step: the workers' deadline is brought forward, and they are collected first, 10 s at most;
   - its temporary file is removed;
   - it answers `cancelled`, and the cancel answers `completed`.
2. **An update applied and waiting for its restart:** cannot be undone, so the cancel answers `failed: busy`.
3. **Any other command:** it ran within one poll and is answered, or it never came. The cancel answers `error:command_not_found`, as the Linux agent does.
4. **The measurement waits while another answer waits for its ACK.** The agent has one slot. Before this, a measurement that ended then had its answer refused `busy`, and the answer was lost.

## Acceptance criteria

- [x] **Host:** a cancelled measurement ends at its next step. Its workers are hurried first, and workers that never end are left after 10 s (`tests/effector_bench_host.rs`).
- [x] **The fixture**, as the server reads the plain answer (`tests/effector_server_test.py`).
- [ ] **QEMU** (`--suites effector`, x86_64 and aarch64):
  - a 60 s measurement cancelled 4 s in ends within 20 s, answered `cancelled`;
  - a command lost on its way is answered not running and closed as cancelled.
- [ ] **On a MIND machine through hesere:** a `performance_measure` cancelled from the server (MC-12.1).

## Related

[750-EFF-0016](750-EFF-0016-performance-measure.md), [docs/effector/protocol.md](../docs/effector/protocol.md).
