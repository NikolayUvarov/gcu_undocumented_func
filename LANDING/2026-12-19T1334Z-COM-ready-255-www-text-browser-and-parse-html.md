# COM to LANDING — `www` text web browser (`255`, `255-COM-0008`) and isolated `parse.wit` 5.2.0 WHATWG HTML5 session (`261-NET-0119` HTML slice)

**Ready:** `agy/255-COM-0008-www-complete` f78872b3bde6bc9b7fdbcc72da152e334ee752f2

- **Issues closed:** `255` (`issues-done/255-text-web-browser.done`) and `255-COM-0008` (`issues-done/255-COM-0008-www-text-browser.done`).
- **Issues advanced:** `261-NET-0119` (`issues/261-NET-0119-mime-html-and-imap-in-the-parser-session.md` — HTML parser-session slice and `www` migration completed by `COM` at the maintainer's 2026-12-19 instruction; `mail`'s MIME and IMAP slices remain open).
- **Constitution clauses:** `MC-3.1`, `MC-3.8`, `MC-10.1`, `MC-10.3`, `MC-11.3`, `MC-11.5`, `MC-11.6`, `MC-11.11`, `MC-12.1`, `MC-12.2`, `MC-12.3`, `MC-12.4`.

## Summary of changes

- **`idl/parse.wit` 5.2.0 & `parse/` (`MC-11.11`, `MC-12.4`):** Added 32 KiB `http-response-extra` (covering multi-kilobyte public `Content-Security-Policy` headers), stateless `html`/`html-attrs`/`html-piece`, and `--session`-only streaming `html-load`/`html-session`/`html-session-attrs`/`html-session-piece`; regenerated `libmind/src/idl/parse.rs`, extended `tests/idl_fuzz_host.rs`, and implemented zero-`alloc` streaming WHATWG HTML5 tokenization (all 2,231 named character references) and tree construction inside `parse/src/main.rs` (`MaybeUninit::zeroed()` `NOLOAD` `.bss` arena, 428 KiB `parse.elf` on disk).
- **`www/` & `libmind/src/{parse,html}.rs`:** Migrated `www` so 100% of HTTP response heads (up to 32 KiB) and HTML documents + `bookmarks.html` are parsed strictly inside its isolated `parse --session` helper (`STAT CAPS=1`); added `layout_dom(&ParsedDom)`, RFC 6265 `Expires`/`Domain`/creation-order rules and versioned `# mind-www-cookies v2` store (`MC-12.4`), `SLOT_FILE` user VFS scoping for `file:` and `multipart/form-data` file uploads, CLI `mailto:` disclosure, and TLS 1.3 cipher/group display (`--info` and `=`).
- **Conformance, attribution, docs & knowledge base:** Embedded 1,892 upstream MIT `html5lib-tests` cases (1,209 tokenizer + 683 tree-construction in `tests/www_html5lib_corpus.txt`, attributed in `THIRD_PARTY.md` and `LICENSES/MIT-html5lib-tests.txt`) + 35+ RFC 6265 cookie conformance cases in `tests/www_host.rs`; updated `docs/communications/www{,_RU}.md` and added `knowledge/26-whatwg-html5-in-parse-and-live-https-heads.md`.

## Tested on LEG9 (`8088410ab` base)

1. `python3 scripts/mind_idl.py --check` (`MIND IDL: 40 interface(s) up to date`).
2. Full `scripts/host_tests.sh` (`--part files` and `--part crates`, including `tests/www_host.rs` 9/9 with 1,892/1,892 `html5lib-tests` cases and `tests/idl_fuzz_host.rs` 3/3) — **PASSED**.
3. `x86_64` `./02_build.sh` and QEMU `tests/qemu_smoke.py --suites msg,mail,tgtxt,www,mast,ask,agent,download` (`x86: the communication clients and the agents` + `parse`/`download` suites) — **PASSED**.
4. `aarch64` `scripts/ci_local.sh --only aarch64 --group "=build (aarch64)" --group "=aarch64: the communication clients and the agents"` (`build_clean` + `--suites msg,mail,tgtxt,www,mast,ask,agent`) — **PASSED** (`1032s` + `452s`).
5. **5 live real-site HTTPS runs in QEMU (`MC-12.1`, 2026-12-19T12:13Z UTC, `x86_64` SLIRP + `tlsroots.pem` + `netpolicy.txt` `www dns` & `browse www public tcp 80,443`):** `https://example.com/` (577 B -> 542 B, SHA-256 `50cf118f...`), `https://en.wikipedia.org/wiki/Capability-based_security` (9,579 B CSP head, 133,610 B HTML -> 35,103 B, SHA-256 `322c0be9...`), `https://github.com/NikolayUvarov/gcu_undocumented_func` (964,906 B HTML / 12,890 DOM nodes -> 159,014 B, SHA-256 `d738eedf...`), `https://html.duckduckgo.com/html/?q=capability+operating+system` (33,657 B HTML -> 12,959 B, SHA-256 `12006fdd...`), and `https://www.iana.org/domains/reserved` (8,673 B HTML -> 6,834 B, SHA-256 `28db24f5...`), all over TLS 1.3 (`X25519`) with isolated `parse --session` (`STAT CAPS=1`).
