# 205-DRV-0140 — the A733's GMAC (dwmac 5.20), for native Effector over Ethernet

**Type:** driver (a new Ethernet driver) · **Owner:** `DRV`, delegated to MOB / Codex for the board work and its code (the maintainer's Orange Pi assignment, 2026-12-09); DRV reviews what touches a shared interface or driver · **Priority:** P1 · **Status:** in progress (2026-12-12: native DHCP, bidirectional ping, verified TLS and a TCP stream across driver replacement passed) · **Blocked by:** [205-KRN-0352](205-KRN-0352-a733s-gmac-in-init.md), [Live private state](requests-KRN.md#writable-private-effector-state-on-an-a733-live-boot-mob-2026-12-12) · **Main task:** [205](205-aarch64-boards.md) · **Roadmap:** A, D, H · **Constitution:** MC-1.5, MC-2.3, MC-6.1, MC-12.1, MC-12.3

## Problem

MOB's request "A733 GMAC for native Effector" (2026-12-10). The GMAC at 0x04500000 is `allwinner,sunxi-gmac-210` / `snps,dwmac-5.20`, bound in vendor Linux by `dwmac-sunxi` (`st_gmac`). Its PHY ID is 0x4f51e91b, and Ubuntu has a 1 Gbit/s full-duplex link. This is not the H618's `sun8i_emac` (100004-DRV-0120). The inventory is in [the A733 audit](../issues-audit/2026-12-09-orangepi4pro-a733-audit.md).

It is one of the Orange Pi 4 Pro's milestones in [205-MOB-0023](205-MOB-0023-a733-boot-and-device-baseline.md).

## Plan

- Establish, before binding: the descriptor version, the DMA address width and cache ownership, the MDIO and PHY interface and delays, the clocks, resets and interrupt.
- A driver of its own, serving netstack's frame ring as `rtl8168` does (213-DRV-0130). The network service interface is NET's: ask NET for an explicit version if it must change.
- Init's resources with KRN, as narrow as the firmware leaves them needing.

## Acceptance criteria

- [x] On the board (MC-12.1): native RX/TX and DHCP (2026-12-12, driver 92ac1eed6).
- [ ] Sustained traffic both ways with Effector's heartbeats answered.
- [ ] Cable removal and reconnection, and a driver restart with no stale DMA ownership.
- [ ] Then an update and recovery run on the A733 with exact firmware, kernel and driver IDs. No deadline or heartbeat check is relaxed.

## Initial implementation checkpoint — 2026-12-12 (superseded by native results below)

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

The init integration is delegated as 205-KRN-0352. Its exact tree binding, boot-image registration and isolated grants are implemented on this branch; native DHCP/traffic results are recorded below. A per-board `local-mac-address` in the private DT is accepted, without an address compiled into the driver.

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

### Native Ethernet passed — 2026-12-12 00:03 UTC

Firmware 856589050d262da0b7dbb55dcaa329f0d0a595f62073fb5e84e45c5551689eb7,
kernel c1d5ff9043cfae95b56f110c727549e3c4b244717250b91c76f02b166a9f5c3a,
init 45cc880973b5a1870db270459b0f6143face9ea26b608a50d522c08423ce9264,
and driver 92ac1eed6 with diagnostics (ELF SHA256
7226f9acbccc8e80c49a9992670331abfa95eb71f708234a80421a2420314e64).
The driver was replaced through the working xHCI cable, after its commit
was merged/pushed to fast-test 87f42a14a; init remained the 665cf9bb2 build.

Before PHY setup, extended A012/27/0c were 00c8/e810/8000. With the qualified
125 MHz settings read back, DHCP completed (operation 12287), DNS resolved
(12290), and TLS 1.3 authenticated hesere.uz and fetched 26665 bytes with
HTTP 200 (12293). UTC was set through the trusted cable; no certificate or
pin check was disabled.

- Incoming: 40/40 echoes with 1400 data bytes, then 600/600 with 1472 bytes
  over 60.4 seconds; no loss, latter RTT 2.517/10.654/26.209 ms min/mean/max.
- Outgoing: 10/10 echoes with 1400 bytes to the LAN gateway, no loss (12289).
- Native driver replacements 12278, 12282 and 12285 show bounded DMA stop
  via the retained grant, then link and shared-ring recovery without reboot.
- Ten driver host fault tests pass, including refused PHY-clock readback.

Cable reconnection, longer load, a network Effector heartbeat and update/
rollback remain open. The current Live root is read-only: native Effector's
private journal needs a writable scope before its normal service can run.
At that checkpoint the installed ISO still contained the earlier driver;
the following repeat-boot result supersedes that limitation.

### Persisted image and repeat boot — 2026-12-12 00:17 UTC

The guarded installer wrote ISO
`88d375da45913f8d093773a500954cb8ff9393ea5704e5659da6b79f430e4045`
to the reserved NVMe p3, checked its full readback and unchanged GPT, and
provisioned a fresh random seed on the board only. The SD Ubuntu root and
its fallback boot path were preserved. Operations 186/187/188 installed,
armed and rebooted it; this is still firmware-loaded Live RAM, not native NVMe.

The default driver (no diagnostics) is 92ac1eed6, ELF
`1106025b00147116079d999d354984cb62562baa5b0f5022b7d040027a79c6fa`.
Init is `98e08f6862967a3f332792b8bd057959639f333fbddfb044fe44ff99f2f1a51e`
(the corrected build stamp; source as 665cf9bb2), kernel and firmware as above.
Without a hot replacement, operation 12298 records PHY A012/27/0c reset to
00c8/e810/8000, corrected and read back at 4.629 s, link 1000/full at 6.653 s,
and DHCP 192.168.2.224 at 16.720 s. Operation 12297 independently reads that
address. GOP remains 3440x1440. No physical power removal was performed.

The subsequent 120-second incoming ping run received 1199/1200 packets of
1472 bytes: only sequence 1 was absent; sequences 2 through 1200 all arrived.
RTT min/mean/max was 2.040/10.953/17.888 ms. The cause of the first loss is
not established; do not report this run as zero loss. Exact receipts, images'
metadata and ping output are archived under
`D:/OrangePi4/mind-port-20261209/native-network-display-20261212/`.
Physical cable reconnection, normal network Effector and update/recovery
acceptance criteria remain open. The private Live scope request is recorded
in `issues/requests-KRN.md` and announced to KRN/EFF at 00:12 UTC.

### Driver-only restart baseline on the installed Live image, 2026-12-12

The simultaneous run passed 600/600 inbound 1472-byte echoes in 60.482 s
(3.230/11.066/17.887 ms) and 60/60 outbound 1400-byte echoes in 60.613 s
(9.112/9.741/19.906 ms, operation 12320). A later steady-state run passed
1500/1500 inbound, 1472 bytes with DF, in 629.499 s (1.950/10.243/17.518 ms).
Operation 12332 showed zero driver drops.

With that same image, replacing only the GMAC driver over xHCI with
8b399e615 (SHA-256 95866305d1043e1cac3c3e917f42e4b5273bdfcc8a5f007f52764809819339c6)
and then restoring the boot driver each recovered without a netstack restart.
The two 220-echo runs at 200 ms intervals lost 37 and 31 packets respectively.
Operations 12336/12345 and logs 12337/12340/12346/12349 show DMA stopped,
ring attached again and the same address confirmed after 12021/12031 ms.
Zero established connections were held. This measures a driver restart,
not cable removal, a TCP session or a network agent heartbeat.

Candidate 0156de4dd preserves an already configured YT8531 link on MAC reset
only with the checked clock, matching local advertisements, completed
negotiation and a full-duplex partner. Otherwise it still negotiates.

### Warm restart under traffic — 2026-12-12

The installed 88d375da ISO above remained unchanged. After fast-test
169b39a79, the AArch64 service from 0156de4dd (SHA-256
b6f0a8c0b66d6bd81ae7eebd482382aa4505ad8163ed979ac8c3bcb177997659)
ran from ram:link/ in developer mode. Init logged the same digest and
marked it unverified. A reboot loses the replacement. All twelve driver
host cases passed, including a matching profile and renegotiation on
mismatch, fault or missing partner.

- Operation 12354 kept 1000 Mbit/s full duplex. From first DMA stop to
  netstack reattachment took 277 ms. All 220 inbound DF echoes of 1472
  bytes at 200 ms intervals returned, maximum RTT 110.729 ms.
- Replacements 12362/12363/12364 kept the link and DHCP address. Log
  12365 shows reattachment after 276/272/266 ms. At a requested 50 ms
  interval, 1047 of 1050 replies arrived, maximum RTT 204.530 ms. The
  three gaps (224, 448, 672) coincided with the three replacements.
- Without a replacement, 1800/1800 then 2400/2400 returned at that
  requested interval, p99 15.9 ms for each. Maxima 1889.202 and 1987.159
  ms include pauses in the sending host. In the second run the two ping
  processes targeting the board and gateway both show the same three
  roughly two-second gaps between sends. This does not localize the
  long RTT to the board. The driver reported zero drops (12372/12375).
- The shell received 64 KiB, 1 MiB and 4 MiB over separate LAN HTTP
  connections (12378–12380). The last took 5422 ms in the stack. During
  a new single 4 MiB download, the server triggered replacement 12395
  after writing the first MiB. Log 12396 shows a missed kick, DMA stopped
  at 4676.273 s, the ring attached at 4676.306 s and the original socket
  closed at 4680.777 s with 4096 KiB in 5841 ms. The client reported
  4194367 bytes including 63 header bytes (12399/12400). This checks
  length and continuity only. The cable's separate file transfer checks
  content by SHA-256.

The agent cannot enroll from this ISO. Operation 12298 records NO POLICY,
NO NETWORK GRANT, no data/effector directory and refused private directories.
Operation 12376 confirms an empty network policy. The package needs explicit
pinned owner configuration and an endpoint grant. KRN/EFF still need the
separate writable state and audit scopes. Physical Ethernet reconnection,
agent heartbeats, persistent updates and recovery remain open.
