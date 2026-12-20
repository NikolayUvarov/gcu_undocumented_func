# 100005-MOB-0069 — Keep POCO C40 touch input during the station trial

**Type:** integration · **Owner:** MOB (delegated KRN blocker for review) · **Priority:** P1 · **Status:** in progress · **Blocked by:** same-boot touch check and MOB-0057 stability · **Roadmap:** H / 100005 · **Constitution:** MC-2.3, MC-3.1, MC-12.1, MC-12.4

## Problem

The verified SD touch release and the passive Live WCN release have different image tables. Substituting either loader alone could leave a handset without input or a usable trial slot.

## Plan

Share a single loader, kernel and init profile. Check the signed slot before transfer. Keep the touch and radio device tree predicates independent and retain USB recovery.

## Acceptance criteria

- Check the exact service order, both drivers and station opt-in on a clean signed build. Reject a mixed release.
- Exercise combined discovery and service order with radio authorization present and missing.
- On an enrolled phone record input, USB fallback and the radio outcome on the same boot. Record a Wi-Fi success only after a confirmed server contact over that interface.

## Progress on 2026-12-15

- At `cfc1f92c2`, the AArch64 panel and station release passed 278 host cases, six signed slot tests and four-CPU normal QEMU. With AAVMF the pinned root loader booted release 11, including a run that confirmed. An interrupted trial and a corrupted `wcn_wifi.elf` independently returned to release 10. The FAT check passed.
- On the enrolled handset, the MOB-0067 installer verified three files on the card. The phone restarted on the same card into release 10 B. Effector then applied release 11 A via USB, confirmed at sequence 29 with B retained. Button and panel polling returned. Without the paired U-Boot handoff the WCN driver correctly reported NO DEVICE. Wireless operation is unverified.
- A second slot must also clear the private input. The explicit SD diagnostic checks channel 8 after a passive survey and reports power fields separately for the bounded ring. It has no station endpoint. Keep the paired boot profile withheld until both slots support cleanup.

### Two confirmed SD releases with the cleanup path (2026-12-15)

- The enrolled phone accepted 12 B (`56747c45f`, BOOT1 sequence 32) then 14 A (`038bfac02`, BOOT0 sequence 35, B fallback). Release 13 was checked locally and superseded before deployment. Effector reported exit 0 for 14 at 20:42:08 UTC. The phone recorded its own confirmation at 36.980 s. USB returned through the bench relay. The bootloader remained the MOB-0067 profile. PMIC keys poll every 20 ms and Novatek every 10 ms at 720 by 1650, without DSI. See [MOB-0062](100005-MOB-0062-poco-key-menu.md) for the separate desktop checks.
- Both slots include `7e6fbc748` and use the standalone `sd-power8` diagnostic with USB networking. The WCN binaries match, and the init binaries differ only in the build revision and LLVM symbol suffixes. This addresses the earlier fallback prerequisite for the paired boot check. It does not cover reset before cleanup or mapping failure. The boot log still says NO DEVICE without the paired handoff. Neither slot exposes a Wi-Fi station endpoint.
- On `038bfac02` after fast-test 5ecca73c6, 280 checks passed in 18 host suites. Both normal four-CPU QEMU runs passed (AArch64 and x86-64). In AAVMF with the pinned SD root, the trial of 14 over 12 booted. An unconfirmed trial and a modified WCN image each fell back to 12. The disposable FAT volume passed fsck. The AAVMF slot order is separate from the physical card.
- Gaps in the server heartbeat during synchronous staging remain with EFF (requests-EFF.md and message 6050c315a). Confirm the boot record and the operation result before repeating a write.

### Channel 8 timing on the paired phone (2026-12-15 UTC)

With the paired MOB-0068 loader and release 14 A the POCO logged USB service, touch, the Power menu event and passive WMI operation on the same boot. The panel stayed dark (MOB-0070). The UZ survey reported nine BSS and eight WPA2 CCMP candidates. After the explicit 2.4 GHz stream record in 1cffbb203, the radio still returned zero configured TX/RX streams and the same empty TPC tail (112/100, tag 0, no rates, no chains). The VDEV mask is 1 and its maximum is 5 dBm. The separate 240-byte PDEV statistic reports 10 half-dBm. This agreement does not supply the missing table. STOP succeeded. Effector stayed on USB.

The next passive probe changes one timing variable. It requests 120 ms of sleep between VDEV_START confirmation and the single TPC request and records elapsed milliseconds. Compare the logged wait and reply with the immediate query. Keep the same UZ policy, firmware, ACK state, statistics fallback and stop checks. The join path does not wait or use PDEV statistics.

### First signed timing trial, 2026-12-15 UTC

Release 15 (1f4555847, fast-test 60589b968) passed 284 cases in 14 host suites and 38 bootloader cases, signature and slot checks, and normal four-CPU QEMU on AArch64 and x86-64. AAVMF booted the test slot, rejected an unconfirmed trial and a separately altered radio payload, selected 14 after each failure and passed fsck. At 21:44:19 UTC the server completed the update over USB. The physical card recorded BOOT1 sequence 38, B confirmed, A fallback. On release 15 the modem returned a valid DMS address but reached the ten-second WaitMac deadline. The later settling check never ran. Do not count this as a second channel sample.

