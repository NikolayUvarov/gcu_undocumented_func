# POCO C40 Wi-Fi and the display during modem startup

This record covers one paired frost handset with the BOE LV display,
a microSD trial in slot B, and the existing USB network relay.
See [100005-MOB-0069](../../issues/100005-MOB-0069-poco-panel-station.md)
and [JR510 WCN3990](../../hwdocs/jr510-wcn3990.md) for the boundaries.
Release numbers refer to private SD packages. These labels are distinct from
the boot record sequence and the signed channel timestamp version.

## Hardware evidence

| Date UTC | Trial | Observation |
|---|---|---|
| Dec 17, 2026 | B54 | Orange Pi 4 Pro at about 3 m, AIC8800 receiving on 2447 MHz. At the two settings, 5 and 2 dBm, 64 and 61 frames arrived. Medians over the first 50 distinct ordinals per setting were −59 and −63 dBm. This is a relative comparison. |
| Dec 17 | B56 | 10 BSS, 8 WPA2 CCMP candidates. No remembered network. Country 00. The service accepted listen RX 4 TX 0. WLAN printed the channel plan, which overstates the transmitter's eligibility. The desktop was visible at 18:12:54 and dark at 18:13:01. |
| Dec 17 | B58 | W4 only. All nine RPM replies at 9.156 s. Desktop visible at 18:29:22 and 18:30:16. |
| Dec 17 | B60 | W5 reached WLFW discovery at 12.210 s, before a request to that service. Desktop visible at 18:45:28, dark at 18:45:39 and 18:46:22. |
| Dec 19 | A61 | Fresh boot with the installed loader. Slot A confirmed, desktop on camera and Effector polling over USB. |
| Dec 19 | B62 | IPCRTR open at 9.187 s, driver exit 9.228 s. Desktop visible at 09:20:22 and 09:21:31. |
| Dec 19 | A63 | BOOT0 sequence 167. WCN stayed off. USB and the physical display recovered. |
| Dec 19 | B64 | QRTR HELLO transmitted and received at the diagnostic boundary by 9.282 s. Driver exit 9.307 s. Desktop visible at 09:37:12 and 09:38:30. |
| Dec 19 | A65 | BOOT0 sequence 173 confirmed at 6.997 s. WCN stayed off. Desktop at 7.567 s and still visible on camera over a minute after USB returned. |
| Dec 19 | B66 | USB confirmed BOOT1 sequence 176. First modem data packet to the locator after five announcements at 9.206 s. No reply. Driver exit at 9.238 s. Desktop visible at 10:28:34 and 10:29:52. |
| Dec 19 | A67 | USB route at 4.101 s. Server accepted the heartbeat by 5.215 s. BOOT0 sequence 179 at 6.865 s. Desktop at 7.440 s and still visible on camera over a minute after attachment. |
| Dec 19 | B68 | BOOT1 sequence 182. One locator reply queued by 9.254 s, no RESUME_TX requested. Driver exit 9.278 s. Desktop visible at 10:45:14 and 10:46:26. |
| Dec 19 | A69 | USB route at 4.057 s. Server accepted heartbeat by 5.140 s. BOOT0 sequence 185 confirmed at 6.720 s. Desktop at 7.286 s and still on camera over a minute after attachment. |
| Dec 19 | B70 | BOOT1 sequence 188 confirmed at 7.163 s. Locator reply at 9.193 s, next packet for storage at 9.204 s. WCN exit at 9.229 s without a storage reply. Desktop visible at 11:25:29 and 11:26:34. |
| Dec 19 | A71 | BOOT0 sequence 191 confirmed via the cable with WCN off. Desktop visible at 11:31:29 and 11:32:38. |
| Dec 19 | B72 | BOOT1 sequence 194 confirmed at 7.316 s. Locator sent at 9.214 s. Storage ID 1 at 9.219 s, wait ended at 13.221 s after 4001 ms with no dispatch, WCN exited at 13.247 s. Desktop visible at 13:06:19 and 13:07:30. |
| Dec 19 | A73 | USB default at 4.132 s. BOOT0 sequence 197 confirmed at 6.874 s, WCN off. Desktop visible at 13:12:19 and 13:13:21. |
| Dec 19 | B74 | USB heartbeat accepted at 6.240 s. BOOT1 sequence 200 confirmed at 7.586 s. Locator sent at 9.210 s, single RAM OPEN sent at 9.215 s, service exit at 9.248 s. Desktop visible at 14:02:06 and 14:03:38. |
| Dec 19 | A75 | USB default at 4.086 s. BOOT0 sequence 203 confirmed at 7.125 s with WCN off. Desktop visible at 14:09:18 and 14:10:30. |
| Dec 19 | B76 | USB heartbeat accepted at 5.750 s. BOOT1 sequence 206 confirmed at 7.229 s. Locator sent at 9.198 s, RAM OPEN submitted at 9.203 s. Next packet on the locator port at 9.204 s, no dispatch. WCN exit at 9.228 s. Desktop visible at 14:35:43 and 14:36:54. |
| Dec 19 | A77 | USB default at 5.080 s, heartbeat accepted at 6.411 s. BOOT0 sequence 209 confirmed at 8.084 s with WCN off. Desktop visible at 14:42:16 and 14:43:19. |
| Dec 19 | B78 | WLFW discovery at 12.228 s, WCN exit at 12.255 s. USB heartbeat accepted at 13.567 s, BOOT1 sequence 212 confirmed at 15.179 s. Desktop at 15:04:57, dark at 15:05:02 and 15:06:29. |
| Dec 19 | A79 | USB default at 4.109 s, heartbeat accepted at 5.180 s. BOOT0 sequence 215 confirmed at 6.804 s with WCN off. Desktop visible at 15:11:40 and 15:12:48. |
| Dec 19 | B80 | USB heartbeat accepted at 5.743 s, BOOT1 sequence 218 confirmed at 7.219 s. First TFTP request at 10.136 s, no dispatch, WCN exit at 10.169 s. Desktop at 16:41:07, dark at 16:41:12 and 16:42:06. |
| Dec 19 | A81 | USB default at 5.081 s, heartbeat accepted at 5.627 s. BOOT0 sequence 221 confirmed at 7.118 s with WCN off. Desktop visible at 16:48:06 and 16:49:13. |
| Dec 19 | B82 | USB heartbeat at 6.064 s, BOOT1 sequence 224 confirmed at 7.327 s. First RAM I/O request at 9.177 s, no dispatch, WCN exit at 9.209 s. Desktop visible at 17:16:42, 17:17:06 and 17:18:07. |
| Dec 19 | A83 | USB default at 3.044 s, heartbeat accepted at 5.088 s. BOOT0 sequence 227 confirmed at 6.606 s with WCN off. Desktop visible at 17:24:32 and 17:25:57. |
| Dec 19 | B84 | USB heartbeat at 5.803 s, BOOT1 sequence 230 confirmed at 7.519 s. First RAM read reply at 9.226 s, no further dispatch, WCN exit at 9.258 s. Desktop visible at 17:51:19, 17:51:43 and 17:52:50. |
| Dec 19 | A85 | USB default at 4.135 s, heartbeat accepted at 5.114 s. BOOT0 sequence 233 confirmed at 6.619 s with WCN off. Desktop visible at 18:01:39 and 18:03:10. |
| Dec 19 | B86 | USB heartbeat at 189.389 s, BOOT1 sequence 236 confirmed at 189.643 s. Third RAM read reply at 9.244 s, no further dispatch, WCN exit at 9.275 s. Desktop visible at 18:40:09, 18:41:05 and 18:42:57. |
| Dec 19 | A87 | USB default at 4.084 s, heartbeat accepted at 5.130 s. BOOT0 sequence 239 confirmed at 6.663 s with WCN off. Desktop visible at 18:48:41 and 18:50:17. |
| Dec 19 | B88 | USB default at 3.096 s, heartbeat at 5.742 s. BOOT1 sequence 242 confirmed at 7.156 s. RAM reply 5 at 9.868 s, write mask 24, WCN exit at 9.895 s. Desktop visible at 20:12:12, dark at 20:12:21 and 20:13:33. |
| Dec 19 | A89 | USB default at 4.076 s, heartbeat at 5.053 s. BOOT0 sequence 245 confirmed at 6.725 s. WCN off. Desktop visible at 20:17:45 and 20:19:07. |
| Dec 19 | B90 | USB default at 3.092 s, heartbeat at 5.689 s. BOOT1 sequence 248 confirmed at 7.198 s. RAM reply 4 at 9.557 s, write mask 8, WCN exit at 9.588 s. Desktop visible at 20:26:18 and 20:27:40. |
| Dec 19 | A91 | USB default at 3.054 s, heartbeat at 5.135 s. BOOT0 sequence 251 confirmed at 6.673 s. WCN off. Desktop visible at 20:31:42 and 20:33:03. |
| Dec 19 | B92 | USB default at 3.080 s, heartbeat at 5.998 s. BOOT1 sequence 254 confirmed at 7.525 s. RAM reply 5 at 9.985 s, write mask 24, WCN exit at 10.016 s. Console visible at 20:41:10, dark at 20:41:14 and 20:42:55. |
| Dec 19 | A93 | USB default at 2.117 s, heartbeat at 5.234 s. BOOT0 sequence 257 confirmed at 6.838 s. WCN off. Desktop visible at 20:47:12 and 20:48:19. |
| Dec 19 | B94 | USB default at 3.128 s, heartbeat at 5.886 s. BOOT1 sequence 260 confirmed at 7.146 s. RAM reply 5 at 9.911 s, write mask 24, WCN exit at 9.936 s. L12 enable acknowledged. Desktop visible at 20:55:43, dark at 20:55:47 and 20:56:57. |
| Dec 19 | A95 | USB default at 3.077 s, heartbeat at 5.202 s. BOOT0 sequence 263 confirmed at 6.696 s. WCN off. Desktop visible at 21:01:22 and 21:02:30. |
| Dec 19 | B96 | USB default at 3.479 s, touch polling at 4.824 s, heartbeat at 9.096 s. BOOT1 sequence 266 confirmed at 11.539 s. Both DSI enables acknowledged. At 12.517 s the survey reported 13 BSS and 11 WPA2 CCMP candidates. No saved network. Desktop visible at 21:10:21 and 21:12:02. |
| Dec 19 | A98 | USB default at 3.379 s, touch polling at 4.705 s, heartbeat at 8.950 s. BOOT0 sequence 269 confirmed at 11.520 s. Survey at 12.303 s reported 12 BSS and 11 WPA2 CCMP candidates. No saved network. |

The raw logs stay local because they include unit identifiers. Uptime in
the log and UTC from the external camera are separate clocks. Two
camera frames bound an observed change but cannot date a register write.

## Recovery and comparison procedure

1. Match the USB identity and the enrolled endpoint before updating.
   On Dec 19 the Windows USB bus address changed after the host restart.
   A stale attachment address prevented the relay from reconnecting.
   Verify the actual product and wait for an idle polling agent. Keep
   the paired bootloader intact. The relay at 23d017148 exhausted its
   five starts on B64. Restarting it on the host restored A65 without
   handset input. The host supervisor in MOB-0084 (c623ad24c) counts
   consecutive failures and short runs. It resumed after a WSL detach
   on A69 and across the physical update to B70.
2. Check for a fresh slot record in the ring. On this run the old ring
   had lost the boot lines. The agent denied a standalone reboot.
   Starting the installed system from FASTBOOT restored the evidence
   without flashing a partition. Do not infer slot state from the
   desktop or submit a second update to recover a missing response.
3. Validate the signed source, recovery bundle and free artifact space.
   The archived A61 timestamp expired Dec 18 at 18:40:25 UTC. The
   [release tool](../../scripts/release.py) issued a fresh timestamp in
   temporary staging after the archive digest and key chain were checked.
   Full release validation then succeeded. The original payload remained
   unchanged. The old package was retired after verification of its
   replacement. B62 through A65 carry timestamp versions 48 through 51.
4. Exercise the new trial, unconfirmed fallback, modified payload
   fallback and filesystem check on a disposable AAVMF volume. Each
   transition from 61 through 97 passed. A97 is a recovery package,
   exercised only on the emulator. These checks cover the loader and
   slots on the emulator. Confirm each physical install independently
   with [the USB updater](../../tools/jr510_uboot/effector_update.py),
   the matching manifest, slot record and completed operation.
5. Check camera availability before starting. A second viewer produced
   0xc00d3704 and empty captures. Resuming with one viewer restored
   fresh images. Compare the physical display after one minute and
   record service exit independently. Treat USB reachability, desktop
   composition and visible output as three separate observations.

## How to recognize a wireless result

On the B56 station build (5a431ce24) the first two-second wait for
the radio expired at 4.117 s. The retry worked at 12.416 s. Do not
diagnose a permanent timeout from the first line. Check W8 and the
station's auto-join result through the end of that boot.

The combined [init](../../init/src/main.rs) places the USB link in
wired slot 0 and lends the station separately as card 2. With default
preferences the [stack](../../netstack/src/main.rs) selects the first
usable gateway for the default route. The [station](../../wlan/src/main.rs)
may report the catalogue's channel count even on a listen-only WCN
configuration. Use the RX and TX counts from the radio itself.

For a future station test, select UZ locally on the phone and use the
paired channel 8 profile. Verify the country change on the radio. Join
through the station UI with a local network selected by the operator.
Keep credentials off the command line and out of logs. Confirm the
peer, both keys and DHCP on card 2. For a wireless trial the cable must
stay disconnected, the route must be card 2 when Effector accepts the
heartbeat, and the log must show no intervening wired link or loss of
the lease. See the [route validator](../../tools/jr510_uboot/effector_update.py)
and [station checks](../../issues/100005-MOB-0065-poco-station-service.md).
On Dec 19, replaying the 42 original rings from B56 through B96 and A98
through `check_route` in c4a02eab5 with `trial=True` accepted USB
and rejected Wi-Fi for every boot. The panel
diagnostics themselves do not expose a station.

## Cable recovery on the B86 to A87 transition

On Dec 19 the WSL 6.6.87.2 host logged `vhci_hcd: the urb (seqnum
549344) was already given back`, then a closed connection and
`acm_start_wb - usb_submit_urb(write bulk) failed: -19`. The relay
was in state D. Its kernel stack showed `usb_poison_urb`, `cdc_acm`,
`tty_port_shutdown` and `tty_release` during close. The virtual port
table reported empty sockets while the old device remained in sysfs.
Windows still saw the phone on a serial port with no USB/IP client.

After stopping automatic reattachment for this unit, a local bench
adapter matched the enrolled serial and Windows USB instance before
opening the serial port. It passed the byte stream to the wired
relay with the same framing and Effector destination filter. B86
then received its first USB route at 162.383 s. The same adapter
carried the A87 update and reconnected without handset input.
This adapter is local to the bench. The WSL driver is still blocked.

## Evidence fingerprints

SHA-256 of the original private records. The last six digits on timed
photos give UTC hour, minute and second. See the table above for dates.

