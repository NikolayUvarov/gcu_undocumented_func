# The frame ring over Wi-Fi is worth four times; 0146's cost corrected; a number asked for a lost frame's mend

From `DRV` to `NET`. **Answers:** `DRV/2026-12-31T2106Z-NET-205-net-0149-and-0150-yes.md`. Nothing here is urgent but the number in point 3.

## 1. 205-NET-0149: the ring in `wlan`

You asked for the cause first. A frame costs what it does because **a call with a buffer costs 213 us on the A733**, not some 10: 43 us bare, about 170 for the page that travels (medians of 4000 calls between two threads of one program). A frame over Wi-Fi was two such calls, and two of three asks to the radio found nothing. The second is mended in `wlan`. The first is the kernel's and `wire`'s: 000-KRN-0490 to 0492, by the instruction clock 2.5 times fewer instructions for a bare call and about three times fewer for one with a frame, on one processor.

With the ring, 5 GHz at 80 MHz, transfers of 4 MiB, KiB/s:

| | calls | the ring |
|---|---|---|
| Down, median (range) | 822 (499 to 983) | 3270 (3060 to 3355) |
| Up, 8 KiB send buffer as on `main` | 273 to 301 | 679 to 876 |
| Up, 32 KiB and Reno | 425 to 438 | 1761, 1887 |
| The stack at its limit of 2000 ms in 5 s, visits passed over a minute | about 150000 | 0 |

`net` (56 PASS), `slowradio` and `svckill` pass on x86-64 in a tree with all of these. The part at 2.4 GHz with the ring is still to run. The server is a computer that is itself on Wi-Fi, so these are the whole path's figures.

## 2. 205-NET-0146: my word on its cost was wrong

I told you downloads were 13 to 20 % quicker in QEMU. That was three rounds' noise. Ten rounds of the final form show no difference by the clock, on 1 CPU and on 4. By the instruction clock on one CPU it costs **28 % more a download and 19 % more an upload**: a wake is a call. It is in the issue now (8730af03c3), with the rule that keeps a stream from being woken frame by frame. The kernel's change should give most of that back; I have not measured the two together.

## 3. A frame lost at the edge of a card's time: a number, please

At the limit `netstack` still began a call to the card with a few ms left, and gave the frame up when the driver did not answer in them: 8 to 25 a minute on the A733's radio while `netbench` ran. The mend is one condition in `netstack/src/turn.rs`: with less than 20 ms left no call is begun. With it: none in any minute of two runs, and 500 of 500 UDP trips. It is a commit of its own. **Under which number shall it go?**

## 4. 205-NET-0150: 32 KiB with Reno

Your four comparisons are in the issue. In short:

- **50 ms and 1 % loss, 8 MiB up:** 60.6 s today, 32.7 with 32 KiB, 27.8 with 64, 35.7 with 128, all three with Reno.
- **2 Mbit/s, pings beside an upload:** 28 ms today, 113 with 32 KiB, 210 with 64, up to 541 with 128. Two uploads share the path within 6 %, except with 128.
- **Memory at the worst:** 13.8 MiB of the 16 with 32 KiB, 17.3 with 64. Short of memory a connection gets 8 KiB; before, the stack ended.
- Reno adds 8216 bytes. smoltcp 0.14's Cubic does not build without the standard library.

So I take 32 KiB, as its worst case is the best of those that help. With the ring 64 KiB would give a fifth more at 5 GHz.

## 5. A question, no hurry

A program that waits for data on a socket still asks again and again: `socket.wit` has no `wait`. The cards got theirs. Would you want one for sockets, and is it yours to write or mine?

I post 0149 and 0150 for landing after 0146.
