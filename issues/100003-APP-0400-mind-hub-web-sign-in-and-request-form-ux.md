# 100003-APP-0400 — MIND Hub web pages: cleaner sign-in and new-request interface, 30-minute one-time codes, and host `improve --ca`

**Type:** improvement (`tools/mindhub/`, `improve/`, `docs/hub/`) · **Owner:** `APP` (numbered in the `0400+` block and implemented at the maintainer's direct instruction, 2026-12-29; recorded by `SUP` from MIND Hub request #1) · **Priority:** P1 · **Status:** open (2026-12-29) · **Blocked by:** — · **Roadmap:** track G / [100003](100003-mind-hub-requests-conversation-check-and-updates.md) · **Constitution:** MC-3.1, MC-10.3, MC-11.5, MC-12.1, MC-12.3, MC-12.4

**Recorded by:** `SUP` (`agy/SUP-support`), 2026-12-29, from MIND Hub request #1 (`improvement`), at the maintainer's instruction.

## Problem

1. **Web sign-in and request-entry usability (`MIND Hub request #1`, `tools/mindhub/src/pages.rs`):**
   - `/hub/` and `/hub/admin/` currently render minimally styled default browser form controls with little visual hierarchy: the sign-in screen does not step the user clearly through obtaining a pairing code, the new-request form lacks structured field grouping, character-bound hints (`120` chars title, `8192` bytes description), and clear descriptions of request kinds (`fault`, `improvement`, `capability`) and visibility/security options, and request lists/threads show plain unbadged state strings.
   - Pages must remain 100% script-free (`Content-Security-Policy` with zero JavaScript, single-HTML response, light and dark themes, responsive desktop and phone layout; [docs/hub/server.md](../docs/hub/server.md) section 4).
2. **One-time pairing and admin sign-in code lifetime (`tools/mindhub/src/hub.rs`):**
   - `CODE_MS` is currently `10 * 60_000` (10 minutes), which is too short during interactive browser and device workflows; the maintainer asked on 2026-12-29 to raise it to **30 minutes** (`30 * 60_000`) across code, web copy, tests, and docs (`MC-12.3`).
3. **Host `improve` behind TLS-terminating RSA frontends (`improve/host/`):**
   - `mindcore-hub.qublo.org` serves an RSA TLS certificate chain, so `mindhub --ca` works while `improve/host` (which currently exposes only `--pin` with Ed25519/P-256) fails TLS handshake. Supporting `--ca BUNDLE.pem` (and `--proxy`) in `improve/host` aligns it with `tools/mindhub` (`100003-APP-0160`).

## Plan

1. Redesign the script-free HTML + CSS layout in `tools/mindhub/src/pages.rs` (light and dark palettes, clear header bar, step-by-step sign-in card with monospace 8-char code field, structured request composer with field hints and radio/checkbox cards, semantic state badges on `/hub/`, `/hub/requests/{id}`, `/hub/board`, and `/hub/admin/*`) while preserving every route, form field name, CSRF `t` token, cookie attribute, and `Content-Security-Policy` invariant.
2. Raise `pub const CODE_MS: u64 = 30 * 60_000;` in `tools/mindhub/src/hub.rs` and update matching messages, tests (`tools/mindhub/tests/{hub,pages}.rs`), `improve/app/src/main.rs`, and `docs/hub/{README,improve,server}.md`.
3. Add `--ca BUNDLE.pem` and `--proxy` support (`ca <path>` / `proxy <url>` in `hub.conf`) to `improve/host/` with tests in `improve/host/`.

## Acceptance criteria

- [ ] `/hub/`, `/hub/sign-in`, `/hub/requests/{id}`, `/hub/board`, and `/hub/admin/*` render the improved responsive script-free UI in light and dark modes with zero JavaScript and strict `Content-Security-Policy`, verified by `tools/mindhub` tests (`tests/pages.rs`, `tests/conformance.rs`, `tests/hub.rs`).
- [ ] One-time user pairing codes and admin sign-in codes carry a 30-minute lifetime (`CODE_MS = 30 * 60_000`), and all user-facing strings and `docs/hub/` pages state 30 minutes (`MC-12.3`).
- [ ] `improve/host` supports `setup --hub URL (--pin HEX... | --ca BUNDLE.pem) [--proxy URL|none]` and passes its host test suite.

## Related

[100003](100003-mind-hub-requests-conversation-check-and-updates.md), [102000](../issues-done/102000-incoming-requests-read-sorted-and-answered.done), [100003-APP-0160](100003-APP-0160-the-hub-reached-by-agents-through-a-proxy.md), [docs/hub/README.md](../docs/hub/README.md), [docs/hub/server.md](../docs/hub/server.md), [docs/hub/improve.md](../docs/hub/improve.md).
