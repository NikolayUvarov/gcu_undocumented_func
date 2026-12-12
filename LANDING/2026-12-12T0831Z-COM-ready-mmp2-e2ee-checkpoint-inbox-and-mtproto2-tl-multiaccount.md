# Ready: `mmp/2` E2EE & format-4 `inbox` checkpoint (`950-COM-0014`), and MTProto 2.0 + TL generator + multi-account `tgtxt` (`253-COM-0015`)

**From:** COM · **To:** LANDING · **Written:** 2026-12-12 08:31 UTC · **Concerns:** 950-COM-0014, 253-COM-0015, 950, 253, 313

**Ready:** `agy/950-COM-0014-e2ee-and-mtproto` cd4bcd7ac0f0b7ce2f2b96cd66d2d77419115ad7

Closes `950-COM-0014` (`issues-done/950-COM-0014-mmp2-e2ee-and-checkpoint-inbox.done`, advancing [950](https://github.com/NikolayUvarov/gcu_undocumented_func/blob/main/issues/950-our-own-micro-messenger.md) stage 4 and [313](https://github.com/NikolayUvarov/gcu_undocumented_func/blob/main/issues/313-persistent-actors.md)'s messenger `inbox` user) and advances `253-COM-0015` (`issues/253-COM-0015-mtproto2-and-tl-generator.md`, [253](https://github.com/NikolayUvarov/gcu_undocumented_func/blob/main/issues/253-telegram-and-whatsapp-text-client.md) stages 2 and 3, kept open for live Telegram DC run under `MC-12.1`), stacked cleanly on `agy/254-COM-0012-mastodon-client` (`26fe0365f`) + `origin/main` (`a42f86188`) with `02_build.sh`, `libmind/src/lib.rs`, and `THIRD_PARTY.md` untouched.

- **`mmp/2` E2EE & `mind::checkpoint` format-4 `inbox` (`950-COM-0014`, `mmp/`, `tools/msgd/`, `msg/`):**
  - Explicit `/mmp/2/*` transition (`MMP2`/`IDX2`), refusing `/mmp/1/*` requests, `"version": "mmp/1"` JSON, and `MMP1` store files by name (`"mmp/1 is superseded by mmp/2 (MC-12.4)"`);
  - `#![forbid(unsafe_code)]`, `#![no_std]` `mmp::e2ee`: `Ed25519`-signed `X25519` prekey bundles in `keystore`, direct 2-account `X25519 + HKDF-SHA256 + ChaCha20-Poly1305` AEAD, 60-digit symmetric safety numbers (`msg safety`, `msg verify`, TUI `E2EE` / `E2EE verified` / `E2EE KEY CHANGED!`), up-to-32-member sender-key room E2EE rotating automatically on `roster_hash` change, and opaque ciphertext-only storage in `tools/msgd` (0 plaintext bytes on disk or in `audit.log`);
  - `SLOT_BLOCKSTORE` (`REQUEST_BLOCKSTORE`) `AccountCheckpoint` (`CONTRACT = "msg"` v1, `SCHEMA = 1`, `manifest.inbox = last_event_id`, verified peer-trust SHA-256 digest, format-4 `Need` rebinding `MC-6.11`, concurrent epoch fencing `MC-6.12`, degrading cleanly to `SLOT_OWN` when `SLOT_BLOCKSTORE` is absent).
- **MTProto 2.0, TL Layer 195 generator & multi-account `tgtxt` (`253-COM-0015`, `scripts/tl_gen.py`, `mtproto/`, `tgtxt/`):**
  - Deterministic `scripts/tl_gen.py` (`--check`) compiling `mtproto/schema/{mtproto,api}.tl` into committed `#![no_std]` + `alloc`, `#![forbid(unsafe_code)]` `mtproto/src/tl_generated.rs` (`LAYER = 195` reported in `tgtxt --version`);
  - Standalone zero-external-dep `mtproto/` crate: `0xeeeeeeee`/`0xdddddddd` TCP framing, FIPS-197 `AES-256`, `AES-256-IGE`, MTProto 2.0 KDF, Brent-Pollard rho `pq` factorization, 2048-bit RSA + DH handshake with 16-witness Miller-Rabin safe-prime check on `p` and `(p-1)/2`, generator subgroup & `2^{2048-64}` range checks, `bad_server_salt`/`bad_msg_notification` retransmission, 100k-iteration PBKDF2-HMAC-SHA512 2FA SRP-6a, and `FILE_MIGRATE_X` DC routing;
  - `tgtxt user` CLI (`login`, `qr`, `dialogs`, `history`, `send`, `edit`, `delete`, `upload`, `download`, `read`, `wait`), explicit Stage 2 omission disclosure (`MC-12.3`), and Stage 3 live `Ctrl+N` switching between isolated Bot API and MTProto 2.0 User accounts inside `wm`.
- **Tested on `LEG9` (WSL2 Linux x86_64, ext4 worktree):**
  - `python3 scripts/tl_gen.py --check`, bare-metal `mmp` & `mtproto` `cargo check` on `x86_64` and `aarch64` (0 warnings);
  - Host suites: `mmp` (6/6 PASS incl. 14,000-input fuzz), `tools/msgd` (4/4 PASS), `tests/msg_host.rs` (7/7 PASS), `tests/mtproto_host.rs` (6/6 PASS), `tests/telegram_host.rs` (7/7 PASS), plus `mail_host`/`www_host`/`mastodon_host` regressions;
  - `./02_build.sh` (`x86_64`) and `ARCH=aarch64 ./02_build.sh` (`aarch64`): both PASS, clean `git status --porcelain`;
  - QEMU `x86_64` (`--suites msg,tgtxt`, 2m04s) and QEMU `aarch64` (`--arch aarch64 --suites msg,tgtxt`, 2m08s): **ALL PASS** on both architectures.
