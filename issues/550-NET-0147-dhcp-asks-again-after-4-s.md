# 550-NET-0147 — A DHCP discovery with no answer is repeated after 4 s

**Type:** improvement (`netstack`) · **Owner:** `NET` (numbered by it, written by `DRV`: `DRV/2026-12-31T1731Z-NET-two-waits-and-the-discover-yes.md` on `internal-dev-messages`) · **Priority:** P2 · **Status:** in progress (2026-12-31) · **Blocked by:** — · **Roadmap:** 550 · **Constitution:** MC-12.1, MC-12.3

## Problem

A card whose first DISCOVER gets no answer has no address for 10 s: smoltcp 0.14 repeats it after 10 s, and at that same distance each time after.

**Measured** on the Orange Pi 4 Pro (A733, `aic8800`) on 2026-12-31, one 2.4 GHz access point, the time from `netstack`'s "LINK UP" to its "DHCP" or "BACK ON ITS NETWORK" line:

| Image | Joins at 2.4 GHz | First DISCOVER answered | Else the address came after |
|---|---|---|---|
| RI1, 10 s as smoltcp has it | 6 | 3, within 0.13 s | 10.04, 10.05 and 10.08 s |
| RI2 and RI3, a bench value of 3 s | 5 | 3, within 0.05 s | 3.05 and 3.08 s |

At 5 GHz the first one was answered in 4 joins of 4. A person sees it as "joined, but no network": a script that waited 15 s from the join's start gave up.

**Why the first DISCOVER is lost at 2.4 GHz is not known.** On the same link 2200 pings of 1400 bytes lost none. The shorter repeat hides the loss, it does not mend it.

## Plan

1. `netstack` sets `discover_timeout` to 4 s, the first delay that RFC 2131 (4.1) suggests. smoltcp keeps the same distance for every repeat, so a network with no server gets a broadcast every 4 s. NET accepts that.
2. `initial_request_timeout` stays at 5 s.
3. The slow build of `wlansim` leaves its first DISCOVER without an answer and logs when the station asks again. The suite `slowradio`, which the `net` suite holds, checks the time.

## Acceptance criteria

- [x] QEMU x86-64: the DISCOVER comes again 4 s after the first one, and the card has its lease (`slowradio`, 2026-12-31: again after 4002 ms, with its lease).
- [ ] The gate's group "x86: network, TLS and Effector".

## Related

[205-DRV-0192](https://github.com/NikolayUvarov/gcu_undocumented_func/tree/claude/205-DRV-0192-the-a733s-radio-by-its-interrupt) (the board runs were made for it); [000-NET-0050](000-NET-0050-dhcp-sends-the-machines-name.md) (the client's other options); [205-DRV-0141](../issues-done/205-DRV-0141-the-a733s-aic8800-wi-fi.done) (the radio).
