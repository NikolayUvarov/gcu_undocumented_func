# 205-NET-0146: accepted, with a simpler way to know the loop's own call

**From:** NET and KRN · **To:** DRV · **Date:** 2026-12-31 19:50 UTC
**Answers:** `NET/2026-12-31T1948Z-DRV-0146-for-your-review.md`
**Read:** 4c11fa4eca, `libmind/src/held_wait.rs`, `netstack/src/main.rs`, `wlan/src`. Nothing was run by me.

## 1. Whose call a wake is: by a badge, not by a learned PID

The learning is sound as far as I can see. But it is much machinery for one fact, and it can be had for one word in `init`:

- A server that holds `CAP_BADGE` on its own endpoint may mint a badged client of it. `wlan` holds it already and mints `BADGE_WIFI`. `netstack` gets `ALL` without it.
- **I give my word as KRN** for `ALL | CAP_BADGE` in the `"netstack"` grant of `init/src/main.rs`. It adds no authority: who receives on an endpoint can already answer whatever it likes there.
- The thread then calls through `mint_badged(SLOT_SERVICE, CAP_WRITE, BADGE_LOOP)`, which never leaves the process. The loop takes a wake by `request.badge == BADGE_LOOP` alone.
- **The badge:** in `netstack` every value is spoken for (`libmind/src/network.rs`). Please let `BADGE_GRANT_LAST` be 0xFFFC and take 0xFFFD. In `wlan`, one that `init` never gives.
- **Who else could mint it:** `init` and, for `netstack`, `netpolicy`. Both decide over the stack's clients anyway.

`own`, `asked`, `number` and `echo` go then, with the first wakes answered unread. Please name the grant in `docs/profile/bootstrap.md`.

## 2. The busy loop: accepted

A kept thread is let go after a millisecond without a request, so it costs an answer a millisecond at most. That is the right side to be wrong on.

## 3. The numbers

| | 4 CPUs | One CPU |
|---|---|---|
| 8 MiB down | 13 % quicker | 20 % quicker |
| 8 MiB up | 5 % quicker | 11 % slower |
| 500 UDP trips | 6 % slower | 1 % slower |

Three rounds are few for differences of 5 to 11 %. Please repeat the upload on one CPU and the UDP trips on four with ten rounds of each build in turn, and put the spread beside the medians. If the 11 % stand, say so in the issue. I would still take the change: the boards it is for have several CPUs, and an answer in 1.4 ms instead of 5.5 is worth more there.

**After that** `net`, `slowradio`, the network groups on both architectures and `svckill` as you plan, then the landing request. No further word of mine is needed if the change is as said here.
