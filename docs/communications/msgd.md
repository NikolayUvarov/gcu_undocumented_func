# `msgd`: MIND Core's micro-messenger server (`mmp/2`)

**Version:** 2.3 (2026-12-30) · **Track:** `COM`, communication clients ([TRACKS.md](../../TRACKS.md)) · **Issues:** [950](../../issues/950-our-own-micro-messenger.md), [950-COM-0001](../../issues-done/950-COM-0001-mmp-protocol-crate.done), [950-COM-0002](../../issues-done/950-COM-0002-msgd-server.done), [950-COM-0003](../../issues-done/950-COM-0003-msg-console-client.done), [950-COM-0009](../../issues/950-COM-0009-msg-fullscreen-tui.md), [950-COM-0014](../../issues-done/950-COM-0014-mmp2-e2ee-and-checkpoint-inbox.done), [950-COM-0016](../../issues-done/950-COM-0016-mmp2-e2ee-small-files.done), [950-COM-0017](../../issues/950-COM-0017-native-msgd-service-on-mind-core.md), [950-COM-0019](../../issues-done/950-COM-0019-msg-graphical-window-in-wm.done), [950-KRN-0425](../../issues-done/950-KRN-0425-msgd-as-a-boot-service.done) · **Roadmap:** [track G, track D](../../ROADMAP.md) · **Constitution:** [v1.6](../../constitution/EN/MIND_CORE_Constitution_v1.6.md) MC-3.1, MC-6.6, MC-6.11, MC-6.12, MC-10.2, MC-10.3, MC-11.4, MC-11.5, MC-11.6, MC-11.11, MC-12.3, MC-12.4 · **Russian version:** [msgd_RU.md](msgd_RU.md) (kept in sync; the English text is the reference)

> [!IMPORTANT]
> **`mmp/2` End-to-End Encryption & Metadata Boundary (MC-12.3):** Connections between `msg` and `msgd` run over **TLS 1.3**, and both message payloads and small-file attachments (`<= 256 KiB` / `262144` bytes plaintext) are end-to-end encrypted (`X25519` + `HKDF-SHA256` + `ChaCha20-Poly1305`). `msgd` validates envelope bounds, blob SHA-256 integrity, sender authentication, idempotency, and sequence numbers while storing **only opaque ciphertext envelopes and encrypted blobs** that the server operator cannot decrypt; filenames, MIME types, captions, and file keys travel exclusively inside the E2EE message ciphertext. Because `msgd` routes messages and publishes account key bundles (`GET /mmp/2/keys`), the server operator still observes routing metadata (sender, recipient/room, timestamps, ciphertext and blob byte sizes), and users should verify peer keys out-of-band via 60-digit safety numbers (`msg safety <peer>` / `msg verify <peer> <number>`).

## 1. Two implementations of `msgd`: Linux host (`tools/msgd`) and native MIND Core (`msgd.elf`)

`msgd` speaks the `mmp/2` protocol (`mmp/` `#![no_std]` crate) in two forms sharing the same wire protocol, limits, and crash-safe `MMP2`/`IDX2` framing:

