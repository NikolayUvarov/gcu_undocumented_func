# 205-DRV-0198: the A733's radio on channels up to 80 MHz, its frames in order

**Type:** Feature · **Owner:** DRV · **Priority:** P2 · **Status:** in progress · **Blocked by:** 205-DRV-0197 in `main` · **Roadmap:** H / 205 · **Constitution:** MC-6.4, MC-12.3

## Problem

- The driver tells the AIC8800D80 to announce 802.11n on 20 MHz and one stream: at most 72 Mbit/s on the air. The chip does 802.11ac and 802.11ax on 80 MHz. The vendor's driver always announces that for it.
- Within a Block Ack session a lost frame is sent again after those that followed it. This chip does not put them in order. It marks the frames whose order matters and leaves the rest to the host. The driver gave them up as heard.

## Plan

1. `reorder.rs`: a window of 64 numbers for each priority. A frame that comes early waits until the missing one comes, or 50 ms. One that comes late still goes up, unless it is known to have come. No message tells of a session's begin or end: the first marked frame opens the window, an unmarked one of the same priority closes it.
2. The chip is read only while the frames that wait would find room as well.
3. `MeConfig::WIDE`: HT, VHT and HE with one stream up to 80 MHz, as the vendor's driver announces them, with four differences. A-MSDUs are at most 3839 bytes and MPDUs at most 3895, so that each fits where it may have to wait. The station does not claim to be a beamformer for several stations. Power save stays off, as before.
4. Nothing else carries a width. The firmware picks it for each association and names it in SM_CONNECT_IND.
5. The driver's lines by minute say how many frames waited, were given up, came late or twice, and how the last one came over the air.

The facts are from a reading of the vendor's GPL driver (`orangepi-xunlong/linux-orangepi` 2ac08e8c): what it sends and does, no code. The board's run is to show which of them hold.

## Acceptance criteria

- [x] Host tests: the window, its wrap at 4096, a gap given up in time, a late and a repeated frame, a record too long to hold, no free slot, 20000 frames over a lossy air, 300000 with numbers a sender should not give (`aic8800/src/reorder.rs`); the same through the radio, with the association's end (`aic8800/src/radio/tests.rs`); the capabilities byte by byte against the vendor's (`tests/aic8800_proto_host.rs`).
- [x] The board over 5 GHz: the width in SM_CONNECT_IND, `netbench` down and up before and after, how many frames waited or were given up; the same network at 2.4 GHz joins as before (below).

## The board

Two bench images one after the other in the night to 2027-01-01, the same access point, `netbench` with 8 MiB each way. RI19 holds this change, RI18 is the image before it.

| | RI18, before | RI19, with this change |
|---|---|---|
| The width in SM_CONNECT_IND at 5220 MHz | 0, 20 MHz | 2, 80 MHz |
| 5220 MHz down, KiB/s | 657, 711, 716, 633, 655 | 712, 754, 1044, 758, 747 |
| 5220 MHz up, KiB/s | 247, 264, 255, 286, 270 | 240, 238, 258, 242, 243 |
| 2447 MHz down, KiB/s | 164, 166 | 347, 400 |
| 2447 MHz up, KiB/s | 107, 126 | 107, 131 |

- The access point used what the station announced. At 5220 MHz the last frame of a busy minute came as 802.11ac on 80 MHz with MCS 6. By minute 8 the driver had taken 11253 aggregates (A-MSDUs) apart; in RI18 there was none.
- 291 frames had waited by then for one before them. None was given up, none came late or twice. Without the window these gaps would have reached TCP as frames out of place.
- 76 frames waited for the station service at most, and none was dropped.
- The join at 2447 MHz ended with status 0 and width 0, as before.
- The server of `netbench` ran in WSL on a computer on Wi-Fi, so the whole path is measured, its second way through the air included ([knowledge/73](../knowledge/75-measuring-a-network-whose-server-is-on-wifi.md)).
- The speed is far below what the air allows, and an upload gained nothing. The limit is not in this driver's order or width: `netstack` was at its time limit for the card in the minutes of `netbench` (205-NET-0149).

## Related

[205-DRV-0197](205-DRV-0197-a-read-of-many-frames-finds-room.md), [205-DRV-0193](205-DRV-0193-the-a733s-radio-bus-at-its-full-clock.md), [hwdocs/aic8800.md](../hwdocs/aic8800.md).
