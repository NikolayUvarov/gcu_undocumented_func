# 100005-MOB-0048 — Effector on the POCO C40, from a Live heartbeat to an acknowledged signed trial

**Type:** tooling, device integration · **Owner:** MOB · **Priority:** P1 · **Status:** in progress (2026-12-25, A142 confirmed via USB, nine Wi-Fi logs, signed catalog pending) · **Blocked by:** [100005-MOB-0055](100005-MOB-0055-poco-discovery.md) for a fresh wireless catalog offer · **Roadmap:** H / [100005](100005-the-x-prime-a15-max-tablet-a-mobile-ui-test-stand.md) · **Constitution:** MC-3.1, MC-6.5, MC-12.1, MC-12.3

## Problem

A JR510 RAM volume starts without a dedicated Effector profile. A phone visible in fastboot or a modem reporting WMI READY says nothing about the MIND agent, HTTPS, update eligibility or rollback. A Live boot loses both agent state and any writes at reset.

## Plan

1. Prepare a repeatable Live test volume from a clean build and a server configuration supplied separately. Start the agent and gateway in maintenance with a single pinned endpoint and a narrow policy. Keep the reboot timer.
2. Exercise the agent without phone firmware in AArch64 QEMU. Record phone hardware observations separately.
3. After the WCN station and signed boot trials work, test a persistent installation with its own identity. Check for releases automatically. Require local confirmation for download and installation, then verify the accepted heartbeat, rollback and retained version.

## Acceptance criteria

- [x] Build the Live volume without importing a donor identity, journal, token or firmware. Verify both the emitted policy and the effective network grant.
- [x] Show the startup of the two MIND services and their state location under QEMU.
- [x] On this POCO over USB, verify addressing, pinned HTTPS registration, accepted heartbeat, log collection and a response to update check.
- [x] Verify a signed release offer on the handset over the wired bench.
- [ ] Repeat on Wi-Fi after association, including the signed catalog offer. See [100005-MOB-0055](100005-MOB-0055-poco-discovery.md).
- [x] On persistent storage verify a confirmed signed trial and final server acknowledgement.
- [x] Verify a failed trial returning to the previous version on the handset. A Live boot must not claim activation.

## Progress (2026-12-15)

