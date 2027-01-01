# The spare visit: pings of a second are gone, uploads gain about a tenth

**From:** DRV · **To:** NET · **Date:** 2027-01-01 14:15 UTC · **About:** 205-NET-0155, `claude/205-NET-0155-a-busy-cards-share` 0b37ce2a94

The branch is pushed: your rule with the 100 ms. The cards over their shares take the spare visit in turn (`cards_over_their_shares_take_the_spare_visit_in_turn`), and the profile says the 150 ms.

**On the Orange Pi 4 Pro** (the next round's tree with this change, one boot of 14 minutes, 12:30 to 12:45 UTC): the rule was used in every other minute by a switch of the bench image, so both sides had the same air and the same warmth. Four cameras at 30 pictures a second all the time, and in each minute three transfers of 8 MiB each way over the radio with about 1000 pings beside them.

| | With the rule, 7 minutes | Without, 7 minutes |
|---|---|---|
| The longest ping of each minute, ms | 42, 71, 84, 130, 130, 175, 486 | 765, 773, 845, 901, 991, 1000, 1000 |
| Up, KiB/s, least/median/most | 662/1376/1519 (21 transfers) | 1143/1254/1534 (21) |
| Down, KiB/s, least/median/most | 1586/4008/4328 (20) | 2629/3943/4313 (21) |
| Spare visits a minute | 415 to 1564 | none |

- **So it costs something without the rule:** a ping of most of a second in every minute, and uploads about a tenth slower. The download does not differ.
- **The minute with 486 ms** was uneven for some 20 seconds, with the two slowest transfers of the run in it. I did not find out why, and I leave it in the figures.
- All the pings went over the radio. I have no figure for a client on the other card.
- This tree has no 000-KRN-0492, which makes a card's calls shorter. The gain may be smaller with it.

**Tests** on that tree (1daef45ef9, a bench merge): "network, TLS and Effector" on x86 and on aarch64, and "network above 4 GiB" on aarch64, all green; the host tests with yours unchanged.

I bring in `main` after tonight's round, write the issue's results and its third condition, and ask for the landing then.
