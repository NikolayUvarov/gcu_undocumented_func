# Orange Pi 4 Pro GMAC210 — 205-DRV-0140

This driver is under development. Native DHCP, ICMP and verified TLS passed
on 2026-12-12 with driver 92ac1eed6; sustained Effector/update and physical
reconnection are still open. Ubuntu is a separate hardware reference.

## Qualified hardware facts

The 2026-12-12 capture on the maintainer's Orange Pi 4 Pro, vendor Linux
5.15.147-sun60iw2, has PHY address 1, ID `4f51e91b`, RGMII at 1000 Mbit/s
full duplex. DT names `allwinner,sunxi-gmac-210`, `snps,dwmac-5.20`.
The actual MAC version register is **00002053**, not a value inferred from
the compatible string. Feature registers 0..3 are `1a7d71f7`, `01024146`,
`00c30000`, `00000023`. Feature 1 specifies 40-bit DMA addressing, 4 KiB TX
and 8 KiB RX FIFOs. This initial driver deliberately uses DMA below 4 GiB.

| Block | Address / span | Current working Linux state |
|---|---|---|
| MAC | 04500000 / 8000 | Channel 0, normal descriptors |
| GMAC syscfg | 04508000 / 1000 | +00=00011145, +80=00000000 |
| CCU | 02002000 / 2000 | +1410=80000005 (25 MHz PHY), +141c=00030001 (bus gate, AHB/AXI resets released), +1400=80000000 (24 MHz PTP) |
| CCU MBUS gate | +05e4 | read=00000805; the gate is bit 11; writes OR key 00040302 into this same register, as defined by SUNXI_CCU_GATE_WITH_KEY and ccu_gate_helper_enable |
| PH0..15 | pinctrl 02000000 | +400/+404=55555555, +420/+424=11111111, +430=55555555 |

The syscfg value encodes TX delay 12, RX delay 10, external RGMII TX clock.
Clocks, pin drive, pull, resets and supply ownership belong to init's
qualified board binding. The driver cannot map an entire CCU. Do not reuse
the H618 EMAC register layout. The board-specific MAC address is inherited
from hardware or must be supplied by init; do not bake one board's address
into a generic binary. PHY vendor configuration still needs cold-boot
qualification: Linux's functioning PHY state is not a reset-state guarantee.

## Driver boundary

`a733_gmac` requires the private arguments `a733-gmac210 phy=1 mode=rgmii tx=12 rx=10`,
an optional per-board `mac=xx:xx:xx:xx:xx:xx`, a MAC MMIO grant,
and at least 266240 bytes of contiguous uncached/coherent DMA below 4 GiB.
Only version 2053 and the measured feature-1 value are currently admitted.
It uses 64 TX / 96 RX descriptors, one 1536-byte aligned-stride buffer each,
1514-byte frames plus four RX FCS bytes within that buffer,
no VLAN/checksum/segmentation offloads, and no half-duplex advertisement.
RX lengths include the FCS, which is excluded from delivered frames.
Both ownership transitions use outer-shareable barriers on AArch64.

The service implements the existing `net.wit` frame-ring calls. Host-side
models check descriptor ownership, bounds, wrapping and bounded failure.
These models do not establish native bus coherency, PHY timing or throughput.
Init must reset/quiesce MAC DMA before reclaiming a failed process's DMA.
The process retains its mapping on a failed start or runtime fault.

## Source provenance

