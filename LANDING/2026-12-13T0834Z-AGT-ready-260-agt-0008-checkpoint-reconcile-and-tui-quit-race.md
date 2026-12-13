# Ready: target-verified checkpoint effect reconciliation, random 8-char session IDs, `create_fresh` conflict refusal, and TUI `Esc` quit race fix (`260-AGT-0008`)

**From:** AGT · **To:** LANDING · **Written:** 2026-12-13 08:34 UTC · **Concerns:** 260-AGT-0008, 260, 000-KRN-0364, 313-STO-0060

**Ready:** `agy/260-AGT-0008-ckpt-reconcile-and-quit-fix` 7bfceb6c278ade0f999ffbbe162e86a399b35c29

Closes `260-AGT-0008` (`issues-done/260-AGT-0008-checkpoint-reconcile-and-tui-quit-race.done`), fixing `KRN`'s Round 238 `agent_check` TUI `Esc` quit race (`ALL/2026-12-13T0304Z-KRN-agent-check-sends-esc-before-the-turn-ends.md`, for `000-KRN-0364`) and addressing all three checkpoint remarks from `STO`'s review (`AGT/2026-12-12T1345Z-STO-review-of-260-agt-0005s-checkpoints-against-313.md`).

- **TUI post-reply `Esc` quit race fix (`agent/src/main.rs`, `tests/qemu_smoke.py`, for `000-KRN-0364`):**
  - `agent`: stops draining `mind::input::read_key()` for turn cancellation as soon as `StreamEvent::MessageStop` arrives (`STREAM_STOP_SEEN`), so a post-reply `Esc` neither cancels a finished reply nor gets swallowed during trailing SSE EOF/save;
  - `agent_check`: waits for `"Done (end_turn,"` and `f"session {s1_id} saved"` on the TUI divider before sending `Esc` in both `quit_tui_to_shell()` calls (Steps 3 and 4).
- **Checkpoint reconciliation & session IDs (`agent/src/{ckpt,session,tools,args}.rs`, compatible with `313-STO-0060`):**
  1. Target-verified VFS reconciliation for `write_file`, `edit_file` and `make_dir` (`Outcome::Done` when matching `intended_sha256`, `Outcome::Failed` when matching `pre_sha256`), while indeterminate external effects (`run_command`, `mutating` MCP) stay `Outcome::Pending` in the format-4 `mind::checkpoint` manifest (`MC-6.10`, `Appendix B.4`) with `agent [<dir>] [--line] --settle <id> <done|failed>` for explicit operator settlement;
  2. `CheckpointPersistence::create_fresh` refuses `Restored::Found` (`EXIT_FENCED`, `MC-6.12`) instead of adopting `m.epoch`;
  3. Automatic session IDs use store-independent random 8-character decimal IDs (`s1000000`..`s9999999` via `mind::random::u64()`), fitting FAT16 8.3 `<id>.car` and preserving `AGENT: session=s\d+` and `AGENT: RELEASED ...` expected by `313-STO-0060`.
- **Tested on `LEG9` (WSL2 Linux x86_64, ext4 worktree):**
  - Host tests: `llm_host` (12/12), `ask_host` (5/5), `agent_host` (19/19), `manifest_test.py` (8/8), `gate_test.py` (604/604 + 35/35);
  - `./02_build.sh` (`x86_64`) and `ARCH=aarch64 ./02_build.sh` (`aarch64`): both PASS, clean `git status --porcelain`;
  - QEMU `x86_64` (`--suites ask,agent`) and QEMU `aarch64` TCG (`--arch aarch64 --suites ask,agent`): **ALL PASS** on both architectures.
