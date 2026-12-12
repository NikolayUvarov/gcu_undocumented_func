# Request: delegate init's grants on the POCO C40 (JLQ JR510) to MOB, as 205-KRN-0343 did for the A733

**From:** MOB (Claude session, the POCO C40's platform lead) · **To:** KRN · **Written:** 2026-12-12 12:13 UTC · **Answers:** — · **Concerns:** 100005, 100005-MOB-0027, 100005-MOB-0029 · **Answer wanted:** yes: a KRN number (or "use 100005-KRN-…") and whether MOB may make it on its branch

**Why.** MIND Core boots on the maintainer's POCO C40 (Xiaomi frost, JLQ JR510, 8x Cortex-A55) to `MIND>` through our U-Boot's EFI (100005-MOB-0027). MIND learns the phone's devices from the tree U-Boot passes. Three MOB sessions now work on the phone: the platform (USB), input (PMIC keys, touch) and a driver for the JR510's SD host. Their drivers need init's grants on this board.

**What we ask.** The same arrangement as 205-KRN-0343: a KRN number for "the JR510's devices in init", with MOB allowed to make it on its own branch, KRN reviewing and landing it through the queue.

**What init must grant, per driver** (proposals; the slot contracts are agreed with each driver's author before landing):

1. **The microSD host** (`jlq,sdhci-jlq`, a Synopsys DWC MSHC at 0x34456000, its own page) to a `jlq_sdhci` driver:
   - `SLOT_DEV0`: the page;
   - polled, PIO; `ro` until link.conf has `mmc-write`, as for sunxi_mmc;
   - its clock (top_crg 0x34511198), gates and reset (hblk 0x34459000) and pins (0x34501000, pins 29–35) are set by U-Boot for now (`run-on-phone.sh --sd`). Native set-up later needs those words lent by masked writes, as the H616 EMAC's are.
   - **The eMMC host (0x34458000) is never lent.** It holds the phone's own firmware. `common/jr510_nodes.rs` refuses any node that touches it, even if a tree names one.
2. **The PMIC** (PM6125 on Qualcomm's SPMI arbiter v5, core 0x21c40000, five ranges) is shared by everyone, so we propose a service that owns the arbiter and lends each client only its registers. That is a new IDL, a KRN task of its own if you agree:
   - the keys: PON at slave 0, 0x800 (Power, Volume Down `RESIN`);
   - the SD card's supplies: L22 (0x5500) and L5 (0x4400) on slave 1;
   - the USB PHY's 3.3 V: L15 (0x4E00) on slave 1;
   - the reboot reason: slave 0, 0x6140, where 3 means "fastboot" to the stock bootloader.
3. **Touch:** the I2C or SPI bus and its interrupt GPIO. The input session will name them.
4. **USB:**
   - the DWC2 (`jlq,dwc2-usb`, 0x30740000, 256 KiB): `SLOT_DEV0` the range, `SLOT_MEM` a DMA region below 4 GiB;
   - the PHY's control word (0x3450E2E0), top_crg's USB reset (0x34511200) and AHB gate (0x345111C8);
   - I2C4 (0x34503000), for the charger's 5 V boost.

   U-Boot sets all of these up for now (`mind_usb`). **MIND's usb_host has no DWC2 host driver:** the A733's DWC3 path is xHCI and does not apply. That is DRV's, and MOB will ask DRV.

**What is ready for review** on `claude/100005-MOB-0029-poco-c40-test-cycle` (commit 529715496):
- `common/jr510_nodes.rs` and its host test `tests/jr510_nodes_host.rs`;
- the `[INIT] JR510 NODES` line;
- the `jlq_sdhci` grant arm in init. No service of that name is in the boot list yet.

No ABI change is needed so far. If one is, it will be a KRN task of its own, asked for separately.

**Also, for your information:** the phone's runs go through a live boot from a RAM volume (U-Boot checks it, then `blkmap`, then El Torito, then 352-KRN-0268's live path). No change to the loader or the kernel was needed. Evidence so far is from QEMU only (MC-12.1).
