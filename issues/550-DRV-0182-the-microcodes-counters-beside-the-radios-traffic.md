# 550-DRV-0182 — `bcm_wifi` logs the microcode's counters beside the radio's traffic

**Type:** driver · **Owner:** `DRV` · **Priority:** P2 · **Status:** in progress (2026-12-31: made, host-tested, read on the MacBook Pro) · **Blocked by:** — · **Main task:** [550](550-network-on-real-hardware.md), through [550-DRV-0029](550-DRV-0029-bcm4331-receives-ofdm.md) · **Constitution:** MC-11.4, MC-12.1

## Problem

The MacBook Pro's radio has deaf spells: for minutes most of the access point's beacons are missed, though those heard come at −47 dBm. `bcm_wifi` logs how many were missed and nothing that says why. Two causes would look the same in that log: air full of something else, and a receiver that hears nothing.

**2026-12-31, two spells or one long one.** Release 202612310219 missed most beacons from 105 s after its start to the end of the log at 485 s. The next release, started about 02:40 UTC, missed them from its first count at 28 s to 328 s. After 328 s, with nothing changed, no period had a loss to log. From 650 s on a bench build logged every period: 89 to 98 beacons of the 97 due. No scan ran. The USB disk's traffic does not go with it: 10 to 6,200 transfers a minute in deaf minutes.

**Bluetooth beside it is not the cause.** The radio shares its front end with the Bluetooth controller, so the controller was taken in turns of 62 s on 2026-12-31, 02:50 to 03:02 UTC, with every period logged: brought up by `bt_hci` and left idle, 92% to 95% of the beacons were heard; reset and left alone, 92% to 97%. The deaf minutes, about 02:24 to 02:45 UTC, ended before that. An inquiry or a connection beside the radio was not tried.

**2026-12-31, five spells in 4.4 hours, with the counters.** In four of them the receiver begins as many frames, hears as many beacons of other networks and gets as many acknowledgements as between them. Three begin within a minute of the time when a neighbour's beacon, drifting, meets the access point's; the fourth lies where another neighbour's does. So beacons collide in the air, and the radio is not deaf. The fifth is of another kind and stays unexplained. No cure is needed: no data frame was lost in any.

## Plan

- The microcode keeps counters in shared memory: frames begun, false starts, bad headers, beacons, waits for an answer, overflows. `bcm_wifi/src/microcode.rs` names those used and where they lie, and sums them over a period. They are 16 bits wide and are taken once a second, so that none wraps unseen.
- Each period logged gets a line of them. The line that sums the periods without a loss gives their false starts on average, to compare with.
- The microcode's noise samples would be more direct. It gives none on this PHY (`0x7F` in every one, tried again with the station joined).

## Acceptance criteria

- [x] Host test (`tests/bcm_microcode_host.rs`): each counter from its place in a reading of the board, a counter that wraps, what was counted before the period left out.
- [x] The MacBook Pro: the counters agree with the driver's own over the same 10 s: beacons 89 and 89, bad FCS 156 and 156, acknowledgements 30 and 30 ([hwdocs](../hwdocs/bcm4331.md)).
- [x] The MacBook Pro: a deaf spell with the counters in the log, and what they say of it: the receiver hears as before, only the access point's beacons are missing ([hwdocs](../hwdocs/bcm4331.md), "Spells of missed beacons are not deafness").
- [ ] The x86 build and boot, and all host tests.

## Related

[550-DRV-0036](../issues-done/550-DRV-0036-the-radios-traffic-in-the-log.done) (the line it extends), [550-DRV-0028](../issues-done/550-DRV-0028-bcm4331-transmit-power.done).
