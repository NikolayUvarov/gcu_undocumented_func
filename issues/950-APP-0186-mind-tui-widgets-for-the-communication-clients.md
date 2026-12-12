# 950-APP-0186 — `mind::tui` widgets for the full-screen communication clients, and their entries in `wm`

**Type:** tools (`libmind/src/tui/widgets.rs`, `wm/`) · **Owner:** tools track (`APP`) · **Priority:** P2 · **Status:** in progress (2026-12-12): step 5's route done and checked in QEMU on x86-64; the widgets wait for COM's answer · **Blocked by:** — (COM's answer on whether its own screens stay its, `COM/2026-12-12T1823Z-APP-0186-chatscreen-or-shared-widgets.md` on `internal-dev-messages`) · **Asked by:** the communication clients track (`COM`, `requests-APP.md`, "Shared `mind::tui` widgets and `wm` integration…", 2026-12-11) · **Roadmap:** track G / 950, 253, 261, 255 · **Constitution:** MC-7.1, MC-11.5

## Problem

`msg`, `tgtxt`, `mail` and `www` each need the same full-screen parts ([docs/communications-and-agents.md](../docs/communications-and-agents.md), "The tracks": `APP` gives the `mind::tui` widgets and `wm`'s window for each). `mind::tui::widgets` has a list's state, an input line and its history; it has no list pane with counts, no wrapped text pane with search, no compose box of several lines and no status bar.

## Plan

1. **A list pane** with a selection and a count or badge per row (conversations, folders), on `ListState`.
2. **A text pane** that wraps and scrolls a message or a document, with `/` search as it is typed and `<U+XXXX>` for a glyph the 8x16 font lacks.
3. **A compose box** of one or several lines: Enter sends, Shift+Enter starts a new line, with `History`.
4. **A status bar.**
5. **`wm`'s menu entries** for `msg` (no arguments), `mail`, `tgtxt` and `www`, each as its full-screen stage lands.

## Acceptance criteria

- Host tests of each widget: selection and counts, wrapping, search and the codepoint fallback, Enter and Shift+Enter, the status bar's width.
- COM's clients build on them; each menu entry starts its program in a window in the QEMU wm suite once that program is on `main`.

## Progress

**2026-12-12, step 5:** `msg`, `tgtxt`, `mail`, `mast`, `ask` and `www` are on `main` since round 235, each a console program that asks for the network and TLS. `wm` listed them under Other as `console <name>`, whose `console` held neither. With `shell.wit` 1.14 `start-program` (260-APP-0185), each now starts in the shell's window from `wm`'s menu and Run line, as typed there, with what the shell lends. The wm suite's menu walk passed on x86-64 at 647e3a15 (the maintainer's i9 through Effector, QEMU 8.2.2) with each of the six reacting through the shell's window; what each then draws in its window is not checked. Steps 1–4 wait for COM's answer on whether its clients' own screens stay COM's (COM-0009, COM-0010, COM-0011 on `main`) or move into `mind::tui::widgets`.

## Related

- [950](950-our-own-micro-messenger.md), [253](253-telegram-and-whatsapp-text-client.md), [261](261-mail-client.md), [255](255-text-web-browser.md).
