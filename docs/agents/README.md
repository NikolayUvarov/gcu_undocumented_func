# The agent module: `libmind::llm`, `ask` and `agent`

**Track:** `AGT` ([260](../../issues/260-ai-agents-on-the-platform.md), [docs/communications-and-agents.md](../communications-and-agents.md)) · **Tasks:** [260-AGT-0001](../../issues-done/260-AGT-0001-llm-provider-interface.done), [260-AGT-0002](../../issues/260-AGT-0002-ask-console-client.md), [260-AGT-0003](../../issues/260-AGT-0003-terminal-coding-agent.md), [260-AGT-0004](../../issues-done/260-AGT-0004-models-token-count-nnd-and-webfetch.done), [260-AGT-0005](../../issues-done/260-AGT-0005-effect-journal-and-checkpoint-sessions.done), [260-AGT-0006](../../issues-done/260-AGT-0006-read-only-subagents-and-mcp-tools.done), [260-AGT-0007](../../issues-done/260-AGT-0007-bilingual-docs-and-authority-profile.done) · **Authority profile:** [docs/profile/agents.md](../profile/agents.md) · **Constitution:** MC-3.1, MC-3.4, MC-3.8, MC-3.9, MC-6.6, MC-6.10, MC-6.11, MC-6.12, Appendix B.4, RFC 001 §9, MC-8.1, MC-10.3, MC-11.4, MC-11.5, MC-11.6, MC-11.9, MC-11.11, MC-12.1, MC-12.3, MC-12.4 · **Russian version:** [README_RU.md](README_RU.md) (kept in sync; the English text is the reference)

## Overview

The agent module gives MIND Core user-space programs a single `no_std` + `alloc` interface to language-model providers over HTTPS + Server-Sent Events and to the local `nnd` model runtime (`SLOT_NN`):

1. **`libmind::llm` (`libmind/src/llm/`):** unified messages, system prompts, prompt-caching markers (`cache_control`), JSON Schema tool definitions, parallel `tool_use` and `tool_result` blocks, incremental SSE + JSON delta reassembly, stop reasons, token usage, HTTP error classification and `Retry-After` computation, Models API discovery (`list_models`, `get_model`), preflight token counting (`count_tokens` vs explicit `estimate_request_tokens`), and the local `nnd` (`mind:nn@1.0.0`) bridge.
2. **`ask` (`ask/`):** a single-turn console utility for interactive questions, scripts, model listing (`ask models`) and preflight token counting (`ask count`).
3. **`agent` (`agent/`):** the interactive `mind::tui` (full-screen console and `wm` window) and headless (`-p`) coding and operating agent with in-process VFS directory scoping, diff-reviewed edits, lent shell execution, consent-gated read-only `fetch_url` web text extraction, bounded read-only sub-agents (`spawn_readers`, `MC-3.8`), Model Context Protocol (`MCP`) HTTPS JSON-RPC 2.0 tool servers with stated authority, automatic context-window discovery & preflight token counting, context compaction, pre/post tool-call effect journaling (`MC-6.10`, Appendix B.4), and `mind::checkpoint` format-4 session persistence, epoch fencing (`MC-6.12`) and CAR v1 move across stores/VMs ([313](../../issues-done/313-persistent-actors.done)).

Neither `ask` nor `agent` is the system's "Mind" of Article 8: each runs as an unprivileged user application holding only the capabilities its launcher and the loader grant it (MC-3.1, MC-8.1).

## `libmind::llm`

### Supported providers and pinned versions (MC-12.4)

| `ProviderKind` | Config token | Default path / IPC | Auth | Pinned version | Providers covered |
|---|---|---|---|---|---|
| `Remote(AnthropicMessages)` | `anthropic` | `/v1/messages` (`/v1/models`, `/v1/messages/count_tokens`) | `x-api-key` | `2023-06-01` | Anthropic Claude (Messages API) |
| `Remote(OpenAiChat)` | `openai-chat` | `/v1/chat/completions` (`/v1/models`) | `Authorization: Bearer` (optional for local) | `v1` | OpenAI, xAI (Grok), Mistral, DeepSeek, OpenRouter, Ollama, vLLM, llama.cpp |
| `Remote(OpenAiResponses)` | `openai-responses` | `/v1/responses` (`/v1/models`) | `Authorization: Bearer` (optional for local) | `v1` | OpenAI / Codex Responses API |
| `Remote(Gemini)` | `gemini` | `/v1beta/models/{model}:streamGenerateContent?alt=sse` (`/v1beta/models`, `:countTokens`) | `x-goog-api-key` | `v1beta` | Google Gemini API |
| `Nnd` | `nnd` | `SLOT_NN` (`idl/nn.wit`, zero network) | capability badge | `1.0` | Local MIND Core `nnd` service (`mind:nn@1.0.0`, [262](../../issues/262-model-runtime-on-the-machines-full-hardware.md)) |

