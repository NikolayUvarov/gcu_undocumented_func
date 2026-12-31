# 100005-DRV-0162 — A write to an SD card is done once the card's status after it says so

**Type:** driver (`sunxi_mmc`), a fault · **Owner:** `DRV` · **Priority:** P1 · **Status:** in progress (2026-12-30: the driver, its host tests and QEMU on `claude/100005-DRV-0162-a-cards-status-after-a-write`; the boards left) · **Blocked by:** for the runs on the POCO and the boards, their owner (MOB) · **Main task:** [100005](100005-the-x-prime-a15-max-tablet-a-mobile-ui-test-stand.md) · **Roadmap:** B, H / 100005 · **Constitution:** MC-4.8, MC-12.1, MC-12.3

**Asked by:** STO, 2026-12-30, for [100005-STO-0066](../issues-done/100005-STO-0066-a-mount-says-where-it-found-damage.done) (records lost from the store on the POCO C40's card).

## Problem

A card takes a write's data, then programs it. An error it meets while programming is only in a status asked for afterwards: the answer to CMD12 after several blocks, or to CMD13 (SEND_STATUS). The driver dropped the first and never sent the second, so a write the card had reported as failed was answered as done. The block store and the FAT then acknowledged what was not on the card. What Linux and U-Boot check: [knowledge/62](../knowledge/62-an-sd-cards-status-after-a-write.md).

Whether the POCO's card ever reported such an error is not known. Nothing logged it.

## Plan

1. **After every write, CMD13** until the card is back in its transfer state and ready for data, within the 2 s a busy card already had. Its error bits fail the write as `io`. A status clears the bits it reports, so those of every CMD13 are kept until the card is done.
2. **CMD12's own status** is checked where the driver sends that command: the SDHCI host (`sdhci.rs`), so the POCO.
3. **The Allwinner host** (`host.rs`) lets the controller send CMD12. Where the controller keeps the answer is not known (below), so CMD13 alone judges those writes, and the driver logs RESP1 once, after the first write of several sectors, beside the word the CSD left there.
4. **The log** names the command, the status and its bits, with the request's first sector. CMD12's and CMD13's errors count as kinds of their own, so an earlier error of a command does not hide them.

OUT_OF_RANGE stays out of these checks, as before: a card may report it after several blocks that end at its last sector, and the driver never asks past the card.

## What this does not cover

- **An error in the automatic CMD12's answer on the Allwinner boards.** An error the card met before that CMD12 may be in its answer alone, since the answer clears it. Linux' `sunxi-mmc.c` and U-Boot's `sunxi_mmc.c` read no register for it (both read on 2026-12-30), and we have no manual that says. Sending CMD12 by hand there would show it, but would change how every write ends on three boards, untested. The logged RESP1 is to settle it: a status of its own, in the state `rcv` (6), would be CMD12's.
- **A card that loses data and reports nothing.** Only reading back finds that.

## Acceptance criteria

- [x] Host tests on both register models: ERROR, CC_ERROR, CARD_ECC_FAILED and WP_VIOLATION in CMD13's status only fail a write of one and of several sectors, and in CMD12's only one of several on the SDHCI host; the next write succeeds. A card still programming is asked again, an error it says meanwhile is kept, and one that never ends is a deadline.
- [x] The tests fail without the change: with no CMD13, with CMD12's status dropped, and with only the last CMD13 judged.
- [x] The driver writes and reads a card in QEMU (`sdhci-pci`) with the new commands.
- [ ] On the POCO: a boot that writes its card, and what the log says of it (MOB).
- [ ] On an Allwinner board: a boot that writes its card, and RESP1's line (MOB).

## Evidence (2026-12-30, LEG9)

- **Host tests at 7b4e4ed38:** `sunxi_mmc` 33, `jlq_sdhci` 18, `sunxi_emmc` 13, `a733_mmc` 5, `aic8800` 8, `aic8800_proto` 32, all passed.
- **Mutations** (before the last wording of the log): without CMD13, 3 tests of `jlq_sdhci` and 2 of `sunxi_mmc` fail; with CMD12's status dropped, 2 of `jlq_sdhci`; with only the last CMD13 judged, one of each.
- **The aarch64 image** builds, and the gate's group "aarch64: boot and fault containment" passed. Its machine has no SD host, so it shows only that the image is whole.
- **QEMU** (`virt`, 4 CPUs, TCG; `sdhci-pci` with a 64 MiB SDSC card that held the only store partition). The image was 7b4e4ed38's with an init of the bench that starts `sunxi_mmc` on that PCI device; the change to init is not in the branch. Objects of 4096, 262145 and 4194305 bytes went into the store, the machine was started again, and all three read back whole. QEMU's trace of the first boot has 262 writes (8 CMD24, 254 CMD25), each followed by one CMD13, after CMD12 where there was one, and no other CMD13. The second boot wrote nothing.
- **What QEMU does not show:** its card programs at once and never reports an error, so no CMD13 was asked twice there. That path has host tests alone. Nothing ran on a board.

## Related

- [100005-STO-0066](../issues-done/100005-STO-0066-a-mount-says-where-it-found-damage.done), [100005-DRV-0146](100005-DRV-0146-the-poco-c40s-microsd-host.md), [100004-MOB-0005](100004-MOB-0005-the-allwinner-mmc-controller.md), [205-MOB-0025](205-MOB-0025-a733-mmc-v5p3x.md).
- MOB's `codex/100005-MOB-0093-poco-sdhci-stop` changes the wait before CMD12 in `sdhci.rs`, a few lines away; the two do not overlap.