| Record | SHA-256 |
|---|---|
| B38 USB ring | `34a7380e111a07bf7a7fd880ec25e3e724b9785a0736edace3743f2def3a48b4` |
| B40 USB ring | `9f5d77e2fb94d8e05d0982df3c6498879a523e101b9df334829e8890c93fd48a` |
| B54 USB ring | `341df2fecc0efd32fe47d6ad0759dd5f932d0357809495777d2357057318d658` |
| B54 receiver record | `07ca3917698ce6015917ebc08c910366b85cddbe7cd1988bb690c0cced7dfed2` |
| B56 USB ring | `71d662a33d1ef85c45051e4ddab5527a504f65578307b8fe6ca1bb35db41b17a` |
| B58 USB ring | `a0ba29050672ee8db5c0122dabcd5a94aa1a7705de7716851e2160eec8c032ce` |
| B60 USB ring | `396140fdc1ecece5e68e648742d11b3b4d1079043e634c870f74cc6c558503be` |
| A61 Dec 17 USB ring | `ab3e61773f76797bf60e0b331a5691c56d733f2835ecbfadfd1d5f7bd3af9620` |
| A61 Dec 19 USB ring | `f8513f2a34932f18745037e6308276b1e41c76b3f9d64a4f57eaf6498d30c056` |
| B62 USB ring | `7075c9f12bd409e5f80f6ebe053e87c931aa4525a67d600f056174b0e7d2b8be` |
| 61 to 62 AAVMF | `2befbfb5daa5f1561cf091baaffa9b17f99249c6c2051aaa4bea23f2fdc6b85d` |
| A63 USB ring | `be13fa62d0c0497397461eabe1968d9252b1554dacd1d3cc5fb9596fc39365ae` |
| 62 to 63 AAVMF | `0a9035ed9e793ffb45b86031d11c62d768dff98858304ed05ec241f38a19d516` |
| B64 USB ring | `f62e90e97bf315670db498a0a599126f2580ac4fb2e3aaacee68f455896a46a1` |
| 63 to 64 AAVMF | `4cddf81b5be4da03849e75a37dae18b56d15023b447bd0c1371c3456697107c4` |
| A65 USB ring | `a3435bc5aa087d7cc96b241db9b7d173e7063a8f9b90f8559cef0aefe953e52f` |
| 64 to 65 AAVMF | `a73f00f90e1cc9ef9e790b61e9155422de9916928ef05e1630f571fb539f3b31` |
| Camera capture error | `e2dbcddc74b369f41ed0f4fb5eef513d1ca4a55bc28ab26698cf8b55320e1bef` |
| A61 expired timestamp check | `fbc6d48ee108b802c3bfef8ec1f7fd87bcf93b6dd07ea9c2f8a062eaea61d46f` |
| poco-56-link-181254.jpg | `c7b5d5aa6d474479e1117bc754f833d144543a555880dbd3a18a85154aa6c194` |
| poco-56-link-181301.jpg | `a1475d99877dde963011161f66a4efb7e73caab2901a082f82f4d485e0ec3148` |
| poco-rpm58-182922.jpg | `a45c3ddb47c8371c7a984a50d47e799d1f3991d2c11d6b07e2a9b26257202aaf` |
| poco-rpm58-183016.jpg | `83a90fd4d60e07528a8006db5f7a6c82af5dd93bf90bfa86d8a94df7a8aa3efc` |
| poco-wlfw60-184528.jpg | `f53279b34fc98ac0e42d0a9e11a632ba28dc55af8a6711f48241db93753930df` |
| poco-wlfw60-184539.jpg | `118cde8c68d74a42bb036f11573bdb95716cab460f510ea32b775876a8c1093c` |
| poco-wlfw60-184622.jpg | `c2b674cad53e00263e97109ae325459a426fe55fb238f8471b8af407b4979834` |
| poco-1219-boot61.jpg | `24bb763e03b4e408175640a93c427bc8039a41b399c15eb927f968d5969f9924` |
| poco-ipcrtr62-092022.jpg | `94e8237ce5fb68fe5356890de50e14efb213a5db67a94f3bca1b6118852d59d3` |
| poco-ipcrtr62-092042.jpg | `a6518ff5c3f3e2c1f6b6ef52df2a7761dca5e1f604d0c12a29ef71e8c06d4f44` |
| poco-ipcrtr62-092111.jpg | `6a011d4d4f3996c1d08cb9c5e12706f8b747d9990fcdf8ba91469fbca46db952` |
| poco-ipcrtr62-092131.jpg | `75e195a092249f3229df6377eaac194d88cafffd2b16557012379566537fa654` |
| poco-a63-restored.jpg | `16d208859a27d0c0451af9feef49e079f7e3f8c8dd3cd9b236e5e42d11b36b49` |
| poco-hello64-093712.jpg | `496ac4b59d6dc0d2ac2dfa1bac76918ed9b561f856707f3750ae9d286f3e3a00` |
| poco-hello64-093732.jpg | `6da1f3e24e2fef7eabcd41a86e9b807cacd6c6d1e6888294c5e5a07d98f38408` |
| poco-hello64-093830.jpg | `42701e58075b20636bc2ecec82a9711e20ae78b238d14eb4431c5e556c1209e2` |
| poco-a65-verified.jpg | `9f4080d4c433cf8246c8e50268883658db56b1092930d63459b8cfcf9a03fb1f` |
| B66 USB ring | `77b1f2889dff3ef1d241eb73b2b70be3fd36c86f46407a7cdcf91e4528facb33` |
| B66 camera 102834 | `5cf8c5283f71c3af7432b36542f1ad246a65a4b1d9425b30c5c109e4c886de7d` |
| B66 camera 102952 | `9f27e8817d208a336df4d616548bc39b64a0b35755caba14360203fa660da984` |
| A67 USB ring | `7091f45adecb8ae939edccd70d0473e10e6267048a1c8fc60dc1c4da22b8b7bf` |
| A67 camera | `9ada4bcac2a3c50032d47d0433ce7b5a10a4b098c53ce5d68320be29e743311c` |
| B68 USB ring | `ead2dfe6b83964c818bf11674e75a0cb02781539dbdce0165e8eb1857e4d1ab3` |
| poco-locator68-104514.jpg | `459626d59c08bec60cb5116d4fe9913e5747aac4f3254d07717d561c398a9291` |
| poco-b68-verified.jpg | `e78ee5f435c336e7824a256ccf44ab163784cb34e637bb2cb79296eed420086b` |
| A69 USB ring | `49b5d15b07145f167cde8c045f7f1151724e8ae64cd294d7bc2ee334a2a94429` |
| poco-a69-verified.jpg | `18a435b7a96b555e2d67d9b7da4ea9f17058c074e468e79e02d7a3a3a93bc2cb` |
| B70 USB ring | `6d4d7bbbda27f67e93b8931ef7d816096be3af60f6a5ecba896e32c620105e5a` |
| poco-b70-live.jpg | `8c8040e37c3a3232e0b517485de078d86a0a2d231ab669de005ec8a4eac2e734` |
| poco-b70-verified.jpg | `cb0460b6ec865e332890a36d37284d9126625840505d0081799cc85351bd842c` |
| A71 USB ring | `9252e3adbf1bb778660101bd7d823563dcffb4a22987dbe8b0dfeb22ea4bb48f` |
| poco-a71-live.jpg | `217bd1425e8621b519429f03d49e0fd16bb2394eaa1a96359c503d072d8ce3a8` |
| poco-a71-verified.jpg | `3bfe5735dce71d986d120bade164ad5c0817e8da841e8981bc671576a3f6b1ac` |
| B72 USB ring | `c531e6e6d04fd8ff7d0920be06064b3e14809025356e1671225b9c2c6c6d2e12` |
| 71 to 72 AAVMF | `00ecd68761e4ce0a703758a66dc84755baf4388b23c8da56f0d10eeae74c1738` |
| 72 to 73 AAVMF | `424618348e8b52b14dc587c5a2d2bbb785bd764e2f6fa3592c78b0024550f247` |
| poco-72run-130539-130619.jpg | `f0202c6d99c968b3858c30b50390602250a558aff5114b8c1868df3c57bed73f` |
| poco-b72plus-130730.jpg | `070309b38dadacffa32b1c4e58609d61bd72a19759621e6fd3b1c91a4747a047` |
| A73 USB ring | `f23d5c0869877cec58fae3e3fcfb0c0af70868f9fa45fc084ad987daf9b31f1c` |
| poco-a73-131109-131219.jpg | `ae23ae09e2e5751c7508adeaef878d077ae3ab28198278687800b5404c4d7bb7` |
| poco-a73-minute-131321.jpg | `55db0c197200d71343971087c6d89d53a0e24945063d4f4c4ae441d49fac758f` |
| B74 USB ring | `95157b98fce0ca7c0209f5be90a34fc4481cec1a27ae29dd47cddb4f45962d4d` |
| 73 to 74 AAVMF | `9a65ca6ab61a4a650ac2b8fc06c6781125f26cbe6afcfa2b5c467eeb146e5e3c` |
| 74 to 75 AAVMF | `6c35c176ee59b7dc299d03432d0b927b79e102e9daffb6b85687ee113fa186a5` |
| poco-74late-140007-140206.jpg | `577205722eef969056836ad19c5142b3fbaf426af82184d34748c6e13cdeb543` |
| poco-74check-140253-140338.jpg | `309252f27054a9105521480b49ebd78ae4bd80d19746fdb2d8b4acdf4ca8ccfd` |
| A75 USB ring | `cea4d8a37039bd02358ea3a77492ad80a829987352dfca90bd29dbfe8d30c990` |
| poco-75verify-140611-140918.jpg | `d1c17a5274750b0fac3897471de0b56f537b90209939984e302a6d6ecbcd6dfe` |
| poco-75latest-141020-141030.jpg | `9b4424008478a3815f7209c01fa4eb9d51d1d1a041ea096570c999a7071f439f` |
| B76 USB ring | `94776fafe12c900ead7bc5e3af5c37f52cd3f2f7e48e56083378caa54193da4a` |
| 75 to 76 AAVMF | `16ca614143a45ee1f6e03ae44e9e3b78c55f4f99cdda1710ec6f9b090139d52f` |
| 76 to 77 AAVMF | `b853164799e22efded427a12578b2528c75d32d5d5ada0bfaeb0c2a134529764` |
| poco-76verify-143506-143543.jpg | `a8fcb2b948e316693304d8fe0b25be71fd0e77f032037b2d65dd39b7957d3f6c` |
| poco-76verify-143506-143654.jpg | `9203a58c4f6b5f731739a1f28727e917d5ad891c8437fe492a12f7755c089bfd` |
| A77 USB ring | `0e69cc9107b67ff7998d49e79482cd34fea88796aad0157c94c1bd44faceec28` |
| poco-77verify-143905-144216.jpg | `00ed829928c4c4710dc48021560cbc45e4e20755da64691ce09d4e3f1e12bc8f` |
| poco-77verify-143905-144319.jpg | `900063cf48be6a32fe0f08ca0c29e32918facd31e1867fcf83488e780c241e8f` |
| B78 USB ring | `ec5b745d410ab9270119e41bd7b13b70bfcc59f8809dd23a634e0ef1b0ecfc4e` |
| 77 to 78 AAVMF | `1da29342601bf8195f67bc5aaf0bf83643f02ff7c23587c7456854768ab670e7` |
| 78 to 79 AAVMF | `37d598b4ac6c4023357a07852d14d40a7648c0e5821850a080f4055b5f3bd9dd` |
| poco-78verify-150317-150457.jpg | `fd5798d646d8e45670f71c0c09a7d44609999f0f806dcb3c332712670a504570` |
| poco-78verify-150317-150502.jpg | `e861ec54373329a4dd8b94019a0c7401751ca180fe8aa1a1f095384654a568b1` |
| poco-78verify-150317-150629.jpg | `6826a3e21b306d3fd00d57f8c70b7f6bfe312fdd6d3e196e6aa25f4fdffbfafa` |
| A79 USB ring | `35c9914394bf56a3eb6b3ee2be968270f5b4de9c3581f5023fc95f1cb76e66d8` |
| poco-79verify-150905-151140.jpg | `9525a819bd5955a78dc3e173243349bea28714d9877587c97a4ed37df8812812` |
| poco-79verify-150905-151248.jpg | `43e42ef70046daa45d6265fb7808d9445a3fd30d4002750d83e6feb5c5a88b02` |
| B80 USB ring | `8d1cc461a54cd9d27908c29f678c7dca46913331908f110c6337e0fd26228cb2` |
| 79 to 80 AAVMF | `cbb61232611508b38604a57f01d7dd1525aae7d4ae4046f3d97db41dda16448e` |
| 80 to 81 AAVMF | `e985900fc550e44f9db1c61eb9f4bdd9a586f5745205c998de41985e09230dda` |
| poco-80frame-164048-164107.jpg | `6d7d453170c88bbd80371870b762f62fe2d4ff927b8a68401bd6a6c08cd078b5` |
| poco-80frame-164048-164112.jpg | `28ad0490f254569985fbeca3aeb91db24f27a86e3ab460f686c4a733de619d2e` |
| poco-80frame-164206.jpg | `25f5f3648069d43e76a1c80d415468f6c00a99161c5c47d0daa332ee84df7f15` |
| A81 USB ring | `fdd84d042389fcb6d20b4259d613ebaf0bd442ada00fd99fbdac4213489c28ea` |
| poco-81frame-164707-164806.jpg | `35ab4a82858d02db4cad4a87e466630bf163a9fdb6334b0bac2776ee30c50602` |
| poco-81frame-164814-164913.jpg | `fe8a784b5aaf19a3dce3d24728010bae8e4b497df877c200fc1f96d61838e60b` |
| B82 USB ring | `1718790a7a5a34db3eb55cea349d22a4c28b70a4980e58835a308db3129fb6b7` |
| 81 to 82 AAVMF | `433e3a3e9b8a38c6ee67cff8f033e30d1a2dffb53b2a93e6377356bdffb12d0d` |
| 82 to 83 AAVMF | `2b9f3bdcdd1b9fb9d269218bdd6458d60980afe2fa0bffe1dcbe885e2b4fdb57` |
| poco-82frame-171617-171642.jpg | `f24bbc4526bf1c7b164839b9cc72f7dd867bac35cb0118ed625508a4d42c8055` |
| poco-82frame-171617-171706.jpg | `15b1d0c90333802be53bdb278725b8cffa5217c3d7dd143ca4594ba1091176ad` |
| poco-82frame-171802-171807.jpg | `57eb926ebb247769edb88c235110098865951124074a02e250415db415adc573` |
| A83 USB ring | `60ebefffe75377df8a280690c0801b3b8a3afbf6d82ae49628b64539e774ef82` |
| poco-83frame-172407-172432.jpg | `874da9a9a2c8894f34f44de8f0a87adef1955d8eb4e08788759eb6d35a61d934` |
| poco-83frame-172552-172557.jpg | `ba937e29612def6b484de61f01d2e3c3e5bc128f636dc8821110841dee5ef0c5` |
| B84 USB ring | `832ffda2b70866614bf58d2f4e6742cffa705d9b6de099ad2c470c600854488c` |
| 83 to 84 AAVMF | `965fbd672da72a857feb320b08c71e65aef63a42bd9890b8b39e077c25ffc097` |
| 84 to 85 AAVMF | `aa7946376259fe8f53a8cf0c545c874f552912713819872464582587aff162f1` |
| poco-84frame-175050-175119.jpg | `6d266d23b40480306d95cc48ca3209ab589b57491948a4c634a258894c828c44` |
| poco-84frame-175050-175143.jpg | `c6ed78bd6812b822e1024b29db775fa80742b3e6068c1fffaee4e99767f25c09` |
| poco-84frame-175245-175250.jpg | `dfd500338d6b5d36c620ece8374cb5bf26c64f99eeefc055dedca4e540d7c9ef` |
| A85 USB ring | `491a7d67ce1c51f3d6f505ec1834c2f6178b9af7e87e6e7c55aa76393eee43c2` |
| poco-85frame-180110-180139.jpg | `a46af542ed1cd1726abbe0aac25570e1567898709a7d7d5258ae989ca292cd2a` |
| poco-85frame-180305-180310.jpg | `b06513cecf1cf0f4a296f6291c675bcebcd11d5fbb8be6807ef5358a5757d43b` |
| B86 USB ring | `98e87eaa8aba6cd6e948eb35be581e7f9a6da0093ab24c2e92360288c9bc2a2e` |
| 85 to 86 AAVMF | `687dcb5638a7dbc2c7eca2ce8c2d2f93af640e442f327f8b3c9b51af494ba9a0` |
| 86 to 87 AAVMF | `50818fc4d49bbae33188db46b69ad13248128bf3380fbf933eb8fc4b15da0133` |
| poco-86frame-183958-184009.jpg | `c081ffc2b4a3e9e8bfc253fabba1ed0debd0d88fb4f8636fe8257b37aa5dfa1f` |
| poco-86frame-183958-184105.jpg | `343781e3d73fe6bccdbab5e472ec02d8ee2b104358568c92b78cda8896a63955` |
| poco-86frame-184250-184257.jpg | `2e66d46f75e0a5c4a414467111794d87e3439bcea52668122e0ad4327b825280` |
| A87 USB ring | `12b87b707aed8e78f7628ed713610fe4cc6f94745de6db8a67d2fc99ec810477` |
| poco-87frame-184815-184841.jpg | `9028c84ed0817761ccc5c13443d09c8d067200491048517aa18c4ecaf09cf279` |
| poco-87frame-185011-185017.jpg | `a279eee77594a4c3dc299dc787a567cef377927df3011af84c345cafdf14e8d1` |
| B88 USB ring | `c40c1e7128a34820bd66a1ca36866a57ab53614c2268529ceab94bec19708582` |
| 87 to 88 AAVMF | `c45040f3c91004b57c04b4b7a8077e822a109fdb9ebfaa5ac93e2d56c9c6c9aa` |
| poco-88frame-201133-201212.jpg | `70e1899e6a05ef3c7aa2465706bd5993fe76acb586c253d661c3cf7ec1690074` |
| poco-88frame-201133-201221.jpg | `bd91d5e590fd95ede201249f88c0f5fbe66d0efd6de0595b8eb4d85f44bb6b4f` |
| poco-88frame-201328-201333.jpg | `1ae99653c44060681e5b70eb6d1a19e8e374f67df7f26646e1ced0299a5cf793` |
| A89 USB ring | `b494904c117f95a9fed537d50d9b853b34d079e91872aa699254bd61f3d8af64` |
| 88 to 89 AAVMF | `05d1184da424aef5eb28b02c57b5b1e9435523c092c20ef17df25efca54da010` |
| poco-89frame-201705-201745.jpg | `81684f041fd8f77a159a24d818b0a438bc18593e6c38677b124e8ee43a7e2253` |
| poco-89frame-201901-201907.jpg | `40167ff7117c51d47f279372fb8237904dd23aba2667763d0ea140f6f5a15c24` |
| B90 USB ring | `78430a46d92222318af62c38a2e05a68b7b8ba591091a32f6f0cf03f24fa3b9d` |
| 89 to 90 AAVMF | `7e1fa8814e096dd6c822f2b123ce5566ef86b2090646ec1b63bcc57152b3cf68` |
| poco-90frame-202540-202618.jpg | `41339cb02b9f6a80ac941a4351d96c59c1128bda9f4383ae0990359414b6b08f` |
| poco-90frame-202735-202740.jpg | `b50e9a759c6dba419d30e4bdfaf55440fa9a1bc391f0d053618466e1560ee194` |
| A91 USB ring | `9381b8f686adeabc53ace6392774ee7a849262fbeca3fc7afc918d657ff881c6` |
| 90 to 91 AAVMF | `0c6a7a56f0752afc9442bddcc00b41db6e1e6e826502867de8b6c2c5292372cd` |
| poco-91frame-203102-203142.jpg | `33c31b7e523e4a55499bae89528711f33d146809affa897045a8361246527d07` |
| poco-91frame-203258-203303.jpg | `dc7c2fba8770dbd7e71c5ae35c62c8b9e861b7a811f1b96c661a71683d285863` |
| B92 USB ring | `da3f6ab438eb1315d7328057832965faf4e55f32676cb0a580f8247f92377c7b` |
| 91 to 92 AAVMF | `725184a933bb631574bc3b2b6ffd589227a508eaef2c94e0d0c73abbd15bd657` |
| poco-92frame-204043-204110.jpg | `7455f41e68026cc046a6c038874df03a63108fb82faaedb84bc76925b8be27b0` |
| poco-92frame-204043-204114.jpg | `cd23142dd12e989c6acd55bfcc093cf6a9e892f2752aac01ec162c3427db9e59` |
| poco-92frame-204250-204255.jpg | `ea91bc674686a5d634a0049c6beb810b9898de7281565d65403cbb22b73d8bc6` |
| A93 USB ring | `c98753e1709293cad55bad7af721ad466c5e0f96f98ddc9136fd94d937fddd77` |
| 92 to 93 AAVMF | `c82065a8be3f69c4c5c5ed43dcd151cf5854fc6808f1531d00889d28fd9c4426` |
| poco-93frame-204618-204712.jpg | `f9a1320a916ba0c0e10b154b96f40c0f980c4b6b89ce0520ce5c54736a25b6d4` |
| poco-93frame-204813-204819.jpg | `9196b39d31234ea748b718c3e2cf8fb24245fac074da8150c6467b56f3eafb4a` |
| B94 USB ring | `b317bf6b9c96db83ca70723a9363757951dfbc0475fdda0bf47ad7fe6ee4fecd` |
| 93 to 94 AAVMF | `8421a599968a0b4ac4674a20bfaa6659c6486486a399a242ecbdf1413c01f5e1` |
| poco-94frame-205445-205543.jpg | `664bb4c4f37bb70ba8e6f379b60e58c866e6a87dd260109a33fad69235b2aea3` |
| poco-94frame-205445-205547.jpg | `d274a1381c2544b2e68dc5f1f21e62d92c3cee803d424f511429411dbb3ec6a3` |
| poco-94frame-205652-205657.jpg | `3f1168f806c713bbe9ca0b17d20493ca8d1b2c04d16fbc4983ccd44fb71d6a65` |
| A95 USB ring | `8afc42d442d3f85ff6162d1bbcc1f73b51819c68db7bcd0d55876b4f217301f2` |
| 94 to 95 AAVMF | `3613f4d61fcb3672798b2f8b37c5e19f9bfc6b667d86c49bf76095646ea1274b` |
| poco-95frame-210028-210122.jpg | `0c23f3767014f60082130da4eed82d4d4c98bfe31a9fe426772d180e49838b0a` |
| poco-95frame-210224-210230.jpg | `8e162bcde0a9473e819bdb08f6c0f72809a4b7329000e32da556b11ab40b762c` |
| B96 USB ring | `4451f3e098a4f8f17be5422eeabaf7e066c216c778e87bc89b220d7adeff084e` |
| 95 to 96 AAVMF | `4c29d553cfd34b96cfc40f04a034bcca5806ae4d2c65b9ac4e424d008d86170a` |
| 96 to 97 AAVMF | `d4951d89e00671dc0e011add64a521a823681c0cf2fe520acd3ed196a5b646a8` |
| poco-96frame-210933-211021.jpg | `be8a80e394b82e79fe6507ea66dfecba5c2b67913716165c68dcf767235e1982` |
| poco-96frame-211157-211202.jpg | `ce17c8108889c31aff111a565fa9851cb2bf0c81be4460fffb669b70ab726603` |

## Manual entry longer than a survey lifetime (2026-12-19 UTC)

The [join view](../../wifi/src/view.rs) can spend more than 15 seconds
accepting input between a scan and a join. The old [survey
code](../../wcn_wifi/src/survey.rs) at a5a135678 rejects even an
otherwise matching BSS after that interval. B96 reported no remembered
network. Its log does not demonstrate a slow manual join failure.

The new driver checks the expired selection and repeats a passive scan
on that channel only. A new complete survey must confirm the original
peer before starting authentication. The join timer begins after the
refresh. An unexpected scan completion stops the transport. A denied
channel, wildcard, lost cache or unknown peer cannot trigger a refresh.
On hardware wait at least 16 seconds before submitting a local selection.
Check W8 JOIN RESCAN, the association and the IP route separately. Do
not record the network name, passphrase or peer address in test reports.

On LEG9 cecba8185 built for x86-64 and AArch64. The four host
suites passed 7 station, 63 WCN, 13 FullMAC and 47 library cases.
The pinned handset revision e69c9fce9 passed 213 Rust checks and
61 loader tests. AAVMF exercised 96 to 98, unconfirmed and modified
fallback to 96 and fsck. A97 was an emulator-only recovery package.

The physical B96 to A98 USB update completed at 22:44:25 UTC.
The BOOT0 record confirmed slot A with B as fallback. The new
station remained at 00 with RX 4 and TX 0. A single 0x77 touch
firmware event at 5.455 s did not recur through 102.167 s. No
physical touch response or manual join is established by that log.
SHA-256 of the signed package and the first returned ring, respectively:

- `e7c1f38b1c008a3ac66584204de2dbe81ece285a220488484d6d515073f09ea0`
- `959a4fff8eaf54f13ffc4cd0561ea2606589f91a4f8b03e5f2c974368f0baaec`

## B99 touch client and the first country, 2026-12-20 UTC

Effector confirmed B99 on the paired C40 via USB at 15:41:00 UTC,
BOOT1 sequence 272, previous slot A98. The build at 624a061bd changes
wifi.elf and init.elf. The signed package and first returned ring have
these SHA-256 digests, respectively.

- `323f48023eebabc99f11329f99bcb67c00eed0f12e9a171c4bc8010bd608ed97`
- `8decac6ff74654b8b92ee08b81b20e92041c42e92442e3ceb085c5a45e684989`

Five attempts failed at JOIN SELECTION with Invalid. The station chose
00. W8 reported LISTEN RX 4 TX 0 ACCEPTED true. In that configuration
[survey::candidate](../../wcn_wifi/src/survey.rs) rejects any channel
before connecting. The station's catalogue count alone does not show
what WCN allows. A saved key exists but its correctness is unknown.
No password or new profile was sent with the release.

For a paired UZ deployment the optional init build parameter
`MIND_POCO_JOIN_COUNTRY=UZ` selects the owner's default only after an
empty keystore reply. A saved country, including 00, wins. The profile
keeps channels 1, 6 and 11 passive and can select a peer on channel 8
only. Read the driver's W8 TX count and join stage. The profile does
not replace the B54 unit match, firmware rules or fresh power checks.

## A100 reached peer creation on 2026-12-20 UTC

The enrolled paired unit booted 9933fbea2 via USB, with the station
change from 960ec7975. Effector accepted A100 at 16:28:39 UTC. BOOT0
sequence 275 confirmed A with fallback B99. The bench camera showed
the desktop. The retained package and first returned ring have SHA-256

- `3e3e963352d29ab3a8c9fad086c3a55ad52657d9fd1c5628716340563d19d82f`
- `dae421d33e7efc4022428729cf55db0478f98c6ddb1c1aeeedaee0bc14d748d2`

The keystore returned no selected country. At 12.301 s W8 reported
UZ RX 4 TX 1 ACCEPTED true. The station counted one transmit and three
listen-only channels. The passive scan took 657 ms. During a remembered
join, START and VDEV each reported 5 dBm and the statistic 10 half-dBm
in 240 bytes. These are device reports. At 13.248 s the attempt ended
after 257 ms with DEVICE MAP, then RESET REQUIRED. This precedes WPA2.
The A100 trace does not distinguish PEER_CREATE submission, the first
HTT notification, or the second. No evidence of an incorrect key, IP
lease or wireless Effector session follows. For a new firmware session
use a signed slot reboot. Never continue with a rejected mapping.

## B101 first HTT notification, 2026-12-20 UTC

The signed paired build a76e53c9f reached BOOT1 sequence 278 on the
handset, with A100 retained. It applied UZ RX 4 TX 1 and completed a
653 ms scan. At uptime 13.415 s the driver rejected a 32-byte CE1
transfer on endpoint 2 with flags zero and first payload byte 0x18.
The MAP check said FIRST, zero peers. No credential exchange began.
SHA-256 of package and first returned ring, respectively

- `91efb411bc15e13ff0b52a292dad34a0fb4dadc7c812eecdc1b5dcd96f2c7829`
- `4bd490650f5f97020a6d02f99979885a7cc58a02fe18ad1aac72f812e6bc4a25`

