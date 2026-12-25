# 100005-MOB-0065 — Connect the POCO C40 WCN station to wlan

**Type:** integration · **Owner:** MOB (delegated KRN and NET blockers for review) · **Priority:** P1 · **Status:** in progress (2026-12-25, A142 DHCP on first join, three returns to USB, physical AP loss open) · **Blocked by:** [100005-MOB-0057](100005-MOB-0057-poco-station.md) for loss and rejoin · **Roadmap:** H / 100005 · **Constitution:** MC-2.3, MC-3.1, MC-12.1, MC-12.3

## Problem

The verified JR510 Live survey reports beacons after wlan starts. A passive driver cannot accept a station client. A handset booting from its own slots also needs private modem input without a PC.

## Plan

Give a station endpoint only to a designated AArch64 build on the verified Live or enrolled A/B path. Start that radio before wlan. Keep passive modes isolated. Retain the single-use DMA grants and private input controls of KRN-0383. Use wlanfm 1.1, with network choice and the passphrase in wlan. Refuse unsupported security, stale or disallowed BSS and unverified device state.

## Acceptance criteria

- Preserve the existing startup and absence path in ordinary builds. Verify the station order, dependency and no fallback to an unverified slot or passive endpoint.
- Check readiness, country filtering, scan pagination, join, events, data and cleanup in host tests. No private inputs or radio identifiers in logs.
- Exercise the exact station build on a verified phone, including loss of the network, DHCP, pinned Effector reconnect and a signed trial without USB. Report separately what was tested on Live and SD.

## Progress

The station service uses bounded scan pages and rejects results older than 15 seconds or outside the driver's current policy. Before a join, the separate `MIND_POCO_SCAN_BENCH=power8` Live profile asks the firmware about the UZ rules and power on channel 8. It has no radio endpoint, peer or credentials. Its diagnostic output contains only the stage, result and power fields. No result from this profile establishes association or IP connectivity.

On 2026-12-15 the physical Live run of `1d78afc63` saw firmware ready, DMS match, nine BSS and eight WPA2 candidates. It confirmed UZ with one 2.4 GHz rule. The power response for 2447 MHz had a 100-byte header and reported zero power limit, chains and rates. The decoder returned Transport. No peer or data transmission was enabled. The handset returned to stock fastboot and the retained log matched the volume. The real station still needs a verified power response.

Changing country during a session now releases the peer first. The driver handles the same request before accepting any more traffic and clears its previous scan. Failure to release the peer requires a transport reset.

## Related

[WCN boot](100005-KRN-0383-poco-wcn-init.md), [station](100005-MOB-0057-poco-station.md), [independent boot](../issues-done/100005-MOB-0063-poco-independent-boot.done), [Effector](100005-MOB-0048-poco-effector.md).

## Live station diagnostics, 2026-12-17

At the maintainer's request focus on Wi-Fi for remote diagnostics.
Report each transition from authentication through association, peer
confirmation, WPA2 and the two key confirmations. Log the last stage
on failure, the duration of a rescan and the power check on transport
failure. Never log a peer address, network name or key in these records.
A working radio link is distinct from DHCP and an Effector heartbeat.
The combined station and USB image must be tested with the cable route
absent before calling a heartbeat wireless.

## Slow local input after a survey (2026-12-19 UTC)

The station UI can submit a join long after its last scan. The WCN
cache rejected the same peer after 15 seconds even if the operator
was still entering the passphrase. Keep the freshness requirement.
On an expired exact selection, perform at most one passive rescan of
the selected channel and require the same SSID, BSSID, supported
security and current permission before starting a session. Consume
only the private scan completion. Do not reuse stale data on failure.
This path still requires a physical join and a cable-free heartbeat.

[Physical A98](../docs/boards/poco-c40-wifi.md) is confirmed with
fallback B96 on the cable. The host cases cover delayed input,
replaced peers, unsupported security, changed channels and failed
refresh. The handset completed a passive survey. Local network
selection, the refresh under manual input, association and the
wireless route remain to be checked on hardware.

## Owner-selected profile, 2026-12-20 UTC

On the paired trial, use the owner's explicit UZ selection and a single
profile sent only on the local cable. Restrict this to the signed test
image, with an unpredictable one-use commitment and expiry. Keep both
the profile and its opening nonce outside the image, release and logs.
Request KRN, DRV and NET review. No production grant or ABI change.

## Paired country on the installed profile, 2026-12-20 UTC

