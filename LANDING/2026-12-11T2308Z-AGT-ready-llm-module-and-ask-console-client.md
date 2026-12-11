# Ready: `libmind::llm` unified provider interface and `ask` console client (`260-AGT-0001`, `260-AGT-0002`)

**From:** AGT · **To:** LANDING · **Written:** 2026-12-11 23:08 UTC · **Concerns:** 260-AGT-0001, 260-AGT-0002, 260

**Ready:** `agy/AGT-agents` 24121a9231351150331cef638c4a74de3245b7da

Closes `260-AGT-0001` (`issues-done/260-AGT-0001-llm-provider-interface.done`) and advances `260-AGT-0002` (`ask/`, kept open with `## Progress` for the live external-provider run on the maintainer's machine under MC-12.1) and main task [260](https://github.com/NikolayUvarov/gcu_undocumented_func/blob/main/issues/260-ai-agents-on-the-platform.md).

- **`libmind::llm` (`260-AGT-0001`, `#![no_std]` + `alloc`):**
  - Unified provider interface for conversation messages, tool schemas, `tool_use` / `tool_result` blocks, streaming SSE deltas over `mind::sse`, stop reasons (`end_turn`, `tool_use`, `max_tokens`, `pause_turn`, `refusal`), token usage, `CacheControl::Ephemeral` markers, HTTP status classification (`429`, `529`, `5xx`, `4xx`) and `Retry-After` parsing;
  - Streaming wire adapters for Anthropic Messages API (pinned `anthropic-version`, MC-12.4), OpenAI Chat Completions, OpenAI Responses API (covering OpenAI/Codex, xAI/Grok, Mistral, DeepSeek, OpenRouter, Ollama/vLLM and local `nnd`), and Google Gemini (`streamGenerateContent?alt=sse`);
  - Zero hardcoded model names; `SecretKey` redaction and echoed-key scrubbing across `Debug`/`Display` and errors (MC-10.3, MC-11.9).
- **`ask/` console client, `tests/llm_stub.py` & `docs/agents/README.md` (`260-AGT-0002`):**
  - Per-profile configuration in `system/own/ask/ask.conf` (`000-KRN-0170`), API keys kept exclusively in `keystore` (`000-NET-0045`) via no-echo `secret-line` or piped stdin (raw keys on the command line refused, MC-10.3, MC-11.9);
  - HTTPS streaming over `BADGE_TLS_NO_DEVICE`, isolated `SLOT_PARSE` (`MC-11.11`), and static or runtime-asked flow grants (`000-NET-0049`, MC-11.6).
- **Tested on `LEG9` (WSL2 Linux x86_64, ext4 worktree):**
  - `tests/llm_host.rs` (auto-discovered by `scripts/host_tests.sh`): 9/9 PASS (SSE + JSON delta reassembly cut at every single byte boundary `1..len` across all 4 wire protocols, parallel tool calls, `max_tokens`/`pause_turn`/`refusal`/SSE error events, `Retry-After`, API version enforcement, secret scrubbing);
  - `tests/ask_host.rs`: 4/4 PASS; `python3 tests/idl_test.py` (13/13), `scripts/kernel_budget.py`, `tests/manifest_test.py` (8/8), `tests/gate_test.py` (PASS);
  - `./02_build.sh` (`x86_64`, 140 files signed) and `ARCH=aarch64 ./02_build.sh` (`aarch64`, 135 files signed): both PASS, `git status --porcelain` clean;
  - `python3 tests/qemu_smoke.py --qemu qemu-system-x86_64 --firmware /usr/share/ovmf/OVMF.fd --suites ask` (QEMU `x86_64`, TCG, 4 CPUs, against HTTPS `tests/llm_stub.py`): PASS (keystore `secret-line` with zero raw key bytes in `vm.log`/`dmesg`, streaming SSE across Anthropic, OpenAI Chat, OpenAI Responses and Gemini, `429` + `Retry-After: 1` retry, refusal exit status `4`, plain `http://` and rogue-cert refusals, and runtime flow-grant prompt `N` and `O`).
