# 950-COM-0017 — Native `msgd` server on MIND Core (`msgd.elf`, TLS 1.3 server role)

**Type:** feature · **Owner:** `COM` / Antigravity · **Priority:** P2 · **Status:** in progress (2026-12-20: `msgd/` built for `x86_64` and `aarch64`, wired as an `init` `FLOW_ONLY` boot service in [950-KRN-0425](../issues-done/950-KRN-0425-msgd-as-a-boot-service.done), and verified end-to-end over TLS 1.3 in host tests and QEMU `--suites msg` on `x86_64` and `aarch64`) · **Blocked by:** hardware run on a MIND machine with a public address (`MC-12.1`) · **Roadmap:** track G (user services), track D (session parsers), [950](950-our-own-micro-messenger.md) §4 · **Constitution:** MC-3.1, MC-6.6, MC-10.2, MC-10.3, MC-11.4, MC-11.5, MC-11.6, MC-11.11, MC-12.1, MC-12.3, MC-12.4

## Problem

Stage 4 of [950](950-our-own-micro-messenger.md) (§4 line 98) calls for *"`msgd` as a MIND service, for a MIND machine with a public address"*, mirroring how `httpd` (`110-NET-0070`) followed Linux `tools/httpd`:

1. A MIND Core machine with a public IPv4 address should be able to serve `mmp/2` E2EE messaging and small-file blobs (`<= 256 KiB`) natively without depending on a Linux host.
2. Following `httpd`'s authority split (`MC-3.1`, `MC-11.4`, `MC-11.6`, `MC-11.11`):
   - TLS 1.3 server handshakes run in `tls` + `keystore` (`SLOT_TLS`, `tls.wit` 2.0 `listen`/`accept`/`served`), so the device TLS private key never enters `msgd`;
   - untrusted HTTP request heads and JSON payloads run through `parse` (`SLOT_PARSE`, `parse.wit` 5.1);
   - configuration is read from `data/msgd/config.json` (`SLOT_VFS`), while the crash-safe `MMP2`/`IDX2` logs and ciphertext blobs live in `msgd`'s private `SLOT_OWN` store;
   - plain TCP is refused unless `--test-plain-tcp <port>` is explicitly passed for isolated test harnesses (`MC-11.6`), and superseded `/mmp/1/*` requests and `MMP1` files are refused by name (`MC-12.4`).

## Plan

1. **Native `#![no_std]` `#![no_main]` `msgd/` (`msgd.elf`):**
   - Implement pure `#![no_std]` + `alloc`, `#![forbid(unsafe_code)]` engine (`msgd/src/engine.rs`) for `data/msgd/config.json` / `msgd.conf` parsing, `MMP2`/`IDX2` crash-safe conversation & ciphertext-blob storage over `FsBackend`, and `/mmp/2/*` route dispatch (`register`, `keys`, `session`, `session/answer`, `messages`, `blobs/<sha256>`, `events` SSE & long-poll, `marks`, `history`, `contacts`, `rooms`, plus `/mmp/1/*` refusal `MC-12.4`).
   - Implement `msgd/src/main.rs` over `SLOT_TLS` (`tls.wit` 2.0 `listen`/`accept`/`served`), `SLOT_PARSE` (`mind::parse::Session`), `SLOT_OWN` (`VfsStoreBackend`), and `SLOT_VFS` (`data/msgd/config.json`), plus `msgd invite --out <file>` (writing tokens directly to `<file>` with zero token bytes in `dmesg`, `MC-10.3`) and `--test-plain-tcp <port>` for unprivileged shell-launched QEMU integration testing prior to `init` boot-service wiring.
   - Register `"msgd:msgd:msgd.elf"` in `02_build.sh` (built for both `x86_64` and `aarch64`).
2. **Host & QEMU Verification:**
   - Host unit and byte-offset crash-cut tests in `mmp/tests/native_msgd.rs` (run automatically by `scripts/host_tests.sh`).
   - End-to-end QEMU verification in `tests/qemu_smoke.py` (`--suites msg` on `x86_64` and `aarch64`): verify plain-TCP refusal without `--test-plain-tcp` (`MC-11.6`), `/mmp/1/*` refusal (`MC-12.4`), `msgd invite --out`, account registration, E2EE direct messaging, and E2EE file transfer (`send-file` / `save-file`) from `msg.elf` against native `msgd.elf` running inside the same MIND Core VM, with zero plaintext or filenames in `dmesg`.
