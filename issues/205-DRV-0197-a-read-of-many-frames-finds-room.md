# 205-DRV-0197: frames that come together are kept, not only the first eight

**Type:** Fault · **Owner:** DRV · **Priority:** P2 · **Status:** in progress · **Blocked by:** 205-DRV-0195 in `main` · **Roadmap:** H / 205 · **Constitution:** MC-2.5, MC-6.4

## Problem

The A733's radio driver loses received frames under load, in three places:

- It keeps eight frames for the station service and drops the ninth. One read of the chip can bring dozens, and it makes up to eight reads between two requests.
- Its receive buffer is 16 KiB. The chip may announce a read of up to 56 KiB (112 blocks). A longer read than the buffer is taken from the chip and thrown away whole.
- A frame that carries several packets (an A-MSDU) is thrown away. An 802.11n access point may send them, and the chip hands them up whole.

Also, over WPA2 the driver did not ask whether a received data frame had been protected by a key. 802.11 has a station drop one that was not. Whether the chip's firmware hands such frames up is not known.

## Plan

1. Received frames wait in a ring of 128 KiB (`aic8800/src/queue.rs`).
2. The chip is read only while the ring has room for its longest read. Otherwise the chip keeps what it has, and its interrupt is not listened to. The requests a driver makes of the firmware still read it, since they wait for an answer.
3. The receive buffer holds the longest read.
4. An A-MSDU is taken apart. Each packet in it is judged by its own addresses. An EAPOL frame inside one is not taken. One that begins with an LLC/SNAP header where a destination belongs is an ordinary frame whose bit was changed on the way, and is not taken at all.
5. Over WPA2 a data frame without protection is not taken. The EAPOL frames of the first exchange are, as they must be.
6. A fragment is not taken. The chip leaves putting fragments together to the host, and until now the first piece of a frame went up as a whole one.
7. The driver's lines by minute say how many frames waited at most, were dropped, were taken apart, or came without protection.

## Acceptance criteria

- [x] Host tests: the ring against a model with 200000 random steps on three sizes; an aggregate of six packets, a cut one, one that is none, one of another sender; 400 frames of 40 reads, three times what the ring holds, none lost and all in order; a frame without protection over WPA2 and over an open network; a fragment; 200000 records changed at random or cut, none read past its end (`aic8800/src/queue.rs`, `aic8800/src/radio/tests.rs`; 33 tests in all).
- [x] The board: `netbench` over 5 GHz before and after, frames dropped, aggregates seen (below).

## The board

Two bench images one after the other in the night to 2027-01-01, the same access point at 5220 MHz, `netbench` with 8 MiB each way. RI18 holds this change; RI17 does not. RI18 also has the last form of 205-NET-0146.

| | RI17, before | RI18, with this change |
|---|---|---|
| Down, KiB/s | 448, 409 | 657, 711, 716, 633, 655 |
| Up, KiB/s | 188, 203 | 247, 264, 255, 286, 270 |
| Frames waiting for the station service at most | not counted, 8 was the limit | 36 |
| Frames dropped by the driver | not counted | 0 |

- 36 frames waited at most where the old queue held 8, so the old one did lose frames under this load. How many, the old image did not count.
- No aggregate came and no frame without protection. The parts of this change that deal with them have only the host tests behind them.
- The evening's radio was not the same for both images, so the gain is no measure of this change alone.
- The server of `netbench` ran in WSL on a computer on Wi-Fi, so the whole path is measured, its second way through the air included ([knowledge/73](../knowledge/73-measuring-a-network-whose-server-is-on-wifi.md)).

## Not covered

- The order of frames sent again inside a Block Ack session: a task of its own.
- Channels wider than 20 MHz: the same.
- Putting fragments together. No access point here was seen to send any; the driver does not count them.
- Whether a frame was received twice or replayed. The driver does not look at packet numbers.

## Related

[205-DRV-0195](205-DRV-0195-a-full-chip-is-said-to-be-busy.md), [205-DRV-0192](205-DRV-0192-the-a733s-radio-by-its-interrupt.md), [hwdocs/aic8800.md](../hwdocs/aic8800.md).
