# 260-AGT-0002 — `ask`: console language-model client, `tests/llm_stub.py` stand-in server and `docs/agents/README.md`

**Type:** tools (`ask/`, `tests/llm_stub.py`, `tests/qemu_smoke.py`, `docs/agents/README.md`) · **Owner:** `AGT` · **Priority:** P1 · **Status:** open (landed in `main` and running in the `x86` and `aarch64` CI gate groups under [000-KRN-0364](../issues-done/000-KRN-0364-the-communication-clients-in-the-gate.done); only the live external-provider exchange with the maintainer's API key remains, MC-12.1) · **Blocked by:** — ([260-AGT-0001](../issues-done/260-AGT-0001-llm-provider-interface.done) done) · **Main task:** [260](260-ai-agents-on-the-platform.md) · **Roadmap:** track G (user services); Article 8 (the cognitive plane) · **Constitution:** MC-3.1, MC-3.8, MC-10.3, MC-11.4, MC-11.5, MC-11.6, MC-11.9, MC-11.11, MC-12.1, MC-12.3, MC-12.4

## Problem

- Stage 1 of the agent module ([docs/communications-and-agents.md](../docs/communications-and-agents.md)) calls for `ask`, a console utility for interactive questions and scripts (`ask [-p provider] [-m model] [prompt]`), built on `libmind::llm` so the provider layer is proven end-to-end over TLS, `keystore`, `SLOT_OWN`, `parse` and runtime flow grants before the full-screen `agent` loop is built on top.
- No stand-in HTTPS provider server (`tests/llm_stub.py`) or agent-module documentation (`docs/agents/README.md`) exists yet.

## Plan

1. **`ask/` (`no_std` console program, registered in `02_build.sh` and built for `x86_64` and `aarch64`):**
   - Requests `REQUEST_CONSOLE | REQUEST_NETWORK | REQUEST_PARSE | REQUEST_TLS | REQUEST_OWN | REQUEST_SECRETS | REQUEST_SECRET_LINE` and holds no user-file, shell-command or lifecycle authority (MC-3.1, MC-3.8).
   - Stores non-secret provider profiles (wire format, HTTPS URL, user-chosen model, pinned API version, secret key name, token limit, default profile) in its own private directory `system/own/ask/ask.conf` ([000-KRN-0170](../issues-done/000-KRN-0170-a-programs-own-data-directory.done)).
   - Stores API keys in `keystore` through `SLOT_SECRETS` ([000-NET-0045](../issues-done/000-NET-0045-secrets-per-program-in-keystore.done)): refuses raw API keys on the command line citing `(MC-10.3, MC-11.9)`, reads them either from the shell's no-echo `secret-line` or from piped text input, and wipes temporary buffers with volatile writes.
   - Connects over HTTPS only (refusing plain `http://` with `(MC-11.6)`), using `BADGE_TLS_NO_DEVICE`, parsing HTTP heads and provider JSON through `SLOT_PARSE` (`MC-11.11`), and asking the user at run time via `socket::ask` ([000-NET-0049](../issues-done/000-NET-0049-a-flow-grant-asked-at-run-time.done)) when the provider's host and port are not in `netpolicy.txt`.
   - Reads the prompt from arguments and/or piped text input, streams deltas to the console as they arrive, retries `429` / `529` / `5xx` within a bounded count respecting `Retry-After`, and prints a clean usage/stop footer unless `-q` is passed.
2. **`tests/llm_stub.py` and QEMU `ask` suite:**
   - Python stdlib HTTPS stand-in server signed by the suite's test CA, serving Anthropic Messages (`/v1/messages`), OpenAI Chat Completions (`/v1/chat/completions`), OpenAI Responses (`/v1/responses`) and Google Gemini (`/v1beta/models/...:streamGenerateContent?alt=sse`) streaming SSE responses, tool-call transcripts and `429` `Retry-After`.
   - Focused QEMU suite `--suites ask` in `tests/qemu_smoke.py` exercising `ask` end-to-end over HTTPS against `tests/llm_stub.py`.
3. **Documentation (`docs/agents/README.md`):**
   - Documents `libmind::llm` and `ask`, their authority boundaries, secret handling, wire adapters and pinned API versions, and states plainly what is tested in QEMU against `tests/llm_stub.py` versus what remains untested against real external providers on hardware (MC-12.1, MC-12.3).

## Acceptance criteria

- **Host tests (`tests/ask_host.rs`):** argument parsing, profile configuration serialization/parsing, command-line key refusal.
- **Builds:** `02_build.sh` (`x86_64` and `aarch64`) builds and stages `ask.elf` cleanly.
- **QEMU (`x86_64`, `--suites ask`):**
  - command-line API key refused `(MC-10.3, MC-11.9)`; key typed via `secret-line` and piped via stdin stored in `keystore` without appearing anywhere in console or `dmesg` logs;
  - Anthropic, OpenAI Chat, OpenAI Responses and Gemini profiles stream answers and report token usage and `stop_reason` over HTTPS;
  - piped prompt input, `429` + `Retry-After` retry, plain `http://` refusal `(MC-11.6)`, untrusted certificate refusal, and runtime flow-grant prompt (`N` refused, `O` allowed once) verified.
- **Real provider on the maintainer's machine:** an exchange over a real network and public root certificate with the configuration, provider, user-chosen model and token counts recorded (MC-12.1).
- **Docs:** `docs/agents/README.md`.

## Progress (2026-12-11)

Made on `agy/AGT-agents`:
- **`ask/` (`ask/src/main.rs`, `ask/src/config.rs`):** registered in `02_build.sh` (`ask.elf` staged and signed in both `usb_root/` and `aarch64_root/`). Holds only `REQUEST_CONSOLE | REQUEST_NETWORK | REQUEST_PARSE | REQUEST_TLS | REQUEST_OWN | REQUEST_SECRETS | REQUEST_SECRET_LINE`. Keeps profiles in `system/own/ask/ask.conf` and keys in `keystore` (`SLOT_SECRETS`), refusing command-line keys (`(MC-10.3, MC-11.9)`), plain HTTP (`(MC-11.6)`), unknown API versions (`(MC-12.4)`) and runs without `SLOT_PARSE` (`(MC-11.11)`).
- **`tests/llm_stub.py` and `tests/qemu_smoke.py` (`--suites ask`):** HTTPS stand-in server for Anthropic Messages, OpenAI Chat, OpenAI Responses and Google Gemini (including tool-call transcripts and `429` `Retry-After`) and end-to-end QEMU check.
- **`docs/agents/README.md`:** documents `libmind::llm` and `ask`, and distinguishes QEMU stand-in evidence from untested live external provider runs (MC-12.1, MC-12.3).
- **Tested:**
  - `tests/ask_host.rs` (4 tests, auto-discovered by `scripts/host_tests.sh`): PASS.
  - `./02_build.sh` (`x86_64`) and `ARCH=aarch64 ./02_build.sh` (`aarch64`): PASS with zero warnings.
  - `python3 tests/qemu_smoke.py --qemu qemu-system-x86_64 --firmware /usr/share/ovmf/OVMF.fd --suites ask` (`x86_64`, 4 CPUs): PASS — command-line key refused, no-echo `secret-line` and stdin keys kept in `keystore` with zero leakage in `vm.log` or `dmesg`, all four wire formats streamed over TLS 1.3 through `SLOT_PARSE`, UTF-8 piped prompt combined, `429` `Retry-After: 1` retried and completed, model refusal exit code `4`, rogue certificate refused (`60`), and runtime flow grant refused with `N` and allowed once with `O`.
- **Landed and gated (2026-12-13..2026-12-20):** landed in `main` (`24121a923`, `a6d20e6ae`) and runs continuously in both the `x86: the communication clients and the agents` and `aarch64: the communication clients and the agents` CI gate groups ([000-KRN-0364](../issues-done/000-KRN-0364-the-communication-clients-in-the-gate.done)).
- **Left (so the issue stays open, MC-12.1):**
  - a real HTTPS exchange against an external provider on the maintainer's machine with the provider, user-chosen model and token counts recorded.

## Related

[260](260-ai-agents-on-the-platform.md), [260-AGT-0001](../issues-done/260-AGT-0001-llm-provider-interface.done), [000-KRN-0170](../issues-done/000-KRN-0170-a-programs-own-data-directory.done), [000-NET-0045](../issues-done/000-NET-0045-secrets-per-program-in-keystore.done), [000-NET-0046](000-NET-0046-public-root-certificates.md), [000-NET-0049](../issues-done/000-NET-0049-a-flow-grant-asked-at-run-time.done).
