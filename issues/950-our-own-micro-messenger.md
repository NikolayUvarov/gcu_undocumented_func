# 950 — Our own micro messenger: a server and a client, `msg`, in the console and full screen

**Type:** main task, communication clients · **Owner:** `COM` (confirmed by the maintainer, 2026-10-25; taken by Antigravity on `agy/COM-clients`, 2026-12-11) · **Priority:** P2 · **Status:** in progress (stages 0–4 `mmp/2` E2EE + `<= 256 KiB` E2EE small files + `init`-started native MIND Core `msgd.elf` boot service + graphical pixel-window `msg --gui` in `wm` + `mind::checkpoint` format 4 `inbox` verified in QEMU on x86_64 and aarch64, 2026-12-30) · **Blocked by:** hardware run on a named PC/server and MIND machine (MC-12.1) · **Roadmap:** track G (user services), track D (session parsers), track B (checkpoints) · **Constitution:** MC-3.1, MC-3.8, MC-6.6, MC-6.11, MC-6.12, MC-10.3, MC-11.4, MC-11.5, MC-11.6, MC-11.9, MC-11.11, MC-12.1, MC-12.3, MC-12.4

**Recorded by:** the kernel session, 2026-10-25, at the maintainer's request: "our own micro messenger with a server, the minimal functions of exchanging messages, for the text and console modes". Part of [docs/communications-and-agents.md](../docs/communications-and-agents.md).

## Problem

- **Telegram (253) and the others are someone else's services:** their terms, their accounts, their servers.
- **A messenger of our own:**
  - lets two MIND machines, or a MIND machine and a person at a PC, exchange messages through a server the owner runs;
  - needs no foreign account;
  - is small enough to be read whole and tested whole.
- **It is also a test of the platform's client stack end to end:** TLS, HTTP with SSE, flow grants, a program's own directory and secrets, `mind::tui`.

## What it does, and what it does not (stage 1)

- **It does:**
  - accounts on one server, made with an invitation the server's owner gives;
  - contacts by name;
  - messages between two accounts, and small rooms (up to 32 members);
  - text only, UTF-8, at most 4096 bytes a message;
  - delivery to an account that is offline when it comes back;
  - the history of a conversation;
  - "delivered" and "read" marks.
- **It does not, in stage 1:**
  - files and media;
  - edits and deletions;
  - calls;
  - federation between servers;
  - **end-to-end encryption.** In stage 1 the connection is TLS, and the server's owner can read the messages. This is stated wherever the program describes itself (MC-12.3); stage 4 is end-to-end encryption.

## Plan

### 0. The protocol, `mmp` 1

- **A crate of its own,** `mmp/` (`no_std` with `alloc`): the messages, their JSON encoding, their limits and checks. The client, the server, the host tests and the fuzzers share it, as `linkproto` is shared.
- **Over HTTPS (TLS 1.3),** on 000-NET-0047's HTTP client:
  - `POST /mmp/1/register`: a name, a public key, an invitation;
  - `POST /mmp/1/session`, then `POST /mmp/1/session/answer`: the server's challenge signed with the account's key, for a session token with a stated lifetime;
  - `POST /mmp/1/messages`:
    - the addressee (an account or a room), the text, and a client's ID;
    - a message sent again with the same client's ID is stored once (MC-6.6);
  - `GET /mmp/1/events?after=<id>`: Server-Sent Events of messages and marks, with long polling for a client that cannot hold a stream;
  - `POST /mmp/1/marks`: delivered or read, up to an ID;
  - `GET /mmp/1/history`: a conversation's messages before an ID, a page at a time;
  - `GET` and `POST /mmp/1/contacts`; `POST /mmp/1/rooms`, and their members.
- **Order:** the server numbers the messages of a conversation in order. The clients show them by that number, not by their clocks.
- **The version** is in the path. A change of the protocol is `mmp/2`, with the older one refused by name (AGENTS.md, section 3; MC-12.4).
- **The account's key** is Ed25519, made by the client:
  - its private half in `keystore` (000-NET-0045);
  - until that lands, in the program's own directory (000-KRN-0170), with that limit stated.
