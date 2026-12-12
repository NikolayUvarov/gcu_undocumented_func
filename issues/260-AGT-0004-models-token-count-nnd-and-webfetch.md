# 260-AGT-0004 — Provider Models API discovery, preflight token counting, local `nnd` bridge and consent-gated `fetch_url`

**Type:** library + tools (`libmind/src/llm/`, `ask/`, `agent/`, `tests/`, `docs/agents/README.md`) · **Owner:** `AGT` · **Priority:** P1 · **Status:** open · **Blocked by:** — ([260-AGT-0001](../issues-done/260-AGT-0001-llm-provider-interface.done) done; [260-AGT-0002](260-AGT-0002-ask-console-client.md) and [260-AGT-0003](260-AGT-0003-terminal-coding-agent.md) in the landing queue) · **Main task:** [260](260-ai-agents-on-the-platform.md) · **Roadmap:** track G (user services); Article 8 (the cognitive plane) · **Constitution:** MC-3.1, MC-3.8, MC-3.9, MC-8.1, MC-10.3, MC-11.4, MC-11.5, MC-11.6, MC-11.9, MC-11.11, MC-12.1, MC-12.3, MC-12.4

## Problem

- [260](260-ai-agents-on-the-platform.md) (§1 and §2) specifies four remaining capabilities beyond the core streaming and VFS/shell tool loop of `260-AGT-0001..0003`:
  1. **Models API discovery (`GET /v1/models`, `GET /v1/models/{id}`, `GET /v1beta/models`):** listing available models and fetching a user-chosen model's `max_input_tokens` / context window without hardcoding any model names or limits.
  2. **Preflight token counting (`POST /v1/messages/count_tokens`, `:countTokens`, and explicit estimated fallback):** checking token size before sending large requests and distinguishing provider-exact counts from local estimates (`MC-12.3`).
  3. **Local model runtime (`nnd`, [262](262-model-runtime-on-the-machines-full-hardware.md)):** querying `SLOT_NN` (`idl/nn.wit`) with no network grant, reporting live `nnd` quota, workers and loaded `nrl.model/0` packages, and refusing generative text/tool turns honestly (`MC-12.3`) until `262`'s decoder-transformer stage exists.
  4. **Read-only web text tool (`fetch_url`):** fetching one `https://` URL read-only through `BADGE_TLS_NO_DEVICE` and `SLOT_PARSE` (`MC-11.6`, `MC-11.11`), gated by `agent`'s permission mode and network flow consent, stripping scripts/styles/hidden blocks/control characters, and returning plain text + links strictly as untrusted data (`MC-3.9`, `MC-11.5`).

## Plan

1. **Models API & preflight token counting (`libmind/src/llm/models.rs`, `ask`, `agent`):**
   - `ModelInfo`, `list_models` and `get_model` across Anthropic (`/v1/models`, `/v1/models/{id}`), OpenAI Chat/Responses (`/v1/models`, `/v1/models/{id}`) and Google Gemini (`/v1beta/models`, `/v1beta/models/{id}`), parsed through `SLOT_PARSE` (`MC-11.11`) with pinned version checks (`MC-12.4`) and wiped auth header copies (`MC-10.3`, `MC-11.9`).
   - `TokenCount` + `TokenCountSource` (`ProviderExact` vs `Estimated`): Anthropic `POST /v1/messages/count_tokens`, Gemini `POST /v1beta/models/{id}:countTokens`, and `estimate_request_tokens` for OpenAI-compatible endpoints (labeled `estimated` citing `MC-12.3`).
   - Expose `ask models`, `ask count`, `agent --line models`, TUI `/models` & `/count`, automatic `get_model` context-window lookup on session start, and automatic preflight token counting in `agent` when estimated context reaches 50% of `context_window`.
2. **Local `nnd` bridge (`libmind/src/llm/nnd.rs`, `ask`, `agent`):**
   - Add `ProviderKind` (`Remote(WireFormat)` | `Nnd`, pinned version `"1.0"` for `mind:nn@1.0.0`) and `NndBackend` (`NndService` over `SLOT_NN` on MIND Core).
   - Drop `SLOT_NN` at startup whenever a remote profile is used, and drop `SLOT_NETWORK` + `SLOT_TLS` whenever `nnd` is used (`MC-3.1`, `MC-3.8`).
   - Query live `nn::status` and `nn::models`, and return an explicit `(MC-12.3)` refusal for generative text/tool turns naming `nnd`'s current `nrl.model/0` numeric graph scope.
