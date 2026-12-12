# 205-KRN-0344 — A733's SD controller in init: the block service's binding and its narrow grants

**Type:** `init` · **Owner:** `KRN`; MOB / Codex may make it on its own branch under this number · **Priority:** P2 · **Status:** in progress (2026-12-12: native slot 79 read-only binding observed) · **Blocked by:** 205-MOB-0025 bounded write-test region and recovery · **Roadmap:** A, H / [205](205-aarch64-boards.md) · **Constitution:** MC-1.5, MC-12.1, MC-12.3

## Problem

MOB's request of 2026-12-10 ("A733 storage service binding"), for 205-MOB-0025 and [205-MOB-0023](205-MOB-0023-a733-boot-and-device-baseline.md).

The A733's SD controller is `allwinner,sunxi-mmc-v5p3x` at 0x04020000, SPI 161 through wakeupgen, four bits wide. Two other nodes of the same family must not get the block service:
- the Wi-Fi radio's SDIO at 0x04021000 (SPI 162);
- an unpopulated eMMC (v4p6x) at 0x04022000 (SPI 163).

init's MMC binding knows neither.

## Plan

1. Once MOB-0025 shows which driver the v5p3x takes, init binds that controller alone, by compatible and by not being the radio's SDIO node.
2. Grants:
   - its registers bounded to its range, its interrupt, and the driver's DMA;
   - the policy's read-only default and the bounded writer kept;
   - clocks, resets and pins only as narrow as the firmware leaves them needing.

   Never infer a module clock from the MMIO base or H5/H618 layouts.
3. A host test with a synthetic tree: the SD node bound, the SDIO and eMMC nodes not.
4. MOB / Codex may make it on its branch citing this task; KRN reviews and lands it.

## Acceptance criteria

- [ ] Host test as above, failing on `main` before the change.
- [ ] QEMU suites unchanged.
- [ ] On the board: the SD card read through the block service, written only in a bounded test region; the radio's SDIO left alone. Recorded with firmware and build IDs.

## Related

- 205-MOB-0025 (on MOB's branch), [205-KRN-0343](205-KRN-0343-a733s-usb-controllers-in-init.md), [205-PRT-0023](205-PRT-0023-a733s-pcie-host-after-the-firmware.md).


## Progress — 2026-12-11

The delegated implementation on `codex/205-MOB-0025-a733-sd` binds only the
enabled A733 SD/CCU/pinctrl tuple. Five unchanged RW register words qualify
clock, reset, PF mux/pulls and the 3.3 V selection before the SD page is
lent. The driver receives no CCU/pinctrl capability, DMA or interrupt:
this first profile uses bounded polling PIO. The existing read-only default
is kept. This narrows the plan's possible grants to the resources actually
used; no syscall ABI changes are needed.

A synthetic-tree test includes the radio before the SD slot, disabled
ancestors and wrong board/ranges. It and QEMU/native checks are pending;
both init and the driver release builds pass for AArch64. See the
[qualification record](../docs/boards/orangepi4pro-a733-mmc.md) for source
pins, the mask-zero register API's semantics and the unmeasured supply.
The task stays open until its native acceptance criteria are met.

### Validation update — 2026-12-11 UTC

The synthetic binding tests and the driver/USB/block host checks now pass
(71 cases on `8ef79d633`). Full ARM/x86 builds and the selected QEMU checks
are recorded in the [board note](../docs/boards/orangepi4pro-a733-mmc.md#validation-boundary--2026-12-11-utc),
including the unsuccessful manual selection of the x86-only `services`
suite on ARM. This is not a claim that all QEMU groups passed.

The first native trial received no new cable bytes/HELLO within 150 seconds.
The image and GPT readback passed before reboot, but no MIND SD log exists
yet. The maintainer clarified that HDMI shows a boot log and the cable was
disconnected to attach three cameras. Reconnection and a log capture of the
existing boot are pending; the absent cable cannot diagnose driver failure
or success. No native acceptance item
is closed. Only PIO/MMIO grants are implemented; no DMA, IRQ or broad
clock/pin capability was added and no syscall ABI changed.

### Native binding diagnosis — 2026-12-12

The recovered boot log explicitly says MMC -1 and sunxi_mmc NO DEVICE.
Replaying the captured DT through the actual parser reproduces it: the
pinctrl has one complete MMIO range and ten SPIs; the eight-line summary
sets NODE_MORE. The blanket rejection hid the required pinctrl.

The binding now admits only that exact ten-SPI pinctrl overflow, verifies
the complete single raw reg tuple and rejects duplicate matching nodes.
No interrupt or extra MMIO is granted. The fixture now includes the real
GIC/ten-SPI topology and an unknown discarded IRQ refusal. Other NODE_MORE
resources remain refused. The missing read log was resolved in the next two candidates.

### Native reads — 2026-12-12

After 214422dfb, candidates 2bbef5eab and 665cf9bb2 bound slot 79 and
read the six reference sectors twice with matching hashes (operations
12268/12276). See [MOB-0025](205-MOB-0025-a733-mmc-v5p3x.md#native-reads-confirmed--2026-12-12)
for the card, geometry and LBAs. Writes remain disabled.
