# 255-COM-0008 — The MIND Core text web browser, `www`, `tests/www_stub.py` and guides

**Type:** program (MIND Core, `no_std`) · **Owner:** communication clients track (`COM`) · **Priority:** P2 · **Status:** in progress (2026-12-12) · **Blocked by:** `KRN` gate group registration for `www` (`ci_local.sh` / `ci.yml`); `NET` `parse.wit` HTML tokenizer helper (`issues/requests-NET.md`); live real-site runs ([255](255-text-web-browser.md), MC-12.1) · **Main task:** [255](255-text-web-browser.md), stages 1–2 · **Roadmap:** track G (user services), track D (Babel) · **Constitution:** MC-3.1, MC-3.8, MC-10.1, MC-10.3, MC-11.3, MC-11.5, MC-11.6, MC-11.11, MC-12.1, MC-12.3

## Problem

MIND Core has one-shot download tools (`get`, `fetch`), but no interactive or scripted HTML browser ([255](255-text-web-browser.md), stages 1–2) that lays out web pages as wrapped text, numbers and follows `[1]`..`[N]` links, fills and submits GET/POST forms, enforces default-off per-site cookies without third-party cookie transmission, and works both as a console filter (`--dump`) and as a full-screen `mind::tui` window inside `wm`.

## Plan

- **Extend `libmind::html`** (`#![no_std]` + `alloc`):
  - `parse_page` / `parse_page_with_forms`: `<title>`, headings (`<h1>`..`<h6>`), `<ul>`/`<ol>`, `<dl>/<dt>/<dd>`, `<blockquote>`, `<pre>`, width-aware ASCII `<table>` with linear `Row N:` fallback on narrow screens, `<img alt>`, `<iframe src>` and `<meta http-equiv="refresh">` disclosed as numbered links without silent redirects, `<noscript>` shown, `<script>`/`<style>`/`hidden`/`display:none` stripped, control-character and ANSI escape sanitization (`MC-11.5`);
  - `<form>` GET and POST field extraction (`text`, `*`-masked `password`, `hidden`, `checkbox`, `radio`, `<select>`, `<textarea>`, `file`, `submit`), `collect_form_pairs`, `encode_form_urlencoded`, and RFC 3986 `resolve_url`.
- **`www/`** (`#![no_std]`, `#![no_main]`), registered in `02_build.sh` for `x86_64` and `aarch64`:
  - **Console mode:** `www --dump [--links] [--source] [--width <cols>] [--form <n> [--field <k=v>]...] [-o <ram:|data/...>] <url>`, dropping `SLOT_WINDOW` immediately so non-window runs never open a window.
  - **Interactive full-screen `mind::tui` mode:** `www [<url>]` in `wm` (`REQUEST_WINDOW`, checking `STATE_HIDDEN` when no `wm` runs): scrollable wrapped page view, `[N]` link and form control selection (`Up`/`Down`/`Tab` or `0..9` + `Enter`), `Left`/`Right` session history `Back`/`Forward`, `g` URL bar, `/` search (`n`/`N`), `=`/`u` page & TLS info, `\` HTML source toggle, `c` per-host cookie consent toggle, `b`/`B` bookmarks in `SLOT_OWN`, `d` save into `ram:` or `data/`, `q` quit confirmation, and `<U+XXXX>` fallback for glyphs absent from `font16::CODES`.
  - **Authority & security (`MC-3.1`, `MC-11.5`, `MC-11.6`, `MC-11.11`, `MC-12.3`):** HTTPS / TLS 1.3 via `BADGE_TLS_NO_DEVICE` and `tlsroots.pem` (plain `http://` refused unless `--insecure-http` or interactive confirmation, and marked `[PLAIN HTTP - UNENCRYPTED]`); `netpolicy.txt` flow grant or runtime `socket::ask` (`--no-ask` exits `4`); HTTP response heads parsed in an isolated `mind::parse::Session` (`SLOT_PARSE`); `gzip`/`deflate` decoded via `mind::http_coding`; HTTP Basic (`-u`) over HTTPS only and stripped across cross-origin redirects; RFC 6265 cookies off by default until allowed per host and never sent third-party.
- **Tests and bilingual guides:**
  - Host unit and TUI grid tests `tests/www_host.rs` (auto-discovered by `scripts/host_tests.sh`);
  - Python stdlib HTTPS + plain-HTTP + subresource-canary server `tests/www_stub.py` and QEMU suite `www` (`--suites www` in `tests/qemu_smoke.py`) on `x86_64` and `aarch64`;
  - Bilingual guides `docs/communications/www.md` and `docs/communications/www_RU.md`.

## Acceptance criteria

- [x] `www` builds cleanly in `./02_build.sh` (`x86_64`) and `ARCH=aarch64 ./02_build.sh` (`aarch64`), leaving the working tree clean.
- [x] `tests/www_host.rs` passes HTML layout, table, form, RFC 3986 URL resolution, RFC 6265 cookie jar, redirect origin check, and `BrowserView` TUI grid tests.
- [x] QEMU suite `www` passes on `x86_64` and `aarch64` against `tests/www_stub.py`: plain HTTP refused until asked, ungranted host refused (`MC-11.6`), untrusted TLS certificate refused, `--dump --links` layout + gzip + 302 redirect + 404 + GET/POST forms + cross-origin credential stripping, cookies kept/sent only after allowed, `-o` file save verified by SHA-256, zero automatic subresource canary requests, and interactive full-screen TUI driven through keys in `wm` and read back from the screen.
- [ ] `www` suite registered in `ci_local.sh` / `ci.yml` by `KRN`, HTML tokenizer moved into `parse` (`issues/requests-NET.md`), html5lib conformance count recorded, and real-site runs recorded ([255](255-text-web-browser.md), `MC-12.1`).

## Progress (2026-12-12)

- Extended `libmind/src/html.rs` and implemented `www/` (`www/src/{cli,cookie,view,main}.rs`, `www/Cargo.toml`, `www/Cargo.lock`, `www/.cargo/config.toml`, `www/linker.ld`), `tests/www_host.rs`, `tests/www_stub.py`, `docs/communications/www.md`, and `docs/communications/www_RU.md`, registering `"www:www:www.elf"` in `02_build.sh`.
- Verified `tests/www_host.rs` (6/6 host unit & TUI grid tests) and QEMU `--suites www` on both `x86_64` and `aarch64`.
- **Remaining:** `KRN` CI gate group registration, `NET` `parse.wit` HTML helper (`requests-NET.md`), html5lib test corpus run, and real-site runs (`MC-12.1`).

## Related

[255](255-text-web-browser.md), [256](256-graphical-web-browser-current-standards-only.md), [261-COM-0004](../issues-done/261-COM-0004-libmind-mail-and-mime.done), [000-KRN-0170](../issues-done/000-KRN-0170-a-programs-own-data-directory.done), [000-NET-0046](000-NET-0046-public-root-certificates.md), [000-NET-0049](../issues-done/000-NET-0049-a-grant-to-browse-the-web.done), [109-NET-0010](../issues-done/109-NET-0010-a-parser-per-session.done), [100003-APP-0163](../issues-done/100003-APP-0163-improves-own-window-in-wm.done).