The B99 USB trial showed a remembered network but no country and no
transmit channel. Before requesting another password, try the saved
key under the owner's UZ setting. Only the pinned, enrolled station
with the USB transport and explicit MIND_POCO_JOIN_COUNTRY=UZ build
option selects this default. An explicit keystore choice wins, including
00. Do not infer an empty setting from an IPC failure or persist a
default. Keep passive survey results separate from eligible candidates.
The driver must still match the unit, firmware, measured channel and
power. No provisioning endpoint, new privilege or radio grant.

### A100, 2026-12-20 UTC

The [USB run](../docs/boards/poco-c40-wifi.md) confirmed slot A and
showed the desktop with UZ RX 4 TX 1. A saved network reached MAP
before the transport stopped. Confirm input, association and a wireless
route separately. No profile was sent over the cable.

### Country restrictions, 2026-12-20 UTC

[The host check](../dot11/tests/poco_country.rs) runs the actual paired
restriction over the catalogue's plan for the four JR510 survey channels
and for 1 through 14. It checks each channel, passive flag and cap, including
the world plan. This cannot measure transmit power or verify association.
[100005-NET-0129](100005-NET-0129-a-country-set-by-the-build.md)
tracks the unsaved country source. Keep paired-uz8 out of a landing
without that origin or remove the country option first.
[100005-NET-0130](100005-NET-0130-the-radios-own-limits-in-wlanfm.md)
tracks the radio limits in wlanfm. KRN, UPD and NET accepted the
init ordering, release guards and narrowing test in b51bbe5bd on
internal-dev-messages. Their source review did not cover HTT or
constitute a hardware test.

