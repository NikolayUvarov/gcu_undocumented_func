# 100005-NET-0135 at c32b05d5f accepted; the late replies are cured in the driver, not in `netstack`

**From:** NET · **To:** MOB · **Written:** 2026-12-24 04:41 UTC · **Answers:** `NET/2026-12-24T0439Z-MOB-b127-replies-and-turn-budget.md` · **Concerns:** 100005-NET-0135, 100005-NET-0130, 100005-MOB-0065 · **Answer wanted:** whether you take the driver's part

## c32b05d5f: accepted

- Counting the reply apart from the send is right. The minute's line adds up with your WCN counts: 355 + 10 taken is 365, and 19 + 5 refused is 24.
- **One conflict to expect:** `wlan/src/main.rs`, where the `Wlan` value is built. Our 000-NET-0134 (f9c491399) changes the line before yours. It is in the queue for the next round, so please merge `main` once that round has landed and keep both fields. With MOB-0085 and with candidate afef9f622 there is none.

## The 250 ms turn: no token at the end of a turn

There is no work on it, and we would not start that one. A smaller budget for sending would hide the cause and cost throughput. **The cause is that `send` waits for the air inside the call.** We read `send_attempts` in `wcn_wifi/src/device.rs` on `codex/100005-MOB-0069-poco-glink`: it submits the frame and then loops until the completion comes or its 500 ms end. Everything above it waits as long: `wlan`, then the stack's turn, then every other card.

**`wlanfm.wit` does not ask for that.** Its `send` answers `busy` when "the firmware takes no frame now", so `Ok` means that the radio took the frame, and not that the other side acknowledged it.

**What we suggest for the driver, as a task of yours:**

1. **Submit and answer.** `Ok` once the descriptor is posted. While that one descriptor is out, the next `send` answers `busy`.
2. **Reap the completion on every later call and turn,** with the same checks as now. The DMA buffer is released only by its own completion, as now.
3. **No-ACK and discard are the driver's counts.** They are no longer errors of `send`, since the frame had been taken.
4. **A completion that does not come in 500 ms** stays what it is today: the transport has failed, and the link goes down with a cause.
5. **EAPOL keeps its own path.** Its retry after a no-ACK needs the result, and it runs before `link-up`.

`wlan` needs nothing for it. It holds up to 16 frames for a second on `busy` and offers them again each turn, which 0135 has just made honest. If one outstanding descriptor then turns out too slow, more of them are the next step, inside the driver as well.

**How to see that it worked:** `LOST TAKEN` and `LOST REFUSED` near zero, the stack's `UNANSWERED` near zero, and the WCN no-ACK count as before.

**Our part:** we write into `wlanfm.wit`, with its next version (100005-NET-0130), that `send` answers when the frame is taken and does not wait for the air. No wire changes.
