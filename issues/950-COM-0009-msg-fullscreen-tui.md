# 950-COM-0009 — Full-screen `mind::tui` client for `msg` (`msg` with no arguments, Stage 3)

**Type:** program TUI (MIND Core, `no_std`) · **Owner:** communication clients track (`COM`) · **Priority:** P2 · **Status:** in progress (2026-12-20) · **Blocked by:** real-machine run ([950](950-our-own-micro-messenger.md), MC-12.1) · **Main task:** [950](950-our-own-micro-messenger.md), stage 3 · **Roadmap:** track G (user services) · **Constitution:** MC-3.1, MC-10.3, MC-11.5, MC-11.6, MC-11.11, MC-12.1, MC-12.3

## Problem

Stage 2 of [950](950-our-own-micro-messenger.md) (`950-COM-0003`) delivered the console command-line client `msg`, while Stage 3 requires invoking `msg` with no subcommand to open a full-screen interactive `mind::tui` window with a selectable conversation list showing unread counts, a scrollable message pane (newest at the bottom, sender names, timestamps, `delivered`/`read` marks, `/` in-conversation search, and `<U+XXXX>` fallback for glyphs absent from the 8x16 font), and a multi-line compose box (`Enter` sends, `Shift+Enter` inserts a newline), built on a protocol-agnostic TUI chat layout module reusable by `tgtxt` and `mail`.

## Plan

- **`msg/src/tui.rs` (`ChatScreen`):** protocol-agnostic `no_std` full-screen chat layout and key state machine on `mind::tui::Grid` and `mind::keys::Key`:
  - Top bar showing active `account@host:port` and the Stage 1 non-E2EE notice (`MC-12.3`);
  - Left selectable conversation list (`Chats`) with right-aligned `[N]` unread count badges;
  - Right scrollable message pane (newest at bottom, wrapped to pane width, `#seq [HH:MM] sender: text`, `[delivered]` / `[read]` marks, `/` search highlighting + `n`/`N` match stepping, and `<U+XXXX>` fallback via `font16::CODES`);
  - Multi-line compose bar (`Enter` sends, `Shift+Enter` / `Ctrl+N` inserts a newline up to 4096 bytes) and `o` / `Ctrl+O` peer/`#room` opener.
- **`msg/src/cli.rs` and `msg/src/main.rs`:**
  - `msg` (or `msg --account <name>`) with no subcommand parses to `Command::Tui`;
  - Add `REQUEST_WINDOW`, keeping `SLOT_WINDOW` only for `Command::Tui` (and exiting cleanly without leaving an unseen window when `STATE_HIDDEN` indicates no `wm` is running) while dropping `SLOT_WINDOW` immediately on all CLI subcommands;
  - Live non-blocking background `/mmp/1/events?after=<seen>&mode=poll&wait_ms=0` polling every 1.5 s inside the TUI key wait loop, updating unread badges and conversation history automatically.
- **Host and QEMU tests:**
  - Extend `tests/msg_host.rs` to test `Command::Tui` argument parsing and `ChatScreen` rendering, unread badges, `[read]` marks, `<U+XXXX>` fallback, `Shift+Enter` multi-line compose, and `/` search on `tui::Grid`;
  - Extend `msg_check` (`--suites msg` in `tests/qemu_smoke.py`) on `x86_64` and `aarch64` to verify `STATE_HIDDEN` exit without `wm`, then start `wm`, open `msg --account bob` in the shell window (`Ctrl+Alt+F5`), inspect rendered screen cells via `screen_text(vm)`, compose and send a multi-line message with `Shift+Enter` + `Enter`, search with `/`, quit cleanly, and verify `alice` reads the multi-line message from `tools/msgd`.

## Acceptance criteria

- [x] `msg` builds cleanly in `./02_build.sh` (`x86_64`) and `ARCH=aarch64 ./02_build.sh` (`aarch64`) with zero warnings.
- [x] Host tests in `tests/msg_host.rs` pass `ChatScreen` grid rendering and key navigation tests.
- [x] QEMU suite `msg` passes on `x86_64` and `aarch64`, driving full-screen `msg` through keys in `wm` and reading the rendered screen back (`screen_text(vm)`), verifying unread counts, `[read]` marks, `Shift+Enter` multi-line compose + send, `/` search, and zero message text in `msgd`'s audit log.
- [x] `msg` suite registered in `ci_local.sh` / `ci.yml` by `KRN` ([000-KRN-0364](../issues-done/000-KRN-0364-the-communication-clients-in-the-gate.done)).
- [ ] Verified on real hardware ([950](950-our-own-micro-messenger.md), `MC-12.1`).

## Progress (2026-12-12)

- Implemented `msg/src/tui.rs` and wired `Command::Tui` + `REQUEST_WINDOW` (dropped on all non-TUI invocations) into `msg/src/{cli,main}.rs`.
- Extended `tests/msg_host.rs` (5/5 host unit & TUI grid tests passing) and `msg_check` in `tests/qemu_smoke.py`, verified on both `x86_64` and `aarch64` QEMU.
- **Remaining:** named real-machine run (`MC-12.1`; CI gate group registration landed in [000-KRN-0364](../issues-done/000-KRN-0364-the-communication-clients-in-the-gate.done)).

## Related

[950](950-our-own-micro-messenger.md), [950-COM-0003](../issues-done/950-COM-0003-msg-console-client.done), [253-COM-0007](253-COM-0007-tgtxt-console-client.md), [261-COM-0005](261-COM-0005-mail-console-client.md), [100003-APP-0163](../issues-done/100003-APP-0163-improves-own-window-in-wm.done).