- **No hardcoded model names:** `Request` requires a non-empty `model` supplied from user configuration or command-line flags; an empty model is refused with `Error::MissingModel`.
- **Models API discovery (`llm::models`):** `list_models` (`GET /v1/models`, `GET /v1beta/models`) and `get_model` (`GET /v1/models/{id}`, `GET /v1beta/models/{id}`) parse model IDs, display names, `context_window` (`max_input_tokens` / `inputTokenLimit` / `context_length`) and `max_output_tokens` through `SLOT_PARSE` (`MC-11.11`).
- **Preflight token counting (`TokenCountSource`, `MC-12.3`):** `count_tokens` calls `POST /v1/messages/count_tokens` on Anthropic and `POST /v1beta/models/{id}:countTokens` on Gemini, labeling the result `provider-exact` (`TokenCountSource::ProviderExact`). Where an OpenAI-compatible server exposes no token-count endpoint, `count_tokens` falls back to `estimate_request_tokens`, explicitly labeled `estimated` citing `(MC-12.3)` (`TokenCountSource::Estimated`) so an estimate is never presented as an exact tokenizer count.
- **Local `nnd` runtime bridge (`llm::nnd`, `MC-12.3`):** `inspect_nnd` queries live `nn::status` (quota, used bytes, active/max workers, loaded models, active sessions) and `nn::models` (`nrl.model/0` package names and SHA-256 digests) over `SLOT_NN` with **no network grant**. Because `nnd` (`mind:nn@1.0.0`) currently executes checked `nrl.model/0` numeric `f64` row graphs rather than autoregressive text/tool generation, generative turns against `format = nnd` return an explicit `(MC-12.3)` refusal stating what `nnd` serves today instead of faking or claiming local LLM generation.
- **Explicit API versions (MC-12.4):** every adapter and `Nnd` checks the configured version against its named constant before sending a request and refuses any other version with a message citing `(MC-12.4)`.
- **Secret protection (MC-10.3, MC-11.9):**
  - `SecretKey` redacts `Debug` (`SecretKey([REDACTED])`), implements no `Display`, rejects whitespace and control bytes (preventing header injection), and wipes its buffer with volatile writes on drop.
  - Gemini keys are sent exclusively in the `x-goog-api-key` header, never in the URL query string.
  - Request header copies in `PreparedRequest` are wiped immediately after the HTTP request head is written to the transport.
  - Any occurrence of the raw key echoed back inside an upstream HTTP error body or SSE `error` event is scrubbed to `[REDACTED]` before `Error` is constructed.
- **Isolated parsing (MC-11.11):** HTTP response heads go through `mind::http::Parser` (`mind::parse::Service(Endpoint(SLOT_PARSE))` on MIND Core) and SSE JSON payloads go through `llm::JsonParser` (`llm::ParseService(Endpoint(SLOT_PARSE))` on MIND Core, `llm::LocalJson` in host tests).
- **Checked completion (MC-11.5, MC-6.6):** `StreamDecoder::finish` verifies that a valid terminal stop event and stop reason (`end_turn`, `tool_use`, `max_tokens`, `pause_turn`, `refusal`, `stop_sequence`) arrived before returning `TurnResponse`; truncated streams fail with `Error::IncompleteStream`.

## `ask`

### Authority and storage

`ask` requests `REQUEST_CONSOLE | REQUEST_NETWORK | REQUEST_PARSE | REQUEST_TLS | REQUEST_OWN | REQUEST_SECRETS | REQUEST_SECRET_LINE | REQUEST_NN` and holds **no** `REQUEST_FILES`, `REQUEST_SHELL` or `REQUEST_LIFECYCLE` capability (`SLOT_NN` is dropped immediately when running a remote HTTPS profile, and `SLOT_NETWORK` + `SLOT_TLS` are dropped immediately when querying local `nnd`):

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

