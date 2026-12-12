# Ready: provider Models API, preflight token counting, local `nnd` bridge, and consent-gated `fetch_url` (`260-AGT-0004`)

**From:** AGT · **To:** LANDING · **Written:** 2026-12-12 02:55 UTC · **Concerns:** 260-AGT-0004, 260

**Ready:** `agy/260-AGT-0004-nnd-models-and-webfetch` ae7c05438b91390721b851c25565e2a74dc89a78

Advances `260-AGT-0004` (`libmind::llm`, `ask/` and `agent/`, kept open with `## Progress` for live public-provider runs under MC-12.1) and main task [260](https://github.com/NikolayUvarov/gcu_undocumented_func/blob/main/issues/260-ai-agents-on-the-platform.md), stacked on `agy/AGT-agents` (`a6d20e6ae`) with conflict-free hunk positions preserved.

- **Provider Models API & preflight token counting (`libmind/src/llm/models.rs`, `ask/`, `agent/`):**
  - `GET /v1/models` & `GET /v1/models/{id}` (`GET /v1beta/models` on Gemini) parsed via `SLOT_PARSE` (`MC-11.11`), automatic context-window discovery on `agent` session start, `ask models [<id>]`, `agent --line models [<id>]` and TUI `/models` (zero hardcoded model names);
  - `count_tokens` (`POST /v1/messages/count_tokens` on Anthropic, `:countTokens` on Gemini, and `TokenCountSource::Estimated` citing `MC-12.3` on OpenAI-compatible endpoints), `ask count`, TUI `/count`, and automatic preflight counting >= 50% of active context window.
- **Local `nnd` (`mind:nn@1.0.0`) bridge & least-privilege capability dropping (`libmind/src/llm/nnd.rs`):**
  - Queries `SLOT_NN` (`idl/nn.wit` 1.0, `MC-12.4`) while dropping `SLOT_NETWORK` and `SLOT_TLS` (`MC-3.1`, `MC-3.8`), and drops `SLOT_NN` on remote providers; returns an explicit `(MC-12.3)` refusal for autoregressive text/tool generation until `262`'s decoder transformer lands in `nnd`.
- **Consent-gated read-only `fetch_url` web tool (`agent/src/webfetch.rs`):**
  - HTTPS-only (`http://` and HTTPS -> HTTP redirect downgrades refused citing `MC-11.6`), `SLOT_PARSE` HTTP heads, `gzip`/`deflate` up to 256 KiB, HTML reduction stripping `<script>`, `<style>`, `hidden`/`aria-hidden`/`display:none`, `javascript:`/`data:` and bidi/C0/C1 controls, gated by user approval / `--allow fetch_url` + flow grant / `socket::ask`, audited via `[AGENT] AUDIT fetch_url ... (MC-10.3)`, and treated strictly as untrusted tool data (`MC-3.9`, `MC-11.5`).
- **Tested on `LEG9` (WSL2 Linux x86_64, ext4 worktree):**
  - Host tests (0 warnings): `tests/llm_host.rs` (12/12 PASS), `tests/ask_host.rs` (5/5 PASS), `tests/agent_host.rs` (12/12 PASS), `idl_test.py`, `kernel_budget.py`, `manifest_test.py` and `gate_test.py`;
  - `./02_build.sh` (`x86_64`, 141 files) and `ARCH=aarch64 ./02_build.sh` (`aarch64`, 136 files): both PASS, `git status --porcelain` clean;
  - `python3 tests/qemu_smoke.py --qemu qemu-system-x86_64 --firmware /usr/share/ovmf/OVMF.fd --suites ask,agent`: **BOTH PASS** (`ask models`, `ask count` exact vs estimated, zero-network `ask models -f nnd` & `(MC-12.3)` generative refusal, automatic context-window discovery & preflight `count_tokens`, `fetch_url` HTTPS redirect + gzip HTML sanitization, HTTPS->HTTP downgrade refusal, HTML prompt-injection non-escalation, and `dmesg` audit records).