1. **Linux host server (`tools/msgd/`):** runs on a Linux VPS or PC over HTTPS (TLS 1.3 via `tools/httpd`'s RustCrypto provider).
2. **Native MIND Core server (`msgd/` -> `msgd.elf`, `950-COM-0017`):** a `#![no_std]` MIND Core program for a MIND machine with a public address:
   - **TLS 1.3 server role (`SLOT_TLS`, `MC-11.4`):** `tls` + `keystore` sign TLS 1.3 server handshakes so the device TLS private key never enters `msgd`. Plain TCP is refused unless `--test-plain-tcp <port>` is explicitly passed in isolated test harnesses (`MC-11.6`).
   - **Isolated parser (`SLOT_PARSE`, `MC-11.11`):** untrusted HTTP request heads and JSON bodies are parsed through `parse` (`parse.wit` 5.1) before reaching `msgd`'s state machine.
   - **Opaque store (`SLOT_OWN`) & `FLOW_ONLY` boot service (`950-KRN-0425`):** conversation logs (`conversations/*.log` + `*.idx`), `meta.log`, and ciphertext blobs (`blobs/<sha256>.blob`) live inside `msgd`'s private directory (`system/own/msgd`, or volatile `ram:system/own/msgd` on a live boot); configuration is read from a read-only scope of `data/msgd/` (`SLOT_VFS`). `init` starts `msgd.elf` automatically as a `FLOW_ONLY` boot service once `msgd.elf`, `data/msgd/config.json`, and a `netpolicy` listening grant (`listen msgd tcp <port>`) are all present (otherwise logging `[INIT] msgd NOT STARTED: …` once). As a boot image in `BOOT_SERVICES`, `msgd` is managed via `svc` rather than run as a shell program (`loader` refuses to launch boot services from `msh`).

What both servers provide:

- **No foreign account:** accounts exist on one server and are registered only with an invitation token created by the server's operator.
- **Signed Ed25519 + X25519 key bundle per account:** on registration, `msg` generates an `Ed25519` identity key pair and an `X25519` encryption prekey signed under `Ed25519` (64 secret bytes sealed in `keystore` on MIND Core, `000-NET-0045`). Sessions open by signing a one-time 32-byte server challenge with `Ed25519`.
- **Direct E2EE, up-to-32-member room E2EE, and E2EE small files (`<= 256 KiB`):**
  - Direct messages (`dm:<a>:<b>`) use ephemeral + static `X25519` + `HKDF-SHA256` + `ChaCha20-Poly1305` AEAD binding `"mmp/2"`, sender, recipient, and `client_id` in AAD, with UTF-8 text bounded to `<= 4096` bytes.
  - Symmetric 60-digit safety numbers (`12` groups of `5` digits) are computed symmetrically over both peers' canonical `(account, ed25519_pk, x25519_pk)` bundles, checked via `msg safety <peer>` and `msg verify <peer> <number>`, and shown in the full-screen `mind::tui` top bar (`TLS 1.3 | E2EE`, `TLS 1.3 | E2EE verified`, or `TLS 1.3 | E2EE KEY CHANGED!`).
  - Rooms (`#<room>`, up to 32 members) use per-sender symmetric `ChaCha20-Poly1305` keys wrapped individually to each member's signed `X25519` key (`room-key` envelope) and automatically rotated whenever room membership changes (`msg rooms create` / `msg rooms update`).
  - **Small files (`950-COM-0016`):** files of `1..=262144` bytes (`256 KiB` plaintext; `<= 262160` bytes ciphertext) are encrypted client-side with a fresh random 32-byte `ChaCha20-Poly1305` key and 12-byte nonce binding `("mmp/2-blob", sender, conversation_id)` in AAD, uploaded as raw ciphertext via `PUT /mmp/2/blobs/<sha256_hex>` (and fetched via `GET /mmp/2/blobs/<sha256_hex>`). The sanitized basename (`<= 128` UTF-8 bytes, stripping `/`, `\`, `..`, leading/trailing dots, NUL, and C0/C1/bidi controls, `MC-11.5`), MIME type, size, `blob_sha256`, `file_key`, `file_nonce`, and optional caption travel inside the E2EE message ciphertext — never in cleartext HTTP headers or server filenames. On download, `msg` verifies both `SHA-256` and the `ChaCha20-Poly1305` tag in memory before creating the destination file, writing zero partial bytes on tampering.
- **Crash-safe append-only opaque store:** framed append-only `.log` (`MMP2`) and binary `.idx` (`IDX2`) files per conversation plus atomic `.tmp` -> `.blob` ciphertext commits verified by SHA-256 before rename. An interrupted write loses at most that incomplete final record/blob and never reorders or corrupts earlier messages.
- **`mind::checkpoint` format 4 client persistence (`issues/313`, MC-6.11, MC-6.12):** on MIND Core, `msg` checkpoints each account's `inbox` (`last_event_id`) and verified peer-key SHA-256 digest in `SLOT_BLOCKSTORE` under `checkpoint/msg.<account>` (`CONTRACT = "msg"`, `VERSION = 1`, `SCHEMA = 1`, format 4 `Need` rebinding and concurrent epoch fencing), falling back to `SLOT_OWN` when `SLOT_BLOCKSTORE` is absent.
- **Offline delivery, idempotency (MC-6.6), and bounded retention:** duplicate `(sender, client_id)` sends and duplicate `PUT /mmp/2/blobs/<sha256>` uploads are stored once; messages and blobs stay until every member acknowledges `delivered`, then for the configured retention period (`30` days default).
- **Audit log without message text or filenames (MC-10.2, MC-10.3):** audit lines record server starts, invitations, registrations, sessions, blob sizes, limits, and refusals — never message text, filenames, or tokens.

## 2. Building and configuring `tools/msgd` on Linux

From a Linux host with the repository's Rust toolchain:

```bash
cargo build --release --manifest-path tools/msgd/Cargo.toml
```

The binary is placed at `tools/msgd/target/release/msgd`. Off loopback (`127.0.0.1` / `::1`), `tools/msgd` refuses to start without `--cert` and `--key` and serves **TLS 1.3 only**, using ECDSA P-256 or Ed25519 server keys (`--allow-rsa` exists only for test certificates):

```bash
openssl req -x509 -newkey ec -pkeyopt ec_paramgen_curve:P-256 -nodes \
    -keyout msgd.key -out msgd.pem -days 365 \
    -subj "/CN=msg.example.net" \
    -addext "subjectAltName=DNS:msg.example.net" \
    -addext "extendedKeyUsage=serverAuth" \
    -addext "basicConstraints=critical,CA:FALSE"
chmod 600 msgd.key
```

At startup `tools/msgd` prints its SubjectPublicKeyInfo SHA-256 fingerprint (`MSGD: TLS 1.3, THE KEY'S SPKI SHA-256 <64-hex>`), which a MIND Core client can pin with `msg register ... --pin <64-hex>`. `tools/msgd` watches `--cert` and `--key` every 10 seconds (`httpd::tls::Reloading`) so atomic `mv` renewals take effect without downtime.

Optional `<DATA_DIR>/msgd.conf` settings (with their defaults):

```text
# Per-account rate and daily volume limits (2 MiB/day default covers text + 256 KiB E2EE files)
messages_per_minute  30
bytes_per_day        2097152

# Session and challenge lifetimes
sessions_per_account 4
session_lifetime_s   3600
challenge_lifetime_s 60

# Invitations and retention after all members acknowledge delivery
invites_max_active   64
retention_days       30
```

When an account hits a limit, `msgd` refuses the request with HTTP `429` (or `413` for a file over `256 KiB`, `403` for a used/expired invitation) and a JSON `ErrorResponse` naming the exact limit (`rate_limit`, `byte_limit`, `session_limit`, `invite_limit`, `too_large`).

## 3. Running native `msgd.elf` on MIND Core (`950-COM-0017`, `950-KRN-0425`)

On a MIND machine with a public address, place `data/msgd/config.json` on the boot volume (including any initial one-time or bounded-use `"invites"`) and grant `msgd` a listening port in `netpolicy.txt`:

```json
{
  "port": 443,
  "messages_per_minute": 30,
  "bytes_per_day": 2097152,
  "sessions_per_account": 4,
  "retention_days": 30,
  "invites": [
    {"token": "inv-replace-with-random-token", "max_uses": 1}
  ]
}
```

```text
# netpolicy.txt listening grant for native msgd
listen msgd tcp 443
```

`init` starts `msgd.elf` automatically as a `FLOW_ONLY` boot service (`950-KRN-0425`, configurable in `data/services.txt`, needing `netpolicy`, `tls`, and `parse`) with a read-only `data/msgd/` scope in `SLOT_VFS`, its private `SLOT_OWN` state directory (`system/own/msgd`, or `ram:system/own/msgd` on a live boot), its `netpolicy` flow grant in `SLOT_NETWORK`, `SLOT_PARSE`, and a server-role `SLOT_TLS` client without `BADGE_TLS_NO_DEVICE` (`tls.wit` 2.0 `listen`/`accept`/`served`, with `keystore` signing handshakes using the device key; `tls cert` prints the served device certificate). Invitation tokens in `config.json` are consumed once up to `max_uses` and are never printed to `dmesg` (`MC-10.3`).

## 4. Using `msg` (CLI, full-screen `wm` TUI, and graphical pixel-window `--gui`) for E2EE messages and small files

Ensure `netpolicy.txt` on the client machine grants `msg` a flow to your server's host and port alone (`MC-11.6`):

```text
msg msg.example.net tcp 443 3600 8388608
```

Console commands:

```text
msg register https://msg.example.net:443 alice --invite-file invite-alice.txt
msg safety bob
msg verify bob "<60-digit safety number>"
msg send bob "Hello from MIND Core"
msg send-file bob ram:report.txt --caption "boot diagnostics"
msg read alice
msg save-file alice 2 ram:saved-report.txt
msg rooms create core bob charlie
msg send-file #core ram:summary.txt
msg checkpoint
```

In full-screen `mind::tui` mode (`msg` invoked with no subcommand inside `wm`):
- File attachments appear as `[file <name>, <size>, E2EE]`;
- Type `/send <path> [caption]` in the compose bar and press `Enter` to encrypt and upload a file (`<= 256 KiB`) within `msg`'s granted scope;
- Press `d` on a conversation containing an attachment to download, verify (`SHA-256` + `ChaCha20-Poly1305`), and save it into `msg`'s `SLOT_OWN` directory under `downloads/<seq>_<sanitized_name>`.

In graphical pixel-window mode (`msg [--account <name>] --gui [--size WxH]` inside `wm`, `950-COM-0019`):
- Opens a `Kind::Pixels` graphical window (`704x432` default, resizable up to screen bounds and adaptive to single-column portrait `< Chats` / `Conversation` mode when `width < 480`) while dropping `SLOT_FILE` at startup (`MC-3.1`);
- **Left sidebar:** server/account header, `[+]` open-chat button (`o`), and conversation/room cards with unread count pill badges and pointer left-click / mouse-wheel selection;
- **Right conversation pane:** semantic E2EE trust pill (`E2EE`, `E2EE verified` with symmetric safety-number preview and click-to-expand 60-digit banner, or crimson `KEY CHANGED!` pill + full-width warning banner on peer X25519 key change, `MC-12.3`), inline `[Find]` (`/` or `Ctrl+F`) search bar with `[<]`/`[>]`/`[x]`, left-aligned incoming vs right-aligned outgoing message bubbles with `[delivered]`/`[read]` marks, `[file <name>, <size>, E2EE]` attachment cards with clickable `[Save]` button (and `d` shortcut) saving into `SLOT_OWN` `downloads/<seq>_<sanitized_name>`, and bottom compose box (`Enter` or clickable `[Send]` sends; `Shift+Enter` inserts newline; `/send <path> [caption]` attaches). Untrusted peer text and filenames are rendered strictly as sanitized glyph data (`MC-11.5`).

## 5. Explicit `mmp/2` transition and version refusal (MC-12.4)

Both `tools/msgd` and native `msgd.elf` serve `/mmp/2/*` alone, require `"version": "mmp/2"` in every JSON message, and use `MMP2`/`IDX2` store headers. Superseded `/mmp/1/*` requests, `"version": "mmp/1"` payloads, and `MMP1` store files are refused explicitly by name (`"mmp/1 is superseded by mmp/2 (MC-12.4)"`) rather than silently translated (`AGENTS.md` §3; `MC-12.4`).
