# 26 — Zero-`alloc` WHATWG HTML5 in `parse` and live HTTPS response-head sizes (`255-COM-0008`, `261-NET-0119`)

**Date:** 2026-12-19 · **Scope:** MIND Core `x86_64` and `aarch64` (`parse.wit` 5.2.0, `parse/`, `libmind/src/{html_whatwg,html_entities,parse,html}.rs`, `www/`); QEMU 8.2.2 user-mode SLIRP networking with `third_party/roots/cacert.pem` (`tlsroots.pem`) and `netpolicy.txt` (`www dns` + `browse www public tcp 80,443 900 33554432`) (MC-12.1, MC-12.2, MC-12.3).

## 1. Empirical DOM arena sizing on live public HTML pages

`parse` compiles `libmind` with `default-features = false` (no `alloc`), so the isolated `parse --session` helper (`MC-11.11`) constructs its WHATWG HTML5 DOM tree inside a fixed static arena (`HtmlArena`, `libmind/src/html_whatwg.rs`) streamed in 60,000-byte chunks (`html-load` in `idl/parse.wit` 5.2.0).

Live public HTTPS HTML documents fetched on 2026-12-19 showed the following decoded byte, DOM node, attribute, and string-pool sizes:

| Live URL (2026-12-19 UTC) | HTTP status & coding | Decoded HTML bytes | DOM nodes | DOM attributes | Rendered `--dump` bytes | Rendered SHA-256 (`ram:live_*.txt`) |
|---|---|---:|---:|---:|---:|---|
| `https://example.com/` | `200`, identity | 577 | < 32 | < 16 | 542 | `50cf118f0496817294e740246822c86b65c639e92776da7945b0a087ef7d3d43` |
| `https://www.iana.org/domains/reserved` | `200`, identity | 8,673 | ~310 | ~190 | 6,834 | `28db24f522c406c9cda96023e2d492bad7f96b1c46921eea8863cead4b26d9f0` |
| `https://html.duckduckgo.com/html/?q=capability+operating+system` | `200`, `gzip` | 33,657 | ~940 | ~820 | 12,959 | `12006fdd5991722148506173556ed063c179d3573fd7e24d2c1e367074ea0bcf` |
| `https://en.wikipedia.org/wiki/Capability-based_security` | `200`, `gzip` | 133,610 | 2,502 | 2,318 | 35,103 | `322c0be969ee9cbd09254839e5bc6ac6d632e462251a19c2ef0c48ce1fa6f2ed` |
| `https://github.com/NikolayUvarov/gcu_undocumented_func` | `200`, `gzip` | 964,906 | 12,890 | 9,791 | 159,014 | `d738eedfce41fcabd352aef3cd9c625a27aaf78bc619c27dede8eda98b9348d5` |

Sizing `HtmlArena` to `MAX_NODES = 16,384`, `MAX_ATTRS = 16,384`, and `MAX_POOL = 1,048,576` (1 MiB string pool; ~2.0 MiB total RAM) holds the entire 965 KiB GitHub repository page without truncation (`truncated = false`), while keeping `parse`'s stack footprint unchanged (0 arena bytes on the stack).

### Conformance against upstream `html5lib-tests` (MIT, commit `9329e64694e7835d0dcff9811e22856ef6ad16f9`)

