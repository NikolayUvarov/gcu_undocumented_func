# 100005-MOB-0057 — POCO C40 host-managed station behind wlanfm

**Type:** driver · **Owner:** MOB, delegated NET station boundary only · **Priority:** P1 · **Status:** in progress · **Blocked by:** 100005-MOB-0052 and device transport for handset evidence · **Roadmap:** H / 100005 · **Constitution:** MC-2.3, MC-11.9, MC-12.1, MC-12.3, MC-12.4

## Problem

The WCN3990 survey hears access points. The old interface assigned the handshake to firmware. The radio needs a host supplicant and explicit peer and key completion before a station can use its data path.

## Plan

Keep the selection, country and passphrase at wlan. Use the NET dot11 and wpa implementations inside the radio for an explicitly selected WPA2-PSK CCMP peer. Test the association and key completion path against the local test access point before enabling device transport.

## Acceptance criteria

- Require a matching scanned BSS on an allowed channel. No association for unsupported security.
- Complete open-system authentication, association and the WPA2 exchange for that peer. No link before the pairwise and group installations and successful reply.
- Handle denial, timeout, rekey, leave, failed cleanup and fresh rejoin. Retire keys when the session ends.
- Connect the checked path to real WMI and HTT with station-only grants. Confirm data, DHCP and a pinned Effector session on POCO. Keep passive Live builds passive until then.

## Related

[NET request](requests-NET.md), [receive diagnostics](100005-MOB-0052-poco-htt-receive.md), [radio](../idl/wlanfm.wit).