3. **Boot-Service Wiring Request (`KRN`):**
   - Record a request in [requests-KRN.md](requests-KRN.md) asking `KRN` to add `msgd` to `init`'s `FLOW_ONLY` boot services (matching `httpd` and `104000-KRN-0359`).

## Acceptance criteria

- [x] `msgd.elf` builds cleanly with zero warnings for `x86_64-unknown-none` and `aarch64-unknown-none-softfloat`.
- [x] Host tests (`mmp/tests/native_msgd.rs`) verify `config.json` & `msgd.conf` parsing, plain-TCP refusal (`MC-11.6`), `/mmp/1/*` & `MMP1` refusal (`MC-12.4`), byte-offset crash-cut `.log`/`.idx`/`.tmp` recovery, 256 KiB E2EE DM & room file transfer, `> 256 KiB` refusal, tampered ciphertext refusal, and zero plaintext/filename bytes on disk.
- [x] QEMU `--suites msg` passes on both `x86_64` and `aarch64` with `msg.elf` registering and exchanging E2EE messages and E2EE files against native `msgd.elf` inside MIND Core.
- [x] `init` starts `msgd` automatically as a `FLOW_ONLY` boot service with server-role `SLOT_TLS`, read-only `data/msgd/` scope, and private state directory ([950-KRN-0425](../issues-done/950-KRN-0425-msgd-as-a-boot-service.done)).
- [ ] Hardware run of native `msgd.elf` on a named MIND machine with a public address (`MC-12.1`).

## Progress (2026-12-20)

- **Done (`msgd/`, `02_build.sh`, `common/abi.rs`, `init/src/`, `mmp/tests/native_msgd.rs`, `tests/qemu_smoke.py`, `docs/communications/msgd{,_RU}.md` v2.2):**
  - Implemented `msgd/src/engine.rs` (`#![forbid(unsafe_code)]`) and `msgd/src/main.rs` (`#![no_std]`, `#![no_main]`) and registered `msgd.elf` in `02_build.sh` for `x86_64` and `aarch64`.
  - Wired `msgd` as an `init` `FLOW_ONLY` boot service in [950-KRN-0425](../issues-done/950-KRN-0425-msgd-as-a-boot-service.done) (Handoff 54; 6 capabilities: `SLOT_VFS` read-only `data/msgd/`, `SLOT_OWN` private `system/own/msgd` / `ram:system/own/msgd`, `SLOT_NETWORK`, `SLOT_PARSE`, server-role `SLOT_TLS` without `BADGE_TLS_NO_DEVICE`, and `SLOT_LOG`; registered in the CI gate by [000-KRN-0364](../issues-done/000-KRN-0364-the-communication-clients-in-the-gate.done)).
  - Verified byte-offset crash-cut recovery, `/mmp/1/*` & `MMP1` refusals (`MC-12.4`), plain-TCP refusal (`MC-11.6`), `[INIT] msgd NOT STARTED: ...` without config or listening grant, automatic boot-service TLS 1.3 serving with the device certificate signed by `keystore`, and end-to-end E2EE message + small-file exchange between `msg.elf` and boot-started `msgd.elf` surviving `svc restart msgd` on both `x86_64` and `aarch64`.
- **Remaining:**
  - Named hardware run on a MIND machine with a public address (`MC-12.1`).

## Related

- [950](950-our-own-micro-messenger.md), [950-COM-0014](../issues-done/950-COM-0014-mmp2-e2ee-and-checkpoint-inbox.done), [950-COM-0016](../issues-done/950-COM-0016-mmp2-e2ee-small-files.done), [950-KRN-0425](../issues-done/950-KRN-0425-msgd-as-a-boot-service.done), [104000-KRN-0359](../issues-done/104000-KRN-0359-the-proxy-as-a-boot-service.done).
