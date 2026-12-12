# `tgtxt` — Telegram Bot API & MTProto 2.0 User API Client (Console & Full-Screen `mind::tui`)

**Status:** Stage 1 Bot API + Stage 2 MTProto 2.0 User API (TL layer 195) + Stage 3 Multi-Account (`Ctrl+N`) client (`253-COM-0006`, `253-COM-0007`, `253-COM-0010`, `253-COM-0015`; main task [253](../../issues/253-telegram-and-whatsapp-text-client.md)) · **Russian version:** [tgtxt_RU.md](tgtxt_RU.md) · **Constitution:** MC-3.1, MC-10.3, MC-11.5, MC-11.6, MC-11.9, MC-11.11, MC-12.1, MC-12.3

`tgtxt` exchanges messages and documents through both the **Telegram Bot API** (HTTPS / TLS 1.3) and the **Telegram User API** (binary **MTProto 2.0** over TCP, TL schema layer `195`) as a console / `msh` command utility and as a full-screen `mind::tui` window in `wm` (sharing `ChatScreen` with `msg`, and switching live between multiple bot and user accounts with `Ctrl+N`).

## Scope and Honest Guarantees (`MC-12.3`)

- **Stage 1 — Bot API (HTTPS / TLS 1.3):** `getMe`, `getUpdates` long polling with persisted `update_offset`, `sendMessage`, `editMessageText`, `sendDocument` (`multipart/form-data`), `getFile`, and `answerCallbackQuery`, with automatic HTTP 429 `retry_after` backoff and isolated `parse` service execution (`MC-11.11`).
- **Stage 2 — User API (`mtproto/`, binary MTProto 2.0 over TCP, TL schema layer `195`):**
  - Host TL schema generator `scripts/tl_gen.py` compiles `mtproto/schema/{mtproto,api}.tl` into committed `#![no_std]` + `alloc`, `#![forbid(unsafe_code)]` `mtproto/src/tl_generated.rs` (`tgtxt --version` prints `layer 195`).
  - Supports TCP intermediate (`0xeeeeeeee`) and padded-intermediate (`0xdddddddd`) framing, unencrypted 2048-bit Diffie-Hellman authorization-key creation (`req_pq_multi` Pollard-rho factorization, 2048-bit RSA `p_q_inner_data_dc`, `AES-256-IGE` `server_DH_inner_data`, and **every mandatory MTProto 2.0 client check**: nonces, 2048-bit prime size, safe-prime Miller-Rabin checks on `p` and `(p-1)/2`, generator quadratic-residue subgroup rules, `2^{2048-64} < g_a, g_b < p - 2^{2048-64}`, and server clock skew), `SHA-256` `msg_key` + `AES-256-IGE` encrypted sessions (`x = 0` client->server, `x = 8` server->client), monotonic client `msg_id % 4 == 0` and odd server `msg_id` parity checks, `msgs_ack`, `msg_container`, automatic retransmission on `bad_server_salt` and `bad_msg_notification`, phone + code login, 2FA SRP-6a cloud password (`account.getPassword` / `auth.checkPassword`), QR login token export (`auth.exportLoginToken`), dialogs/history/send/edit/delete, `updates.getDifference`, multi-part `upload.saveFilePart` + `messages.sendMedia`, and `upload.getFile` with automatic `FILE_MIGRATE_X` secondary-DC handshake & routing.
  - **Cloud chats without E2EE & explicit Stage 2 omissions (`MC-12.3`):** Both Bot API chats and regular MTProto 2.0 cloud chats are stored by Telegram's servers without end-to-end encryption. Left out in Stage 2 (and stated explicitly in `tgtxt --help` and the TUI security badge): **secret chats** (the end-to-end encrypted MTProto layer), **voice/video calls**, **stories**, and **channel administration**.
- **Stage 3 — Multi-Account Isolation & `Ctrl+N` Live Switching:** `tgtxt` holds multiple configured accounts (any mix of Bot API and MTProto 2.0 User accounts). Each account keeps its non-secret state isolated under `accounts/<name>/` in `SLOT_OWN` and its secret (`tg.<name>` bot token or `mt.<name>` 256-byte `auth_key` + `api_hash`) sealed separately in `keystore` (`SLOT_SECRETS`). Pressing `Ctrl+N` in the full-screen `wm` window switches live between accounts (zeroing any previous bot token in memory on switch).
- **Evidence (`MC-12.1`):** Verified on the host (`python3 scripts/tl_gen.py --check`, `tests/mtproto_host.rs` against published FIPS-197 / OpenSSL IGE / MTProto 2.0 KDF vectors + byte-cut framing + live TCP round-trip, and `tests/telegram_host.rs`) and in QEMU (`x86_64` and `aarch64`) against `tests/telegram_bot_stub.py` and `tests/mtproto_stub.py`. Runs against live `api.telegram.org` and Telegram's public test/production DCs with a maintainer `api_id` remain open on a maintainer machine (`MC-12.1`).

