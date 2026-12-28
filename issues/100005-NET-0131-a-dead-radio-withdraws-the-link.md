# 100005-NET-0131 — A radio whose driver ended or stays silent has its link withdrawn by `wlan`

**Type:** `wlan`, `dot11` · **Owner:** `NET` · **Priority:** P1 · **Status:** in progress (2026-12-20) · **Blocked by:** — · **Roadmap:** H / 100005 · **Constitution:** MC-6.1, MC-6.3, MC-12.1

**Asked by:** MOB, `NET/2026-12-20T2032Z-MOB-poco-a110-stale-link-after-dhcp.md` and the section "Loss of a joined FullMAC provider on POCO A110" of `requests-NET.md` on `codex/100005-MOB-0069-poco-glink` (20eb305c91) · **Recorded:** 2026-12-20, by the kernel session, which keeps the network track

## Problem

- On the POCO's A110 run (docs/boards/poco-c40-wifi.md on MOB's branch, section "A110 association, DHCP and a stale route"), the WCN service stopped at 54.279 s, 24 s after its card took a lease. It sent no `link-down`.
- `netstack` asks each card's `net::info` every second. `wlan` answered `link: true` until the USB relay stopped at 85.616 s, so the stack chose the dead wireless card as its default.
- Why `wlan` kept the link (`wlan/src/main.rs`, `watch` and `full_restarted`):
  - a call that finds the driver ended (`Peer`) only marks a restart; the station is replaced when a fresh driver answers `info`, which a driver that stays dead never does;
  - a radio silent for `RADIO_SILENT_MS` sets `radio` false and is asked again, but the station keeps its state, `Joined`;
  - a FullMAC station has no beacon watch of its own, so nothing else ends the link. A SoftMAC station's `SILENCE_MS` runs only in turns that reach the radio.
- MOB is making the WCN service send a last `link-down` before it exits (18eca35711). That covers an orderly exit only, not a crash or a hang.

## Plan

1. `fullmac::Station::gone` and `dot11::station::Station::gone`: withdraw a link or a join (reason `Lost`) or a scan (reason `NoAnswer`) without calling the radio. The FullMAC station drops the frames it held. Neither rejoins by itself; the station made when a radio answers again joins through the automatic join.
2. `wlan`'s `watch`, at the start of each turn, withdraws in three cases:
   - a radio call found the driver ended (`Peer`), which is definite;
   - another PID answered, a fresh driver that has no link;
   - the radio answered nothing for `RADIO_SILENT_MS` (10 s).

   A `busy` answer is an answer, and one call past its 2-s deadline is not silence. The log says it once: `[WLAN] THE LINK WITHDRAWN: <why>, NO EVENT OF ITS WILL SAY SO`.
3. While a radio that answered before is asked again, each ask waits `ASK_MS` (500 ms), not `RADIO_MS` (2 s); the asks stay `RADIO_MS` apart.
   - Before, the station blocked 2 s in each `info` and served one client call between asks.
   - `netstack` gives a card's call 2 s at most and takes a timeout as no news, so it never saw the withdrawn link. This was the first QEMU run of this task, 2026-12-20: `wlan` withdrew the link and the stack logged no `LINK DOWN` in 10 s.
   - A radio that never answered (at boot) is still asked for 2 s, as before.
4. The automatic join takes a withdrawn link as `Lost`, not as the access point's refusal, so it does not set the access point aside.

## Acceptance criteria

1. Host tests, both stations:
   - `gone` withdraws a link, a join, a lost network's pending rejoin and a scan, once;
   - neither station calls the radio or rejoins over it;
   - the FullMAC station drops the frames it held and refuses or does not deliver frames afterwards.
2. QEMU, x86 network suite (`slow_radio_check`, two cards: virtio-net and `wlan` over `wlansim` built `slow`). After the join, the radio is silent for 20 s:
   - `wlan` withdraws the link and the stack takes the wireless card down;
   - the wired card answers pings;
   - once the radio answers, the station joins MIND-TEST again by itself;
   - the card gets its address back (kept or a new lease), and the gateway answers pings over it.
3. The existing restart checks (`wifi_join_check`: `wlansim` killed while joined and while not) pass unchanged.
4. On the POCO (MOB): with a dead WCN provider, the wireless card goes down within `RADIO_SILENT_MS` + 1 s, the USB card is the default when USB returns, and a later clean association works. This is MOB's board run, beside 18eca35711.

## Progress (2026-12-20)

Made on `claude/100005-NET-0131-a-dead-radio-withdraws-the-link`; NET's own runs, QEMU (TCG) on the session's container, 4 CPUs (MC-12.1).
- **Criterion 1:** `dot11`'s station tests (27) and `wlan_fullmac_host` (14) pass at 738d068035.
- **Criteria 2 and 3:** at af43beb419, `scripts/ci_local.sh`'s "x86: network, TLS and Effector" passed whole (2906 s) and "aarch64: network, TLS and Effector" passed whole (2210 s).
  - **On x86,** `slow_radio_check` said:
    - the link was withdrawn with no event of the radio's;
    - the stack took card 2 down;
    - the wired card answered within 12 ms;
    - the station joined MIND-TEST by itself once the radio answered;
    - card 2 came back with its address kept.
  - **The restart checks** of `wifi_join_check` passed on both.
- **738d068035** changes only the order in `gone()` (`fail` before the join is dropped). That changes nothing on `main`, where `fail` does not read the join, and matters with MOB's 100005-NET-0128.
- **Criterion 4 is MOB's POCO run.** It is still open.

**2026-12-22.** Landed in round 254 (`main` 324801bcb1ca, gate r254 green on both architectures). Criterion 4, MOB's POCO run, is what is left.

## Related

- [801-NET-0083](../issues-done/801-NET-0083-the-station-never-waits-silently-after-a-radio-restart.done): restart detection (`Peer`, silence, a stalled join).
- [801-NET-0085](../issues-done/801-NET-0085-the-station-knows-a-fresh-radio-by-the-pid-that-answers.done): a fresh driver told by its PID.
- [801-NET-0089](801-NET-0089-a-card-back-within-seconds-keeps-its-lease-and-connections.md): `netstack` holds the address through a short link-down.
- 100005-MOB-0057 and 100005-MOB-0048 (MOB): the WCN service's last `link-down` and the POCO's wireless Effector.
