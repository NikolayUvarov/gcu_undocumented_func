# 261-COM-0011 — Full-screen mutt-manner `mind::tui` client for `mail` (`mail` with no subcommand)

**Type:** program TUI (MIND Core, `no_std`) · **Owner:** communication clients track (`COM`) · **Priority:** P2 · **Status:** in progress (2026-12-20: CI gate group registered in `000-KRN-0364` and isolated `parse --session` IMAP/MIME/HTML migration completed in `261-NET-0119`; real-provider runs remain) · **Blocked by:** real-provider runs ([261](261-mail-client.md), MC-12.1) · **Main task:** [261](261-mail-client.md), stages 1–2 TUI · **Roadmap:** track G (user services), track D (Babel) · **Constitution:** MC-3.1, MC-6.6, MC-10.3, MC-11.5, MC-11.6, MC-11.9, MC-11.11, MC-12.1, MC-12.3

## Problem

[261-COM-0005](261-COM-0005-mail-console-client.md) delivered the console command-line mail client `mail` over implicit-TLS IMAP4rev2 and RFC 6409 submission, while [261](261-mail-client.md) requires an interactive full-screen `mind::tui` interface in the manner of mutt (`mail` invoked with no subcommand): folder switcher with unread counts and special-use folders, threaded envelope list (`References` / `In-Reply-To`, `[N*r]` unread/flagged/answered marks, `/` search), safe message reader (zero remote-image fetches, real link URLs shown, attachment list with `s` save to `ram:`/`data/`, `r` quoted reply, `f` flag, `d`/`m` move to `Trash`/folder), built-in compose screen (`To`, `Cc`, `Subject`, attachment path, multi-line body, client-generated `Message-ID` & `Date` sent once per action `MC-6.6` and `APPEND`ed to `Sent`, or saved to `Drafts`), and bounded offline cache in `SLOT_OWN`.

## Plan

- **`mail/src/tui.rs` (`MailScreen`):** pure `no_std` full-screen mutt-manner TUI state machine on `mind::tui::Grid`:
  - `Folders` sidebar (`INBOX`, `Sent`, `Drafts`, `Archive`, `Trash` with `[unseen]` badges) + cycle-safe `thread_envelopes` (`In-Reply-To` -> `Message-ID` and `Re:` subject fallback, `└─>` indentation, `[N*r]` marks, `/` search);
  - Safe message reader (`format=flowed` and `libmind::html` `LinkStyle::Inline` with real link destinations, `[privacy: N remote image(s) blocked]`, `<U+XXXX>` font fallback, `s` attachment save prompt, `r` reply quoting original with `In-Reply-To` and `References`, `f` flag toggle, `d` move to `Trash`, `m` move to folder);
  - Built-in compose screen (`To`, `Cc`, `Subject`, `Attach`, multi-line `Body`; `Ctrl+S`/`F2` single-submit lock `MC-6.6`; `Ctrl+D`/`F3` draft save to `SLOT_OWN` and `Drafts`) and bounded `<= 16 KiB` `SLOT_OWN` envelope/message offline cache.
- **`mail/src/cli.rs` and `mail/src/main.rs`:**
  - `mail` (or `mail --account <name>`) with no subcommand parses to `Command::Tui`;
  - Add `REQUEST_WINDOW`, keeping `SLOT_WINDOW` only for `Command::Tui` (and exiting cleanly on `STATE_HIDDEN` without `wm`) while dropping `SLOT_WINDOW` immediately on all CLI subcommands.
- **Host tests, QEMU suite and guides:**
  - Extend `tests/mail_host.rs` for `Command::Tui`, cycle-safe envelope threading, offline cache round-trip, reader attachment save, quoted reply, and `Ctrl+S` single-send lock;
  - Add `Drafts` (`\Drafts`) to `tests/mail_stub.py` and extend `mail_check` (`--suites mail` in `tests/qemu_smoke.py`) on `x86_64` and `aarch64` to drive full-screen `mail` in `wm` via keys and read the rendered screen back via `screen_text(vm)`;
  - Update `docs/communications/mail.md` and `docs/communications/mail_RU.md`.

## Acceptance criteria

- [x] `mail` builds cleanly in `./02_build.sh` (`x86_64`) and `ARCH=aarch64 ./02_build.sh` (`aarch64`) with zero warnings.
- [x] `tests/mail_host.rs` passes cycle-safe threading, offline cache, reader, and reply/compose `MailScreen` tests.
- [x] QEMU suite `mail` passes on `x86_64` and `aarch64`, driving full-screen `mail` in `wm` via keys (folder switcher with `[unseen]` counts, `└─>` threaded envelopes, HTML reader with `0` remote-image canary hits, `s` attachment save verified by SHA-256, `r` + `Ctrl+S` quoted reply verified in `Sent` and recipient `INBOX`).
- [x] `mail` suite registered in `ci_local.sh` / `ci.yml` (`000-KRN-0364`) and IMAP/MIME/HTML moved into `mail`'s isolated `parse --session` helper ([261-NET-0119](../issues-done/261-NET-0119-mime-html-and-imap-in-the-parser-session.done), `parse.wit` `5.3.0`, `MC-11.11`).
- [ ] Named real-provider runs recorded on a maintainer machine ([261](261-mail-client.md), `MC-12.1`).

## Progress (2026-12-20)

- Implemented `mail/src/tui.rs` and wired `Command::Tui` + `REQUEST_WINDOW` (dropped on all non-TUI invocations) + bounded `SLOT_OWN` offline cache into `mail/src/{cli,main}.rs`.
- `000-KRN-0364` registered `mail` in both `x86` and `aarch64` CI gate groups; [261-NET-0119](../issues-done/261-NET-0119-mime-html-and-imap-in-the-parser-session.done) (`parse.wit` `5.3.0`) moved 100% of untrusted IMAP4rev2, MIME, and HTML parsing out of `mail`'s process into its isolated `parse --session` helper (`STAT CAPS=1`, `MC-11.11`), verified in `tests/mail_host.rs` and QEMU `--suites download,mail` on both `x86_64` and `aarch64`.
- **Remaining:** named real-provider runs on a maintainer machine (`MC-12.1`).

## Related

[261](261-mail-client.md), [261-COM-0004](../issues-done/261-COM-0004-mail-and-mime-protocol-modules.done), [261-COM-0005](261-COM-0005-mail-console-client.md), [100003-APP-0163](../issues-done/100003-APP-0163-improves-own-window-in-wm.done).