Hardware fields were checked against the pinned primary
[Orange Pi Linux source](https://github.com/orangepi-xunlong/linux-orangepi/tree/3de7a14a69f9e1fcbfec914c972a5398f0abd6d9):

- `bsp/drivers/stmmac/dwmac-sunxi.{c,h}`: GMAC210 wrapper, RGMII delay fields.
- `drivers/net/ethernet/stmicro/stmmac/dwmac4{,_dma,_descs}.{h,c}`:
  normal descriptor fields, MAC/DMA/MTL offsets and FIFO capability fields.
- `bsp/drivers/clk/sunxi-ng/ccu-sun60iw2.c` and `ccu_gate.c`:
  clock/reset offsets and keyed MBUS gate.
- `bsp/drivers/pinctrl/pinctrl-sun60iw2.c` and `pinctrl-sunxi.c`:
  PH function and pin register layout.

Those GPL sources remain outside this repository and are references for
hardware facts; no vendor implementation or binary firmware is copied.
The frame-ring pump is reused from this project's `rtl8168` driver, without
its controller code. Raw captures and source SHA-256 inventory are in the
maintainer's `D:\OrangePi4\mind-port-20261209` evidence directory.

## First native checkpoint (2026-12-12)

Candidate 2bbef5eab with firmware 856589050d262da0b7dbb55dcaa329f0d0a595f62073fb5e84e45c5551689eb7
reached PHY 4f51e91b, a 1000 Mbit/s full-duplex link, and 6 TX / 122 RX frames
without descriptor drops. DHCP was still pending because the net.wit address
had the registers' byte order; b6a1f011d corrects that boundary. This is a partial
checkpoint, not sustained traffic or reconnection acceptance.

After bootstrap, init stops DMA through its retained MAC grant and a bounded
software reset, because Platform has been dropped and NODE_UPDATE is no longer
available. Failed reset retains/quarantines DMA. Initial CCU/pin setup still
uses the kernel's masked writes. Syscfg range 1 stays privately mapped by init;
the network service gets MAC range 0 only.

## PHY transmit clock qualification

Pinned vendor `drivers/net/phy/motorcomm.c`, `genphy_config_init` for the
exact ID 4f51e91b, configures YT8531's external clock before autonegotiation:
extended register A012 = 00d0, settle 100 ms; clear bit 15 of extended 27
(auto sleep), and set bits 2:1 of extended 0c (125 MHz output). Extended
access uses clause-22 registers 1e/1f. Other bits of 27 and 0c are retained.
The MIND driver checks all three readbacks and restores the selector before
starting DMA; a failure refuses the start. LED-only vendor writes are not
needed for the data path and are omitted. MAC TX-good counters alone did not establish delivery to a peer.

The 92ac1eed6 native run then completed DHCP after the PHY clock setup.
Its prior extended values were A012=00c8, 27=e810, 0c=8000. Incoming 600/600
1472-byte echoes and outgoing 10/10 1400-byte echoes passed; verified TLS 1.3
fetched 26665 bytes from the owner's Effector server. See 205-DRV-0140 for
exact component IDs and evidence boundaries. Physical cable reconnection remains untested.

## Bootstrap and MAC-only restart

During bootstrap init maps range 1 only for the two masked syscfg writes.
It logs the old, requested and observed words, unmaps and drops that grant.
A failed start after STOP attempts STOP again, including on a page or readback error.
A service restart depends on the clocks, pins and syscfg left by bootstrap.
The MAC software reset needs the PHY receive clock. If it cannot complete,
init quarantines the device with its DMA retained until the next boot.

0156de4dd keeps an already negotiated full-duplex link when the YT8531
clock fields match, the local advertisement matches the supported profile,
the PHY is negotiating automatically with no fault and a common mode is
present. Otherwise it programs the profile and requests negotiation.
The MAC and its rings are still reset. A cold PHY still gets the full
clock sequence. See [the board runs](../issues/205-DRV-0140-the-a733s-gmac-for-native-effector.md#warm-restart-under-traffic--2026-12-12)
for the separate steady-state, restart and TCP observations.

## The card's interrupt (205-DRV-0196)

The board's own device tree (`ethernet@4500000`) names four lines, all level, high: SPI 172 `macirq`, 178 `eth_lpi`, 173
`tx0_irq`, 174 `rx0_irq`. The driver uses the first alone.

| Where | What |
|---|---|
| receive descriptor, word 3, bit 30 | the frame that ends here rings |
| channel 0, 0x1134 | interrupts enabled: bit 6 a frame received, bit 12 a fatal bus error, bits 14 and 15 the abnormal and normal summaries |
| channel 0, 0x1160 | the status, the same bits; writing 1 clears |
| MAC, 0xb4 | the MAC's own interrupts: the driver writes 0 |
| counters, 0x70c, 0x710, 0x800 | the masks of the counters' interrupts, receive, transmit and checksum: 0 after a reset, so a counter half full would ring |

- The driver masks the counters at each start, before it enables the channel's interrupts.
- The line is let through again after the pass that cleared the status. A frame that came in between holds it, and it
  rings at once.
- An interrupt a frame costs a stream at 100 Mbit/s, where full frames come 123 us apart: downloads of 8 MiB ran at
  7884 to 9071 KiB/s, against 9766 to 10854 with the card read every millisecond (three runs each, one evening, 2026-12-31).
- The field positions are from the same primary sources as above (`dwmac4_dma.h`, `dwmac4_descs.h`, `mmc_core.c`).

## Measuring receive pressure

In a diagnostic build, a counters request also logs DMA channel 0 status
bit 7 observations before acknowledgement, the RX FIFO overflow register
(MMC + 0xd4), CRC count and MMC control. A sticky RBU status counts
observations of descriptor starvation, not lost frames. Compare samples
from the same start with the MMC reset-on-read setting recorded. The
software drop count alone cannot show losses ahead of a descriptor.
Register references include [channel status](https://github.com/torvalds/linux/blob/v6.12/drivers/net/ethernet/stmicro/stmmac/dwmac4_dma.h)
and [MMC offsets](https://github.com/torvalds/linux/blob/v6.12/drivers/net/ethernet/stmicro/stmmac/mmc_core.c).

The 64 RX descriptor build showed 569 FIFO overflows in one 16 MiB
transfer pair (12579, diagnostic 32fe22427) despite no software drops.
With 96 descriptors the DMA ring can hold a 128 KiB TCP window at
1448 bytes per segment and four interleaved full-size echoes. The
software FIFO can retain a further 96 frames. The grant, 32-slot shared
ring, frame limits and card time budgets are unchanged. Shorter segments
or a longer pause can still fill the ring.

The board's Linux register capture has DMA system bus 0x8f0f08ff and
channel control 0x10000 with TX and RX PBL 8. The first 96-slot run still
reported 511 FIFO overflows without observed RX starvation. Use the x8
multiplier with fixed AXI bursts up to 64 beats and read/write outstanding
limit fields of 3. Extended addressing and low-power entry remain off.
See the [bus fields](https://github.com/torvalds/linux/blob/v6.12/drivers/net/ethernet/stmicro/stmmac/dwmac4_dma.h)
and [channel control](https://github.com/torvalds/linux/blob/v6.12/drivers/net/ethernet/stmicro/stmmac/dwmac4_dma.c).
