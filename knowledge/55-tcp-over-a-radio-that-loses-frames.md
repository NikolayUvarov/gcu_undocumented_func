# A short TCP upload over a radio that loses frames

Learned in [000-NET-0140](../issues/000-NET-0140-what-tcp-sent-again.md) and [000-NET-0141](../issues/000-NET-0141-tcps-smallest-timeout.md), 2026-12-25.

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

## What would shorten it: a model, not a measurement

Two smoltcp 0.14.0 stacks in virtual time, with an adjustable smallest timeout. One frame in the air at a time; 5–20 ms for a frame with an ACK, 80–390 ms for one without; answers take 6 ms and are never lost; a send buffer of 8 KiB. An upload of 40 KB and a two-byte answer. The probe repeats the last segment once after 250 ms without a send. "The driver repeats" means that a frame reported without an ACK is sent once more before the next one.

| Shape | A: mean / 95 % | A: got twice | B: mean / 95 % | B: got twice |
|---|---|---|---|---|
| as it is, 1,000 ms | 2,930 / 8,054 ms | 3.1 | 1,426 / 3,762 ms | 1.3 |
| smallest timeout 500 ms | 2,050 / 4,832 | 3.3 | 1,107 / 2,451 | 1.3 |
| smallest timeout 300 ms | 1,872 / 4,129 | 5.5 | 1,096 / 2,265 | 3.4 |
| smallest timeout 200 ms | 1,917 / 4,259 | 7.9 | 1,111 / 2,259 | 5.3 |
| a probe after 250 ms | 2,290 / 5,429 | 3.6 | 1,202 / 2,888 | 1.3 |
| **the driver repeats once** | **1,378 / 2,912** | **0.7** | **878 / 1,647** | **0.1** |
| the driver repeats once, and 300 ms | 1,485 / 3,089 | 5.7 | 940 / 1,824 | 2.9 |

- **A:** a loss follows a loss with a chance of 0.30 and a success with 0.08, whatever the time between them. 2,000 runs.
- **B:** 5.5 % lost at random, and the radio is dead for 1.5 s on average about every 30 s. 4,000 runs.
- Without losses every shape takes the same time (398 ms).

**What it says**

- The driver knows of the loss at once and knows which frame it was. TCP can only guess, a second later. So a repeat there wins in both models.
- Below 500 ms the smallest timeout gains little more, and the peer gets more segments twice.
- With the driver's repeat, a lower timeout makes things worse.

**What it does not say:** how the POCO's losses depend on the time since the last one. If the radio is dead for seconds, no repeat helps, and the cause of the loss is all that matters.
