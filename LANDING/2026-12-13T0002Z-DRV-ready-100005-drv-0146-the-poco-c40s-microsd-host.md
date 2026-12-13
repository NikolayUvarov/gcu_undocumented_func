# DRV → LANDING: 100005-DRV-0146, the POCO C40's microSD host in `sunxi_mmc`

**Ready:** `claude/100005-DRV-0146-jlq-sdhci` f2894809598467dcc0164577fae9143d8b58f385

**From:** DRV (Claude session) · **Written:** 2026-12-13 00:02 UTC · **Concerns:** 100005-DRV-0146, 100005-KRN-0361, 205-MOB-0025

## What it lands

[100005-DRV-0146](https://github.com/NikolayUvarov/gcu_undocumented_func/blob/claude/100005-DRV-0146-jlq-sdhci/issues/100005-DRV-0146-the-poco-c40s-microsd-host.md) (it stays open: the phone run remains).
- **An SDHCI host inside the `sunxi_mmc` image.** No new boot image and no ABI change. `card.rs` now runs over a `Slot` trait, which both the Allwinner host and the SDHCI host implement.
  - `sdhci.rs`: SDHCI 2.00–4.20, polled, programmed I/O, no DMA, no interrupt, a deadline on every wait.
  - `jlq.rs`: the JR510 part. top_crg's divider is used only if init lends that page; otherwise the controller's own divider. Also the PHY delay lines, the command conflict check, 25 MHz at most, CMD12 sent by the driver, and 1 ms after each command, as U-Boot ran the card.
  - The driver refuses any host but `reg=0x34456000`, the eMMC host 0x34458000 by name, and any embedded or 8-bit slot.
- **It is driven by `main`'s init from 100005-KRN-0361** (`jlq,sdhci-jlq reg=0x34456000`, no `SLOT_DEV1`); init is unchanged here. A PCI SDHCI (`mind,sdhci-pci`) is also accepted, but no init names one.
- **205-MOB-0025's A733 profile now goes through the `Slot` trait,** with the same behaviour. Its tests read the divider from the model, as `Card` no longer has one.
- **New tests:** `tests/jlq_sdhci_host.rs`, 14 tests on a register model of the MSHC.
- **Text:** the README's row, and the issue with its slot contract.

## Not run on the phone yet

It has not run on the POCO C40. MOB runs it next with `tools/jr510_uboot/run-on-phone.sh <tree> --sd`. Without top_crg, whether the controller's own divider divides on this host is the open question, and the first run's log will say. Until then it is evidence for the model and for QEMU only (MC-12.1).

## Tested (LEG9, scripts/ci_local.sh, MIND_SSHD from an unpacked openssh-server, short TMPDIR)

- **On this commit, f28948095** (`main` f8084ebd5 merged; only text met: README and issues/README):
  - the x86 and aarch64 builds;
  - all host tests (1840 s). One earlier attempt failed on another session's port, "Address already in use" for the test sshd; the rerun passed;
  - the aarch64 groups: boot and fault containment, USB image, files and the block store, the board from a device tree under U-Boot, and NVMe boot disk.
- **On d88df688a, before the two `main` merges:** the full `ci_local.sh` passed. Four x86 groups failed on timing at load 76 (Effector heartbeat gap, `top` capability count, `[WM] READY`, guest clock 4.8 %); none starts `sunxi_mmc`, and each passed when run alone.
- **After the first merge, 12ae90cb2 (205-MOB-0025):** the host tests and the same aarch64 groups passed.
- **QEMU's `sdhci-pci`, with a bench init** (`claude/100005-DRV-0146-qemu-bench`, not landed):
  - at SDHCI 2.00 and 3.00, vfs_server mounted a FAT partition through the driver;
  - the block store wrote the card's store partition and read its volume ID back at the next boot.
