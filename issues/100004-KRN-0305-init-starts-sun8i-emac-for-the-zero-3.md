# 100004-KRN-0305 — `init` starts `sun8i_emac` on the Zero 3, with the CCU, pin and syscon writes it needs

**Type:** kernel, `init`, ABI, handoff · **Owner:** `KRN` · **Priority:** P1 · **Status:** open (2026-11-29) · **Blocked by:** [100000-KRN-0279](100000-KRN-0279-random-bytes-on-a-cpu-without-rndr.md) (order of work and of ABI versions alone) · **Main task:** [100004](100004-two-allwinner-boards-before-the-phone.md), for DRV's 100004-DRV-0120 · **Constitution:** MC-3.1, MC-3.7, MC-3.12, MC-12.3, MC-12.4

## Problem

DRV asked on 2026-11-30 (`KRN/2026-11-30T0030Z-DRV-for-100004-drv-0120-…` on `internal-dev-messages`), after MOB's `KRN/2026-11-29T2040Z-…` item 2.

The Zero 3's Gigabit Ethernet is `ethernet@5020000` (`allwinner,sun50i-h616-emac0`, an RGMII PHY). DRV's `sun8i_emac` serves `net.wit` 1.3, polled, as `rtl8168` does.

The card's U-Boot is built with `CONFIG_NO_NET`, so nothing has set the EMAC up at the handoff:
- the bus clock is gated and the reset held;
- the pins PI0 to PI16 are disabled;
- the syscon's EMAC clock register is at its reset value.

Those registers live in nodes no driver holds:
- the CCU, at 0x03001000;
- the pin controller, at 0x0300B000, whose page also holds the status LED's port, which the kernel drives (100004-PRT-0019), so `kernel_owns` refuses to lend it;
- the syscon, at 0x03000000.

## Plan

1. **A masked write the kernel makes for `init`** (ABI 43, after 0279's 42).
   - The call is `PLATFORM_REGISTER_UPDATE`, taking a node index, a byte offset in its range 0, a mask and a value.
   - The kernel reads the 32-bit register, keeps the bits outside the mask, writes, and reads it back, all under the lock it takes for its own LED and watchdog writes.
   - It is refused for an offset outside the range, and for a node whose pages are lent to a driver.
   - It is allowed for a page the kernel holds itself (the LED's port), since the kernel does the write.
   - Each write is logged: `PLATFORM NODE n (…) REGISTER +off: old -> new`.
   - Only the platform privilege calls it, which `init` alone holds. Which values it writes is `init`'s policy (MC-3.7).
2. **`init`'s steps before the start,** in DRV's order:
   1. CCU +0x97C: bit 0 (the gate) and bit 16 (the reset deasserted).
   2. CCU +0x970: bits 31 and 30, the 25 MHz to PI16.
   3. The pins: function 2 for PI0–5 and PI7–16, PI6 left as it is; drive level 3; no pulls.
   4. The syscon +0x30: `(cur & 0xFFFF0000) | (tx_ps/100)<<10 | (rx_ps/100)<<5 | 1<<2 | 2`, from the node's `allwinner,tx-delay-ps` and `allwinner,rx-delay-ps`.
3. **A boot image `sun8i_emac`** (a new handoff version). It starts before `netstack`, which takes it as a wired card. It is configurable as `rtl8168` is. It starts for the first enabled node compatible with `allwinner,sun50i-h616-emac0` or `allwinner,sun50i-a64-emac`; elsewhere `NOT STARTED: NO DEVICE`.
   - SLOT_SERVICE is its endpoint.
   - SLOT_DEV0 is the node's range 0 (64 KiB at 0x05020000), shared with nothing.
   - SLOT_MEM is a DMA region of at least 397 312 bytes, below 4 GiB, uncached on that tree (100004-KRN-0304).
   - It gets no line. SPI 14 can be lent later.
   - Its arguments are the compatible, `phy=` (the reg of the node `phy-handle` names), `mode=` (`phy-mode`) and `clock=` (the syscon's value written). `mac=` is added only from `local-mac-address`.
4. **Stop and restart.** Before the region is cleared or reused, `init` asserts CCU bit 16 through the same call. The driver soft-resets the EMAC on each start.
5. **Tests:**
   - `nodes_host` on the Zero 3's tree: the node, `phy=1`, `mode=rgmii-rxid` and `clock=0x00051c06`;
   - the kernel's masked write in a host or QEMU case:
     - QEMU `virt` has no EMAC, so a test tree adds a `mind,test-registers` node on RAM the kernel refuses to lend, and a `PLATFORM_REGISTER_UPDATE` is refused there;
     - a test device's page shows a masked write changing only its bits;
   - every suite that boots passes.
6. **Docs:** `docs/api` (the call, ABI 43), `docs/profile/bootstrap.md`'s row, and the H618 board's profile (the CCU and the pins written by the kernel for `init`).

## Acceptance criteria

- [ ] `PLATFORM_REGISTER_UPDATE` writes only the masked bits of a register in a node no driver holds, logs it, and refuses anything else; ABI 43, the history line and `docs/api` updated.
- [ ] `init` sets the EMAC's clock, reset, pins and syscon from the tree and DRV's values, then starts `sun8i_emac` with its region and arguments; elsewhere `NOT STARTED: NO DEVICE`.
- [ ] Host tests and the QEMU case pass; every suite that boots passes.
- [ ] On the Zero 3, `sun8i_emac` links and `netstack` gets an address by DHCP (DRV's run). Not claimed until seen.

## Related

DRV's 100004-DRV-0120; [100004-KRN-0304](100004-KRN-0304-dma-regions-uncached-where-dma-is-not-coherent.md); [100004-KRN-0306](100004-KRN-0306-init-starts-bcm-fmac-on-the-h5s-mmc1.md) (the H5's Wi-Fi power pin, later through this call); 100004-PRT-0019 (the LED's port the kernel keeps).
