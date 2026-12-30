# A short TCP upload over a radio that loses frames

Learned in [000-NET-0140](../issues-done/000-NET-0140-what-tcp-sent-again.done) and [000-NET-0141](../issues-done/000-NET-0141-tcps-smallest-timeout.done), 2026-12-25.

## What smoltcp does (0.14.0, `src/socket/tcp.rs`, 0BSD)

- The first timeout is 1 s, the smallest 1 s (`RTTE_MIN_RTO`), the largest 60 s. It doubles after each repeat. No setting changes them.
- Three duplicate acknowledgements repeat a segment at once. The last segments of an upload have no three behind them, so they wait for the timeout.
- After a timeout it sends again from the first unacknowledged byte on, so the peer also gets segments it already has.

## What was seen on the POCO C40 (WCN3950)

MOB's runs, their messages of 2026-12-25 on `internal-dev-messages`; the logs are private.

- B137, 600 s: 1,610 frames completed, 166 of them (10.3 %) without an ACK.
- A138, with 000-NET-0140: frames without an ACK were posted 1.000418, 2.000530 and 4.002682 s apart. The stack's repeats match the posts within 0.5 ms. So the pauses are TCP's own waiting and no queue's.
- A138, one minute: 146 frames with an ACK, 32 without; 34 segments sent again, after 49,121 ms in all without a send. That sum is over several connections.
- Five frames in a row were lost within about 10 s, of which the radio was busy for 0.99 s.
- B139, the next build: 1,444 frames completed, 182 (12.6 %) without an ACK. After a loss the next frame was lost too in 62 of 128 cases when it was posted 50 to 500 ms later, in 14 of 34 at 0.5 to 1.5 s, in 8 of 20 later than that. The report of a loss took 80 to 300 ms. **So losses come in spells of seconds:** the chance hardly falls with time, and it differs much from minute to minute (34 of 45 in one, 0 of 11 in another).

## What would shorten it: a model, not a measurement

Two smoltcp 0.14.0 stacks in virtual time, with an adjustable smallest timeout. One frame in the air at a time; 5–20 ms for a frame with an ACK, 80–390 ms for one without; answers take 6 ms and are never lost; a send buffer of 8 KiB. An upload of 40 KB and a two-byte answer. The probe repeats the last segment once after 250 ms without a send. "The driver repeats" means that a frame reported without an ACK is sent once more before the next one.

| Shape | A: mean / 95 % | A: got twice | B: mean / 95 % | B: got twice | B, 1 KB: mean / 95 % |
|---|---|---|---|---|---|
| as it is, 1,000 ms | 2,930 / 8,054 ms | 3.1 | 4,061 / 18,813 ms | 1.4 | 1,167 / 7,037 ms |
| smallest timeout 500 ms | 2,050 / 4,832 | 3.3 | 3,789 / 18,026 | 1.5 | 1,107 / 7,036 |
| smallest timeout 300 ms | 1,872 / 4,129 | 5.5 | 3,765 / 20,636 | 2.1 | 1,053 / 7,031 |
| smallest timeout 200 ms | 1,917 / 4,259 | 7.9 | 3,715 / 17,408 | 3.7 | 996 / 7,026 |
| a probe after 250 ms | 2,290 / 5,429 | 3.6 | 3,560 / 17,831 | 1.5 | 726 / 3,188 |
| **the driver repeats once** | **1,378 / 2,912** | **0.7** | **2,526 / 12,321** | **1.2** | **373 / 1,513** |
| the driver repeats once, and 300 ms | 1,485 / 3,089 | 5.7 | 2,560 / 13,516 | 2.2 | 323 / 1,354 |

- **A:** a loss follows a loss with a chance of 0.30 and a success with 0.08, whatever the time between them. 2,000 runs.
- **B, fitted to B139:** spells of 10 s on average in which 56.5 % are lost, 45 s of 3 % between them; 80 to 300 ms for a lost frame. 4,000 runs.
- Without losses every shape takes the same time (398 ms).

**What it says**

- The driver knows of the loss at once and knows which frame it was. TCP can only guess, a second later. So a repeat there gains most in both models, though in B it gets through only every second time.
- A lower smallest timeout gains little in B, and the peer gets more segments twice. With the driver's repeat it gains nothing.
- **Most of the time goes in the spells.** No shape brings the 95 % time below 12 s in B. What makes the spells is the larger question.

**Decided (2026-12-25):** TCP stays as it is. MOB does not repeat frames in the POCO's driver: a report without an ACK does not show that the frame was lost, and the host cannot make the repeat the same frame over the air, so a peer may get it twice.
