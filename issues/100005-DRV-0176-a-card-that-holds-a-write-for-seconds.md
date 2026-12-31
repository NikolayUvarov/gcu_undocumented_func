# 100005-DRV-0176 — An SD card that stays busy for seconds inside a write is waited for

**Type:** driver (`sunxi_mmc`), a fault · **Owner:** `DRV` · **Priority:** P1 · **Status:** in progress (2026-12-31: tested, landing asked; the POCO left) · **Blocked by:** [100005-DRV-0162](100005-DRV-0162-a-cards-status-after-a-write.md) and [100005-MOB-0093](100005-MOB-0093-poco-sdhci-stop.md), which this branch holds; for the run on the POCO, its owner (MOB) · **Main task:** [100005](100005-the-x-prime-a15-max-tablet-a-mobile-ui-test-stand.md) · **Roadmap:** B, H / 100005 · **Constitution:** MC-4.8, MC-12.1, MC-12.3

**Asked by:** MOB, 2026-12-30, for [100005-MOB-0079](100005-MOB-0079-poco-card-recovery.md): "JR510 completion timeout after a multiblock write".

## Problem

On boot 206 of the POCO C40 (release A152, a driver without 100005-DRV-0162) a CMD25 of 32 sectors at sector 210328 ended with "no end of the transfer". An update stopped there. MOB's evidence: [the board's page](../docs/boards/poco-c40-cmd25.md).

What its registers say, by the SDHCI standard:

| Register | Value | Meaning |
|---|---|---|
| INT_STATUS | 0x00000000 | No error, no transfer complete, no request for another block |
| PRESENT_STATE | 0x03e20106 | Data inhibit, the data lines active, a write active. DAT1 to DAT3 high, **DAT0 low** |
| Stage | the transfer's end | All 32 blocks were in the controller's buffer |

DAT0 low with a write active is the card holding the line: it said "busy" and the controller waited for it. So the driver gave up on a live write. Its limit was 2 s and 10 ms a block, 2.32 s here. Linux allows a card 10 s after a write (`MMC_BLK_TIMEOUT_MS`), and its SDHCI driver gives a command with data 10 s as well: [knowledge/62](../knowledge/62-an-sd-cards-status-after-a-write.md#how-long-a-card-may-stay-busy).

After the limit the driver reset the controller's lines, sent CMD12 and answered `io`. It did not look whether the card was ready, so the next request could meet a card that still programmed.

This does not show why the card was busy for so long, nor that it would have ended within 10 s.

## Plan

1. **A write to a card may be busy for 10 s** (`WRITE_NS`, and 10 ms a block): between two blocks, after the last one, after CMD12, and while CMD13 says it programs. Reads, other commands and the Wi-Fi chips' SDIO keep their 2 s, so the limit is each command's own (`Command::wait_ns`).
2. **After a write that failed**, the card is asked with CMD13 until it waits for its next transfer, for 2 s at most. A card that still takes blocks gets a CMD12. The write stays failed and is not repeated: which of its sectors are on the card is not known to the client.
3. **The log says how far it came**: the blocks handed to the controller of those asked, the controller's own count of the rest (an SDHCI's BLOCK_COUNT), what CMD12 got, whether the card is ready again, and how many blocks it says it holds (ACMD22). A write's deadline is said each time, other kinds of failure once.
4. **A write that took a second or more is said too**, at each doubling. Otherwise a card that stalls would no longer be seen in the log.

Both hosts change, the SDHCI (`sdhci.rs`) and the Allwinner one (`host.rs`).

## What this does not cover

- **A card that is still busy after 10 s.** A write of 32 sectors then fails after 14.4 s (its limit, CMD12's 2 s, CMD13's 2 s) where it took 4.3 s before. Until the card is done the next requests fail as well, a read of one sector after 1 s, a write of several after about 5 s. The driver does not power the slot off or identify the card again.
- **The client's part.** `vfs_server` keeps a drive that failed slowly quiet for 10 s, and the updater's tries end before that. That is UPD's and STO's to judge.
- **The unequal FATs of boot 203.** This failure left both FATs whole.

## Acceptance criteria

- [x] Host tests on both register models: a card busy for 1, 3 and 9 s after the first, a middle or the last block of a CMD25, and after a CMD24, ends with the data on the card.
- [x] Past the limit the failure names the blocks handed over, the controller's count and CMD12's answer, and the next request succeeds once the card is ready. A card that stays busy costs a write of 32 sectors less than 15 s.
- [x] The tests fail with the old limit of 2 s, with the phone's own failure: the transfer's end, INT_STATUS 0, RESPONSE 0x900.
- [x] The driver writes and reads a card in QEMU (`sdhci-pci`), and ACMD22 counts the sectors written (Evidence, 2026-12-31).
- [x] All host tests, and the images of both architectures (LEG9, 2026-12-31, at a3df9d50a4: every host test file and every driver crate, none skipped).
- [ ] On the POCO: an update onto its card, and what the log says of slow writes (MOB).

## Evidence (2026-12-30, LEG9)

- **Host tests:** `jlq_sdhci` 27, `sunxi_mmc` 35, `sunxi_emmc` 13, `a733_mmc` 5, `sunxi_sdio` 20, `bcm_fmac` 70, `aic8800` 8, `aic8800_proto` 32, all passed.
- **With `WRITE_NS` at 2 s** one test of each model fails, at 3 s of busy.
- `sunxi_mmc`, `aic8800` and `bcm_fmac` (which share `host.rs`) build for x86-64 and aarch64 without a warning.

The models say nothing of a real card (MC-12.1).

**2026-12-31, LEG9, QEMU 8.2.2, aarch64 under TCG,** `sdhci-pci` with a card that holds the store's partition, a bench change of `init` that is not on this branch (log SHA-256 `08adcdec1aeae623e5c90ea709066a6f1e50bba326d2cbf2f8a4ca8b977687c6`):
- Files of 4,096, 262,145 and 4,194,305 bytes were put into the store, and read back the same after a restart.
- 262 writes, 8 of one block and 254 of several, each followed by CMD13. The start after that wrote nothing.
- ACMD22 was asked once, after a write of one sector: QEMU's card gave 1, its bytes in the wrong order ([knowledge/62](../knowledge/62-an-sd-cards-status-after-a-write.md#how-long-a-card-may-stay-busy)).
- The x86 `boot` and `normal` suites (41 passed) and aarch64's boot suite (22 passed), at 2ffe12e33b.

## MOB's change of the stop (100005-MOB-0093)

Reviewed and accepted: CMD12 is the command that frees DAT after several blocks, so it waits only for the command line, while CMD7 and every other busy command still wait for DAT. The standard asks for a free data line before a command with data or an R1b answer, except for an abort. This branch holds the change; one of its tests expects CMD13 after the write now (100005-DRV-0162).

## Related

[100005-STO-0066](../issues-done/100005-STO-0066-a-mount-says-where-it-found-damage.done), [knowledge/62](../knowledge/62-an-sd-cards-status-after-a-write.md).
