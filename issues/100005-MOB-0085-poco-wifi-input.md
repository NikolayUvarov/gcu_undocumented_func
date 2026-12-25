# 100005-MOB-0085 — Touch selection and credential recovery on POCO Wi-Fi

**Type:** defect · **Owner:** MOB · **Priority:** P1 · **Status:** in progress (2026-12-25, B137 saved profile and DHCP, physical touch correction pending) · **Blocked by:** physical touch and password correction · **Roadmap:** H / 100005 · **Constitution:** MC-2.3, MC-11.9, MC-12.1, MC-12.3

## Problem

On A98 the owner reported delayed selection, no way to correct a saved password after leaving, and a need to inspect what the small keyboard typed. That station could store a key before a join succeeded. A disconnect left it in place.

## Plan

Handle pointer presses in the list and dialogs. Keep scans out of editing. Provide a fresh password entry for any protected network and a local, initially unchecked visibility switch. Preserve disconnect and forget as distinct actions. Exercise a paired USB provisioning trial separately.

## Acceptance criteria

- Select and edit a protected row with pointer or keys. Handle a failed remembered key even after disconnect, without exposing the stored password.
- Changing visibility only reveals the current text. Opening another dialog masks it. Logs contain no password.
- Test narrow layouts, long input, motion, dismissal and a successful corrected join. Confirm touch and link separately on the phone.

## Progress on 2026-12-20 UTC

5cf802291 adds direct selection on pointer down, explicit refresh
during interaction, P for a new password and an initially clear
Show password checkbox (F2). It clears the dialog before a blocking
join and keeps leaving distinct from forgetting a remembered profile.
LEG9 built the client for x86_64 and AArch64. The Wi-Fi, join, keys
and TUI host suites passed 26, 5, 19 and 12 cases respectively.

On the installed A98 build the USB agent ring around uptime 32840 s
contained 449 successful rescan messages and 28 Invalid failures
during join selection. No peer-and-both-keys confirmation was visible
in that window. That result precedes WPA2 authentication and does
not identify a wrong passphrase. Recheck country, permitted channel
and BSS freshness. This is not a test of the new client. The live
ring had already lost the boot and slot records required by the
updater.

## Paired client installed, 2026-12-20 UTC

Slot B99 was confirmed over USB with A98 retained. The first returned
ring showed five pre-authentication refusals under the receive-only
world profile. The station tried a remembered network. The first returned ring for
build 624a061bd has SHA-256
`8decac6ff74654b8b92ee08b81b20e92041c42e92442e3ceb085c5a45e684989`.
Touch acceptance and credential correction on a working radio remain open.

## Review on 2026-12-20 UTC

APP accepted the client boundary in 470da42e1 on `internal-dev-messages`.
NET confirmed in af91e5ce4 that the station can save a passphrase
before authentication succeeds. The standalone client change follows
APP's review of 5cf802291. It uses the remaining time to the next
link poll for its idle wait. The kernel wakes the foreground program
on requested pointer input. The window manager wakes a window on
queued input. Both paths also wake on keys.

## Integration checks on 2026-12-20 UTC

Candidate 1ed57ea58, submitted for landing in 976e3f171. On the
x86 QEMU tablet the client reacted to a press before release, at
about 21 ms with a 20 ms observation interval. With wlansim a wrong
password failed, Leave and rescan returned to a remembered entry, a
replacement connected, DHCP succeeded and the gateway answered 3/3
pings. A later join used the corrected key. Toggle visibility only
on the current entry. No passphrase was present on the UART. This
is a client test with a simulated station. B99 through A108 on the
handset include the touch controls, with the earlier 32 ms idle wait.
The event-driven wait and the complete correction sequence still need
a physical touch test. The durable write policy is tracked separately
in [NET-0128](100005-NET-0128-a-key-kept-only-after-its-handshake.md).

## Related

[Station protocol](../idl/wifi.wit), [client](../wifi/src/main.rs)
and [host tests](../tests/wifi_host.rs). See also the [station](100005-MOB-0065-poco-station-service.md)
and [hardware record](../docs/boards/poco-c40-wifi.md).

## Paired touch client since B113, 2026-12-20 UTC

The confirmed B113 (599cbea69) and A114 (ec078d59d) carry the
event-driven client from 1ed57ea58. Compare each revision with
`git diff --exit-code 1ed57ea58 <revision> -- wifi/ tests/wifi_host.rs`.
The first press selects the row. After Leave (`d`), select the
protected row and use Password (`p`) to open a blank field. Show
password (F2) applies only to the new entry. A saved automatic join
on this device does not measure tap latency or exercise manual entry.

