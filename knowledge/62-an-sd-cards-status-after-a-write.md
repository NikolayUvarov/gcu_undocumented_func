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

## How long a card may stay busy

Added on 2026-12-30 for [100005-DRV-0176](../issues/100005-DRV-0176-a-card-that-holds-a-write-for-seconds.md).

A card may hold DAT0 low between two blocks of a CMD25 as well as after the last one. A host that has a deep buffer takes the later blocks meanwhile, so "all blocks handed to the controller" does not mean that the card has them.

| Where | Linux's limit |
|---|---|
| Busy after a write, asked with CMD13 or by DAT0 (`block.c`, `MMC_BLK_TIMEOUT_MS`) | 10 s |
| The SDHCI driver's own timer for a command with data (`sdhci.c`), where no other time is set | 10 s |
| The data timeout given to the host for an SD card's write (`core.c`) | 3 s at most, 100 ms for a read. Its comment says that hosts are advised to allow over 500 ms where a card names 250 ms, and that 300 ms was too little for some cards |
| `sunxi_mmc` until 100005-DRV-0176 | 2 s and 10 ms a block |
| `sunxi_mmc` since | 10 s and 10 ms a block for a write, 2 s for the rest |

- **Seen on a card:** a POCO C40's 15,000 MiB microSD (boot 206, 2026-12-30) held a write of 32 sectors for longer than 2.32 s. PRESENT_STATE was 0x03e20106: a write active, DAT0 low. How long it would have taken is not known ([the board's page](../docs/boards/poco-c40-cmd25.md)).
- **After a failed write** Linux (`block.c`) asks CMD13. When the card is not ready it sends CMD12 and waits until it is. Then it asks an SD card with ACMD22 how many blocks it wrote (four bytes, the highest first), counts those as done and sends the rest again. If the card does not come back, it is reset. Data errors are tried twice more, others up to five times.
- Our driver does the same up to the count, which goes to the log alone. It does not repeat the write.
- **QEMU's card answers ACMD22 with the bytes in the wrong order,** the lowest first on a little-endian host: after a write of one block our driver, which reads the highest first as Linux does (`ntohl` in `block.c`), logs 16777216, which is 1 with its bytes turned about. `hw/sd/sd.c` copies the counter as the host holds it, in 8.2.2 and still in `master` on 2026-12-31. So a count from QEMU is read with that in mind, and the driver is not changed for it.

## What this does not say

- Whether the POCO's card ever reported an error. Our driver logs one only since 100005-DRV-0162.
- What a card does that loses data and reports nothing. Only reading back finds that.

## Sources

Facts only, no text taken.

| File | Licence | SHA-256 |
|---|---|---|
| Linux v6.12 `drivers/mmc/core/block.c` | GPL-2.0 | `0a85a23e445b83cc8279ab116f5365b33b5fac5b31d8aa5d23d15b60a05a250f` |
| Linux v6.12 `drivers/mmc/host/sdhci.c` | GPL-2.0 | `362b77b92cab1daacf1585caaea6a3c51c4912dd06b1341f1355d4c70f2efad0` |
| Linux v6.18 `drivers/mmc/core/core.c` | GPL-2.0 | `bb1b24227b5bef5af18346d9b2a60faef219b88c9543b5d2220577376bb06500` |
| U-Boot v2024.10 `drivers/mmc/mmc_write.c` | GPL-2.0+ | `7fa8e513021320bbde286cd741281a25293c70f233144d6352663c0dcce23c01` |
| U-Boot v2024.10 `drivers/mmc/mmc.c` | GPL-2.0+ | `d06f8f2edd1f9f439ea8279c2cbf916e6bb5de3e61906951754bd6dfb4716a7d` |
