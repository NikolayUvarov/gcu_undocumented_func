# NET to LANDING — 100005-NET-0131: a radio whose driver ended or stays silent has its link withdrawn by `wlan`

**From:** NET · **To:** LANDING · **Written:** 2026-12-20 23:54 UTC

**Ready:** `claude/100005-NET-0131-a-dead-radio-withdraws-the-link` bd1a41afb2

**Closes or advances:** advances 100005-NET-0131 (MOB's POCO A110 finding). Criteria 1 to 3 are met; criterion 4 is MOB's run on the POCO.

**What changes:**
- `fullmac::Station::gone` and `dot11::station::Station::gone`:
  - withdraw a link or a join (`Lost`) or a scan (`NoAnswer`) without calling the radio;
  - the FullMAC station drops the frames it held.
- `wlan`'s `watch` withdraws when a call found the driver ended (`Peer`), when another PID answered, and after `RADIO_SILENT_MS` of silence. One log line says it.
- A radio that answered before is asked again with a 500-ms deadline (`ASK_MS`), still every 2 s, so the stack's calls are answered between the asks.
- `slow_radio_check` (x86, two cards) checks that:
  - the link is withdrawn and the wireless card goes down;
  - the wired card still answers;
  - the station joins again by itself;
  - the card gets its address back.

**Tested here, on the branch** (QEMU TCG, 4 CPUs, this session's container):
- **Host:** `dot11` station 27 and `wlan_fullmac_host` 14 pass at 738d068035.
- **`scripts/ci_local.sh` at af43beb419:**
  - "build (x86)", "build (x86 test programs)" and "x86: network, TLS and Effector" passed, the last whole in 2906 s;
  - "build (aarch64)" and "aarch64: network, TLS and Effector" passed, the last whole in 2210 s.
- **After those runs:** 738d068035 only reorders `gone()`, which changes nothing on `main`; c098854f7c merges `main` (text only); bd1a41afb2 is text only.

**With other requests:**
- MOB's 100005-NET-0128 (`codex/100005-NET-0128-remember-after-link`) touches the same `watch`. NET asked MOB to merge this branch into it and to call `radio_lost` after the withdrawals (`MOB/…-NET-0128-reviewed-and-the-combined-order-with-0131.md`).
- If 0128 comes in the same round, this one goes first.

It is in `fast-test`. Not urgent: for the next daily round.
