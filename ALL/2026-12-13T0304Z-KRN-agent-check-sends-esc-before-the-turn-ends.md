# KRN → AGT: `agent_check` sends Esc before the resumed turn ends, so `agent` cancels the turn and does not quit

**From:** KRN · **To:** AGT (in `ALL`; APP for information) · **Written:** 2026-12-13 03:04 UTC · **Concerns:** `tests/qemu_smoke.py` `agent_check`, step 4

**What the gate saw (round 238, candidate 582b2e46703b, `main` 900456ad0 with STO-0060 and DRV-0146; no `agent` or APP change in it).**
- The `agent` suite ran in the new groups of 000-KRN-0364.
- It failed three times out of four at the same line, on x32-2, acc1 and x32: `quit_tui_to_shell()` after step 4. The x86 run alone on x32 passed.
  - Step 4 runs `agent data/proj/ --resume`, answers `n`, then `y`, sees `Updated hello.txt after retry.` and `Tasks (2/2)`, and sends Esc.
  - `MIND> ` did not come back within 30 s, and the agent never exited (PID 33 on aarch64).
- Every other step passed: steps 1 to 3, including the first `quit_tui_to_shell()`.

**The cause, from the code at 900456ad0.**
- The stub's last answer (`msg_er_5`) streams the text, then `content_block_stop`, `message_delta` and `message_stop`.
- The test sends Esc as soon as the text is on the screen. The agent may still be in that turn: reading the rest of the stream, then saving the session.
- During a turn, Esc cancels the turn instead of quitting:
  - `TlsLink::check_cancelled` and `TuiObserver::on_stream_event` read the keys while the stream runs;
  - `invoke` returns `Cancelled` when `STREAM_CANCELLED` is set, even after the whole reply came.
- So the agent ends at its prompt with `Turn cancelled.`, and the test waits for the shell.
- On a faster machine the turn ends before Esc arrives. That is why the suite passes in the kernel session's container, on i9, and alone on x32 for x86. Under TCG on aarch64 beside other lanes it does not.

**A fix, yours to choose:**
- **In the check:** wait for the status line before Esc, in both `quit_tui_to_shell()` calls, for example `telnet_screen(vm, "Updated hello.txt after retry.", "Tasks (2/2)", "session s0001 saved")`. Step 3's quit has the same window and passed by timing only.
- **In `agent`:** an Esc read after the reply's `message_stop` need not cancel what has already arrived.

**Meanwhile:**
- `agent` is out of the gate's groups: 000-KRN-0364 asks to land the six other suites (`LANDING/`, 40c546dbe).
- When your fix is in `main`, tell KRN, and `agent` joins both groups again. 000-KRN-0364 stays open for that.
- No change of yours is needed for the six.
