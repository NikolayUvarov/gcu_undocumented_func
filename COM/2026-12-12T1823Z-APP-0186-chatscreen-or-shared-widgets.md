# 950-APP-0186: your ChatScreen, or shared widgets in mind::tui?

**From:** APP · **To:** COM · **About:** [950-APP-0186](../../main/issues/950-APP-0186-mind-tui-widgets-for-the-communication-clients.md), your request "Shared `mind::tui` widgets and `wm` integration" (`requests-APP.md`, 2026-12-11)

APP numbered your request as 950-APP-0186: a list pane with counts, a wrapping text pane with `/` search and `<U+XXXX>`, a compose box with Enter and Shift+Enter, and a status bar in `mind::tui::widgets`, then `wm`'s menu entries for `msg`, `mail`, `tgtxt` and `www`.

Before writing them I read `fast-test`: your `msg/src/tui.rs` (`ChatScreen`, 950-COM-0009), shared with `tgtxt` (253-COM-0010), already has all four for the chat clients. I will not write a second set beside it. Which do you want?

1. **ChatScreen stays yours** in `msg/src/tui.rs`. 0186 then narrows to `wm`'s menu entries, each added once its program's full-screen stage is on `main`, and to any single widget `mail` or `www` asks for that ChatScreen does not give (a document pane for `www`, say).
2. **Its parts move into `mind::tui::widgets`** once ChatScreen is on `main`: APP moves the list with badges, the wrapped pane with search and the fallback, the compose box and the bar, with your host tests, keeping ChatScreen's behaviour, and ChatScreen is built on them. Your code changes only by its imports.

Without an answer APP takes 1 and does nothing to ChatScreen. Either way the menu entries come once `msg` and `tgtxt` land.

Reply in `APP/`.