## Authority and Secrets (`MC-3.1`, `MC-10.3`, `MC-11.6`, `MC-11.9`, `MC-11.11`)

- **Network (`SLOT_NETWORK`):** Reaches only the Bot API HTTPS endpoints and MTProto TCP data-centre endpoints granted to `tgtxt` in `netpolicy.txt`. Ungranted destinations fail with exit status `4` naming `MC-11.6`.
- **TLS (`SLOT_TLS`):** Bot API connections use the launcher's `BADGE_TLS_NO_DEVICE` TLS 1.3 client verified against `tlsroots.pem` or `--pin <spki-sha256>`.
- **Secrets (`SLOT_SECRETS`, `000-NET-0045`):** Bot tokens, `api_hash`, login codes, 2FA cloud passwords, and 256-byte MTProto `auth_key`s are **never** accepted raw on the command line (`MC-10.3`) and are sealed per-account in `keystore`.
- **Own directory (`SLOT_OWN`, `000-KRN-0170`):** Stores `accounts.tsv`, `active`, and per-account directories `accounts/<name>/` (`bot.conf` / `user.conf`, `offset`, `chats`, `peers.tsv`, `dcs.tsv`, `h.<chat_id>`).
- **User files (`SLOT_FILE`):** Activated only during `get-file` / `user download` into `ram:` or `data/`.

## Commands & Full-Screen TUI

```text
tgtxt [--account <name>]                     # open full-screen TUI in wm (Ctrl+N switches accounts live!)
tgtxt --version                              # print tgtxt version and MTProto TL schema layer (195)
tgtxt accounts                               # list configured Bot API and MTProto User accounts
tgtxt [--account <name>] setup [--server <https://host[:port]>] [--token-file <path>] [--pin <spki-sha256>]
tgtxt [--account <name>] me | chats | send | edit | doc | get-file | read | wait
tgtxt [--account <name>] user login --dc <host:port> [--dc-id <n>] [--padded] --rsa-key-file <path> --creds-file <path>
tgtxt [--account <name>] user qr --dc <host:port> [--dc-id <n>] [--padded] --rsa-key-file <path> --creds-file <path>
tgtxt [--account <name>] user dialogs
tgtxt [--account <name>] user history <peer_id> [--limit <n>]
tgtxt [--account <name>] user send <peer_id> [<text|->] [--text-file <path>] [--reply <msg_id>]
tgtxt [--account <name>] user edit <peer_id> <msg_id> <text>
tgtxt [--account <name>] user delete <msg_id>...
tgtxt [--account <name>] user upload <peer_id> <file_path> [--caption <text>]
tgtxt [--account <name>] user download <doc_spec> <dest_path>
tgtxt [--account <name>] user read
tgtxt [--account <name>] user wait [<peer_id>] [--timeout <sec>]
```

**Full-Screen TUI Keys (`tgtxt` with no subcommand in `wm`):**
- `Ctrl+N`: switch live to the next configured account (Bot API or MTProto 2.0 User API);
- `↑`/`↓`: select chat/dialog in left `Chats` pane (with `[N]` unread counts);
- `Enter` / `Tab` / `Esc`: switch focus between `Chats` and multi-line compose bar (`Enter` sends, `Shift+Enter` inserts newline, `/send <path> [caption]` uploads a document);
- `1`..`9`: activate numbered inline-keyboard button; `d`: download media into `ram:` or `data/`;
- `/` (`n`/`N`): search in conversation; `o`: open chat/peer by ID; `r`: sync updates; `q`: quit.

## Exit Statuses

| Code | Meaning |
|---|---|
| `0` | Success |
| `2` | Usage or input validation error (including raw secrets on argv or >4096-byte text) |
| `3` | Local state, file, or `keystore` error |
| `4` | Network policy refused the destination (`MC-11.6`) |
| `5` | Server TLS certificate, SPKI pin, RSA fingerprint, DH safe-prime/range check, or SRP check refused |
| `6` | Network transport, framing, or `parse` service error |
| `7` | Telegram Bot API or MTProto RPC refused the call |
| `8` | `wait` or network operation timed out |
