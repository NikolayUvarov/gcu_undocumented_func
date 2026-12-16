# 307-KRN-0377 — The store's partition on the boot volume's disk first: a second MIND disk no longer costs a board its store

**Type:** `init` · **Owner:** `KRN` · **Priority:** P2 · **Status:** in progress (2026-12-13: made on `claude/307-KRN-0377-store-on-the-boot-disk`) · **Blocked by:** — · **Roadmap:** [307](307-the-stores-own-partition.md) · **Constitution:** MC-4.11, MC-9.3, MC-12.1

## Problem

MOB's remark of 2026-12-13 (`KRN/2026-12-13T0930Z-MOB-a-second-mind-disk-costs-a-board-its-store.md` on `internal-dev-messages`). On the Zero 3, `main` 7ffb81e37, twice, a USB stick holding a MIND image sat in the USB-A socket at boot. init logged:

- `[INIT] THE STORE'S PARTITION REFUSED: 2 CANDIDATES, NONE TAKEN`;
- one candidate on `usb_storage`, one on `sunxi_mmc`;
- then `[BLOCKSTORE] READY … DURABILITY=VOLATILE`.

The boot volume was plainly the card's. Refusing an ambiguous store is safe ([307-KRN-0177](../issues-done/307-KRN-0177-the-stores-own-partition-classified-and-granted.done)), but an installer stick or a second card in a reader then silently costs the machine its persistence.

## Plan

1. **Among the candidates,** init takes the one on the boot volume's disk: the driver and the window the loader's volume came from.
2. **It refuses,** as now, only when that disk has none or several, or when the boot volume's disk is not known.
3. **Its line** names the candidate taken and the ones left, with their drivers.

## Acceptance criteria

- [x] A host test of the choice: one on the boot disk and one elsewhere; two on the boot disk; none on it.
- [x] A QEMU check with a second disk that carries a store candidate: the store is the boot disk's, and the other is not written (`usb_image_smoke.py`, x86_64, 2026-12-13).
- [ ] On the Zero 3 with the stick in, recorded with the firmware and build IDs (MOB's run). A compile is not evidence (MC-12.1).

## Progress (KRN, 2026-12-13)

- **`libmind/src/partition.rs`:**
  - `holds_volume(table, start, sectors)`: a disk holds the boot volume when a partition sits at the loader's volume's start and length;
  - `choose(on_boot, boot_disks)`: the only candidate, or else the only one on the boot volume's disk when one disk alone holds that volume.
- **`init`'s `look_for_store_partition`:**
  - marks each candidate by its disk, and counts the disks that hold the boot volume;
  - with two candidates or more, takes the chosen one and names the ones left;
  - a refusal now says how many candidates were on the boot volume's disk and how many disks hold that volume.
- **`tests/partition_host.rs`:** `the_store_on_the_boot_volumes_disk_is_taken_among_two` passes, with MOB's case: the same signature, partition 1 at another start.
- **`tests/usb_image_smoke.py`:**
  - its two-candidate case now expects the stick's partition taken and the NVMe disk's named and not written;
  - a new case keeps the refusal: two candidates on the NVMe disk alone, with the stick's made blank.
- **init** builds for x86_64 and aarch64. In the kernel session's container, after `build (x86)`, `x86: USB image` passed in 238 s, with both cases.

## Related

- [307-KRN-0177](../issues-done/307-KRN-0177-the-stores-own-partition-classified-and-granted.done): the store's own partition, classified and granted.
- [307-KRN-0236](307-KRN-0236-the-copys-partition-on-a-real-machine.md): the copy's partition on a real machine.

## Progress (2026-12-16, KRN)

- In main since round 243 (91e1d56e1; gate r243f on candidate 70e9be57ac32, every group of `scripts/ci_local.sh --list` green on acc1, acc2, x32 and x32-2, no rerun).
- **Still open.** Criterion 3, the Zero 3's run with the stick in, is MOB's.
