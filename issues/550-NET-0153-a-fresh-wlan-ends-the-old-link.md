# 550-NET-0153 — A `wlan` started anew ends the link that the radio still holds

**Type:** service · **Owner:** `NET` · **Priority:** P2 · **Status:** in progress (2027-01-01) · **Blocked by:** — · **Roadmap:** 550 · **Constitution:** MC-6.2, MC-12.3

**Found by:** DRV on the Orange Pi 4 Pro, 2027-01-01 (205-NET-0149's runs, `wlan` killed under traffic at 5 GHz).

## Problem

A FullMAC radio's firmware keeps its link by itself. When `wlan` ends and `init` starts it again, the new station begins with no network, and `Station::leave` calls the radio only when it is joined or joining. So `wifi leave` says nothing and does nothing: the radio stays on the network that the user wants to be off, until the next join or the next boot. The stack has no card then, so no frame passes, but the machine is still seen on the air and by the access point.

`aic8800` answered `busy` to a country and to a join as long as the former link stood, so there was no Wi-Fi until the next boot. DRV mended that in the driver (205-DRV-0200).

## What changes

`wlanfm.wit`'s `info` names the channel the radio is joined on. A station that is just begun asks the radio to leave if that is not 0, and the log says so: `THE RADIO WAS JOINED ON CHANNEL 36 FOR A STATION THAT ENDED: LEFT`. A radio that is not joined is not asked. The automatic join of a remembered network then begins as at boot; a network joined without `--remember` is gone with the service, as before.

A SoftMAC radio has no link of its own, so nothing changes there.

## Acceptance criteria

- [x] Host: a fresh station ends the link of one that ended, asks a radio without one nothing, and takes the radio's word of it as nothing new (`tests/wlan_fullmac_host.rs`).
- [ ] QEMU: `net` and `slowradio` pass (their radio is a SoftMAC one, so they show only that nothing else changed).
- [ ] On a board with a FullMAC radio: `wlan` killed while joined with and without `--remember`. In the first case it is joined again, in the second the access point no longer has it (DRV, the A733; MOB, the H5).

## Related

[801-NET-0084](../issues-done/801-NET-0084-the-station-joins-again-the-network-a-client-gave-it.done), 205-DRV-0200, 205-NET-0149.
