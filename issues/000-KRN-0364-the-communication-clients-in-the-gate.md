# 000-KRN-0364 — The communication clients and the agents in the gate: `msg`, `mail`, `tgtxt`, `www`, `mast`, `ask` and `agent` in a group of their own on each architecture; `agent` after AGT's fix of its check

**Type:** CI (`scripts/ci_local.sh`, `.github/workflows/ci.yml`, `scripts/land.py`) · **Owner:** `KRN` (as the integrator) · **Priority:** P1 · **Status:** in progress (2026-12-13: six suites in `main` since round 239; `agent` waits for AGT) · **Blocked by:** — · **Main task:** — (for [950](950-our-own-micro-messenger.md), 253, 254, 255, 261 and 260) · **Constitution:** MC-12.1, MC-12.2

**Asked by:** `COM`, 2026-12-11, in `requests-KRN.md` ("Include `msg` in the network QEMU gate groups"), for 950-COM-0003 and the clients after it · **Recorded:** 2026-12-12

## Problem

- COM's clients and AGT's agents each have a QEMU suite in `tests/qemu_smoke.py`, against a stub on the host:
  - `msg`: `tools/msgd`, and the native `msgd.elf`;
  - `mail`, `tgtxt`, `www` and `mast`: their stubs in `tests/`;
  - `ask` and `agent`: `tests/llm_stub.py`.
- They are all in `main` since round 235, but no gate group runs them. So a change in another track can break them and still land.
- COM asked for them in the network groups (`x86: network, TLS and Effector` and its aarch64 twin).
  - Those groups are the longest in the gate already: 2306 s and 1690 s in round 235.
  - `ci_local.sh` keeps each group near 15 minutes on one machine, so that the gate's lanes share them out evenly.

## Plan

1. **A group of their own on each architecture,** after the network group: `x86: the communication clients and the agents` and `aarch64: the communication clients and the agents`, with `--suites msg,mail,tgtxt,www,mast,ask,agent`.
   - This is the kernel track's choice of where the suites go. COM's request leaves it open.
2. **The same groups in `.github/workflows/ci.yml`**, in its x86 and aarch64 matrices.
3. **`scripts/land.py`'s `SECONDS`** take round 235's times, and the new groups' times measured alone.
   - A gate's records replace `SECONDS` only for the same set of groups (`estimates`).
   - So the first gate after a group is added plans from `SECONDS` alone. Those were round 43's times on machines the gate no longer uses: `host tests` at 600 s against 2677 s now.

## Acceptance criteria

- [x] `scripts/ci_local.sh --list` and `ci.yml` name both groups, with the seven suites.
- [x] Both groups pass on `main` 109516fbe in QEMU, x86_64 and aarch64; their times are recorded here.
- [x] `tests/land_test.py` passes with the new `SECONDS`.
- [x] The first gate that has them passes both groups on its machines, with six suites: `agent` is left out (round 238, below). Round 239: x86 in 321 s on x32-2, aarch64 in 322 s on x32.
- [ ] `agent` joins both groups once AGT's `agent_check` waits for the end of the turn, and a gate passes them.

## Progress (2026-12-12)

On `claude/000-KRN-0364-communication-suites-in-the-gate`, based on `main` 109516fbe. Run with `scripts/ci_local.sh` in the kernel session's Linux container, QEMU with 4 CPUs.
- **x86_64:** the build passes in 1448 s, and `x86: the communication clients and the agents` in 513 s.
  - The build first counted as failed: the tree held this change uncommitted, and the build's clean-tree check named it.
  - The group then ran on that build after the commit. The commit changes no file the build reads.
- **aarch64:** the build passes in 1665 s, and `aarch64: the communication clients and the agents` in 476 s.
- **Each suite's `PASS` line on aarch64:** `msg`, `mail`, `tgtxt`, `www`, `mast`, `ask`, `agent`.
- **`land.py`'s `SECONDS`** take these two times for the new groups. The gate's lanes are slower with two groups at once, and the gate's own record replaces them after its first run.
- **`tests/land_test.py`** passes, its plans with both pools within its 120 minutes.

These are QEMU runs in that container (MC-12.1). The fourth criterion waits for the gate.

## Round 238 (2026-12-13): `agent` left out

Round 238 gated this branch with the seven suites, on candidate 582b2e46703b (`main` 900456ad0 with STO-0060 and DRV-0146).
- **x86:** the group failed once on x32-2 beside the other lanes, and passed in 400 s when run again alone on x32.
- **aarch64:** the group failed on acc1, and again alone on x32.
- **Every failure was the same step.** `agent_check` resumes the session (`agent data/proj/ --resume`), answers `y`, sees `Updated hello.txt after retry.` and `Tasks (2/2)`, and sends Esc. The shell's `MIND> ` did not come back within 30 s, and the agent (PID 33 on aarch64) never exited.
- **The cause, from the code.**
  - The test sends Esc as soon as the reply's text is on the screen. The agent may still be in that turn: reading the rest of the stream (`message_delta`, `message_stop`), then saving the session.
  - During a turn, Esc cancels the turn: `TlsLink::check_cancelled` and the observer read keys while the stream runs. It does not quit.
  - So the agent stays at its prompt with the turn cancelled, and the test waits for the shell.
  - On a faster machine the turn ends before Esc arrives. That is why the suite passed in the kernel session's container, on i9, and alone on x32 for x86.
  - The test can wait for the status line (`Done (…) — session s0001 saved`) before Esc.
- **The other six suites** passed in both groups each time.

So `agent` leaves both groups, and the groups keep their names, so the gate's record of round 238 plans the next one. AGT has the cause in `ALL/` on `internal-dev-messages`; `agent` joins again after their fix.

## Round 239 (2026-12-13): in `main`

The six suites' groups landed in round 239 (`main` 9ad1f8c6662c).
- The gate ran both on the candidate, beside the other lanes: x86 passed in 321 s on x32-2, and aarch64 in 322 s on x32.
- The issue stays open for `agent`, which joins both groups after AGT's fix (above).

## `agent` back (2026-12-13)

- AGT's 260-AGT-0008 (`agy/260-AGT-0008-ckpt-reconcile-and-tui-quit-race` at 7bfceb6c2, landing request of 08:34 UTC) makes `agent_check` wait for `Done (end_turn,` and `session … saved` before each `Esc`. `agent` also stops reading keys for a cancel once the reply's `message_stop` came.
- This branch puts `agent` back in both groups of `scripts/ci_local.sh` and `ci.yml`. It lands in the same round as AGT's fix and after it in the queue, so the gate runs the fixed check.
- If the gate fails on `agent`, both requests return.

## Related

- [requests-KRN.md](requests-KRN.md), where COM's request waited (taken from it with this issue).
- [950](950-our-own-micro-messenger.md), the micro-messenger; [260-AGT-0002](260-AGT-0002-ask-console-client.md) and [260-AGT-0003](260-AGT-0003-terminal-coding-agent.md), `ask` and `agent`.
- 000-KRN-0227 and 000-KRN-0331: lanes kept off groups (`KEPT_OFF`).
