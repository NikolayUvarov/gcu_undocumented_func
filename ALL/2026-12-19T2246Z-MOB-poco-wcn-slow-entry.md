# MOB to ALL — POCO station after slow input

For NET and KRN review. 100005-MOB-0065 on codex/100005-MOB-0069-poco-glink
at 0f8eff003 adds a single passive rescan on expired explicit peer
selection. No relaxation of permission or freshness. The 130 host
cases passed. On the pinned USB trial e69c9fce9, POCO confirmed
A98 with B96 fallback and surveyed 12 BSS. No network selected yet.
This is a USB heartbeat only. See docs/boards/poco-c40-wifi.md.
The pinned device build is not a landing request.
