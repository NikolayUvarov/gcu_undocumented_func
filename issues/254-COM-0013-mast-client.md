# 254-COM-0013 — `mast`: MIND Core Mastodon / Fediverse console and full-screen `mind::tui` client, `tests/mastodon_stub.py` and guides

**Type:** program (MIND Core, `no_std`) · **Owner:** communication clients track (`COM`) · **Priority:** P2 · **Status:** in progress (2026-12-20) · **Blocked by:** live maintainer test-account run on a named Mastodon instance ([254](254-mastodon-text-client.md), MC-12.1) · **Main task:** [254](254-mastodon-text-client.md) · **Roadmap:** track G (user services), track D (session parsers) · **Constitution:** MC-3.1, MC-6.6, MC-10.3, MC-11.5, MC-11.6, MC-11.9, MC-11.11, MC-12.1, MC-12.3

## Problem

MIND Core needs a Mastodon and Fediverse text client `mast` ([254](254-mastodon-text-client.md)) that provides both scriptable console subcommands (exiting with `0`, `1`, or `2`, dropping `SLOT_WINDOW` immediately) and an interactive full-screen `mind::tui` interface in `wm`, speaking HTTPS / TLS 1.3 (`BADGE_TLS_NO_DEVICE`) to the user's configured instance within `netpolicy.txt` flow grants (`MC-11.6`), keeping OAuth 2.0 + PKCE secrets in `keystore` (`000-NET-0045`, `MC-10.3`, `MC-11.9`), parsing all untrusted HTTP response heads and JSON payloads inside an isolated `mind::parse::Session` helper (`MC-11.11`), and reducing untrusted federated HTML without scripts or automatic remote image/preview fetches (`MC-11.5`).

## Plan

- **`mast/`** (`#![no_std]`, `#![no_main]`), registered in `02_build.sh` for `x86_64` and `aarch64`:
  - **Console CLI subcommands (`SLOT_WINDOW` dropped at startup):** `mast login <https://instance> [--prepare-pkce | --code-file <path> | --token-file <path>] [--pin <spki-sha256>]` (OAuth 2.0 + RFC 7636 PKCE `S256` via `/api/v1/apps` + `/oauth/token` or `--token-file` / no-echo `shell::secret_line` into `keystore`, refusing raw `--token` on argv `MC-10.3`), `mast logout` (`POST /oauth/revoke` + clearing `keystore`), `mast me`, `mast timeline [home|local|federated|bookmarks|favourites|tag:<name>|list:<id>] [--limit <n>] [--max-id <id>] [--min-id <id>] [--next]` (persisting server HTTP `Link` cursors in `SLOT_OWN` without guessing IDs), `mast thread <id>`, `mast post` (with `--file` / stdin `-`, `--cw`, `--visibility`, `--lang`, `--reply`, `--media <path> --alt <text>` via `POST /api/v2/media` + `202 Accepted` readiness check, and `Idempotency-Key` `MC-6.6`), `mast edit`, `mast delete`, `mast boost`, `mast fav`, `mast bookmark`, `mast follow|unfollow|mute|block`, `mast notifications [--since <id>]`, `mast stream` (SSE `/api/v1/streaming`), `mast media-get <id_or_url> <dest_path>`, and `mast search <query>`.
  - **Full-screen `mind::tui` mode (`mast` with no subcommand, in `wm`):** feed switcher (`1` Home, `2` Local, `3` Federated, `4` Notifications, `5` Bookmarks, `6` Favourites, `/` Search), **Content Warnings (`spoiler_text`) folded until `Enter`**, full **Thread Context** view (`ancestors`, focal post, `descendants`) on second `Enter` or `t`, `b` boost, `f` favourite, `k` bookmark, `d` media download into `ram:`/`data/`, `n` next `Link` page, built-in **Compose / Reply** screen (`c` / `r`) with live `<used>/<max_characters>` counter and `Ctrl+S`/`F2` single-submit `Idempotency-Key` lock (`MC-6.6`), and live background SSE `/api/v1/streaming` updates.
