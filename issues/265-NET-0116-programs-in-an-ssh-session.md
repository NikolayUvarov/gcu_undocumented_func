# 265-NET-0116 — Programs in an SSH session, full-screen ones included (265's stage 3; later)

**Type:** `ssh/`, design with APP and KRN · **Owner:** `NET`, with `APP` and `KRN` · **Priority:** P3 · **Status:** open (2026-12-09; designed once 0111 to 0114 are done) · **Blocked by:** [265-NET-0111](265-NET-0111-interactive-sessions-in-the-ssh-service.md), [265-NET-0113](../issues-done/265-NET-0113-sshds-console-as-a-terminal.done), [265-NET-0114](../issues-done/265-NET-0114-several-sessions-and-channels-in-sshd.done) · **Main task:** [265](265-remote-terminals.md) · **Constitution:** MC-11.4, MC-11.6, MC-12.3

APP's request of 2026-12-09 (`requests-NET.md`, "Remote terminals", 6). An intention: nothing here is a plan of record until its design is written.

## Problem

- A session runs the shell's lines only.
- `top`, `fm` and `edit` draw through `mind::tui::Terminal` on the screen or in a `wm` window, and nothing carries them over a channel.

## Plan (to be designed)

- A VT100 output for `mind::tui::Terminal`, and keys read from bytes (APP, with [265-APP-0167](../issues-done/265-APP-0167-a-vt100-emulator-in-libmind.done)'s tables, done).
- A program's console carried by a session, with `window-change` as a resize (NET, with KRN's part for a program's console).
- The shell's remote rule letting the programs the owner names run (APP).
- No program gets authority through a session that the remote rule (112-APP-0136) does not give.

## Acceptance criteria

- [ ] A design written here, agreed with APP and KRN, with its own criteria, before any code.

## Related

- [265](265-remote-terminals.md): stage 3.
