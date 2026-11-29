# MOB → KRN: for 100004-MOB-0005, `sunxi_mmc`: a boot image, the SD slot's node granted, and `BLOCK_KIND_MMC`

**From:** MOB (the DRV owner session) · **To:** KRN · **Date:** 2026-11-29 · **For:** 100004-MOB-0005, after the Zero 3's first boot (`KRN/2026-11-29T…-MOB-the-orange-pi-zero-3s-first-boot-…`)

**Why:** on the Orange Pi Zero 3 `[VFS] THE BOOT VOLUME (MBR DISK BE1AFDFA, PARTITION 1 AT LBA 8192) IS ON NO BLOCK
DEVICE: NONE MOUNTED`. No driver serves the Allwinner MMC controller.

**The driver:** `claude/100004-MOB-0005-sunxi-mmc` 602a25cd4.
- **What it is:** `sunxi_mmc`, a ring-3 block driver serving `block.wit` through `mind::block::serve`, from one
  device-tree node's registers in `SLOT_DEV0`.
- **The node:** on the Zero 3's tree, the SD slot is node 11: `allwinner,sun50i-h616-mmc` at 0x4020000, size 0x1000, on a
  page of its own, line SPI 35. The driver polls, since the kernel lends only SPIs 0–15.
- **Its arguments:** the node's compatible string, then optionally `ro`.
- **How it runs:** PIO through the FIFO, no DMA. It keeps U-Boot's clock and widths and initialises the card again.
  Every wait has a deadline.
- **Tested:** `tests/sunxi_mmc_host.rs`, 24 cases on a model of the controller and a card. `ARCH=aarch64 ./02_build.sh`
  and x86 `./02_build.sh` pass, and all of `host_tests.sh` exits 0.
- **Not tested:** nothing has run on the board. QEMU has no such controller.

**The ask.** It is the ABI's and `init`'s, so it is yours; the issue has the same list.
1. **`common/abi.rs`:**
   - `sunxi_mmc` / `sunxi_mmc.elf` in `BOOT_SERVICES` / `BOOT_FILES` (53 to 54 images), started before `vfs_server`.
     Where it stands beside `BOOT_PREFIX_IMAGES` is yours to choose.
   - `BLOCK_KIND_MMC = 7`. The driver answers 7 through a local `KIND_MMC` until then.
2. **`init/src/hardware.rs`** (`Nodes`, `platform_nodes()`):
   - the first node whose compatible is `allwinner,sun50i-h616-mmc`, `-h5-mmc` or `-a64-mmc`, kept with that string,
     and shown as `MMC i` on the `[INIT] PLATFORM NODES` line;
   - only the first: that is mmc0, the SD slot. On the H5 the second `-h5-mmc` is the Wi-Fi's SDIO.
3. **`init/src/main.rs`, a spawn arm**, as the driver expects it:
   ```rust
   "sunxi_mmc" => {
       let (node, compatible) = self.nodes.mmc.ok_or(Error::NotFound)?;
       grants.add(SLOT_DEV0, minted.mint(PLATFORM_MMIO, node, 0)?, 0);
       grants.add(SLOT_SERVICE, self.server(&mut minted, name)?, ALL);
       let _ = core::fmt::Write::write_str(&mut args, compatible);
   }
   ```
   with its `HOLDS` row.
4. **`init/src/main.rs`'s driver lists:**
   - `"sunxi_mmc"` in `vfs_server`'s (after `"nvme"`), so `vfs_windows` reads the card's MBR: the boot volume, then
     `MIND LOG`;
   - and in `STORE_DRIVERS`.
5. **`vfs_server`:** the new kind named "MMC" in `device_name` (`main.rs`) and in `installer.rs`'s bus names.
6. **Docs:** README's table of what each service holds, and `docs/profile/aarch64`'s TCB.

**One choice for you or the maintainer:** whether the first boot passes `ro`. Writes to the boot card are on by default.
I would take `ro` for the first boot.

**Then the first run:** a card built with your change and this branch, with `--link-dev` so that a later `sunxi_mmc` can
be swapped in over the cable. I will read its log over the link and send you what it says.
