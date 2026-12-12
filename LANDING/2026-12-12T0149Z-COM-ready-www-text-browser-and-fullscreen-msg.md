# Ready: Lynx-manner HTTPS text web browser `www` (`255-COM-0008`) and full-screen `mind::tui` `msg` (`950-COM-0009`)

**From:** COM · **To:** LANDING · **Written:** 2026-12-12 01:49 UTC · **Concerns:** 255-COM-0008, 950-COM-0009, 255, 950

**Ready:** `agy/255-COM-0008-www-and-tui-clients` 5f1c56b793ba2e59ca78e961d58c83f833aa520e

Advances `255-COM-0008` (`www/`, Stages 1–2 of [255](https://github.com/NikolayUvarov/gcu_undocumented_func/blob/main/issues/255-text-web-browser.md)) and `950-COM-0009` (`msg/` full-screen `mind::tui` client, Stage 3 of [950](https://github.com/NikolayUvarov/gcu_undocumented_func/blob/main/issues/950-our-own-micro-messenger.md)), building on `agy/261-COM-0004-mail-and-tgtxt` (`8f15b8ebf`). Zero third-party dependency changes. (Waits with the other program-adding requests for `000-KRN-0339` and the shell's paged `list`.)

- **`255-COM-0008` (`www/` text web browser & `libmind::html` layout/forms):**
  - Extended `libmind::html` (`parse_page` / `parse_page_with_forms`: `<title>`, headings, lists, `<dl>`, `<pre>`, width-aware ASCII `<table>`, `<img alt>`, `<iframe src>` and `<meta http-equiv="refresh">` disclosed as `[N]` links without silent redirects, GET/POST `<form>` field extraction with `*`-masked password fields `MC-10.3`, `encode_form_urlencoded`, RFC 3986 `resolve_url`, and `<script>`/`<style>`/`hidden`/CSI stripping `MC-11.5`);
  - Console `--dump [--links] [--source] [--width] [--form <n> [--field k=v]...] [-o <path>]` (dropping `SLOT_WINDOW` immediately) and interactive full-screen `mind::tui` viewer (`wm` window or console: `[N]` link jump, `Back`/`Forward` history, `g` URL bar, `/` search, `=`/`u` TLS/page info, `\` source toggle, `c` per-host cookie consent toggle, `b`/`B` `SLOT_OWN` bookmarks, `d` save);
  - HTTPS / TLS 1.3 over `BADGE_TLS_NO_DEVICE` + `tlsroots.pem` (plain `http://` refused unless `--insecure-http` or interactive confirmation with `[PLAIN HTTP - UNENCRYPTED]` badge), `browse` flow grants + `socket::ask` (`MC-11.6`), isolated `mind::parse::Session` for HTTP heads (`MC-11.11`), RFC 6265 `CookieJar` off by default per host (zero third-party cookies), Basic auth stripped on cross-origin redirects, and bilingual guides `docs/communications/www{,_RU}.md`.
- **`950-COM-0009` (`msg/` full-screen `mind::tui` chat client):**
  - Reusable protocol-agnostic `ChatScreen` (`Chats` pane with `[N]` unread badges, scrollable message pane with UTC timestamps, `[delivered]`/`[read]` marks, `/` search, `<U+XXXX>` font fallback, `Shift+Enter` multi-line compose, `o`/`Ctrl+O` peer/`#room` opener, and Stage 1 `NO E2EE (MC-12.3)` top-bar badge), invoked when `msg` runs with no subcommand (`SLOT_WINDOW` dropped on all CLI subcommands).
- **Tested on `LEG9` (WSL2 Linux x86_64, ext4 worktree):**
  - Host tests (`-D warnings`): `tests/www_host.rs` (6/6 PASS), `tests/msg_host.rs` (5/5 PASS), `tests/mail_host.rs` (6/6 PASS), `tests/telegram_host.rs` (5/5 PASS), `mmp` (6/6 + 14k fuzz), `tools/msgd` (3/3), `manifest_test.py` (8/8) and `gate_test.py` (559/559 + 34/34 PASS);
  - `./02_build.sh` (`x86_64`, 143 files signed) and `ARCH=aarch64 ./02_build.sh` (`aarch64`, 138 files signed): both PASS, `git status --porcelain` clean;
  - `python3 tests/qemu_smoke.py --qemu qemu-system-x86_64 --suites www,msg` (`x86_64`, 1m19s) and `python3 tests/qemu_smoke.py --arch aarch64 --suites www,msg` (`aarch64`, 1m24s): **BOTH PASS** on both architectures (CLI and interactive `wm` sessions driven by keys and verified via `screen_text(vm)`, 0 subresource canary hits in `www`, 0 plaintext leaks in `msgd`'s `audit.log`).
