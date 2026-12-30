# 100004-KRN-0305 — `init` starts `sun8i_emac` on the Zero 3, with the CCU, pin and syscon writes it needs

**Type:** kernel, `init`, ABI, handoff · **Owner:** `KRN` · **Priority:** P1 · **Status:** in progress (2026-11-30: in `main` since round 193, ABI 43 and handoff 44; the Zero 3 linked and got its address on `fast-test` afb3a8e54; the QEMU case of `NODE_UPDATE` and a card from `main` left) · **Blocked by:** — · **Main task:** [100004](100004-two-allwinner-boards-before-the-phone.md), for DRV's 100004-DRV-0120 · **Constitution:** MC-3.1, MC-3.7, MC-3.12, MC-12.3, MC-12.4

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

## Progress

2026-11-29, on `claude/100004-KRN-0305-sun8i-emac-on-the-zero-3`, after 100000-KRN-0279 (ABI 42, handoff 43). DRV's `claude/100004-DRV-0120-zero3-emac` 1eed6f97d is merged in; it lands first, once it has its `mind::about!` line (returned in round 192).

**The means, changed from step 1: two calls (ABI 43).**
- **`PLATFORM_DEVICE_TREE` (20)** is a read-only copy of the tree the firmware handed over, made as `PLATFORM_ACPI_TABLE` is.
  - `init` needs what a node says beyond its registers: the PHY's address, `phy-mode`, the delays and `local-mac-address`. The kernel's node table holds none of that.
  - The loader has already wiped `rng-seed` from it (100000-KRN-0279).
