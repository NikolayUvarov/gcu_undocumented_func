# 261-COM-0005 — The MIND Core console mail client, `mail`, `tests/mail_stub.py` and guides

**Type:** program (MIND Core, `no_std`) · **Owner:** communication clients track (`COM`) · **Priority:** P2 · **Status:** in progress (2026-12-20: CI gate group registered in `000-KRN-0364` and isolated `parse --session` IMAP/MIME/HTML migration completed in `261-NET-0119`; real-provider run remains) · **Blocked by:** real-provider run ([261](261-mail-client.md), MC-12.1) · **Main task:** [261](261-mail-client.md), stage 4 (console utility) · **Roadmap:** track G (user services), track D (Babel) · **Constitution:** MC-3.1, MC-6.6, MC-10.3, MC-11.5, MC-11.6, MC-11.9, MC-11.11, MC-12.1, MC-12.3

## Problem

MIND Core needs a console electronic mail client `mail` ([261](261-mail-client.md), [docs/communications-and-agents.md](../docs/communications-and-agents.md) stage 1) so users and scripts can read and send mail over implicit TLS 1.3 (IMAP4rev2 on port 993 and RFC 6409 message submission on port 465) with credentials kept in `keystore` (`000-NET-0045`), never passed on argv (`MC-10.3`, `MC-11.9`), flow grants naming only the configured mail servers (`MC-11.6`), safe HTML-to-plain-text reduction that never fetches remote images and prints real link destinations beside visible text (`MC-11.5`), and explicit Stage 1 scope disclaimers (`MC-12.3`).

## Plan

- **`mail/`** (`#![no_std]`, `#![no_main]`), registered in `02_build.sh` for `x86_64` and `aarch64`:
  - **Commands:** `mail setup` (storing password or OAuth2 token in `keystore` from `--password-file` / `--token-file` or no-echo `shell::secret_line`, refusing raw `--password`/`--token` on argv, verifying IMAP login over implicit TLS, saving non-secret profile in `SLOT_OWN`), `mail folders`, `mail check`, `mail list [--limit <n>] [--search <text>]`, `mail read <uid> [--peek] [--save-attachments <dir>]`, `mail move <uid> <dest>`, `mail flag <uid> <seen|unseen|flagged|unflagged>`, and `mail send` (positional text, `-` piped stdin, or `--body-file`, optional `--attach`, client-generated `Message-ID` and UTC `Date` sent once per invocation `MC-6.6`, appended to `Sent` via IMAP `APPEND`).
  - **Minimal authority & memory hygiene:** `SLOT_NETWORK` flow grants only (`MC-11.6`), `BADGE_TLS_NO_DEVICE` (`SLOT_TLS`, verified against `tlsroots.pem` or `--imap-pin`/`--smtp-pin`), `SLOT_SECRETS` credentials wiped via `write_volatile` immediately after `AUTHENTICATE` before fetching or parsing untrusted mailbox/MIME bytes, `SLOT_OWN` bounded 16 KiB envelope/message cache, and `SLOT_FILE` enabled only during `--save-attachments` into `ram:` or `data/`.
- **Stand-in server, QEMU suite and guides:**
  - `tests/mail_stub.py`: Python stdlib implicit-TLS 1.3 IMAP4rev2 + RFC 6409 submission server (`PLAIN`, `XOAUTH2`, `OAUTHBEARER`, `LIST`, `STATUS`, `SELECT`/`EXAMINE`, `UID SEARCH`, `UID FETCH`, `UID STORE`, `UID MOVE`, `APPEND`, `DATA` dot-unstuffing, plus a remote-image canary TCP trap).
  - `mail_check` (`--suites mail` in `tests/qemu_smoke.py`) verified on `x86_64` and `aarch64`.
  - Bilingual guides `docs/communications/mail.md` and `docs/communications/mail_RU.md` stating Stage 1 guarantees and non-guarantees plainly (`MC-12.3`).

## Acceptance criteria

- [x] `mail` builds cleanly in `./02_build.sh` (`x86_64`) and `ARCH=aarch64 ./02_build.sh` (`aarch64`), leaving the working tree clean.
- [x] `mail --help` and `help mail` document exit statuses, refuse raw argv secrets (`MC-10.3`), and state Stage 1 non-OpenPGP and isolated `parse --session` parser boundaries honestly (`MC-11.11`, `MC-12.3`).
- [x] QEMU suite `mail` passes on `x86_64` and `aarch64` against `tests/mail_stub.py`: SASL `PLAIN` (`tlsroots.pem`) and `XOAUTH2` (SPKI pin) logins, `folders`, `check`, `list`, `search`, `flag`, `move`, hostile HTML+attachment `read` (parsed out-of-process in `mail`'s isolated `parse --session` helper `MC-11.11`, real link URL shown, script/hidden stripped, attachment saved to `ram:` verified by SHA-256, zero remote-image canary hits even with canary port granted, `SLOT_PARSE` refusal verified), `send` with attachment and piped stdin found in `Sent` and delivered in sync to recipient `INBOX`, ungranted host refused (`MC-11.6`), untrusted cert/pin refused, and zero secret leaks in logs.
- [x] `mail` suite registered in `ci_local.sh` / `ci.yml` (`000-KRN-0364`) and IMAP/MIME/HTML helper methods added to `idl/parse.wit` `5.3.0` (`261-NET-0119`) with `mail` migrated to `mind::parse::Session` (`STAT CAPS=1`, `MC-11.11`).
- [ ] Tested against named real mail providers on a maintainer machine ([261](261-mail-client.md), `MC-12.1`).

## Progress (2026-12-20)

- Implemented `mail/` (`mail/src/{cli,main}.rs`, `mail/Cargo.toml`, `mail/Cargo.lock`, `mail/.cargo/config.toml`, `mail/linker.ld`), `tests/mail_stub.py`, `docs/communications/mail.md` and `docs/communications/mail_RU.md`, and wired `"mail:mail:mail.elf"` into `02_build.sh`.
- `000-KRN-0364` registered `mail` in both `x86` and `aarch64` CI gate groups (`scripts/ci_local.sh`, `.github/workflows/ci.yml`).
- Completed [261-NET-0119](../issues-done/261-NET-0119-mime-html-and-imap-in-the-parser-session.done) (`idl/parse.wit` `5.3.0`, zero-`alloc` `.bss`-backed `MailSessionState` in `parse/`) and migrated `mail/` so 100% of untrusted IMAP4rev2 server responses, MIME structures/decoded parts, and HTML bodies run inside `mail`'s isolated `parse --session` helper (`STAT CAPS=1`, `MC-11.11`), verified in `tests/mail_host.rs` and QEMU `--suites download,mail` on both `x86_64` and `aarch64`.
- **Remaining:** named real-provider run on a maintainer machine (`MC-12.1`).

## Related

[261](261-mail-client.md), [261-COM-0004](../issues-done/261-COM-0004-mail-and-mime-protocol-modules.done), [000-KRN-0170](../issues-done/000-KRN-0170-a-programs-own-data-directory.done), [000-NET-0045](../issues-done/000-NET-0045-secrets-per-program-in-keystore.done).
