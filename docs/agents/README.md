# The agent module: `libmind::llm`, `ask` and `agent`

**Track:** `AGT` ([260](../../issues/260-ai-agents-on-the-platform.md), [docs/communications-and-agents.md](../communications-and-agents.md)) · **Tasks:** [260-AGT-0001](../../issues-done/260-AGT-0001-llm-provider-interface.done), [260-AGT-0002](../../issues/260-AGT-0002-ask-console-client.md), [260-AGT-0003](../../issues/260-AGT-0003-terminal-coding-agent.md) · **Constitution:** MC-3.1, MC-3.4, MC-3.8, MC-3.9, MC-6.6, MC-8.1, MC-10.3, MC-11.4, MC-11.5, MC-11.6, MC-11.9, MC-11.11, MC-12.1, MC-12.3, MC-12.4

## Overview

The agent module gives MIND Core user-space programs a single `no_std` + `alloc` interface to language-model providers over HTTPS and Server-Sent Events:

1. **`libmind::llm` (`libmind/src/llm/`):** unified messages, system prompts, prompt-caching markers (`cache_control`), JSON Schema tool definitions, parallel `tool_use` and `tool_result` blocks, incremental SSE + JSON delta reassembly, stop reasons, token usage, HTTP error classification and `Retry-After` computation, behind four wire adapters.
2. **`ask` (`ask/`):** a single-turn console utility for interactive questions and scripts (`ask [-p PROFILE] [-m MODEL] [PROMPT]`).
3. **`agent` (`agent/`):** the interactive `mind::tui` (full-screen console and `wm` window) and headless (`-p`) coding and operating agent with in-process VFS directory scoping, diff-reviewed edits, lent shell execution, context compaction and session persistence.

Neither `ask` nor `agent` is the system's "Mind" of Article 8: each runs as an unprivileged user application holding only the capabilities its launcher and the loader grant it (MC-3.1, MC-8.1).

## `libmind::llm`

### Supported wire formats and pinned API versions (MC-12.4)

| `WireFormat` | Config token | Default path | Auth header | Pinned version | Providers covered |
|---|---|---|---|---|---|
| `AnthropicMessages` | `anthropic` | `/v1/messages` | `x-api-key` | `2023-06-01` | Anthropic Claude (Messages API) |
| `OpenAiChat` | `openai-chat` | `/v1/chat/completions` | `Authorization: Bearer` (optional for local) | `v1` | OpenAI, xAI (Grok), Mistral, DeepSeek, OpenRouter, Ollama, vLLM, llama.cpp, local `nnd` |
| `OpenAiResponses` | `openai-responses` | `/v1/responses` | `Authorization: Bearer` (optional for local) | `v1` | OpenAI / Codex Responses API |
| `Gemini` | `gemini` | `/v1beta/models/{model}:streamGenerateContent?alt=sse` | `x-goog-api-key` | `v1beta` | Google Gemini API |

- **No hardcoded model names:** `Request` requires a non-empty `model` supplied from user configuration or command-line flags; an empty model is refused with `Error::MissingModel`.
- **Explicit API versions (MC-12.4):** every adapter checks the configured `api_version` against its named constant before sending a request and refuses any other version with a message citing `(MC-12.4)`.
- **Secret protection (MC-10.3, MC-11.9):**
  - `SecretKey` redacts `Debug` (`SecretKey([REDACTED])`), implements no `Display`, rejects whitespace and control bytes (preventing header injection), and wipes its buffer with volatile writes on drop.
  - Gemini keys are sent exclusively in the `x-goog-api-key` header, never in the URL query string.
  - Request header copies in `PreparedRequest` are wiped immediately after the HTTP request head is written to the transport.
  - Any occurrence of the raw key echoed back inside an upstream HTTP error body or SSE `error` event is scrubbed to `[REDACTED]` before `Error` is constructed.
- **Isolated parsing (MC-11.11):** HTTP response heads go through `mind::http::Parser` (`mind::parse::Service(Endpoint(SLOT_PARSE))` on MIND Core) and SSE JSON payloads go through `llm::JsonParser` (`llm::ParseService(Endpoint(SLOT_PARSE))` on MIND Core, `llm::LocalJson` in host tests).
- **Checked completion (MC-11.5, MC-6.6):** `StreamDecoder::finish` verifies that a valid terminal stop event and stop reason (`end_turn`, `tool_use`, `max_tokens`, `pause_turn`, `refusal`, `stop_sequence`) arrived before returning `TurnResponse`; truncated streams fail with `Error::IncompleteStream`.

## `ask`

### Authority and storage

`ask` requests `REQUEST_CONSOLE | REQUEST_NETWORK | REQUEST_PARSE | REQUEST_TLS | REQUEST_OWN | REQUEST_SECRETS | REQUEST_SECRET_LINE` and holds **no** `REQUEST_FILES`, `REQUEST_SHELL` or `REQUEST_LIFECYCLE` capability:

