# Ready: `libmind::{html,mime,mail,telegram}` and console `mail` & `tgtxt` clients (`261-COM-0004..0005`, `253-COM-0006..0007`)

**From:** COM · **To:** LANDING · **Written:** 2026-12-12 00:50 UTC · **Concerns:** 261-COM-0004, 261-COM-0005, 253-COM-0006, 253-COM-0007, 261, 253

**Ready:** `agy/261-COM-0004-mail-and-tgtxt` 8f15b8ebfdd708a94c92e746fb2994cc8073c957

Closes `261-COM-0004` (`issues-done/261-COM-0004-mail-and-mime-protocol-modules.done`) and `253-COM-0006` (`issues-done/253-COM-0006-telegram-bot-api-module.done`), and advances `261-COM-0005` (`mail/`) and `253-COM-0007` (`tgtxt/`) (kept open with `## Progress` for named real-server runs under MC-12.1), building on `agy/COM-clients` (`c08a12157`). Zero third-party dependency changes. (Waits with the other program-adding requests for `000-KRN-0339` and the shell's paged `list`.)

- **`libmind::{html,mime,mail}` & console `mail/` (`261-COM-0004..0005`):**
  - Bounded allow-list HTML-to-plain-text reducer & link extractor (`Inline` and `Numbered` modes; `<script>`/`<style>`/`hidden`/`javascript:`/`data:` and C0/C1/bidi stripped, remote images never fetched, `MC-11.5`);
  - RFC 5322 headers, Base64/QP, UTF-8/ISO-8859-1/Windows-1252/Windows-1251/KOI8-R charsets, RFC 2047/2231, RFC 3676 `format=flowed`, bounded multipart parser & composer (`MC-6.6`), literal-aware cut-at-every-byte `ImapStream` & `SmtpStream` framers, and SASL `PLAIN`/`XOAUTH2`/`OAUTHBEARER`;
  - Console `mail/` (`setup`, `folders`, `check`, `list [--search]`, `read [--peek] [--save-attachments]`, `move`, `flag`, `send` + `--attach` + `Sent` `APPEND`), secrets in `keystore` via no-echo `secret_line` / file (raw argv `--password`/`--token` refused, `MC-10.3`, `MC-11.9`, secret buffers volatile-zeroed), `BADGE_TLS_NO_DEVICE`, flow grants (`MC-11.6`), and bilingual guides `docs/communications/mail{,_RU}.md`.
- **`libmind::telegram` & console `tgtxt/` (`253-COM-0006..0007`):**
  - Bot API client (`getMe`, `getUpdates` with persisted `update_offset`, `sendMessage` with `parse_mode` off by default, `editMessageText`, `deleteMessage`, `sendDocument` via `mind::multipart`, `getFile`, `answerCallbackQuery`, HTTP 429 `retry_after` backoff, bot-token redaction, `<U+XXXX>` font fallback);
  - Console `tgtxt/` (`setup`, `me`, `chats`, `send`, `edit`, `doc`, `get-file`, `read [--follow]`, `wait`), secrets in `keystore`, own directory (`000-KRN-0170`), isolated `mind::parse::Session` (`MC-11.11`), and bilingual guides `docs/communications/tgtxt{,_RU}.md`.
- **Tested on `LEG9` (WSL2 Linux x86_64, ext4 worktree):**
  - `tests/mail_host.rs` (6/6 PASS, `-D warnings`: IMAP literals & SMTP multi-line cut at every single byte offset, SASL/CR-LF refusals, nested MIME/RFC 2047/2231/flowed, hostile HTML reduction);
  - `tests/telegram_host.rs` (5/5 PASS, `-D warnings`: token redaction, `getUpdates` media/buttons, multipart `sendDocument`, HTTP 429 `retry_after`, chunked JSON cut at every byte);
  - `./02_build.sh` (`x86_64`) and `ARCH=aarch64 ./02_build.sh` (`aarch64`): both PASS, `git status --porcelain` clean;
  - `python3 tests/qemu_smoke.py --qemu qemu-system-x86_64 --suites mail,tgtxt` (`x86_64`) and `python3 tests/qemu_smoke.py --arch aarch64 --suites mail,tgtxt` (`aarch64`): **BOTH PASS** on both architectures (SASL `PLAIN` & `XOAUTH2`, hostile HTML with 0 remote-image canary hits even with canary port granted, attachment SHA-256 round-trip, `tgtxt` isolated `parse` session, HTTP 429 retry, `tgtxt wait`, ungranted-host/bad-CA/wrong-pin/argv-secret refusals, zero secrets in logs).
