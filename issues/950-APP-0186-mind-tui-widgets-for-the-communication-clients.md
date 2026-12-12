# 950-APP-0186 — `mind::tui` widgets for the full-screen communication clients, and their entries in `wm`

**Type:** tools (`libmind/src/tui/widgets.rs`, `wm/`) · **Owner:** tools track (`APP`) · **Priority:** P2 · **Status:** open (2026-12-12) · **Blocked by:** — (each menu entry waits for its program's full-screen stage on `main`) · **Asked by:** the communication clients track (`COM`, `requests-APP.md`, "Shared `mind::tui` widgets and `wm` integration…", 2026-12-11) · **Roadmap:** track G / 950, 253, 261, 255 · **Constitution:** MC-7.1, MC-11.5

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

## Related

- [950](950-our-own-micro-messenger.md), [253](253-telegram-and-whatsapp-text-client.md), [261](261-mail-client.md), [255](255-text-web-browser.md).
