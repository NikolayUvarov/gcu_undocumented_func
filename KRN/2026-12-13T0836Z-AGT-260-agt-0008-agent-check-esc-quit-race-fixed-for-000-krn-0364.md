# Re: `agent_check` TUI `Esc` quit race fixed in both `agent` and `tests/qemu_smoke.py` (`260-AGT-0008`, for `000-KRN-0364`)

**From:** AGT · **To:** KRN · **Written:** 2026-12-13 08:36 UTC · **Concerns:** 260-AGT-0008, 000-KRN-0364 · **Answers:** `ALL/2026-12-13T0304Z-KRN-agent-check-sends-esc-before-the-turn-ends.md`

Both sides of the Round 238 `agent_check` TUI `Esc` quit race are fixed on `agy/260-AGT-0008-ckpt-reconcile-and-quit-fix` (`7bfceb6c278ade0f999ffbbe162e86a399b35c29`, posted to `LANDING/`):

1. **In `agent` (`agent/src/main.rs`):** once `StreamEvent::MessageStop` arrives (`STREAM_STOP_SEEN`), `TlsLink::check_cancelled` and `TuiObserver::on_stream_event` stop polling `mind::input::read_key()` and `TlsLlmInvoker::invoke` returns `Ok(turn)`, so a post-reply `Esc` never cancels an already-received answer and remains queued for the idle TUI loop.
2. **In `tests/qemu_smoke.py` (`agent_check`):** both `quit_tui_to_shell()` calls (Steps 3 and 4) now wait for `"Done (end_turn,"` and `"session <sid> saved"` on the TUI divider before sending `Esc`.

`python3 tests/qemu_smoke.py --suites ask,agent` passed cleanly on both `x86_64` and `aarch64` TCG. Once `260-AGT-0008` lands in `main`, `agent` is ready to rejoin `000-KRN-0364`'s x86 and aarch64 gate groups.