The camera recorded text during U-Boot and early MIND init, then darkness. The key driver had no DSI page. The compositor reported nonblack pixels at 4.742 s. Shell output and the first RPM votes were very close together. The next diagnostic defers W4 for six seconds only on the enrolled private power check and logs MAC timeout counters. It makes no change to the modem protocol, deadlines or station policy. Check the recording against the new log before assigning a cause.

### Channel 8 and screen timing on release 16 (2026-12-15 UTC)

At 0ff3345c9 (fast-test d1138fbca), 285 host checks in 14 suites and 38 bootloader checks passed. The AArch64 four-CPU normal QEMU run and slot verification passed. In AAVMF the trial booted, both an unconfirmed trial and a modified WCN payload fell back to 15 and fsck passed on the disposable volume.

Effector completed the USB network update at 21:55:29 UTC. The phone confirmed BOOT0 sequence 41, A 16 with B 15 as fallback. The six-second wait before W4 separated the first shell frame (3.916 s) from the radio power sequence (8.923 s). The WMI probe reported eight BSS and seven WPA2 CCMP candidates. On 2447 MHz the extra 120 ms did not change the result. VDEV reported mask 1 and max 5, statistics HalfDbm(10)/240, configured streams 0/0 and TPC ZeroTail (112/100, zero tag). No association or Wi-Fi update. The driver stopped at 15.731 s.

The external camera showed console text from 21:54:56 through 21:55:20 UTC, including the trial confirmation, and a dark screen at 21:55:22. The compositor still reported copies at 60, 120 and 180 seconds. No Power event was logged on this interval. The loader supplied no DSI grant. The timing does not identify the cause of blanking. MOB-0070 and the hold restore in a10ddf43e need a physical test together. The 96 key, shell and touch host checks and 14 poll-loop sequences for that change do not establish visible output.

### Observe the channel and power report addresses (2026-12-15 UTC)

The signed release 17 at 281babe91 (fast-test 88f2e114e) contains the hold restore. It passed 287 host checks, 38 bootloader checks, slot verification, AArch64 normal QEMU on four CPUs and AAVMF trial, unconfirmed and altered pmic_keys fallback to 16, and fsck. The paired DSI tree passed all eight discovery combinations with each of the 16 and 17 sources. The server verified the bundle digest. The handset still runs 16 without DSI.

