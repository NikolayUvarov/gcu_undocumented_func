# 950-COM-0003 — The MIND Core console client, `msg`, and its QEMU end-to-end suite against `msgd`

**Type:** program (MIND Core, `no_std`) · **Owner:** communication clients track (`COM`) · **Priority:** P2 · **Status:** in progress (2026-12-30) · **Blocked by:** owner `netpolicy` line `msg <HOST_LAN_IP> tcp <PORT>` on `mind-core-i7-3615qm` and owner permission for LAN `tools/msgd` ([950](950-our-own-micro-messenger.md), [docs/boards/macbook-pro-a1398.md](../docs/boards/macbook-pro-a1398.md), harness [650-DEV-0021](../issues-done/650-DEV-0021-hardware-cable-verification-harness.done) / [650-DEV-0023](../issues-done/650-DEV-0023-cable-harness-nopolicy-wsl-and-handle-fixes.done), MC-12.1) · **Main task:** [950](950-our-own-micro-messenger.md), stage 2 · **Roadmap:** track G (user services), track D (session parsers) · **Constitution:** MC-3.1, MC-6.6, MC-10.3, MC-11.5, MC-11.6, MC-11.9, MC-11.11, MC-12.1, MC-12.3, MC-12.4

## Problem

MIND Core needs the console micro-messenger client `msg` ([950](950-our-own-micro-messenger.md), stage 2) so users and scripts on a MIND machine can register an account, manage contacts and rooms, send and read messages, follow live events over SSE, and wait for incoming messages in scripts — exercising TLS 1.3, flow grants, per-program `keystore` secrets, own data directories and isolated `parse` sessions end to end.

## Plan

- **`msg/`** (`#![no_std]`, `#![no_main]`), registered in `02_build.sh` (and built for both `x86_64-unknown-none` and `aarch64-unknown-none-softfloat` via `scripts/build_aarch64.sh`):
  - **Commands:**
    - `msg register <server> <name> --invite-file <path> [--pin <spki-sha256>]`
    - `msg send <to> (<text|-> | --text-file <path>) [--client-id <id>]` (`<to>` is `<account>` or `#<room>`; `-` reads piped/console input)
    - `msg read [<peer|#room>] [--follow]`
    - `msg contacts` and `msg add <name>`
    - `msg rooms` and `msg rooms create <room> [<member>...]`
    - `msg wait [--peer <peer|#room>] [--timeout <sec>]`
    - `--account <name>` for holding multiple accounts on one machine, `--help` with documented exit statuses and the Stage 1 disclaimer that transport is TLS 1.3 without end-to-end encryption (MC-12.3).
  - **Minimal authority (`MC-3.1`, `MC-11.6`, `MC-11.9`, `MC-11.11`):**
    - `REQUEST_CONSOLE | REQUEST_NETWORK | REQUEST_PARSE | REQUEST_TLS | REQUEST_SECRETS | REQUEST_OWN` and nothing else (invite files are read through the standard read-only VFS client; no user-file write authority).
    - Flow grant for the server's host and port only; any ungranted host is refused naming `MC-11.6`.
    - TLS 1.3 through the launcher's `BADGE_TLS_NO_DEVICE` client, verifying the server via `tlsroots.pem` or pinned SPKI SHA-256.
    - Ed25519 private key and session token stored in `keystore` (`SLOT_SECRETS`, `000-NET-0045`); settings, last event ID and history cache stored in `msg`'s own directory (`SLOT_OWN`, `000-KRN-0170`).
    - All HTTP response heads, JSON bodies and SSE event payloads parsed in an isolated `mind::parse::Session` helper that holds nothing else (`MC-11.11`); message text treated strictly as data (`MC-11.5`).
- **Host and QEMU tests:**
  - Host tests of `msg`'s CLI argument/config parsing and text formatting (`tests/msg_host.rs`).
  - QEMU suite `msg` in `tests/qemu_smoke.py` running `msg` inside MIND Core against the real `tools/msgd` on the host with the suite's test CA: two accounts registering and exchanging messages (one offline in between), history and `delivered`/`read` marks, rooms, >4096-byte message refused, ungranted host refused, and untrusted server certificate refused.

