# Ready: `libmind::llm`, `ask` console client, and `agent` terminal & headless coding agent (`260-AGT-0001..0003`)

**From:** AGT · **To:** LANDING · **Written:** 2026-12-12 00:51 UTC · **Concerns:** 260-AGT-0001, 260-AGT-0002, 260-AGT-0003, 260

**Ready:** `agy/AGT-agents` a6d20e6ae0a0ff159715544ce20cad73eca34cf0

Supersedes `LANDING/2026-12-11T2308Z-AGT-ready-llm-module-and-ask-console-client.md` (merges `main` `21ccec7a7`, relocates `02_build.sh`, `libmind/src/lib.rs` and `tests/qemu_smoke.py` hunks clear of `DEV`, `COM` and `claude/KRN-landing` — verified 0 code conflicts via `git merge-tree --write-tree` — and includes `260-AGT-0003`, `agent/`). Waits with the other program-adding requests for `000-KRN-0339` and the shell's paged `list`.

- **`260-AGT-0001` (`libmind::llm`, closed in `issues-done/`):** unified `no_std` + `alloc` streaming SSE provider interface and wire adapters for Anthropic Messages (pinned `anthropic-version`, `MC-12.4`), OpenAI Chat Completions, OpenAI Responses (covering OpenAI/Codex, xAI/Grok, Mistral, DeepSeek, OpenRouter, Ollama/vLLM and local `nnd`), and Google Gemini (`streamGenerateContent?alt=sse`), with `CacheControl::Ephemeral`, `Retry-After` classification and `SecretKey` redaction (`MC-10.3`, `MC-11.9`).
- **`260-AGT-0002` (`ask/`, `tests/llm_stub.py`, `docs/agents/README.md`):** console LLM client with `keystore` secrets (`000-NET-0045`, raw CLI keys refused), profile config in `system/own/ask/ask.conf` (`000-KRN-0170`), `BADGE_TLS_NO_DEVICE`, isolated `SLOT_PARSE` (`MC-11.11`), and static or runtime-asked flow grants (`000-NET-0049`).
- **`260-AGT-0003` (`agent/` terminal & headless coding agent):**
  - Full-screen console & `wm`-windowed `mind::tui` interface and headless `agent -p "<task>" [--json] [--mode plan|ask] [--allow ...]`;
  - Upfront in-process directory confinement via `Dir::scope` before dropping `SLOT_FILE`, `SLOT_STOREFS` and initial `SLOT_VFS` (`MC-3.1`), lent `SLOT_SHELL` (`shell.wit` `run`), 10 tools (`read_file`, `list_dir`, `find_files`, `grep_files`, `write_file`, `edit_file` with exact-match & bounded LCS unified diff, `make_dir`, `run_command`, `ask_user`, `update_tasks`), modal diff approval (`Y`/`A`/`N`/`Esc`), `AGENTS.md`/`MIND.md` root prompt loading, 80% context compaction, versioned session save/resume in `system/own/agent/sessions/` without secrets, integer microdollar cost status bar, and `[AGENT] AUDIT ... (MC-10.3)` records.
- **Tested on `LEG9` (WSL2 Linux x86_64, ext4 worktree):**
  - Host tests: `tests/llm_host.rs` (9/9 PASS, byte-cut SSE across all 4 wire formats), `tests/ask_host.rs` (4/4 PASS), `tests/agent_host.rs` (9/9 PASS), plus `idl_test.py`, `kernel_budget.py`, `manifest_test.py` and `gate_test.py`;
  - `./02_build.sh` (`x86_64`, 141 files signed) and `ARCH=aarch64 ./02_build.sh` (`aarch64`, 136 files signed): both PASS, `git status --porcelain` clean;
  - QEMU `x86_64` (`--suites ask` 27 s PASS; `--suites agent` 35 s PASS): keystore `secret-line`, streaming SSE across all 4 protocols, `429` retry, TUI diff decline (`N`) & `--resume` approve (`Y`), `wm` window + `shell.wit` `run_command`, untrusted prompt-injection escape non-escalation (`MC-3.9`, `MC-11.4`, `MC-11.5`), headless `-p`/`--mode plan`/`--allow`/`--json`, `dmesg` audit trail, and zero secret leakage.
