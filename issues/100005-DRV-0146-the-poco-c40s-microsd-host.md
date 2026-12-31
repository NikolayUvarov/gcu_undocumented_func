# 100005-DRV-0146 — The POCO C40's microSD host: a MIND driver for the JLQ JR510's SDHCI

**Type:** driver · **Owner:** `DRV` (Claude session, for `MOB`) · **Priority:** P1 · **Status:** in progress (2026-12-13: the driver, its tests and the local CI on the branch; init's part landed in `main` with 100005-KRN-0361; the run on the phone waits) · **Blocked by:** the run on the phone (`MOB`) · **Roadmap:** H / 100005 (on the MOB-0027 branch) · **Constitution:** MC-3.1, MC-12.1, MC-12.2, MC-12.3

## Problem

MIND Core boots on the POCO C40 (Xiaomi `frost`, JLQ JR510) from its microSD card through our U-Boot's EFI and reaches `MIND>` ([100005-MOB-0027](../issues-done/100005-MOB-0027-poco-c40-first-light.done), on its branch). MIND has no driver for the phone's SD host, so it runs on a RAM disk: there is no log volume and no store on the card.

The microSD host is the second of the JR510's two `jlq,sdhci-jlq` hosts, at 0x34456000. It is a Synopsys DWC MSHC (vendor area "MSHC 3138302a", SDHCI 4.20). The first host, 0x34458000, is the eMMC, which holds the phone's bootloaders and must never be touched.

U-Boot's glue (`tools/jr510_uboot/files/drivers/mmc/jlq_sdhci.c` on the MOB-0027 branch) reads the card at 25 MHz on four lines, by PIO. It shows what differs from a plain SDHCI:

- **The card clock** is top_crg's divider (0x34511000 + 0x198) of the 800 MHz `pll_comm`; the controller's own divider stays at 0. The stock kernel's `sdhci-jlq` says the same: "JLQ controller does not use internal divider and instead directly control the GCC clock as per HW recommendation".
- **The hblk gates and reset** (0x34459000) must be open.
- **The PHY's drive delay line** is set for each clock, and the sample delay line is bypassed.
- **The pins** are the stock tree's.
- **The card supply** is PM6125 L22 at 2.95 V, and the I/O supply is L5, on SPMI slave 1.

## Plan

1. A ring-3 driver that serves `block.wit` as `sunxi_mmc` does, with the same card code.
2. Its contract with init and U-Boot, written here for the platform session that writes init's part.
3. Host tests on a register model of the MSHC.
4. The aarch64 build and the QEMU groups that touch block and storage.
5. A run on the phone, once init starts the driver there.

## The driver

**Where it lives: in the `sunxi_mmc` image, not a new one.** A new boot image would change `BOOT_SERVICES` in `common/abi.rs` and the boot handoff, which is `KRN`'s ABI.

The `sunxi_mmc` image already serves an SD card as `block.wit`'s `BLOCK_KIND_MMC` (7). Init already:

- starts it before `vfs_server`;
- lists it among `STORE_DRIVERS`;
- gives the log and store partitions it finds on it to `vfs_server` and the block store.

So the JLQ host costs no ABI change. Init only names a different node. The image's name stays `sunxi_mmc`, its log tag stays `[SUNXI_MMC]`, and its lines name the host.

**The code** (`sunxi_mmc/src/`):

- **`card.rs`:** the SD card's set-up, reads and writes. It now runs over a `Slot` trait (start, the bus width U-Boot left, three speeds, width, command, time). The Allwinner controller (`host.rs`) is one `Slot`, and an SDHCI host is the other. The set-up and the sequence of commands are unchanged.
- **`sdhci.rs`:** an SDHCI 2.00–4.20 host driven by the CPU through its buffer data port, polled, with no DMA and no interrupt line. Each wait has a deadline.
  - Commands, responses and blocks follow the standard. A long response is shifted back past the CRC byte the controller strips.
  - A transfer of several blocks ends with the driver's own CMD12 (R1b), as U-Boot's MMC core sends it on the phone. Auto CMD12 is not used: U-Boot never used it on this host.
  - On a failure, the command and data lines are reset, and a transfer of several blocks is stopped with CMD12.
  - The errors are named in `host.rs`'s terms, so the log's words and "each kind is said once" are the same for both controllers. The raw interrupt and present states go into the log too.
  - What a SoC adds is its `Platform`. `Standard` is the standard's case: the controller's own divider of its base clock.
- **`jlq.rs`:** the JR510's part.
  - **The card clock** comes from top_crg's divider when its page is lent: 400 kHz (divider 1999) for identification and 25 MHz (divider 31) after. The divider is written with its write-enable bits, and the gate is opened if it was closed. The register is read back. The controller's divider is left at 0.
  - **The PHY**, for each clock as U-Boot sets it:
    - the drive delay is half a period in 55 ps elements, at most 255 (EXTDLY, DC 126 at both speeds);
    - the sample delay line is bypassed;
    - tuning is off and `SW_TUNE_EN` is set;
    - the command conflict check is on;
    - 1 ms passes after each command before its status is cleared, as U-Boot's glue waits (`SDHCI_QUIRK_WAIT_SEND_CMD`). The stock kernel's driver does not wait, and whether the host needs it is not known.
  - **The fastest clock** is 25 MHz (U-Boot's tree's `max-frequency`). A card switched to high speed runs at 25 MHz with `HIGH_SPEED` set, as U-Boot ran it on the phone.
  - **Which hosts it refuses:**
    - every host but 0x34456000, by the address init passes (`reg=`);
    - the eMMC host 0x34458000 by name;
    - and, whatever the address, a host whose capabilities say an embedded slot or an 8-bit bus. The phone's microSD host reads 0x3D69D093, a removable slot without 8 bits.

    U-Boot's tree does not describe the eMMC host at all, so the kernel has no node to lend for it.
- **`main.rs`:** picks the host by the compatible string init passes:
  - the Allwinner ones, as before;
  - `jlq,sdhci-jlq`;
  - `mind,sdhci-pci` (a PCI SDHCI, class 08:05).

  The card's lines are the same for all of them. An SDHCI's identity and its state as U-Boot left it (version, capabilities, present state, host and clock control, vendor area) go into the log before anything is written.

**Writes.** Writes follow the boards' rule: read-only unless `link.conf` has the word `mmc-write`. A write-protected card is read-only whatever the word.

**Not done:** ADMA2, SDR50/SDR104 (the card's I/O stays at 3.3 V, `no-1-8-v`), card detect, and the eMMC.

## The slot contract (for init's part on the phone)

This is what the driver needs, for the platform session that writes init's part and asks `KRN` for it. Nothing here is in `main` yet.

1. **The node.** U-Boot's tree for the OS has `mmc@34456000`, `compatible = "jlq,sdhci-jlq"`, `reg = <0 0x34456000 0 0x1000>`, with `status = "okay"`. `ft_board_setup` sets the status on the MOB-0027 branch, so the kernel lists the node and can lend its page. The page holds nothing else the kernel drives. The eMMC host stays out of the tree.
2. **The unit `sunxi_mmc` on the phone.** Init finds the first node of compatible `jlq,sdhci-jlq` whose first range starts at 0x34456000, and grants:
   - `SLOT_DEV0`: `PLATFORM_MMIO` of that node, range 0. This is the one 4 KiB page: the standard registers, the vendor area (pointer at 0xE8; 0x140 on the phone, run 2) and the PHY at 0x300–0x30F.
   - `SLOT_SERVICE`: its endpoint, as for the boards.
   - **arguments:** `jlq,sdhci-jlq reg=0x34456000`, then ` ro` unless `link.conf` has `mmc-write`. With `ro`, the driver writes nothing to the card. For MIND's log and store on the card, the maintainer's `link.conf` carries `mmc-write`, as on the boards.
   - no DMA region and no interrupt line: everything is polled.
3. **The card clock: top_crg's page in `SLOT_DEV1` (recommended).**
   - Needs a node in the OS's tree for top_crg, for example `clock-controller@34511000 { compatible = "jlq,jr510-top-crg"; reg = <0 0x34511000 0 0x1000>; }`, added by U-Boot's `ft_board_setup` or by the platform's own tree.
   - Init lends its page whole in `SLOT_DEV1`. The driver reads and writes only +0x198, sd0's `clktx` divider.
   - **The cost (MC-3.1):** the page holds every other clock of top_crg, and a fault in the driver could change them. Like `sunxi_ir`'s page lent with R_PIO's registers, this goes into the phone's profile when it is granted. A narrower grant would be `KRN`'s to make: a capability for one register, or a call to init that sets the divider.
   - **Without `SLOT_DEV1`,** the driver works on the clock U-Boot left (25 MHz, or `clock=<Hz>` in its arguments). It uses the controller's own divider for identification and says so in the log. JLQ's driver says that divider is not used on this hardware. If it is not wired, the card is identified at 25 MHz, outside the SD specification's 400 kHz. Many cards answer anyway; a card that does not shows `NO CARD ANSWERED ACMD41`. The host tests show both cases on the model.
4. **Left on by U-Boot (init does nothing for these):**
   - PM6125 L22 at 2.95 V (the card) and L5 at 2.95 V (I/O), on SPMI slave 1;
   - the pins in sd0's function;
   - hblk's sd0 gates (bits 10:6 at 0x34459000) open and its reset (bits 11:6 at +0x10) released;
   - top_crg's `clktx` gate open at 25 MHz.

   U-Boot's boot script probes sd0 (`mind_sd`, then `mmc dev 0`) before it loads `BOOTAA64.EFI` from the same card, so these hold whenever MIND starts from the card. `bootefi`'s ExitBootServices is not expected to remove the MMC device: it has no DMA or OS-prepare flag. **This is not checked on the phone yet:** the driver's first log line shows the host's registers as found.

   If another boot path ever skips the probe, init would need hblk by `NODE_UPDATE` (a node for 0x34459000) and the LDOs over SPMI, which is the PMIC driver's area (100005-DRV-0144).
5. **What init then does with the card is unchanged.** `sunxi_mmc` is already in `STORE_DRIVERS`: init reads the card's MBR and gives the log partition (type 0x0E) to `vfs_server` and the store (0x7F) to the block store, as on the boards. MIND's aarch64 image for the card already has them: partitions 2 and 3, `be1afdfa-02/03`.

**KRN's answer (2026-12-12, `MOB/2026-12-12T1249Z-KRN-…-100005-krn-0361-delegated.md`):**
- For now U-Boot sets the clock, gates, reset and pins, and init lends none of top_crg, hblk or the pin controller's pages.
- The native set-up is a later `KRN` task, by `NODE_UPDATE` from a fixed list in `common/`.
- The platform session's init (100005-KRN-0361, `claude/100005-KRN-0361-poco-c40-init`) starts `sunxi_mmc` with `jlq,sdhci-jlq reg=0x34456000` and no `SLOT_DEV1`.

So on the phone the driver runs on point 3's second path: the controller's own divider of the 25 MHz U-Boot left. The first run on the phone will show whether that divider divides there. If it does not and the card does not answer at 25 MHz, the identification clock needs top_crg's divider. That would be one fixed `NODE_UPDATE` entry (+0x198), asked of `KRN` with the driver telling init the rate it needs, or a `KRN` grant of that one register.

## Acceptance criteria

- [x] A ring-3 driver for the JR510's microSD host serves `block.wit` as `sunxi_mmc` does, by PIO with no DMA, and refuses every host but 0x34456000.
- [x] Host tests on a register model of the MSHC (`tests/jlq_sdhci_host.rs`, 14 tests): the set-up the phone showed, PIO reads and writes, errors and deadlines, the PHY's registers, the refused hosts, the clocks.
- [x] The slot contract is written for init's part.
- [x] It builds for aarch64, and the existing `sunxi_mmc`, SDIO and `bcm_fmac` host tests still pass.
- [x] The aarch64 QEMU groups that touch block and storage pass (below).
- [x] `scripts/ci_local.sh` passes in full (four timing failures under load passed alone; below).
- [x] A QEMU case drives the SDHCI path: reads, and the block store's writes (below; a bench `init`, not for landing).
- [x] Init names it on the phone: `main`'s init (100005-KRN-0361, round 236) passes `jlq,sdhci-jlq reg=0x34456000` with the node's page alone and no `SLOT_DEV1`. Not yet seen running on the phone.
- [ ] On the phone, the card is set up, its log and store partitions are mounted, and a write survives a reboot.

## Related

- [100005-MOB-0027](../issues-done/100005-MOB-0027-poco-c40-first-light.done): the phone's first light, its U-Boot and the run that read the card (on its branch).
- [100004-MOB-0005](100004-MOB-0005-the-allwinner-mmc-controller.md): `sunxi_mmc`, the boards' SD driver whose card code this shares.
- 100005-DRV-0144: the phone's keys, over the same SPMI arbiter as the card's supplies.

## Progress (2026-12-12): tests and a QEMU case

**Host tests.** `tests/jlq_sdhci_host.rs` has 14 tests on the model, and `scripts/host_tests.sh` runs them. The existing `sunxi_mmc`, `sunxi_sdio` and `bcm_fmac` host tests still pass after the `Slot` change.

**The aarch64 QEMU groups that touch block and storage** (`scripts/ci_local.sh --group …`, on LEG9, commit d88df688a) all passed:
- the aarch64 build;
- boot and fault containment, where `sunxi_mmc NOT STARTED: NO DEVICE` still holds;
- USB image;
- files and the block store;
- the board from a device tree, under U-Boot;
- NVMe boot disk.

None of them has an SD host, so they show that nothing else changed, not that the SDHCI path works.

**The SDHCI path in QEMU, with QEMU's `sdhci-pci` and an `sd-card`.** `generic-sdhci` is a sysbus device that `virt` cannot take with `-device`, so it was not used. `init` does not start the driver on a PCI SDHCI. A bench branch, `claude/100005-DRV-0146-qemu-bench`, adds those lines (BAR0, `mind,sdhci-pci`). It is not for landing: `init` is `KRN`'s. On LEG9 (QEMU `virt`, AAVMF, 4 CPUs):
- **SDHCI 2.00** (`sdhci-pci`, version 0x2401, base clock 52 MHz from the capabilities), with a 64 MiB SDSC card. The driver identified it at 203 kHz and switched it to high speed:
  ```
  [SUNXI_MMC] SDSC CARD "QEMU!" (MID 0xaa, OEM "XY"): 131072 SECTORS (64 MIB), RCA 0x4567, 1 DATA LINE, HIGH SPEED, 50 MHZ OR LESS; …
  ```
  Init gave its FAT16 partition to vfs_server, which read it through the driver: `[VFS] MOUNTED FAT16 FROM MMC AS MODELS: (31 MB, READ-ONLY)`.
- **SDHCI 3.00** (`sd-spec-version=3`, version 0x2402), with a 4 GiB SDHC card holding a copy of MIND's image (another MBR signature) and `mmc-write` in `link.conf`.
  - Init chose the card's third partition as the block store's: `THE BLOCK STORE'S PARTITION: sunxi_mmc PARTITION 3 (ITS TYPE AND SUPERBLOCK)`.
  - The block store wrote it: 133 bytes of the partition changed in the card's file, with no failure in the log.
  - At the next boot, the block store read back the volume ID it had written (`volume-f4d39509cd4e4ae8`). It did not mount, because that volume's key was in keystore on the USB image, which QEMU's `--image` mode never saves. That comes from the bench, not the driver.
- **Not shown in QEMU:** four data lines, because no U-Boot left four there and QEMU's host starts at one. The JLQ part (top_crg, PHY, vendor area) exists only on the phone and in the model.

This is evidence for QEMU's SDHCI model only (MC-12.1). It says nothing of the JR510's host.

**The full `scripts/ci_local.sh`** (`MIND_SSHD` from an unpacked `openssh-server`, on LEG9, commit d88df688a) passes.
- Its first run failed every QEMU group, because the scratchpad's TMPDIR made QEMU's QMP socket path longer than 108 bytes. It was run again under a short TMPDIR.
- In that second run, 50 groups passed. Four x86 groups failed on timing while LEG9's load average reached 76 (three CI runs at once):
  - the Effector heartbeat gap (10 s against 5 s);
  - a capability count that moved by one between two readings in `top`;
  - `[WM] READY` too late;
  - the guest's clock 4.8 % fast against a 4 % limit, in "RAM above 4 GiB".

  None of these groups starts `sunxi_mmc`. Each passed when run again alone: "network, TLS and Effector", "the window manager" and "RAM above 4 GiB" together, then "keys, shell, tools" with its fixtures' build.

**After merging `main`** (12ae90cb2, with 205-MOB-0025's A733 profile now behind the `Slot` trait), these passed again on LEG9:
- the host tests;
- the aarch64 build;
- the aarch64 groups: boot and fault containment, USB image, files and the block store, the board from a device tree, and NVMe boot disk.

**A bench for the phone, ready, not run.** The bench branch also lets `init` start `sunxi_mmc` on the phone's `jlq,sdhci-jlq` node, at 0x34456000 only, with `reg=0x34456000` and no top_crg (so the controller's own divider is tried). Its aarch64 tree is built for `tools/jr510_uboot/run-on-phone.sh SOURCE --sd` (100005-MOB-0029). The phone was not touched: the maintainer says when the cycle may be used.