- **Secrets (`SLOT_SECRETS`, [000-NET-0045](../../issues-done/000-NET-0045-secrets-per-program-in-keystore.done)):** API keys are stored in `keystore` under `system/keystore/secrets/ask.kept`, readable by `ask` alone. `ask` refuses raw keys on the command line (`(MC-10.3, MC-11.9)`) and reads them either from the shell's no-echo `secret-line` prompt (`SLOT_SHELL` with `BADGE_SHELL_SECRET`) or from piped standard input.
- **Configuration (`SLOT_OWN`, [000-KRN-0170](../../issues-done/000-KRN-0170-a-programs-own-data-directory.done)):** non-secret provider profiles (`format`, `url`, `model`, `key` secret name, `version`, `max_tokens`, `default`) live in `system/own/ask/ask.conf`.
- **Network and TLS (`SLOT_NETWORK`, `SLOT_TLS`):** plain `http://` URLs are refused (`(MC-11.6)`). `ask` uses the launcher's `BADGE_TLS_NO_DEVICE` TLS client (verifying servers against `tlsroots.pem`) and its network policy flow grant; if the configured host and port are not pre-granted in `netpolicy.txt`, `ask` asks the user at run time through `socket.wit` 2.8 ([000-NET-0049](../../issues-done/000-NET-0049-a-flow-grant-asked-at-run-time.done)).

### Usage

```text
# 1. Store an API key in keystore (typed at the console with no echo, or piped on stdin):
ask key set anthropic

# 2. Configure a provider profile (no model is hardcoded; choose your own):
ask config set claude --format anthropic \
    --url https://api.anthropic.com/v1/messages \
    --model <your-chosen-model> --key anthropic --default

# 3. Ask a question (from arguments, piped text input, or both):
ask "Explain capability badges in three sentences."
cat notes.txt | ask -p claude "Summarize these notes:"
```

## `agent`

### Authority, VFS confinement and untrusted tool data

`agent` requests `REQUEST_LINE | REQUEST_FILE | REQUEST_SHELL | REQUEST_NETWORK | REQUEST_PARSE | REQUEST_TLS | REQUEST_OWN | REQUEST_SECRETS | REQUEST_SECRET_LINE | REQUEST_LOG` and never requests `REQUEST_FILES`, `REQUEST_LIFECYCLE`, `REQUEST_AUTHORITY` or `REQUEST_FIRMWARE`:

- **In-process VFS narrowing (`MC-3.1`, `MC-3.4`, `MC-3.8`):** before any model request is built, `agent` opens the chosen `<dir>` (`ram:` when omitted; `<dir>` must be the first argument so the shell's `REQUEST_FILE` rule scopes `SLOT_FILE` to its volume/parent), mints a narrower `vfs.wit` `scope` capability directly into `SLOT_VFS` via `Dir::scope(mode != PermissionMode::Plan, SLOT_VFS)`, and immediately drops `SLOT_FILE`, `SLOT_STOREFS` and its original `SLOT_VFS`. Both `agent data/proj` and `agent data/proj/` confine `SLOT_VFS` to `data/proj` alone (for the top-level `data/` root itself, write `agent data/` so the shell's parent rule selects `data` rather than the read-only boot root). Relative tool paths also reject `..`, volume prefixes (`:`), leading `/` and `\`.
- **Permission modes and audit trail (`MC-10.3`):**
  - `ask` (default): every state-changing tool (`write_file`, `edit_file`, `make_dir`, `run_command`) displays a unified line diff or command preview in a modal `mind::tui` dialog and waits for `Y` (allow once), `A` (allow tool for session) or `N` / `Esc` (deny). In headless `-p` mode, state-changing tools are refused unless explicitly listed in `--allow <tool,...>`.
  - `allow` (`--mode allow` or `F2` / `/mode allow`): pre-approves state-changing tools within the scoped project directory for the current session.
  - `plan` (`--mode plan` or `F2` / `/mode plan`): read-only; state-changing tools are refused (and when started with `--mode plan`, the VFS scope capability itself is minted read-only).
  - Every state-changing attempt and user decision writes an `[AGENT] AUDIT <tool> ... (MC-10.3)` record to `logd` (`dmesg`), while normal `println!` output is kept local (`mind::log::keep_output_local()`).
- **Untrusted tool outputs (`MC-3.9`, `MC-11.5`):** file contents, directory listings and command output are treated purely as untrusted data; `PermissionPolicy` can be changed only by startup flags or direct user keyboard input.
- **Shell commands (`SLOT_SHELL`):** `run_command` executes one line up to 240 bytes through `shell.wit` `run` when `agent` is started from `wm`'s shell window (`Ctrl+Alt+F5`), inheriting the shell's own confirmation rule for machine-changing commands.
- **Secrets and sessions (`SLOT_SECRETS`, `SLOT_OWN`):** API keys live in `keystore` (`system/keystore/secrets/agent.kept`), profiles live in `system/own/agent/agent.conf`, and versioned conversation transcripts (`version = 1`, `MC-12.4`) live in `system/own/agent/sessions/<id>.json` without any API keys (`MC-10.3`, `MC-11.9`).

### Usage

```text
# 1. Store an API key in keystore (no echo) and configure a profile:
agent --line key set anthropic
agent --line config set claude --format anthropic \
    --url https://api.anthropic.com/v1/messages \
    --model <your-chosen-model> --key anthropic \
    --context-window 200000 --default

