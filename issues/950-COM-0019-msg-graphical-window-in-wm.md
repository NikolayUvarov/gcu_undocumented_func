# 950-COM-0019 — Graphical pixel-window face (`msg --gui`) for `msg` in `wm`

**Type:** feature · **Owner:** `COM` / Antigravity · **Priority:** P2 · **Status:** in progress (2026-12-30) · **Blocked by:** — · **Roadmap:** track G (user services), track D (session parsers), [950](950-our-own-micro-messenger.md) §4 · **Constitution:** MC-3.1, MC-6.6, MC-10.2, MC-10.3, MC-11.4, MC-11.5, MC-11.6, MC-11.9, MC-11.11, MC-12.1, MC-12.3, MC-12.4

## Problem

Stage 4 of [950](950-our-own-micro-messenger.md) (§4 line 99) specifies *"A graphical face in a `wm` window, with the graphical stage of the plan"* alongside `msg`'s existing console commands (`950-COM-0003`) and `mind::tui` text-grid window (`950-COM-0009`):

1. `msg` currently opens only a `Kind::Text` character-cell window (`msg` with no arguments), without a graphical `Kind::Pixels` surface that renders distinct incoming/outgoing message cards, semantic E2EE trust badges and key-change warning banners, clickable conversation rows with unread pills, clickable `[Save]` attachment cards, and pointer-driven compose/search controls.
2. On narrow or phone portrait windows (`width < 480`), a fixed two-column split squeezes both the conversation list and message bubbles; the graphical layout must adapt cleanly between a desktop two-pane split and a single-column portrait drawer (`Chats` <-> `Conversation`) without clipping or out-of-bounds draws.
3. Adding `--gui` must preserve 100% backward compatibility with `msg` (no arguments -> `mind::tui` text window) and all CLI subcommands, introduce zero new `unsafe` code, render all untrusted peer names, text, and filenames strictly as sanitized glyph data (`MC-11.5`), and keep `msg`'s exact narrow capability envelope (`SLOT_FILE` dropped at startup in GUI mode; downloads scoped strictly to `SLOT_OWN` `downloads/`; `MC-3.1`, `MC-11.6`, `MC-11.11`).

## Plan

1. **`msg/src/cli.rs`:**
   - Add `Command::Gui { size: Option<(usize, usize)> }` invoked via `msg --gui` (or `msg gui`, with optional `--size WxH` / `-z WxH` bounded to `200..=1920` × `200..=1200`), keeping `msg` with no subcommand mapped to `Command::Tui`.
2. **`msg/src/gui.rs` (`#![forbid(unsafe_code)]`, pure `#![no_std]` + `alloc`):**
   - Implement `MsgGui`, `GuiLayout`, `GuiTrustState` (`Tofu`, `Verified`, `KeyChanged`), `NarrowPane`, and safe pixel-buffer rasterization over MIND Mono 16 (`common/font16.rs`):
     - **Adaptive two-pane / portrait layout:** desktop split-pane (`width >= 480`) with left conversation sidebar (account/server header, `[+]` open-chat button, unread count pill badges, active accent highlight, click & wheel scrolling) and right conversation pane; automatic single-column `Chats` / `[< Chats]` `Conversation` switch when `width < 480`.
     - **Semantic E2EE trust header & warning banner (`MC-12.3`):** distinct pill badges for `E2EE` (TOFU), `E2EE verified` (with symmetric safety-number preview / click-to-expand 60-digit safety number), and crimson `KEY CHANGED!` pill + full-width warning banner when a peer's X25519 key changed.
     - **Scrollable message bubbles & E2EE attachment cards:** distinct left-aligned incoming vs right-aligned outgoing bubble cards, `#seq`, `HH:MM` UTC timestamp, `[delivered]` / `[read]` marks, search-hit highlights (`/` or `[Find]` bar with `n`/`N` and `[<]`/`[>]` buttons), and `[file <name>, <size>, E2EE]` attachment cards with clickable `[Save]` button (and `d` shortcut) saving into `SLOT_OWN` `downloads/<seq>_<sanitized_name>`.
     - **Bottom compose bar:** clickable input box with `Shift+Enter` multi-line editing, `/send <path> [caption]` attachment upload, `Enter` or clickable `[Send]` button submission, and live status strip.
3. **`msg/src/main.rs`:**
   - Wire `Command::Gui` to open a `Kind::Pixels` window in `wm` via `mind::windowed::pixels`, refuse cleanly when no window manager shows the surface (`STATE_HIDDEN`), drop `SLOT_FILE` at startup (`MC-3.1`), update `Surface::set_wants_text` on text-input focus, handle live resizes (`pixels_resized`), pointer clicks, mouse wheel, keyboard shortcuts, and periodic `/mmp/2/events` polling.
4. **Host & QEMU verification and bilingual guides:**
   - Add `tests/msg_gui_host.rs` (auto-discovered by `scripts/host_tests.sh`) covering framebuffer pixel rendering, pointer click conversation switching, unread badge clearing, compose + `Shift+Enter` + `[Send]` click, `/` search filtering, `E2EE` / `E2EE verified` / `KEY CHANGED!` badges and warning banner, `[file ..., E2EE]` `[Save]` click, control/bidi/emoji glyph sanitization (`MC-11.5`), and narrow/portrait + tiny resize bounds.
   - Extend `msg_check` in `tests/qemu_smoke.py` to exercise `msg --gui` inside `wm` against `tools/msgd` on both `x86_64` and `aarch64`.
   - Update `docs/communications/msgd.md` and `docs/communications/msgd_RU.md` (v2.3) to document `msg --gui`.

## Acceptance criteria

- [ ] `msg/src/gui.rs` compiles under `#![no_std]` and `#![forbid(unsafe_code)]`, and `msg --gui` retains `msg`'s narrow capability envelope (`SLOT_FILE` dropped, downloads written only to `SLOT_OWN` `downloads/`, `MC-3.1`).
- [ ] `tests/msg_gui_host.rs` and `tests/msg_host.rs` pass on the host with zero warnings.
- [ ] QEMU `"x86: the communication clients and the agents"` and `"aarch64: the communication clients and the agents"` pass, verifying `msg --gui` (`Kind::Pixels` window in `wm`, resize, E2EE verified badge, unread badge, multi-line E2EE send, attachment save, conversation switch, zero plaintext on `msgd` disk) alongside all existing CLI and TUI checks.
- [ ] Bilingual guides [docs/communications/msgd.md](../docs/communications/msgd.md) and [msgd_RU.md](../docs/communications/msgd_RU.md) document `msg --gui`.

## Related

- [950](950-our-own-micro-messenger.md), [950-COM-0003](950-COM-0003-msg-console-client.md), [950-COM-0009](950-COM-0009-msg-fullscreen-tui.md), [950-COM-0014](../issues-done/950-COM-0014-mmp2-e2ee-and-checkpoint-inbox.done), [950-COM-0016](../issues-done/950-COM-0016-mmp2-e2ee-small-files.done), [205-APP-0194](../issues-done/205-APP-0194-a-pixel-window-for-the-recorder.done).
