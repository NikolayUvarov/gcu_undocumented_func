# 307-KRN-0377 — The store's partition on the boot volume's disk first: a second MIND disk no longer costs a board its store

**Type:** `init` · **Owner:** `KRN` · **Priority:** P2 · **Status:** open · **Blocked by:** — · **Roadmap:** [307](307-the-stores-own-partition.md) · **Constitution:** MC-4.11, MC-9.3, MC-12.1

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

- [ ] A host test of the choice: one on the boot disk and one elsewhere; two on the boot disk; none on it.
- [ ] A QEMU check with a second disk that carries a MIND image: the store is the boot disk's and durable.
- [ ] On the Zero 3 with the stick in, recorded with the firmware and build IDs (MOB's run). A compile is not evidence (MC-12.1).

## Related

- [307-KRN-0177](../issues-done/307-KRN-0177-the-stores-own-partition-classified-and-granted.done): the store's own partition, classified and granted.
- [307-KRN-0236](307-KRN-0236-the-copys-partition-on-a-real-machine.md): the copy's partition on a real machine.
