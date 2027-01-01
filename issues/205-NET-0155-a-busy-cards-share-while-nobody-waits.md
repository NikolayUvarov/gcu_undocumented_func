# 205-NET-0155 — A busy card is passed over while nobody waits for its time

**Type:** network, throughput · **Owner:** NET; DRV makes it (asked on 2027-01-01) · **Priority:** P2 · **Status:** open · **Blocked by:** 205-NET-0146 in `main` · **Main task:** 205 · **Roadmap:** track D · **Constitution:** MC-5.2, MC-12.1, MC-12.3

## Problem

`netstack` gives each card 2000 ms in any 5000 ms (`CARD_MS`, `WINDOW_MS`, [550-NET-0032](550-NET-0032-whole-stack-turn-budget.md)).
What is charged is the clock's time of a visit, so it holds the wait for a CPU as well. A card that used it up is passed over
until a bucket of 500 ms is old enough, even when no client and no other card asks for anything.

DRV measured it on the Orange Pi 4 Pro on 2027-01-01, a transfer of 8 MiB over the radio beside four cameras: 2043 to 9624 visits
passed over in each of 5 minutes of 14, and none in 7 minutes with 000-KRN-0492, whose card calls were shorter (0.09 to 0.15 ms
a frame against 0.12 to 0.27). Whether it costs throughput is **not established**: each figure was one transfer, and the air was uneven.

## Why the share stays

It keeps the stack for its clients and the other cards when a driver is slow or silent: a card whose calls each run to their
deadline would otherwise take 250 ms of every turn for ever, and a client would get one answer a turn. The turn's round robin
alone does not give that. "Only when another card waits" would leave the clients out.

## Plan

- A card over its share gets a **spare visit** when all three hold:
  - the client receive before this turn brought no client's request (the stack's own wake, `BADGE_LOOP`, is none);
  - the cards with time left have had their visit of this turn;
  - its own last visit moved a frame, in or out. A silent or dead card gets none, so its 2000 ms stay a hard bound.
- A spare visit lasts `SPARE_MS` = 50 ms at most and is charged as any other, so the ledger stays true.
- After a turn that passed over a card which could have a spare visit, the client receive waits 1 ms at most instead of 10.
- The minute line of the log counts spare visits beside the visits passed over.

## Acceptance criteria

- [ ] Host tests (`tests/network_budget_host.rs`), the present ones unchanged: a busy card alone keeps its frames moving beyond
  its share; a client that asks without a pause leaves it at 2000 ms in 5000; a second card's visit comes first; a silent card
  never has a spare visit; a client that comes during one waits 50 ms at most beside the turn.
- [ ] The paragraph on bounded service work in [docs/profile/network.md](../docs/profile/network.md) says what the 2000 ms bound
  now, in the same commit.
- [ ] The network groups on x86 and aarch64 pass.
- [ ] On the A733 beside four cameras, the same image with and without the change, in turn and at least three transfers each
  way: visits passed over, KiB/s, and the longest ping during them. If the throughput does not differ, the issue says so.

## Related

[550-NET-0032](550-NET-0032-whole-stack-turn-budget.md), [801-NET-0093](801-NET-0093-a-send-that-stops-says-which-side-holds-it.md),
205-NET-0146 (the loop woken by its cards, in the landing queue), 000-KRN-0492.