- **`NODE_UPDATE` (66)** is the masked write.
  - It works on a node's first range, 4-aligned.
  - It is refused in a range lent to a driver: every `PLATFORM_MMIO` range is now kept in `lent`.
  - It is refused over RAM, and over a register the kernel drives (`kernel_owns`: the LED's port block, the watchdog).
  - It answers the value read back, and logs `PLATFORM NODE n (…) REGISTER +off: old -> new`.
  - The status LED's port block is never written by it, so the kernel's LED writes and these never share a register, and no shared lock is needed.

**`init`:**
- `Nodes` gains `emac`, `ccu`, `pins` and `syscon`, the H616's by compatible.
- `emac_tree` reads the node from the tree's copy (`common/emac_setup.rs::read`).
- `emac_open` makes DRV's writes, then the syscon's low half:
  - the bus gate and reset;
  - the 25 MHz;
  - PI0–5 and PI7–16 at function 2, drive 3, no pull, with PI6 masked out of every word;
  - the syscon from `syscon_bits`: RGMII only, delays in 100 ps steps, TX up to 700, RX up to 3100.
- The arm:
  - the EMAC's page in slot 2;
  - 397 312 bytes of DMA, from the arena below 4 GiB and uncached on this tree;
  - the endpoint with the right to badge;
  - the arguments `allwinner,sun50i-h616-emac0 mode=… clock=0x… phy=… [mac=…]`.
- A restart asserts the reset, then opens it again.
- Ordering: `sun8i_emac` is boot image 56 (handoff 44), moved after `rtl8168` so it starts before `netstack`, which takes it as a wired card. It is configurable.
- The A64's EMAC is not started: its CCU and pins are not in DRV's list.

**Tests:**
- `nodes_host::the_zero_3s_emac_and_what_init_writes_for_it`:
  - the node reads as PHY 1, `rgmii-rxid`, 700 ps and no address;
  - the clock register is 0x00058000 → 0x00051C06, DRV's value;
  - the three nodes exist, each its own;
  - the PI words stay in port I with PI6 kept;
  - no other tree has the EMAC.
- `services_host`: the order. `boot_abi_host`: handoff 44, 56 images, 1312 bytes.
- `qemu_smoke.py`: `sun8i_emac NOT STARTED: NO DEVICE`.
- Built: `init` for both architectures, the kernel for both, the driver for aarch64. Kernel 8637 lines of the budget's 8640.

**Not made:** the QEMU case of `NODE_UPDATE` and `PLATFORM_DEVICE_TREE`. `virt` has no node `init` writes. Criterion 3 stays open for it and for the suites on the machines.

**Tested on the machines (2026-11-30)** on c5f85265d7, this chain's head 4118fdcd5d merged with 100004-KRN-0308, on `main` 8bb81e5c29, gate tag `check-c5f85265-k193`. Fifteen groups passed:
- i9: x86 keys, shell, tools; x86 network, TLS and Effector;
- acc1: x86 boot, display, shell, memory, clock; x86 services, storage, audio; x86 an update from the previous release;
- acc2: aarch64 programs, shell and four CPUs; aarch64 boot and fault containment; aarch64 an update from the previous release;
- x32: aarch64 the board from a device tree, under U-Boot; x86 USB image; x86 the updater and an update through the link;
- x32-2: host tests; aarch64 network, TLS and Effector; aarch64 an update through the link.

The U-Boot group and every suite that boots passed with `sun8i_emac` not started (no EMAC node in `virt`). The QEMU case of `NODE_UPDATE` and `PLATFORM_DEVICE_TREE` is still not made; the Zero 3's run is DRV's.

**Landed** in round 193: `main` 14962a5638, gate 64 of 64 groups (r193), every suite that boots among them.

**On the Zero 3, from `fast-test` afb3a8e54** (MOB and DRV, `KRN/2026-11-30T0510Z-MOB-the-boards-on-fast-test-afb3a8e54-0307-0279-0305-0306-seen.md`). That card is not built on `main`, so it is not evidence for criterion 4:
```
[INIT] STARTED sun8i_emac PID=15
[SUN8I_EMAC] allwinner,sun50i-h616-emac0: MAC 02:00:DC:0A:F2:6F (FROM ITS ARGUMENT), PHY 1 ID 0x4f51e91b (ITS ARGUMENT), PHY-MODE rgmii-rxid, 1000BASE-T ADVERTISED; RINGS 64 TX AND 128 RX AT 0xb5c5000
[SUN8I_EMAC] LINK UP: 1000 MBIT/S FULL DUPLEX
[NETSTACK] DHCP 192.168.2.143/24 GATEWAY 192.168.2.1 DNS 8.8.8.8 ON CARD 0
```
- **Not in the log:** the kernel's `PLATFORM NODE n (…) REGISTER` lines. The kernel printed them only to its console, which `uart_serial` had taken for the link. 100004-KRN-0309 puts them in the system log.
- `[NETSTACK] CARD 0: FRAME RING REFUSED (Invalid)`: `sun8i_emac` does not take the frame ring yet, which is DRV-0120's.

## Progress — 2026-12-13: the board's criterion on main (MOB)

Criterion 4 seen on release **202612130657**, exact `main` **7ffb81e37** (built on LEG9 from `claude/100004-MOB-zero3-devices` at that commit), Effector operation `20261213065834.711858282_001120` (slot A confirmed, B fallback); boot log collected by Effector (33848 bytes, SHA-256 `27735e305a6a83fac55b97f1bdd9905d0f0f160c7d48ea19bc0ae994e2611204`); the maintainer's Orange Pi Zero 3, its card, U-Boot SPL/U-Boot 2026.10 and TF-A BL31 v2.15.0 by the console's banner: `sun8i_emac` started (6.585 s), `LINK UP: 1000 MBIT/S FULL DUPLEX`, `DHCP 192.168.2.139/24`, and the kernel's `REGISTER` lines of the CCU (+0x97C, +0x970), the pins (+0x120 to +0x140) and the syscon (+0x30 to 0x00051C06). LEG9 pinged the board 20 of 20 (100004-DRV-0120). Criteria 1 to 3 are KRN's (the QEMU case of `NODE_UPDATE`, per the status line).

## Related

DRV's 100004-DRV-0120; [100004-KRN-0304](../issues-done/100004-KRN-0304-dma-regions-uncached-where-dma-is-not-coherent.done); [100004-KRN-0306](../issues-done/100004-KRN-0306-init-starts-bcm-fmac-on-the-h5s-mmc1.done) (the H5's Wi-Fi power pin, later through this call); 100004-PRT-0019 (the LED's port the kernel keeps).