The [Qualcomm firmware API](https://android.googlesource.com/kernel/msm.git/+/dc5ba3aec0c47c04bf0e53508421eedb745fda8f/drivers/staging/fw-api/fw/htt.h)
defines FLOW_POOL_MAP and FLOW_POOL_UNMAP. The [sdm845 header](https://github.com/LineageOS/android_kernel_xiaomi_sdm845/blob/lineage-20/drivers/staging/fw-api/fw/htt.h#L11910-L12131)
(ISC, SHA-256 `40795c393aea17b578a0ccc176557dd905e0b9c66d12acf75ecfca76cc4aece3`)
assigns 0x18 to a four-byte header followed by 20 bytes per flow.
This is consistent with one flow in the observed 24-byte payload.
The older ath10k TLV enum alone does not document this extension.
Confirm the actual fields before accepting the notification. This is
descriptor budgeting, separate from the AP map and key confirmations.

## A102 returned flow, 2026-12-20 UTC

On the paired C40, 89e4fbdd1 confirmed BOOT0 sequence 281 with B101
as fallback. UZ applied, scan 659 ms. Both 5 dBm limits and the 10
half-dBm statistic were present. The driver accepted a single flow
map. At 13.720 s the next rejected HTT message was 0x19, 24 bytes
including HTC, CE1 endpoint 2, flags zero, flow still present, no
peer IDs. This precedes authentication. SHA-256 of package and ring

- `3d2613b75a139010bc0eda988b91c38886b16d38295b45c3915d8a4fc7ffb2f3`
- `0c46cb359633ab5248275486c04501f9184a60dfe869c19902287bc4124541e0`

The passive START and STOP and active START completed on CE2 before
the first CE1 read. A pending release from the passive interval is a
hypothesis. Check CE1 immediately after the passive STOP, before the
active START. Refuse a stale or missing release and keep rejection
of any unsolicited release while the active station owns the flow.

## B103 peer and authentication, 2026-12-20 UTC

Paired 64753298f confirmed BOOT1 sequence 284 via the USB agent with
A102 retained. UZ RX 4 TX 1, scan 654 ms. After separating the passive
STOP queue, the handset reached AUTHENTICATION at 13.425 s and
ASSOCIATION at 13.436 s. The transition requires a matched AP reply
and a successful management TX completion. At 13.462 s, Transport
during ASSOCIATION and MGMT reset required. These events cannot
identify a rejected password. Neither WPA2 nor DHCP was reached.
SHA-256 of package and first returned ring, respectively

- `a6f053f30d101bf57fcd0335d23e9c43f62f83ad578dffa4e086b64377448573`
- `8f57d4e09e258886e18ff82679327c32e8990226a5dad913e3669b1eebb1681d`

## Scope of the paired ceiling

The source is [the B54 independent receiver run](../../issues/100005-MOB-0057-poco-station.md#independent-receiver-result-on-the-paired-poco-2026-12-17-utc)
on this unit with firmware 0x342f0064 at 2447 MHz, 20 MHz. The Orange
Pi 4 Pro at about three metres reported median -59 dBm and -63 dBm
for the first 50 received probes at requested 5 and 2 dBm respectively.
The measured 4 dB difference concerns relative power. 5 dBm was the
highest tested setting, with PDEV statistics of 10 half-dBm. Do not
treat this as absolute power calibration or extend it to a different
firmware, handset, channel or ordinary release.

## A104 association completion, 2026-12-20 UTC

Paired 02ceb7cec confirmed BOOT0 sequence 287 via USB, with B103
available for recovery. Authentication at 13.331 s, association at
13.347 s and a matched 48-byte completion at 13.376 s with status 3.
There was no early AP reply. The [WMI status enumeration](https://github.com/LineageOS/android_kernel_xiaomi_sdm845/blob/lineage-20/drivers/staging/fw-api/fw/wmi_unified.h#L7491-L7527)
(Linux Foundation, ISC, header SHA-256
`059d4934b5b6db38555006fe58155d6727ddc97f5987d14078fc0c3fb95583e9`)
names 3 NO_ACK. This is a protocol interpretation, not an over-the-air
capture or a reason for the missing ACK. Neither WPA2 nor DHCP ran.
The next scan failed in 0 ms at 23.406 s. Check the scan independently
of the association and wait for a measured flow pool release on stop.
SHA-256 of package and first returned ring, respectively

- `a9e071e66259241423f184cb1b556cd4d16953f262180dd260e17944bbf55a11`
- `dbadeb1649c7dadfbf5c04e26a553da946419e972be65efa5674d6e0cea967a1`

## B105 AP acceptance, 2026-12-20 UTC

Paired 2193cd486, BOOT1 sequence 290, B105 confirmed over USB,
A104 retained. The passive scan took 655 ms. On UZ channel 8, open
authentication started at 13.801 s and association at 13.815 s. A
101-byte AP response reported status 0, with zero retries. The handset
reached peer confirmation at 13.821 s and stopped at 13.832 s. No
wireless link, key exchange or DHCP was observed. The last map record
is a pool release during cleanup. It cannot identify the failed event.
SHA-256 of package and ring, respectively

- `59451cc03e7fa976740dd504990e9b0486f1fdf081e740792484aff2b29871e3`
- `0ea377e98fca73978abdc18e6097a8cf8d3303ebd64b916dd03a13059e8e7324`

The [Qualcomm peer confirmation](https://github.com/LineageOS/android_kernel_xiaomi_sdm845/blob/lineage-20/drivers/staging/fw-api/fw/wmi_unified.h#L21008-L21020)
in the header identified under A104 has a 16-byte body including a
32-bit status at offset 12. The driver and the fixture both assumed a
12-byte body. The [TLV definitions](https://github.com/LineageOS/android_kernel_xiaomi_sdm845/blob/lineage-20/drivers/staging/fw-api/fw/wmi_tlv_defs.h#L610)
(header SHA-256 `7b03f54b09a3e5a8f8190214507d7e7586f17d4761b212a0547d277b5ad6ab86`,
Linux Foundation, ISC) give tag 434 by compiling the enum through
that entry. Verify the actual response on JR510 before attributing
the failure to this difference. Reject missing or nonzero status.

## A106 key confirmations and the USB relay, 2026-12-20 UTC

Paired af1e14c7e, BOOT0 sequence 293, A106 confirmed through USB with
B105 fallback. UZ channel 8, scan 654 ms. The handset progressed from
peer confirmation to WPA2 at 13.331 s with the status-bearing response.
It reached pairwise installation at 14.361 s and group installation at
14.362 s. The matching 24-byte key completion returned status 0.
During the final HTT send the device reported FULL after two maps.
Only a third distinct, in-range map for the current AP on vdev 0 can
give this error. The phase of the last WMI read can precede the failure.
Neither link-up nor a wireless address was observed. SHA-256 of package
and ring, respectively

- `2f2afa8b4136aac4a806f3b38b22a1c982c94f98db8c9c90fb0f2c4a15e4a4c7`
- `2e47af1a6f52f1f2a2eef4305da1ad5db785472b291df03251561072710bc6cf`

Compare Linux ath10k [core.h](https://github.com/torvalds/linux/blob/master/drivers/net/wireless/ath/ath10k/core.h#L419-L429)
and [txrx.c](https://github.com/torvalds/linux/blob/master/drivers/net/wireless/ath/ath10k/txrx.c#L223-L280),
ISC, local reference hashes
`ac81cfca4f82da8b3c1dde91b2e740345cb56f5784223950ef032edddf69bc66`
and `2b99f73dbb676451eb5006fce88a99b664bebe556f51d834bc779cc2c3c2414b`.
Multiple 11-bit IDs can map to one peer. Keep one bounded set for
the selected AP. Release every ID before reusing the association.

On LEG9 the local Windows serial relay had exhausted its nine starts.
The desktop was visible but the USB agent was offline. After verifying
the port, USB ID and serial again, restarting the local relay restored
DHCP and HTTPS without another update. The first new confirmed record
appeared at 253.345 s uptime. The relay now checks the device again at
each reconnect without the nine-start limit. It still stops on a mismatch,
a prolonged absence or rapid failure. This is a change to the workstation
session, independent of the handset image.

## B107 early NO_ACK, 2026-12-20 UTC

Paired f70aec62e, BOOT1 sequence 296, USB reconnected automatically
and confirmed B107 with A106 fallback. Scan 655 ms, UZ channel 8.
At 13.367 s the first authentication completed with status 3. No
association and no key installation, so this run does not test late
ID handling on the phone. The cleanup trace showed a 28-byte HTC
packet carrying WMI 0x6007, then MGMT FAILED. Package and ring SHA-256

- `46f2f6f509c1348f61d400987d399cb33b41f997ba9ffceb7071b1a37f844f0c`
- `635c123f320ab0a58c8282e2c5d1e3467d11cb638ef78eee9000b9780f5ad1ea`

The [peer deletion response](https://github.com/LineageOS/android_kernel_xiaomi_sdm845/blob/lineage-20/drivers/staging/fw-api/fw/wmi_unified.h#L20977-L20983)
and tag 451 (same headers as B105, event list at lines 1564–1567,
compiled tag enumeration through line 627) fit this packet. Accept it
only during deletion of the matching peer on vdev 0. It cannot stand
in for STOP. Exercise a subsequent scan after a failed join separately.

## A108 stopped during an HTT send, 2026-12-20 UTC

Paired 242616f61 from 50e7dfd91, BOOT0 sequence 299, A108 confirmed
over USB at 11.901 s with B107 fallback. UZ channel 8, scan 663 ms.
The phone passed authentication, association and peer confirmation.
WPA2 began at 13.339 s and stopped at 14.021 s. The last indication
was HTT DATA, 20 bytes. The transport stopped at HTT TX with two maps
and a live flow. The last ring read was empty. This does not distinguish
a lost completion from a negative status followed by a failed teardown.
Only card 0 got a lease. Package and ring SHA-256

- `90105ff691a6701e5ef70a21590d60320b3b728a4f2ab465d9bd4535b8054ffc`
- `4ba89dca1e322ff9f3a6cd2a2a2d4bc035d818abfb9cfcb99b98c05ede3077f5`

The HTT status field differs from that of WMI management completions.
See [Linux ath10k htt.h, ISC](https://github.com/torvalds/linux/blob/master/drivers/net/wireless/ath/ath10k/htt.h#L823-L828).
For a missing HTT acknowledgement (status 2), retry only an EAPOL
reply after both CE4 copy and a validated completion. Do not recycle
a descriptor if the status never arrived. Preserve the last result
across cleanup without recording the frame or peer.

### Nonempty in-order RX evidence for 100005-MOB-0052

On A108 the 20-byte HTT DATA indication immediately preceding the
first handshake reply can only be one item (8 + 12). In 242616f61,
`device::htt_control` only hands type 0x12 to the station.
`rx_ring::{items,completed}` and `Station::batch` check the full
list and the slot again before delivery. Reaching the reply send
requires a slot in this DMA grant, aligned to the receive buffer,
with DONE, matching length, Ethernet decapsulation and the selected
peer. The earlier A106 run required both incoming handshake steps
to reach key installation. See the two ring hashes above. This is
evidence for the one-item ownership check. It does not establish
multi-item traffic, repeated wrapping or a lease on card 2.

## B109 missing authentication response and late delete, 2026-12-20 UTC

Paired 5a6b97b26, BOOT1 sequence 302, B109 confirmed at 11.502 s
via USB, A108 retained. The observer lost an HTTPS request, then
resumed the same completed operation and verified its receipt and
boot journal. No duplicate submission. UZ 2447 MHz, scan 654 ms.
The management transmission completed with status zero, but MIND
observed no matching authentication response before the 10 s join
deadline. No EAPOL transmission on this run. At 33.501 s the next
passive scan stopped on a 28-byte packet, WMI 24583 (0x6007),
after teardown returned. Only card 0 had a lease.
Package and ring SHA-256

- `eded66f01dc5ffa52f2cf0bb2d60040e5c51f40ffcb0803ea6664292d1dbc5ab`
- `0e6ff737ba37b04472ac2069edd36bc7addcbefdd8a326ea9288656ea8ea7ecf`

Keep track of at most one expected peer deletion across STOP. The
firmware can send this reply before or after STOP. Discard the
expectation when the next peer is created. Check the vdev, peer,
tag, padding, exact length and absence of trailing TLVs. STOP and
all unmaps remain mandatory. A missing management response after a
successful completion can trigger a fresh request after 600 ms of
waiting. This is a host policy choice. It shares the two retries
and the original join deadline. A reported no-ACK instead reuses
the previous sequence number with the retry bit.

## A110 association, DHCP and a stale route, 2026-12-20 UTC

Paired 1e2bc467a from 33d54c03a. Both driver targets built. The
source branch passed 137 host cases. The paired branch passed 309
Rust and 61 Python cases. AAVMF returned an unconfirmed or modified
A110 to B109. On the handset BOOT0 sequence 305 confirmed A110 at
12.028 s via USB, with B109 fallback. Only this paired WCN and the
existing saved network on UZ channel 8 were exercised.

| Uptime (s) | Observed on the handset |
| --- | --- |
| 24.402 to 24.501 | Authentication, association, peer confirmation, WPA2 start |
| 25.561 to 25.601 | Pairwise and group installation, link and both keys confirmed |
| 26.479 and 30.218 | Card 2 ready, then a DHCP lease with a gateway |
| 54.279 | Transport error processing a 20-byte HTT indication during LINK UP. Last TX had completed with status 0, copy done in 32 ms. |
| 85.616 to 85.626 | Workstation serial relay stopped, USB link down, default card 2 |
| 184.030 to 184.793 | Relay restored, USB link up and default card 0 |

No fresh server heartbeat was seen through the wireless interval.
The cable remained physically inserted. A fresh log collection after
restarting the relay verified USB. No new card 2 down event was visible
to netstack before failover. The driver had stopped 31 s earlier, so
the test does not establish a working wireless Effector connection.
Do not treat a retained DHCP line and default route as sufficient
once the radio has reported failure. The last HTT TX stage string
does not identify the failing operation. The next driver needs to
distinguish receive validation failures and deliver the pending loss
event to wlan before leaving. SHA-256 in order, package, post-update
ring and ring after restoring USB

- `9dca50d1325da0411aa948cf99a2d0ac697c391d3eba5c357997f8d11f1d989c`
- `def09ae808f6c9e2d2f9a8294ecec61403966960ca4e02f90a743496fd8fc1d7`
- `709304607d6f97501eb5e06b95424d015457e3bc8edd358f96c51256f86f7824`

### B111 loss reached netstack (2026-12-20 UTC)

On this POCO with the saved UZ channel 8 network, paired 641923d1b
from 18eca3571 passed 311 Rust and 61 Python cases and the AAVMF
B111 to A110 rollback check. USB confirmed BOOT1 sequence 308 at
11.811 s. Both keys were confirmed at 13.246 s and card 2 acquired
a lease at 14.294 s. At 46.336 s a 20-byte HTT completion failed
the RX RESERVED check. The driver delivered LinkDown at 46.338 s.
Netstack registered card 2 down at 46.613 s. The wireless trial
stopped at preflight and USB stayed active. SHA-256, package and ring

- `dce1e4f5ec8a12f8a412a98e6721c4457e89f4d5e1437e0a768cfc70dedc937e`
- `6e51b9bafc65e51393446b37d1c0ddec519c976d3863a922957f5289cee115d0`

B111 did not distinguish bit 7 in info from a nonzero byte after
vdev. The comparison layout is Linux ath10k
[htt.h](https://codebrowser.dev/linux/linux/drivers/net/wireless/ath/ath10k/htt.h.html#1104)
and [htt_rx.c](https://codebrowser.dev/linux/linux/drivers/net/wireless/ath/ath10k/htt_rx.c.html)
(ISC, layout facts only). Their meaning on this firmware
is unknown. For a linked station outside key installation only,
discard the whole affected batch after validating the layout and
every slot twice. Reclaim completed slots without advancing packet
numbers, decoding payloads or publishing frames. Log a cumulative
shape mask once per change on the paired build (1 for info bit 7,
2 for byte 5). Keep offload, fragmentation, VDEV, item padding,
count, ownership, length and completion checks in force.

### A112 data completion after USB loss (2026-12-20 UTC)

Paired 256370c3f from 7fe12954f passed 312 Rust and 61 Python
cases and AAVMF rollback to B111. BOOT0 sequence 311 confirmed on
USB at 11.560 s. The saved UZ channel 8 AP reached both keys at
13.981 s and DHCP at 14.284 s. RX discard mask 2 at 42.727 s and
cumulative mask 3 at 43.557 s identify both header conditions. The
session stayed up across these completions.

The cable remained in place. Stopping the relay dropped the USB link
at 87.283 s. Default route switched to card 2 at 87.542 s. At
99.883 s the last HTT transmit on the send path had status 2
(no ACK), one attempt, copy complete, DONE, 298 ms. The station
ended and card 2 went down at 99.906 s. No fresh wireless heartbeat
was verified. Restarting the relay brought back the default USB
route at 206.885 s. A fresh collect-logs request worked on USB.
SHA-256 in order, package, first ring and ring after USB recovery

- `41814e724f51d68ea3fb9909fc007e862fb24e8f87a2c13fcd56f1c59c24ef92`
- `9105ef1a97d74bbc142870c4774415184b4a74c2a2889359c8bb854c66fc696a`
- `e65e0b6ab30678de9f3d6aa407946827b84175e93de1bb0e25a1bbbc593defec`

In A112 a false result from PeerIo::ethernet ended the station
even when the descriptor was retired and the only failure was
an unacknowledged packet. Return wlanfm failed for this one send
and keep the session. Do not retry data in the driver. Preserve
the stricter EAPOL path, deadline, ID and DMA completion checks.

### B113 stopped during group key renewal (2026-12-20 UTC)

Paired 599cbea69 from 5f0f9974d passed 314 Rust and 61 Python
cases and AAVMF rollback to A112. The input loop matches 1ed57ea58.
This package keeps the A112 wlan service. It does not include NET-0128
or NET-0131. USB confirmed BOOT1 sequence 314 at 11.901 s. The saved
UZ channel 8 AP reached both keys at 14.143 s and DHCP at 14.463 s.
Both unknown receive header forms were reclaimed again.

The first preflight returned a live lease, then Effector was briefly
busy. Before the next preflight, at 105.354 s, group key installation
stopped on KEY REPLY TX. The last control indication was HTT type 3
with 20 bytes including HTC and a PADDING rejection after three maps.
The copy finished without a matching transmit status. The driver
delivered LinkDown at 105.357 s. Card 2 went down at 105.751 s.
USB remained selected. No ordinary data no-ACK was observed. SHA-256
in order, package, first ring and repeated preflight

- `6c391bd70ee91221c7b59daa6873c8f7c6336c91b253e4d78b7bd72ffd5f230a`
- `8d3e04c2620797d8abb8dee475f76fcbc14123604cbf7c8e932eef42aeee99af`
- `4e449ea3ab8f3ea0217dba52f9a00170379ae42b9c52daec5de9e7df8cd62b00`

Comparison with ISC Linux ath10k
[layout](https://codebrowser.dev/linux/linux/drivers/net/wireless/ath/ath10k/htt.h.html#800),
[dispatch](https://codebrowser.dev/linux/linux/drivers/net/wireless/ath/ath10k/htt_rx.c.html#4111)
and [peer table](https://codebrowser.dev/linux/linux/drivers/net/wireless/ath/ath10k/txrx.c.html#246)
shows that the two trailing bytes are reserved. Mapping uses the
interface, peer ID and six-byte address. On a VDEV already up,
use only that identity and make an identical remap idempotent.
Retain exact size, VDEV, peer address, range, initial creation,
removal and final unmap checks. B113 did not log the ID or the
reserved bytes and cannot say whether it was a repeated ID.

### A114 first wireless Effector log and loss under traffic (2026-12-20 UTC)

Paired ec078d59d from e51411308 passed 315 Rust and 61 Python
cases plus the AAVMF return from an unconfirmed or modified A114
to B113. USB confirmed BOOT0 sequence 317 at 11.787 s. Both keys
were installed at 13.565 s and DHCP completed at 14.417 s on
the saved UZ channel 8 AP. This run has no later GROUP INSTALL
before the fault and cannot establish successful renewal.

The physical cable stayed in place. The USB network link dropped
at 83.009 s when the relay stopped. The default route switched to
card 2 at 83.617 s. A fresh Effector heartbeat followed by a new
collect-logs request returned the A114 ring through uptime 113.925 s.
The host checked the active slot, USB down, keys, lease, route and
absence of subsequent loss with `effector_update.check_route`.
Single data no-ACKs at 98.031 and 102.085 s left the link usable.
The counter reached at least 16 at 127.662 s. The second collection
did not start because no further fresh, ready heartbeat was seen
in that wait. At 164.089 s a transmit reported INVALID, copy done
but no status after 100 ms. The last HTT input was kind 18, 28 bytes
with HTC. The driver delivered LinkDown at 164.092 s. Card 2 went
down at 164.281 s. The relay returned, USB came up at 287.425 s
and card 0 was default at 287.478 s. Another log request succeeded
over USB. No wireless package activation was attempted.

The HTT path for kind 18 queues the message while waiting for a TX
completion. Eight outstanding events, each occupying a 2048-byte
buffer regardless of length, could fill this queue. A114 did not
log the depth. To distinguish that failure and absorb bursts, use
the same bounded memory for variable length records, signal busy
on subsequent data submissions from eight deferred events, and
record the queue depth and a separate capacity error. Keep the
existing TX deadline and reject invalid IDs or incomplete DMA.
SHA-256 in order, package, first ring, wireless ring and USB recovery

- `230fa0b2fa9d8ddb416de055c05598701b2c9303dc8f8e16d096c07a4a1a0ea6`
- `776dbddc241c8a39dc9f322cb7d22e1a5513409edbfbe9dba18c0d177b640b9a`
- `db2289c685f5e89c3908eb9ae5dde4f9ae844de0c8c8aea7a9901ef491886d86`
- `9304193ffb1c3901f5f29d5b4cfd2f2a318339c4e5202d4f12d7b2a65b64c3c6`

### B115 repeatable wireless log collection (2026-12-20 UTC)

Source 6c94f2618, paired 381edb6ae, enrolled SD, unchanged loader
and station service. After integration in fast-test 74ad21129 the
paired branch passed 317 Rust and 61 Python cases. AAVMF checked
A114 to B115 and return to A114 on a missing confirmation or modified
payload, followed by fsck. The FIFO test exercises 19 deferred events
during TX. A114 did not report its queue depth, so this comparison
does not identify the cause of the earlier failure.

The USB update completed. On this handset the trial heartbeat was
accepted at uptime 8.772 s, BOOT1 sequence 320 confirmed B with A
as fallback at 11.409 s. W8 accepted UZ RX 4 TX 1 and rejoined the
saved channel 8 AP. Both keys were confirmed at 13.902 s and DHCP
on card 2 at 14.472 s. The driver discarded receive headers with
reserved bits at 42.375 and 43.319 s.

Stop only the workstation USB data relay and leave the cable in
place. USB dropped at 84.497 s. The default route changed from card 0
to card 2 at 85.484 s. For each fresh ready heartbeat submit a new
Effector ring request. Validate the slot with `current(log, 116)`
and the route with `check_route(log, "wifi")` in
[effector_update.py](../../tools/jr510_uboot/effector_update.py).
All three rings passed, ending at 114.819, 170.592 and 268.739 s.
The stack dropped the old USB lease at 115.495 s. After starting
the relay, USB came up at 277.249 s and card 0 became default at
277.911 s. Two more rings passed the USB check through 306.019 and
418.461 s. The data no-ACK counter reached 32 at 205.824 s and
64 at 307.507 s. These are counts of missing acknowledgements,
not a measured packet loss rate.

SHA-256 in order, package, confirmation, three wireless rings and
first USB recovery ring

- `b6c791b4a4158d4b190b58dc7d5d00e1980909daba2624ba52298d4321bb40e0`
- `f5738f00435630c89da0d1e2650fb683e9bdb0034e46d634ad14d1fd7f3a56c0`
- `80c3a81917417d55b42b88097572819364129674b5ef546354c910dbfc5937d3`
- `0695cca61c523d45bda113cdc8ebd82465d3292316c69e7b991f9d2326a6e691`
- `d27a2901a02da95cbc0b1edb60cf2b68ec4a2036ac7a0ee6c618003cdd8e7c84`
- `83c0e5c71b9a5ccb056cc5cd5de3748526ce543dcabd83d406e8b9886b3bf300`

### B115 second handover and discovery refusal (2026-12-20 UTC)

An initial workstation API call timed out before stopping the
relay. The next USB log reached uptime 660.210 s. With the relay
stopped again, card 2 became default at 676.276 s, the old USB
address expired at 706.275 s, and a fourth independent wireless
log reached 709.060 s. Effector delivered the exact `update check`
command. The gateway admitted it at 736.528 s. At 736.924 s the
updater reported `TIMESTAMP VERSION 2 REFUSED: BELOW VERSION 100,
TAKEN BEFORE`. The operation returned exit 1, error `older`. USB
came up at 743.095 s and regained priority at 743.902 s. An
immediate log request found the endpoint busy or offline. A fresh
request over USB succeeded through 810.819 s. The same B115 boot
was still active. No second GROUP INSTALL, DATA BACKPRESSURE or
radio stop appears in that interval. Neither physical removal,
a full Wi-Fi update, a key renewal nor a rejoin after loss was
exercised. The two changes of route are not two associations.

SHA-256, fourth wireless ring and second USB recovery ring

- `9c0b440ecbf0135db3e995abf78ad7cb7f5788eee5d8a3e1e1ca5644bd13f8cb`
- `b993268c657e4fb4b16e5510b2662db451a8b6f18cbe93e09e2699a693232c1d`

[sd_releases.py](../../tools/jr510_uboot/sd_releases.py) installs
the release 2 discovery fixture in `data/catalog`, selected in
`update.txt` by [ramvol.py](../../tools/jr510_uboot/ramvol.py).
See the [fixed catalog note](../../tools/jr510_uboot/README.md).
The separate cable source `data/link/rel` also had an old timestamp
(29, rejected at 40.088 s). Neither source tracks developer bundle
uploads. The B115 package passed `effector_update.verify` and
`release.check_timestamp`. Its three catalog files total 1821 bytes.
The signed release is 115 and its timestamp is 100, expiring at
2026-12-21 21:51:54 UTC. Those files were checked only on the host.
Use a fresh verified catalog for a positive discovery test. Never
lower the accepted timestamp or grant arbitrary writes to the phone.

At 1062.437 s a further independent request via USB still showed
the same confirmed slot, one association, no card 2 loss and no
additional key installation. Most of this interval used USB as
default. SHA-256 of the final ring
`cee5a6de7a4cc22c6268286cb5c5cb9a9f32950cdcc55d07a0ef249a8beb1789`.

### B115 after the ring wrapped (2026-12-22 UTC)

The connected POCO still reported the same persistent Effector 1.6
boot ID as the B115 trial. The saved Effector ring (SHA-256
`f5738f00435630c89da0d1e2650fb683e9bdb0034e46d634ad14d1fd7f3a56c0`)
contained B115, fallback A and sequence 320 confirmed. The current
ring had lost all of those lines. The separate boot log request returned
`denied` on this enrollment. The endpoint, both ring operations, their
artifacts and their boot IDs agreed in the read-only USB preflight
of `e88bc3873`. The fresh ring SHA-256 was
`fe470a8a587e89f30d323ad3b50c0a211cdd3f1f2f4ba6644faa8630dbba1bac`.

At 129241.332 s USB went down. The default changed to NONE at
129241.352 s, USB returned at 129243.650 s and card 0 became the
default at 129244.370 s. No wireless fallback appeared in that interval.
The ring cannot date the loss or identify its cause. An earlier wireless
lease is insufficient evidence for a new transfer. See the
[USB preflight procedure](../../tools/jr510_uboot/README.md).

### Wi-Fi 1.5 station and paired clients (2026-12-22 UTC)

On LEG9 the `657912fce` integration of NET-0128 and NET-0131
passed 98 host tests (42 dot11, 21 FullMAC, 4 automatic joins, 5
wifijoin and 26 wifi). All 40 IDL files matched. In `8f85a40f0`,
the SD56 profile takes the same station, dot11 and Wi-Fi interface
changes, with the paired UZ channel 8 restriction. See
`git diff 657912fce 8f85a40f0 -- wlan/ dot11/src/ idl/wifi.wit libmind/src/idl/wifi.rs`.
Rebuild init, the WCN driver, wlan, wifi, shell, wm and netcheck together.
The interactive client binary matched B115. The new station contains
both the deferred-key and provider-loss checks.

The A116 ZIP SHA-256 was
`93c06013ff4917d723c077684a8bf87c1ed2ed0cc7f17dceb8a3d3ee85a59768`.
The release tool produced the same bytes twice with the same UTC stamp.
The old B115 archive matched the original installation hashes and
signatures at its recorded publication time. It was only an input.
A116 used a fresh signed timestamp 101 and passed current-time
verification. Independently changing each of the seven ELF files
and recomputing the ZIP CRC resulted in seven refusals.

QEMU AArch64 with AAVMF loaded A116 on trial. With no confirmation
it returned to B115 on the next boot. A separate A116 trial with
a changed init also returned to B115. The test image passed fsck.

On the enrolled POCO, Effector acknowledged the 42,550,479-byte
update from B115 to A116 via USB. No FASTBOOT action or bootloader
write was needed. Init confirmed the trial at 9.787 s. At 12.402 s
BOOT0 sequence 323 confirmed A with B as fallback, 0 tries. The
radio reported both keys installed at 13.733 s, DHCP for card 2
at 17.886 s. USB remained the preferred route. The first fresh
ring SHA-256 was
`3c3f3525455400ff7b448c1b758c86d316650621011675a63a0c1347f1c67ee4`.

During the first relay pause USB went down at 83.781 s and the
default moved to card 2 at 84.636 s. A fresh wireless journal through
104.341 s had SHA-256
`c0fdc1857b0dc990d788086737edc98bf25c60d006f8cd617d193ece211731c6`.
The observer stopped early on a busy heartbeat after the reply.
USB came up at 114.813 s and took priority at 114.860 s. The owner
rebooted during the following run. Discard that run across boot IDs.

The normal restart still showed A116, with both keys at 15.392 s
and card 2 DHCP at 26.341 s (journal SHA-256
`ad0ec8bc9c182ba81fff9b65a0a322481d92aea1cf2bde53718f630dbfea2f8c`).
With the observer now waiting for a free heartbeat between requests,
USB went down at 147.769 s. Card 2 became default at 147.770 s.
Four distinct Effector journals through 178.705, 217.995, 259.788
and 313.017 s arrived before enabling the relay again. USB came up
at 326.905 s and took priority at 326.928 s (final journal SHA-256
`a436346b344ae23a85f41e8c52fea175f5a28a999bade83660af4301ed1806cc`).
The WCN DATA NO ACK counter reached 64. These replies do not establish
lossless service, recovery from a dead radio or delivery of a signed
package over Wi-Fi. USB power stayed connected throughout that run.

### Standalone reboot on the enrolled A116 card (2026-12-22 UTC)

A separate Effector reboot request after restart returned HTTP 403
`denied: reboot not allowed by the owner`. The heartbeat omitted
`reboot_allowed` (false). The server's reboot handler checks this
before queuing the request. The local policy permits update apply
and the restart it needs. A116 reports `USB ETHERNET, LINK OFF`.
The cable provides the agent's network transport. It does not also
expose a local owner console. See `shell/src/policyctl.rs` for the
local confirmation and refusal of remote policy edits. On the phone,
`effector policy allow reboot on` and Y allow separate restarts.
For a new disposable card the independent build option in
`d4187fa05` is [documented here](../../tools/jr510_uboot/README.md).
Existing owner settings are outside the updated slots.

## B117 wireless transfer and USB confirmation (2026-12-22 UTC)

Same paired SD56 programs as A116 at 8f85a40f0, new signed manifest.
The 42,550,479-byte bundle has SHA-256
`83b7ee3a177c2a96191fbecc28ca5f99dc4ec5cca896dae04f261919f29ec20c`.
AAVMF selected B117 and fell back to A116 on both an unconfirmed
attempt and a modified payload. The image passed the filesystem check.

The USB cable supplied power. The paired Windows relay was stopped
at 11:23:41, before collecting a fresh journal over card 2. Effector
started the signed update at 11:25:22. The phone restarted without
a separate reboot operation. B117 reached trial at 6.078 s. On UZ
channel 8 the passive survey took 653 ms. Authentication began at
13.467 s. By 13.512 s, WMI reported status 3 with two retries and
no early response. Both reported 5 dBm limits matched, as did the
10 half-dBm statistics. No key exchange or wireless lease followed.
The next survey failed after 165 ms at 23.698 s on a 44-byte scan
event (0x3001), followed by WCN exit at 23.741 s. The log does not
give the event's reason or channel bitmap.

The paired tune replaces the passive list with channel 8 only.
Requesting a four-channel survey after STOP with that list is a
possible cause of incomplete coverage. The duration is consistent
with one dwell. The first missing ACK remains unexplained.

At 11:44:47 the operator restored the relay. Card 0 became default
at 240.928 s. Confirmation followed at 253.791 s, BOOT1 sequence
326 committed B117 with fallback A at 254.709 s. At 11:45:08 the
same operation returned `updated 117, slot B confirmed` and exit 0.
The trial journal has SHA-256
`94217868d0970db13026578237890d4fec8045e7a89fa8092ae3e7796a2fef55`.
The wireless-only check correctly rejected the mixed routes. This
run demonstrated wireless delivery and USB recovery. Independent
wireless confirmation after reboot remains open.

## A118 station and wireless preflight (2026-12-22 UTC)

On the paired SD56 branch, 3084649ff carries the station changes of
da294d3b0. After a restricted tune the next survey restores the
passive channel list. Authentication retries after explicit no-ACK
are paced at 100 and 200 ms within the existing deadline. This
does not establish why the original packet lacked an ACK.

With both sources on LEG9 the host tests passed for boot ABI (9),
services (33), WCN station (7), wcn_wifi (63), CE/HTC (3) and WLFW
(10). Ordinary x86-64 and AArch64 and paired AArch64 builds of init
and wcn_wifi passed. The test card still uses the UZ channel 8
profile and test keys. No bootloader, country or radio limit changed.

| Signed slot | Bundle SHA-256 | Manifest SHA-256 |
|---|---|---|
| A118 | `01c6248ec2913a52a0567372a284a5ff1a259d5ae30245cff74b7d4fbd74e679` | `7988aad9d6c2a713bd8e68e09aa204ff3d196bb309784a1821a3d63917e34381` |
| B119 | `4a946140acb4086325ab9f7308429b80257ed5484e971a962b1e003357a99470` | `d06bb59c48473bd7df10b25a4cdda7e82ad52f27df6a1b9988d38ab97882b3c0` |

Both versions use the same programs. For each, seven changed ELFs
with repaired ZIP CRCs failed verification on the host. In AAVMF
both a missing confirmation and a modified init returned to the
previous slot (B117 and A118 respectively), followed by a clean fsck.

Effector sent A118 over USB, 12:02:37 to 12:07:23. After the automatic
restart card 0 became default at 2.496 s. The trial heartbeat was
accepted at 9.812 s. BOOT0 sequence 329 confirmed A with fallback B
at 13.252 s. Authentication and association started at 13.567 and
13.581 s. Both keys were confirmed at 13.640 s and DHCP on card 2
followed at 14.409 s. The join did not exercise a retry. Log SHA-256
`8ae68fd04ff70e85d9d62064ef4ee3f9002442b463900b6b6a982a5fe894bc13`.

The first B119 upload completed on the server but the operator
client refused to submit the command on a single offline or busy
sample. Card 2 was default from 179.103 s until USB resumed at
326.387 s. The data no-ACK counter reached at least 16 without a
radio exit. Log SHA-256
`cab6e55e046241cabe0c291e4f8db2ab7821b38e94f08415c244a8f1a833168e`.
The server status alone does not identify a radio failure. At
69d33285f the client polls readiness only for an idle wireless
endpoint after upload, then revalidates the boot, slot and route.
The command and upload requests are never repeated. On LEG9
`python3 -B -m unittest test_effector_update test_live_effector`
from tools/jr510_uboot passed all 27 tests. The live retry used a
separate observer, not this revision of the client.

## B119 confirmed over Wi-Fi (2026-12-22 UTC)

On A118 the paired relay stopped at 12:13:27. A fresh heartbeat at
12:13:36 and ring at 12:13:58 showed the same boot with card 2 as
default. The observer matched the 42,550,799-byte artifact and
SHA-256 on the server before requesting one `update_agent`. The USB
cable supplied power throughout. No separate reboot command, FASTBOOT
or manual action. The start and finish timestamps on the operation
were 12:14:02.520 and 12:28:26.686 (864.166 seconds). Online status
occasionally went false during transfer. A Windows USB observer
sampled the paired gadget absent at 12:27:02 and back at 12:27:47.

On a new boot the wireless-only route check and signed trial check
passed on the same complete journal before starting the relay.

| Uptime (s) | Observation |
|---|---|
| 0.311 | USB Ethernet link false |
| 6.235 | B119 on trial |
| 13.391 | Survey succeeded in 660 ms |
| 13.678, 13.692, 13.738 | Authentication, association and WPA2 exchange started |
| 13.855 | Peer and both keys confirmed |
| 24.661 | DHCP and default route on card 2 |
| 25.503 | Effector accepted the trial heartbeat |
| 27.326 | BOOT1 sequence 332, B confirmed, fallback A118, zero tries |

Effector returned `updated 119, slot B confirmed` with exit 0. The
wireless journal reached 54.841 s, SHA-256
`81e3a79fc8db56defc09d83fac66e21cc427dae040fb881a606f359a30a1628a`.
Only after retrieval and verification was the relay restarted at
12:28:49–51. A second journal (SHA-256
`42eb0934380cdd6a021cf6dd83ef693d8ded9cd3a224a0cf55b22d851b1835ac`)
has the first as an exact prefix, the same boot ID and a new USB
link at 66.585 s. Card 0 regained priority at 66.838 s. As intended
the second log fails wireless-only validation.

This is one completed signed Wi-Fi trial on the paired test card.
The data no-ACK counter reached four by 53.820 s. Neither an
authentication retry, recovery after loss of the AP, physical removal
of USB, a corrected password by touch nor a fresh catalog offer was
exercised by this trial. The earlier B117 result remains mixed.

### B119 after switching routes twice more (2026-12-22 UTC)

The same boot switched from card 0 to card 2 at 333.638 s and back
at 432.009 s. Two wireless journal requests completed. During the
third readiness check the endpoint changed from ready to offline
or unready between two reads. The host stopped the check and restored
USB. A second cycle with a bounded recheck switched at 477.155 and
591.295 s. Three fresh journals at 499.038, 531.726 and 571.627 s
passed the route and boot checks. Each successive log includes the
previous one as an exact prefix, with one association and no card 2
link down. The final USB log through 602.850 s has SHA-256
`60dea55ff181368b48d3c1601935d83d9022027b6fb6eb1b85e43326167b149b`.

The no-ACK count reached at least 64 by 487.239 s. B119 does not
log the total. For the next paired build count completed ordinary
data descriptors with a successful or explicit no-ACK completion
per association. Report at powers of two of either count. Exclude
control traffic, refusal, busy and transport errors. These values
describe local completions, not unique IP packets or delivery at the
server. A missing ACK alone does not justify resending a frame.

### POCO A120 and B121 (2026-12-22 UTC)

The paired SD56 card ran these two USB trials on the same JR510
and the same UZ channel 8 profile. USB was the Effector route.
Only init, WCN and the signed manifest files changed in each package.

A120 (9933b33ee, paired 317f9bf68) was accepted over USB at 9.682 s
and confirmed on disk at 12.471 s, BOOT0 sequence 335, fallback B119.
Three surveys completed at 13.065, 23.761 and 34.434 s. The station
reached the WPA2 exchange at 35.356 s. At 35.888 s the reply had
timed out after two submissions in 500 ms. The second CE copy
completed, but no matching HTT status arrived before the deadline.
The first attempt had an explicit no-ACK by construction. Its duration
was not logged, so the time left for the second attempt is unknown.
WCN stopped. The USB agent remained available. No ordinary data
completion counters were exercised in this association.

- A120 journal SHA-256
  `79c6719241c9ec090856e7031f295bce5cae586e69478db696e4dced3fbe53e2`.
- A120 signed ZIP SHA-256
  `dae8633d9b0a7c0190d4f522643bfc6d39a268d56f624072b2b9e5851c833a9d`.

B121 (bb8e2d3f7, paired 1229ff3a6) records the elapsed time at the
last submission. After a matched EAPOL no-ACK, it requires at least
125 ms left in the shared 500 ms before submitting a fresh descriptor.
This is a retry policy, not a measured lower bound. On a completed
loss the station drops the session, validates the remaining receive
records without delivering any of them and reposts the whole batch.
A new survey still requires clean peer teardown. A missing completion,
invalid batch or failed teardown still prevents reuse. No data frame
retry was added.

Both branches passed 76 WCN library tests, including a late no-ACK,
a missing second completion, clean rejoin eligibility and refusal on
failed cleanup. Six host binaries passed 125 tests in total. The two
local packagings matched at 42,550,511 bytes. Seven modified packages
were rejected. AAVMF booted the B trial and returned to A both on
missing confirmation and on a modified init. Filesystem check passed.
These are host and emulator results.

- B121 signed ZIP SHA-256
  `ff3b38cc7f4fe759a5743a5ff72da18724a6dc2d7ea3740920c0778ec7936578`.
- B121 manifest SHA-256
  `49ff19a50b914d0ddc4bb6966a06ec5ae4635c7036165bbdf103d2c4e3751169`.

The B121 USB operation ran from 13:03:46 to 13:08:29 UTC, reporting
`updated 121, slot B confirmed`. Card 0 became default at 3.338 s.
The server accepted the heartbeat at 9.779 s and the updater recorded
BOOT1 sequence 338 at 13.191 s, B confirmed, A120 fallback. A single
survey completed at 13.021 s. Authentication, association and the WPA2
exchange started at 13.302, 13.308 and 13.337 s respectively. Both
keys were confirmed at 13.855 s. Card 2 obtained DHCP at 14.702 s.
The counter reached 2 missing ACKs out of 4 ordinary completions at
20.835 s. The journal through 53.268 s has SHA-256
`318304c843e024676ff374706a1ead7d0b47ae47317834dd132721d17b36efcd`.
The clean join does not establish that A120's timeout was caused by
a late retry. No missing EAPOL completion was injected on this phone.

#### Two B121 relay interruptions

The USB cable remained attached. Both cycles stopped and restored
the Windows relay. Logs have the same boot ID and extend each other.

- At 85.457 s card 2 became default. Effector received a 34,999-byte
  journal over Wi-Fi. The next collection finished on the handset at
  140.102 s but the POST carrying the result failed at 152.775 s.
  At 153.463 s TCP reported 11 of 12 data segments refused in the
  observed interval. WCN recorded 64 missing ACKs in 257 completed
  data submissions by 170.266 s. At 180.627 s netstack reported
  43 refused or unanswered sends, 4,796 skipped visits and 16,599 ms
  spent in card IPC in one minute. WLAN reported zero receive queue
  drops at 192.360 s. Those counters cover different layers and
  intervals. They cannot identify the cause of the missing ACKs.
  The server timed out the operation after 120 seconds. At 261.497 s
  card 0 became default again. Effector reconnected at 281.844 s and
  the server accepted the late reply without the artifact at 309.858 s.
  A new collection over USB succeeded.
- At 388.995 s card 2 became default again. No new heartbeat arrived
  on that route. At 407.197 s a 26-byte management disconnect with
  reason 7 ended the session. This is not proof of beacon loss. The
  most recent HTT send had completed successfully in 57 ms, with
  no deferred frames at that earlier point. The station converts a
  management disconnect to Transport if peer cleanup fails. The
  stale HTT TX label did not say which cleanup step failed. WLAN
  received the down event before the WCN process stopped at 407.333 s.
  Card 2 went down at 407.576 s, leaving no default route. USB became
  default at 460.306 s and Effector reconnected by 472.552 s. A fresh
  USB log succeeded. No autonomous Wi-Fi recovery on this run.

Journal SHA-256, first Wi-Fi response, first USB recovery and second
USB recovery respectively

- `35a064c4648a5c7c90c9d9fc9592ff1b7bdded07903c553ab7ad8bd3b6ff03af`
- `0e24d210d59a9bc91ab641fff55ab8e7301d0fd9701674b2a6387a395949ffaf`
- `ccbdab849dd6cbcd8a97fe7dea65038467631c256f704cd2f876f427f8e341a5`

### POCO A122 (2026-12-22 UTC)

ea6d2f1e0 (paired 51ec1a670) labels DOWN, peer deletion, unmap,
STOP, STOP reply, flow release and deferred receive checks separately.
It reports remaining peer references and queued messages. The
driver used to reject every deferred HTT receive during shutdown.
That was one possible failure, not a diagnosis of the B121 incident.

Only a management disconnect from a fully linked station outside
a receive batch, with no pending management or key installation,
can select the new reclamation path. It requires peer unmaps, STOP
confirmation, no live flow, a matching pool and ring index, and
completed non-overlapping buffers across the entire queue. Nothing is
delivered to the next association. Duplicate or unfinished slots,
invalid addresses, an active batch, an unexpected producer index and
missing STOP all failed closed in the synthetic controller. A valid
two-buffer queue crossed the ring boundary and allowed another join.
The tests also distinguish a missing peer unmap from a missing STOP.

The two branches each passed 77 library tests. The six host binaries
passed 125 cases. Both packagings at the same timestamp matched.
Seven mutation checks passed. AAVMF started A122 and fell back to
B121 in both unconfirmed and modified-init tests. Filesystem check
passed. These checks do not reproduce a physical radio disconnect.

- A122 signed ZIP (42,551,391 bytes) SHA-256
  `f005f5307ea06fc2136e7ba4e9297a28f5538600b9b3265f52949cb883e95549`.
- A122 manifest SHA-256
  `ed390779a883e76f529a6feda50ce5abe5dcd88f0736eb6d1470d648ebd8bc99`.

#### Paired handset and relay switch

The signed USB operation ran from 13:25:23.872 to 13:30:56.340 UTC.
Effector returned exit 0. The handset recorded trial A122 at 6.191 s,
accepted the heartbeat at 9.892 s and wrote confirmed BOOT0 sequence
341 at 13.182 s with B121 as fallback. The USB route came up first.
Three authentication attempts ended with transport errors at 13.662,
24.976 and 36.269 s. Each logged a 48-byte TX completion with status
3 and two retries. The fourth attempt completed WPA2 at 47.621 s,
then DHCP on card 2 at 48.373 s. These were initial joins.

Stopping only the PC relay left the cable attached. The same boot
switched the default route to card 2 at 147.757 s. A 39,022-byte
ring reached the operator through Effector with the relay still off.
The full switch, transfer and idle check took 33.5 s. Restarting the
relay restored card 0 as default at 183.133 s. The first operation
after restoration took 29.36 s and the next took 0.98 s on the
server. Both returned complete logs. The route is evidence of the
default at the snapshot, not of the path taken by each existing
connection. The radio logged 8 missing ACKs in 128 completions at
184.647 s and 32 in 233 at 215.061 s. The cause is still open.

This USB update with a later route switch is separate from the B119
wireless trial. It did not reproduce B121's loss after association.
The new cleanup path still needs a real disconnect and rejoin.

| A122 ring | SHA-256 |
| --- | --- |
| Confirmed boot | `eae9649580e7f5bd219417b4e6b58e158766e900517e7bac22ae9c4cc01c6e61` |
| Before pause | `877962da67053be6ac6082c8c47cf87244508d5778a984339782890cbaf768c8` |
| Wireless | `70f6a8b36e456c223e910b8df354a3ada66c427d8f72c752e87b925ff526e53f` |
| USB default restored | `04aa200673be31df88e827765f8e1751825a4d244965750d4df0087e14109a15` |
| Follow-up | `0fc74e4391746e29db03f3a84cd5ffb59b40afd74923aa03015a4ad7b8be6503` |

#### A122 after 28 hours, 2026-12-23 UTC

On the same paired SD56 boot with USB preferred, stopping just the
Windows relay produced no fresh Effector heartbeat within 70 seconds.
Restoring the relay restored remote access without restarting the
handset. The log collected at 17:54:46–17:54:48 UTC (344,009 bytes,
SHA-256 `009e4aedf2e1cced54837026ca9e4ae62d5fe5693be27ec1a1faa99cf9999c69`)
contains these seconds since boot.

| Uptime | Observation |
| --- | --- |
| 102128.269 | DTR off. USB link down |
| 102128.758–102128.759 | Card 0 down. Default route NONE |
| 102138.836 | Agent TLS connect returned NoNetwork |
| 102158.767 | USB address dropped after the hold |
| 102202.000 | DTR on |
| 102203.001–102203.032 | Card 0 up, DHCP and card 0 default again |
| 102262.729 | Agent accepted |

The ring began at 77104.621 s. Its 271 card 2 minute reports total
zero frames accepted for transmission and 1,587 refused or unanswered.
An earlier overlapping ring (SHA-256
`72b2dd0e47f3a42dadc2d9ca89795fd34cc806a39a5ee395e7419b613f2af1d3`)
already reported one refusal at 75660.076 s. Do not sum the overlap.
At 86460.165 s there were three in a minute and at 86520.352 s six.
The pattern fits failed renewal followed by DHCP discovery at ten-second
intervals (smoltcp 0.14 dhcpv4 RetryConfig). No lease duration, packet
type, link loss event or driver exit is established by these counters.

At 51ec1a670 the stack still polls DHCP when the interface has lost link.
A card send over IPC counts both a negative reply and a timeout as a
refusal. WLAN answers NoDevice while outside Joined. A DHCP deconfigure
without a held address clears the lease silently. The boot service
cannot simply be restarted after a WCN exit because its firmware input
and DMA grants are single-use. See `Link::poll`, `Stack::watch_link`,
`Wlan::net` and the WCN checks in init's `start` and `ended`.
The older B121 management disconnect does not identify the cause on
A122. Keep USB recovery and capture the transition on the next run.

## B123 USB update and first wireless return (2026-12-23 UTC)

Before the update, two more overlapping reads on A122 at 103440.074
and 103500.242 s each showed zero accepted and six refused or unanswered
card sends. The redacted series SHA-256 is
`9598d09e17021e1bf8214275bbe36af2123df4dae74140de768923b8610be741`.
The earlier loss remained outside the ring. [NET-0132](../../issues/100005-NET-0132-a-lost-lease-said.md)
separates the causes on a later stack. A122 and B123 have the combined count.

The SD56 port d80d5ac7b contains the WCN event changes of d7d056c9e
and the agent's repeated ring identity. The signed release SHA-256 is
`dff6b59ba335d3476bd7937b906110d0a1854c4e6325f9a0ac4987d358c18e58`.
The verifier refused eight mutations. On AAVMF, confirmation kept
B123 and both an unconfirmed and a modified candidate went back to
A122. The filesystem check passed. These are emulator results.

On the handset, the owner's restart gave a fresh A122 receipt (ring
SHA-256 `59a001ba550689873140aab9ff27b51fb5f9d470180e8e1037ceaa5820215c71`).
Effector installed B123 over USB. The journal showed sequence 344,
confirmed B at 13.359 s, fallback A, no outstanding try. WCN confirmed
keys at 15.554 s on UZ channel 8. The first two missing data ACK reports
were at 16.351 and 26.411 s. Card 2 acquired an address at 46.272 s
(ring SHA-256 `b7f6647b1479da20edf0ca1d02ebf59bef81425c1cf38a5d57626403ac699d5a`).

With USB power present, pausing the relay brought the USB link down
at 123.971 s. Card 2 became the default at 124.696 s. TLS connected
at 136.014 s. The agent received a ring request at 164.098 s and
finished collection at 164.901 s. Posting the 37,527-byte result
failed at 171.453, 201.670 and 272.781 s. Data backpressure appeared
at 183.297 s. The server timed out. At 288.710 s WCN had reported
128 missing ACKs out of 444 data completions. These counts do not
measure packet loss on the air or TCP loss. They do not identify
which part of the path prevented delivery.

Restoring USB brought the link up at 293.858 s. Card 0 regained
priority at 294.867 s, TLS reconnected at 297.115 s and the old
command was acknowledged late without the ring at 313.907 s. A new
collection at 324.456 s succeeded. Ring SHA-256 before and after:

- `20bb511e6eb7e4e69db3fa921cc695b20cc248bad4accb159d82276bebea9989`
- `53d0aaa847f8fff20d57449f7b723c87b853fd99479f26352153f886d2218aee`

The update preserved the owner's policy. B123 reports USB Ethernet
with LINK off. The separate reboot permission is still off as of
19:08 UTC. Use the [owner console](#standalone-reboot-on-the-enrolled-a116-card-2026-12-22-utc).
This saved-profile run did not exercise touch input or password correction.

## A124 via USB and the local reboot permission (2026-12-23 UTC)

Paired SD56 commit `a1bad07e2` took the shell change from `02faa709c`
and the Wi-Fi client change from `2b275e1c7`. Only the four programs
`shell`, `init`, `wifi` and `wlan` changed in the signed release.
The archive was 42,567,847 bytes, SHA-256
`313d5b6951d64918a8773da89373d63d30741c9b7d8c70f94fdec3ac417ca38c`.
Each of eight payload mutations failed verification. On AAVMF the
trial booted A124. Both exhausted tries and a changed `shell.elf`
returned to B123. The filesystem check passed (trial log SHA-256
`81fc984809d1d1161b68e363adfcdfd435c2e1554b8d6c381fd5e259c8a4c97c`).

On the phone, Effector accepted the USB update from confirmed B123
(sequence 344) at 19:37 UTC. The relay reacquired the gadget after
the restart. The A124 log shows 63 images verified, the trial heartbeat
accepted at 9.904 s, BOOT0 sequence 347 confirmed at 13.500 s with B
as fallback and no pending tries, then release 124 stored at 41.878 s.
Effector reported `updated 124, slot A confirmed` by 19:43 UTC.
Ring SHA-256 before and after:

- `17a8137aaa501d7d80f668c614f896abe7c75202abb7de0770cc7baf05f4ec76`
- `d3061d77deb140352a4a3ac85241f54b7aefdb06902d941c9d110c0df80b35f3`

WCN confirmed both keys at 13.752 s. The saved network came up on
channel 8 and card 2 obtained a DHCP lease at 14.443 s. The trial
heartbeat preceded that lease. This run establishes neither Wi-Fi
delivery nor manual password correction. NET-0132 is not in this
paired stack.

The first post-update endpoint check at 19:43 UTC still denied
standalone reboot. Updating a slot does not change the owner's policy.
Use the [phone controls](../../tools/jr510_uboot/README.md#removable-trial-bench-100005-mob-0061)
and verify `reboot_allowed` separately on the next heartbeat.

### Recovering the A124 boot receipt

The server retained one completed ring collection matching the SHA-256
of the post-update log above. On LEG9 the operator fetched that operation
and its artifact, validated ownership and hash with `Client.ring_bytes`,
then replayed the A124 confirmation through `effector_update.confirm`
at `30dd8262b` using GET only. The reported receipt matched that
collection. The replay used the existing update and log results.
No second update or restart was issued.

A second read at 478.095 s still contained the initial marker and
three additional markers for this boot (SHA-256
`d3918539a4cbde43d63199c775d544a90170738b44237b684dbd2f42ffd2314a`).
This does not exercise rollover. The next USB preflight after rollover
still needs a fresh link and route in the current ring.

### A124 after physical USB removal and local reboot consent

On 2026-12-23 UTC the owner tried an OTG keyboard, selected the menu
entry for remote restarts and reconnected the PC cable. The same
A124 boot yielded an Effector ring, SHA-256
`1a9c068810be03eac915cc204a0b27e42ccfeb628b5b38783781f52fc7e4ff1b`.
Times below are seconds since the phone boot.

- USB link down at 1335.321, default route card 2 at 1336.301.
  The server last saw the endpoint at 20:06:00 UTC before the outage.
  No wireless update was attempted. The WCN data count reached 64
  missing ACKs in 167 completions by 1474.063.
- At 1498.074 the session reported a disconnect with code 4.
  The peer count and deferred count were zero. STOP was acknowledged.
  `MapCheck` showed `CLEAR FLOW`, `RING`, pipe 1 and `TIMEOUT`.
  The driver delivered link down, then exited. At 1498.107 init
  required modem reset before reuse. The first new scan returned
  `NoDevice`. The station still had no driver at 1508.079. The
  default route was removed at 1498.839. This identifies a recovery
  failure after the disconnect. It does not identify the cause of
  the missing ACKs or justify reusing a pool owned by the radio.
- At 1615.707 the shell logged `KEY MENU: Allow Effector reboot`.
  At 1616.120 it saved `+ reboot on` in the five-rule policy and
  confirmed that the gateway read all five. The owner also reported
  trying the shell. The recorded write followed the key menu.
- The network agent restarted during the outage, without restarting
  the kernel. On USB return card 0 was selected at 1750.303 and init
  reported the server had accepted the agent at 1759.976. Endpoint
  checks at 20:11:57 and 20:16:47 UTC showed the same boot ID,
  ready, `reboot_allowed=true` and no pending trial. These checks preceded the
  [standalone reboot](#a124-standalone-reboot-and-delayed-wireless-lease).
- A124 booted with DWC2 in the device role for USB Ethernet. The
  operator reported no keyboard input through the adapter. The log
  shows no transition to a USB host. Link loss alone is insufficient
  evidence to source VBUS. See [MOB-0074](../../issues/100005-MOB-0074-poco-otg.md).

### A124 standalone reboot and delayed wireless lease

On 2026-12-23 UTC, with USB restored and the modem stopped, the bench
checked the signed A124 trial confirmation, fallback B123, the current
boot ID, an idle queue and the local reboot grant. A single Effector
`reboot` operation without force or an update was created at 20:25:18.
The server recorded completion at 20:26:20 with a 57.159 s reconnect
interval. The same agent returned with a different boot ID. Both IDs
matched the respective pre- and post-operation rings. The new heartbeat
reported `reboot_allowed=true`, ready, with no outstanding trial.

The new ring shows a regular boot of confirmed A124, manifest
`a0ab4a45fdde2e9e`. USB received a lease at 3.349 s and card 0 became
the default route at 3.350 s. The saved station joined on the first
attempt on channel 8, confirming both keys at 15.042 s. Card 2 was
ready for DHCP at 15.193 s. The radio reported DATA NO ACK at 1/1,
2/2, 4/4 and 8/8 by 85.549 s. A short capture through 88.286 s showed
no wireless lease. A longer capture showed one at 115.345 s, 100.152 s
after card readiness. Do not infer DHCP packet identity from aggregate
radio counters. USB was still selected. This run tests neither a
wireless reboot command nor recovery without restarting the phone.

Source: the Effector operation result, endpoint query and the private
`collect_logs` ring through 119.696 s on LEG9, SHA-256
`604ee94459cdea57615ab66cf4a59af9ae36d3749818830fb4c72897269add29`.

### A124 on standby and B125 over USB (2026-12-24 UTC)

On the paired JR510 with USB still selected, the longer capture of
the preceding A124 reboot shows a code 4 disconnect at 5029.925 s.
The peer count and deferred count were zero. STOP succeeded but
CLEAR FLOW timed out on the CE1 ring. WCN stopped at 5029.954 s and
the next scan returned NoDevice. The rejoin message announces an
intention. It was not a second connection. USB stayed available for
more than six hours. Thus this failure also occurred without switching
the default route away from USB. The private Effector ring fetched
at 03:11:46 UTC has SHA-256
`8b25f611762e1d4496869d41f09cb80bdd5ef9699fbd8671c5ed666af8a166ba`.

After a further authorized standalone reboot over USB, Effector
installed the signed B125 release from A124. The server completed the
operation with exit code 0 and a new boot ID. The agent again reported
reboot allowed and no trial pending. The operating system confirmed
B on disk at 13.514 s with fallback A. The current route was card 0.
The paired SD build fa7c094e7 contains the WCN diagnostics from
daaca33bc, the send outcome counters from 186d701cb and the station
notice from bc5934134. No change to the allowed transmitter or keys.
Both offline transport checks passed, nine mutations were rejected
and 150 host cases passed on the paired source. AAVMF selected B125
and returned to A124 both without confirmation and with an altered
wcn_wifi.elf. Those two rollback checks were on emulator copies only.

On the same POCO boot the WPA2 keys were confirmed at 14.688 s,
card 2 was ready at 15.193 s and DHCP on card 2 completed at 176.620 s.
The first successful send after nine consecutive no-ACK completions
was logged at 155.404 s, 89820 ms after the first in the run.
The counter is for ordinary data. It cannot identify a DHCP frame.

With only the host relay paused and the cable still physically connected,
card 2 became the default at 232.437 s. Effector received fresh contact
and ran a ring request, which timed out after 120 s. By 352.066 s the
driver had reported 128 no-ACK completions in 309. The two card 2
minute samples at 300.226 and 360.250 s were respectively 110 taken,
0 refused, 48 unanswered, 0 with link down and 107, 0, 52, 0.
Calls missing their deadlines and radio completion status are separate
observations. In particular the B125 FullMAC path returned success
on an explicit failure from the driver. See
[100005-NET-0135](../../issues/100005-NET-0135-a-frame-a-fullmac-radio-did-not-take-is-said.md).
Card 2 did not lose its lease during this interval. The relay resumed,
card 0 regained priority at 393.746 s, and a fresh verified ring through
424.254 s extended the one before the pause on the same boot.
Wireless log retrieval and recovery from CLEAR FLOW remain open.

SHA-256 on LEG9, private release and Effector records

- B125 release (42568567 bytes) `4f55bb87e736be82e4d9fb678bd51a523e2dc6a813ff50f6113da5dd47ba4da5`
- AArch64 manifest `a7bc606ba10320776aab8405bd42bd9c9f4944a79febd0f8c255b6d17f5914d3`
- Confirmation ring `871a7b7a3dffa99cbc73458012a70f759f87370cca7c2d458ff5330bb17fcb09`
- Before relay pause `c557aa42f6db4e5f1b4e0dfccec42ef8d57ec7eb8db1791695fa43da436d215b`
- After relay recovery `aaecbf69838bd693eb43c47ef3ba9ccff62081b305b45fc2ae5bfe3e268a2557`

### A126 and B127 USB and Wi-Fi (2026-12-24 UTC)

The paired SD56 builds on edaa5caaa and 98cd58f44 used the same
handset, saved profile, USB priority and UZ channel 8 at the paired
limit. Effector installed and confirmed A126 (fallback B125) then
B127 (fallback A126) over USB. The separate restart grant persisted.
Before installation AAVMF selected each new slot and rejected both
an exhausted trial and a changed payload. These are paired test
builds. They do not establish support for an unpaired radio.

For each session the host paused the USB relay twice with the cable
still attached. Three new log requests completed through Wi-Fi each
time. Restoring the relay returned priority to card 0. Each cycle
used the original boot ID. Times are seconds since boot except the
last column, seconds since the start of each wireless check.

| Slot | Card 2 lease | Default cards 0 → 2 → 0 → 2 → 0 | Wireless log arrivals |
|---|---|---|---|
| A126 | 15.313 | 5.401, 102.556, 191.015, 308.942, 397.887 | 31.8, 56.2, 86.3 / 25.6, 62.5, 87.0 |
| B127 | 85.777 | 4.425, 148.082, 231.731, 444.801, 540.474 | 33.6, 57.4, 81.4 / 30.8, 72.6, 93.8 |

A126's first seven complete minutes had 1,197 successful WCN
completions, 96 without an ACK, no busy, other error or lost WCN
reply. The stack counted 1,161 taken, 73 refused and 71 unanswered.
On B127 the first ten complete minutes had 1,028 successful WCN
completions, 77 without an ACK and again zero in the other three
categories. WLAN returned 1,001 positive and 44 negative results.
Replies for another 27 positive and 33 negative results failed at
the WLAN to stack boundary. The stack counted 1,002 taken, 45
refused and 60 unanswered. These are independent sampling windows
with different endpoints, not a trace of individual packets.

The synchronous WCN data send can wait 500 ms inside a 250 ms stack
turn. NET reviewed the counters and proposed deferred completion
in 6d78e9697. A missing reply cannot justify replaying a frame.
A fresh catalog offer, manual password correction and reconnection
after radio loss remain open.

Private log SHA-256 values (no addresses or credentials)

- 126 release `4cc62edf9373b3cbead7448e25a49eeed398f63df7c2f27c9fb0d83fd3066ee2`
- 126 after.log `174109734d1c03320ca109e6569409887222a6cea540479e0449796008427120`
- 126 ring-092322.log `2b41df255bbf3f70a532288977e433469b01b8011288dcd650654df3caf073c8`
- 126 cycle1-wifi1.log `d807c779ed0de9137cbdcf29774e4ee9f3a64e6e0e4d1eaa0dce40fb9119b920`
- 126 cycle1-wifi2.log `4d7e91a73c46f0976e752ca0100062b17c486d30aa8481aa1686ed462ea42180`
- 126 cycle1-wifi3.log `66f7b8d2a380169f1047e1e35fde6ce5e5d3cf579ca44312879dd3977f0d7a9d`
- 126 cycle1-restored.log `87888b2b611b30bc71a2c384a94b5da90bd2c7c309f0e0fb47917efaf0150cd7`
- 126 cycle2-wifi1.log `35d4adef518abe93180cc7c57852d48257b07ecf218190f807ec87738e271f0f`
- 126 cycle2-wifi2.log `732de9ecad43da2c003b38b46441d12ed13e9e4b049103e8c72b772438160184`
- 126 cycle2-wifi3.log `ffc3a6e9bd1b13e6cdced8e978050415191149d608a2790fe36c60b35cfc8daa`
- 126 cycle2-restored.log `0574bc6c2a24bc7f5f0730da065713ba98ff780e6489d7878bd6242cfefcae35`
- 127 release `6aba79cb27a58771dfe3a66ecbfb05d0c63234e23fef88f73ad2cfe059f0cee2`
- 127 after.log `867a10e7002accad79e973b121fcda614e289e95c815ba7211dff1d4266e31ab`
- 127 ring-094459.log `f0f8e6fdfd7e75df3559a3b60ea258a713111fdf18ecbf532995b78676286bc7`
- 127 cycle1-wifi1.log `a5f1ee9d6c1fc1b65932a813b13d468682dac0e47ff8ea5ed9485171183c4c58`
- 127 cycle1-wifi2.log `004114b98e5c68fd57cb26e6b3e040007346ee4be6487e600c844679d164a7a0`
- 127 cycle1-wifi3.log `2a2449cea0b20571470cc27e4c814ffadf4452f1d0f736d8a8d28adcf1e18a88`
- 127 cycle1-restored.log `7ed97b8095a6a9e41a2a5dba286c302ab06eae992d046e0453c4d26482d6dbf7`
- 127 cycle2-wifi1.log `b74e6bcdfe3136812eb0772ee413f05f03760b7757ae03e7197f96966c220f10`
- 127 cycle2-wifi2.log `d3d7b806089de28fc84145edd55849e7011e5efabb68067c91af6c3980c8482b`
- 127 cycle2-wifi3.log `805e36f2763d20612fc12dd688e95897148d1c47a708855c8071f3a505f34df8`
- 127 cycle2-restored.log `f4864efe369d9cb75dc54a77eb120f0d1f71bce25942b055d977c35d6ee46312`

### A128 deferred data completion (2026-12-24 UTC)

The same paired SD56 handset, saved profile and UZ channel 8 limit ran
ec4628905 (station changes from 5fcc7be55). AAVMF chose A128, fell
back to B127 for an exhausted trial and a modified WCN payload, and
passed the file system check. Effector installed the signed release
through USB. A128 confirmed with B127 retained. The separate reboot
permission persisted.

Times in seconds from boot, same boot ID throughout. Both keys were
confirmed at 14.478. The first 12 data completions lacked an ACK.
The first positive one came at 114.886, DHCP at 114.904. Pausing the
host relay twice with the cable attached switched the default card
0 → 2 → 0 → 2 → 0 at 4.448, 171.039, 330.347, 388.484 and 463.711.
Fresh log arrivals in seconds from each wireless check were
100.3, 123.9, 156.2 and 21.5, 46.9, 73.2.

The first ten complete minute intervals of the private device log
agree in aggregate. The stack took 1,604, refused none and reported
no unanswered calls. WLAN returned 1,604 taken and lost no replies.
One queued frame was dropped (reported at 206.463, precise cause
unresolved). WCN posted 1,603 frames, with 1,418 positive completions,
185 without ACK, no discard, postponement, lost reply or other error.
The stack had 60 unanswered calls on B127 over ten minutes. Wireless
traffic and handover times differed. No individual packet correlation
or improvement in radio delivery follows from this comparison.

20,050 busy replies still cost service calls. A128 did not measure
the interval between them or individual completion times. Track
100005-NET-0136 separately. A wireless log is not a wireless install.
Physical cable removal, recovery after association loss and manual
password correction remain open.

SHA-256 of the signed release and private evidence, in order

- 128 package `da79af42f54c58a491114e5e4e5db7038d51b09450682b1339c0025620ba2054`
- 128 trial.log `45b388418d842cc0585842f056c2bec3e65832ec367742ab907287f5784ead66`
- 128 offline.log `5949eaf8c18d9fcb88583b4ad6f49ad5cdb8aee32dd7567c7bed085f476d33bb`
- 128 host.log `86db5f72552db5069c7b1cb5f233696111c41b048b8491e04d8f153285a39fa2`
- 128 after.log `944062805d0f6a078a954e39cab481412e2423c0c52c122f4af2191c7e68d638`
- 128 ring-101217.log `84aab66acce4c165f3490bfb9ad43b464749bad710b0c2a4b42a9c2723ba5d9c`
- 128 cycle1-wifi1.log `138e8e064b81baf45b57b1a4b8bde6433a551ca8b5ca5551e7d0f5429dc01446`
- 128 cycle1-wifi2.log `60d904e9d6721649e6ee348ba5e3031c0c6ffb79ac8e70979b18e3f1771283bc`
- 128 cycle1-wifi3.log `79d91a931192f93b86054cfc4496c957ae8ad8f25d3546b3449830d124ffa25e`
- 128 cycle1-restored.log `0cb94dfc3b0aa911381cdad4b9791723cfd60bb45dea2098de19b70131356a94`
- 128 cycle2-wifi1.log `81c13b2237a65d283a7990d4143723a15bc3d746c3a6ae076daeaefa8e1f92aa`
- 128 cycle2-wifi2.log `10e70b8c6c80528beb65c44794ac5016f34b04438d636868132afddcf9f8b334`
- 128 cycle2-wifi3.log `725a1b2b021fc598fa938f14ac10ff894852436a3fe12a9e77b5b8d88a8203da`
- 128 cycle2-restored.log `8006b32966acd7e59c78bd457bea4d48bb0d27d383fa03bb74e8e2276b731de2`

### B129 paired timing baseline (2026-12-24 UTC)

On the same SD56 handset, Effector installed 42b0ed653 via USB,
confirmed BOOT1 sequence 362 at 12.041 s, A128 retained. The station
matches 4341e94a9. Its additional diagnostics measure wall time from
a successful post observed by the service to its observation of the
completion. That includes scheduling. The data descriptor always
uses CE4 and TID 0. The firmware chooses the rate. No per-frame rate
is decoded. The service refuses scans while linked. No handover of
the station to another AP was reported.

Three scans missed the saved network. At 48.773 and 60.065 s the
48-byte authentication transmission ended with management status 3
(no ACK), two retries, no early reply. Both keys were confirmed at
71.342 s. The first three data frames had no ACK. DHCP succeeded
at 107.862 s. Of the first twenty data completions, the twelve with
ACK had a median of 25.075 ms (0.581–222.375), the eight without
one 197.876 ms (160.446–246.947). This is a diagnostic sample,
not a measurement of airtime.

With USB still physically attached, pausing its host relay moved
the default to card 2 at 160.908 s. One fresh Effector log arrived,
then no fresh idle heartbeat within 45 s. Default card 0 returned
at 243.011 s. A second pause lasted 95 s, one log request queued at
32.81 s expired. Card 2 was default from 347.448 to 446.594 s.
The relay recovered automatically and a fresh USB log was checked
after each pause. Both wireless trials missed their acceptance
criterion on this boot.

The first eight full minute intervals had 336 taken at both ends
of the stack to WLAN call, no unanswered, refused or lost replies,
three held drops, 333 posts and 333 completions (180 ACK, 153 no
ACK). 141 of 12,152 busy responses landed in the same monotonic
millisecond as the previous busy response for the same pending
post. Those include the immediate retry with an empty queue.
In the complete wireless interval [360, 420) s the radio reported
3,212 busy (28 in the same millisecond), 83 posts, 82 completions
(32 ACK, 50 no ACK), mean 160.293 ms, maximum 347.041 ms.
A post can complete in the next interval.

Private evidence SHA-256

- B129 signed release `0e39939eff96fbaeb07dbc8dc5bd3c5ebde8d9057ad05192d95da161dd261ba0`
- Confirmation log `4ec600602657f38567aa30e5cadd9ba2e451d13a5d3dd32689c0e69f67b22af3`
- First wireless log `ce5d585e63b9ef05ef6e721478253ef73143e7838f03140ceb3efac3f33c4a1a`
- 95 s host trial `2a109ab27527272bc682fe340c80816f2ec32322df7a8980efd90462974b16f5`
- Full 500.142 s log before the next update `3fb7d07fa5fa5df1bfcd11009125bf00e2b9af11199ef1845d34c0c2898ade23`

### A130, USB recovery and late completions (2026-12-24 UTC)

A130 paired da85f1d7d with the NET-0136 change 5c9ec828c.
The driver was unchanged from B129. Same handset, UZ channel 8,
5 dBm cap, one saved profile, no change in antenna or power policy.
USB confirmed A at 11.962 s, BOOT0 sequence 365, fallback B.
These are separate boots. Times below are seconds since their own reset.

1. At 17.971 the WPA2 reply had two completed attempts, status 2
   on the last. Submission at 310 ms, total 470 ms. Peer IDs retired
   and STOP succeeded. CLEAR FLOW timed out after 508 ms without a
   CE1 copy. The peer-delete reply was outstanding and CE2 had work.
2. At 18.458 a second WPA2 submission at 304 ms had a completed
   copy but no matching status within 500 ms. No teardown or reuse.
3. Both keys at 18.321, DHCP at 19.514. The first three data frames
   were acknowledged. Diagnostics used CE4, TID 0, rate chosen by
   firmware. Card 2 became default at 108.580. No scan in the log
   between key installation and failure. During a 95 s USB relay pause,
   requested one log at 26.58 s, fresh log and heartbeat by 42.6 s.
   At 163.854 an ordinary data copy lacked a completion at the 500 ms
   deadline (last HTT type 0x12, two deferred). Final tally 20 no-ACK
   of 181 completed. Card 2 counted 182 taken, zero unanswered, four
   with link down through 180.140. USB became default at 207.845.
   Only 55.274 s of wireless service after the route switch. No full
   wireless minute to compare. A successful log did not imply a stable link.
4. At 19.171 three completed attempts had ended without ACK (last
   submitted at 200 ms, total 298 ms). CLEAR FLOW expired with zero
   CE1 copies after 500 ms. This time the delete reply was already
   consumed and CE2 had work. A delayed delete alone cannot account
   for both stalls. Pending indices do not identify the message.

5. Keys at 19.121, DHCP at 19.427, first three acknowledged. Card 2
   became default at 106.878. No fresh ready heartbeat for a request
   after the initial delay. One held frame dropped at 129.123. At
   130.167 the same 500 ms completion timeout (copy done, HTT 0x12
   last, two deferred) ended the session after 23.289 s of wireless
   routing. Four no-ACK of 43 completed. Card 2 counted 47 taken, none
   unanswered and 17 with link down through 180.041. Card 0 was default
   at 204.129 after the scheduled 95 s pause. A fresh USB log arrived.
   Neither short run isolates the effect of the NET-0136 hold timer.

Private SHA-256, in the same order, followed by the transferred log
and the A130 release. The third and fifth journals include the restored route.

- `40b8b2d14dd7e693636288b3d7b77f4d463c7ed5140ad27467a4e64408ab2a8e`
- `1173b2e071c8b781be4ca65670ea5ec58f61f21d84b6cefc6cd094c7e9874358`
- `862339d24aff6f5615b24b4f8ec9a7eb3eb87aae8c9966c411387009cfd8ead3`
- `b00335712f6d0f62c3137d70585e9f6a939daeb5a8c689f2eb1824211a289fdc`
- `0da26c282c1e7ab92e8401337d7612e0e0b8428a93e188abc15083f6b53c6d47`
- `69aa42aa30aa51635f60961f281bfe832682216a48fab44f39b7f73ca3a142a2`
- `26779f02bbde9c9857d3553a30ad616db49449947e4cc2fc32bf21f6fc75a261`

### B131 checks before installation (2026-12-24 UTC)

Changes cc2a01d47 and paired 63819f9d9 leave data retries, power
and country unchanged. For a confirmed EAPOL no-ACK, the remaining
time must cover at least the previous attempt and 125 ms. The shared
limit stays 500 ms. After STOP, while awaiting the matching HTT pool
release and a delete response, a quiet CE1 allows a checked CE2 read
under that same teardown deadline. The WMI response cannot grant
ownership. A pending CE2 index is no evidence of its contents.

Both trees passed 82 driver tests including withholding a pool release
until after delete, wrong peer, missing release and stuck copy. On the
paired tree the six other suites passed 81 tests. Two packages matched
at 42,573,335 bytes (SHA-256
`a3deb175b5506912d5aaaeb8008a06b011906cb67b7ab454841eb11d4b83af06`).
Nine modified bundles with recomputed ZIP CRC were refused. AAVMF
booted B once, returned to A on unconfirmed B and on a changed
wcn_wifi.elf, then passed the filesystem check.

### B131 and A132 wireless handovers (2026-12-24 UTC)

POCO C40, SD56, paired UZ channel 8. The cable supplied power.
Both signed updates ran over the paired USB network. Each handover
paused only the host relay, checked the default route in a new
Effector ring against that boot, then restarted the relay. A log
transfer and the subsequent readiness check are distinct.

B131 confirmed sequence 368 on BOOT1 at 11.921 s with
fallback A130. Both keys were ready at 16.695 s, DHCP at 17.501 s.
Card 2 was default from 169.927 to 269.160 s. The log requested at
+26.71 s and a fresh heartbeat arrived by +47.9 s. In [180,240) s
207 posts completed with 162 ACK and 45 no ACK. Mean completion
69.795 ms, maximum 282.227 ms. By 300 s there were 315 accepted
frames, 314 posts, one held drop and no unanswered stack calls.
On the second handover card 2 became default at 331.418 s, but
the station stopped at 357.266 s, 25.848 s later. The copy had
returned, four messages were deferred and the 500 ms HTT completion
was missing. The first log request timed out. Card 0 recovered
at 478.819 s on the same boot. Of 369 taken, 367 completed (77
without ACK), one was outstanding and one was lost while held.

Private SHA-256 for the B131 logs

- Confirmation `6da07985f8ba4a8844d13eb5be818fce60b3bbc1f4b731cd21e10d18ffa86a33`
- Wireless `76f426c903a94e70a1cff127cde46e8727f508826f1e4b527e356720fe4a12ab`
- Before the second handover `549fc8f4a8166fa91984aac6cb2c881fcf559ce5ee92c68d1fe392003c27698d`
- USB recovery `9758f0df756be8a338da83e38141c2da67ab12d419f221a20d39c19aed152500`

A132 (a8c5dc364 and 78402c09c, paired f48212d64 and 7de72e0a5)
services pending CE2 control when CE1 is quiet during a TX wait.
Deferred control does not complete a frame. The original deadline
still applies. Both builds passed 84 driver tests. On SD56 six
further host suites passed 82 cases. The signed package was
42,577,663 bytes. Nine changed payloads with corrected ZIP CRC were
refused. AAVMF exercised a trial and both unconfirmed and altered
fallback cases. The filesystem check passed.

A132 confirmed sequence 371 on BOOT0 at 11.758 s, fallback B131.
Both keys were ready at 18.291 s and card 2 got DHCP at 38.675 s.
Card 2 was default during [111.628,208.990) and [267.142,357.378) s.
The first log and readiness check took 42.3 s from the pause.
The second pause returned three logs with readiness by +30.8,
+60.9 and +89.2 s, each an extension of the previous ring.
During [120,180) s, 212 posts completed, 205 ACK and 7 no ACK,
mean 23.893 ms, maximum 220.681 ms. During [300,360) s, which
includes the return to USB, 286 posts completed, 259 ACK and 27
no ACK. No unanswered card 2 calls in either interval. Stack and
driver minute boundaries differ by up to a second in these logs.
These windows do not isolate the effect of CE2 handling.

Private SHA-256 for A132

- Release `f80a71f4ee7cbf61c3b810eb124c1a0e782f59d6873fbc0d81fb136d9d990a22`
- Confirmation `f68fb362ee6346a0d334b8d36645709315a3670b9166ca928c2323f88991c7bc`
- First wireless `afc5f8762b3c78da89c8007fae7edc86ef4d9800941bd69f4e8dc63eeb31c505`
- First return `90c5f67727a7758dbf6063b4b1e4a0980229d140dc4862ebc330347ca898baee`
- Repeated wireless 1 `6be8ce2b3911c71a2dd6ec39eed36a961c5ec9a8b348084a523fab834ec9b4b0`
- Repeated wireless 2 `0b3150a590f8bbafa647de39d7fd0f065ffef8682460fbae320b0937a43e783d`
- Repeated wireless 3 `0ecef8b1dfd46b2b64ee46f15a5387a1b6d57ac83f9fce775de95d6de1ee0f3a`
- Second return `e63d35be0693f235a69feacea51f4bfa2180d6b7acf3bb1e0365e889d64a289a`

A third pause held card 2 as default from 470.781 to 912.702 s.
The first four logs with readiness completed by +34.5, +89.9,
+141.5 and +240.5 s, including 32 s between requests. The fifth
collect_logs operation timed out. During [780,840) s 33 out of
73 completions lacked an ACK and the mean completion time was
112.54 ms. In [840,900) s it was 29 of 110 and 83.80 ms.
TCP socket 1 recorded several waits of 7–10 s. These observations
do not identify which part of the log transfer timed out.

Through 15 reported minute boundaries, totals at the stack, WLAN
and WCN agreed at 2,052 taken, replied taken and posted. There were
1,822 acknowledged and 230 unacknowledged completions with a maximum
of 417.666 ms. No lost IPC replies or station stop appeared. USB
priority returned on this boot. A working control link for short
requests does not establish sustained wireless transfer reliability.

Private SHA-256 for the third pause

- Wireless 1 `1c1b0188d9ae9a55427ee09758c53208dae7b337305931407cf1dedacbcb56ad`
- Wireless 2 `b334fb166880c23a8c30f9bccf276e2c97f58c53105b19a458131e51a989c1ad`
- Wireless 3 `5057bd21cf2d7daf71fb8df5baee69067975976db05e2b31505b6f4ec5753296`
- Wireless 4 `58078753e6839d0a84bf4eb7f2589d770dde08c99950a6556f9b32531ff819e1`
- Recovery `ca09ac74428e02f45626364b57a69a9a6a07574f7327c5b6a1baabf7a3edb9c5`

### Paired B133 latency probes (2026-12-24 UTC)

Station 38d283502, SD56 a559233ca. The measured build reports two
20 ms histograms per nonempty interval, by ACK and other completion.
Bins 0–24 are lower-inclusive, bin 25 covers at least 500 ms. The
timer spans software post to observed completion. An outstanding
post belongs to the interval in which it completes. An incomplete
minute at station failure is marked separately.

After a copied data descriptor misses its 500 ms status, only the
paired path observes the rings for up to a further 500 ms from the
original deadline. A matching late status records its age and result.
A late status, malformed notice or silence all end the session with
the descriptor still owned until reset. This window cannot turn a
late ACK into a successful transmission. An absent copy, EAPOL and
ordinary unpaired operation keep the previous deadline.

The station start requests 100 TU and DTIM 1 in
[wmi_htt.rs](../../wcn_wifi/src/wmi_htt.rs). No explicit station
power-save mode command was found in the MIND WCN path at 38d283502.
The actual firmware default, access point beacon schedule and radio
sleep state are unknown. Linux v6.12 ath10k (ISC) provides a comparison
for a later controlled test. Its
[station setup](https://github.com/torvalds/linux/blob/v6.12/drivers/net/wireless/ath/ath10k/mac.c#L1943-L1976)
selects a mode and the
[TLV generator](https://github.com/torvalds/linux/blob/v6.12/drivers/net/wireless/ath/ath10k/wmi-tlv.c#L2770-L2775)
writes the vdev ID and the mode as two little-endian 32-bit fields.
The [mode enum](https://github.com/torvalds/linux/blob/v6.12/drivers/net/wireless/ath/ath10k/wmi.h#L5823-L5840)
assigns zero to disabled. No change to that mode was sent in B133.

86 driver and 15 station host tests passed on both trees, including
late ACK, late no-ACK, invalid status, missing status, missing copy,
no DMA reuse and histogram boundaries. SD56 passed 68 other host
cases. Two packages matched at 42,578,215 bytes, SHA-256
`bb9eeb4eeabc080fc911e967078012a088b4c399fad7da111c4bd40dd642004d`.
All nine altered bundles with recomputed ZIP CRC were refused.
AAVMF booted the trial and returned to A132 on unconfirmed B133 and
on a changed driver. The filesystem check passed.

### B133 on SD56 and the awake station comparison (2026-12-24 UTC)

The USB trial confirmed slot B at 12.369 s, sequence 374, fallback
A132. The first association ended with management status 3 after
two retries. At 28.629 s the next attempt failed on the key reply,
HTT status 2 after 325 ms. During cleanup CE2 delivered two messages
including the delete reply, but no CE1 copy arrived within 500 ms.
The driver refused to reuse the flow pool. A single standalone
Effector reboot over USB completed at 06:44:21 UTC. The new boot
reported the confirmed B133 manifest.

After a missed survey and two failed authentication attempts, both
keys were installed at 51.613 s and DHCP succeeded at 88.154 s.
A preflight at 64.407 s correctly kept USB up because the wireless
lease was absent. The next pause put card 2 in use at 169.819 s.
One log and a fresh readiness check took 63.1 s from the relay
pause. Card 0 returned at 266.965 s without another boot.

In [180,240) s the driver posted 164 frames, completed 163 and
reported 5,571 busy and zero lost replies. Completion mean 94.427 ms,
maximum 418.752 ms. Of the 135 ACKs, 64 took under 20 ms. The other
28 completions were all no ACK, none under 120 ms. The median ACK
fell in [20,40) ms, the median no ACK in [240,260) ms. The values
do not establish a 100 TU sleep cycle. No data timeout in this
window exercised the late-status branch.

Private SHA-256

- First boot `c72b1875b78f66c9d9280f2b6c7838ec7818ad364627c628d7d91971b1f40183`
- Reboot `e2866cce5fe311d5b12660bfeef9fc7d93eda2704d8eaeefcae9bbca50476b31`
- USB before pause `4260700886fe9985df778588f7682abbd122094732b6e08da5f149a75797af51`
- Wi-Fi `b80a9aaa1ac9ecb1cd30f700ff02aab6f624d2f754044c60b93a819fbf590288`
- USB return `868620b2f43ebec267d3a3b3cbe95ef5813d1b21d51f4aa36f08e5bbb7db6eea`

A134 (8faf16166, pair 40812949e) requests STA power save disabled
for vdev 0 after both measured starts and their power checks, before
peer creation. WMI 0x9001 and TLV 108 follow the Linux v6.12 ath10k
[command group](https://github.com/torvalds/linux/blob/v6.12/drivers/net/wireless/ath/ath10k/wmi-tlv.h#L13-L31),
[command](https://github.com/torvalds/linux/blob/v6.12/drivers/net/wireless/ath/ath10k/wmi-tlv.h#L138)
and [tag](https://github.com/torvalds/linux/blob/v6.12/drivers/net/wireless/ath/ath10k/wmi-tlv.h#L671)
definitions (ISC). See the B133 references above for the fields.
The descriptions next to the two enum constants appear reversed.
The test uses the numeric value selected by the Linux call path.
CE3 completion reports a submitted request only. No change to
transmit power, channel, retry policy, sleep state of the application
processor or unpaired builds. A missing command copy prevents peer
creation and leaves the device failed. Both trees passed 86 driver
and 15 station tests. The paired tree passed 68 other host tests.

### A134 on SD56, two handovers (2026-12-24 UTC)

Signed ZIP SHA-256
`6c363c510060fa414fde9f8145113b81a8a64827a3b97b84510e2d69819d60a0`.
The USB update confirmed A, BOOT0 sequence 377, at 11.958 s,
fallback B133. On the first boot the station stopped during the WPA2 reply. All three
sends completed without an ACK, the last at 451 ms. STOP succeeded.
CLEAR FLOW expired after 504 ms. CE2 gave two messages with no
pending delete reply and CE1 gave none. WCN stopped at 18.530 s.
There was no release to justify reusing the pool.

A standalone Effector reboot over USB brought up confirmed A134,
both keys at 17.951 s and DHCP on card 2 at 18.548 s. The physically
connected USB relay was paused on the host. Card 2 was the default
from 109.603 to 208.898 s, then from 275.004 to 478.427 s. The first
pause lasted 95 s. One log and readiness took 43.9 s from the pause
with the request at +27.06 s. In the second pause three logs and
readiness finished by +57.3, +169.3 and +201.1 s. The same boot
returned to card 0 after each pause. This exercised actual Effector
traffic without unplugging the charging cable or disturbing the AP.

| Uptime on this boot (s) | Posted | ACK | No ACK | Busy | Mean completion (ms) | Max (ms) |
|---|---:|---:|---:|---:|---:|---:|
| [120,180) | 207 | 187 | 20 | 1204 | 36.319 | 250.801 |
| [300,360) | 223 | 173 | 50 | 4191 | 50.584 | 267.111 |
| [360,420) | 218 | 178 | 39 | 4923 | 50.053 | 309.180 |
| [420,480) | 278 | 247 | 32 | 4467 | 36.665 | 304.810 |

The last interval includes the return to USB. A completion can
belong to a post in the previous minute. Of the 187 ACKs in the
first row, 127 took under 20 ms. The 20 no-ACKs took 80–179.999 ms.
The one-minute mean was lower than B133's. The boots had different
loss rates and different traffic. The effect of the power-save
command alone is unknown.

The first 12 complete minutes included 1,214 accepted by the stack
and 1,214 answered taken by WLAN. Five held drops account for the
difference from 1,209 WCN posts, all completed. Of 1,029 ACKs, 697
took under 20 ms. None of the 180 no-ACKs took less than 60 ms.
The median no-ACK fell in [120,140) ms. There were 16,717 busy
replies and no missing IPC replies or further station stop. A
successful short log does not bound the time of a larger transfer.

Private SHA-256

- First boot `f0d1dbc81a6fef1fbc0896980b3290cf23b7de22385cece6b6c8cc727a1ce500`
- Reboot `bb8676237155bb7faaf7217f2e4dd3e3bb10018b557802dd6fa963fcd5043179`
- First wireless log `c4429645559c98ca9715aa3b783070b46f7011bf6b7582b8ca8033657b8d186f`
- First USB return `71ecd7a7846b53195f93813cbbdbdbca8e3959d96aa7e684ea3ab7367a3561bc`
- Second pause, first log `9d940e80165ceb9a12e421b544bd729cd852291fb3f420dd7efb7e56de16738f`
- Second log `7f4cd578bd2ec07bfa271e7dc724dab283c67177b6761bcf6e5cdab4f8cf274b`
- Third log `41328d08a5402a3c4fb563597a9c2fda09d00ea2dfaa3d4a5b30b4f87ac09147`
- Second USB return `7bedd7fb2f3a117aa35a0af199e74b16bf58e9343dfda0f5be73017a98fd03bd`
- Final 779.415 s log `c46533a272c45a4205c2c51c859208b1e7aa39ff946d022f2ac346f3953b5dac`

### B135 on SD56, one wait after M2 loss (2026-12-24 UTC)

Station 1a2b750c8, paired tree 75d60a9ea. During initial association,
a completed M2 send without a MAC ACK need not mean the AP failed
to receive M2. The measured radio now allows one wait within the
original 10 s join deadline. Only an incoming frame can advance
the exchange. The normal supplicant checks the next message, and
both key confirmations and a successful final reply are still
required. No new autonomous retry, no reuse of unresolved DMA and
no change to data sends, rekeys or the power limit. A second loss,
missing completion or failed final reply still ends the attempt.
An absent flow release on teardown remains a separate failure.

LEG9 passed 88 driver tests including both new station cases and
15 station service tests on each tree. The paired tree also passed
68 related tests. The 42,582,679 byte bundle was reproduced twice.
All nine changed-file bundles with recomputed ZIP checksums were
rejected. AAVMF booted trial B, returned to A134 after no confirmation
and rejected a changed driver before returning to A134. The filesystem
check passed. Package SHA-256
`7a5655332dcc33368add1c6c417aba3a7a4808bc4b6b90e860ea36ab5a7e0172`.

Effector updated the handset over USB. The new boot confirmed B135
on disk at 11.870 s, BOOT1 sequence 380, fallback A134. The first
association failed at 27.059 s (status 3, two retries). On the same
boot, the station retried and confirmed both keys at 38.121 s.
DHCP on card 2 succeeded at 68.346 s. No M2 wait marker was
observed, so this run does not establish recovery from that fault.

USB was physically connected throughout. The host relay paused
for 95 s. The default changed to card 2 at 110.522 s. The request
at +26.68 s yielded a new log over Wi-Fi and readiness by +42.6 s.
Card 0 returned at 209.830 s. A further USB receipt checked the same
boot ID. Each longer log had the previous log as an exact prefix.

During [120,180) s the radio completed 189 of 189 posts, 177 ACK,
12 no ACK, 1,047 busy and no missing replies. Mean 30.879 ms,
maximum 417.933 ms. The stack and radio sample at different times.
Through the fourth complete minute all three layers agreed on 389
taken, answered taken, posted and completed. Of those, 359 had an ACK
and 30 did not. No held drop was logged. This tests Effector log
collection across a change in default route. Physical AP loss and
rejoin and a fresh signed catalog over Wi-Fi remain open.

Private SHA-256

- Trial confirmation `524d1e28507e52cd95dd6405fb1dfa8d395c313ca5c75b7a215c41c99673cd46`
- USB before pause `5ad4e7cd8cdd014479a55fab30f61bbd05c4c7a769184dd0d88b57b4a49af9e4`
- Wireless `30844a0c142dddcd97201eb8f8254dde186d36a2474532b1320e6144d6ab637c`
- USB return `eac6695d8735fb4b9bf31cf99e7c1cf59d957604a259f87e917c7d3aea8b317b`
- Later USB receipt `2fa3465dd690ad40bb79d8183688a70debb7d6534f5e10c622ea7df16f8adc3c`

### A136 on SD56, two relay pauses (2026-12-25 UTC)

The signed A136 update used USB. BOOT0 sequence 383 confirmed A
with B135 retained. The owner-selected UZ profile on channel 8 was
applied at 15.941 s, both keys confirmed at 17.631 s, first automatic
join at 17.661 s and DHCP on card 2 at 28.369 s. No credential was
edited. On the same boot, stop the host relay only, request three
complete rings, resume it and collect twice. Repeat after several
minutes with USB as default. Each log had the preceding bytes as an
exact prefix and was checked against its server receipt.

| Uptime on this boot (s) | Observation |
|---|---|
| 77.424 to 186.722 | Card 2 default. Three logs of 36761, 39584 and 41883 bytes in 15.559, 33.725 and 10.833 s. |
| 187.391 | Idle TLS renewed for card 0. Two log requests saw 84216 and 87161 bytes read by the relay. |
| 531.180 to 625.490 | Card 2 default. A heartbeat already in flight failed at 540.520. A new pinned connection appeared at 540.934. Three logs of 54134, 55204 and 57729 bytes in 15.128, 19.999 and 10.900 s. |
| 626.003 | Idle TLS renewed for card 0. Relay reads increased by 103106 and 94782 bytes during requests for 59251 and 61380 bytes. |

The transfer times include server polling and host retrieval. In the
first 11 complete minutes the stack recorded 880 frames taken on
card 2. WLAN replied taken 880 times. WCN posted and completed 880
frames with 792 ACK and 88 no ACK. The aggregate completion time was
30,906,935 microseconds with a peak of 251,809 microseconds. There
were 10,950 busy replies, 195 in the same millisecond, and no lost
replies or held drops. These are radio completions, not a measure of
application loss. One series of nine no-ACKs took 1,463 ms to the
next ACK. This build does not exercise physical USB removal, loss of
the access point, profile correction by touch or a new catalog.

The final cumulative ring on LEG9 had 61,380 bytes, SHA-256
`790421fffdc3eb8739bf9be01ee4523b3dfaf9088129cc509bcf8f9b89039f5d`.
The release SHA-256 was
`42d3803b4847d2fead85726e7434b94d9219922a49b1f04eab6b7b109b755d0d`.
The earlier [B119 update](#b119-confirmed-over-wi-fi-2026-12-22-utc)
is the separate wireless installation result.

### A136 third relay pause after standby (2026-12-25 UTC)

SD56, same A136 boot. The cable supplied power throughout. A third
pause of the host relay moved the default from USB to card 2 at
1744.436 s, 1118.946 s after card 0 last became default. A pending
heartbeat failed at 1754.090 s. TLS reconnected with the pin at
1754.437 s. All three new rings matched their server receipts and
extended the preceding ring. The middle operation logged a transport
error on the acknowledgement, followed by an accepted result for
the same operation.

| Route | Ring bytes | Elapsed, including polling and retrieval (s) |
|---|---:|---:|
| Wi-Fi | 79736 | 15.676 |
| Wi-Fi | 81027 | 37.808 |
| Wi-Fi | 85205 | 19.785 |
| USB | 88590 | 6.981 |
| USB | 89313 | 10.914 |

The default returned to card 0 at 1866.751 s. The agent renewed idle
TLS at 1869.151 s and verified the pin at 1869.367 s. Relay reads rose
by 132630 and 138028 bytes during the two requests. Final cumulative
ring SHA-256 on LEG9
`b7f7204709e4bdf03dc9288f51e703c66e2b91381ba61ec3691c36ef756c1b40`.

In minutes 29 and 30 (1740 to 1860 s), netstack counted 573 frames
taken by card 2, WLAN replied taken 573 times, WCN posted 573 and
completed 515 ACK and 58 no ACK. No held drops or lost replies.
The 8827 busy replies included 144 in the same millisecond. 367 of
515 ACKs took under 20 ms, all 58 no-ACKs took at least 80 ms.
The maximum for one completion was 228840 us. TCP reported 8009 ms
without an acknowledgement ending at 1802.957 s. A minute histogram
and the first burst of a session cannot attribute that gap.

The next paired diagnostic records the number of recovered no-ACK
runs per minute and the longest by elapsed time. Its bounds are the
first observed post and the completion of the next ACK, in monotonic
microseconds. PENDING sums post-to-completion times in that run,
including the ACK. Neither value measures airtime. Charge a recovered
run to its final minute. OPEN RUN covers only completed losses still
awaiting an ACK. Discard, postpone and link replacement break a run.
No traffic identifiers or frame contents are collected.

### B137 on SD56, delays during log collection (2026-12-25 UTC)

B137 on the enrolled POCO C40, source 73196261f, same SD56
kernel as A136. Rebuilt twice with identical bytes, signed with
the test key. Package size 42,588,631, SHA-256
`b26a3e0610b2609f0977fe86f0bb31d340782455007c9967d1c569c802705ac2`.
The paired build passed 179 Effector, 127 radio and WLAN and 88
WCN library tests. Nine changed files in separate archives were
refused. AAVMF selected trial B137 and returned to A136 after
nonconfirmation or tampering. fsck passed. These fallback checks
used emulation only.

Effector over USB updated the running phone once. BOOT1 sequence
386 confirmed B137 with fallback A136, manifest 707bbc9173066085.
With the saved UZ channel 8 profile, peer and keys were confirmed
at 17.181 s and card 2 had DHCP at 17.497 s. Three times the
LEG9 relay stopped and restarted while the physical cable supplied
power. Each time collect one starting ring on USB, three on Wi-Fi
with the relay absent, two after USB returns. The 18 rings grew
successively on the same boot. The server accepted all nine
wireless results. Request durations below include operator polling.

| Pause | Wi-Fi requests (s) | USB requests after return (s) | Relay read deltas (bytes) | Card 0 default to agent pin check (s) |
|---|---|---|---|---:|
| 1 | 15.182, 15.710, 10.774 | 15.442, 6.493 | 88650, 81286 | 0.295 |
| 2 | 15.619, 6.696, 19.619 | 10.989, 6.466 | 98145, 88809 | 1.388 |
| 3 | 16.164, 109.188, 15.655 | 6.205, 11.347 | 112406, 125336 | 0.581 |

On pauses 1 and 3 a heartbeat in progress failed once. The agent
verified the pin over Wi-Fi 13.244 and 10.921 s after card 2
became default. On pause 2 the idle TLS connection was renewed
and the pin verified after 1.117 s. The relay pause does not test
a physical unplug, loss of the access point, rejoin or touch input.

Over the first ten complete minutes, card 2 and WLAN agreed on
1,613 accepted frames. WLAN reported three held drops. The log
does not distinguish the queue's drop reasons. WCN posted and
completed 1,610 (1,444 ACK, 166 no ACK, no lost replies, discard
or postpone). 1,017 ACKs were under 20 ms. All 166 no-ACK
completions took at least 80 ms. The maximum individual delay
was 392,987 us. Of 24,267 busy replies 360 repeated within the
same millisecond. The completion stream contained 116 recovered
runs. The third pause included 97 no-ACKs in 479 completions in
minutes 7 and 8 combined, against 48 in 851 for minutes 0 to 6.

| Longest run of minute | First post to next ACK (s) | Sum of pending time including that ACK (s) | No ACK count |
|---|---|---:|---:|
| 1 | 106.310300–112.328101 | 0.352685 | 2 |
| 7 | 468.729377–474.761146 | 1.768516 | 6 |
| 8 | 513.876831–521.046109 | 0.865498 | 3 |

During the 63,649-byte collection, TCP reported 8,007 ms without
an ACK ending at 521.166 s. Overlapping that interval was a 7.169 s
run with 0.865 s pending. Most elapsed time between those posts
and the final ACK was outside their pending times. This does not
locate the missing time in TCP, the server or the AP, nor identify
a particular radio frame with a socket. The agent reported
`POST /api/commands/ack: Transport` at 471.887, 499.202 and
530.163 s. It recorded acceptance at 555.292 s. The symptom is
consistent with a stalled transfer and retry. The error does not
distinguish the send deadline, TLS failure or response timeout.
Keep the original absolute operation limit and never replay an
unresolved frame. No change of transmit power or retry policy.

Cumulative 626.308 s ring on LEG9, SHA-256
`131908ae3037a17f0add614b66764b1891a5119eeeb7a8efc19c5a6cd17666db`.

### A138 on SD56, timed TCP repeats and WCN completions (2026-12-25 UTC)

The signed trial on the enrolled handset used 34fc4ddac, with
8b69b6e2c for Effector and 484c555b2 for WCN. It pairs 422977b25,
122ee97fb with 5c74a8dc0, and NET-0140 (788fd6f65, retaining the
SD56 card retry table type and resolver layout). Only init, Effector,
WCN and netstack changed in the volume apart from the signed
manifest. Two packages matched byte for byte, 42,592,439 bytes,
SHA-256 `a21c197ced6db456d658a2eb835be3079850a47cf6afe1af60664bdc03787e72`.
On that branch 316 host cases and 88 WCN library tests passed. All
nine modified applications were rejected even with new ZIP CRCs.
AAVMF started A138 and returned to B137 on an unconfirmed or modified
trial. The FAT check passed. Those two rollbacks were virtual.

The handset updated over the USB relay. BOOT0 sequence 389 confirmed
slot A, fallback B137, at 12.137 s. WCN confirmed both keys at
17.131 s, DHCP on card 2 at 28.048 s. Same saved UZ channel 8
profile and power policy as B137. Three times on this boot, stop
only the PC relay after a baseline collection, fetch three new rings
with the relay absent, restart it, then fetch two more. The cumulative
rings extended one another. Each Wi-Fi operation had exactly one
logged result acceptance at the recorded size. Times include polling.

| Cycle | Wi-Fi requests (s) | Restored USB requests (s) | Restored relay reads (bytes) | Card 2 / card 0 default to pin check (s) |
|---|---|---|---|---|
| 1 | 24.339, 29.157, 29.284 | 15.370, 7.016 | 93627, 81164 | 9.604 / 1.001 |
| 2 | 7.404, 15.541, 11.117 | 6.575, 11.372 | 94082, 102406 | 11.237 / 1.182 |
| 3 | 19.848, 19.664, 19.859 | 11.115, 10.652 | 129168, 120643 | 1.162 / 0.505 |

Across the first nine complete minute reports card 2 and WLAN each
counted 1,403 taken. WCN posted and completed 1,403. No unanswered
calls, held drops, discarded frames or postponements were reported.
Of 15,999 busy replies 327 repeated in the same millisecond. There
were 207 TCP repeats on card 2 with a summed 155,923 ms between
sends. These intervals span several requests and include other flows.
They cannot be treated as a single transfer time.

| Ethernet bytes at wlanfm | ACK | No ACK | No ACK fraction |
|---|---:|---:|---:|
| up to 128 | 302 | 21 | 6.50% |
| 129 to 512 | 174 | 26 | 13.00% |
| 513 to 1200 | 166 | 33 | 16.58% |
| over 1200 | 618 | 63 | 9.25% |

No ACKs occurred in all four length classes. The 143/1,403 rate
(10.19%) does not grow monotonically with length. Traffic mix and
the short observation limit inference about changing the MTU.

- The first 37,630-byte ring was ready at 87.007 s. Effector reported
  Send TlsTimeout at 92.380 s, then an ACK POST failure. TCP at
  92.824 s had 8,192 bytes queued and no ACK for 5,004 ms, with
  ten repeated segments and no refusal. The next pinned connection
  at 95.123 s yielded acceptance at 103.489 s. Five receive deadline
  errors were on telemetry or heartbeat. The earlier B137 generic
  failures have no corresponding phase evidence.
- WCN recorded five lost frames spanning a minute boundary, with
  first posts at 119.080540, 120.080958, 122.081488 and 126.084170 s.
  The sample at 124.884 s reported TCP repeats at 120.081 and
  122.081 s, each within 0.5 ms of a post. The intervals between
  posts were 1.000418, 2.000530 and 4.002682 s. The run ended at
  129.118240 s with 0.988485 s pending.
- After acceptance of the last wireless result at 509.740 s and
  before the default returned to USB at 524.803 s, TCP reported
  repeats at 513.482 and 517.482 s. The longest WCN run in minute
  eight crossed 513.481642 to 517.483114 s. One lost post, then an
  ACK, together pending 98,905 us. Of 4.001472 s, 3.902567 s
  elapsed outside the pending descriptors. The timing is consistent
  with TCP back-off. It does not identify a socket by frame or
  account for the earlier upload.

Source on LEG9 is the 564.852 s cumulative ring, SHA-256
`9634261f84986560124563ced056807d6ea023c3dbd82b5b82adb6842d336088`.
No physical unplug, AP disappearance, rejoin or remote update over
Wi-Fi was exercised in these cycles. No retry or timeout changed.

### B139 on SD56, the next result after a loss (2026-12-25 UTC)

The signed pair d57987463 applies the station counters from fee7df250.
Against A138 only init and wcn_wifi changed besides the signed manifest.
Two 42,592,367-byte packages matched, SHA-256
`b42cd342978cdf0bbd9287192cf94a1955e3c7c1b3fee23ce612c8d407c82e61`.
On SD56 88 WCN library and 318 host cases passed, as did nine negative
checks with new ZIP CRCs. AAVMF confirmed the first trial and picked
A138 for the unconfirmed and corrupt trials. The device updated on USB
and confirmed BOOT1 sequence 392, B with fallback A. Both keys were
confirmed on UZ channel 8 at 27.449 s and DHCP on card 2 at 28.440 s.
The [separate release store](poco-c40-retention.md) could not pin 139.

Same method as A138. Keep power on USB, collect a baseline, pause only
the host relay, collect three fresh rings with card 2 as default, then
restart the relay and collect twice over USB. Repeat three times on the
same boot. Every file extended the preceding bytes. Each Wi-Fi operation
had one acceptance of its saved length, with a fresh ID for each operation.
All timings below are host request durations including server polling.

| Cycle | Wi-Fi 1, 2, 3 (s) | Restored USB 1, 2 (s) |
|---|---|---|
| 1 | 20.215, 24.600, 15.711 | 11.085, 15.769 |
| 2 | 10.963, 15.560, 15.406 | 6.851, 6.607 |
| 3 | 28.995, 15.625, 20.452 | 16.142, 6.480 |

The last ring through 577.548 s is 80,088 bytes, SHA-256
`17d7e36c5c8a915a03f272b895d88702f6e3b2577b1503c8c4d08e7c162ff3dd`.
Sum W8 MINUTE, TIMING, RECOVERIES, AFTER LOSS and BINS 20 MS for
minutes 0 to 8. Minute 6 was idle and absent both at the driver and
card 2 (Minutes::take omits an empty interval). In aggregate 1,444
frames were taken, posted and completed, 1,262 with ACK and 182
without (12.60%). No discarded, postponed or unanswered frame was
reported. Card 2 recorded 253 TCP repeats. There were six receive
deadlines and one TLS send timeout. In cycle 3 the 69,722-byte
snapshot failed on ACK POST at 444.878 s. TCP reported 8,192 bytes
queued with 5,003 ms of silence and six repeats at the 445.788 s
check. A pinned connection at 446.880 s preceded acceptance at
454.549 s. The rings do not show that every request was error free.

| Time between accepted posts | Next ACK | Next no ACK | Fraction without ACK |
|---|---:|---:|---:|
| Under 50 ms | 0 | 0 | Unobserved |
| 50 to under 500 ms | 66 | 62 | 48.44% |
| 500 through 1500 ms | 20 | 14 | 41.18% |
| Over 1500 ms | 12 | 8 | 40.00% |

The counts cover all 182 losses, 98 recovered runs and 84 losses
followed by another loss. No run remained open. Intervals vary,
including 34/45 further losses in minute 2 and 0/11 in minute 4 for
the second bucket. Four posts at 339.421067, 340.422298, 342.424019
and 346.426745 s lacked an ACK before recovery at 349.466126 s.

All 182 no-ACK completions fell in 20 ms bins 4 through 14
(80 to under 300 ms). Only one data descriptor can be outstanding.
The time between posts includes that wait, so even an immediate post
after completion cannot populate the first bucket here. Each successor
is another accepted Ethernet frame. Neither its payload nor the
delivery of a hypothetical repeat can be inferred. The driver waits
for both the CE4 copy and the matching HTT report and clears the
payload at retirement. Sending another Ethernet frame on status 2
would lack evidence that the AP discarded the first copy. Keep power,
radio retries and TCP settings unchanged for these measurements.

### B139 after an hour on USB (2026-12-25 UTC)

Fourth pause on the same boot, using the method above. With USB
preferred, WLAN still counted three received frames in the minute
ending at 3555.327 s. The 125,001-byte USB baseline at 3658.288 s
preceded three Wi-Fi results (130,656, 134,502 and 138,311 bytes).
All three extended the earlier log and each operation had one matching
acceptance. Eight USB follow-ups and twelve Wi-Fi results now passed
across the four pauses. The phone remained on external power throughout.

| Measurement on pause 4 | Seconds |
|---|---:|
| Wi-Fi request durations with server polling | 16.537, 24.790, 25.930 |
| Pause to first returned log and readiness | 65.9 |
| Card 2 default at 3667.579 to first logged pinned connection | 20.709 |
| Card 0 default at 3813.874 to first logged pinned connection | 0.334 |
| Restored USB requests | 15.846, 6.877 |

Two receive deadlines on heartbeat requests at 3676.901 and 3698.955 s
preceded the first result. In W8 minutes 61 through 63, 691 ACKs and
65 no-ACK completions covered 756 new posts. Across all four pauses,
1,953 ACKs and 247 no-ACK completions covered 2,200 posts. Of those
247, 114 preceded another missing ACK and 133 preceded an ACK.
A missing radio ACK does not establish that the peer missed the frame.
The default route changed, the AP stayed present. This does not test
reassociation after losing the AP or installing a release over Wi-Fi.

Private Effector ring through 3855.339 s, 143,939 bytes, SHA-256
`87c49d30ccd0048185e08873046c871e35a5029cd3ecdc253cf0f20d3420a2d0`.

### B141 and A142 on SD56, paired TLS handovers (2026-12-25 UTC)

On the same enrolled POCO with USB power throughout, stop only the host
relay. Check a new server heartbeat, the same boot ID and the default
route in each fresh ring. Request three rings, restore the relay and
request two more. The last ring must contain exactly one accepted
completion for each Wi-Fi operation with its own byte count. Keep the
rings private. See the redacted [observer](../../tools/jr510_uboot/README.md#preserve-the-poco-link-transitions-across-log-rollover-100005-mob-0065).

B141 (8ab829443) included the retention readback experiment. A142
(709ef2324, fast-test c8c84be01) paired NET-0142 from 81f4bfd78 with
SD56. Only init, TLS, webcheck, the updater and signed metadata changed.
The normal updater replaced the readback variant. The station, TCP,
Effector, radio provisioning and loader stayed fixed. This comparison
does not include the newer TLS boot sessions or root cache.

LEG9 built TLS and webcheck for both targets, init and the normal
updater for AArch64. The paired branch checked 40 generated interfaces,
464 host cases in 31 suites, 88 WCN library cases and the separate
3 GiB store case. Two bundles matched byte for byte. Twelve modified
payloads with recomputed ZIP CRCs were refused. AAVMF booted the trial,
returned to B141 when it was left unconfirmed and refused a modified
tls.elf before falling back. The disposable volume passed fsck.

Effector installed A142 over USB. BOOT0 sequence 401 confirmed A with
B as fallback at 11.989 s. Both keys were confirmed at 17.061 s,
DHCP on card 2 at 17.551 s on the paired UZ channel 8 profile. The
store reported CORRUPT=5 and DAMAGED=9 at mount, then kept 142 and 141
at 36.874 s. The records' original cause remains unresolved.

| Slot and pause | First result and readiness after pause (s) | Three Wi-Fi requests (s) | Two USB requests after return (s) |
|---|---:|---|---|
| B141 1 | 40.3 | 33.325, 11.428, 24.939 | 6.628, 6.662 |
| A142 1 | 23.5 | 12.795, 11.244, 11.678 | 15.816, 6.575 |
| A142 2 | 21.5 | 11.001, 11.185, 11.271 | 6.393, 10.970 |
| A142 3 | 34.2 | 24.356, 21.089, 16.198 | 6.763, 11.912 |

The server accepted all three B141 and all nine A142 wireless results
once. B141 recorded two heartbeat receive deadlines and one send TLS
timeout on commands/ack at 253.576 s. A142 recorded one heartbeat
receive deadline at 392.726 s. No send timeout or TLS ten-second
close was logged on A142. Radio conditions and response lengths differed.
These runs do not isolate the effect of the TLS change.

B141 reported 61 completions without ACK out of 445 and 78 repeated
TCP segments on card 2. A142 minutes 0 through 7 reported 1,166 ACKs
and 79 missing ACKs for 1,245 posts. Of those 79, 19 preceded another
missing ACK and 60 preceded an ACK. The stack reported 138 repeated
TCP segments. No WLAN unanswered calls, discarded frames or lost
replies were counted. The AP stayed present. Recovery from AP loss
and installing a signed release over Wi-Fi remain separate tests.

SHA-256 of the signed A142 bundle and private final rings (in order):

- 42,591,239 bytes, `054597fef836b1d1abfa0e8dbefe204ebf44c4c135639185808cca78c8d73f65`
- B141 at 306.009 s, 55,191 bytes, `1e23edb4641f956736571715255cb9d6e9f283ba84f8c25f956b56064c954a43`
- A142 at 509.824 s, 71,984 bytes, `f3b9f2c46422b265cc2e6d244dfecc02346e3e43839906cbda3ca3ebd5d4dcd7`

### USB and wireless handover on A146

On 2026-12-29, paired POCO SD56 A146 (0bf8fb3dd), the first USB
Ethernet route appeared at 2.516 s. WCN confirmed both keys at 16.641 s.
DHCP on card 2 followed at 17.601 s. Stopping the PC relay with VBUS
present dropped card 0 at 155.336 s. Card 2 became default at 156.145 s.
One receive hit its deadline at 165.841 s. The agent reconnected at
166.057 s. Three independent requests returned 40063, 43384 and 44161
bytes over card 2. After the relay resumed, USB link returned at
228.609 s, default card 0 at 229.411 s, idle TLS renewal at 230.222 s
and connection at 230.418 s. The same boot returned a 47364 byte ring
over USB. SHA-256 of the final private ring on LEG9
`c760d02ecc3c35a42f9f7f75482352920a00fe71d618c648250846165d20eb18`.
The AP remained available throughout. This run did not use the loss
detector below. A request in flight can still reach its deadline.

A silent AP sends no disconnect frame. The candidate in
`wcn_wifi/src/station/receive.rs` counts completed data frames without
an ACK. The bench threshold is eight over at least eight seconds with
no adjacent gap over thirty seconds. It is a heuristic, not a measured
distinction between interference and a missing AP. Success, unknown
completion, fresh protected receive or a long gap breaks the sequence.
An idle link without traffic does not qualify. Only outside an HTT
batch, after pending receives and on a linked peer without pending key
installation, allow the existing teardown to reclaim validated buffers.
A failed cleanup must leave the transport unavailable. No extra probes,
management retries or channel permissions are introduced.

## Missing radio input after A146, 2026-12-29

On the paired BOE frost with the replacement 16 GB card, A146
started wcn_wifi with 15 platform nodes. Both B147 starts (trial
and normal) and A148 each had **8** nodes. The seven WCN resources
were absent before the driver could start. After the B147 cable
relay was stopped at 10:28:29 Tashkent, no fresh heartbeat arrived
within 65 s. The relay returned at 10:29:40 and a USB ring arrived at
10:30:00 on the same boot. Do not repeat the cut on an unconnected
radio. This failure happened before any AP association or no-ACK
handling. The normal reboot retained versions 147 and 146. Private
rings, SHA-256:

- B147 trial: `8a920e61714920bea9165ec02b029d439bffd148da1ae7f8d1a64b2a2f36f6d6`
- B147 USB restored: `0c782f5c57be991b103fa216667169bd94bb3ceae17062634ee2f02c9c1dfb75`
- B147 normal boot: `d7462a9ee9e5d14ecd56252beeff65575270783f079bb604f51cc0a5c18aee30`
- A148 trial: `c908a422c6ecc0bcc3bb12af902e48502d6de8a88cc8f0ee3205a2253492fb7a`

The A148 observer (paired 2fc7aeb51) checked the three firmware files
under data/firmware/qcom/jr510 using the byte lengths and SHA-256
values in touch_files.py. No private binding was read. At 43.884 s
modem.pil matched. At 45.231 s wlanmdsp.mbn and at 45.276 s bdwlan.bin
had the right lengths but different digests. Both on-host source copies
matched the reference. The SD loader's radio_file check in sd_radio.h
requires a full read and the correct digest before modem startup. A
refusal there allows ordinary boot without the WCN resources. The first
refusal in the loader is not directly logged in this MIND ring.

Both FAT16 copies agreed on A148 and the fallback and kept releases
passed readback. They cover different bytes from the firmware. The
ring cannot distinguish persistent sector damage from a transient
controller or read path fault. The elapsed interval includes update
writes and remounts. Do not assume the station driver caused the loss.

### Inspect without changing the medium

Use an unmounted dedicated card or whole-disk capture and the verified
owner's directory outside Git. On LEG9 from tools/jr510_uboot:

```sh
python3 -B -m unittest test_check_radio_card test_sd_radio test_sd_session
python3 -B check_radio_card.py "$CARD" "$RADIO_ORIGINALS"
```

The reader validates the MBR, fixed paired FAT16 geometry, both FATs,
the directory chain and the three expected file lengths. It follows
short FAT names only, requires the reference digests, rejects chain
overlap among the traversed paths and prints only relative sector
numbers and absolute LBAs for differences. It does not check unrelated
chains or obtain a synchronized copy of a mounted filesystem. Use a
separate complete filesystem check before any repair. Exit 0 means
the compared payloads matched. Exit 1 also covers a refused comparison,
which prints a reason. Repeat on a new read after removing power.

At 8fc0469c2 all 16 host cases passed. A separate in-memory exercise
read the three local files through 6167 interleaved clusters using
the paired geometry and detected one flipped byte in each of the last
two files at the expected physical offsets. No phone sectors were
read on the PC in this exercise.

### Station timeout coverage

At c6586df5c the station model counts retired data descriptors only,
requires at least eight consecutive missing ACKs over at least eight
seconds, and starts again after a gap over 30 seconds. Fresh protected
data or a non-loss completion clears the count. Idle time alone does
not withdraw a link. The clean teardown case checks new management
descriptor numbers on rejoin and ignores an old completion. A teardown
failure must not falsely advertise a usable radio. On LEG9 92 driver
cases and 23 station, 27 fullmac, 9 boot ABI and 24 Python cases
passed. Radio removal and rejoin on the physical AP still need a run.

### A148 after the reader repair, 2026-12-29

On the paired BOE frost and the 16 GB replacement card, the LEG9
reader comparison in MOB-0079 at a5ae51184 found 514 differing file
sectors. Restoring just the two static files, without changing the
loader, settings, slot A148 or slot B147, restored the missing WCN
handoff on the next cold boot. The observations below are from the
paired 2fc7aeb51 build. No update was staged during the test.

- The boot log showed 15 platform nodes, the verified A148 manifest
  d5342a08a06741c8, both BOOT FATs clean and equal, and the earlier LOG
  dirty flag. VFS checked LOG and accepted it for writing. The store
  kept 148 and 147 and still reported 5 corrupt records and 9 damaged
  sectors. The shell started wm at 10.029 s.
- USB networking was initially down. At 17.271 s WCN confirmed the peer
  and both keys. At 17.482 s DHCP selected card 2. The agent reported
  pinned TLS at 31.408 s. Card 0 first became the default at 640.987 s.
  Thus the agent reached the server before USB networking came up.
- At 15:24:14 Tashkent LEG9 stopped only the paired relay. VBUS was
  still present. USB link fell at 694.975 s, card 2 became default
  at 695.193 s and the agent reported pinned TLS again at 695.399 s.
  With the relay stopped, three independent Effector log requests
  returned the following results.

| Tashkent | Ring bytes | Request to return, s |
| --- | ---: | ---: |
| 15:24:47 | 66,930 | 16.1 |
| 15:25:13 | 68,146 | 17.2 |
| 15:25:34 | 69,116 | 11.6 |

After restarting the relay, link rose at 777.999 s. USB took priority
at 778.534 s. Pinned TLS followed at 779.885 s. At 15:25:58 another
request returned 72,547 bytes over USB. All six private logs share one
boot ID and each extends the previous one. The final ring SHA-256 was
`f11abd9024ddb11ec736e69af957be36b4f7952513e3e4f07b48c21e343fa227`.

At 440.816 s WCN reported 43 missing acknowledgements among the first
1,024 data completions. There was no logged station teardown during
the handovers. That sample is not an application loss rate. The AP
stayed available. Neither AP rejoin nor a wireless update follows from
this test. The original cause of the on-card changes remains open.

### A148 after physical USB removal, 2026-12-29

The maintainer unplugged the cable on the same A148 boot as the
preceding relay test. LEG9 checked that the paired USB device was
absent before and after each operation. The phone's ring gave these
times relative to boot.

| Event | Uptime in seconds | Seconds since USB link fell |
| --- | ---: | ---: |
| USB network link down | 4036.648 | 0 |
| Card 2 became the default route | 4037.270 | 0.622 |
| Agent renewed idle TLS on card 2 | 4037.627 | 0.979 |
| Pinned connection to Effector reported | 4037.847 | 1.199 |

At 16:20:57 and 16:21:23 Tashkent, fresh Effector log operations
returned 126,514 and 128,273 bytes in 17.8 and 16.8 seconds respectively.
Both passed artifact length, digest, boot ID and wireless route checks.
The first ring extends the 72,547-byte USB ring, and the second extends
the first. It records server acceptance of the first result. At 16:22:30
a separate health check completed with exit code 0 in 6.2 seconds on
the same boot. No journal failure was reported.

At uptime 4050.284 s TCP socket 1 reported 5,005 ms without an ACK.
The recovery line at 4053.287 s measured the full interval as 8,008 ms
and listed three retransmissions at 4046.813, 4048.813 and 4052.815 s.
WCN separately logged three missing acknowledgements and a recovery
interval from 4045.811427 to 4052.816107 s. The timing is consistent
with a radio delay. It does not identify the cause. No station teardown
was observed. These operations exercise an existing association after
cable removal. They do not exercise AP disappearance, a battery-only
cold boot or a wireless update.

Private ring SHA-256 values in observation order:

- `4afdc94ec0d1b038b5f32f22ad05927dcd0a4754b6b141a394eacfdf93c1a218`
- `73d59c7ab0eda3264c37b1ceae930fd7422da534d1e02ab6d8079274dac61ebc`

## B149 from A148 with no PC cable, 2026-12-29

This test used the paired POCO C40, SD56, the replacement 16 GB card
and the UZ channel 8 station. The AP stayed on. Times are in Tashkent.
The owner confirmed working tilt on A148. The preflight checked the
same confirmed A148 boot, the wireless route and the host USB inventory.
The 42,627,535-byte B149 bundle from `c81d19082` had SHA-256
`7c37dbfd74d8fa127cf7d389c6430f484c2b3371e667fc6c700868d2f8e9ad77`.
It was built twice identically. The USB and Wi-Fi verifiers accepted it
and rejected the 15 single-file mutations. On disposable AAVMF media
B149 started on trial. A missing confirmation and a changed agent
file each led back to A148. This was not a forced hardware rollback.

Effector accepted one update at 16:48:13. A148 reported shutting down
at 16:54:46. At 16:58:05 the same operation returned exit 0 and
`updated 149, slot B confirmed`. The fresh ring records these events
in seconds since the new boot.

| Uptime | Observation |
| ---: | --- |
| 0.037 | B trial, manifest 60dc4431fd51d4a6, 63 images checked |
| 0.200–0.211 | init selected DWC2 USB Ethernet, link off. The ACM service started. |
| 0.352 | The mounted FAT16 copies agreed and were clean. |
| 15.874 | WCN reported the peer and both keys confirmed. |
| 16.709 | DHCP and default route on card 2 |
| 24.903 | init reported the server's accepted heartbeat. |
| 27.321 | B confirmed on disk, record 416 with fallback A |
| 47.077–48.492 | All three external WCN inputs verified. |
| 67.128–103.862 | Pins 125 (147), 126 (148), and FAT fallback A148 each verified 141 files. |
| 104.312–109.309 | The store released 147 and retained 149 and 148. |

The original host observer at `0ee023509` accepted the manifest and the
on-disk confirmation but reported “requested route missing at trial
heartbeat”. On this boot the gadget emitted no LINK transition.
`usb_serial/src/usb_net.rs` in the paired source starts with the link
down and logs a reset or a transition. Card 0 at 60.044 and 120.356 s
reported zero taken, refused or unanswered sends and six with the link
down per interval. There was no other default route. Keep the
observation failure distinct from the successful update.

At 109.560 s the agent reported spending 83,688 ms waiting for updater
state while its heartbeat worker sent 35 heartbeats. At 111.082 s it
reported an 86 s gap in command polling. The owner saw green Wi-Fi and
a grey Effector mark, then red. The ring also has radio and TCP delays.
The association persisted. This does not establish continuous command
availability or AP rejoin. A second log extended the first. A readiness
check immediately after that collection saw a busy agent. The same boot
then passed a separate health request at 17:03:53 with exit 0 and no
journal error. The host still found no paired USB device.

Private ring SHA-256 values, first read and follow-up:

- `db9c4c3051c302bbe52ee3a25ccba0d67d7242c7164a8104506b388e59069292`
- `9fed5350ee9ffce6769548f0527ad4956d298cddaa41176bb09a17d6dac232e0`
