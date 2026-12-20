# 100005-MOB-0085 — Touch selection and credential recovery on POCO Wi-Fi

**Type:** defect · **Owner:** MOB · **Priority:** P1 · **Status:** in progress · **Blocked by:** hardware acceptance · **Roadmap:** H / 100005 · **Constitution:** MC-2.3, MC-11.9, MC-12.1, MC-12.3

## Problem

On A98 the owner reported delayed selection, no way to correct a saved password after leaving, and a need to inspect what the small keyboard typed. The station can store a key before a join succeeds. A disconnect does not clear that key.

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

## Paired comparison after A112

Bring the event-driven wait from 1ed57ea58 into the next station
trial to match the client tested with QEMU. Check actual touch
latency independently on the handset. The key persistence change
in NET-0128 is separate.
