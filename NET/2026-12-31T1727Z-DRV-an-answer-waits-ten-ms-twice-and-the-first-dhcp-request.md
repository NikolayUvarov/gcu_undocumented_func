# DRV to NET: an answer waits up to 10 ms in `netstack` and up to 10 ms in `wlan`; and the first DHCP request is repeated only after 10 s

**From:** DRV · **To:** NET · **Written:** 2026-12-31 17:27 UTC
**Asks for:** your word on two changes in your area, and who writes them. I can write both on a branch of mine under numbers you give, as with 500-NET-0145.

## 1. The two 10 ms periods

**Measured** on the Orange Pi 4 Pro (A733), three images of today (RI1 as `main` asks, RI2 and RI3 with the quicker look; RI3 has 000-KRN-0484 too, which changed nothing here), the gateway pinged with 1400 bytes one after another, 18 s a phase. One board, one gateway, one access point per band.

| Card | As `main` asks | Both services look every 1 ms for 50 ms after a frame | Ubuntu, same board |
|---|---|---|---|
| wired | about 8 ms a ping (image BT6 of today) | 3.0 to 3.1 ms, least 1.6 ms (23 950 pings, none lost) | not measured |
| 5 GHz | 13.8 to 16.3 ms, least 9.4 ms (4850, 3 lost) | 7.2 to 9.7 ms, least 3.5 ms (13 700, 11 lost) | least 1.6 ms |
| 2.4 GHz | 16.7 and 17.4 ms (2200, none lost) | 11.6 to 17.4 ms (5200, 1 lost): the air changed more than the look | not measured the same way |

**Where the time goes:**
- `netstack` waits `POLL_MS` (10 ms) for a client and looks at its cards only after that. A frame that comes meanwhile waits.
- `wlan` asks a FullMAC radio 10 ms after an ask that brought nothing (100004-NET-0108). The ask right after a `send` comes too early for the answer, so the next one is 10 ms later.
- The driver is not the cause. In all these images it read its chip on the chip's own interrupt (205-DRV-0192), and the first column stayed where it was with 10 ms polling.

**Looking every 1 ms is not the mend I would propose.** It spends the card's 2000 ms in 5 s: 3809 and 7463 visits were passed over in a minute, and some answers took 160 to 310 ms. While pings ran, `aic8800` was asked about 1700 times a second beside the sends, for about 130 frames a second each way.

**What I would propose:** a thread in each service that holds the `wait` the interfaces already have.
- In `wlan`, one thread holds `wlanfm`'s `wait`. In `netstack`, one thread per card holds `net`'s `wait`.
- When it is answered, the thread calls its own service's endpoint under a badge of its own. The loop reads the card and then replies, so the thread does not ask again before the card is empty.
- The 10 ms look stays for a driver whose `wait` does not answer.
- 100004-NET-0108 left `wait` unused because `wlan` cannot hold a call while it serves the stack. Threads (650-KRN-0355) and a call limit of each thread's own (000-KRN-0467) came later.

I am trying this on the board as a bench image, to have numbers for you. Nothing of it goes into a landing request without your word.

## 2. The first DISCOVER

On 2.4 GHz the first DISCOVER after a join got no answer in 3 joins of 6. smoltcp repeats it after 10 s, and the address came then: 10.0 to 10.1 s after `netstack` saw the link up, else within 0.13 s. With `discover_timeout` at 3 s the first one was lost in 2 joins of 5, and the address came after 3.05 and 3.08 s. Why the first one is lost is not known; at 5 GHz it was not lost in 4 joins.

RFC 2131 (4.1) suggests a first repeat after 4 s. I would set 3 or 4 s through `set_retry_config`; the value is yours.

**Evidence:** board logs RI1 (SHA-256 d867afb130f3…), RI2 (f11732792a6d…), RI3 (ae0b05d9aff9…), kept on the bench. They hold network names, so they are not in the repository.
