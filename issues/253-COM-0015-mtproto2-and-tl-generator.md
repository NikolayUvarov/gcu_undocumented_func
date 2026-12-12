# 253-COM-0015 — MTProto 2.0 User API (`mtproto/`), host TL schema generator (`scripts/tl_gen.py`), and multi-account `Ctrl+N` switching in `tgtxt`

**Type:** task, communication clients · **Owner:** `COM` / Antigravity · **Priority:** P2 · **Status:** in progress (host tests and QEMU `x86_64` & `aarch64` against `tests/mtproto_stub.py` passed, 2026-12-12) · **Blocked by:** live Telegram test-DC / maintainer `api_id` hardware run (`MC-12.1`) · **Roadmap:** tracks G, D ([253](253-telegram-and-whatsapp-text-client.md) Stages 2–3) · **Constitution:** MC-3.1, MC-10.3, MC-11.5, MC-11.6, MC-11.9, MC-11.11, MC-12.1, MC-12.3

## Problem

- Stage 1 of [253](253-telegram-and-whatsapp-text-client.md) (`253-COM-0006`, `253-COM-0007`, `253-COM-0010`) implemented the HTTPS + JSON Telegram Bot API, which sees only chats a bot belongs to and cannot log in as a regular Telegram user.
- Stage 2 requires a `#![no_std]` + `alloc` binary MTProto 2.0 TCP stack (`AES-256-IGE`, `SHA-256` KDF, 2048-bit RSA + Diffie-Hellman authorization-key creation with all mandatory client checks, 2FA SRP-6a cloud password, `FILE_MIGRATE_X` DC routing, and a deterministic host TL schema generator for one named layer reported in `tgtxt --version`), and Stage 3 requires holding multiple bot and user accounts simultaneously with isolated per-account directories/secrets and live `Ctrl+N` switching in `mind::tui`.

## Plan

1. **Host TL Schema Generator & Committed Layer 195 Types (`scripts/tl_gen.py`, `mtproto/schema/{mtproto,api}.tl`, `mtproto/src/tl_generated.rs`):**
   - Generate `#![no_std]` + `alloc`, `#![forbid(unsafe_code)]` Rust types, IEEE CRC32 constructor IDs, and 4-byte-aligned TL serializers/deserializers (`int`, `long`, `int128`, `int256`, `Bool`, padded `bytes`/`string`, `Vector<T>`, `flags.N?Type`), verified via `python3 scripts/tl_gen.py --check` and printed in `tgtxt --version` (`layer 195`).
2. **Standalone Zero-External-Dep `mtproto/` Crate (`#![no_std]` + `alloc`, `#![forbid(unsafe_code)]`):**
   - Intermediate (`0xeeeeeeee`) and padded-intermediate (`0xdddddddd`) TCP framing (`transport.rs`);
   - FIPS-197 `Aes256`, `AES-256-IGE`, `SHA-1` (solely for MTProto DH inner blocks & `auth_key_id`), `SHA-256` `msg_key` & `(aes_key, aes_iv)` KDF (`x = 0` / `x = 8`), and `SHA-512` + `PBKDF2-HMAC-SHA512` (`crypto.rs`);
   - Arbitrary-precision `BigUint`, Brent-Pollard rho `pq` factorization, 16-witness Miller-Rabin safe-prime check (`p` and `(p-1)/2`), generator quadratic-residue subgroup checks, `2^{2048-64} < g_a, g_b < p - 2^{2048-64}` safety-margin checks, server clock-skew check, `DhHandshake`, and 2FA SRP-6a `compute_srp_password_check` (`bignum.rs`, `handshake.rs`);
   - Encrypted session engine (`EncryptedSession`, `session.rs`): monotonic `msg_id % 4 == 0`, server odd `msg_id` parity check, content/service `seq_no`, `msgs_ack`, `msg_container`, `bad_server_salt` & `bad_msg_notification` automatic RPC re-queueing, and `FILE_MIGRATE_X` / `FLOOD_WAIT_X` / `SESSION_PASSWORD_NEEDED` classification.