- **The server's identity:** its certificate under `tlsroots.pem` (000-NET-0046), or its key pinned in the client's configuration, as the updater pins its server.

### 1. The server, `msgd`

- **A host program** in Rust (`tools/msgd/`, as `tools/mindlink` is), for Linux, run by the owner on a machine with a public address or on the local network.
- **Its configuration:** the address to listen on, its certificate and key files, the invitations, the limits.
- **Its store:** one directory, append-only files per conversation with an index, written so that a cut loses at most the last message and never a stored one's order.
- **Kept:** messages stay until every member has them, then for a stated time (30 days by default), then they go.
- **Limits:** per account (messages per minute, bytes per day), for invitations, for sessions. A refusal says which limit.
- **Its log:** sessions, refusals and limits, never a message's text.
- **A guide:** how to run it, make an invitation, renew the certificate (`docs/communications/msgd.md`, English and Russian).

### 2. The console client, `msg`

- `msg register <server> <name> --invite-file <path>`;
- `msg send <to> <text>`, or the text from the console when it is `-`;
- `msg read [<peer>] [--follow]`;
- `msg contacts`, `msg add <name>`;
- `msg wait`: until a message comes, for scripts. A hardware test can report through it, as through `tgtxt`.
- **Exit statuses** stated for scripts.
- **Authority:**
  - a flow grant for the server's host and port only (MC-11.6);
  - the shell's TLS client with `BADGE_TLS_NO_DEVICE`;
  - its own data directory (000-KRN-0170): settings, the last event's ID, a cache of the history;
  - its key in `keystore`.
  - Nothing else.
- **Parsing:** what the server sends is parsed in a parser session that holds nothing else (MC-11.11). A message's text is data, never an instruction (MC-11.5).

### 3. The full-screen client: `msg` with no arguments

- **On `mind::tui`,** in the console and in a `wm` window:
  - the list of conversations, with unread counts;
  - a conversation's messages, newest at the bottom, with names, times and the "delivered" and "read" marks;
  - a line to write in (Enter sends; Shift+Enter is a new line);
  - search in a conversation.
- **Shared with `tgtxt`'s screen:** the same widgets and the same layout code.
- **Characters the 8x16 font cannot draw** show as their code, as in 253.

### 4. Later

- **End-to-end encryption:**
  - for two accounts: X25519 and ChaCha20-Poly1305, keys checked by a number both sides compare;
  - for rooms: MLS (RFC 9420) or a simpler scheme the maintainer chooses.
  - The server then stores only what it cannot read.
- **Small files**, through the same store, with a stated size limit.
- **`msgd` as a MIND service,** for a MIND machine with a public address.
- **A graphical face** in a `wm` window, with the graphical stage of the plan.

## Acceptance criteria

