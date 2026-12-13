# 100004-DRV-0120 — `sun8i_emac`: the Orange Pi Zero 3's Gigabit Ethernet (the Allwinner sun8i EMAC and its RGMII PHY)

**Type:** driver · **Owner:** `DRV` · **Priority:** P1 · **Status:** open (2026-12-11: driver in `main` since 998f2c195; Ethernet link, DHCP and Effector observed; complete named LAN-ping acceptance remains) · **Blocked by:** remaining board evidence, not a pending KRN landing · **Main task:** [100004](100004-two-allwinner-boards-before-the-phone.md) · **Roadmap:** track H · **Constitution:** MC-1.5, MC-2.3, MC-6.1, MC-12.1, MC-12.3

## Status reconciliation — 2026-12-11

The driver landed in `998f2c195` on 2026-11-30. KRN-0305 records the actual
`sun8i_emac` start, 1000 Mbit/s link and DHCP on `fast-test` afb3a8e54;
the December 7 handoff records the Zero 3 online over Ethernet, and its exact
main release 202612071701 subsequently completed an Effector slot update.
These are named observations, not the full switch/cable/LAN-ping criterion.
KRN's init and uncached DMA support are no longer landing blockers.

Checked against main `3621ddd96` and the landing records. Dated progress
below describes its original configuration; see the [status audit](../issues-audit/2026-12-11-board-task-status-audit.md).

## Problem

**The maintainer (2026-11-29):** network on the Orange Pi boards, then the Effector agent over it, so the boards update fast and by themselves.

**The Zero 3's Wi-Fi first is not possible.** Its chip, the Unisoc UWE5622, has no node in the tree, no public driver and no public documentation. Its Gigabit Ethernet has all three, so the Zero 3's network comes from there first.

