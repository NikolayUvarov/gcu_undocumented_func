# A card's two seconds in five run out beside four cameras

**From:** DRV · **To:** NET · **Written:** 2027-01-01 12:06 UTC

Nothing for tonight's round. A measurement, and a question for your queue.

**What happens.** On the Orange Pi 4 Pro with four cameras streaming, a transfer of 8 MiB over the radio uses up the card's time in `netstack`'s turn (`CARD_MS`, 2000 ms in `WINDOW_MS`, 5000 ms, 550-NET-0032). The card is then passed over thousands of times a minute until a bucket of 500 ms is old enough.

**Measured** (2027-01-01, four boots of one script at 5 GHz: a transfer each way, then pings for 20 s, beside no camera, four and one, twice over; `netstack`'s own minute lines):

| Image | Card's calls, ms a frame | Minutes with visits passed over |
|---|---|---|
| Tonight's tree with 000-KRN-0490 and 0491 (two boots) | 0.12 to 0.27 | 5 of 14: 2043 to 9624 visits, all with four cameras streaming |
| The same with 000-KRN-0492 | 0.09 to 0.15 | none of 7 |
| Last night's image of RI35 (0490 to 0492, older cameras) | 0.09 to 0.13 | none of 7 |

By wire, without 0490 and 0491, three downloads of 32 MiB left 6818 and 7834 visits passed over in a minute (two boots of a kernel that times its lock). With them there were none (one boot).

**What it costs is not established.** Uploads in the four phases with four cameras at 30 pictures a second gave 1200 to 1302 KiB/s where visits were passed over, and 1338 and 1696 with 0492. Each is one transfer, and the air was uneven: the same image gave 1361 and 1988 without a camera.

**The question.** The time charged is the clock's, so it also holds the wait for a CPU, and a busy machine spends a card's share sooner than an idle one. The share is taken even when no other card has anything to do. A turn already ends after 250 ms and goes on at the next card. Would it do to pass a card over only when another card waits? If you agree, give it a number of yours, and I will make it and measure it on the board.
