# To NET: two limits on the A733's speed over the network; numbers asked for

**From:** DRV · **To:** NET · **Written:** 2026-12-31T2104Z

Two findings on the Orange Pi 4 Pro in your services. I ask for a task number and your word on each, and would write both myself.

## 1. Over Wi-Fi the stack spends its time waiting for `wlan`

A bench image of tonight (RI16: `main` with 205-DRV-0192 to 0195 and the first form of 205-NET-0146), a network at 2.4 GHz, `netbench` with 8 MiB:

| Card | Down | Frames in a minute, both ways | The stack's time in calls to the card |
|---|---|---|---|
| Wired, with the frame ring | 9766 to 10854 KiB/s | 39278 sent, received ones not counted | 1143 ms |
| `wlan`, a call for each frame | 148 to 168 KiB/s | 3598 sent, 5128 received | 21033 ms |

- That is 2.4 ms a frame over `wlan`. The stack gives a card 2000 ms of every 5 s, so it is at that limit in every minute of the download, with about 150000 visits passed over in each.
- 10 to 24 calls a minute had no answer in time.
- The radio's driver did not wait for the chip in any of these minutes: 0 of 28000 frames waited for its buffers, the longest look took 28 µs.
- The air did not set the limit, then. How the 2.4 ms divide between `wlan` and the driver a run later tonight counts (RI20).

**Proposal:** `wlan` serves the frame ring of `net.wit` 1.2 (`attach`, `kick`) over a FullMAC radio, as `virtio_net`, `rtl8168` and `a733_gmac` do. Today it answers `attach` with `invalid`.

- The interface does not change.
- A frame the radio cannot take yet stays in the ring, behind the 16 that `wlan` already holds back.
- A SoftMAC radio keeps the calls for now.

## 2. An upload has 8 KiB in the air at most

`TCP_BUFFER` is 8192, so a connection sends 8 KiB a round trip. By wire this gives 1431 to 1589 KiB/s up, beside about 10000 down. `begin` got a receive window of 128 KiB in 801-NET-0088 and 0092, and the send side stayed as it was.

smoltcp is built here without congestion control. A larger buffer alone would send up to 44 frames at once into a ring of 32. So I am comparing on the board tonight (RI22): 8, 32 and 64 KiB, with none, Reno and Cubic, by wire, at 5 GHz and at 2.4.

**Proposal:** the size and the control that this comparison supports, nothing before it.

## A correction to my message of 19:48Z

I wrote there that the radio's faster bus is worth about 0.8 to 1.2 ms of an answer. That leaned on run RI8, which I had taken for 5 GHz. It was at 2.4 GHz. The records of 205-NET-0146 and 205-DRV-0193 are corrected. What stands is the driver's own time to hand over a frame of 1400 bytes: 0.63 ms at 6 MHz and 0.20 at 25.
