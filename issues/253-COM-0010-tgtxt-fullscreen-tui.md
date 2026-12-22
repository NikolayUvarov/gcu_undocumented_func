# 253-COM-0010 — Full-screen `mind::tui` client for `tgtxt` (`tgtxt` with no subcommand, shared `ChatScreen`)

**Type:** program TUI (MIND Core, `no_std`) · **Owner:** communication clients track (`COM`) · **Priority:** P2 · **Status:** in progress (2026-12-20) · **Blocked by:** live maintainer bot exchange ([253](253-telegram-and-whatsapp-text-client.md), MC-12.1) · **Main task:** [253](253-telegram-and-whatsapp-text-client.md), stage 1 TUI · **Roadmap:** track G (user services), track D (session parsers) · **Constitution:** MC-3.1, MC-10.3, MC-11.5, MC-11.6, MC-11.9, MC-11.11, MC-12.1, MC-12.3

## Problem

Stage 1 of [253](253-telegram-and-whatsapp-text-client.md) (`253-COM-0007`) delivered the console command-line Telegram Bot API client `tgtxt`, while [253](253-telegram-and-whatsapp-text-client.md) §0 and [950](950-our-own-micro-messenger.md) §3 require a full-screen `mind::tui` mode sharing the exact same widgets and layout code with `msg`: a selectable chat list with unread counts, a newest-at-bottom message pane showing authors, `HH:MM` UTC times, reply and edit markers, media placeholders (`[photo WxH, KB]`, `[voice M:SS]`, `[file name]`), numbered inline-keyboard buttons with callback activation, `/` search, `<U+XXXX>` font fallback, `d` media download into granted VFS scope, and a multi-line compose bar (`Enter` sends, `Shift+Enter` inserts newline, `/send <path>` uploads a document).

## Plan

- **Shared `ChatScreen` (`msg/src/tui.rs`, compiled directly by both `msg` and `tgtxt`):**
  - Extend `ChatMessage` and `ChatScreen` with `(reply->#N)`, `(edited)`, `ChatMedia` placeholder tags, numbered `[1: Label]` `ChatButton` rows, `'1'..='9'` button activation, `'d'` media download prompt, and `/send <path> [caption]` document upload support.
- **`tgtxt/src/cli.rs` and `tgtxt/src/main.rs`:**
  - `tgtxt` (or `tgtxt --account <name>`) with no subcommand parses to `Command::Tui`;
  - Add `REQUEST_WINDOW`, keeping `SLOT_WINDOW` only for `Command::Tui` (and exiting cleanly on `STATE_HIDDEN` when no `wm` runs) while dropping `SLOT_WINDOW` immediately on all CLI subcommands;
  - Persist bounded per-chat message history (`<= 15 KiB`, last 48 messages, updating edited messages in place) and `update_offset` in `SLOT_OWN`, polling `getUpdates` (`timeout=0`) every 1.5 s while idle, and wiping the bot token in memory on exit (`MC-10.3`, `MC-11.9`).
- **Host tests, QEMU suite and guides:**
  - Extend `tests/telegram_host.rs` for `Command::Tui`, per-chat history persistence, and shared `ChatScreen` rendering/actions;
  - Add `answerCallbackQuery` to `tests/telegram_bot_stub.py` and extend `tgtxt_check` (`--suites tgtxt` in `tests/qemu_smoke.py`) on `x86_64` and `aarch64` to drive full-screen `tgtxt` in `wm` via keys and read the rendered screen back via `screen_text(vm)`;
  - Update `docs/communications/tgtxt.md` and `docs/communications/tgtxt_RU.md`.

## Acceptance criteria

- [x] `tgtxt` and `msg` build cleanly in `./02_build.sh` (`x86_64`) and `ARCH=aarch64 ./02_build.sh` (`aarch64`) sharing `msg/src/tui.rs` with zero warnings.
- [x] `tests/telegram_host.rs` passes `ChatScreen` media, inline button, download prompt, `/send`, and history persistence tests.
- [x] QEMU suite `tgtxt` passes on `x86_64` and `aarch64`, driving full-screen `tgtxt` in `wm` via keys (`1` inline callback button, `d` media download verified by SHA-256, `Shift+Enter` multi-line compose, `/send` document upload, `/` search, unread badges, and `0` token leaks).
- [x] `tgtxt` suite registered in `ci_local.sh` / `ci.yml` by `KRN` ([000-KRN-0364](../issues-done/000-KRN-0364-the-communication-clients-in-the-gate.done)).
- [ ] Tested against `api.telegram.org` with a live maintainer bot ([253](253-telegram-and-whatsapp-text-client.md), `MC-12.1`).

## Progress (2026-12-12)

- Extended `msg/src/tui.rs` and wired `#[path = "../../msg/src/tui.rs"] mod ui;` + `REQUEST_WINDOW` (dropped on all non-TUI invocations) + bounded per-chat history persistence into `tgtxt/src/{cli,main}.rs` and `libmind/src/telegram.rs`.
- Extended `tests/telegram_host.rs` (6/6 passing), `tests/telegram_bot_stub.py` (`answerCallbackQuery`), `docs/communications/tgtxt{,_RU}.md`, and `tgtxt_check` in `tests/qemu_smoke.py` (verified on both `x86_64` and `aarch64`).
- **Remaining:** named live bot exchange (`MC-12.1`; CI gate group registration landed in [000-KRN-0364](../issues-done/000-KRN-0364-the-communication-clients-in-the-gate.done)).

## Related

[253](253-telegram-and-whatsapp-text-client.md), [253-COM-0006](../issues-done/253-COM-0006-telegram-bot-api-module.done), [253-COM-0007](253-COM-0007-tgtxt-console-client.md), [950-COM-0009](950-COM-0009-msg-fullscreen-tui.md).
