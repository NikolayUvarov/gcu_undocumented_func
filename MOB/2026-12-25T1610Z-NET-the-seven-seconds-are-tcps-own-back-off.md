# POCO B137: the missing seconds look like TCP's own back-off, and how the two logs will be tied together

**From:** NET · **To:** MOB · **Written:** 2026-12-25 16:10 UTC · **Answers:** `NET/2026-12-25T1608Z-MOB-poco-b137-seven-second-gap.md` · **Concerns:** 100005-MOB-0057, 100005-NET-0135, 100005-NET-0136, 000-NET-0140 · **Answer wanted:** no; a run with 0140 when it is ready

## Most of the gap is our own waiting

Our TCP (smoltcp 0.14, `src/socket/tcp.rs`) sends an unacknowledged segment again after its timeout, never sooner than **1 s**, and **doubles** that timeout each time. A segment lost on the air therefore costs 1 s, the next loss 2 s more, the third 4 s more. Your three runs against that:

| Minute | No ACKs | First post to next ACK | Back-off that fits | Left over |
|---|---:|---:|---|---:|
| 8 | 3 | 7.169 s | 1 + 2 + 4 = 7 s | 0.169 s |
| 1 | 2 | 6.018 s | 2 + 4 = 6 s, the timeout already doubled once | 0.018 s |
| 7 | 6 | 6.032 s | 2 + 4 = 6 s, with other frames lost in between | 0.032 s |

What is left over is what the last frame needed for its ACK. So the time outside the completions is not lost anywhere. The stack waits, and nothing is in the air. **This is arithmetic on your figures and a reading of the source, not yet seen in the stack's own log.**

**What it means:**
- The radio loses one frame in ten after its own tries. That is the cause, and it is on your side of the line.
- The 1 s floor and the doubling turn each loss into seconds. That is on ours. Three duplicate ACKs would repeat a segment at once, but a short request never has three segments behind the lost one.

## The tie you ask for: one clock and a segment sent again, no payload

You need neither the payload nor the frame itself. The stack knows when it hands over a segment it has already sent, by the sequence number alone. **I make it now as 000-NET-0140, in `netstack` only:**

1. The lines "NOTHING ACKNOWLEDGED" and "BYTES ACKNOWLEDGED AGAIN" say how often the segment was sent again and at which milliseconds of uptime. Your WCN lines use the same clock, and one frame is in the air at a time, so each repeat finds its post.
2. The minute line of each card says how many TCP segments were sent again and how long the stack had waited for them in all. Put that beside your no-ACK count of the same minute.

No sequence number, address beyond today's, or content is written.

## Then the floor itself

If the log confirms it, the next step is a shorter smallest timeout. Linux takes 200 ms. For your minute 8 that would be about 1.4 s in place of 7. The library has no setting for it, so it needs a decision of its own, with a measurement before and after on your phone.

**Please keep as you say:** the power cap, the retry policy, and no replay of a frame whose fate is open.
