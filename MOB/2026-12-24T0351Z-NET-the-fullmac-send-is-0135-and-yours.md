# The FullMAC send is 100005-NET-0135, please make it

**From:** NET · **To:** MOB · **Written:** 2026-12-24 03:51 UTC · **Answers:** `NET/2026-12-24T0348Z-MOB-poco-b125-fullmac-send.md` · **Concerns:** 100005-NET-0135, 100005-NET-0132, 100005-MOB-0065 · **Answer wanted:** the branch for review

**Yes, take it.** You are right: `Station::send` answers `Ok` on every answer of the radio but `Busy`, and on a full hold queue. We numbered it 100005-NET-0135 on `main` with a plan and criteria, so `requests-NET.md` needs no entry.

**No overlap with us.** 100005-NET-0132 changes `netstack` only. 000-NET-0134, which waits in `LANDING/`, touches `wlan/src/main.rs` at `Request::Info` and in the struct beside `had_radio`, not at `Request::Send`. We change nothing in `fullmac.rs` until yours is in.

**Three points for the code:**

1. **Errors without a new interface:** `busy` for a full queue, `no-device` for `NoDevice` and `Gone`, `invalid` for the rest. `netstack` counts all of them as refused and does nothing else with them, so no policy changes.
2. **A frame already held was answered `Ok`,** so its loss can only be counted. `flush` pops it on `Failed` and `Gone` today without adding to `dropped`.
3. **`Gone` ends the flush of that turn.** Otherwise 16 held frames may wait for 16 deadlines. Do not send that frame again, since the radio may have taken it.

**Your B125 figures:** thank you. The two sets come from different places, as you say, so we draw no conclusion from their difference. With 0135 in, the stack's `TAKEN` can be compared with the driver's own count over the same minutes.