# 3. Discover models, count input tokens, inspect local nnd, or ask a question:
ask models
ask models <model-id>
ask count "Explain capability badges in three sentences."
ask models -f nnd
ask "Explain capability badges in three sentences."
cat notes.txt | ask -p claude "Summarize these notes:"
```

## `agent`

### Authority, VFS confinement and untrusted tool data

`agent` requests `REQUEST_LINE | REQUEST_FILE | REQUEST_SHELL | REQUEST_NETWORK | REQUEST_PARSE | REQUEST_TLS | REQUEST_OWN | REQUEST_SECRETS | REQUEST_SECRET_LINE | REQUEST_LOG | REQUEST_NN | REQUEST_BLOCKSTORE` and never requests `REQUEST_FILES`, `REQUEST_LIFECYCLE`, `REQUEST_AUTHORITY` or `REQUEST_FIRMWARE` (`SLOT_NN` is dropped immediately for remote HTTPS profiles and management subcommands, and `SLOT_NETWORK` + `SLOT_TLS` are dropped immediately for `format = nnd` and CAR `--move` / `--import`):

- **In-process VFS narrowing (`MC-3.1`, `MC-3.4`, `MC-3.8`):** before any model request is built, `agent` opens the chosen `<dir>` (`ram:` when omitted; `<dir>` must be the first argument so the shell's `REQUEST_FILE` rule scopes `SLOT_FILE` to its volume/parent), mints a narrower `vfs.wit` `scope` capability directly into `SLOT_VFS` via `Dir::scope(mode != PermissionMode::Plan, SLOT_VFS)`, and immediately drops `SLOT_FILE`, `SLOT_STOREFS` and its original `SLOT_VFS`. Both `agent data/proj` and `agent data/proj/` confine `SLOT_VFS` to `data/proj` alone (for the top-level `data/` root itself, write `agent data/` so the shell's parent rule selects `data` rather than the read-only boot root). Relative tool paths also reject `..`, volume prefixes (`:`), leading `/` and `\`.
- **Permission modes and audit trail (`MC-10.3`):**
  - `ask` (default): every state-changing tool (`write_file`, `edit_file`, `make_dir`, `run_command`) displays a unified line diff or command preview in a modal `mind::tui` dialog and waits for `Y` (allow once), `A` (allow tool for session) or `N` / `Esc` (deny). In headless `-p` mode, state-changing tools are refused unless explicitly listed in `--allow <tool,...>`.
  - `allow` (`--mode allow` or `F2` / `/mode allow`): pre-approves state-changing tools within the scoped project directory for the current session.
  - `plan` (`--mode plan` or `F2` / `/mode plan`): read-only; state-changing tools are refused (and when started with `--mode plan`, the VFS scope capability itself is minted read-only).
  - Every state-changing attempt and user decision writes an `[AGENT] AUDIT <tool> ... (MC-10.3)` record to `logd` (`dmesg`), while normal `println!` output is kept local (`mind::log::keep_output_local()`).
- **Untrusted tool outputs (`MC-3.9`, `MC-11.5`):** file contents, directory listings, command output and `fetch_url` web pages are treated purely as untrusted data; `PermissionPolicy` can be changed only by startup flags or direct user keyboard input.
- **Consent-gated read-only web fetch (`fetch_url`, `MC-11.5`, `MC-11.6`, `MC-11.11`):** fetches a single `https://` URL read-only via `BADGE_TLS_NO_DEVICE`, parses HTTP heads in `SLOT_PARSE`, follows up to 5 HTTPS-only redirects (refusing plain `http://` and HTTPS -> HTTP downgrades citing `(MC-11.6)`), decodes `gzip`/`deflate` up to 256 KiB, fetches zero subresources/images, and reduces HTML or plain text to bounded UTF-8 text + visible links (stripping `<script>`, `<style>`, comments, `hidden` / `aria-hidden="true"` / `display:none` / `visibility:hidden` elements, `javascript:`/`data:` links, and Unicode bidi/C0/C1 control characters). Requires user approval in `ask` and `plan` modes (or `--allow fetch_url` in headless `-p`), enforces static flow grant or runtime `socket::ask` user consent (`--no-ask` refuses runtime flow prompts), and logs `[AGENT] AUDIT fetch_url ... (MC-10.3)`.
- **Automatic context-window discovery & preflight token counting (`MC-12.3`):** when a session starts with the default context window, `agent` queries `GET /v1/models/{id}` (or `/v1beta/models/{id}`) once to adopt the model's advertised `max_input_tokens` / `inputTokenLimit`; whenever estimated context reaches 50% of the active window, `agent` runs preflight `count_tokens` (`[preflight] input_tokens=... (provider-exact)` or `(estimated — ..., MC-12.3)`) and compacts older turns if >= 80% full before sending the turn.
- **Shell commands (`SLOT_SHELL`):** `run_command` executes one line up to 240 bytes through `shell.wit` `run` when `agent` is started from `wm`'s shell window (`Ctrl+Alt+F5`), inheriting the shell's own confirmation rule for machine-changing commands.
- **Read-only parallel sub-agents (`spawn_readers`, `MC-3.8`):** lets the model fan out 1..=4 bounded read-only sub-agent tasks (`MAX_SUBAGENT_TURNS = 6`, depth = 1) inside the project's narrowed `Dir::scope` with only `read_file`, `list_dir`, `find_files` and `grep_files` (`grep_search` alias). Any forged mutating, command, network, interactive, recursive or MCP tool call inside a sub-agent is refused immediately citing `(MC-3.8)`. Sub-agent token usage rolls into the parent session totals while keeping intermediate file reads out of the parent context window.
- **Model Context Protocol (`MCP`) HTTPS tool servers (`agent/src/mcp.rs`, `MC-10.3`, `MC-11.5`, `MC-11.6`, `MC-11.11`, `MC-12.4`):** configured via `agent --line mcp add <server> <https://host[:port]/path> <read-only|mutating> "<stated_authority>"` (stored in `agent.conf`; plain `http://` refused citing `MC-11.6`). At session start, `agent` runs MCP JSON-RPC 2.0 `initialize` (verifying pinned protocol versions `"2025-03-26"` or `"2024-11-05"` per `MC-12.4`), `notifications/initialized` and `tools/list` over `BADGE_TLS_NO_DEVICE` and `SLOT_PARSE`, exposing tools as `mcp__<server>__<tool>` with their stated authority summary. `mutating` MCP servers are refused in `plan` mode and journaled in the effect journal (`MC-6.10`); all MCP calls require `ask` user approval (showing URL, stated authority and JSON arguments) or `--allow`, scrub C0/C1/bidi controls (`MC-11.5`), and write `[AGENT] AUDIT mcp__... (MC-10.3)` records to `logd`.
- **Pre/post effect journal and `mind::checkpoint` format-4 sessions (`SLOT_BLOCKSTORE`, `MC-6.10`, `MC-6.11`, `MC-6.12`, Appendix B.4, [313](../../issues-done/313-persistent-actors.done)):**
  - Before executing any approved state-changing tool (`write_file`, `edit_file`, `make_dir`, `run_command`, or `mutating` MCP tool), `agent` records `Outcome::Pending` (with the `tool_use` block in `session.messages` and no `tool_result` yet) and immediately commits the session; right after execution, it attaches the `tool_result`, settles `Outcome::Done` or `Outcome::Failed`, and commits again.
  - On `--resume`, any interrupted `Outcome::Pending` or unanswered `tool_use` is **never** blindly re-executed (`MC-6.10`, Appendix B.4):
    - For scoped project file and directory mutations (`write_file`, `edit_file`, `make_dir`), `agent` inspects the VFS target inside `Dir::scope` against the pre-call and intended SHA-256 digests recorded before execution: if the target matches `intended_sha256` (or the directory now exists) it settles `Outcome::Done` (`is_error: false`); if the target still matches `pre_sha256` (or is still `NotFound`) it settles `Outcome::Failed` (`is_error: true`).
    - For external mutations (`run_command`, `mutating` MCP calls) or unexpected third-party file contents where the outcome cannot be verified locally, `agent` keeps the entry `Outcome::Pending` in the format-4 `mind::checkpoint` manifest while attaching an `is_error: true` `tool_result` stating `"outcome unknown: interrupted during tool execution; inspect state before repeating (MC-6.10, Appendix B.4)"` and surfacing a `[reconciled]` notice; an operator can explicitly settle remaining `Outcome::Pending` manifest entries via `agent [<dir>] --line --settle <id> <done|failed>`.
  - When `SLOT_BLOCKSTORE` is held, sessions carry store-independent random 8-character decimal IDs (`s1000000`..`s9999999`, fitting FAT16 8.3 `<id>.car` archives without cross-store collisions) and are stored as `mind::checkpoint` format 4 (`CONTRACT = "agent"`, `VERSION = 1`, `SCHEMA = 1`) under `checkpoint/agent.<id>` and `checkpoint/agent.<id>/state` (`create_fresh` refuses any already-existing or released ID citing `MC-6.12`), chunking >16 KiB states as checked `mind::dag` blocks, recording logical `Need` descriptions checked via `checkpoint::rebind` (`MC-6.11`), writing an immediate epoch claim commit on `--resume` so concurrent older instances are fenced (`EXIT_FENCED = 75`, `MC-6.12`), and supporting CAR v1 release/export (`agent <car-path> --line --move <id>`) and import (`agent <car-path> --line --import`) across stores/VMs (`slots` degrade to `system/own/agent/sessions/<id>.json` when `SLOT_BLOCKSTORE` is absent). API keys live exclusively in `keystore` (`system/keystore/secrets/agent.kept`) and never enter checkpoints, CAR archives or session files (`MC-10.3`, `MC-11.9`).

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