3. **`tgtxt/` Stage 2 User Mode & Stage 3 Multi-Account (`Ctrl+N`):**
   - `tgtxt user` subcommands (`login`, `qr`, `dialogs`, `history`, `send`, `edit`, `delete`, `upload`, `download`, `read`, `wait`) and `tgtxt accounts` / `tgtxt --version`, explicitly disclosing Stage 2 omissions (`secret chats`, `calls`, `stories`, `channel administration`, `MC-12.3`) and refusing raw secrets on argv (`MC-10.3`, `MC-11.9`);
   - Per-account isolated directories `accounts/<name>/` in `SLOT_OWN` and per-account `keystore` secrets (`tg.<name>`, `mt.<name>`, `md<dc>.<name>`), with live `Ctrl+N` switching between Bot API and MTProto 2.0 User accounts inside `wm` (zeroing previous bot tokens in memory on switch).
4. **Verification (`tests/mtproto_host.rs`, `tests/mtproto_stub.py`, QEMU `--suites tgtxt`):**
   - Host test vectors (FIPS-197 AES-256, OpenSSL AES-256-IGE, MTProto 2.0 KDF, TL serialization, byte-by-byte transport cuts, mandatory DH rejection checks, 2FA SRP-6a, and live TCP round-trip against `tests/mtproto_stub.py`);
   - QEMU `--suites tgtxt` on `x86_64` and `aarch64` against both `tests/telegram_bot_stub.py` and `tests/mtproto_stub.py`, including 2FA SRP-6a login, `bad_server_salt` retry, `FILE_MIGRATE_3` secondary-DC routing, and live `Ctrl+N` Bot<->MTProto account switching in `wm`.

## Acceptance criteria

- `python3 scripts/tl_gen.py --check`, `tests/mtproto_host.rs`, and `tests/telegram_host.rs` pass, and `mtproto` + `tgtxt` compile cleanly for `x86_64-unknown-none` and `aarch64-unknown-none-softfloat`.
- QEMU `--suites tgtxt` passes on both `x86_64` and `aarch64`, verifying binary MTProto 2.0 handshake, 2FA SRP-6a login, QR token export, `bad_server_salt` automatic retransmission, send/edit/upload/download, `FILE_MIGRATE_3` DC routing, `Ctrl+N` multi-account switching in `wm`, and zero secret leakage.
- Live session against Telegram's public test data centre (and maintainer's own `api_id` if desired) recorded on a named maintainer machine (`MC-12.1`).

## Progress (2026-12-12)

- **Code, host vectors, and QEMU `x86_64` & `aarch64` end-to-end verification — done:**
  - `scripts/tl_gen.py` (`--check` passing) + `mtproto/schema/{mtproto,api}.tl` (Layer 195) + committed `mtproto/src/tl_generated.rs`;
  - `mtproto/` zero-external-dep `#![no_std]`, `#![forbid(unsafe_code)]` crate (`tests/mtproto_host.rs` `6/6` passed, including FIPS-197 / OpenSSL IGE / MTProto 2.0 KDF vectors, byte-by-byte framing cuts, mandatory DH safe-prime/generator/range rejections, 100k-iteration PBKDF2-HMAC-SHA512 2FA SRP-6a, and live TCP round-trip against `tests/mtproto_stub.py`);
  - `tgtxt/` (`cli.rs`, `mt_client.rs`, `main.rs`) + `tests/telegram_host.rs` (`7/7` passed) + `tests/mtproto_stub.py` + QEMU `--suites tgtxt` passed on both `x86_64` and `aarch64` (including live `Ctrl+N` switching between MTProto 2.0 `@alice_mt` and Bot API `@mind_qemu_bot` in `wm`);
  - Bilingual guides updated ([docs/communications/tgtxt.md](../docs/communications/tgtxt.md), [tgtxt_RU.md](../docs/communications/tgtxt_RU.md)).
- **Remaining (`MC-12.1`):** session against Telegram's external test data centre / maintainer `api_id` on a named maintainer machine, plus `KRN` CI network-group registration.

## Related

[253](253-telegram-and-whatsapp-text-client.md), [253-COM-0006](../issues-done/253-COM-0006-telegram-bot-api-module.done), [253-COM-0007](253-COM-0007-tgtxt-console-client.md), [253-COM-0010](253-COM-0010-tgtxt-fullscreen-tui.md).
