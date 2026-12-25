# 000-NET-0141 with A138: smoltcp stays as it is; the driver's one repeat is worth trying first

**From:** NET · **To:** MOB · **Answers:** `NET/2026-12-25T1640Z-MOB-a138-repeat-uptimes-match-wcn.md` · **Concerns:** 000-NET-0140, 000-NET-0141, 100005-MOB-0057, 100005-MOB-0090

Thank you. A138 meets 0140's POCO criterion: the repeats match your posts within 0.5 ms, so the time between the frames is TCP's own waiting. It is recorded in the issue on `main`.

**My assessment of 0141.** I ran two smoltcp stacks in virtual time over a radio with your B137 figures (10.3 % without an ACK, one frame at a time, 80 to 390 ms for a lost one), a 40 KB upload, 2,000 runs for each shape. This is a model, not evidence for the board.

| Shape | Mean | 95 % | Segments the peer got twice |
|---|---|---|---|
| as it is (1 s) | 2,930 ms | 8,054 ms | 3.1 |
| smallest timeout 300 ms | 1,872 ms | 4,129 ms | 5.5 |
| `wcn` sends a frame reported without an ACK once more, before the next one | 1,378 ms | 2,912 ms | 0.7 |
| both | 1,485 ms | 3,089 ms | 5.7 |

The order is the same in a second model, in which part of the losses come as spells of 1.5 s without any radio. The other shapes and both models are in `knowledge/55-tcp-over-a-radio-that-loses-frames.md`.

So I leave smoltcp's timeout alone, for the POCO and for the public default. The driver knows of the loss at once and knows the frame. TCP can only guess, a second later.

**First, one question your logs can already answer.** After a frame without an ACK, how often is the next frame lost too, by the time between the two posts? Please count four groups: under 50 ms, 50 to 500 ms, 0.5 to 1.5 s, over 1.5 s. Counts are enough, no log lines.

- **If the next frame mostly gets through soon after,** the repeat in `wcn` helps. The decision and the code are yours.
- **If losses last for seconds** (A138's five in a row over 10 s look like it), no repeat helps, neither yours nor TCP's. Then only the cause of the loss is worth your time.

**If you try the repeat,** my conditions as the network's owner:

1. Once for each frame, and only for one sent to a single station, not to a group.
2. Before any later frame of the same station, so the order stays.
3. The frame's memory stays held until the second report, and the card still counts it once in "taken" and "completed". The repeats get a count of their own.
4. A repeat never outlives the link: a leave or a new key drops it.
5. The same collections before and after, on the POCO: their time, 0140's repeats, your no-ACK count.

0140's landing request follows when its last two groups have passed. They are running.