3. **Consent-gated read-only `fetch_url` (`agent/src/webfetch.rs`, `agent/src/tools.rs`, `agent/src/main.rs`):**
   - Refuse plain `http://` and HTTPS->HTTP redirects (`(MC-11.6)`), parse HTTP heads via `SLOT_PARSE` (`MC-11.11`), decode `gzip`/`deflate` up to 256 KiB, fetch zero subresources, and reduce HTML/text to bounded UTF-8 text + links (stripping `<script>`, `<style>`, `hidden` / `aria-hidden="true"` / `display:none`, and bidi/control characters).
   - Require user approval in `ask`/`plan` modes (and `--allow fetch_url` in headless `-p`), enforce static flow grant or runtime `socket::ask` consent, log `[AGENT] AUDIT fetch_url ... (MC-10.3)`, and treat fetched text as untrusted data (`MC-3.9`, `MC-11.5`).
4. **Verification & documentation:**
   - Extend `tests/llm_host.rs`, `tests/ask_host.rs`, `tests/agent_host.rs`, `tests/llm_stub.py`, `tests/qemu_smoke.py` (`--suites ask,agent`), and `docs/agents/README.md`.

## Acceptance criteria

- **Host tests (`tests/llm_host.rs`, `tests/ask_host.rs`, `tests/agent_host.rs`):**
  - `list_models`, `get_model` and `count_tokens` (`ProviderExact` on Anthropic/Gemini, `Estimated` on OpenAI) across wire formats;
  - `NndBackend` model listing and honest `(MC-12.3)` generative-turn refusal;
  - `webfetch` HTML/text sanitization (`<script>`, `<style>`, `hidden`, `display:none`, entities, links, bidi/control stripping, `http://` refusal) and `fetch_url` permission gating + prompt-injection non-escalation.
- **Builds:** `./02_build.sh` (`x86_64`) and `ARCH=aarch64 ./02_build.sh` (`aarch64`) pass with zero warnings and a clean tree.
- **QEMU (`x86_64`, `--suites ask,agent`):**
  - `ask models`, `ask count` (`provider-exact` and `estimated`), and `ask -f nnd` (`SLOT_NN` status & `(MC-12.3)` honesty check with no network grant);
  - `agent --line models`, preflight `count_tokens` + dynamic model `max_input_tokens` discovery, and `agent` `fetch_url` over HTTPS (including runtime/static flow check, audit log, and prompt-injection HTML page gaining zero authority).
- **Docs:** `docs/agents/README.md`.

## Progress (2026-12-12)

- Implemented `libmind::llm::models` (`ModelInfo`, `list_models`, `get_model`, `TokenCount`, `TokenCountSource`, `count_tokens` for Anthropic `/v1/messages/count_tokens` and Gemini `:countTokens`, and `estimate_request_tokens` labeled `estimated` citing `MC-12.3`), `libmind::llm::nnd` (`ProviderKind`, `NND_VERSION_1_0` pinned to `mind:nn@1.0.0` per `MC-12.4`, `NndBackend`, `NndService` over `SLOT_NN`, `inspect_nnd`, `nnd_models_to_info`, `honest_generative_refusal` citing `MC-12.3`), `ask models` & `ask count` & `ask -f nnd`, `agent --line models` & TUI `/models` + `/count` & automatic `get_model` context-window lookup + preflight `count_tokens`, and `agent/src/webfetch.rs` + `fetch_url` (`https://`-only & HTTPS-only redirects `MC-11.6`, `SLOT_PARSE` HTTP heads `MC-11.11`, `gzip`/`deflate` up to 256 KiB, zero subresources, HTML/text reducer stripping `<script>`, `<style>`, comments, `hidden`/`aria-hidden="true"`/`display:none`/`visibility:hidden`, `javascript:`/`data:` links and bidi/C0/C1 controls, permission-mode & `--allow fetch_url` gating, `[AGENT] AUDIT fetch_url ... (MC-10.3)`).
- Verified host tests (`tests/llm_host.rs` 12/12, `tests/ask_host.rs` 5/5, `tests/agent_host.rs` 12/12), `./02_build.sh` (`x86_64`) and `ARCH=aarch64 ./02_build.sh` (`aarch64`), and QEMU `x86_64` `--suites ask,agent` against `tests/llm_stub.py` and live `nnd`.
- Remains open for a real-machine exchange against external public provider Models/`count_tokens` endpoints and a public HTTPS web page (`MC-12.1`, `MC-12.3`).

## Related

[260](260-ai-agents-on-the-platform.md), [260-AGT-0001](../issues-done/260-AGT-0001-llm-provider-interface.done), [260-AGT-0002](260-AGT-0002-ask-console-client.md), [260-AGT-0003](260-AGT-0003-terminal-coding-agent.md), [262-APP-0112](../issues-done/262-APP-0112-the-model-service-nnd.done), [255](255-text-web-browser.md).