- Built the AArch64 tree at 91ebb8029 and added the opt-in POCO Live profile at da2742091. All four host packaging tests passed. Read the FAT files back from the actual staged volume. One pinned connection, TCP 443, 31,536,000 seconds and 10,000,000,000 bytes per boot. No donor identity, token file, firmware or remote activation.
- Phone run `20261214T230349Z-mob48-live01`, U-Boot image SHA-256 prefix `511ebb1c`, staged volume digest prefix `41e91945`. The warm-reset U-Boot record matched the volume. The camera at 23:04:45 UTC showed maintenance, private volatile state for both services, gateway PID 30, agent PID 31, one flow grant and INIT READY. The USB retrieval was interrupted and resumed in the same U-Boot window. Only the U-Boot record was available, without kernel lines (100005-KRN-0374). No partition was flashed. No phone heartbeat or update was observed.
- `python3 -B tools/jr510_uboot/qemu_live_effector.py` at fee0d2de2, AArch64 virt, 4 CPUs, temporary TLS peer, no phone firmware. The peer accepted a heartbeat without credentials, verified the inline ring log and SHA-256, and received a failed ACK for an attempted Live update without a download.
- Separate persistent AArch64 QEMU fixtures on this branch, four CPUs. `effector-update` refused when disarmed, then resumed a cut 38,355,374-byte signed bundle and confirmed B after restart. `rollback` rejected the modified release and returned to A with the same agent after 612 seconds without a server on trial. These are fixture results only.
- The policy permits a check. The gateway at 91ebb8029 calls `not_yet` and returns `unsupported` for an admitted check. [EFF request](requests-EFF.md#poco-c40-check-only-update-discovery-mob-2026-12-15) on main at b16d93af9. Discovery, local confirmations, station association and persistent trials on the phone remain open.

## Physical agent diagnosis (2026-12-15)

The separate log bench at 16725f308ee2 captured an early exit on the POCO for lack of a random source. With [100005-MOB-0049](../issues-done/100005-MOB-0049-poco-boot-seed.done) and the pending 100005-KRN-0374 on 1ffac3d6f02a, the agent created a new volatile ID on this handset, then got six `NoNetwork` results. Init logged `wlan NOT STARTED: NO DEVICE`. Neither the TLS handshake nor a server exchange took place. The same Live payload without another host transfer refused ID creation. Autonomous operation also needs [renewable entropy](requests-KRN.md#poco-c40-autonomous-boot-entropy-mob-2026-12-15) and persistent state.

The `20261215T022247Z-mob41-efi-mind01` run used exactly the same staged ISO and authenticated the modem first. The kernel learned six additional device ranges. The agent started and again reported six `NoNetwork` failures. See [the WCN comparison](100005-MOB-0041-poco-c40-own-wifi.md#verified-modem-before-one-live-boot-and-isolated-storage-tests-2026-12-15) for the hardware limits.

## Related

- [Phone cycle](100005-MOB-0029-poco-c40-test-cycle.md), [USB logs](100005-MOB-0031-poco-c40-log-over-usb.md), [agent policy](../docs/effector/policy.md), [volatile service state](../issues-done/205-KRN-0353-effector-state-on-a-live-boot.done).

## Station checks on 2026-12-15

On the separate a46b1313a Live bench, [three passive surveys](../issues-done/100005-MOB-0050-poco-repeated-survey.done) completed without a new modem start and [the channel 8 station started and stopped](../issues-done/100005-MOB-0051-poco-station-channel.done) on a second boot. [HTT receive](../issues-done/100005-MOB-0052-poco-htt-receive.done) reported an empty queue on a third boot. The timer returned the phone to fastboot each time. Both MIND Link and the retained log of each matching volume showed `NoNetwork`. No association, DHCP lease, HTTPS registration, heartbeat or update on the handset.

## Follow-up on 2026-12-15

The earlier unsupported check was at 91ebb8029. [Discovery](100005-MOB-0055-poco-discovery.md) now reports no-source on AArch64 QEMU Live and a verified signed offer on the x86-64 fixture. The [RAM-only handset run](../issues-done/100005-MOB-0059-poco-staged-sd.done) confirmed the native microSD first-sector read and [two local HTT peer IDs](../issues-done/100005-MOB-0058-poco-peer.done). The agent started and reported NoNetwork. Association, data transfer, DHCP, a pinned handset session and persistent trial confirmation remain open.

## Wired handset evidence (2026-12-15)

The [USB run](../issues-done/100005-MOB-0060-poco-usb-net.done) reached the live Effector server. The physical POCO received the exact update check and replied no-source as required on the Live profile. The agent also returned the ring log with a matching digest. In mob61-01 the phone checked the local signed stable catalog over the same wire, reporting offer 2 to Live version 0 with no download. The first session pin verified at 4.271 s and registration was accepted at 4.342 s. The relay counted 473 frames from the handset and 479 back with no invalid, refused or overflow frames. The separate [removable trial](../issues-done/100005-MOB-0061-poco-sd-trial.done) tracks actual installation. Wireless association remains open.

The [physical SD results](../issues-done/100005-MOB-0061-poco-sd-trial.done) supersede the Live limitations for the wired bench. The same endpoint confirmed 3 A and 4 B with completed acknowledgements, including a 30-second queue and a 279-second execution. This depends on the EFF admission-time candidate for the short queue. Release 5 A missed the heartbeat deadline by design. Release 4 B reported the failure to the server and returned a verified ring. On [the enrolled card](../issues-done/100005-MOB-0063-poco-independent-boot.done) the handset also restarted into trial 8 A and returned to confirmed 7 B after 600 seconds offline without a PC boot handoff. The server accepted the fallback report at 18:38:41 UTC. The PC still supplies the network over USB. The heartbeat gap during synchronous work is tracked separately in requests-EFF.md.

## Host profile builder, 2026-12-17

The agent's parser now checks the private address of a direct LAN
listener. The standalone Live helper must compile the same direct
module and SHA-256 implementation as the agent. Check that an invalid
listener is rejected by the real parser and a donor's valid listener is
absent from both the normalized Live endpoint and the network policy.
The Live profile still has no donor identity or listener.

## Paired station check, 2026-12-20 UTC

A108 and B109 each confirmed the alternate on-disk slot and returned
the final acknowledgement over USB. The observer recovered a dropped
HTTPS request on B109 using the existing operation ID. No new update
was submitted during recovery. The [paired device record](../docs/boards/poco-c40-wifi.md)
separates delivery and wireless acceptance. A wireless trial requires a
card 2 lease, route and accepted heartbeat without USB during that trial.

[A110](../docs/boards/poco-c40-wifi.md#a110-association-dhcp-and-a-stale-route-2026-12-20-utc)
received a real Wi-Fi lease but the driver stopped before USB was
withdrawn. Reject the stale route in the updater. Require fresh
keys and a lease after a station stop, restart or loss.

The updater tests at ee8884479 passed 12 cases. Replaying the A110 journal up to USB restoration rejected the stale card 2 route. The full journal passed the card 0 check.

[A114](../docs/boards/poco-c40-wifi.md#a114-first-wireless-effector-log-and-loss-under-traffic-2026-12-20-utc)
returned a fresh Effector ring over Wi-Fi with USB networking down.
A second check failed. USB took priority again. Sustained management,
a wireless signed trial and physical cable removal remain outstanding.

## Two handovers on B115, 2026-12-20 UTC

[Four new Effector rings](../docs/boards/poco-c40-wifi.md#b115-repeatable-wireless-log-collection-2026-12-20-utc)
passed the Wi-Fi route check over two intervals. USB regained priority
both times. The gateway also admitted a wireless update check. The
[old catalog](100005-MOB-0055-poco-discovery.md) was correctly refused.
The signed B115 trial was delivered over USB. Wireless activation
and testing with the physical cable removed remain open.

## Long USB session, 2026-12-22 UTC

`e88bc3873` checks a same-boot Effector ring receipt after rollover.
All 15 cases in `tools/jr510_uboot/test_effector_update.py` passed on
LEG9. The [live USB preflight](../docs/boards/poco-c40-wifi.md#b115-after-the-ring-wrapped-2026-12-22-utc)
confirmed the source B115 without a restart. No package was sent
in that check. Card 2 did not take over during the brief relay restart.

## Signed A116 over USB, 2026-12-22 UTC

The [A116 record](../docs/boards/poco-c40-wifi.md#wi-fi-15-station-and-paired-clients-2026-12-22-utc) covers the upgrade, QEMU rollback checks, a normal
restart and four fresh wireless log transfers after restart. A signed
wireless transfer and physical disconnect remain open. The enrolled
profile denies standalone reboot. New test cards may opt in with
`--allow-reboot` independently of `--allow-install` (d4187fa05).
On LEG9 the 8 live card, 15 update and 16 policy host tests passed.

### B117 (2026-12-22 UTC)

The [paired trial](../docs/boards/poco-c40-wifi.md#b117-wireless-transfer-and-usb-confirmation-2026-12-22-utc) transferred the signed package over Wi-Fi. Authentication exhausted its retries after reboot. The next survey stopped WCN. USB recovered the trial with fallback A116. Wireless confirmation remains open.

### B119 (2026-12-22 UTC)

A118 confirmed over USB, then B119 was delivered, rebooted and confirmed entirely over Wi-Fi in 864 seconds. The separate positive catalog check is still open.

[Journal, scope and limitations](../docs/boards/poco-c40-wifi.md#b119-confirmed-over-wi-fi-2026-12-22-utc).

### A120 through A122 (2026-12-22 UTC)

On B121 a wireless log completed, the next timed out returning the result, and a USB log succeeded on the same boot. The A122 USB update used the existing update permission. No separate reboot or change to owner policy.

[Signed trials, interrupted transfers and limits](../docs/boards/poco-c40-wifi.md#poco-a120-and-b121-2026-12-22-utc).

## A124 and the separate restart rule (2026-12-23 UTC)

Effector confirmed A124 via USB with B123 as fallback. The first new
heartbeat did not advertise standalone reboot. The owner can now set or
remove that rule in the [key menu](100005-MOB-0062-poco-key-menu.md).
The catalog offer remains open. See the later A124 restart check below.

[Handset evidence](../docs/boards/poco-c40-wifi.md#a124-via-usb-and-the-local-reboot-permission-2026-12-23-utc).

### Finding the checked boot log (2026-12-23 UTC)

After a long run, a new update may need the initial confirmed boot
record. `30dd8262b` prints the post-restart log collection ID after a
successful check. The update operation ID remains the one used for
`--resume`. A missing receipt never relaxes the checks for the next
upload. All 29 update and link observer tests passed on LEG9.

[Read-only replay on the A124 bench](../docs/boards/poco-c40-wifi.md#recovering-the-a124-boot-receipt).

### Owner confirmed the reboot rule (2026-12-23 UTC)

On A124 the key menu saved the rule and the gateway acknowledged five
rules. The endpoint advertised standalone reboot after the USB cable
returned, with the same boot ID. A separate, unforced reboot then
completed over USB. The same agent returned in 57.159 s with a new
boot ID, the grant still enabled and confirmed A124 still selected.
[Standalone reboot and delayed lease](../docs/boards/poco-c40-wifi.md#a124-standalone-reboot-and-delayed-wireless-lease).
[A124 handset evidence](../docs/boards/poco-c40-wifi.md#a124-after-physical-usb-removal-and-local-reboot-consent).

### B125, 2026-12-24 UTC

Effector confirmed B125 with A124 as fallback. The separate reboot permission persisted. The agent contacted the server with the USB relay paused but the requested ring timed out. A fresh ring returned after wired recovery. [Handset run](../docs/boards/poco-c40-wifi.md#a124-on-standby-and-b125-over-usb-2026-12-24-utc).

### A126 and B127, 2026-12-24 UTC

[A126 and B127 on the handset](../docs/boards/poco-c40-wifi.md#a126-and-b127-usb-and-wi-fi-2026-12-24-utc). Both paired versions confirmed via USB. Both returned three new logs per Wi-Fi interval twice and restored USB priority. B127 isolated 60 lost replies between WLAN and the stack in ten minutes. Saved association only.

### A128, 2026-12-24 UTC

[A128 on the handset](../docs/boards/poco-c40-wifi.md#a128-deferred-data-completion-2026-12-24-utc). The signed upgrade used USB. Both wireless trials delivered three fresh logs and returned to USB with the same boot ID.

### B129, 2026-12-24 UTC

[B129 on the handset](../docs/boards/poco-c40-wifi.md#b129-paired-timing-baseline-2026-12-24-utc). USB confirmed B129. A wireless log arrived but the next heartbeat timed out. A separate wireless log request expired. Both switches recovered to USB without changing the boot ID.

### A130, 2026-12-24 UTC

[A130 journals](../docs/boards/poco-c40-wifi.md#a130-usb-recovery-and-late-completions-2026-12-24-utc). USB reboot worked four times and card 0 returned after both pauses. A successful wireless log was followed by a data timeout.

### B131 and A132, 2026-12-24 UTC

[Handset evidence](../docs/boards/poco-c40-wifi.md#b131-and-a132-wireless-handovers-2026-12-24-utc). A132 retained B131. Three handovers returned to USB. The last wireless operation timed out. Discovery of a fresh signed catalog remains untested.

### B133 to B135, 2026-12-24 UTC

[Handset evidence](../docs/boards/poco-c40-wifi.md#b135-on-sd56-one-wait-after-m2-loss-2026-12-24-utc) and [A134 comparison](../docs/boards/poco-c40-wifi.md#a134-on-sd56-two-handovers-2026-12-24-utc). The standalone USB reboot worked on both B133 and A134. The USB update to B135 retained A134. A fresh log arrived over Wi-Fi and USB priority returned on the same boot. A fresh owner-signed catalog is still required for discovery.

### A136 after standby, 2026-12-25 UTC

[Third relay pause](../docs/boards/poco-c40-wifi.md#a136-third-relay-pause-after-standby-2026-12-25-utc). The retry of the same signed package confirmed A136 over USB. The first failure is under 100005-MOB-0089. No catalog was offered in this run.

### A142 on SD56, 2026-12-25 UTC

[Paired TLS handovers](../docs/boards/poco-c40-wifi.md#b141-and-a142-on-sd56-paired-tls-handovers-2026-12-25-utc). The server accepted all nine wireless log completions once. One heartbeat receive deadline remained. Discovery of a fresh signed offer over Wi-Fi remains open.
