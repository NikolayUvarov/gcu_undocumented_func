# POCO C40 microSD stop and recovery, 2026-12-26

[100005-MOB-0093](../../issues/100005-MOB-0093-poco-sdhci-stop.md)
concerns the JLQ JR510 SDHCI host for the removable card. The same
host logic also serves SDHCI PCI. The Allwinner native host and the
POCO eMMC are outside this change.

## Observation

At 15bbc5a0f, `sunxi_mmc/src/sdhci.rs` calls `exchange` for CMD12
after a multi-block transfer. If the transfer fails, `send` resets the
host lines and tries a stop before returning the original fault.
Both waits require DATA_INHIBIT to clear before issuing the stop.
When the controller holds this bit until the stop, both waits can
expire without issuing a command. The command deadline is one second.

For comparison, [U-Boot v2026.10, drivers/mmc/sdhci.c, lines 224–231](https://github.com/u-boot/u-boot/blob/5508406582f6f7120dce0c4b3059819a41788db2/drivers/mmc/sdhci.c#L224-L231)
(GPL-2.0-or-later) excludes DAT from the precondition for STOP_TRANSMISSION.
This is a behaviour observation. No source code was imported.

## Check

Run on the working branch from the repository root.

```sh
tmp=$(mktemp -d)
rustc --edition=2021 --test tests/jlq_sdhci_host.rs -o "$tmp/jlq"
"$tmp/jlq"
rm "$tmp/jlq"
rmdir "$tmp"
```

The model can hold DAT until a stop even after the host lines reset.
The driver still waits for the command line, the response, transfer
completion and DAT0 release. Check both the original CRC error and the
following read. The model cannot establish that the phone showed this
condition. The A142 Effector failure identified an I/O error opening
`journal.new`. Correlating it with this wait requires the card driver's
fault record with command index, interrupt and present state.

## Model results on LEG9, 2026-12-26

The driver at 327fdf7d5 built in release mode for AArch64 and x86-64.
In the first test version the fault snapshot itself read INT_STATUS and
cleared the simulated command inhibit. The model at 1d2329105 holds
that input independently. With this model and the old driver at
15bbc5a0f, three of the four new cases failed. The normal transfer hit
the CMD12 command deadline, CRC recovery did not send the stop, and
a permanently busy card timed out before the stop was issued.
The command inhibition and CMD7 guard case passed on both drivers.

With the fix at 1d2329105 all 18 JLQ tests passed. Other host suites
passed too (31 sunxi_mmc, 13 sunxi_emmc, 20 sunxi_sdio, 5 a733_mmc,
11 block and 21 FAT). The original SDHCI source on the paired branch
at 709ef2324 matched 15bbc5a0f (Git blob 2edfdfd07921711e5396f1d29aca8e0d3f08a8b0).
No handset or QEMU run is claimed here.