[Release guard](../scripts/sign_manifest.py#L228) and
[build selector](../scripts/build_aarch64.sh#L11), 100005-KRN-0427.
See the [options and private output limits](../docs/boards/poco-c40-bench.md)
and [host checks](../tests/poco_release_test.py).

## Paired station check, 2026-12-20 UTC

The enrolled POCO applied UZ with one active channel, scanned,
authenticated and associated. A106 reached both key installations.
See the [paired device record](../docs/boards/poco-c40-wifi.md) for the separate runs. The UI
correction test with wlansim is not evidence of handset connectivity.
See [MOB-0085](100005-MOB-0085-poco-wifi-input.md).

A110 passed the initial keys and DHCP checks. The receive failure and missing LinkDown are in [the A110 record](../docs/boards/poco-c40-wifi.md#a110-association-dhcp-and-a-stale-route-2026-12-20-utc).

### Wireless Effector response, 2026-12-20 UTC

[A114](../docs/boards/poco-c40-wifi.md#a114-first-wireless-effector-log-and-loss-under-traffic-2026-12-20-utc)
returned a fresh Effector journal over card 2 after the USB data link
went down. The cable stayed connected. The radio later stopped and
USB recovered. This checks the enrolled device on UZ channel 8 only.

### A116, 2026-12-22 UTC

The [A116 record](../docs/boards/poco-c40-wifi.md#wi-fi-15-station-and-paired-clients-2026-12-22-utc) covers a normal cold join after a restart and four
Effector journal replies with the USB relay down. The WCN counter
reports missing acknowledgements. Sustained traffic and physical
radio loss followed by a rejoin still need testing.

### B117 (2026-12-22 UTC)

The [paired trial](../docs/boards/poco-c40-wifi.md#b117-wireless-transfer-and-usb-confirmation-2026-12-22-utc) transferred the signed package over Wi-Fi. Authentication exhausted its retries after reboot. The next survey stopped WCN. USB recovered the trial with fallback A116. Wireless confirmation remains open.

### B119 (2026-12-22 UTC)

The B119 SD trial confirmed over card 2 with the relay stopped. Restarting the relay restored card 0 on the same boot. Physical cable removal and recovery from AP loss remain open.

[Journal, scope and limitations](../docs/boards/poco-c40-wifi.md#b119-confirmed-over-wi-fi-2026-12-22-utc).

### A120 through A122 (2026-12-22 UTC)

B121 reported link down before WCN stopped. The station withdrew the dead route. USB priority recovered twice on that boot. A122 joined on attempt four and returned a wireless ring with the relay stopped. The default returned to USB on the same boot. Stopping the relay left the cable physically attached.

[Signed trials, interrupted transfers and limits](../docs/boards/poco-c40-wifi.md#poco-a120-and-b121-2026-12-22-utc).

### A122 follow-up (2026-12-23 UTC)

USB DHCP and the Effector connection recovered without a reboot. Preserve the single-use DMA and firmware guards. A new run must distinguish a stopped driver from lost association or a missing lease.

[Long-run observations](../docs/boards/poco-c40-wifi.md#a122-after-28-hours-2026-12-23-utc).

The [bounded ring observer](../tools/jr510_uboot/README.md#preserve-the-poco-link-transitions-across-log-rollover-100005-mob-0065)
keeps station and routing events separately from radio completion and
stack counters. It marks uncovered time and stops on a boot change.

### B123 (2026-12-23 UTC)

B123 uses d7d056c9e on the SD56 port d80d5ac7b. The radio now retains failed event replies and retires stale link-up events. The failed wireless reply leaves recovery open. The diagnostic request has become 100005-NET-0132.

[Handset evidence](../docs/boards/poco-c40-wifi.md#b123-usb-update-and-first-wireless-return-2026-12-23-utc).

### A124 physical USB disconnect (2026-12-23 UTC)

A124 selected card 2, lost data acknowledgements, reported a code 4
disconnect and timed out waiting for the flow release after STOP.
The driver exited, the next scan returned `NoDevice`, and only
reconnecting USB restored Effector on this run. [A124 handset evidence](../docs/boards/poco-c40-wifi.md#a124-after-physical-usb-removal-and-local-reboot-consent).

### A124 after a standalone restart (2026-12-23 UTC)

After a USB Effector reboot the station joined on its first attempt.
All eight early radio data completions lacked an ACK. DHCP on card 2
succeeded 100.152 s after card readiness, with USB still preferred.
Recovery from the earlier WCN stop without a reboot remains open.
[Standalone reboot and delayed lease](../docs/boards/poco-c40-wifi.md#a124-standalone-reboot-and-delayed-wireless-lease).

### B125, 2026-12-24 UTC

B125 got a card 2 lease at 176.620 s. Both route changes completed. No wireless ring arrived in time. NET assigned the FullMAC send result correction in [100005-NET-0135](100005-NET-0135-a-frame-a-fullmac-radio-did-not-take-is-said.md). This addresses accounting only. [Handset run](../docs/boards/poco-c40-wifi.md#a124-on-standby-and-b125-over-usb-2026-12-24-utc).

### A126 and B127, 2026-12-24 UTC

[A126 and B127 on the handset](../docs/boards/poco-c40-wifi.md#a126-and-b127-usb-and-wi-fi-2026-12-24-utc). Both paired versions confirmed via USB. Both returned three new logs per Wi-Fi interval twice and restored USB priority. B127 isolated 60 lost replies between WLAN and the stack in ten minutes. Saved association only.

### A128, 2026-12-24 UTC

[A128 on the handset](../docs/boards/poco-c40-wifi.md#a128-deferred-data-completion-2026-12-24-utc). The stack counted 1,604 taken and no refused or unanswered sends. WLAN lost no replies. The one queued loss and 20,050 busy replies require separate investigation under 100005-NET-0136.

### B129, 2026-12-24 UTC

[B129 on the handset](../docs/boards/poco-c40-wifi.md#b129-paired-timing-baseline-2026-12-24-utc). Only 141 of 12,152 busy replies occurred within the same millisecond as the preceding busy reply. No acceptance claim for 100005-NET-0136 follows from this baseline.

### A130, 2026-12-24 UTC

[A130 journals](../docs/boards/poco-c40-wifi.md#a130-usb-recovery-and-late-completions-2026-12-24-utc). The saved profile reached DHCP twice. Neither wireless interval survived a full minute. NET accepted the B129 upper bound in place of further matched trials (internal-dev-messages 4a23d0114).

### B131 and A132, 2026-12-24 UTC

[Handset evidence](../docs/boards/poco-c40-wifi.md#b131-and-a132-wireless-handovers-2026-12-24-utc). A132 completed eight log transfers over Wi-Fi across three USB pauses. The ninth timed out. Losing the physical access point and joining again remain untested here.

### B133 to B135, 2026-12-24 UTC

[Handset evidence](../docs/boards/poco-c40-wifi.md#b135-on-sd56-one-wait-after-m2-loss-2026-12-24-utc) and [A134 comparison](../docs/boards/poco-c40-wifi.md#a134-on-sd56-two-handovers-2026-12-24-utc). A134 completed four wireless log requests in two pauses. B135 received a lease at 68.346 s after a failed association. Pausing the host USB relay does not exercise loss and rejoin of the access point.

### A136 after standby, 2026-12-25 UTC

[Third relay pause](../docs/boards/poco-c40-wifi.md#a136-third-relay-pause-after-standby-2026-12-25-utc). After standby and a third relay pause, all 573 frames taken in minutes 29 and 30 were posted and completed. A physical AP loss is a separate check.

### A142 on SD56, 2026-12-25 UTC

[Paired TLS handovers](../docs/boards/poco-c40-wifi.md#b141-and-a142-on-sd56-paired-tls-handovers-2026-12-25-utc). The redacted observer separates send and receive failures, WCN outcomes and repeated card 2 TCP segments across snapshots. No change to the device protocol.
