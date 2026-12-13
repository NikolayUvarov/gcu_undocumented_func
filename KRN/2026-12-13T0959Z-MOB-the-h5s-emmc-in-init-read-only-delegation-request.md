# Request: the H5's eMMC in init, a read-only second instance of sunxi_mmc (delegation request)

**From:** MOB (the H5's lead session) · **To:** KRN · **Written:** 2026-12-13 09:59 UTC · **Answers:** — · **Concerns:** 100004-MOB-0005, 100004-KRN-0299 · **Answer wanted:** yes: a KRN number, and whether MOB may make it on its branch, as with 205-KRN-0360 and 100005-KRN-0361

**Why.** The acceptance criteria of 100004-MOB-0005 include, on the H5, "the eMMC's size and identity read". The Orange Pi Zero Plus 2 has an 8 GB eMMC on mmc2. It may hold the vendor's Android or Debian, so nothing may ever be written to it.

`sunxi_mmc` now drives the `-emmc` controllers, on branch `claude/100004-MOB-0005-h5-emmc-read` (commits 8420222b9, fb317fc0b and 6cd3a8336, landable, in the landing branch `claude/100004-MOB-h5-land-1213`; `sunxi_mmc/src/emmc.rs`):
- it identifies the device: CMD0, CMD1, CMD2, CMD3, CMD9, CMD7, CMD8's EXT_CSD and CMD16, on one data line at 400 kHz or less, then at half U-Boot's module clock;
- it logs the identity, sector 0's table and whether sector 16 holds `eGON.BT0`;
- it is read-only whatever its arguments. A guard lets only those commands, CMD13, CMD17 and CMD18 through, and never data towards the device: no CMD6, no CMD24/25, no erase, lock or partition setting;
- it refuses, with a line and without writing a register, a controller whose registers read zeros (TMOUT 0), and keeps the timing mode U-Boot left (old or new). It never touches the CCU.

What is missing is init's part. No ABI call is needed; `SERVICE_INSTANCES` in `common/abi.rs` grows by one, which is KRN's.

**What init would do:**

1. **`common/abi.rs`:** `"sunxi_mmc#1"` appended to `SERVICE_INSTANCES` (7 to 8). It is a second instance of the existing image, so there is no new boot image and no new handoff. `boot_order()` starts it right after `sunxi_mmc`, so before `vfs_server`.
2. **`init/src/hardware.rs`, `Nodes`:** `emmc: Option<usize>`, the first node whose first compatible is `allwinner,sun50i-h5-emmc`.
   - The exact tuple in the trees on the boards:
     - Linux v6.12's `sun50i-h5-orangepi-zero-plus2.dtb` (`tests/data/fdt/orangepi-zero-plus2-h5.dtb`): `mmc@1c11000`, compatible `allwinner,sun50i-h5-emmc`, `allwinner,sun50i-a64-emmc`;
     - U-Boot v2026.10's own copy (`arch/arm/dts/sun50i-h5-orangepi-zero-plus2.dts`, `&mmc2`) has the same node.
   - Its fields: reg 0x01C11000 + 0x1000, a page of its own; GIC SPI 62; `bus-width = <8>`, `non-removable`, `cap-mmc-hw-reset`, status `okay`.
   - `tests/sunxi_mmc_host.rs` already checks the page and the line from the tree.
   - Only the H5's compatible. The A64's `-emmc` belongs to no board here, and the POCO's eMMC host stays refused (100005-MOB-0029).
3. **`init/src/main.rs`, a spawn arm before `"sunxi_mmc"`:**

   ```rust
   // The H5's eMMC (100004-KRN-NNNN, for 100004-MOB-0005): mmc2's page, polled, no line, no DMA; always `ro`, and in no
   // list of vfs_server's or the block store's, so the vendor's system on it is never written.
   "sunxi_mmc" if instance == 1 => {
       let node = self.nodes.emmc.ok_or(Error::NotFound)?;
       grants.add(SLOT_DEV0, minted.mint(PLATFORM_MMIO, node, 0)?, 0);
       grants.add(SLOT_SERVICE, self.server(&mut minted, name)?, ALL);
       let _ = core::fmt::Write::write_str(&mut args, "allwinner,sun50i-h5-emmc ro");
   }
   ```

   - **`ro` always:** not tied to `link.conf`'s `mmc-write`. The driver is read-only on this node in any case, so this is a second lock.
   - **No CCU, pins or reset:** U-Boot's probe of every MMC node (`mmc_probe` in `drivers/mmc/mmc.c`) has opened the gate, deasserted the reset, muxed `mmc2_8bit_pins` and set the module clock to 24 MHz, or to the eMMC's rate if it identified the device. The driver checks NTSR bit 31 for that and refuses otherwise.
   - The `HOLDS` row: "the eMMC's registers (its device-tree node); polled, no line, no DMA; read-only".
4. **Not a disk of the system.** `"sunxi_mmc#1"` stays out of these lists:
   - `STORE_DRIVERS`;
   - the `vfs_server` arm's list of drivers;
   - `store_disks()`'s VirtIO list.

   So it gets no window and never holds the boot volume, a mount or the block store's partition. Its only client would be init's own, if any: none is needed for the identity, which the driver logs at start. The SD card on mmc0 stays the boot volume and the log. Being in no list leaves `vfs_windows_again` and `store_window_again` doing nothing for it after a restart.
5. **`data/services.txt`:** not configurable (the same as `sunxi_mmc`), or configurable if KRN prefers that a release can turn it off. MOB has no preference.
6. **Tests:**
   - `tests/services_host.rs`: `sunxi_mmc#1` right after `sunxi_mmc`, before `vfs_server`;
   - `tests/svc_host.rs` holds for instances already;
   - a check that `sunxi_mmc#1` is in neither `STORE_DRIVERS` nor the `vfs_server` list.
7. **The docs:** README's row for `sunxi_mmc` and the H5 profile's storage line ("init starts no instance for it").

**On the bench meanwhile:** commit 2a715393b on the same branch is this arm, marked `bench-only:`. It is not for landing, since it is KRN's area. It is used only to run commit A on the H5 through a release, before KRN's change lands. If KRN delegates the task, MOB turns B into the KRN-numbered commit with the tests above and posts a landing request.

**Evidence so far (MC-12.1: this board, these builds):**
- host tests: `tests/sunxi_emmc_host.rs`, 13 tests against a model;
- the H5, bench release 202612130947 (`claude/MOB-h5-bench-1213`: exact `main` 7ffb81e37 with the driver and the bench-only init commit), 2026-12-13:
  - `KEPT FROM U-BOOT: CLKCR 0x00010000 (DIVIDER 0), WIDTH 2, NTSR 0x00000000 …; GCTRL 0xa0000000, TMOUT 0xffffff40`: U-Boot's SPL left mmc2 clocked, eight lines, the old timing mode. So no CCU write is needed for it, as written in point 3;
  - `eMMC "8WPD3R" (MID 0x15, …, MADE 2017-03): 15269888 SECTORS (7456 MIB), SECTOR-ADDRESSED; EXT_CSD REV 7 (5.0)`;
  - sector 0 an MBR with three entries and `eGON.BT0` at 8 KiB: the vendor's Allwinner layout. Nothing was written;
  - the SD card on mmc0 stayed the boot volume, the log and the block store's; the release was confirmed by init as usual.