# 2. Interactive TUI (on the console screen, or in a resizable window when started inside wm's shell window):
agent data/proj/
agent data/proj/ --resume

# 3. Headless one-shot execution (text or structured --json output):
agent data/proj/ --line -p "Summarize hello.txt"
agent data/proj/ --line --allow edit_file,write_file -p "Update status in hello.txt" --json
agent --line sessions
```

Inside the TUI: `Enter` submits a prompt, `Esc` cancels an in-flight streaming turn (or exits when idle on an empty prompt), `F2` (or `/mode ask|allow|plan`) switches permission modes, `PgUp`/`PgDn` scrolls the transcript, `/compact` compacts older turns, and `/quit` saves the session and exits.

## Evidence and current limits (MC-12.1, MC-12.3)

- **Tested on the host (`scripts/host_tests.sh`):**
  - `tests/llm_host.rs`: SSE + JSON delta reassembly cut at every single byte boundary (`1..len`) and 1 byte at a time across Anthropic Messages, OpenAI Chat Completions, OpenAI Responses and Google Gemini; parallel tool calls and multi-result user turns; `max_tokens`, `pause_turn`, `refusal`, truncated streams and SSE `error` events; HTTP error classification (`429`, `529`, `503`, `500`, `400`, `401`, `404`) and `Retry-After` (delta-seconds and HTTP-date); pinned API version enforcement (`MC-12.4`); and secret scrubbing/redaction (`MC-10.3`, `MC-11.9`).
  - `tests/ask_host.rs`: `ask` CLI argument parsing, command-line secret refusals, and `ask.conf` profile serialization/parsing.
  - `tests/agent_host.rs`: `agent` CLI/config parsing & scope helpers, exact-match file editing & unified diff hunks, relative-path confinement (`..`, `:`, `/`, `\`), permission modes (`ask`, `allow`, `plan`, headless `--allow`), all 10 built-in tools, multi-turn parallel tool-call loop, `AGENTS.md` loading & `CacheControl::Ephemeral` markers, context compaction, versioned session JSON encode/decode without secrets, prompt-injection non-escalation, and `mind::tui` grid + modal diff-approval rendering.
- **Tested in QEMU (`x86_64`, `tests/qemu_smoke.py --suites ask agent` against `tests/llm_stub.py`):**
  - `--suites ask`: end-to-end HTTPS + TLS 1.3 verification against the test CA in `tlsroots.pem`, isolated `parse` service for HTTP heads and SSE JSON, `keystore` secret persistence via `secret-line` (no echo) and piped stdin, `SLOT_OWN` profile storage, Anthropic / OpenAI Chat / OpenAI Responses / Gemini streaming exchanges, piped prompts, `429` + `Retry-After` recovery, plain `http://` refusal, untrusted certificate refusal, runtime flow-grant prompt (`N` refused, `O` allowed once), and absence of raw keys in console and `dmesg` logs.
  - `--suites agent`: in-process VFS narrowing (`Dir::scope`) on `data/proj` and `data/proj/`, `AGENTS.md` loading and `cache_control` prefix markers on the wire, interactive TUI diff review (`N` leaves `data/proj/hello.txt` unchanged on disk; retry `N` -> `Y` updates `data/proj/hello.txt` and renders the live `update_tasks` checklist), `wm` window launch executing `run_command` (`hostname`) through `shell.wit` `run` and blocking untrusted prompt-injection escapes (`../escaped.txt`, `system:keystore/secrets`, unauthorized `injected.txt`), headless `-p` / `--mode plan` / `--allow` / `--json`, `dmesg` audit trail (`MC-10.3`), and session save/resume in `system/own/agent/sessions/` with zero secret leakage.
- **Not yet tested (MC-12.1, MC-12.3):**
  - Live exchanges of `ask` and `agent` against external public provider endpoints (Anthropic, OpenAI, Google, xAI, Mistral) over real hardware networking using a maintainer API key; `260-AGT-0002` and `260-AGT-0003` remain open for that real-machine check.
  - Scoped directory launch from `fm` (`agent <dir>`) and a dedicated launcher shortcut in `wm` depend on `APP` (`issues/requests-APP.md`).
