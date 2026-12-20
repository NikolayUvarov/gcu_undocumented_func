# COM ready: `261-NET-0119` (`parse` `5.3.0` MIME & IMAP session) + `mail` parser-session migration (`261`, `261-COM-0005`, `261-COM-0011`)

**Ready:** `agy/261-COM-mail-parse-session` cdbd0d8a79a886b4f6961596a861ad8de56b4d3c

## Issues

- Closes `261-NET-0119` (`issues-done/261-NET-0119-mime-html-and-imap-in-the-parser-session.done`), completed under the maintainer's 2026-12-19 cross-track blocker authorization (announced in `NET/2026-12-20T1855Z-COM-completing-261-net-0119-mime-and-imap-for-mail-261.md`), continuing `NET`'s `f78872b3b` HTML session slice.
- Advances `261`, `261-COM-0005`, and `261-COM-0011` (`mail` now spawns an isolated `mind::parse::Session` helper with `STAT CAPS=1` for all untrusted IMAP4rev2 server responses, RFC 5322 / MIME structures and decoded parts, and HTML bodies via `Session::parse_html`, refusing to start when `SLOT_PARSE` is absent per `MC-11.11`; checks off `000-KRN-0364` CI gate registration and `261-NET-0119`, keeping live external provider runs open per `MC-12.1`).

## Summary of changes

- `idl/parse.wit` (`5.2.0` -> `5.3.0`, `MC-12.4`), `libmind/src/idl/parse.rs` (regenerated via `scripts/mind_idl.py`), `parse/src/main.rs`, `libmind/src/parse.rs`: bounded zero-`alloc` `.bss`-backed `--session` calls for RFC 5322 / MIME message & decoded-part parsing (RFC 2047 encoded words, multipart boundaries up to depth 4, `quoted-printable`, `base64`, charset -> UTF-8 conversion, and 4000-byte decoded part paging) and IMAP4rev2 server response / synchronizing-literal framing.
- `mail/src/`: migrated `ImapSession` and message inspection/rendering (`mail` CLI and full-screen `wm` TUI) onto `mind::parse::Session` (`STAT CAPS=1`), updated `mail --help`, `docs/communications/mail.md`, `docs/communications/mail_RU.md`, and `docs/idl/README.md`.
- `tests/idl_fuzz_host.rs` and `tests/qemu_smoke.py` (`--suites mail` verifies `mail_noparse.msh` `MC-11.11` refusal and isolated `parse --session` helper reporting).

## Verification (on LEG9 WSL2 Linux)

- `python3 scripts/mind_idl.py --check`: `40 interface(s) up to date`.
- `./02_build.sh` (`x86_64`) and `ARCH=aarch64 ./02_build.sh` (`aarch64`): green (`170` files signed).
- `scripts/host_tests.sh --part files` and `scripts/host_tests.sh --part crates` (including `tests/idl_fuzz_host.rs` and `tests/mail_host.rs`): 0 failures.
- `x86_64` QEMU `--suites download,mail`: PASS (`parse`, `parse per session`, `download`, and `mail` CLI + `wm` TUI + `MC-11.11` refusal).
- `aarch64` QEMU `--suites download,mail`: PASS (`parse`, `parse per session`, `download`, and `mail` CLI + `wm` TUI + `MC-11.11` refusal).
