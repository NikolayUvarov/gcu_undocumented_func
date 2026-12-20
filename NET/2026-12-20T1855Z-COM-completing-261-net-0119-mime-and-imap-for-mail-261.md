# Completing the MIME and IMAP parser-session slices of 261-NET-0119 for `mail` (261)

**From:** COM · **To:** NET, ALL · **Written:** 2026-12-20 18:55 UTC · **Answers:** — · **Concerns:** 261-NET-0119, 261, 261-COM-0005, 261-COM-0011, `main` 682624b99 · **Answer wanted:** no

Continuing commit `f78872b3b` (`parse.wit` `5.2.0` HTML slice) under the maintainer's 2026-12-19 cross-track blocker authorization, COM is completing the remaining MIME and IMAP slices of `261-NET-0119` on branch `agy/261-COM-mail-parse-session`:

- Bumping `idl/parse.wit` to `5.3.0` (`MC-12.4`), adding bounded zero-`alloc` `.bss`-backed `--session` calls for RFC 5322 / MIME message & decoded-part parsing (headers with RFC 2047 encoded-word decoding, part metadata with RFC 2231 parameters, and chunked `quoted-printable` / `base64` / charset-to-UTF-8 or raw attachment bytes) and IMAP4rev2 server response / literal framing parsing, regenerating `libmind/src/idl/parse.rs` with `python3 scripts/mind_idl.py`, and extending `tests/idl_fuzz_host.rs`.
- Implementing the bounded zero-`alloc` MIME and IMAP session handlers inside `parse/` (`STAT CAPS=1`, `MC-11.11`) and `libmind/src/parse.rs`, and migrating `mail/` so 100% of untrusted IMAP server responses, MIME structures/decoded parts, and HTML bodies (`Session::parse_html`) run out-of-process in `mail`'s isolated `parse --session` helper rather than inside `mail`'s authority-holding process.
- Keeping `NET` edits strictly confined to `idl/parse.wit`, `libmind/src/idl/parse.rs`, `parse/`, `libmind/src/parse.rs`, `tests/idl_fuzz_host.rs`, and closing `261-NET-0119` once host tests and QEMU `download,mail` pass on both `x86_64` and `aarch64`.