- **Stage 0, the protocol:**
  - host tests of every message's encoding, its limits and its refusals;
  - a fuzz target for the decoders (`ASR`'s harness).
- **Stage 1, the server:**
  - host tests of its store: a cut at every write leaves no lost or reordered message;
  - the limits, the invitations, a message sent twice stored once;
  - the session's challenge.
- **Stage 2, the console client:**
  - a QEMU suite, x86 and aarch64, that starts the real `msgd` on the host with the suite's test CA;
  - two accounts exchange messages, one of them offline in between, with history and marks;
  - a refused certificate;
  - a host the client has no grant for;
  - a message over 4096 bytes refused.
- **Stage 3, the full-screen client:** the same suite drives the screen through keys and reads it back.
- **On the maintainer's machines:** `msgd` on a PC or a server, and `msg` on a MIND machine, named with their configurations (MC-12.1).

## Progress (2026-12-20)

- **Stage 0 (`mmp` protocol crate) — done** ([950-COM-0001](../issues-done/950-COM-0001-mmp-protocol-crate.done), upgraded to `mmp/2` in [950-COM-0014](../issues-done/950-COM-0014-mmp2-e2ee-and-checkpoint-inbox.done)): `mmp/` (`#![no_std]` + `alloc`, `#![forbid(unsafe_code)]`) with strict bounds (UTF-8 <= 4096 B, rooms <= 32 members), explicit refusal of superseded `mmp/1` by name (`MC-12.4`), Ed25519 challenge signatures, `X25519` + `HKDF-SHA256` + `ChaCha20-Poly1305` direct and room E2EE, symmetric 60-digit safety numbers, SSE framing, `json::tree` from `parse.wit` tokens (`MC-11.11`), unit tests, deterministic decoder fuzzing (14,000 inputs), and bare-metal `no_std` builds in `scripts/host_tests.sh`. Continuous fuzz harness registration requested of `ASR`.
- **Stage 1 (`tools/msgd` host server and guides) — done** ([950-COM-0002](../issues-done/950-COM-0002-msgd-server.done), upgraded to `MMP2` opaque store in [950-COM-0014](../issues-done/950-COM-0014-mmp2-e2ee-and-checkpoint-inbox.done)): crash-safe framed append-only per-conversation opaque ciphertext store and binary `.idx` index (cut-tested at every byte offset, `MMP1` refused by name `MC-12.4`), `(sender, client_id)` idempotency (`MC-6.6`), retention after all recipients acknowledge delivery (30 days default), per-account rate/byte/session/invite limits, TLS 1.3 serving, `GET /mmp/2/keys`, room membership updates, SSE and long-poll events, audit log without message text (`MC-10.2`, `MC-10.3`), and bilingual v2.2 guides ([docs/communications/msgd.md](../docs/communications/msgd.md), [msgd_RU.md](../docs/communications/msgd_RU.md)).
- **Stage 2 (`msg` console client) — done** ([950-COM-0003](../issues-done/950-COM-0003-msg-console-client.done)): `msg/` built for `x86_64` and `aarch64` with minimal authority, isolated `mind::parse::Session` (`MC-11.11`), `keystore` secrets (`Ed25519` + `X25519` identity and `RoomKeyRing`), `mind::checkpoint` format 4 `inbox` persistence (`313`), registered in the CI gate ([000-KRN-0364](../issues-done/000-KRN-0364-the-communication-clients-in-the-gate.done)), verified end to end in QEMU on both `x86_64` and `aarch64` (`--suites msg`), and verified live on real hardware (`2026-12-30`, `tools/msgd` on `LEG9` `https://192.168.2.222:8724` <-> `msg.elf` on Apple MacBook Pro A1398 `mind-core-i7-3615qm` `192.168.2.100`, release `202612130732` at `e1dca78729d1`: `mmp/2` E2EE message + `12,344`-byte E2EE file exchange, `[delivered]` and `[read]` marks, and `0` plaintext/filename bytes on `msgd`, report SHA-256 `5772e3baf81328982c3c8eeb918e9510f394ccb5617e33c869416ccbbb37ea6c`, [docs/boards/macbook-pro-a1398.md](../docs/boards/macbook-pro-a1398.md), `MC-12.1`).
- **Stage 3 (`msg` full-screen TUI) — in progress** ([950-COM-0009](950-COM-0009-msg-fullscreen-tui.md)): protocol-agnostic `ChatScreen` (`msg/src/tui.rs`) on `mind::tui` (`msg` with no subcommand, dropping `SLOT_WINDOW` on CLI commands) with `E2EE` / `E2EE verified` / `E2EE KEY CHANGED!` status badge, unread counts, scrollable newest-at-bottom history, sender names, timestamps, `[delivered]`/`[read]` marks, `/` search, `<U+XXXX>` glyph fallback, and `Shift+Enter` multi-line compose; verified in `tests/msg_host.rs` and QEMU `--suites msg` inside `wm` on both `x86_64` and `aarch64`; named real-machine run (`MC-12.1`) remains.
- **Stage 4 (`mmp/2` E2EE + `mind::checkpoint` format 4 `inbox`) — done** ([950-COM-0014](../issues-done/950-COM-0014-mmp2-e2ee-and-checkpoint-inbox.done)): direct `X25519` + `ChaCha20-Poly1305` E2EE, symmetric 60-digit safety numbers (`msg safety` / `msg verify`), 32-member room sender-key E2EE rotated on membership change, opaque ciphertext storage on `msgd` (`0` plaintext bytes on disk), and `mind::checkpoint` format 4 `inbox` + peer-key digest persistence with concurrent epoch fencing (`MC-6.12`) verified on host and QEMU `x86_64` & `aarch64`.
- **Stage 4 (E2EE small files `<= 256 KiB`) — done** ([950-COM-0016](../issues-done/950-COM-0016-mmp2-e2ee-small-files.done)): `ChaCha20-Poly1305` encrypted file blobs (`1..=262_144` bytes plaintext, `PUT`/`GET /mmp/2/blobs/<sha256>`), sanitized attachment metadata sealed inside the E2EE message ciphertext (`0` cleartext filenames/MIME/file keys on server), atomic `.tmp` -> `.blob` crash-safe store with SHA-256 pre-commit verification, `msg send-file` / `msg save-file`, and full-screen `wm` TUI `[file <name>, <size>, E2EE]`, `/send <path>`, and `d` download verified on host and QEMU `x86_64` & `aarch64`.
- **Stage 4 (`msgd` as a native MIND Core boot service) — in progress** ([950-COM-0017](950-COM-0017-native-msgd-service-on-mind-core.md), [950-KRN-0425](../issues-done/950-KRN-0425-msgd-as-a-boot-service.done)): `#![no_std]` `msgd/` (`msgd.elf`, built for `x86_64` and `aarch64`) started automatically by `init` as a `FLOW_ONLY` boot service (Handoff 54) once `data/msgd/config.json` and a `netpolicy` listening grant hold, serving `/mmp/2/*` over server-role `SLOT_TLS` (`keystore` device-key signatures), `SLOT_PARSE` (`MC-11.11`), `SLOT_OWN` (`system/own/msgd`, or `ram:system/own/msgd` on a live boot), and read-only `data/msgd/`; verified in `mmp/tests/native_msgd.rs`, `boot_abi_host`, `services_host`, and end-to-end inside QEMU `--suites msg` on `x86_64` and `aarch64`; public-address hardware run (`MC-12.1`) remains.
- **Stage 4 (graphical pixel-window face `msg --gui` in `wm`) — done** ([950-COM-0019](../issues-done/950-COM-0019-msg-graphical-window-in-wm.done), 2026-12-30): `#![forbid(unsafe_code)]` `msg/src/gui.rs` (`Kind::Pixels` window in `wm`, `704x432` default, adaptive two-pane desktop split and `< Chats` / `Conversation` portrait drawer for `width < 480`), semantic `E2EE` / `E2EE verified` (with safety number) / crimson `KEY CHANGED!` pill + warning banner (`MC-12.3`), left/right incoming & outgoing message cards with `[delivered]`/`[read]` marks, `[file <name>, <size>, E2EE]` `[Save]` cards writing strictly into `SLOT_OWN` `downloads/` (`SLOT_FILE` dropped, `MC-3.1`, `MC-11.5`), inline `[Find]` search bar, and multi-line `Shift+Enter` compose + `[Send]`; verified in `tests/msg_gui_host.rs` and QEMU `"the communication clients and the agents"` on `x86_64` and `aarch64`, with bilingual v2.3 guides ([docs/communications/msgd.md](../docs/communications/msgd.md), [msgd_RU.md](../docs/communications/msgd_RU.md)).

## Related

[253](253-telegram-and-whatsapp-text-client.md), [000-KRN-0170](../issues-done/000-KRN-0170-a-programs-own-data-directory.done), [000-NET-0045](../issues-done/000-NET-0045-secrets-per-program-in-keystore.done), [000-NET-0046](000-NET-0046-public-root-certificates.md), [000-NET-0047](../issues-done/000-NET-0047-http-for-api-clients.done), [000-NET-0049](../issues-done/000-NET-0049-a-flow-grant-asked-at-run-time.done), [800](800-mind-link.md) (`linkproto`, the shared crate's pattern).