# 3. Configure an HTTPS MCP server (with stated authority), discover models, or run headless tasks:
agent --line mcp add tracker https://mcp.example.com/rpc read-only "Reads project issue tracker"
agent --line mcp list
agent --line models
agent --line models -f nnd
agent data/proj/ --line -p "Summarize hello.txt"
agent data/proj/ --line --allow edit_file,write_file,fetch_url -p "Update status in hello.txt" --json

# 4. List, settle pending external effects (`MC-6.10`), release/move (`MC-6.12`), and import format-4 checkpoints (`313`):
agent --line sessions
agent data/proj/ --line --settle s4829103 failed
agent data/s4829103.car --line --move s4829103
agent data/s4829103.car --line --import
```

Inside the TUI: `Enter` submits a prompt, `Esc` cancels an in-flight streaming turn (or exits when idle on an empty prompt), `F2` (or `/mode ask|allow|plan`) switches permission modes, `PgUp`/`PgDn` scrolls the transcript, `/models` lists models from the active provider (or `nnd`), `/count` runs preflight token counting on the current session, `/compact` compacts older turns, and `/quit` saves the session and exits.

## Evidence and current limits (MC-12.1, MC-12.3)

- **Tested on the host (`scripts/host_tests.sh`):**
  - `tests/llm_host.rs`: SSE + JSON delta reassembly cut at every single byte boundary (`1..len`) and 1 byte at a time across Anthropic Messages, OpenAI Chat Completions, OpenAI Responses and Google Gemini; parallel tool calls and multi-result user turns; `max_tokens`, `pause_turn`, `refusal`, truncated streams and SSE `error` events; HTTP error classification (`429`, `529`, `503`, `500`, `400`, `401`, `404`) and `Retry-After` (delta-seconds and HTTP-date); Models API (`list_models`, `get_model`) across Anthropic, OpenAI and Gemini; preflight token counting (`ProviderExact` vs `Estimated` citing `MC-12.3`); local `NndBackend` status/models and honest `(MC-12.3)` generative-turn refusal; pinned API/backend version enforcement (`MC-12.4`); and secret scrubbing/redaction (`MC-10.3`, `MC-11.9`).
  - `tests/ask_host.rs`: `ask` CLI argument parsing (`key`, `config`, `models`, `count`, `-f nnd`), command-line secret refusals, and `ask.conf` profile serialization/parsing.
  - `tests/agent_host.rs` (19 tests): `agent` CLI/config parsing (`models`, `mcp`, `--move`, `--import`, `--settle`, `--no-ask`, `-f nnd`) & scope helpers, exact-match file editing & unified diff hunks, relative-path confinement (`..`, `:`, `/`, `\`), permission modes (`ask`, `allow`, `plan`, headless `--allow`), all built-in tools (including `fetch_url` HTML/text sanitization, `<script>`/`<style>`/`hidden`/`display:none`/bidi stripping, HTTPS redirect & `http://` downgrade refusal), `spawn_readers` read-only parallel sub-agents (forged mutating/recursive refusal citing `MC-3.8` & token rollup), MCP JSON-RPC 2.0 `initialize`/`tools/list`/`tools/call` (pinned version check `MC-12.4`, `plan`/`ask` gating & mutating effect journaling), pre/post tool-call interruption with target-verified file/directory reconciliation (`Outcome::Done` vs `Outcome::Failed`) and `Outcome::Pending` manifest retention + `--settle` operator settlement for external tools (`MC-6.10`, Appendix B.4), `create_fresh` conflict refusal (`MC-6.12`), random 8-char `s\d{7}` session IDs moving across populated stores without collision, `mind::checkpoint` format-4 multi-chunk DAG save/restore + `rebind` (`MC-6.11`) + two-instance epoch fencing (`MC-6.12`) + CAR `--move`/`--import` across stores (`313`), automatic `get_model` context-window discovery + preflight `count_tokens` triggering compaction, multi-turn parallel tool-call loop, `AGENTS.md` loading & `CacheControl::Ephemeral` markers, versioned session JSON encode/decode without secrets, prompt-injection non-escalation, and `mind::tui` grid + modal diff-approval + `/models` & `/count` slash commands.