## Acceptance criteria

- [x] `msg` builds cleanly in `./02_build.sh` (`x86_64`) and `ARCH=aarch64 ./02_build.sh` (`aarch64`), leaving the working tree clean.
- [x] `msg --help` and `help msg` state the exit statuses and plainly state that Stage 1 uses TLS without end-to-end encryption (MC-12.3).
- [x] Host tests in `tests/msg_host.rs` pass via `scripts/host_tests.sh`.
- [x] QEMU suite `msg` passes on `x86_64` and `aarch64`: two accounts register and exchange messages with one offline in between, verifying history and `delivered`/`read` marks, >4096-byte message refusal, ungranted host refusal, and untrusted certificate refusal, with no message text in `msgd`'s log.
- [x] `msg` suite registered in `ci_local.sh` / `ci.yml` by `KRN` ([000-KRN-0364](../issues-done/000-KRN-0364-the-communication-clients-in-the-gate.done)).
- [ ] Verified on real hardware ([950](950-our-own-micro-messenger.md), MC-12.1).

## Progress (2026-12-11)

- **`msg/`** (`msg/src/{cli,main}.rs`, `msg/Cargo.toml`, `msg/Cargo.lock`, `msg/.cargo/config.toml`, `msg/linker.ld`) implemented and registered in `02_build.sh` for both `x86_64` and `aarch64`.
- **`tests/msg_host.rs`** (3 host test suites, auto-discovered by `scripts/host_tests.sh`) passed.
- **`msg_check` (`--suites msg` in `tests/qemu_smoke.py`)** passed on both `x86_64` and `aarch64` QEMU against the real `tools/msgd` over TLS 1.3 (test CA in `tlsroots.pem` for `alice`, SPKI pin for `bob`), verifying `help msg` / `msg --help` (`MC-12.3`), ungranted host refusal (exit 4, `MC-11.6`), untrusted CA and wrong pin refusal (exit 5), contacts, `#lab` room creation and messaging, offline message queuing, piped stdin and `--client-id` idempotency (`MC-6.6`), SSE `msg wait` (`delivered` mark), `msg read` history ordering and `read` mark, SSE `msg read --follow`, >4096-byte message refusal (exit 2), and zero message text in `msgd`'s `audit.log` (`MC-10.2`, `MC-10.3`).
- **Remaining:** named real-machine run ([950](950-our-own-micro-messenger.md), `MC-12.1`; CI gate group registration landed in [000-KRN-0364](../issues-done/000-KRN-0364-the-communication-clients-in-the-gate.done) and `init` `msgd` boot service in [950-KRN-0425](../issues-done/950-KRN-0425-msgd-as-a-boot-service.done)).

## Progress (2026-12-29 — MacBook Pro `mind_353abc18de2dbd0e` preflight & `effector485` harness `650-DEV-0021`)

- **Live read-only Effector preflight on `mind_353abc18de2dbd0e` (`mind-core-i7-3615qm`, MacBook Pro A1398):**
  - `health_check` (`20261229050955.409728301_003243`, `2026-12-29T05:10:04Z`): `healthy: up 1371223 s, 39 services running`; `collect_logs` `ring` (`20261229051008.093120117_003244`, `2026-12-29T05:10:21Z`): `ring.log` `358,022` B, SHA-256 `3b4a08b16214414730311199a3fda9c5741645d205a067283afbaed77ec1bb45`.
  - Confirmed the booted release `202612130732` (`e1dca78729d1cf18705b77d36b2147ac1ed9b970`, Slot A) already includes `msg.elf` (`mmp/2` E2EE + `<= 256 KiB` E2EE file attachments, `950-COM-0014`/`0016`) and `keystore`/`tls`/`parse`/`netpolicy`/`link` running cleanly. Note: on `e1dca78729d1` (prior to `950-KRN-0425` `a8e867b2d`), `msg --pin` uses `tls::connect_pins`, so `scripts/hardware/verify_dev_com_cable.py` mints its ephemeral TLS 1.3 leaf certificate with explicit `subjectAltName = IP:<LAN_IP>` and `extendedKeyUsage = serverAuth`, and `msg` requires an active `netpolicy` flow rule for `msg <LAN_IP> tcp <PORT>` (`MC-11.6`).
