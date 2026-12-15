# 100005-DRV-0152 — The POCO C40 as a USB serial device on the PC's cable, MIND Link's line

**Type:** driver · **Owner:** `DRV` (Claude session; with its `MOB` and `LNK` parts, the same session) · **Priority:** P1 · **Status:** in progress (2026-12-14, phone greeting, log and reboot verified, host tests and builds passed) · **Blocked by:** a clean run of the affected QEMU groups before the landing request · **Roadmap:** H / 100005 · **Constitution:** MC-2.3, MC-3.1, MC-12.1, MC-12.2, MC-12.3, MC-12.4

## Problem

While MIND runs on the POCO C40, LEG9 has no channel to it. The phone has no UART, no network yet, and fastboot is the bootloader's. Its log is read after the run, through U-Boot ([100005-MOB-0031](100005-MOB-0031-poco-c40-log-over-usb.md)). On the boards, `mindlink hello/log/sh/reboot/put` and effector485 reach a running MIND over a UART; on the phone nothing does.

The phone's one USB controller, the JR510's DWC2, is on the same cable to the PC. In device mode it can be a USB serial port that carries MIND Link.

## Plan

1. **The driver** (`usb_serial/src/gadget.rs`): the DWC2 in device mode as a CDC-ACM function, buffer DMA, polled.
   - It checks the window, GSNPSID, internal DMA, a mode that is not host-only and dedicated transmit FIFOs before any write, and refuses a DMA region above 4 GiB.
   - It goes off the bus, forces device mode, soft-resets the core, sizes the FIFOs as the phone's tree does, arms endpoint 0 for setup packets, and only then comes on the bus.
   - Endpoint 0 answers the standard requests and CDC's line coding and control line state. The configuration has a communications interface (ACM, no protocol) with a notification endpoint, and a data interface with a bulk pair.
   - The endpoints come from the core's own configuration (GHWCFG1, 2, 4): on the JR510, bulk IN 1, interrupt IN 2 and bulk OUT 8, as [100005-MOB-0031](100005-MOB-0031-poco-c40-log-over-usb.md) found the OUT endpoints start at 8.
   - Bulk OUT takes one packet a transfer, so a whole packet ends one (Linux's cdc_acm sends no empty packet after it), and is armed only while the queue has room: the host is NAKed, nothing is lost.
   - Bulk IN sends up to 4096 bytes a transfer, an empty packet after a last one of whole packets. A transfer the host does not read within a second (its port closed) is stopped and the write fails.
   - The IDs are the stock fastboot's, 31ef:4ee0, with the phone's serial number, so Windows sees the instance it already shares with WSL ([100005-MOB-0031](100005-MOB-0031-poco-c40-log-over-usb.md)); Linux's cdc_acm binds by interface class.
2. **In `usb_serial`, not a new service.** The design first named a new boot service, `usb_gadget`. A new boot image changes the loader's handoff (`common/abi.rs`, `BOOT_SERVICES`), which is KRN's alone. `usb_serial` is already the link's USB line, started before `link`, which takes it with no change. So when init names the DWC2 in its arguments, `usb_serial` drives the phone's own device instead of a converter, and `link` needs no change.
3. **serial.wit 1.2:** chip 6, a USB device function; its vendor and product are the function's own; the rate is kept and made, as it means nothing on USB. No new type.
4. **init** (100005-KRN-0361's USB point, under its delegation to MOB, as 100005-DRV-0151's):
   - `common/jr510_nodes.rs` reads U-Boot's `mind,usb-gadget` mark, whose value is the serial number (letters and digits, 32 at most). With the host's mark too, the host's wins.
   - With the device mark and no `usb_host` running, `usb_serial` gets the DWC2's range in SLOT_DEV0, halted first, a DMA region below 4 GiB in SLOT_MEM, no interrupt, and `jlq,dwc2-usb serial=<serial>` as arguments. The DWC2 is halted again when `usb_serial` stops.
5. **U-Boot** (MOB's part, `tools/jr510_uboot/`):
   - `mind_usb phy gadget` leaves the core off the bus (soft disconnect), so the PC sees no device that does not answer while MIND starts.
   - On boots without `usbhost`, `mind_link_usb` runs `mind_usb phy gadget` right before MIND (the volume from vendor_boot_a and the microSD both).
   - `ft_board_setup` adds `mind,usb-gadget = <serial#>` when the controller is set up for the device role.
6. **The phone run:** MIND on the phone with the cable in; on WSL, `usbipd attach` and `mindlink /dev/ttyACM0 hello`, `log`, then `reboot`, after which the phone returns to fastboot by itself.

## Acceptance criteria

- [x] Host tests against a model of the core in device mode (`tests/usb_dwc2_gadget_host.rs`): the set-up and its order, refusals with nothing written, Linux's enumeration at high and full speed, the descriptors, stalls, bytes both ways in order, a full queue, a host that does not read, bus resets, halts.
- [x] init's host tests (`tests/jr510_nodes_host.rs`): the device mark and its serial number.
- [x] `usb_serial` and `init` build for x86_64 and aarch64. U-Boot builds.
- [x] On the phone, with U-Boot's and MIND's build IDs: `mindlink hello` and `log` over the phone's cable from WSL, then `reboot`, and the phone back in fastboot by itself.

## Related

- [100005-DRV-0151](100005-DRV-0151-a-dwc2-host-driver-in-usb-host.md): the same controller in host mode, with the OTG adapter.
- [100005-MOB-0040](100005-MOB-0040-u-boot-marks-the-dwc2-set-up-for-the-host.md): U-Boot's host mark.
- [100005-MOB-0031](100005-MOB-0031-poco-c40-log-over-usb.md): U-Boot's own fastboot over usbipd, endpoint 8, the IDs and serial number.
- [100005-KRN-0361](100005-KRN-0361-the-jr510s-devices-in-init.md): init's nodes and grants for the phone.
- `docs/link/`: MIND Link, mindlink and effector485.

## Progress (2026-12-13)

**The phone run** (run `20261213T150041Z-drv152-link1` on LEG9, hands-free; U-Boot `u-boot.bin` b58423ad…560c, boot image 1e9c6f7e…; MIND `claude/100005-DRV-0152-dwc2-gadget` 57301a97e, aarch64, live boot from vendor_boot_a, volume f82f0f56…):
- init: `JR510 NODES: … DWC2 2 (SET UP FOR THE DEVICE ROLE BY U-BOOT)`, then the DWC2 lent to `usb_serial` for the device role.
- The core as U-Boot left it: GSNPSID 4F54400A, **GHWCFG1 2AAA5554** (endpoints 1-7 IN only, 8-14 OUT only: the value the host tests' model assumed), GHWCFG2 228FF872, GHWCFG3 0DE084E8 (FIFO depth 3552 words, the tree's 3551 fit), GHWCFG4 DE10BA20.
- `A CDC-ACM DEVICE 31EF:4EE0, SERIAL 431396a4, ON THE BUS: BULK IN 1, BULK OUT 8, NOTIFICATIONS 2`; `ENUMERATED AT HIGH SPEED`; `CONFIGURED BY THE HOST … PACKETS OF 512`. The hand-over from Windows to WSL shows as a suspend, a reset and a second enumeration, which the driver followed.
- On WSL, `run-on-phone.sh`'s own attach loop attached it (the instance Windows already shares), and it was `/dev/ttyACM0` (31ef:4ee0, serial 431396a4).
- `mindlink --baud 460800 /dev/ttyACM0 hello`: `"MIND Core link", protocol 1, payload up to 1024 bytes`, and its note (files in memory). `log`: 189 lines of MIND's log. `reboot`: `restarting`, and the phone was back in the stock fastboot by itself (194 s after the run's start).
- `sh ver` and `sh ps`: `the shell did not answer`, which `link` itself says, so the line carried the request and the answer. The autorun of the test cycle holds the shell in its `sleep`s for the run's minutes, the likely cause; not yet shown.
- The evidence: `~/.local/share/mind-bench/poco/link-runs/20261213T150041Z-drv152-link1/` and `…/poco/runs/20261213T150041Z-drv152-link1/` on LEG9; the helper `~/.local/share/mind-bench/poco/link-test.sh`.

## Progress (2026-12-14)

### Phone run drv152-link3 on LEG9

On 2026-12-13, run `20261213T180045Z-drv152-link3` booted MIND `48eee9d6ec34` from `vendor_boot_a`. The retained files match the SHA-256 prefixes below. The volume digest covers the bytes after the 512-byte header, as in `tools/jr510_uboot/ramvol.py`.

| File | SHA-256 prefix |
|---|---|
| `u-boot.bin` | `a415c5fa7768d9ee` |
| `uboot-jr510.img` | `119493513e263708` |
| `vendor_boot-mind.img` | `db0a87beb4a03f12` |
| Volume payload | `81726602d896c2cd` |

The host configured the CDC-ACM function twice at high speed with 512-byte bulk packets. WSL saw `/dev/ttyACM0`. The `mindlink` client received a protocol 1 greeting and 189 log lines. Both `sh ver` and `sh ps` timed out after 60 seconds each with no output (exit 124). The cause remains unknown. The phone then answered `reboot` with `restarting` and returned to stock fastboot 177 seconds after the run started. The saved records are in `link-runs/` and `runs/` under `~/.local/share/mind-bench/poco/`, each in the directory named for the run.

### Builds and regression checks

- On `48eee9d6e`, `scripts/host_tests.sh` passed, including 18 gadget tests, 10 JR510 node tests and both checks of 608 host commands in `tests/gate_test.py`. Logs below are under `~/mind-wt/gadget-out/` on LEG9, starting with `host_tests3.log`.
- `ci/run4-full.log` records successful x86_64 and test program builds. `ci-a64/run3-a64.log` records the aarch64 build and the passing programs, shell and four CPUs group. Both build logs include `init` and `usb_serial`.
- The x86 services, storage and audio group timed out waiting for the prompt after `beep`. The keys, shell and tools group timed out waiting for `[KEYS] READY`. The logs are `ci/logs4/03-*` and `ci/logs4/04-*`. The run stopped during the updater group. The cause of the timeouts is unconfirmed.
- On 2026-12-14, after merging documentation changes from `main` at `e328c72fa`, the focused host tests on `55216f42a` passed again (18 gadget, 10 JR510 node and 8 serial tests). `scripts/mind_idl.py --check` found all 37 interfaces up to date.

The code reached `fast-test` in `d1e77d1ea`. Before requesting landing, rerun the affected groups sequentially on an idle machine with no controlling terminal. Use a dedicated DRV `TMPDIR` with room for the build and test files. Include both builds and the x86 test programs so that all fixtures are present.

```bash
run_dir=$(mktemp -d "${TMPDIR:?}/drv152.XXXXXX") || exit 1
TMPDIR="$run_dir" MIND_TEST_OUT="$run_dir" CI_LOCAL_LOGS="$run_dir/logs" \
  setsid --wait scripts/ci_local.sh --only x86,aarch64 \
  --group 'build (' \
  --group '=x86: services, storage, audio' --group '=x86: keys, shell, tools' \
  --group 'update through the link' --group 'the cable with no words' \
  --group '=aarch64: programs, shell and four CPUs' --group '=aarch64: the link' \
  --group '=aarch64: the board from a device tree, under U-Boot' < /dev/null
```

## Isolated x86 rerun (2026-12-14, 09b8a17c3)

Both timed-out suites passed in separate four-CPU QEMU processes on LEG9 after a successful x86 build and test-program build. The test runner had its own output directory, no controlling terminal and unchanged timeouts. The audio suite completed the three-note foreground beep, single-channel playback and the level checks. The keys suite reached READY, exercised UART, PS/2, layout changes and console switching. The local output and serial logs are in `~/mind-wt/gadget-out/isolated-20261214/`.

This rerun did not reproduce the previous timeouts. It does not establish the cause, cover the other suites in those groups or replace the sequential multi-architecture run above. Hardware evidence is still the earlier POCO run.