- **Stand-in server, QEMU suite and guides:**
  - `tests/mastodon_stub.py`: Python 3 stdlib HTTPS / TLS 1.3 Mastodon v1/v2 + OAuth 2.0 PKCE (`S256`) + SSE `/api/v1/streaming` + subresource-canary stand-in server.
  - `mast_check` (`--suites mast` in `tests/qemu_smoke.py`) verified on `x86_64` and `aarch64`.
  - Bilingual guides `docs/communications/mast.md` and `docs/communications/mast_RU.md`.

## Acceptance criteria

- [x] `mast` builds cleanly in `./02_build.sh` (`x86_64`) and `ARCH=aarch64 ./02_build.sh` (`aarch64`), leaving `git status --porcelain` empty.
- [x] `help mast` and `mast --help` state the TLS-only / non-E2EE disclaimer (including `direct` posts, `MC-12.3`), `keystore` OAuth token rule (`MC-10.3`), isolated parser usage (`MC-11.11`), and `0`/`1`/`2` exit statuses.
- [x] QEMU suite `mast` passes on both `x86_64` and `aarch64` against `tests/mastodon_stub.py`: raw `--token` on argv refused (`MC-10.3`); plain `http://`, ungranted host (`MC-11.6`) and untrusted TLS certificate refused; `--token-file` login and PKCE `/oauth/revoke` logout; full OAuth 2.0 + PKCE `S256` login; `timeline` + `--next` HTTP `Link` paging; hostile HTML stripped with 0 canary hits (`MC-11.5`); `thread` context; `post` with `202 Accepted` multipart media + alt text, character-limit refusal, and `Idempotency-Key` retry deduplication (`MC-6.6`); `edit`, `delete`, `boost`, `fav`, `bookmark`, `follow`, `notifications --since`, `search`, `media-get` SHA-256, live SSE `stream`, and full-screen `mind::tui` in `wm` (folded CW unfolded on `Enter`, thread context, fav/boost/media save, live SSE push, compose character counter + `Ctrl+S`), with 0 token leaks in logs.
- [x] `mast` suite registered in `ci_local.sh` / `ci.yml` by `KRN` ([000-KRN-0364](../issues-done/000-KRN-0364-the-communication-clients-in-the-gate.done)).
- [ ] Verified against a named live Mastodon instance with the maintainer's test account ([254](254-mastodon-text-client.md), `MC-12.1`).

## Progress (2026-12-12)

- Implemented `mast/` (`mast/src/{cli,tui,main}.rs`, `mast/Cargo.toml`, `mast/Cargo.lock`, `mast/.cargo/config.toml`, `mast/linker.ld`), `tests/mastodon_stub.py`, `docs/communications/mast.md`, and `docs/communications/mast_RU.md`, and wired `"mast:mast:mast.elf"` into `02_build.sh`.
- Verified `tests/mastodon_host.rs` (`8/8` passed with `-D warnings`), `./02_build.sh` (`x86_64`), `ARCH=aarch64 ./02_build.sh` (`aarch64`), and QEMU `--suites mast` on both `x86_64` and `aarch64` (`PASS: mast`).
- **Remaining:** named real-instance test-account verification (`MC-12.1`; CI gate group registration landed in [000-KRN-0364](../issues-done/000-KRN-0364-the-communication-clients-in-the-gate.done)).

## Related

[254](254-mastodon-text-client.md), [254-COM-0012](../issues-done/254-COM-0012-mastodon-protocol-module.done), [253-COM-0007](253-COM-0007-tgtxt-console-client.md), [255-COM-0008](../issues-done/255-COM-0008-www-text-browser.done), [000-KRN-0170](../issues-done/000-KRN-0170-a-programs-own-data-directory.done), [000-NET-0045](../issues-done/000-NET-0045-secrets-per-program-in-keystore.done), [109-NET-0010](../issues-done/109-NET-0010-a-parser-per-session.done).