The next passive diagnostic reports the [START MAC/PDEV word](https://android.googlesource.com/kernel/msm-modules/wlan-fw-api/+/67eace76bc836e8c19e5cc87fc6d88ea1eb54cc5/fw/wmi_unified.h#11724) beside the TPC PDEV word. The firmware header also names this field MAC ID. Record absence on short START responses separately from zero. Do not retarget any command on the basis of this diagnostic. No rate limit, authorization or join result changes.

### DSI handoff on the enrolled phone (2026-12-16 UTC)

MOB-0070 booted confirmed 16 A. Discovery reported DSI 13, zero refused nodes, the command configuration 0x010f7f00 and FIFO status 0x00050015. The camera saw text at 03:27:11 and darkness by 03:27:13, before a Power press. The first touch was recorded at 73.498 s. The tap issued off at 77.244 s and the hold requested the menu brightness at 83.805 s. The shell opened the menu at 83.811 s. The maintainer reported no visible picture. The USB Effector connection survived. WCN stopped after seven passive BSS and the same empty table. A second brightness request alone is insufficient evidence of recovery.

After 58153deef (fast-test 9b07a9636), both driver targets built and 288 host checks and 38 boot checks passed. The next combined test uses a 90-second observation interval before the first RPM request on the enrolled power diagnostic only. Compare the camera with eight bounded read-only samples of the already lent DSI host. This separates the radio startup from the first minute of the desktop test. It does not isolate the input staging or the bootloader.

### Separate the panel from modem service lifetime (2026-12-16 UTC)

Release 18 (ba5e3e861, fast-test 2fab68eda) passed 289 host and 38 boot checks, four-CPU AArch64 normal QEMU and AAVMF trial, unconfirmed and altered-payload fallback to 16. Effector over USB installed B 18, confirmed sequence 44 with A 16 as fallback. The camera saw a lit console beyond two minutes. With the 90-second delay, all nine RPM votes were acknowledged at 92.917 s but GLINK and QRTR never came up and WLFW timed out in Init at 127.918 s. This is not a viable startup delay.

The operator confirmed two visible desktop starts separated by logout. The shell selected wm at 220.632 and 270.261 s, the compositor showed PID 38 then PID 39. The intervening menu exit returned to PID 38. Separate short presses outside the menu switched the display off and on. No menu selection switched it off.

Restore the six-second observation window. Test whether servicing GLINK and modem storage after an acknowledged diagnostic STOP affects the blackout seen on 16. Do not relaunch the radio or use a rejected power report to transmit. Compare the camera against panel samples and any modem service exit.

### Passive survey and modem lifetime on 19 (2026-12-16 UTC)

The phone confirmed A 19, BOOT0 sequence 47, B 18 fallback. Effector reported completion via USB at 03:54:53 UTC. W4 at 8.908 s, eight BSS at 15.597 s, START MAC/PDEV and TPC PDEV both zero. The refused ZeroTail reply, statistics HalfDbm(10), STOP true and modem-only service were logged at 15.725 s. The camera still went from text at 03:54:41 to dark at 03:54:43. No intervening Power event or WCN process exit. The DSI power, mode, video, FIFO and PHY samples at 24 and 32 seconds matched. Keeping the modem service did not prevent the loss.

Release d3d73ffd3 (fast-test 661f73350) passed 290 host and 38 boot checks, eight compiled device tree combinations, the signed slot check, four-CPU AArch64 normal QEMU, AAVMF 18 to 19 with separate unconfirmed and changed WCN payload fallback cases and fsck. The kernel count exceeded the recorded budget by 118 on this revision. Incorporating KRN's published 33045c63e in e12dde41e (fast-test 0882fc084) changed only the budget file and the size check passed at 9023/9023.

Add a signed panel control check for the same enrolled loader with USB and no WCN start in the enrolled slot. The default Live survey remains separate. This tests whether a usable fallback can be maintained without a modem startup timeout. It cannot identify the cause of the blackout by itself.

## Related

[Touch](100005-MOB-0043-poco-c40-wm-at-start-and-touch.md), [station service](100005-MOB-0065-poco-station-service.md), [WCN init](100005-KRN-0383-poco-wcn-init.md), [independent boot](../issues-done/100005-MOB-0063-poco-independent-boot.done).

## Keep the base tree independent of the panel overlays (2026-12-17)

The combined phone branch acquired the base tree from main alongside
the existing Live and SD overlays. This defined SSI1, GPIO and DSI
twice in Live and enabled DSI even where it was not selected. The Live
build stopped on digest 3e238d33 instead of the pinned 27eb89d4. Restore
the common base from 6744b8d42. Keep the panel nodes in the profile
fragments and check their counts in each profile. Never replace a
reference digest with the observed mismatch.

The restored base alone still gave 30b63a8d for Live and fba8e11b
for the paired template. A comparison of the generated headers traced
both to VDEV_CREATE. The MIND station now requests a band and stream
record. The standalone U-Boot passive survey uses a single fixed TLV
and patches the device address at byte 28 of its HTC frame. Encode
that survey explicitly with WmiWriter, checking the length and offset.
The generated header matches 6744b8d42 byte for byte. Leave the
station's stream negotiation and all loader digest pins unchanged.

## Check the combined station and USB release, 2026-12-17

The current kernel uses ABI 48 (205-KRN-0396). The offline check
still required 47 even though the 56/68 image order is unchanged.
Pin 48 and the existing table. Reject a station mixed with a survey
argument, an SD probe, a missing station marker or the OFDM rate
experiment even when signed. Keep the panel control and SD power
diagnostic separate. The signed-volume check alone cannot establish
country persistence, Wi-Fi association, panel operation or connectivity.

### Read the three panel lines during the WCN trial, 2026-12-17

In B36 the camera still saw the desktop at 13:02:18 UTC and darkness by
13:02:23. The USB network and updater stayed available. PHY status 0x1528
appeared both at 1.668 s and 32.001 s. The touch handshake 0x77 also
occurred in the working panel controls. Neither distinguishes the fault.

The frost LV overlay gives ENP, ENN and RESET on GPIO 27, 68 and 69.
On the sd-power8 build only, sample their direction, output latch and
pin status through the existing GPIO mapping before and after the RPM
votes and the camera transition. Do not change pin direction, output,
backlight, clock or voltage. Record three masked bits per field at up
to ten times through 45 s. A GPIO sample cannot measure rail voltage.

### Handset observation in B38, 2026-12-17 UTC

On fdc4f4423 the USB trial was confirmed at 7.540 s, ahead of W4 at
9.249 s. WMI was ready at 15.488 s and the passive diagnostic stopped
the VDEV at 16.931 s. The external camera still showed the desktop
at 13:20:22 UTC and darkness at 13:20:26, persisting at 13:20:51.
All ten samples between 2.239 and 45.000 s showed DIR 7, OUT 7,
PIN 7. DSI power, mode, video, FIFO and PHY matched at 1.674,
24.007 and 32.006 s. The phone remained reachable on USB.

There is no sustained low on ENP, ENN or RESET in these samples. A
short pulse, a lost panel rail, a stopped pixel clock or a stalled
video source remain possible. The next isolation test should separate
RPM startup from the later modem and WMI stages, preserving the paired
USB control. Do not infer a working display from a confirmed boot.

### Panel during the single-channel PDEV reduction, 2026-12-17 UTC

On B40 (820944437), the camera saw the desktop at 13:44:53, a dark
panel at 13:44:58 and still no picture at 13:45:23. All ten GPIO
samples through 45.007 s read DIR 7, OUT 7, PIN 7. DSI POWER, MODE,
VIDEO and FIFO were unchanged. The PHY value was 0x1528 at 1.562
and 24.006 s, then 0x1fbc at 32.020 s. B34 and B36 also sampled
both values. Neither an individual sample nor the USB confirmation
establishes when scanout stopped. USB and the updater remained available.

### B56 station display and RPM isolation (2026-12-17 UTC)

The signed USB station trial 5a431ce24 confirmed slot B at BOOT1 sequence
146. RPM acknowledged at 2.141 s, GLINK opened at 2.165 s, mission mode
at 11.022 s and the paired station at 12.414 s. The camera saw the desktop
at 18:12:46 and 18:12:54 UTC, then a dark panel at 18:13:01, 18:13:17
and 18:14. The compositor and USB agent kept running. The driver accepted
only listening, with no chosen country and no remembered network.

For the B58 trial the signed SD power profile with USB and
MIND_POCO_RATE_PROBE=panel-rpm-only must stop immediately after W4.
Require the existing paired private input, a B trial and no other radio
mode. Check that the binary has no W5 startup path, no survey, no station
or comparison. Match the panel with the external camera after a minute.
The same nine RPM votes are used. No change to DSI, rails or voltages.
This separates W4 from later AP communication with the modem. It cannot
identify a particular rail or rule out independent activity in the modem.

### W4 alone did not reproduce the dark panel (2026-12-17 UTC)

The signed B58 SD trial (1fb169c97, paired loader handoff 56) confirmed
BOOT1 sequence 152 at 7.467 s. The compositor lent the desktop at 8.001 s.
All nine RPM acknowledgements arrived by 9.156 s. The service exited at
9.189 s before any W5 access. The camera showed a desktop at 18:29:22,
18:29:33, 18:29:55, 18:30:16 and 18:30:25, with a changing clock and CPU
reading. WCN never reached GLINK, mission mode, survey or station service.
B38 had comparable W4 timing (9.249 s) and did go dark with later stages.
The observation narrows the search. It does not exclude a later vote
change, timing effects or modem activity independent of the AP.

The stock overlay at offset 640 lists L3A_LEVEL, L18A and L12A as the
three DSI supplies. W4 requests LDOA 8, 16, 17 and 23, two power domains
and three clock votes. The overlay is a wiring lead, not a measurement
of panel voltage on this unit. Do not change those rails on this evidence.

Next, stop when the remote WLAN firmware service appears on QRTR, before
sending its first request. Keep the same six-second observation delay,
paired B trial guard and USB fallback. Treat modem timeout or an absent
stop marker as inconclusive. Check independently that the image cannot
launch the CE or station path.

### W5 reproduced the blackout before the first WLFW request (2026-12-17 UTC)

The USB update to B60 (a9537a48d on the paired SD tree, 5c2484f1a on
the integration tree) confirmed BOOT1 sequence 158 at 7.276 s. The
desktop started at 7.841 s. As in B58, W4 acknowledged all nine votes
after the same delay, here at 9.163 s. GLINK opened at 9.169 s. QRTR
reported the WLAN firmware service at 12.210 s. The WCN task exited
normally at 12.236 s, without sending a WLFW request or launching CE,
the passive survey or the station. The USB agent answered at 70.256 s.

The camera showed the desktop at 18:45:17 and 18:45:28 UTC. It was
dark by 18:45:39 and still dark at 18:46:22. The last visible frame
was after the driver exited. B58 remained lit with the same power
requests and B56 went dark with the full station running. Reproducing
this symptom needs neither a join nor a WLAN firmware request. These
observations do not distinguish an MPSS power transition from display
clock, panel or regulator changes. W5 includes SMP2P, shared memory,
GLINK, QRTR and the boot services. No individual operation is identified
as the cause. No PS_HOLD, voltage, DSI or key policy changes were made.

Eleven local board overlays with DSI supply fixups agree on L3A_LEVEL,
L18A and L12A. The LV panel overlay has reset, ENP and ENN, without
the separate enable-backlight GPIO of the other panel in overlay 640.
Do not infer that GPIO for LV. Next separate link opening from serving
modem boot requests, preserving the six-second delay. Compare timed
read-only panel and clock observations across both profiles. Stop if
the firmware fails to reach the selected milestone or the link stalls.

The ordinary driver built for x86_64 and aarch64. The test binary was
checked for the W5 stop and absence of WLFW request, mission, CE start,
survey and station markers. On LEG9 each tree passed 143 Rust checks
and 76 (integration) or 61 (paired SD) Python checks. AAVMF verified
59 to 60 and 60 to 61 with unconfirmed and modified fallback and fsck.
One firmware stall before the loader on the first series retried. No
full landing gate or wireless update is claimed.

### Stop at IPCRTR open (2026-12-19 UTC)

B62 should keep the B58 and B60 power delay. Stop at the matching GLINK
ChannelOpened event before offering receive buffers or queuing QRTR HELLO.
Require USB, private staging and an SD B trial without a station or
comparison. A timeout, another channel, a missing stop marker or failed
USB recovery does not count as a successful isolation. Check that the
trial binary contains neither the QRTR send path nor the WLAN startup
markers. Keep the paired loader and the previous A release.

### IPCRTR open with a lit panel (2026-12-19 UTC)

B62 (466de4645, integration 51eff5a7f) confirmed BOOT1 sequence 164 at
7.247 s. The desktop started at 7.821 s. RPM acknowledged all nine votes
at 9.176 s, IPCRTR opened at 9.187 s, WCN exited at 9.228 s. There was
no QRTR HELLO. The camera showed the desktop at 09:20:22, 09:20:42,
09:21:11 and 09:21:31. This run did not reproduce B60's blackout.
The phone acknowledged the update through USB. The two source trees
passed 145 Rust checks each and 76 and 61 loader checks respectively.
The new trial rejects a mixed station, non-B slot or wrong trial mode.

Next compare only the QRTR HELLO exchange. The normal receive path
queues local service announcements on a HELLO. Stop before dispatching
that packet in the diagnostic. Require the modem's control packet and
the local HELLO to have left the GLINK transmit queue, in either order.
A different packet, timeout or failed USB recovery is inconclusive.

### Both QRTR HELLO directions with a lit display (2026-12-19 UTC)

After B62, A63 restored the USB and panel control at BOOT0 sequence
167. B64 (e751ef0a6, integration 9c6c35508) then confirmed BOOT1
sequence 170 at 7.599 s. The desktop started at 8.184 s. After the same
six-second delay, all nine RPM votes were acknowledged at 9.223 s.
IPCRTR opened at 9.228 s. By 9.282 s a valid modem HELLO had arrived
and the local HELLO had cleared the GLINK send queue. WCN stopped at
9.307 s before service dispatch. The camera saw the desktop at 09:37:12,
09:37:32 and 09:38:30. USB remained available. This does not establish
that the modem consumed the local packet.

The normal router queues local server announcements on the incoming
HELLO. The next comparison should separate those announcements from
servicing the first modem request. Record the service class and the
order of events without recording payloads, firmware or identities.
The dark B60 run still permits a timing effect or an independent modem
power transition. No change to clocks, regulators or the USB handoff.

The ordinary driver built on x86_64 and AArch64. The private AArch64
driver and init were checked for the HELLO boundary without storage
replies, WLAN requests, CE start, surveys or the station. Each tree
passed 169 Rust checks including QRTR, GLINK and service models and
the new negative HELLO cases. The loader suites passed 76 integration
and 61 paired checks. AAVMF covered unconfirmed and modified fallback
and fsck at each step from 61 through 65. See the
[board logs and camera fingerprints](../docs/boards/poco-c40-wifi.md)
and [W5 protocol notes](../hwdocs/jr510-wcn3990.md). Physical station
association, DHCP, cable-free contact and the full gate remain open.

A65 returned to the USB and panel control. The default route was card 0
at 5.087 s, the server heartbeat was accepted by 5.420 s and the updater
confirmed BOOT0 sequence 173 at 6.997 s. The camera showed a desktop
more than a minute after attachment. The host restarted the relay after
the fifth attachment. No loader flash or additional FASTBOOT was needed.

### Isolate the first modem request (2026-12-19 UTC)

Use the same private B trial and USB control. Allow QRTR control traffic
and stop on the first recognized incoming data packet. Report only its
service class and the number of queued announcements, then exit before
dispatch to storage, service locator or firmware transfer. A malformed
packet, unknown port, missing announcement, pending transmit fragment,
timeout or lost USB makes the test inconclusive. Compare external frames
for over a minute with B64 and B60.

### First modem request and one-reply probe (2026-12-19 UTC)

B66 reached the first QRTR data packet addressed to the locator at
9.206 s, after five announcements. It did not dispatch that packet.
The driver stopped at 9.238 s. A camera still showed a lit desktop at
10:29:52 UTC. Isolate one well-framed locator exchange next. Preserve
the transaction and transport acknowledgement. End the private trial
before TFTP, storage or any client request to WLFW. A queue handoff
does not establish remote receipt.

### Observer review and B66 recovery (2026-12-19 UTC)

MOB took the limited DRV review in message 3963513fc. The existing
key client cannot read display regulators. The DSI sampler does not
measure scanout frequency. See the [review](../hwdocs/jr510-wcn3990.md#review-of-the-existing-observer-on-2026-12-19).
A67 restored the USB and panel control. Fingerprints, camera times
and boot records are in the [board log](../docs/boards/poco-c40-wifi.md).
This leaves the cause of the B60 blackout open.

The first one-reply executable retained the WLFW discovery path, so
packaging stopped before any handset update. The diagnostic now waits
only for the locator even if WLFW advertises itself first. The ordinary
and isolated driver builds were checked separately. The two revisions
passed 173 Rust tests each and 61 paired / 76 integration loader tests.

### B68 and recovery to A69 (2026-12-19 UTC)

The BOE screen remained visible after one locator reply. The ring
reported the queue boundary at 9.254 s and a normal driver exit at
9.278 s. The external camera showed a desktop more than a minute later.
B60 and B68 still differ by later service traffic and modem state.
B68 did not attempt an association. A69 restored the USB control at
BOOT0 sequence 185. Effector accepted both slot updates and the
route validator identified USB on both boots. The [record](../docs/boards/poco-c40-wifi.md)
contains log and photograph hashes. Keep the station issue open.

### Observe the next packet after the locator (2026-12-19 UTC)

Use a paired trial with the same guards as B68. Send one locator reply.
Process QRTR control, then report only the next local destination and
stop before dispatch. Reject a new handshake, pending transmit fragment
at data arrival, malformed packet or unrecognised port. A missing second
request is inconclusive. No file service, WLFW request or station start.

The panel-after-locator trial carries the isolated driver from d56025e22
to the enrolled SD56 profile. The boot ABI and the loader remain fixed.

### B70 identified the next destination (2026-12-19 UTC)

The post-locator probe in d56025e22 and its paired build 77fa0ec2f
stopped on a packet addressed to port 14. B70 confirmed sequence 188
on USB. The packet reached the classifier 11 ms after the locator send.
No storage handler ran. The desktop was visible in both samples 65 s
apart. See [board evidence](../docs/boards/poco-c40-wifi.md) and
[the order of operations](../hwdocs/jr510-wcn3990.md). Do not infer
an RMTFS opcode or a display failure from the port number. Compare
elapsed time with storage dispatch disabled before testing a bounded
metadata reply on the private RAM copy.

The development and paired builds each passed 174 Rust checks. Their
loader suites passed 76 and 61 tests respectively. The AAVMF trials
69 to 70 and 70 to 71 covered unconfirmed and modified fallback plus
filesystem checks. No wireless heartbeat or address lease is claimed.

A71 restored the control desktop with WCN off. The host waiter ended
during reboot. Resuming the same operation retrieved the confirmation
without resubmission. USB card 0 became the default at 4.046 s, the
server accepted the heartbeat at 5.374 s and the slot record showed
BOOT0 sequence 191 confirmed at 7.056 s. On the same host supervisor,
the two consecutive SD updates reconnected without manual intervention.

### Time control after the first storage request

Compare B70 with a private `panel-storage-pause` run. Use the same
slot B, SD power and USB checks. Accept only the storage endpoint
and an exact QMI request envelope, record its operation ID, then
sleep for 4 s without a second reply or modem polling. Log the measured
interval. This retains the process beyond B60's discovery time while
excluding storage dispatch. It does not reproduce the rest of the B60
traffic or test association. Check the physical display and USB route
independently, then restore the WCN-off control.

B72 (development 9885089eb, paired b4e3350c5) passed the signed
USB update, confirmed BOOT1 sequence 194 and observed request ID 1,
an RMTFS OPEN envelope. It did not parse a filename, open a volume,
respond or dispatch I/O. The 4001 ms delay brought the service to
13.221 s. The display was still visible 71 seconds after the first
desktop sample. See the [hardware record](../hwdocs/jr510-wcn3990.md)
and [camera evidence](../docs/boards/poco-c40-wifi.md). The next
isolation point is a single bounded OPEN on the private RAM snapshot
with no subsequent allocation, I/O or radio request.

Both source profiles passed 176 Rust checks. The development loader
suite passed 76 tests, the paired one 61. Disposable AAVMF tests
covered 71 to 72 and 72 to 73 including unconfirmed and modified
fallback and filesystem checks.

A73 confirmed BOOT0 sequence 197 with WCN off. Effector resumed
over USB after each trial. The B56 through A73 route checks all
accepted USB and rejected Wi-Fi. Wireless association, a cable-free
heartbeat and the cause of the earlier blackout remain open.

### Single OPEN on the private snapshot

Test the first metadata reply separately from the 4 s pause control.
Only the two snapshot paths are eligible. Consume the storage service
on that request, validate the response and stop at an empty GLINK TX
queue. Exclude allocation, transfer and radio requests. Verify USB
confirmation, the physical screen and the return to the control slot.

B74 (7481ffbd0, paired 7bf99c75a) confirmed BOOT1 sequence 200.
The validated OPEN reply drained from GLINK TX 5 ms after the
locator reply. The desktop remained visible in two camera samples
92 s apart. A75 restored BOOT0 sequence 203 and the WCN-off control
through USB. Both sets of 178 Rust checks passed, alongside 76 and
61 loader tests respectively. AAVMF verified both transitions,
unconfirmed and modified fallback, and filesystem checks. See the
[board log](../docs/boards/poco-c40-wifi.md) for evidence and limits.
Next distinguish subsequent request types before allowing more RAM
service traffic. No wireless lease or server connection yet.

### First data packet after the single OPEN

Preserve the same private trial. Once OPEN has left the GLINK TX
queue, classify the next application packet. Validate QMI storage
envelopes, report only an operation class and stop without dispatch
or acknowledgement of this packet. Keep the pre-existing USB recovery.

### Locator traffic after OPEN and return to A77 (2026-12-19 UTC)

B76 (cc2e7c9a1, paired ab14aed91) confirmed BOOT1 sequence 206.
The next data packet after submitting OPEN was for the locator port.
The diagnostic stopped before replying. Camera samples 71 s apart
showed the desktop. The full W5 path still needs isolation. Compare
the same modem start with a bounded trace of service classes up to
WLFW discovery. Preserve USB recovery, count only validated messages
and keep identifiers, paths and payloads out of logs.

A77 (3bdc2670a) confirmed BOOT0 sequence 209 with WCN off. After
the local watcher ended early, `--resume` verified the existing
operation without another install. The camera showed the desktop in
two samples 63 s apart. Replaying the 22 boot logs from B56 to A77
qualified USB only. No wireless heartbeat was established.

Each source tree passed 179 Rust checks on LEG9. The development and
paired trees passed 76 and 61 loader tests respectively. AAVMF
verified both transitions, including rollback on an unconfirmed
or modified slot and filesystem checks. See the [board record](../docs/boards/poco-c40-wifi.md)
and [modem observations](../hwdocs/jr510-wcn3990.md).

### Observe service replies before discovery

Keep B60's existing discovery stop. Summarize successful submissions
from the local reply queue with a fixed sequence of service classes
and saturating totals. Preserve the timing of packet dispatch by
printing only on exit. Test malformed frames, queue integrity, bounds
and absence in the ordinary release. Check discovery, USB recovery
and both physical screen samples independently. The summary does
not establish reception or identify the cause of a dark panel.

### WLFW discovery reproduced the loss of display (2026-12-19 UTC)

B78 (7c577b198, paired e58a9cefc) repeated the B60 discovery stop.
The camera showed the desktop at 15:04:57, a dark screen at
15:05:02 and darkness again at 15:06:29. No client request to WLFW.
The [service summary](../hwdocs/jr510-wcn3990.md) retained all runs,
including storage I/O, firmware traffic and a service error. The error
class alone cannot identify a cause. The next comparison should end
before servicing the first TFTP request, keeping storage and locator
replies. If that still loses display, bisect before storage I/O.

The USB agent remained available on the dark phone. A79 restored
the WCN-off profile at BOOT0 sequence 215 using that connection.
The camera saw the desktop 68 s apart. All 24 trial logs from B56
through A79 accepted USB only. Both source trees passed 182 Rust
checks, the loader suites passed 76 and 61 tests, and AAVMF passed
both transitions, unconfirmed and modified fallback and fsck.
See the [board record](../docs/boards/poco-c40-wifi.md).

### Stop before the first modem file transfer

Use the same private B-slot guard and local submission counts as B78.
Keep the normal locator and RAM storage path until a modem TFTP
request reaches the listener. Stop before QRTR acknowledgement,
TFTP dispatch or WLFW. Check malformed packets, pending traffic,
the exact marker and the USB recovery path separately. The handset
screen is an independent observation. The host checks alone do not
establish a change on the panel.

### B80 first file request and A81 USB recovery (2026-12-19 UTC)

The [board log](../docs/boards/poco-c40-wifi.md) and
[service counts](../hwdocs/jr510-wcn3990.md) record the new stop.
B80 went dark after a visible desktop despite zero TFTP replies.
The USB channel remained usable. A81 restored the WCN-off profile
with no local input. Two camera frames 67 s apart show the
desktop. Neither build demonstrated a wireless route.
Each source tree passed 184 Rust tests, the loader suites passed
76 and 61 tests, and AAVMF exercised both upgrades, unconfirmed
and modified fallback images and fsck. Keep the issue open.
Stop before the first storage I/O for the next comparison.

### Isolate the first RAM storage I/O

Keep the B80 service summary and USB slot guard. Stop on the first
modem storage I/O envelope before it can reach the RAM responder.
Leave metadata and locator requests enabled. Treat an earlier TFTP
request, malformed header or missing marker as inconclusive. Test
both directions, preservation of pending replies, zero I/O and TFTP
submissions and panel visibility after a fresh boot.

### B82 before the first RAM I/O and A83 USB recovery (2026-12-19 UTC)

The [board log](../docs/boards/poco-c40-wifi.md) shows a visible
desktop in samples 85 seconds apart after the B82 stop. See the
[service sequence](../hwdocs/jr510-wcn3990.md) for the contrast
with B80. Do not infer an I/O direction or root cause from the stop.
A83 returned to the WCN-off desktop in slot A over USB, with two
camera samples 85 seconds apart. All 28 trial rings from B56
through A83 passed the USB check and failed the Wi-Fi check.
The development and paired trees each passed 186 Rust tests. The
loader suites passed 76 and 61 tests respectively. AAVMF passed
both updates, missing confirmation, modified payload fallback and
fsck. Keep the issue open. Next allow one I/O reply, then stop
before servicing another request.

### Single RAM I/O comparison

Use the B82 guard until the first I/O. Require idle GLINK TX and
no queued service replies. Allow the RAM responder exactly once.
Verify the success, method and transaction, submit the reply and
drain local TX without dispatching any more requests. Record only
the transfer direction and the existing counters. Reject early file
traffic or unverified responses. Compare the panel with B82 and B80
and return to the WCN-off slot over USB.

### B84 first RAM read and A85 recovery (2026-12-19 UTC)

The [service sequence](../hwdocs/jr510-wcn3990.md) reached one read
reply and stopped. The [board record](../docs/boards/poco-c40-wifi.md)
shows the desktop 91 seconds apart in B84 and 91 seconds apart
after USB recovery to A85 with WCN off. The first upload of A85
failed the server space check. Removing 16 obsolete POCO packages
after matching completed operations and hashes freed 678,497,200
bytes. The retry completed. Versions 83 to 85 were retained.

Both trees passed 188 Rust tests each and the loader suites passed
76 and 61 tests. AAVMF passed both transitions, fallback after missing
confirmation and payload modification, and fsck. All 30 trial rings
from B56 through A85 passed the USB route check and failed the Wi-Fi
check. Keep open for subsequent RAM transfers and wireless association.

### Isolate the remaining RAM transfers

Bisect the interval between B84 and B80 with a three-reply cutoff
on the paired USB trial. Keep one outstanding RAM response at most,
consume the responder at the limit and record the direction of each
accepted transfer. Compare the external display and the service trace
before assigning a cause. Keep both radio and file dispatch disabled.

### B86 and A87 (2026-12-19)

The [three-reply run](../hwdocs/jr510-wcn3990.md) logged three RAM
reads and no writes. The desktop was visible in three samples over
168 s. The [board log](../docs/boards/poco-c40-wifi.md) records a
host-side USB close stall, recovery through the Windows serial port,
and the subsequent successful USB update to A87 with WCN disabled.

Both trees passed 190 Rust tests each, with 76 and 61 loader tests.
AAVMF covered both forward transitions and fallback on a missing
confirmation or modified payload, followed by fsck. All 32 saved
trial rings passed the USB route check and failed the wireless one.
Keep open for the remaining replies, station association and a
verified wireless Effector heartbeat.

### Fourth and fifth replies (2026-12-19)

The panel went dark on B88 after five RAM replies. B90 still showed
the desktop after four. See the [board log](../docs/boards/poco-c40-wifi.md)
for USB confirmations through A91. The first A89 emulator pass was
interrupted. Its rerun passed. Duplicate staging during A91 packaging
was checked against a fresh unpack before retry. The completed four
transitions all passed AAVMF trial, unconfirmed and modified fallback,
and fsck. All 36 saved rings matched USB only. No cable-free trial yet.

Compare the local PLL supply readings before and after the fifth reply
and repeat the four-reply control if needed. Treat the fifth reply as
a comparison point only. Retain independent recovery via USB.

### PM6125 supply comparison (2026-12-19 UTC)

B92 showed the software enable for L12 clearing after the fifth
reply. B94 with a dedicated active enable kept L12 enabled through
ten samples, but the screen still went dark and L18 lost enable.
See [JR510 observations](../hwdocs/jr510-wcn3990.md) and [boot
records](../docs/boards/poco-c40-wifi.md). Both A93 and A95
recovered over USB. All 40 saved trial rings matched USB only.

B92 passed 209 Rust checks. The first B94 model build exposed
outdated GLINK callers. After fixing them and testing negative
replies, 210 passed. Each profile passed 61 loader tests. The
first A93 packaging job was interrupted after verifying the bundle.
After rechecking its digest the independent emulator run passed.
All four completed transitions passed trial, unconfirmed and
modified fallback, and fsck. Next compare both active enables
during the private station launch without changing the B54 policy.

### Paired station and visible desktop (2026-12-19 UTC)

On [B96](../docs/boards/poco-c40-wifi.md) the display stayed visible
after the survey. Touch polling started. The driver reported B54
paired, UZ 2447 MHz only, with the country still at 00. Listen
accepted four RX channels and no TX. No network was remembered.
The confirmed server heartbeat used USB. All 41 saved trial logs
passed the USB route check and failed its Wi-Fi counterpart.

B96 passed 210 host cases and 61 loader checks. One emulator
attempt timed out before boot. The repeat and the A97 recovery
check passed, including both fallback cases and fsck. A97 was
not sent to the handset. The main merge d078fc8c3 retains both
sunxi_ths and the JR510 units with handoff 58. Default init built
for x86-64 and AArch64 and station init for AArch64. Seven host
suites passed 159 cases. That tree has separate evidence from B96.
Next check local input, association, DHCP and a cable-free heartbeat.

### A100, 2026-12-20 UTC

The [USB run](../docs/boards/poco-c40-wifi.md) confirmed slot A and
showed the desktop with UZ RX 4 TX 1. A saved network reached MAP
before the transport stopped. Confirm input, association and a wireless
route separately. No profile was sent over the cable.

### Wireless Effector response, 2026-12-20 UTC

[A114](../docs/boards/poco-c40-wifi.md#a114-first-wireless-effector-log-and-loss-under-traffic-2026-12-20-utc)
returned a fresh Effector journal over card 2 after the USB data link
went down. The cable stayed connected. The radio later stopped and
USB recovered. This checks the enrolled device on UZ channel 8 only.
KRN reviewed the startup order in b51bbe5bd on internal-dev-messages.
Confirm touch on the same boot as a live wireless request before closing.
