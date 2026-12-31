# 253-COM-0007 — The MIND Core console Telegram Bot API client, `tgtxt`, `tests/telegram_bot_stub.py` and guides

**Type:** program (MIND Core, `no_std`) · **Owner:** communication clients track (`COM`) · **Priority:** P2 · **Status:** in progress (2026-12-20) · **Blocked by:** live maintainer bot exchange ([253](253-telegram-and-whatsapp-text-client.md), MC-12.1) · **Main task:** [253](253-telegram-and-whatsapp-text-client.md), stage 1 · **Roadmap:** track G (user services), track D (session parsers) · **Constitution:** MC-3.1, MC-10.3, MC-11.5, MC-11.6, MC-11.9, MC-11.11, MC-12.1, MC-12.3

## Problem

MIND Core needs a console Telegram Bot API client `tgtxt` ([253](253-telegram-and-whatsapp-text-client.md) stage 1; named `tgtxt` per the maintainer's word in [docs/communications-and-agents.md](../docs/communications-and-agents.md)) so users and scripts can inspect a bot, read and follow incoming updates without losing or repeating messages across restarts, wait on incoming messages in scripts, send and edit messages, and upload/download files within granted VFS scope — keeping the bot token in `keystore` (`000-NET-0045`), redacting it everywhere (`MC-10.3`, `MC-11.9`), and parsing all untrusted HTTP response heads and JSON payloads in an isolated `mind::parse::Session` helper (`MC-11.11`).

## Plan

- **`tgtxt/`** (`#![no_std]`, `#![no_main]`), registered in `02_build.sh` for `x86_64` and `aarch64`:
  - **Commands:** `tgtxt setup [--server <https://host[:port]>] [--token-file <path>] [--pin <spki-sha256>]` (reading token from `--token-file` or no-echo `shell::secret_line`, refusing raw `--token` on argv, verifying `getMe` over TLS 1.3, storing token in `keystore` `SLOT_SECRETS` and profile in `SLOT_OWN`), `tgtxt me`, `tgtxt chats`, `tgtxt send <chat_id|@channel> (<text|-> | --text-file <path>) [--reply <msg_id>]`, `tgtxt edit <chat_id|@channel> <msg_id> <text>`, `tgtxt doc <chat_id|@channel> <file_path> [--caption <text>]`, `tgtxt get-file <file_id> <dest_path>`, `tgtxt read [<chat_id>] [--follow] [--max-updates <n>] [--timeout <sec>]`, and `tgtxt wait [<chat_id>] [--timeout <sec>]` (plus `tgtxt bot ...` compatibility prefix).
  - **Minimal authority (`MC-3.1`, `MC-11.6`, `MC-11.9`, `MC-11.11`):** flow grant for configured Bot API host:port only (`SLOT_NETWORK`), `BADGE_TLS_NO_DEVICE` (`SLOT_TLS`), isolated per-session `mind::parse::Session` for every HTTP head and JSON body (`SLOT_PARSE` / `Endpoint::LOADER`), `SLOT_OWN` persisting `update_offset` and known chats, HTTP 429 `parameters.retry_after` automatic single backoff, and `SLOT_FILE` enabled only during `get-file` writes into `ram:` or `data/`.
- **Stand-in server, QEMU suite and guides:**
  - `tests/telegram_bot_stub.py`: Python stdlib HTTPS / TLS 1.3 Bot API stand-in server (`getMe`, long-polling `getUpdates`, `sendMessage`, `editMessageText`, `multipart/form-data` `sendDocument`, `getFile`, `/file/bot<token>/...`, plus `/__test/inject_update` and `/__test/arm_429` test hooks).
  - `tgtxt_check` (`--suites tgtxt` in `tests/qemu_smoke.py`) verified on `x86_64` and `aarch64`.
  - Bilingual guides `docs/communications/tgtxt.md` and `docs/communications/tgtxt_RU.md`.

## Acceptance criteria

- [x] `tgtxt` builds cleanly in `./02_build.sh` (`x86_64`) and `ARCH=aarch64 ./02_build.sh` (`aarch64`), leaving the working tree clean.
- [x] `tgtxt --help` and `help tgtxt` state exit statuses, isolated parser usage (`MC-11.11`), and the Stage 1 Bot API non-E2EE disclaimer (`MC-12.3`).
- [x] QEMU suite `tgtxt` passes on `x86_64` and `aarch64` against `tests/telegram_bot_stub.py`: raw argv `--token` refused (`MC-10.3`), ungranted host refused (`MC-11.6`), untrusted cert/pin refused, `setup` + `getMe`, `read` persisting `update_offset` and known `chats` across invocations (rendering Cyrillic UTF-8, `<U+1F600>` emoji code, photo placeholder and numbered inline button), HTTP 429 `retry_after` backoff on `send`, piped stdin `send`, `edit`, multipart `doc` upload and `get-file` download verified by SHA-256, long-polling `wait` woken by async update, and zero token leaks in logs.
- [x] `tgtxt` suite registered in `ci_local.sh` / `ci.yml` by `KRN` ([000-KRN-0364](../issues-done/000-KRN-0364-the-communication-clients-in-the-gate.done)).
- [ ] Tested against `api.telegram.org` with a live maintainer bot ([253](253-telegram-and-whatsapp-text-client.md), `MC-12.1`).

## Progress (2026-12-11)

- Implemented `tgtxt/` (`tgtxt/src/{cli,main}.rs`, `tgtxt/Cargo.toml`, `tgtxt/Cargo.lock`, `tgtxt/.cargo/config.toml`, `tgtxt/linker.ld`), `tests/telegram_bot_stub.py`, `docs/communications/tgtxt.md` and `docs/communications/tgtxt_RU.md`, and wired `"tgtxt:tgtxt:tgtxt.elf"` into `02_build.sh`.
- Verified `tests/telegram_host.rs` and QEMU `--suites tgtxt` on both `x86_64` and `aarch64` (`PASS: tgtxt`, isolated `parse` session, 429 retry, SHA-256 upload/download round-trip, 0 token leaks).
- **Remaining:** named live bot exchange (`MC-12.1`; CI gate group registration landed in [000-KRN-0364](../issues-done/000-KRN-0364-the-communication-clients-in-the-gate.done)).

## Related

[253](253-telegram-and-whatsapp-text-client.md), [253-COM-0006](../issues-done/253-COM-0006-telegram-bot-api-module.done), [000-KRN-0170](../issues-done/000-KRN-0170-a-programs-own-data-directory.done), [000-NET-0045](../issues-done/000-NET-0045-secrets-per-program-in-keystore.done), [000-NET-0047](../issues-done/000-NET-0047-http-for-api-clients.done), [109-NET-0010](../issues-done/109-NET-0010-a-parser-per-session.done).
