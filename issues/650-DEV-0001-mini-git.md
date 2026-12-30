# 650-DEV-0001 — `mgit`: a read-only Smart HTTPS git client on MIND Core

**Type:** user tool (`mgit/`) · **Owner:** `DEV` (`agy/DEV-target`) · **Priority:** P1 · **Status:** in progress (2026-12-30) · **Blocked by:** owner `netpolicy` line for `mgit` (`mgit dns`, or `mgit github.com tcp 443` + `mgit codeload.github.com tcp 443`) on `mind-core-i7-3615qm` (`COM17`, [docs/boards/macbook-pro-a1398.md](../docs/boards/macbook-pro-a1398.md), harness [650-DEV-0021](../issues-done/650-DEV-0021-hardware-cable-verification-harness.done) / [650-DEV-0023](../issues-done/650-DEV-0023-cable-harness-nopolicy-wsl-and-handle-fixes.done); Ryzen retired 2026-12-20; SSH transport done in [650-DEV-0008](../issues-done/650-DEV-0008-mgit-ssh-and-sha1dc.done)) · **Main task:** [650](650-building-on-the-target.md), stage 1 · **Constitution:** MC-3.1, MC-3.4, MC-9.1, MC-9.2, MC-11.5, MC-11.6, MC-11.9, MC-12.1, MC-12.3

## Problem

Stage 1 of [650](650-building-on-the-target.md) requires a small, read-only `no_std` + `alloc` Rust git client on MIND Core so that a target machine can fetch its own sources (and small source trees) over HTTPS without a POSIX runtime or C libraries:

- `get` and `download` fetch single HTTP bodies, not Git repositories, packfiles or delta-compressed object graphs;
- Git Smart HTTPS serves `pkt-line` reference advertisements (`info/refs?service=git-upload-pack`) and `git-upload-pack` responses carrying `PACK` version 2 streams with zlib-compressed objects and `OFS_DELTA` / `REF_DELTA` chains;
- `vfs_server`'s FAT volumes store no POSIX mode bits and no symbolic links (`120000`), and untrusted Git trees from the network could carry `..`, `.git` or FAT-invalid names;
- a Git SHA-1 object ID identifies only what bytes were fetched, never who wrote them (authenticity comes from a signed manifest, [350](350-signed-boot-images.md); MC-9.2, MC-12.3).

## Plan