- **Cable harness ([650-DEV-0021](../issues-done/650-DEV-0021-hardware-cable-verification-harness.done)):** prepared `scripts/hardware/verify_dev_com_cable.py` (tested end-to-end against `effector485` + `tools/msgd` in `tests/hardware_cable_harness_host.rs`) so a host on the same LAN holding the `effector485` cable can execute:
  ```bash
  python3 scripts/hardware/verify_dev_com_cable.py \
    --effector485 http://127.0.0.1:8485 \
    --msgd-bind 0.0.0.0:<GRANTED_PORT> \
    --msgd-public-ip <HOST_LAN_IP> \
    --report-out msg-mbp-evidence.json
  ```
  (Starts ephemeral TLS 1.3 `tools/msgd`, exchanges an E2EE `mmp/2` message + `12,345`-byte file between `hwtest1` and `hwtest2`, verifies `[delivered]` and `[read]` marks plus saved-file SHA-256 and `0` plaintext/filename bytes on `msgd`, cleans up all staged files, and releases the `effector485` lease.) Kept open until the physical cable run completes (`MC-12.1`, `MC-12.3`).

## Progress (2026-12-30 — Live `COM17` `effector485` check on MacBook Pro A1398 & `MC-11.6` owner-policy boundary)

- **Live `COM17` check (`2026-12-30T09:42:01Z`, reservation `R-RH5XVWSK`, [650-DEV-0023](../issues-done/650-DEV-0023-cable-harness-nopolicy-wsl-and-handle-fixes.done)):**
  - Verified live on MacBook Pro A1398 (`mind-core-i7-3615qm`, release `202612130732` at `e1dca78729d1`, Slot A, ABI 46, Wi-Fi `card2` at `192.168.2.100/24`; [docs/boards/macbook-pro-a1398.md](../docs/boards/macbook-pro-a1398.md)) that `msg.elf` (`mmp/2` E2EE + `<= 256 KiB` E2EE files, `MC-12.3`, `MC-12.4`) runs cleanly on Console 2 (`msg --help` stdout SHA-256 `aee36dd5e954abd88a965f22c03d4c44dfbf3f0681bd078ce0d1327eb37d1ad8`, report SHA-256 `7b12f9f05686a5b581d36e2646928563007376e091bedb7768d73c7c8df355cc`).
  - Because `netpolicy` on `mind-core-i7-3615qm` holds lines only for `netcheck` and `effector` (`[NETPOLICY] REFUSED msg: NO POLICY`, `MC-11.6`) and `system/netpolicy/netpolicy.txt` is never modified without the owner, `verify_dev_com_cable.py` now pre-checks `netpolicy` before invoking `msg register` (avoiding unused `keystore` test keys) and reports `blocked_by_netpolicy_mc_11_6`. Kept open until the maintainer adds `msg 192.168.2.222 tcp 8443 3600 16777216` at the MacBook Pro and approves running ephemeral `tools/msgd` on `LEG9` (`192.168.2.222:8443`) (`MC-12.1`, `MC-12.3`).

## Related

[950](950-our-own-micro-messenger.md), [650-DEV-0021](../issues-done/650-DEV-0021-hardware-cable-verification-harness.done), [650-DEV-0023](../issues-done/650-DEV-0023-cable-harness-nopolicy-wsl-and-handle-fixes.done), [docs/boards/macbook-pro-a1398.md](../docs/boards/macbook-pro-a1398.md), [950-COM-0001](../issues-done/950-COM-0001-mmp-protocol-crate.done), [950-COM-0002](../issues-done/950-COM-0002-msgd-server.done), [000-KRN-0170](../issues-done/000-KRN-0170-a-programs-own-data-directory.done), [000-NET-0045](../issues-done/000-NET-0045-secrets-per-program-in-keystore.done), [000-NET-0047](../issues-done/000-NET-0047-http-for-api-clients.done), [109-NET-0010](../issues-done/109-NET-0010-a-parser-per-session.done).
