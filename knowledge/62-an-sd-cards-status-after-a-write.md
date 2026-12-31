# An SD card's status after a write: what Linux and U-Boot check

Read on 2026-12-30 by STO, for [100005-STO-0066](../issues-done/100005-STO-0066-a-mount-says-where-it-found-damage.done) (records lost from the store on a POCO C40's microSD). Read from the sources below. Nothing was run on a card.

## Why it matters

A card takes a write's data first and programs it after. While it programs, it holds DAT0 low. The status it gives before the data (the answer to CMD24 or CMD25) cannot tell of an error in programming. Such an error shows only in a later status: the answer to CMD12 after a write of several blocks, or to CMD13 (SEND_STATUS). A driver that reads neither answers "done" for a write the card reported as failed.

## What the drivers do

| Driver | After several blocks | After one block |
|---|---|---|
| Linux 6.12, `drivers/mmc/core/block.c` | Checks the error bits of CMD12's answer. Then asks CMD13 while the card is busy, and fails the write if an error bit was seen (`mmc_blk_card_busy`) | The same with CMD13 alone |
| U-Boot 2024.10, `drivers/mmc/mmc_write.c` and `mmc.c` | Sends CMD12, looks at whether it was answered, not at its bits. Waits by DAT0 where the host can, and then asks nothing. Elsewhere asks CMD13, and looks at its error bits only while the card is not ready | The same without CMD12 |
| `sunxi_mmc` of this repository (`main` 782d19f08b), both hosts | CMD12 is sent and its bits are dropped. No CMD13 | No CMD13 |
| `sunxi_mmc` since [100005-DRV-0162](../issues/100005-DRV-0162-a-cards-status-after-a-write.md) | CMD13 until the card is in its transfer state and ready; any error bit seen fails the write. On an SDHCI host also CMD12's answer. The Allwinner controller sends CMD12 itself and we know no register for its answer | CMD13 as after several |

- Linux' error bits: OUT_OF_RANGE, ADDRESS_ERROR, BLOCK_LEN_ERROR, WP_VIOLATION, CARD_ECC_FAILED, CC_ERROR and ERROR. In CMD12's answer it ignores OUT_OF_RANGE when no CMD23 gave the length. Its comment cites the SD physical layer 4.10, section 4.3.3: a card may report it after the last block though the sequence is right.
- When it has to recover a request, Linux fails it on an error bit in the command's answer, CMD12's or CMD13's, and a write also when the card is not ready for data (`mmc_blk_status_error`).
- A boot loader writes little and is followed by a check of what it wrote, so U-Boot's choice is no model for a store that acknowledges its writes. (This is a judgement, not something its source says.)

## What this does not say

- Whether the POCO's card ever reported an error. Our driver logs one only since 100005-DRV-0162.
- What a card does that loses data and reports nothing. Only reading back finds that.

## Sources

Facts only, no text taken.

| File | Licence | SHA-256 |
|---|---|---|
| Linux v6.12 `drivers/mmc/core/block.c` | GPL-2.0 | `0a85a23e445b83cc8279ab116f5365b33b5fac5b31d8aa5d23d15b60a05a250f` |
| U-Boot v2024.10 `drivers/mmc/mmc_write.c` | GPL-2.0+ | `7fa8e513021320bbde286cd741281a25293c70f233144d6352663c0dcce23c01` |
| U-Boot v2024.10 `drivers/mmc/mmc.c` | GPL-2.0+ | `d06f8f2edd1f9f439ea8279c2cbf916e6bb5de3e61906951754bd6dfb4716a7d` |