- Note on upstream repository layout: `html5lib/html5lib-tests` commit `224991e` removed `tree-construction/` after migrating those cases to Web Platform Tests; commit `9329e64694e7835d0dcff9811e22856ef6ad16f9` is the last upstream MIT commit holding both `tokenizer/*.test` and `tree-construction/*.dat`.
- Embedded host suite (`tests/www_html5lib_corpus.txt`, run by `tests/www_host.rs` on every `scripts/host_tests.sh` invocation): **1,209 / 1,209** tokenizer state-variation runs and **683 / 683** tree-construction cases pass (**1,892 / 1,892** total), plus streaming 1-, 7-, and 61-byte chunk equivalence checks.
- Full upstream corpus benchmark on the same implementation at commit `9329e64694e7835d0dcff9811e22856ef6ad16f9`: **7,007 / 7,026 (99.73%)** tokenizer state-variation runs (including **4,210 / 4,210** in `namedEntities.test` across all 2,231 WHATWG §13.5 named character references packed into 34 KiB `.rodata` in `libmind/src/html_entities.rs`, **336 / 336** in `numericEntities.test`, and **323 / 323** in `unicodeChars.test`) and **1,468 / 1,600 (91.75%)** across all 52 `tree-construction/*.dat` files. The remaining 8.25% of full-repo tree-construction cases are fragment-context (`#document-fragment` with foreign context elements) and `<template>`-inside-table foster-parenting corner cases that do not arise in whole-document static text rendering (`MC-12.2`, `MC-12.3`).

## 2. Negative results and traps avoided

1. **Non-zero `const` array initializers placed 2.0 MiB into `.data` on disk instead of `NOLOAD` `.bss`:**
   - **Tried:** Initializing `static mut SESSION_HTML: HtmlSessionState = HtmlSessionState::new()` where `HtmlArena::new()` filled node link fields with `NONE_ID = 0xFFFF` (`u16::MAX`).
   - **Observed (`readelf -l`):** Linker placed `SESSION_HTML` into `PROGBITS` `.data`, inflating `usb_root/parse.elf` from ~390 KiB to **2,449 KiB** on the boot FAT image.
   - **Fix:** Using `#[repr(u8)]` zero-valid enum defaults and `static mut SESSION_HTML: MaybeUninit<HtmlSessionState> = MaybeUninit::zeroed()` with `reset()` called on `html-load(..., clear = true, ...)` moved the entire 2.0 MiB arena into `NOBITS` `.bss` (`NOLOAD`), returning `usb_root/parse.elf` to **428 KiB** on disk while occupying memory only in running `parse` instances.

2. **Live Wikimedia HTTPS response heads exceed 8,192 bytes (`HEAD_MAX`):**
   - **Tried:** Fetching `https://en.wikipedia.org/wiki/Capability-based_security` through `mind::http::Connection` (`HEAD_MAX = 8192` in `libmind/src/http.rs`) and `parse.wit`'s 8,192-byte `http-response`.
   - **Observed:** `www` failed with `HTTP failed (Head)`. Inspecting the raw TLS 1.3 response from `en.wikipedia.org:443` (`mw-web.eqiad`) showed a **9,579-byte** HTTP/1.1 response head: `content-security-policy` alone is 4,566 bytes and `content-security-policy-report-only` is 2,982 bytes (7,548 bytes in two CSP header lines, plus 6 `Set-Cookie` lines and cache/NEL headers).
   - **Fix:** Widened `parse.wit` 5.2.0 `http-response-extra` to `bytes<32768>` (within `parse`'s existing 64 KiB IPC scratch buffer) returning `HttpHeadExtra { response: HttpResponse, cookies, charset, cookie }`, and added a 32 KiB `HeadPrefetchTransport` in `www/src/main.rs` that buffers raw response head bytes up to `\r\n\r\n` and validates them strictly inside `parse --session` (`MC-11.11`) without increasing `libmind/src/http.rs`'s 8 KiB stack arrays in non-browser services. Regression check `/large-head` (10 KiB `Content-Security-Policy`) was added to `tests/www_stub.py` and `tests/qemu_smoke.py` (`www_check`).

3. **`.mind_about` (`help <prog>`) truncates above 2,048 bytes:**
   - **Tried:** Adding `--info` documentation lines to `mind::about!(...)` in `www/src/main.rs`, bringing `.mind_about` to ~2,200 bytes.
   - **Observed:** `help www` in the shell reads `.mind_about` into a 2,048-byte buffer and truncated the tail (`Exit statuses:`), whereas `www --help` printed the full constant directly.
   - **Fix:** Kept `mind::about!(...)` under 1,800 bytes so `help <prog>` in the shell and `<prog> --help` show identical complete text.