- **Tested in QEMU (`x86-64/QEMU-0` and `aarch64/QEMU-virt-0`, `tests/qemu_smoke.py --suites ask,agent` and `--arch aarch64 --suites ask,agent` against `tests/llm_stub.py` and live `nnd`):**
  - `--suites ask`: end-to-end HTTPS + TLS 1.3 verification against the test CA in `tlsroots.pem`, isolated `parse` service for HTTP heads and JSON, `keystore` secret persistence via `secret-line` (no echo) and piped stdin, `SLOT_OWN` profile storage, Anthropic / OpenAI Chat / OpenAI Responses / Gemini streaming exchanges, `ask models` & `ask models <id>` (Anthropic & Gemini), `ask count` (`provider-exact` on Anthropic/Gemini and `estimated` citing `MC-12.3` on OpenAI Chat), `ask models -f nnd` over `SLOT_NN` inside a zero-network `.msh` script (`requires: console nn`) plus `ask -f nnd` `(MC-12.3)` generative honesty refusal, piped prompts, `429` + `Retry-After` recovery, plain `http://` refusal, untrusted certificate refusal, runtime flow-grant prompt (`N` refused, `O` allowed once), and absence of raw keys in console and `dmesg` logs.
  - `--suites agent`: in-process VFS narrowing (`Dir::scope`) on `data/proj` and `data/proj/`, `AGENTS.md` loading and `cache_control` prefix markers on the wire, automatic `GET /v1/models/{id}` context-window discovery, interactive TUI diff review (`N` leaves `data/proj/hello.txt` unchanged on disk; retry `N` -> `Y` updates `data/proj/hello.txt` and renders the live `update_tasks` checklist), `wm` window launch executing `run_command` (`hostname`) through `shell.wit` `run` and blocking untrusted prompt-injection escapes (`../escaped.txt`, `system:keystore/secrets`, unauthorized `injected.txt`), `agent --line models`, `agent --line models -f nnd` and `agent -f nnd` `(MC-12.3)` honesty check, preflight `POST /v1/messages/count_tokens` (`[preflight] input_tokens=42 (provider-exact)`), consent-gated `fetch_url` (refused without `--allow fetch_url`, gzipped HTML redirect decoded & stripped of `<script>` and `display:none`, HTTPS -> HTTP redirect downgrade refused citing `(MC-11.6)`, and visible HTML prompt-injection writes blocked), `spawn_readers` read-only sub-agents (`MC-3.8`), HTTPS MCP JSON-RPC 2.0 `read-only` & `mutating` servers (`plan` mode refusal + `dmesg` audit), `mind::checkpoint` format-4 sessions in `SLOT_BLOCKSTORE` (`checkpoint/agent.<sid>` & `/state` with random 8-char `s\d{7}` IDs), real mid-tool `kill` keeping `Outcome::Pending` in the manifest while reconciling `"outcome unknown"` on `--resume` without re-execution plus `--settle` settlement (`MC-6.10`, Appendix B.4), two-instance concurrent epoch fencing (`FENCED`, `MC-6.12`), CAR release/export (`--move`) + isolated domain import (`blocks domain new` + `run -d 1 agent ... --import` + `--resume`, `313`), headless `-p` / `--mode plan` / `--allow` / `--json`, `dmesg` audit trail (`MC-10.3`), and zero secret leakage.
- **Not yet tested (MC-12.1, MC-12.3):**
  - Live exchanges of `ask` and `agent` (streaming turns, Models API, `count_tokens`, and `fetch_url` against public HTTPS web pages) over real hardware networking using a maintainer API key; `260-AGT-0002`, `260-AGT-0003` and `260-AGT-0004` remain open for that real-machine check, and local generative LLM turns in `nnd` await [262](../../issues/262-model-runtime-on-the-machines-full-hardware.md)'s decoder-transformer runtime.
  - Scoped directory launch from `fm` (`agent <dir>`) and a dedicated launcher shortcut in `wm` depend on `APP` (`issues/requests-APP.md`).
