# 205-DRV-0140 — the A733's GMAC (dwmac 5.20), for native Effector over Ethernet

**Type:** driver (a new Ethernet driver) · **Owner:** `DRV`, delegated to MOB / Codex for the board work and its code (the maintainer's Orange Pi assignment, 2026-12-09); DRV reviews what touches a shared interface or driver · **Priority:** P1 · **Status:** in progress (2026-12-12: board driver and resource qualification) · **Blocked by:** [205-KRN-0352](205-KRN-0352-a733s-gmac-in-init.md) · **Main task:** [205](205-aarch64-boards.md) · **Roadmap:** A, D, H · **Constitution:** MC-1.5, MC-2.3, MC-6.1, MC-12.1, MC-12.3

## Problem

MOB's request "A733 GMAC for native Effector" (2026-12-10). The GMAC at 0x04500000 is `allwinner,sunxi-gmac-210` / `snps,dwmac-5.20`, bound in vendor Linux by `dwmac-sunxi` (`st_gmac`). Its PHY ID is 0x4f51e91b, and Ubuntu has a 1 Gbit/s full-duplex link. This is not the H618's `sun8i_emac` (100004-DRV-0120). The inventory is in [the A733 audit](../issues-audit/2026-12-09-orangepi4pro-a733-audit.md).

It is one of the Orange Pi 4 Pro's milestones in [205-MOB-0023](205-MOB-0023-a733-boot-and-device-baseline.md).

## Plan

- Establish, before binding: the descriptor version, the DMA address width and cache ownership, the MDIO and PHY interface and delays, the clocks, resets and interrupt.
- A driver of its own, serving netstack's frame ring as `rtl8168` does (213-DRV-0130). The network service interface is NET's: ask NET for an explicit version if it must change.
- Init's resources with KRN, as narrow as the firmware leaves them needing.

## Acceptance criteria

- [ ] On the board (MC-12.1): native RX/TX and DHCP.
- [ ] Sustained traffic both ways with Effector's heartbeats answered.
- [ ] Cable removal and reconnection, and a driver restart with no stale DMA ownership.
- [ ] Then an update and recovery run on the A733 with exact firmware, kernel and driver IDs. No deadline or heartbeat check is relaxed.

## Progress — 2026-12-12

The first `a733_gmac` service builds for AArch64. Its independent normal
descriptor rings, bounded reset/MDIO lifecycle and `net.wit` frame ring
are staged on `codex/205-DRV-0140-a733-gmac`; init integration and native
validation are pending. The actual MAC version is 00002053 despite the
DT's dwmac-5.20 string. [Hardware facts](../hwdocs/a733-gmac.md) record the
live registers and pinned primary references. Host fault models are in
`tests/a733_gmac_host.rs`: all eight passed after fast-test merge 8b67a8252
of driver 0f8741b48. No native RX, TX or DHCP acceptance criterion is checked yet.

## Related tasks

- [205-MOB-0023](205-MOB-0023-a733-boot-and-device-baseline.md): the board's baseline and its evidence.
- [the A733 audit](../issues-audit/2026-12-09-orangepi4pro-a733-audit.md): the inventory.
- `issues/requests-DRV.md`: MOB's request, now numbered here.

The init integration is now delegated as 205-KRN-0352. Its exact tree binding, boot-image registration and isolated grants are implemented on this branch; native DHCP/traffic validation is still pending. A per-board `local-mac-address` in the private DT is accepted, without an address compiled into the driver.

### Native diagnosis, 2026-12-12

On candidate 665cf9bb2, MAC order is correct but DHCP still does not complete.
A native replacement now stops DMA through the retained MAC grant and starts
again (Effector485 operation 12278). Diagnostic candidate c88b3ddfe observes
valid outgoing DHCP IPv4/UDP checksums and hardware TX-good completions,
but no incoming DHCP. This does not establish delivery to the router.

The pinned vendor PHY driver has a missing initialization step: YT8531's
125 MHz external transmit clock and disabled auto sleep. The change now
configures it only after the exact PHY ID, checks readback and restores the
extended selector. Host fault cases cover a refused clock write and ensure
DMA is not started; native validation is next.
