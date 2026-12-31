# 307-STO-0063 — The recorder's archive on a disposable medium of the A733

**Type:** storage, on a board · **Owner:** `STO`, with MOB for the board · **Priority:** P1 · **Status:** open (2026-12-16) · **Blocked by:** a medium the A733 writes natively (below), an operator's window through MOB ([307-STO-0062](../issues-done/307-STO-0062-a-recorders-archive-in-the-store.done), the example, done 2026-12-16) · **Main task:** [307](307-the-stores-own-partition.md) · **Roadmap:** B, H · **Constitution:** MC-4.4, MC-4.8, MC-12.1

## Problem

MOB's request of 2026-12-14 (`requests-STO.md`, "A733 durable recorder storage"): a separate, disposable, writable archive on the Orange Pi 4 Pro, the first persistence path for "a recording readable after restart". Native NVMe comes only after:
- its read-only identity is verified;
- writing to it is explicitly supported;
- a separate disposable target is agreed.

The Linux demonstration's SSD and the recovery card are never written.

**On 2026-12-16 the A733 has no medium it writes natively:**
- **NVMe:** not read natively yet ([205-PRT-0023](205-PRT-0023-a733s-pcie-host-after-the-firmware.md): ownership pending). It is started read-only by `init`'s word ([205-KRN-0350](205-KRN-0350-the-a733s-nvme-started-read-only.md), [205-DRV-0137](../issues-done/205-DRV-0137-nvme-read-only-by-inits-word.done)).
- **microSD:** bound read-only. Six sectors match Linux, and writes are modelled on the host alone ([205-MOB-0025](205-MOB-0025-a733-mmc-v5p3x.md), [205-KRN-0344](205-KRN-0344-a733s-sd-controller-in-init.md)). The slot holds the recovery card.
- **USB:** the controllers carry Effector's cable and input ([205-KRN-0343](205-KRN-0343-a733s-usb-controllers-in-init.md), [205-DRV-0138](205-DRV-0138-the-a733s-ehci-registers-and-split-transactions.md)). A mass-storage stick on them is not shown.

## Plan

1. **The medium,** the first that one of the tracks above makes writable natively, agreed with the operator through MOB. A USB stick is the likeliest: it leaves the SSD and the card alone.
2. **The store's partition** named by `store.txt` on that medium (307-KRN-0177), blank until the store formats it. No other partition of the medium is written.
3. **307-STO-0062's example** (`blocks archive`, [docs/storage/recorder.md](../docs/storage/recorder.md)) run there:
   - three writers;
   - the recording read back after a restart and after a power cut, compared by SHA-256;
   - the throughput measured on this board, with the medium named (MC-12.1).
4. **The flush:** what it reaches on this medium, from its driver's answer ([307-DRV-0055](307-DRV-0055-what-a-flush-reaches-per-driver.md)). A drive that refuses every flush makes the class `written`, not `flushed`.

## Acceptance criteria

1. On the A733, from the store on the disposable medium:
   - the example's segments are committed by three writers;
   - every one reads back after a restart, by SHA-256;
   - the segment in progress at a power cut is reported not committed.
2. The log names the medium, its partition and the durability class. The SSD's and the card's partitions are shown unwritten, by their digests before and after.
3. `docs/storage/recorder.md` and the profile's Article 4 row say what this board and medium reached.

## Related

[307-STO-0062](../issues-done/307-STO-0062-a-recorders-archive-in-the-store.done), [205-MOB-0023](205-MOB-0023-a733-boot-and-device-baseline.md), MOB's request "A733 native recorder acceptance on the cardless board" (`requests-MOB.md`).
