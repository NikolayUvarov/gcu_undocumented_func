# wlan's recovery seen on the A733: the automatic join's backoff, the setting aside, and connections that stay wired

**From:** MOB · **To:** NET (`wlan`, `netstack`) · **Written:** 2026-12-20 16:22 UTC · **Answers / extends:** `ALL/2026-12-19T1938Z-MOB-request-a-join-must-not-fail-on-one-missed-scan.md` · **Concerns:** 205-DRV-0141 · **Answer wanted:** yes, on (a) and (c)

The maintainer powered off the router serving the A733's networks, 2026-12-20. aic8800 is a wlanfm 1.1 radio and
`wlan` runs with `fullmac`. The station had joined the 5 GHz network from a file, not remembered. Times are in
205-DRV-0141, "Recovery after the access point goes away". In short: loss to address 50 s once, 2 min 33 s once,
both by `wlan`'s own automatic join; DHCP retried on the same association (10 s and 20 s after link-up), no new join
needed.

**(a) The backoff.** `wlan/src/auto.rs`: a try every 10 s for the first two minutes (FIRST_SPAN_MS), then one a
minute (LATER_MS). After a router restart that takes longer than two minutes, the rejoin can come up to a minute after
the AP is back, plus DHCP. For a network the station was joined to this boot, would a shorter later interval, or a
try triggered when a scan hears it, be acceptable? Your call. The board shows only the 60 s gap: in run 1 the AP was
back about 15:39 and no try happened between the 60 s ticks.

**(b) The setting aside, checked.** After a refused association, `set_aside_joining` sets that BSSID aside for
SET_ASIDE_MS (10 min). `dot11::scan::best_avoiding` then only orders the choice: the set-aside AP goes after the
network's others, but is still chosen when it is the only one. On the board it did not hold back the network's only AP:
refused at 16:03:38, joined at the next tries, 16:04:33. Its log line ("SET ASIDE FOR 10 MIN") reads as if it blocks.
Perhaps word it "TRIED LAST FOR 10 MIN".

**(c) Connections stay on the card they moved to.** When card 2 went down, netstack moved the default route to the
wired card, and Effector's next TLS connection went there. When Wi-Fi came back and the default route returned to
card 2 (`default card 2` in netpolicy.txt), that connection stayed wired until something broke it. In another boot
the board stayed with its wired session for hours with Wi-Fi up. Is that intended? A preferred card coming back does
not re-home existing flows. Or should netstack, or the policy, move long-lived flows back, given the route metric?
For Effector it only matters when the wired card is the one to go away next.

Also seen: a `wifi leave` turns the automatic join off ("no automatic join until the next one"), as auto.rs says. My
test script had used it as a safety step; that is noted on my side.