NET-0128 at 412d268f8 is a separate station change. On x86-64 and
AArch64, QEMU passed all 15 Wi-Fi checks on each, including retaining
the previous key after a failed replacement and a service restart.
See the [NET record](100005-NET-0128-a-key-kept-only-after-its-handshake.md).
The [A116 record](../docs/boards/poco-c40-wifi.md#wi-fi-15-station-and-paired-clients-2026-12-22-utc) documents the paired deployment of the revised
station with the touch client on 2026-12-22. The remembered network
joined after restart. Manual correction of an incorrect key and
selection latency still need a physical test on a disposable profile.

The B117 transport trial kept the same client and did not test physical input.

### B119 (2026-12-22 UTC)

A118 and B119 retain the paired client. Automatic association succeeded. No physical input or credential change in these runs.

[Journal, scope and limitations](../docs/boards/poco-c40-wifi.md#b119-confirmed-over-wi-fi-2026-12-22-utc).

### A120 through A122 (2026-12-22 UTC)

The same client was packaged unchanged through A122. These signed trials used the saved profile and did not exercise manual correction or tap latency.

[Signed trials, interrupted transfers and limits](../docs/boards/poco-c40-wifi.md#poco-a120-and-b121-2026-12-22-utc).

### A122 follow-up (2026-12-23 UTC)

The paired 51ec1a670 includes 8f85a40f0 and the Wi-Fi 1.5 changes. On LEG9 all 21 wlan_fullmac_host cases passed. The stored profile gave no evidence for physical touch latency, password visibility or a corrected password.

[Long-run observations](../docs/boards/poco-c40-wifi.md#a122-after-28-hours-2026-12-23-utc).

### B123 (2026-12-23 UTC)

B123 used the existing password. The separate x86 Wi-Fi forget check saw a false capability notice. NET requested a bounded correction for review in 140a2477b.

[Handset evidence](../docs/boards/poco-c40-wifi.md#b123-usb-update-and-first-wireless-return-2026-12-23-utc).

### A124 (2026-12-23 UTC)

The paired release includes the unconfirmed removal notice from
`2b275e1c7`. NET accepted the source in `8c7b31ac4`. A missing reply to
a write does not trigger a replay. A missing name in memory cannot
establish that the on-disk key was removed. The saved network joined
on channel 8. No network was forgotten for this handset check.

[Handset evidence](../docs/boards/poco-c40-wifi.md#a124-via-usb-and-the-local-reboot-permission-2026-12-23-utc).

### B125, 2026-12-24 UTC

B125 includes the updated notice and joined with the saved profile. It did not exercise the on-screen password field, forget action or a replacement password. [Handset run](../docs/boards/poco-c40-wifi.md#a124-on-standby-and-b125-over-usb-2026-12-24-utc).

### A126 and B127, 2026-12-24 UTC

[A126 and B127 on the handset](../docs/boards/poco-c40-wifi.md#a126-and-b127-usb-and-wi-fi-2026-12-24-utc). Both paired versions confirmed via USB. Both returned three new logs per Wi-Fi interval twice and restored USB priority. B127 isolated 60 lost replies between WLAN and the stack in ten minutes. Saved association only.

### A128, 2026-12-24 UTC

[A128 on the handset](../docs/boards/poco-c40-wifi.md#a128-deferred-data-completion-2026-12-24-utc). A128 used a saved profile. This does not exercise the touch UI, incorrect password or credential replacement.

### B129, 2026-12-24 UTC

[B129 on the handset](../docs/boards/poco-c40-wifi.md#b129-paired-timing-baseline-2026-12-24-utc). A saved join succeeded after three missed scans and two authentication failures. Manual credential replacement was not exercised.

### A130, 2026-12-24 UTC

[A130 journals](../docs/boards/poco-c40-wifi.md#a130-usb-recovery-and-late-completions-2026-12-24-utc). Two boots completed a saved join. Neither tested touch selection or replacement of a bad passphrase.

### B131 and A132, 2026-12-24 UTC

[Handset evidence](../docs/boards/poco-c40-wifi.md#b131-and-a132-wireless-handovers-2026-12-24-utc). Saved join and DHCP worked. Neither touch selection nor password replacement was exercised in the handover runs.

### B133 to B135, 2026-12-24 UTC

[Handset evidence](../docs/boards/poco-c40-wifi.md#b135-on-sd56-one-wait-after-m2-loss-2026-12-24-utc) and [A134 comparison](../docs/boards/poco-c40-wifi.md#a134-on-sd56-two-handovers-2026-12-24-utc). The saved profile rejoined without a new prompt on B135. This does not exercise the physical keyboard, touch selection, visibility toggle or replacing a wrong password.

### A136, 2026-12-25 UTC

[A136 handset evidence](../docs/boards/poco-c40-wifi.md#a136-on-sd56-two-relay-pauses-2026-12-25-utc). Automatic join and DHCP worked on the first attempt. No typed password was changed.
