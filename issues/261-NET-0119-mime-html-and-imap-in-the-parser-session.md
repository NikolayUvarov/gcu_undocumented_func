# 261-NET-0119 — MIME, HTML reduction and IMAP responses in the parser session (`parse.wit`'s next minor version)

**Type:** `parse`, IDL · **Owner:** `NET` · **Priority:** P2 · **Status:** in progress (2026-12-19: HTML parser-session slice and `www` migration done; `mail`'s MIME and IMAP slices remain) · **Blocked by:** — · **Roadmap:** [261](261-mail-client.md), [255](../issues-done/255-text-web-browser.done) · **Constitution:** MC-11.3, MC-11.11, MC-12.4

**Asked by:** COM, 2026-12-12, for 261-COM-0005 and 255 · **Recorded:** 2026-12-12, numbered by the kernel session from `issues/requests-NET.md`

## Problem

- `mail` parses untrusted MIME, HTML and IMAP responses in its own process, through `libmind::mime`, `html` and `mail`.
- `www` parses untrusted HTML the same way.
- `tgtxt` and `msg` already parse their untrusted input in a `parse` session that holds no authority (MC-11.11).

## Plan

1. **New calls in `parse.wit`'s next minor version,** each bounded in input and output:
   - a MIME structure with its decoded parts;
   - HTML reduced to text and links;
   - one IMAP response parsed.

   `parse/` implements them over the existing `libmind` code.
2. **The clients move to the session.** `mail` and `www` call the session and no longer parse in their own process. That change is COM's, in its own tasks.
3. **Fuzzing.** The fuzz targets for the new calls go to ASR's fuzzing, as `parse`'s existing calls do.

## Acceptance criteria

- [x] `mind_idl.py --check` passes, and the generated files are committed (`parse.wit` 5.2.0 HTML & `http-response-extra` calls).
- [ ] Host tests cover each call's bounds and a malformed input, and the `parse` suite in QEMU passes (HTML and `http-response-extra` done; MIME and IMAP calls remain).

## Progress (2026-12-19)

- **HTML parser-session slice and `www` migration — done** (`COM` at the maintainer's 2026-12-19 instruction for [255](../issues-done/255-text-web-browser.done) / [255-COM-0008](../issues-done/255-COM-0008-www-text-browser.done)):
  - Bumped `idl/parse.wit` to `5.2.0` (`MC-12.4`), adding `http-response-extra` (32 KiB HTTP response head + `Content-Type` charset + `Set-Cookie` lines), stateless `html`/`html-attrs`/`html-piece`, and `--session`-only streaming `html-load`/`html-session`/`html-session-attrs`/`html-session-piece`; regenerated `libmind/src/idl/parse.rs` and added wire fuzzing in `tests/idl_fuzz_host.rs`.
  - Implemented zero-`alloc` streaming WHATWG HTML5 tokenizer + tree builder (`libmind/src/{html_whatwg,html_entities}.rs`) inside `parse/src/main.rs` (`NOLOAD` `.bss` arena) and `mind::parse::Session::{head_with_extras, parse_html}` (`libmind/src/parse.rs`).
  - Migrated `www/` so 100% of HTTP response heads and HTML documents are parsed inside its isolated `parse --session` helper (`STAT CAPS=1`, `MC-11.11`); verified in `tests/www_host.rs` (1,892 `html5lib-tests` cases), QEMU `download` (`parse` checks), and QEMU `www` (`x86_64` and `aarch64`).
  - **Remaining in this issue:** MIME structure/part calls and IMAP response calls in `parse.wit`, plus `mail/` migration.

## Related

- 253-COM-0007, 950-COM-0003: the clients already in the session.
