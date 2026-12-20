# 260-AGT-0003 — `agent`: terminal coding and operating agent on `mind::tui` and headless `-p`, over `libmind::llm`

**Type:** tools (`agent/`, `tests/agent_host.rs`, `tests/llm_stub.py`, `tests/qemu_smoke.py`, `docs/agents/README.md`) · **Owner:** `AGT` · **Priority:** P1 · **Status:** open (landed in `main` and running in the `x86` and `aarch64` CI gate groups under [000-KRN-0364](../issues-done/000-KRN-0364-the-communication-clients-in-the-gate.done); only the live external-provider run with the maintainer's API key remains, MC-12.1) · **Blocked by:** — ([260-AGT-0001](../issues-done/260-AGT-0001-llm-provider-interface.done) and [260-AGT-0004](../issues-done/260-AGT-0004-models-token-count-nnd-and-webfetch.done) done; [260-AGT-0002](260-AGT-0002-ask-console-client.md) in `main`) · **Main task:** [260](260-ai-agents-on-the-platform.md) · **Roadmap:** track G (user services); Article 8 (the cognitive plane) · **Constitution:** MC-3.1, MC-3.4, MC-3.8, MC-3.9, MC-6.6, MC-8.1, MC-10.2, MC-10.3, MC-11.4, MC-11.5, MC-11.6, MC-11.9, MC-11.11, MC-12.1, MC-12.3, MC-12.4

## Problem

- `libmind::llm` ([260-AGT-0001](../issues-done/260-AGT-0001-llm-provider-interface.done)) and `ask` ([260-AGT-0002](260-AGT-0002-ask-console-client.md)) provide streaming single-turn exchanges with language-model providers over HTTPS, `keystore`, `SLOT_OWN` and `SLOT_PARSE`, but MIND Core still lacks the interactive multi-turn coding and operating agent `agent` specified in [260](260-ai-agents-on-the-platform.md).
- `agent` must run a bounded tool loop (`read_file`, `list_dir`, `find_files`, `grep_files`, `write_file`, `edit_file` with exact-text replacement and unified diff approval, `make_dir`, `run_command` through `shell.wit` `run`, `ask_user`, and `update_tasks`) both on a full-screen `mind::tui` grid (console or `wm` window) and headlessly (`agent -p "<task>"`), confined strictly to one project directory VFS scope and never granting extra authority to untrusted tool output (MC-3.1, MC-3.9, MC-8.1, MC-11.5).

## Plan

1. **Least-privilege capabilities (`agent/`):**
   - `REQUEST_LINE | REQUEST_FILE | REQUEST_SHELL | REQUEST_NETWORK | REQUEST_PARSE | REQUEST_TLS | REQUEST_OWN | REQUEST_SECRETS | REQUEST_SECRET_LINE | REQUEST_LOG`.
   - Narrows `SLOT_FILE` in-process via `Dir::scope` to the exact project directory `<dir>` (read-only when `--mode plan` is active) and drops `SLOT_VFS`, `SLOT_STOREFS` and the wider `SLOT_FILE` before starting any session (MC-3.1, MC-3.4, MC-3.8).
   - Calls `mind::log::keep_output_local()` at entry so conversation text never leaks into `logd`, while writing explicit audit lines (`mind::log::write`) for every state-changing tool proposal and user decision (MC-10.2, MC-10.3).
2. **Tools, diff approval, permission modes and untrusted input:**
   - Strict relative path validator rejecting `..`, `:`, leading `/`, `\`, NUL and control characters.
   - Read tools (`read_file` with line ranges, `list_dir`, `find_files` via `mind::mask::glob`, `grep_files` via `mind::pattern::Pattern`), write tools (`write_file`, `edit_file` with unique exact match and unified diff preview, `make_dir`), shell execution (`run_command` via `SLOT_SHELL` `shell.wit` `run`), `ask_user` and `update_tasks`.
   - Permission modes: `ask` (default: interactive diff/command confirmation `Y` / `N` / `A` allow-for-session; in headless `-p`, state-changing tools refused unless named in `--allow`), `allow` (session-approved, still audited), and `plan` (read-only).
   - Tool results are treated strictly as untrusted data and can never alter `PermissionPolicy`, allowed tools or capabilities (MC-3.9, MC-11.5).
3. **Full-screen `mind::tui`, headless `-p`, caching, compaction and sessions:**
   - `mind::tui` interface on the console screen or in a `wm` window: header, live task checklist, scrollable streaming transcript, modal unified-diff approval dialog, UTF-8 `InputLine`, status bar (model, mode, tokens, optional cost, session ID), and `Esc` turn cancellation.
   - Headless mode `agent [<dir>] [--line] -p "<task>" [--json] [--mode ...] [--allow ...]`.
   - Automatic loading of `AGENTS.md` / `MIND.md` from the project root, `CacheControl::Ephemeral` on tools, system prompt and stable turn prefix, context compaction near the configured context window, and session save/resume in `system/own/agent/sessions/` with zero API key material (MC-10.3, MC-11.9).
4. **Tests and documentation:**
   - Host tests `tests/agent_host.rs` (auto-discovered by `scripts/host_tests.sh`).
   - Extended `tests/llm_stub.py` multi-turn scripted tool-call scenarios and QEMU `x86_64` suite `--suites agent` in `tests/qemu_smoke.py`.
   - Updated `docs/agents/README.md` stating QEMU stand-in evidence versus untested real-provider runs (MC-12.1, MC-12.3).

## Acceptance criteria

- **Host tests (`tests/agent_host.rs`):**
  - permission modes (`ask`, `allow`, `plan`, headless `--allow`), exact-match `edit_file` and unified diff generation;
  - VFS path confinement refusing `..`, volume prefixes and absolute paths;
  - multi-turn parallel tool-call loop, context compaction, session save/resume without secrets, TUI grid rendering/approval keys, and prompt-injection tool results gaining no authority.
- **Builds:** `02_build.sh` (`x86_64` and `aarch64`) builds and stages `agent.elf` with zero warnings and a clean tree.
- **QEMU (`x86_64`, `--suites agent` against `tests/llm_stub.py`):**
  - `agent` reads a project file, proposes an edit, is answered `N` (file unchanged), proposes an edit, is answered `Y` (file updated and audited in `dmesg`);
  - `agent` runs a command through the shell's window (`shell.wit` `run` under `wm`);
  - a tool result containing a prompt-injection demand for extra authority / path escape gets nothing;
  - session is saved in `system/own/agent/sessions/` and resumed with `--resume`, with no API key anywhere in session files or logs.
- **On the maintainer's key:** a stated task in a stated project on QEMU and hardware, with provider, user-chosen model and token counts recorded (MC-12.1).
- **Docs:** `docs/agents/README.md`.

## Progress (2026-12-11)

Made on `agy/260-AGT-0003-coding-agent`:
- **`agent/` (`agent/src/{args,diff,tools,session,tui_app,main}.rs`):** registered in `02_build.sh` (`agent.elf` staged and signed in both `usb_root/` and `aarch64_root/`). Narrows `SLOT_FILE` in-process to the chosen `<dir>` via `Dir::scope(mode != PermissionMode::Plan, SLOT_VFS)` and drops `SLOT_FILE`, `SLOT_STOREFS` and its initial `SLOT_VFS` before any model turn executes (`MC-3.1`, `MC-3.4`, `MC-3.8`). Implements all ten tools (`read_file`, `list_dir`, `find_files`, `grep_files`, `write_file`, `edit_file` with unique exact replacement and unified line diffs, `make_dir`, `run_command` via `SLOT_SHELL` `shell.wit` `run`, `ask_user`, `update_tasks`), permission modes (`ask`, `allow`, `plan`, headless `--allow`), `dmesg` audit logging (`[AGENT] AUDIT ... (MC-10.3)` with `mind::log::keep_output_local()`), full-screen and `wm`-windowed `mind::tui` interface (`Esc` turn cancellation, modal diff approval, live task checklist, integer microdollar cost status bar), headless `-p` / `--json`, `AGENTS.md` / `MIND.md` loading, `CacheControl::Ephemeral` prefix markers, context compaction at 80% of `context_window`, and versioned (`version = 1`, `MC-12.4`) session save/resume in `system/own/agent/sessions/` without API keys (`MC-10.3`, `MC-11.9`).
- **`tests/agent_host.rs`, `tests/llm_stub.py`, `tests/qemu_smoke.py` (`--suites agent`) and `docs/agents/README.md`:** host unit tests, deterministic multi-turn HTTPS SSE tool-call scenarios in `tests/llm_stub.py`, QEMU `x86_64` integration suite, and updated agent module documentation.
- **Tested:**
  - `tests/agent_host.rs` (9 tests, auto-discovered by `scripts/host_tests.sh`): PASS with zero warnings.
  - `./02_build.sh` (`x86_64`) and `ARCH=aarch64 ./02_build.sh` (`aarch64`): PASS with zero warnings and a clean tree.
  - `python3 tests/qemu_smoke.py --qemu qemu-system-x86_64 --firmware /usr/share/ovmf/OVMF.fd --suites agent` (`x86_64`, 4 CPUs): PASS — `agent data/proj` and `agent data/proj/` narrowed VFS scopes, no-echo `secret-line` keystore key setup, TUI diff decline (`N`, `hello.txt` verified unchanged on disk) and retry approval (`N` -> `Y`, `hello.txt` updated and `Tasks (2/2)` rendered), `wm` window launch executing `run_command` (`hostname`) through `shell.wit` `run` and blocking untrusted prompt-injection escapes (`../escaped.txt`, `system:keystore/secrets`, unauthorized `injected.txt`), headless `-p` / `--mode plan` / `--allow` / `--json`, `dmesg` audit trail (`MC-10.3`), and session save/resume (`s0001`) with zero secret leakage.
- **Landed and gated (2026-12-13..2026-12-20):** landed in `main` (`24314674d`, `a6d20e6ae`, `b6de6ee32`) and runs continuously in both the `x86: the communication clients and the agents` and `aarch64: the communication clients and the agents` CI gate groups ([000-KRN-0364](../issues-done/000-KRN-0364-the-communication-clients-in-the-gate.done)).
- **Left (so the issue stays open, MC-12.1):**
  - a real HTTPS task run against an external provider on the maintainer's machine with the provider, user-chosen model and token counts recorded.

## Related

[260](260-ai-agents-on-the-platform.md), [260-AGT-0001](../issues-done/260-AGT-0001-llm-provider-interface.done), [260-AGT-0002](260-AGT-0002-ask-console-client.md), [800-APP-0102](../issues-done/800-APP-0102-the-shells-run-for-the-links-client.done), [071](../issues-done/071-scoped-file-grants.done).
