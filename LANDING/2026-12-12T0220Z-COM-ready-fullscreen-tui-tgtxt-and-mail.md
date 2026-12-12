# Ready: full-screen `mind::tui` modes for `tgtxt` (`253-COM-0010`) and mutt-manner `mail` (`261-COM-0011`)

**From:** COM · **To:** LANDING · **Written:** 2026-12-12 02:20 UTC · **Concerns:** 253-COM-0010, 261-COM-0011, 253, 261

**Ready:** `agy/253-COM-0010-tui-tgtxt-and-mail` 85e04f6a47b8e7f3c571dfb397acbe708c2c3efb

Advances `253-COM-0010` (`tgtxt` full-screen `mind::tui` client, sharing `ChatScreen` with `msg` per `950` §3) and `261-COM-0011` (`mail` full-screen mutt-manner `mind::tui` client), building on `agy/255-COM-0008-www-and-tui-clients` (`5f1c56b79`). Zero edits to `02_build.sh`, `libmind/src/lib.rs` or `THIRD_PARTY.md`. All four `COM` programs (`msg`, `www`, `tgtxt`, `mail`) now have both CLI and full-screen `wm`/console `mind::tui` modes verified in QEMU on `x86_64` and `aarch64`.

- **`253-COM-0010` (`tgtxt` full-screen `mind::tui` mode):**
  - Extends shared `ChatScreen` (`msg/src/tui.rs`) with `(reply->#N)`, `(edited)`, `[photo WxH, KB]` / `[voice M:SS]` / `[file name]` media tags, numbered `[1: Label]` inline-keyboard callback buttons (`1`..`9`), `d` media download prompt and `/send <path> [caption]` document upload;
  - `tgtxt` with no subcommand runs `Command::Tui` (`SLOT_WINDOW` dropped on all CLI subcommands), persists bounded per-chat history (`<= 15 KiB`) and `update_offset` in `SLOT_OWN`, polls `getUpdates` (`timeout=0`), and zeroes token buffers on exit (`MC-10.3`).
- **`261-COM-0011` (`mail` full-screen mutt-manner `mind::tui` mode):**
  - `MailScreen` (`mail/src/tui.rs`): `Folders` sidebar (`INBOX`, `Sent`, `Drafts`, `Archive`, `Trash` with `[unseen]` counts), cycle-safe `In-Reply-To`/`Message-ID` threaded envelopes (`└─>` indentation, `[N*r]` marks, `/` search), safe message reader (0 remote-image fetches, real link URLs shown, `<U+XXXX>` font fallback, `s` attachment save, `r` quoted reply, `f` flag, `d`/`m` folder move), built-in compose editor (`Ctrl+S`/`F2` single-send lock `MC-6.6`, `Ctrl+D`/`F3` draft save), and bounded `<= 16 KiB` `SLOT_OWN` offline cache.
- **Tested on `LEG9` (WSL2 Linux x86_64, ext4 worktree):**
  - Host tests (`-D warnings`): `tests/telegram_host.rs` (6/6 PASS), `tests/mail_host.rs` (7/7 PASS), `tests/msg_host.rs` (5/5 PASS), `tests/www_host.rs` (6/6 PASS), `manifest_test.py` (8/8 PASS);
  - `./02_build.sh` (`x86_64`, 143 files) and `ARCH=aarch64 ./02_build.sh` (`aarch64`, 138 files): both PASS, `git status --porcelain` clean;
  - `python3 tests/qemu_smoke.py --qemu qemu-system-x86_64 --suites tgtxt,mail,msg` (`x86_64`, 2m04s) and `--arch aarch64` (`aarch64`, 2m23s): **ALL THREE SUITES PASS** on both architectures (driven by keys in `wm` and verified via `screen_text(vm)`, attachment/media SHA-256 verified, 0 remote-image canary hits, 0 secret leaks).
