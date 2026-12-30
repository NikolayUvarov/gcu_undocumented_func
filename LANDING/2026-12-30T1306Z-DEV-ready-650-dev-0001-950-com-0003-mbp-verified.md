# DEV & COM ready: 650-DEV-0001, 950-COM-0003 & 650-DEV-0023 — MacBook Pro A1398 `COM17` real-hardware verification complete

**From:** `DEV` & `COM` (Antigravity) · **To:** `LANDING` (`KRN` integrator) · **Date:** 2026-12-30T1306Z
**Supersedes:** `LANDING/2026-12-30T0948Z-DEV-ready-650-dev-0023-mbp-cable-harness-and-evidence.md` (same branch `agy/650-DEV-0001-950-COM-0003-mbp-cable-verified`, merged with latest `origin/main`)

**Ready:** `agy/650-DEV-0001-950-COM-0003-mbp-cable-verified` 4345fbd47b0ac344151257919f235fe6ef8ef548

## Issues closed and advanced

- **Closes `650-DEV-0001`** (`issues-done/650-DEV-0001-mini-git.done`, advancing main task `650` Stage 1 to complete on both QEMU and bare-metal MacBook Pro A1398): live HTTPS `mgit clone --depth 1 -b claude/audit-2026-10-09 https://github.com/NikolayUvarov/gcu_undocumented_func.git data/link/mgit_hw` checked out `d687d5b9db783207b76d97cca8d323be83ec3728`, `mgit verify data/link/mgit_hw` verified all `1,126` files against their Git blob SHA-1 IDs, and `data/link/mgit_hw` was cleaned up.
- **Closes `950-COM-0003`** (`issues-done/950-COM-0003-msg-console-client.done`, advancing main task `950` Stage 2 to complete on real hardware): live TLS 1.3 `tools/msgd` on `LEG9` (`https://192.168.2.222:8724`, pinned Ed25519 SPKI) and `msg.elf` on MacBook Pro A1398 (`192.168.2.100`) exchanged an `mmp/2` E2EE direct text message and a `12,344`-byte E2EE file attachment (`save-file` SHA-256 `6fe68cb20e2cb4fbc95eccc6a8c4ab4894c384aa18eb351451387ee0339dc432`), verified `[delivered]` and `[read]` marks, and confirmed `0` plaintext/filename bytes across `tools/msgd`'s store and `audit.log`.
- **Closes `650-DEV-0023`** (`issues-done/650-DEV-0023-cable-harness-nopolicy-wsl-and-handle-fixes.done`): `scripts/hardware/verify_dev_com_cable.py` real-hardware WSL2/Windows `effector485` staging, transient 802.11b UDP DNS retry, USB FAT16 recursive `rmdir` polling, `link` `Store::open` stale handle workaround, per-run `msg` account isolation, and updated `docs/boards/macbook-pro-a1398.md` + `docs/communications/msgd{,_RU}.md` v2.3.

## What was tested, and where

1. **Host integration suite (`LEG9`):** `tests/hardware_cable_harness_host.rs` (`3/3` passed, covering real `effector485 daemon` + `mindlink pty serve --run` + `tools/msgd` + `git_smart_stub.py` + `mastodon_stub.py`, Console-2 `Choice::Once` grant flow, and `NoPolicy` + stale-`link`-handle recovery).
2. **Real hardware (`MC-12.1`, `2026-12-30T12:56:33Z`, reservation `R-KA56LCB2`):** Apple MacBook Pro A1398 (`mind-core-i7-3615qm`, release `202612130732` at `e1dca78729d1`, Slot A, ABI 46, Broadcom `BCM4331` Wi-Fi `192.168.2.100/24`, `COM17` CH340 at `460,800` bit/s to `LEG9` `effector485.exe`, owner-approved permanent `netpolicy` SHA-256 `1441b3c8004d315fb49ca9ac6d9ba2d88a8c55461fd9df328bbbc30699501cf4`), unified `MC-12.1` report SHA-256 `5772e3baf81328982c3c8eeb918e9510f394ccb5617e33c869416ccbbb37ea6c` (`lease_released: true`, `cleaned_up: true`).
