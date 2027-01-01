# 550-NET-0153 — A `wlan` started anew ends the link that the radio still holds

**Type:** service · **Owner:** `NET` · **Priority:** P2 · **Status:** in progress (2027-01-01) · **Blocked by:** — · **Roadmap:** 550 · **Constitution:** MC-6.2, MC-12.3

**Found by:** DRV on the Orange Pi 4 Pro, 2027-01-01 (205-NET-0149's runs, `wlan` killed under traffic at 5 GHz).

## Problem

A FullMAC radio's firmware keeps its link by itself. When `wlan` ends and `init` starts it again, the new station begins with no network, and `Station::leave` calls the radio only when it is joined or joining. So `wifi leave` says nothing and does nothing: the radio stays on the network that the user wants to be off, until the next join or the next boot. The stack has no card then, so no frame passes, but the machine is still seen on the air and by the access point.

`aic8800` answered `busy` to a country and to a join as long as the former link stood, so there was no Wi-Fi until the next boot. DRV mended that in the driver (205-DRV-0200).

## What changes

`wlanfm.wit`'s `info` names the channel the radio is joined on. A station that is just begun asks the radio to leave if that is not 0, and the log says so: `THE RADIO WAS JOINED ON CHANNEL 36 FOR A STATION THAT ENDED: LEFT`. A radio that is not joined is not asked. The automatic join of a remembered network then begins as at boot; a network joined without `--remember` is gone with the service, as before.

A SoftMAC radio has no link of its own, so nothing changes there.

**A line of the log beside it:** on a boot on trial `keystore` holds a network and cannot write it, and `wlan` said `NOT REMEMBERED: KEYSTORE REFUSED`, though it joined it again until the restart. It says `NOT REMEMBERED: KEYSTORE KEEPS IT FOR THIS BOOT ONLY` now (DRV's remark).

## Acceptance criteria

- [x] Host: a fresh station ends the link of one that ended, asks a radio without one nothing, and takes the radio's word of it as nothing new (`tests/wlan_fullmac_host.rs`).
- [x] QEMU: `net` with its slow radio passes (their radio is a SoftMAC one, so they show only that nothing else changed): "x86: network" on acc-1 and "aarch64: network above 4 GiB" on x32-128, c8b45eb50b, a trial tree, 2027-01-01.
- [x] On a board with a FullMAC radio: `wlan` killed while joined, with and without `--remember` (DRV, the Orange Pi 4 Pro, AIC8800D80, 5 GHz, each kill 0.7 s into a download, 2027-01-01; this `wlan` at 7f6c90dd40 on a tree of 205-NET-0146 to 0151, 205-DRV-0189 to 0201 and 000-KRN-0490 to 0492; the log of ring RI33-7, sha256 4848e84274f94426…):

| `wlan` killed | What followed |
|---|---|
| Joined, not remembered, once | `THE RADIO WAS JOINED ON CHANNEL 44 FOR A STATION THAT ENDED: LEFT` 6 ms after the kill; no join by itself, the address dropped after 30 s; the user's join went up |
| Remembered, three times | the same line after 6 to 9 ms; joined again at the first try, the stack had its card after 4.9, 4.9 and 4.2 s, address and connection kept |

  The access point's own list was not looked at: that the link ended is the radio's word. It agrees with 205-DRV-0200: the station's leave comes first, and the driver finds no link to end.

## Related

[801-NET-0084](../issues-done/801-NET-0084-the-station-joins-again-the-network-a-client-gave-it.done), 205-DRV-0200, 205-NET-0149.
