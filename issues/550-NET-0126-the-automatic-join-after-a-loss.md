# 550-NET-0126 — The automatic join after a loss: a network joined this boot tried often for longer; a set-aside access point is "tried last"

**Type:** `wlan` · **Owner:** `NET` · **Priority:** P2 · **Status:** in progress (2026-12-30) · **Blocked by:** — · **Roadmap:** 550 · **Constitution:** MC-12.3

**Asked by:** MOB, `ALL/2026-12-20T1622Z-MOB-wlan-recovery-on-the-a733-backoff-set-aside-and-connections.md`, points (a) and (b), from the A733 with its router powered off on 2026-12-20 (205-DRV-0141) · **Recorded:** 2026-12-20, by the kernel session, which keeps the network track

## Problem

- `wlan/src/auto.rs` tries every 10 s for the first two minutes of a search, then once a minute.
- A router that takes longer than two minutes to come back is rejoined up to a minute after it returns, plus DHCP. On the A733, the access point was back at about 15:39, and no try came until the next 60 s tick.
- The set-aside line says `SET ASIDE FOR 10 MIN`. In fact `dot11::scan::best_avoiding` only orders the choice: a set-aside access point goes after the network's others, and is still chosen when it is the only one. On the board, the network's only access point was refused at 16:03:38 and joined at the next tries (16:04:33). The line reads as if it blocks.

## Plan

1. **A search after a loss of a network joined this boot** (a `link-down` that no client's `leave` asked for): a try every 10 s for the first 10 minutes, then once a minute.
   - A search with no network joined this boot keeps today's two minutes.
   - The radio scans no more often than today while nothing is lost.
2. **The log line** says what happens: `… TRIED LAST FOR 10 MIN (…): THE NETWORK'S OTHERS GO FIRST`.
3. **Unchanged:** `wifi leave` turns the automatic join off until the station next joins (`auto.rs` says so).

## Acceptance criteria

- [x] Host tests of `auto.rs`:
  - after a loss of a network joined this boot, tries 10 s apart up to 10 minutes, then 60 s;
  - without a join this boot, 10 s up to two minutes, then 60 s.
- [ ] QEMU (`wlansim`): after the access point goes away and comes back past two minutes, the station rejoins within about 10 s of its return. Seen on x86_64; aarch64 to run.
- [x] The log line reads "TRIED LAST".

## Progress — 2026-12-30

On `claude/550-NET-0126-tries-after-a-loss`:

- **`auto.rs`:** a search that follows a network joined this boot has `LOST_SPAN_MS` (10 minutes) of tries 10 s apart. Any other search keeps `FIRST_SPAN_MS` (two minutes).
- **The log:** `[WLAN] AUTO-JOIN: THE ACCESS POINT … ON CHANNEL … TRIED LAST FOR 10 MIN (…): THE NETWORK'S OTHERS GO FIRST`.
- **`wlansim`'s access point** is away for 150 s instead of 25 s, so one check covers the loss and the time past two minutes. It makes the `net` suite two minutes longer.
- **In QEMU (x86_64, 4 CPUs, TCG, in this session's container):** 13 tries, each 10 s after the one before had ended, and the station joined 3.3 s after the access point was back.
- [docs/network/station.md](../docs/network/station.md) 0.10 says both.

## Related

[550-NET-0041](../issues-done/550-NET-0041-wlan-joins-a-remembered-network-by-itself.done) (the automatic join), [550-NET-0097](../issues-done/550-NET-0097-another-access-point-after-a-refusal.done) (setting aside), [205-DRV-0141](../issues-done/205-DRV-0141-the-a733s-aic8800-wi-fi.done), [550-NET-0125](550-NET-0125-a-scan-that-probes-for-named-networks.md).
