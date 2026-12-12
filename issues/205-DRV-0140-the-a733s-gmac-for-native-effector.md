# 205-DRV-0140 — the A733's GMAC (dwmac 5.20), for native Effector over Ethernet

**Type:** driver (a new Ethernet driver) · **Owner:** `DRV`, delegated to MOB / Codex for the board work and its code (the maintainer's Orange Pi assignment, 2026-12-09); DRV reviews what touches a shared interface or driver · **Priority:** P1 · **Status:** in progress (2026-12-12: native DHCP, verified TLS, loaded transfers and DMA recovery observed, Live heartbeat under load observed, physical Ethernet reconnection and update pending) · **Blocked by:** [205-KRN-0352](205-KRN-0352-a733s-gmac-in-init.md), [205-KRN-0353](205-KRN-0353-effector-state-on-a-live-boot.md), [205-NET-0120](205-NET-0120-a733-loaded-latency-and-netbench-accounting.md) · **Main task:** [205](205-aarch64-boards.md) · **Roadmap:** A, D, H · **Constitution:** MC-1.5, MC-2.3, MC-6.1, MC-12.1, MC-12.3

## Problem

MOB's request "A733 GMAC for native Effector" (2026-12-10). The GMAC at 0x04500000 is `allwinner,sunxi-gmac-210` / `snps,dwmac-5.20`, bound in vendor Linux by `dwmac-sunxi` (`st_gmac`). Its PHY ID is 0x4f51e91b, and Ubuntu has a 1 Gbit/s full-duplex link. This is not the H618's `sun8i_emac` (100004-DRV-0120). The inventory is in [the A733 audit](../issues-audit/2026-12-09-orangepi4pro-a733-audit.md).

It is one of the Orange Pi 4 Pro's milestones in [205-MOB-0023](205-MOB-0023-a733-boot-and-device-baseline.md).

## Plan

- Establish, before binding: the descriptor version, the DMA address width and cache ownership, the MDIO and PHY interface and delays, the clocks, resets and interrupt.
- A driver of its own, serving netstack's frame ring as `rtl8168` does (213-DRV-0130). The network service interface is NET's: ask NET for an explicit version if it must change.
- Init's resources with KRN, as narrow as the firmware leaves them needing.

## Acceptance criteria

- [x] On the board (MC-12.1): native RX/TX and DHCP (2026-12-12, driver 92ac1eed6).
- [x] Sustained traffic both ways with Effector's heartbeats answered (trial 8, 16 MiB each way).
- [ ] Cable removal and reconnection, and a driver restart with no stale DMA ownership.
- [ ] Then an update and recovery run on the A733 with exact firmware, kernel and driver IDs. No deadline or heartbeat check is relaxed.

## Initial implementation checkpoint — 2026-12-12 (superseded by native results below)

The first `a733_gmac` service builds for AArch64. Its independent normal
descriptor rings, bounded reset/MDIO lifecycle and `net.wit` frame ring
are staged on `codex/205-DRV-0140-a733-gmac`; init integration and native
validation are pending. The actual MAC version is 00002053 despite the
DT's dwmac-5.20 string. [Hardware facts](https://github.com/NikolayUvarov/gcu_undocumented_func/blob/fc21ab225a0f37864bb45281737a84e31ea6f061/hwdocs/a733-gmac.md) record the
live registers and pinned primary references. Host fault models are in
`tests/a733_gmac_host.rs`: all eight passed after fast-test merge 8b67a8252
of driver 0f8741b48. No native RX, TX or DHCP acceptance criterion is checked yet.

## Related tasks

- [205-MOB-0023](205-MOB-0023-a733-boot-and-device-baseline.md): the board's baseline and its evidence.
- [the A733 audit](../issues-audit/2026-12-09-orangepi4pro-a733-audit.md): the inventory.
- `issues/requests-DRV.md`: MOB's request, now numbered here.

The init integration is delegated as 205-KRN-0352. Its exact tree binding, boot-image registration and isolated grants are implemented on `codex/205-MOB-0023-a733-qualification`; native DHCP/traffic results are recorded below. A per-board `local-mac-address` in the private DT is accepted, without an address compiled into the driver.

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
and a DHCP lease at 16.720 s. Operation 12297 independently reads that
address. GOP remains 3440x1440. No physical power removal was performed.

The subsequent 120-second incoming ping run received 1199/1200 packets of
1472 bytes: only sequence 1 was absent; sequences 2 through 1200 all arrived.
RTT min/mean/max was 2.040/10.953/17.888 ms. The cause of the first loss is
not established; do not report this run as zero loss. Exact receipts, images'
metadata and ping output are archived under
`D:/OrangePi4/mind-port-20261209/native-network-display-20261212/`.
Physical cable reconnection, normal network Effector and update/recovery
acceptance criteria remain open. The private Live scope request is recorded
as [205-KRN-0353](205-KRN-0353-effector-state-on-a-live-boot.md) after the notice to KRN/EFF at 00:12 UTC.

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

### Loaded transfers and receive pressure

2026-12-12, Orange Pi 4 Pro, one wired LAN peer. Each row covers 16 MiB
TCP down (length checked) then up (all bytes checked at the peer, SHA-256
55c7e25571a69216de25162f191bb2847201a09ee7efe46b5bada034acc695d5),
then 500/500 64-byte UDP echoes. In parallel, 360 incoming ICMP echoes
at 100 ms, DF, 1472-byte payload. The ICMP interval includes idle time.
Rates are KiB/s. The FIFO column is the change in the hardware overflow
counter where sampled. Operation IDs are the local Link suffixes.

| Installed image | GMAC | Op | Down | Up | UDP ms | ICMP replies | Max ms | FIFO |
|---|---|---:|---:|---:|---:|---:|---:|---:|
| 8bfd4fefe | 0156de4dd | 12465 | 1169 | 2355 | 2546 | 359 | 415 | — |
| same | d2155ca8f | 12497 | 4511 | 2409 | 699 | 357 | 408 | — |
| same | a905cc9ca | 12516 | 4071 | 2731 | 1307 | 360 | 431 | — |
| same | a905cc9ca | 12525 | 4336 | 2733 | 676 | 360 | 410 | — |
| b4431abd1 | installed a905cc9ca | 12551 | 3834 | 2753 | 998 | 357 | 425 | — |
| same | installed a905cc9ca | 12566 | 4377 | 2783 | 894 | 360 | 347 | — |
| same | 32fe22427 diagnostic | 12579 | 3887 | 2768 | 945 | 359 | 393 | 569 |
| same | e9e853718 diagnostic | 12592 | 4375 | 2760 | 789 | 360 | 1787 | 511 |
| same | fc21ab225 diagnostic | 12605 | 14580 | 2778 | 787 | 360 | 1430 | 0 |
| same | fc21ab225 diagnostic | 12614 | 14120 | 2849 | 722 | 360 | 1614 | 0 |
| fc21ab225 | installed fc21ab225 | 12642 | 14126 | 2757 | 700 | 359 | 1243 | — |
| same | installed fc21ab225 | 12660 | 14065 | 2756 | 711 | 360 | 1664 | — |
| same | same, paced peer | 12674 | 14335 | 1421 | 696 | 360 | 1987 | — |
| same | same, paced peer | 12683 | 14255 | 1473 | 741 | 360 | 15.2 | — |

Only the first driver on each installed image was present at boot.
Trial 4 used a pinned, heartbeat-only configuration. Trial 5 used
`--link-only` and the same LAN peer. In-memory changes are recorded by
the Link and init with the driver digest. 32fe22427 added hardware
observations. Growing RX to 96 entries alone left overflows. Allowing
bounded concurrent DMA bursts removed them in these two diagnostic runs.
Both had no observed RBU, CRC error or descriptor drop. One 1787 ms
sample on e9e853718 coincides with a pause in the sender after the transfer.
On fc21ab225 whole groups of delayed replies arrived together during upload.
The 720.554 s minute report lists 26109 visits skipped for the card budget,
0 frames refused or unanswered. See [205-NET-0120](205-NET-0120-a733-loaded-latency-and-netbench-accounting.md) for the later comparison.
The GMAC runtime delta for 12605 was 1633 ms in 9330 ms, the stack's
3024 ms in 9510 ms. That build of netbench counted only virtio_net drivers.

Trial 5 (12539) had manifest c3a41461a4585758, link at 6.604 s and DHCP at 16.656 s.
The gateway answered 4/4. The server returned HTTP 200 over verified
TLS 1.3 after setting UTC through the development cable (12558).
The agent had no writable state on trial 4 (see 205-KRN-0353) and
was omitted on trial 5. No agent enrollment is claimed.

Trial 6 installed the normal fc21ab225 build, no runtime replacement.
Live boot via the SD boot chain and the first 96 MiB of MIND-RESERVED on
NVMe (readback checked before fresh on-board seed provisioning). GPT and
the Ubuntu default retained. Manifest 3ff3588e6c218734, 54 images checked
on slot A. SHA-256 values before seed provisioning:

| Component | Digest |
|---|---|
| Trial ISO | 2da21dd13b127a91cfc5920698ad219c6cee24c8a9d64912219d606954f7c344 |
| UEFI wrapper | 856589050d262da0b7dbb55dcaa329f0d0a595f62073fb5e84e45c5551689eb7 |
| Board DTB | 360316301b5aa7749677b4edac87964a10f3be99841f6b13df749cc34a30de40 |
| Kernel | c1d5ff9043cfae95b56f110c727549e3c4b244717250b91c76f02b166a9f5c3a |
| init | e78b60854480c5360807a84626f14ed7fc3843b6bcb54abac1a2fb66a02a66f2 |
| a733_gmac | 32315dfd32c3695400a20f5fbc4097f12f3df8b5a072cdb76db54e5357281533 |
| netstack | 3e52bd38cd9854564032799f6470da1f40be98f4bb031fbbae1b50b850abb41d |

12626 records 1000 Mbit/s full duplex at 6.622 s. A query before DHCP
reported NoNetwork. At 16.680 s the lease and route arrived. 12637 and
12638 returned 3/3 gateway echoes and verified TLS 1.3 HTTP 200 after
setting UTC over the cable. The missing reply in 12642 was sequence 1
before the benchmark. The 60 and 120 s minute reports show 13384 and
12129 skipped visits. The 4 MiB comparison 12651 returned 13419/4606
KiB/s, a checked upload, 500/500 UDP and 130/130 ICMP (max 15.5 ms).
For the last two rows the receiver requested a 32 KiB receive buffer
and read 16 KiB chunks paced at 1.5 MiB/s. No board limits changed.
The 1987 ms outlier is sequence 305 after traffic with a gap between
successive sends, all other replies in that run were at most 15.1 ms.
This experiment does not attribute the isolated gap to the board.
12690 shows 59000 sent, 79301 received, zero software drops.
Receipts and logs are stored privately under the maintainer's
native-network-display-20261212/trial-{4,5,6} directories. No wired
reconnection, durable update, heartbeat or Wi-Fi acceptance yet.

The branch built both driver targets and passed the 16 GMAC and three
setup models after fast-test merge 53d2bfdef. The exact ISO reached wm
with QEMU AArch64 ramfb. A separate virtio-gpu-only run was refused for
lack of a linear framebuffer. The x86 net/TLS/Effector/hub/hubupdate
rerun passed. Earlier AArch64 network CI hit its one-hour operation limit.
A separate AArch64 smoke, USB, EHCI, OHCI, device tree, EFI variables and
Link run on 1c67b13ba passed (i9, operation 240). These earlier runs do
not qualify the final tree or substitute for its gate.

### Loaded latency follow-up — 2026-12-12

The [matched comparison](205-NET-0120-a733-loaded-latency-and-netbench-accounting.md#a733-comparison-2026-12-12)
uses this same installed fc21ab225 kernel, init and GMAC. With the
in-memory dc6b55e03 stack the worst ICMP RTT during the three TCP
transfers was 13.9 ms, down from 1531 ms. Upload was 3750–3846 KiB/s,
up from 2765. The 2000 ms budget did not change. One missing echo
before a transfer and a late one afterward are recorded separately.
The stack replacement ends at reboot. No cable pull, cold power-on,
agent heartbeat, persistent update or rollback is claimed.
See [the cold address and PHY check](205-MOB-0028-a733-cold-ethernet-identity.md).

### Live agent under load

On [trial 8](205-MOB-0023-a733-boot-and-device-baseline.md#native-live-agent-on-the-a733), 2026-12-12, the first 1472-byte probe near startup
received 13/20 and included local send buffer errors. Its missing replies
are not assigned to the driver. After the lease, 50/50 at 56 bytes and
50/50 at 1472 bytes returned (max 14.427 and 14.513 ms). Shell request
12734 refused the program line. The next run used the Link's built-in
program operation, 12735, PID 39. The driver and stack were as shipped.

- TCP 16 MiB received in 1215 ms (13483 KiB/s, length checked), then
  16 MiB sent in 6688 ms (2449 KiB/s, every byte checked by the peer,
  SHA-256 `55c7e25571a69216de25162f191bb2847201a09ee7efe46b5bada034acc695d5`).
- 500/500 UDP replies in 1328 ms. Concurrent 1472-byte ICMP, 100 ms
  interval including idle time, 240/240, max 14.771 ms. The minute
  report at 360.688 s counted 13957 frames, zero refused or unanswered,
  zero skipped visits, 578 ms card IPC and 415 ms interface.
- The server's last_seen advanced during the transfer (11:54:57,
  11:54:58, 11:55:00, 11:55:03, 11:55:04, 11:55:06 UTC).
  All 15 samples around the run had the agent online.
- 12737 restarted only a733_gmac from its boot image. 12738 records
  the DMA stop at 450.953 s, PID 18 released, PID 40 started at
  450.969 s and the ring attached at 451.156 s with gigabit retained.
  ICMP 145/145, max 160.270 ms at 150 ms spacing. Effector was online
  before and after. This is a service restart with the cable connected.
  Physical Ethernet unplug/replug and a durable update are still open.