1. **Crate `mgit/` (`no_std` + `alloc`, `#![forbid(unsafe_code)]` in protocol, SHA-1, pack and checkout modules):**
   - **`pkt.rs`:** Git `pkt-line` decoder and encoder enforcing the 65 520-byte packet bound (`0000` flush, `0001` delimiter, `0002` response-end, `0003` and `> fff0` refused) and sideband (`side-band-64k` / `side-band`) demultiplexing with channel-3 remote error refusal.
   - **`sha1.rs`:** pure safe Rust SHA-1 (`RFC 3174` / `FIPS 180-4`) and Git `<kind> <len>\0<body>` object hashing (`blob`, `tree`, `commit`, `tag`), with an explicit CLI notice and `mind::about!` text stating that Git SHA-1 identifies content fetched, not author authenticity (MC-12.3).
   - **`protocol.rs`:** Smart HTTP reference discovery and `git-upload-pack` negotiation supporting both protocol v1 and protocol v2 (`ls-refs` + `fetch`), shallow clones (`--depth <N>`, depth 1 first) and incremental `fetch` (`have` / `shallow` negotiation).
   - **`pack.rs`:** Packfile v2 parser (`PACK`, version 2, bounded object count and memory limits, 20-byte SHA-1 trailer checked before trusting unpacked objects), streaming zlib decompression via `libmind::inflate::zlib_from` (RFC 1950 header and Adler-32 verified), and bounded delta reconstruction (`OBJ_OFS_DELTA` and `OBJ_REF_DELTA`, bounded chain depth, cycle detection and output byte bounds).
   - **`object.rs` and `checkout.rs`:** commit, annotated-tag and tree parsers; checkout into a directory-scoped `vfs` client (`Dir::scope` over the target directory, MC-3.1, MC-3.4); every checked-out file verified against its expected Git blob SHA-1; path traversal (`..`, `.`, `/`, `\`, `:`, `.git`, `.mgit`) and symbolic links (`120000`) / gitlinks (`160000`) refused by default (or skipped and reported with `--skip-unsupported`, never materialized as links), and `100755` executable files explicitly reported because FAT keeps no executable bit; minimal metadata under `<dir>/.mgit/` (`HEAD`, `config`, `shallow`, `index`, commit/tree objects) for `mgit fetch` and `mgit verify`.
   - **`main.rs`:** HTTPS transport over `libmind::http::Connection`, `SLOT_NETWORK` (`socket::resolve` and run-time `socket::ask` when a host is outside the static policy), `SLOT_TLS` (`BADGE_TLS_NO_DEVICE`), `SLOT_PARSE` (`mind::parse::Service`) and `SLOT_FILE` (`REQUEST_FILES`, narrowed to the target directory's scope before unpacking); plain HTTP refused without `--insecure-http`.
2. **Build integration:** add `"mgit:mgit:mgit.elf"` to `02_build.sh` (automatically picked up by `scripts/build_aarch64.sh`).
3. **Tests:**
   - Host unit and property tests in `tests/mini_git_host.rs` (auto-run by `scripts/host_tests.sh`): `pkt-line` bounds, RFC 3174 SHA-1 and Git object vectors, Packfile v2 with `OFS_DELTA` and `REF_DELTA` chains (including real `git pack-objects` streams), corrupt Adler-32 / SHA-1 trailer / out-of-bounds delta refusals, and checkout blob verification plus `..` / `.git` / `120000` symlink refusals.
   - Stand-in HTTPS Smart Git server `tests/git_smart_stub.py` and QEMU `mgit` check in `tests/qemu_smoke.py` (`x86_64`): `mgit clone --depth 1 https://...` into `ram:`, incremental `mgit fetch`, per-file blob SHA-1 verification, non-representable mode reporting, and tampered-packfile refusal.

## Acceptance criteria

- [x] `tests/mini_git_host.rs` passes under `scripts/host_tests.sh`: `pkt-line` bounds, SHA-1 / Git object IDs, Packfile v2 `OFS_DELTA` + `REF_DELTA`, corrupt Adler-32 / trailer / delta refusals, and checkout verification + `120000` / `..` / `.git` refusals (6 of 6 tests pass, 2026-12-11).
- [x] `./02_build.sh` (`x86_64`) and `ARCH=aarch64 ./02_build.sh` (`aarch64`) build cleanly with `mgit.elf` staged and a clean git working tree.
- [x] In QEMU (`x86_64`, 4 CPUs, OVMF, AHCI + VirtIO-net + TLS 1.3 test CA) against `tests/git_smart_stub.py` (`python3 tests/qemu_smoke.py --suites mgit`), `mgit clone --depth 1` (v1 and `--v2`) and incremental `mgit fetch` check out trees into a directory-scoped `ram:` handle whose every file hashes to its expected Git blob SHA-1 and SHA-256, clean up removed files, report FAT-unrepresentable `100755` modes, and refuse tampered packfile SHA-1 trailers, corrupt zlib Adler-32 streams and `120000` symbolic links leaving no files written (2026-12-11).
- [ ] On real hardware (an available MIND Core machine, named configuration per MC-12.1; Ryzen retired 2026-12-20) against the public repository over HTTPS, `mgit clone --depth 1` checks out a tree whose every file hashes to its blob ID.

## Progress (2026-12-11)

- Implemented `mgit/` (`args.rs`, `sha1.rs`, `pkt.rs`, `protocol.rs`, `pack.rs`, `object.rs`, `checkout.rs`, `main.rs`) and registered `"mgit:mgit:mgit.elf"` in `02_build.sh` (shared with `scripts/build_aarch64.sh`).
- Before sending any HTTP request or parsing any untrusted bytes, `mgit` confines its VFS authority via `Dir::scope` to the target directory and drops `SLOT_FILE`, `SLOT_VFS` and `SLOT_STOREFS` (MC-3.1, MC-3.4), and prints the explicit SHA-1 provenance notice (MC-12.3).
- Verified on the host (`tests/mini_git_host.rs`: 8/8 pass, including `sha1dc` SHAttered collision detection, deterministic 64 KiB `cp_size == 0` `OFS_DELTA`/`REF_DELTA` chains and live interoperability with host `git pack-objects` and `git upload-pack --stateless-rpc` v1 and v2) and in QEMU `x86_64` and `aarch64` (`tests/qemu_smoke.py --suites mgit` against `tests/git_smart_stub.py` over both Smart HTTPS and pinned Smart SSH `mind:ssh@1.1.0`, [650-DEV-0008](../issues-done/650-DEV-0008-mgit-ssh-and-sha1dc.done)).
- Verified live HTTPS Smart-Git interoperability against `github.com` over QEMU `x86_64` SLIRP user networking (2026-12-20, 4 CPUs, OVMF, VirtIO-net `-netdev user`, `third_party/roots/cacert.pem` as `tlsroots.pem`, `browse mgit public tcp 443 600 67108864`):
  - `mgit clone --depth 1 https://github.com/octocat/Hello-World.git ram:hello` (protocol v1 and `--v2`): checked out commit `7fd1a60b01f91b314f59955a4e4d4e80d8edf11d` (tree `b4eecafa9be2f2006ce1b709d6857b07069b4608`, 3 objects, 1 file `README` blob `980a0d5f19a64b4b30a87d4206aade58726b60e3`, SHA-256 `03ba204e50d126e4674c005e04d82e84c21366780af1f43bd54a37816b6ab340`), verified by `mgit verify ram:hello`.
  - `mgit clone --depth 1 -b internal-dev-messages https://github.com/NikolayUvarov/gcu_undocumented_func.git data/msgs`: checked out commit `92e717d2df267c242bdfd36029c679faa9975c5c` (tree `08f54c48158b951b01e617325a89d71441aefc51`, 3,101 objects, 3,079 files written and verified), with `mgit verify data/msgs` confirming `MGIT: VERIFIED 92e717d2df267c242bdfd36029c679faa9975c5c (3079 FILES MATCH THEIR GIT BLOB SHA-1)` (`main` at ~132.3 MiB unpacked exceeds `mgit`'s default `48 MiB` `Limits::max_total_bytes` pack bound).
- Kept open for the physical real-hardware HTTPS clone criterion on an available MIND Core machine (MacBook Pro; Ryzen retired 2026-12-20; QEMU SLIRP evidence is not carried over to physical hardware per MC-12.1).

## Progress (2026-12-29 — MacBook Pro `mind_353abc18de2dbd0e` preflight & `effector485` harness `650-DEV-0021`)

- **Live read-only Effector preflight on `mind_353abc18de2dbd0e` (`mind-core-i7-3615qm`, MacBook Pro A1398, Core i7-3615QM, 8 logical CPUs, `8,146,223,104` B RAM, Broadcom `BCM4331` Wi-Fi `card2` up at `-48..-52 dBm`):**
  - `health_check` (`20261229050955.409728301_003243`, `2026-12-29T05:10:04Z`): `healthy: up 1371223 s, 39 services running` (continuous boot since `2026-12-13T08:16:21Z`, release `202612130732`, source commit `e1dca78729d1cf18705b77d36b2147ac1ed9b970`, Slot A confirmed on disk, `mgit.elf` staged in the booted image, `link` PID 14 and `usb_serial` PID 13 running).
  - `collect_logs` `ring` (`20261229051008.093120117_003244`, `2026-12-29T05:10:21Z`): `ring.log` `358,022` bytes (`2048` lines), SHA-256 `3b4a08b16214414730311199a3fda9c5741645d205a067283afbaed77ec1bb45`.
  - Telemetry volume & memory sizing check (`s1798520983-1371202608`): `ram:` (`ramdisk`) is `8,306,176` B (`7.92 MiB` free) while `boot` (`/`, `data/link/`) has `433,045,504` B (`413.0 MiB` free). On the booted `e1dca78729d1` `mgit.elf` (`Limits::default().max_total_bytes = 48 MiB`, `memory: 96` MiB), `origin/main` at `15bbc5a0f` is `140.29 MiB` unpacked (`38.68 MiB` pack), whereas public branches `-b claude/audit-2026-10-09` (`1,126` files, `7.78 MiB` MIND Core tree) and `-b internal-dev-messages` (`3,457` files, `5.82 MiB`, `3.30 MiB` pack) on `https://github.com/NikolayUvarov/gcu_undocumented_func.git` fit comfortably within `e1dca78729d1`'s `48 MiB` `PackStore` bound in `data/link/mgit_hw` without rebooting or updating the machine.
- **Cable harness ([650-DEV-0021](../issues-done/650-DEV-0021-hardware-cable-verification-harness.done)):** HTTPS Effector refuses arbitrary `exec` lines by `MC-3.1` design and no local `effector485` daemon is currently running on `LEG9` (`127.0.0.1:8485` unreachable). Added `scripts/hardware/verify_dev_com_cable.py` (verified by `tests/hardware_cable_harness_host.rs`) so `LNK` or the maintainer can run on the host holding the RS-485 cable:
  ```bash
  python3 scripts/hardware/verify_dev_com_cable.py \
    --effector485 http://127.0.0.1:8485 \
    --mgit-dest auto \
    --mgit-branch claude/audit-2026-10-09 \
    --report-out mgit-mbp-evidence.json
  ```
  (Reserves and releases the `effector485` lease, runs on Console 2 leaving Console 1's `wm` untouched, answers `mgit`'s `github.com:443` `socket::ask` prompt with `Choice::Once` `o` so `netpolicy.txt` is untouched, verifies every checked-out file's Git blob SHA-1, deletes `data/link/mgit_hw`, and prints the JSON `MC-12.1` report.) Kept open until that physical cable run executes (`MC-12.1`, `MC-12.3`).

## Progress (2026-12-30 — Live `COM17` `effector485` run on MacBook Pro A1398 & `MC-11.6` owner-policy boundary)

- **Live `COM17` runs (`2026-12-30 08:54–08:57 UTC` by `LNK`, and `2026-12-30T09:42:01Z` reservation `R-RH5XVWSK` from WSL2 on `LEG9` after [650-DEV-0023](../issues-done/650-DEV-0023-cable-harness-nopolicy-wsl-and-handle-fixes.done)):**
  - Machine: MacBook Pro A1398 (`mind-core-i7-3615qm`, release `202612130732` at `e1dca78729d1`, Slot A, ABI 46, Broadcom `BCM4331` Wi-Fi `card2` online at `192.168.2.100/24`, `COM17` CH340 at `460800` baud; [docs/boards/macbook-pro-a1398.md](../docs/boards/macbook-pro-a1398.md)).
  - `MC-12.1` report SHA-256 `7b12f9f05686a5b581d36e2646928563007376e091bedb7768d73c7c8df355cc` (`lease_released: true`, `cleaned_up: true`, `netpolicy` SHA-256 `b60dfd60c5fd04e08487276540e1dc46499e7e3a439cbe4ab9f6c8404eedefdf` unchanged): `mgit` executed on Console 2 against `data/link/mgit_hw` and returned `NETWORK FOR mgit: NoPolicy` / `MGIT: github.com: NO NETWORK GRANT` (exit `6`, stdout SHA-256 `c42d64b3966e10e89fa2063aa487325056c1a7abcd674429103365ddef2b79bb`).
  - **Why (`MC-11.6`):** `netpolicy` on `mind-core-i7-3615qm` holds lines only for `netcheck` and `effector`. In `netpolicy/src/main.rs` (`Broker::prepare`), a program with zero matching policy lines is refused `Error::NoPolicy`, so `shell` lends no `SLOT_NETWORK` capability and runtime `socket::ask` (`Choice::Once` `o`) cannot be called. Per safety rules (`MC-11.6`), `system/netpolicy/netpolicy.txt` was left untouched; once the maintainer adds `mgit dns` (or `mgit github.com tcp 443 3600 33554432` and `mgit codeload.github.com tcp 443 3600 33554432`) at the MacBook Pro, re-running `verify_dev_com_cable.py --mgit-branch claude/audit-2026-10-09` completes the public-repository clone criterion (`MC-12.1`, `MC-12.3`).

## Related

[650](650-building-on-the-target.md), [650-DEV-0021](../issues-done/650-DEV-0021-hardware-cable-verification-harness.done), [650-DEV-0023](../issues-done/650-DEV-0023-cable-harness-nopolicy-wsl-and-handle-fixes.done), [docs/boards/macbook-pro-a1398.md](../docs/boards/macbook-pro-a1398.md), [000-NET-0048](../issues-done/000-NET-0048-get-a-wget-and-curl-analog.done) (`get`), [000-NET-0049](../issues-done/000-NET-0049-a-flow-grant-asked-at-run-time.done), [350](350-signed-boot-images.md), [265-NET-0111](265-NET-0111-interactive-sessions-in-the-ssh-service.md).