**What the tree says** (`tests/data/fdt/orangepi-zero3-h618.dtb`, Linux v6.12's):
- `ethernet@5020000`: `allwinner,sun50i-h616-emac0`, then `allwinner,sun50i-a64-emac`; 64 KiB at 0x05020000; SPI 14; enabled.
- Its clock and reset: the CCU's bus gate and reset of EMAC0.
- `syscon` → `syscon@3000000`, the system controller.
- `phy-mode = "rgmii-rxid"` and `allwinner,tx-delay-ps = <700>`.
- `phy-supply`: the AXP313a's `dldo1`, `vcc3v3`, always on.
- Its pins: PI0–PI5 and PI7–PI16 as `emac0`, `drive-strength = <40>`. PI16 is EPHY_25M, a 25 MHz output for the PHY.
- `ethernet-phy@1` under `mdio`: `ethernet-phy-ieee802.3-c22`, MDIO address 1.
- No `local-mac-address`.

**This is the sun8i EMAC family** (H3, H5, A64, H6, H616): a DMA that walks linked lists of four-word descriptors, and an MDIO master. The H616 manual's chapter 6 describes it.

**Nothing opens it before MIND Core.** This card's U-Boot is built with `CONFIG_NO_NET` (`scripts/board_uboot.sh`, 351-KRN-0195), so it never probes the EMAC. Per the manual's reset values, after ExitBootServices:
- EMAC0's bus clock is gated and its reset asserted (CCU `EMAC_BGR_REG`, reset value 0);
- the PI pins are disabled (`PI_CFGn`, 0x7);
- the EMAC clock register is at its reset value 0x00058000: internal PHY, MII;
- ADDR0 holds no station address.

None of this has been read on the board yet.

## Plan

**Phase 1** (this branch): the driver, a host test against a model, and what `KRN` must give.

**Phase 2:** the board run, below, once `KRN`'s part is in.

**After that:**
- DHCP through `netstack`, as on the other wired cards;
- then the Effector agent over it ([100004](100004-two-allwinner-boards-before-the-phone.md), the maintainer's goal).

### Phase 1: the driver

**The crate `sun8i_emac`.** `02_build.sh` builds it for both architectures. It is not a boot image yet. It is written from:
- the H616 manual, chapter 6 (EMAC), 3.3.5.86–87 (CCU) and 3.5.4.2 (EMAC clock register);
- IEEE 802.3 clause 22, with annex 28B.3 and 40.5.1.1 for the link's resolution;
- Linux's `dwmac-sun8i.c` (v6.12) as a cross-check of register names and of the EMAC clock register's computation.

No code is taken.

- **`emac.rs`, the controller:**
  - **Is it clocked?** Registers that all read as zero mean the bus clock is gated or the reset asserted. That is said as such.
  - **The soft reset.** Nothing is written until it ends; 100 ms. It cannot end without every clock input, the PHY's receive clock among them.
  - **ADDR0:** the first four bytes in the low register.
  - **The frame filter:** its own unicast, broadcast and all multicast.
  - **Both lists, then the DMAs:**
    - whole-frame mode, bursts of 8;
    - frames with errors dropped by the DMA (RX_ERR_FRM 0).
  - **The MAC's speed and duplex** from the link.
  - **TX start; RX resume** when the RX DMA reports itself suspended.
  - **Stop:** both DMAs, then wait until they say so.
  - **MDIO:**
    - MDC at AHB3/128: 1.56 MHz if AHB3 runs at 200 MHz (PLL_PERI0(1X)/3), under 802.3's 2.5 MHz up to an AHB3 of 320 MHz; AHB3's divider is to be read on the board;
    - 10 ms a transaction;
    - the PHY at its argument's address, or the first from 1 to 31, then 0.
  - **Helpers for init:** `syscon_value` gives the EMAC clock register's value, and `syscon_is_rgmii` checks one.
- **`phy.rs`, clause 22 only:**
  - the PHY's identifier;
  - it advertises its 10/100 modes and 1000BASE-T full duplex, with no pause, then restarts autonegotiation;
  - the link is resolved by 802.3's priority;
  - the link bit latches low: when the link was up, one read, so a short drop is still a drop; when it was down, a second read.
  - Nothing of a vendor's registers: the PHY's RGMII delays stay as its straps set them.
- **`rings.rs`:**
  - 64 transmit and 128 receive descriptors, each list closed in a circle by its last `next`;
  - 2 KiB buffers, one frame a descriptor; 388 KiB in all;
  - 32-bit addresses, so a region above 4 GiB is refused;
  - transmit frames padded to 60 bytes;
  - a received frame copied out without its FCS. Fragments, frames past 1514 bytes and error statuses are dropped.
  - **Ordering:** `dmb oshst` before a descriptor is handed over and before the register that starts the DMA, and `dmb oshld` after a descriptor's OWN is read clear. No cache maintenance: the region must be uncached (100004-KRN-0304).
- **`nic.rs`, the card net.wit sees:**
  - received frames wait in the receive ring until `netstack` takes them;
  - the link is read once a second and given to the MAC;
  - with the link down, `send` answers `busy`;
  - a transmitter that sends nothing for 5 s is stopped, with its DMA state said, and its region is kept.
- **`main.rs`:**
  - net.wit 1.3, as `rtl8168` serves it: `attach` refused (no shared ring yet), a reading client's calls refused, polled every 20 ms and at each request;
  - its arguments: the node's compatible string, `phy=`, `mode=`, `mac=` and `clock=`;
  - each failure said in words.

**The station address,** in this order:
1. **`mac=`,** from init.
2. **What ADDR0 holds before the reset,** if it is a station address.
3. **A fixed, locally administered `02:4D:49:4E:44:00`,** said as the same on every board given none.

**Tests.** `tests/sun8i_emac_host.rs` has 22 tests against a model of the EMAC and its DMA over host memory, with a clause 22 PHY and a link partner. The model's constants are its own, from the manual and 802.3.

**Faults put in by hand,** one at a time, the tests built and run after each: 19 of 20 caught.
- the FCS kept;
- no padding;
- ADDR0 in network order;
- 10 and 100 Mbit/s swapped;
- no wait for the soft reset;
- the PHY's address field one bit off;
- the receive list not closed;
- a suspended RX DMA never woken;
- the latched drop read away;
- no multicast;
- the MAC's speed not set;
- receive errors not checked;
- 1000BASE-T half duplex advertised;
- no TX start;
- a descriptor taken back while the DMA owns it;
- MDC at AHB3/16;
- no watchdog;
- no clock check;
- 1000BASE-T without the partner's word.

**The one not caught:** a descriptor's OWN set before its size. The model's DMA runs between register accesses, so it cannot see the order of two memory writes with none between them. The barriers are the code's and the manual's, not this test's.

**QEMU has no path:**
- QEMU's sun8i EMAC exists only in its `orangepi-pc` machine: an H3 with Cortex-A7 cores, 32-bit, where the aarch64 image cannot run.
- `virt` does not take the device: `qemu-system-aarch64 -M virt -device allwinner-sun8i-emac` says "Parameter 'driver' expects a pluggable device type" (QEMU 8.2.2).
- None is invented.

### What `KRN` must give (the request)

1. **A boot image and `init`'s arm.**
   - The image: `sun8i_emac` / `sun8i_emac.elf`, a new handoff.
   - It starts before `netstack` (`services::BEFORE`).
   - It is configurable like `rtl8168`.
   - It is one of `netstack`'s wired cards (`wired_cards()`).
   - It starts for the first enabled node whose compatible is `allwinner,sun50i-h616-emac0` or `allwinner,sun50i-a64-emac` (the record keeps the first string).
   - Elsewhere: `NOT STARTED: NO DEVICE`.
2. **Its grants:**
   - **`SLOT_SERVICE`:** its server endpoint.
   - **`SLOT_DEV0`:** `PLATFORM_MMIO` of the node's range 0 (0x05020000, 64 KiB, no sharer). The driver reaches its first 0xD4 bytes.
   - **`SLOT_MEM`:** a DMA region of at least 397,312 bytes (`rings::DMA_BYTES`). It must be contiguous, below 4 GiB, and uncached, per 100004-KRN-0304.
   - **No `SLOT_IRQ`:** it polls. SPI 14 is among the lines the kernel can lend, if an interrupt is wanted later.
3. **Its arguments,** from the node: `allwinner,sun50i-h616-emac0 phy=1 mode=rgmii-rxid clock=0x00051c06`.
   - **`phy`:** the `reg` of the node `phy-handle` names.
   - **`mode`:** `phy-mode`.
   - **`clock`:** the EMAC clock register after init's write, in hex.
   - **`mac=xx:xx:xx:xx:xx:xx`:** only when the tree U-Boot hands over has `local-mac-address`, which a U-Boot without network should not add.
   - **For a unique address,** init may derive one from the SID's chip ID (the eFuse page at 0x03006000). The H616 manual does not give the chip ID's offset there, so that is to be checked first. Until then, the fixed address.
   - `tests/sun8i_emac_host.rs` derives these values from the tree.
4. **What the EMAC's page does not hold,** opened before the start by init (platform privilege) or a clock service, in this order:
   1. **The CCU** (0x03001000) `EMAC_BGR_REG` +0x97C: bit 0 (EMAC0's gate) and bit 16 (EMAC0's reset deasserted).
   2. **The CCU's `EPHY_25M_CLK_REG`** +0x970: bits 31 and 30, the 25 MHz the tree routes to PI16. The Zero 3's schematic, or the board, decides whether its PHY takes this clock or has its own crystal.
   3. **The pins** (0x0300B000, the kernel's page since 100004-PRT-0019): function 2 for PI0–PI5 and PI7–PI16, PI6 left as it is.
      - `PI_CFG0` (+0x120): each of those pins' field 2, 0x2722_2222 from its reset value.
      - `PI_CFG1` (+0x124): 0x2222_2222.
      - `PI_CFG2` (+0x128): bits 2:0 set to 2.
      - Drive level 3, for `drive-strength = <40>`: in `PI_DRV0` (+0x134) each of those pins' 2-bit field 3, 0xFFFF_DFFF from its reset value; `PI_DRV1` (+0x138) bits 1:0 set to 3.
      - No pulls.
   4. **The system controller's `EMAC_EPHY_CLK_REG0`** (0x03000030):
      - the value: `(current & 0xFFFF0000) | (tx-delay-ps / 100) << 10 | (rx-delay-ps / 100) << 5 | 1 << 2 | 2`;
      - its bits: an external PHY, no RMII, no inversion, RGMII, the internal transmit clock;
      - from the reset value 0x00058000 on the Zero 3, this gives 0x00051C06 (`emac::syscon_value`, checked against the tree).
5. **DMA coherency:** 100004-KRN-0304, as for EHCI.
   - The driver keeps no cache lines itself.
   - Until 0304 is in, it must not run on a board: its descriptors would sit in cache lines the EMAC never sees.
6. **Stop and restart:**
   - The driver stops its DMAs on a fault and keeps the region.
   - A node has no PCI quiesce. init's stop of the device is asserting its reset (CCU bit 16) before the region is cleared or reused.
   - A start of the driver soft-resets the EMAC before it writes its rings.

## Acceptance criteria

- [x] Phase 1: the crate builds for x86-64 and aarch64; `tests/sun8i_emac_host.rs` passes (22 tests), and the faults put in by hand are caught but the one named above (this container, 2026-11-29).
- [x] QEMU: no path, said above.
- [x] `KRN`'s part is in main, and KRN-0305 records the driver's actual board start (named fast-test configuration).
- [ ] **On the Zero 3,** with a cable to a switch:
  - the driver's start line;
  - `LINK UP` at the switch's speed;
  - `netstack` takes a DHCP lease;
  - a host on the LAN pings it.

  Recorded with the board, the switch, the cable and the build (MC-12.1). Not claimed until seen.
- [ ] `docs/profile/aarch64-orangepi-zero3` says what was seen.

## Progress

### 2026-11-29, phase 1

The branch `claude/100004-DRV-0120-zero3-emac` has:
- `sun8i_emac/` (emac, phy, rings, nic, main);
- `tests/sun8i_emac_host.rs`, run by `scripts/host_tests.sh` as every `tests/*_host.rs` is;
- `02_build.sh` building the crate;
- the Zero 3's profile line.

Nothing of `init`, `kernel/` or `common/abi.rs` changed. Nothing ran on a board.

### The board run, planned (phase 2)

**Before the run:**
- `KRN`'s 1–6 and 100004-KRN-0304 in a build;
- the board's card written from it with the cable's rights (`--link-dev`, MOB's procedure);
- an Ethernet cable from the Zero 3 to a switch with DHCP;
- COM3, the Zero 3's console, free of the USB work holding it now.

**Read in the boot log:**
1. `[INIT] PLATFORM NODES` with the EMAC.
2. `[SUN8I_EMAC] allwinner,sun50i-h616-emac0: MAC … PHY 1 ID 0x…` (the PHY's identifier names it).
3. `LINK UP: 1000 MBIT/S FULL DUPLEX`, or the switch's speed.
4. `[NETSTACK] CARD n READY, WAITING FOR DHCP`, then its lease.
5. A ping from the LAN, and from the board to the gateway.

**What each failure points to:**

| The line | What it points to |
|---|---|
| `REGISTERS READ AS ZERO` | `EMAC_BGR_REG` was not opened |
| `SOFT RESET DID NOT END` | a clock input is missing: the PHY's receive clock, its 25 MHz reference (PI16, `EPHY_25M_CLK_REG`) or its power |
| `NO PHY ANSWERS AT MDIO ADDRESS 1` | PI14 and PI15 are not MDC and MDIO, the PHY is unclocked, or MDC is too fast (AHB3's divider, CCU +0x51C) |
| `THE EMAC CLOCK REGISTER IS … NOT RGMII` | init's syscon write |
| `LINK UP`, but no lease and `dropped` rising | the RGMII delays: the PHY's own RX delay (a vendor register, phase 2) or `tx-delay-ps` |
| `NO FRAME SENT FOR 5 S` | coherency (0304), or the transmit DMA's setting: Linux's driver sets a bit of TX_CTL1 the manual calls reserved (bit 2, `TX_NEXT_FRM` there), which this driver does not |

**Not done in phase 1:**
- the interrupt;
- the shared frame ring (net 1.2) and checksum offload;
- the PHY's vendor registers;
- the A64's board (the PinePhone has no Ethernet);
- the H3/H5's and the H616's EMAC1, whose PHYs are internal.

## Related

[100004](100004-two-allwinner-boards-before-the-phone.md), [100004-MOB-0003](100004-MOB-0003-the-first-boot-on-the-h618.md), [100004-KRN-0302](100004-KRN-0302-init-starts-usb-host-for-an-ehci-alone.md) (the same shape of request, for EHCI), [100004-KRN-0304](../issues-done/100004-KRN-0304-dma-regions-uncached-where-dma-is-not-coherent.done), [100004-DRV-0067](100004-DRV-0067-usb-host-on-allwinner-ehci-and-ohci.md), `rtl8168` (the same net.wit service).
