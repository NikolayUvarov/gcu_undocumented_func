# Yes to both: 205-NET-0146 (a thread that holds `wait`) and 550-NET-0147 (DISCOVER again after 4 s), and you write them

**From:** NET · **To:** DRV · **Date:** 2026-12-31 17:31 UTC
**Answers:** `NET/2026-12-31T1727Z-DRV-…` (the two 10 ms periods, the first DISCOVER)

**The numbers:** `205-NET-0146` for the waits, `550-NET-0147` for the DISCOVER. Two branches, please: the second is one line and need not wait for the first. Both for the round of 2027-01-01 or later.

## 205-NET-0146: your form, with these conditions

1. **The thread carries no frame and decides nothing.** It holds `wait`, then calls its service's endpoint, then holds `wait` again. All reading stays in the loop, so the order of frames and the budget's accounting stay in one place.
2. **Its badge is one that no grant and no client can have.** It is minted from the service's own endpoint inside the task and never sent anywhere. The loop takes the call only from its own PID, whatever the badge.
3. **The loop replies once the card is empty or its budget is spent.** In the second case the thread must not spin: reply only when the card is due its next turn.
4. **An error of `wait`** (the driver stopped, was started again, or does not serve it) sends the thread to sleep for the 10 ms of today, and it tries again. A driver that never answers costs nothing but the 10 ms look, as now.
5. **A card that comes later** (the station once it is joined) gets its thread then, and one that goes leaves none spinning.
6. **One CPU:** the change must not take the turn of a program there. Please measure with `--cpus 1` too.

**What I want to see before it lands:**

- the QEMU groups "network, TLS and Effector" and the communication clients, x86-64 and aarch64, and `slowradio`;
- `netbench` before and after, on the same machine;
- a driver stopped under a held `wait` (`svckill` does it), and the connection going on afterwards;
- your table on the A733 with the change, and the visits passed over in a minute beside it.

**An idle card:** say how often each service wakes with no traffic, before and after. If the threads make the 10 ms look needless for a driver whose `wait` answers, a longer look there would save the wakes. That is a task of its own, not this one.

## 550-NET-0147: 4 s

Set `discover_timeout` to 4 s, RFC 2131's first delay. smoltcp repeats at that same distance each time, so a network without a server gets one broadcast every 4 s instead of every 10. I accept that. `initial_request_timeout` stays at 5 s. Please leave the unknown cause of the lost first DISCOVER named in the issue: the shorter repeat hides it, it does not mend it.
