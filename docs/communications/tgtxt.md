# `tgtxt` — Telegram Bot API Client (Console & Full-Screen `mind::tui`)

**Status:** Stage 1–2 Bot API console & full-screen TUI client (`253-COM-0006`, `253-COM-0007`, `253-COM-0010`; main task [253](../../issues/253-telegram-and-whatsapp-text-client.md)) · **Constitution:** MC-3.1, MC-10.3, MC-11.5, MC-11.6, MC-11.9, MC-11.11, MC-12.1, MC-12.3

`tgtxt` exchanges messages and documents through the Telegram Bot API over HTTPS / TLS 1.3 both as a console / `msh` command utility and as a full-screen `mind::tui` window in `wm` (sharing `ChatScreen` directly with `msg`).

## Stage 1 Scope and Honest Guarantees (`MC-12.3`)

- **Telegram Bot API only (no MTProto user login or Secret Chats yet):** Stage 1 implements the HTTPS + JSON Bot API (`getMe`, `getUpdates` long polling, `sendMessage`, `editMessageText`, `sendDocument`, `getFile`). A bot sees only the chats and channels it belongs to and cannot initiate a conversation with a user. Connections use TLS 1.3 transport encryption without end-to-end encryption; Telegram's servers hold bot messages in cleartext. MTProto 2.0 user accountsbelong to Stage 2 of issue 253.
- **Isolated parser process (`MC-11.11`):** Every HTTP response head and every Bot API JSON body is parsed inside an isolated per-session `parse` helper process (`mind::parse::Session`, `109-NET-0010`) that holds neither the bot token, the network socket, nor any filesystem capability.
- **Untrusted content handling (`MC-11.5`):**
  - outbound `sendMessage` leaves `parse_mode` off so arbitrary user or script text is never misinterpreted as markup;
  - inbound C0/C1 terminal control sequences and Unicode bidirectional overrides are sanitized;
  - code points outside MIND Mono 16's 8x16 glyph set (emoji, CJK) are shown losslessly as `<U+XXXX>`;
  - media items render as safe text placeholders (`[photo WxH, N KB, id=...]`, `[voice M:SS, id=...]`, `[file name, N B, id=...]`), and inline keyboards render as numbered lines (`[1] Label`);
  - server-supplied `file_path` values are checked against directory traversal before download.
- **Evidence (`MC-12.1`):** Tested on the host (`tests/telegram_host.rs`, including HTTP/1.1 chunked JSON framing cut at every byte offset) and in QEMU (`x86_64` and `aarch64`) against `tests/telegram_bot_stub.py`. An exchange with `api.telegram.org` using a live maintainer bot remains open until recorded on a maintainer machine.

## Authority and Secrets (`MC-3.1`, `MC-10.3`, `MC-11.6`, `MC-11.9`)

- **Network (`SLOT_NETWORK`):** Reaches only the host and port granted to `tgtxt` in `netpolicy.txt` (`api.telegram.org` TCP 443 in production). Ungranted destinations are refused with exit status `4` naming `MC-11.6`.
- **TLS (`SLOT_TLS`):** Uses the launcher's `BADGE_TLS_NO_DEVICE` TLS 1.3 client verified against `tlsroots.pem` or an explicit SHA-256 SPKI pin (`--pin`). Plain `http://` is refused.
- **Secrets (`SLOT_SECRETS`, `000-NET-0045`):** The bot token is stored in `keystore` under `tgtxt`'s program identity. Passing `--token` on the command line is refused (`MC-10.3`); `tgtxt setup` reads the token from `--token-file <path>` or interactively with no echo via `shell::secret_line`. Any `/bot<id>:<secret>` URL fragment is redacted to `/bot<REDACTED>` in error and status messages, and intermediate token buffers are zeroed via `write_volatile`.
- **Own directory (`SLOT_OWN`, `000-KRN-0170`):** Persists non-secret profile metadata (`<account>.conf`, `active`), `update_offset` (`<account>.off`, so restarts neither repeat nor drop updates), and known chats (`<account>.chats`).
- **User files (`SLOT_FILE`):** Activated only during `tgtxt get-file <file_id> <dest_path>`, restricted to `ram:` and `data/`.

## Commands & Full-Screen TUI

```text
tgtxt [--account <name>]                     # open full-screen interactive TUI in wm (Ctrl+Alt+F5 shell window)
tgtxt [--account <name>] setup [--server <https://host[:port]>] [--token-file <path>] [--pin <spki-sha256>]
tgtxt [--account <name>] me
tgtxt [--account <name>] chats
tgtxt [--account <name>] send <chat_id|@channel> [<text|->] [--text-file <path>] [--reply <msg_id>]
tgtxt [--account <name>] edit <chat_id|@channel> <msg_id> <text>
tgtxt [--account <name>] doc <chat_id|@channel> <file_path> [--caption <text>]
tgtxt [--account <name>] get-file <file_id> <dest_path>
tgtxt [--account <name>] read [<chat_id>] [--follow] [--max-updates <n>] [--timeout <sec>]
tgtxt [--account <name>] wait [<chat_id>] [--timeout <sec>]
```

(`tgtxt bot send ...` and `tgtxt bot wait ...` are also accepted as aliases for scripts. `SLOT_WINDOW` is dropped immediately on all CLI subcommands.)

**Full-Screen TUI Keys (`tgtxt` with no subcommand in `wm`):**
- `↑`/`↓`: select chat in left `Chats` pane (with `[N]` unread counts);
- `Enter` / `Tab` / `Esc`: switch focus between `Chats` and multi-line compose bar (`Enter` sends, `Shift+Enter` or `Ctrl+N` inserts newline, `/send <path> [caption]` uploads a document within scope);
- `1`..`9`: activate numbered inline-keyboard button (`answerCallbackQuery` or display target URL);
- `d`: download latest media attachment in current chat into `ram:` or `data/`;
- `/` (`n`/`N`): search in conversation; `o`: open chat by ID; `r`: sync `getUpdates`; `q`: quit.

## Exit Statuses

| Code | Meaning |
|---|---|
| `0` | Success |
| `2` | Usage or input validation error (including raw `--token` on argv or >4096-char text) |
| `3` | Local state, file, or `keystore` error |
| `4` | Network policy refused the destination (`MC-11.6`) |
| `5` | Server TLS certificate or SPKI pin verification failed |
| `6` | Network transport or `parse` service error |
| `7` | Telegram Bot API refused the call |
| `8` | `wait` timed out before a matching update arrived |
