# 000-NET-0156 — A card over its share is not read while a client polls, and a download stands for seconds

**Type:** improvement (`netstack`) · **Owner:** `NET` · **Priority:** P2 · **Status:** in progress, paused (2027-01-01) · **Blocked by:** 205-NET-0155 (the same rule's first part) · **Roadmap:** A / 000, 205 · **Constitution:** MC-5.2, MC-6.4, MC-12.1

## Problem

The network stack gives each card 2000 ms of visits in any 5 s (550-NET-0032). Past that it passes the card over, and nobody takes the card's frames. The sender's frames are then lost, and TCP waits a second or more before it sends them again.

`netbench` runs into it: in each of eleven starts on acc-2 on 2027-01-01 the second of two downloads took 4.7 to 8.5 s where the first took 0.8.

**What a capture shows** (`filter-dump` of QEMU, the tree 26cb990084, x86-64 with KVM, 4 CPUs):
- For the first 0.58 s the second download runs as the first did: three or four segments every 0.5 to 0.7 ms.
- Then the stack is silent for 116 ms, reads, and is silent again for 500 ms. The sender has put 45 segments on their way by then; 16 of them are acknowledged, and the rest is lost.
- Four such gaps add up to 7.8 s of the 8.5.

**What the stack says** in its minute's line: 1924 visits passed over, 2005 ms of calls to the card, 1946 ms of its own. The same two runs begun 9 s after the start: none passed over, 0.59 and 0.58 s.

**Why there and then:** in the first 5 s after a start the loader reads the programs' request words (000-KRN-0433, 0481), so each visit costs more time. The first run alone spends the card's share, and the second one begins with nothing left of it. The stack does not rest meanwhile: the client asks again at once, about 90000 calls a second, and each is answered while the card waits.

**Since when:** the rule is old. The gate's run of round 264 on x32-128 had it (5670 ms); runs of 2026-12-31 before that did not. No check asks for a speed, so nothing failed.

205-NET-0155 gives a busy card one more visit in a turn for which no client asked. A client that polls asks in every turn, so this is the case it leaves out.

## Plan

To be settled after 205-NET-0155 is in `main`. The share exists so that a driver that holds its calls does not keep the clients waiting (MC-5.2). Two ways, which may go together:

1. **Charge what the clients wait for:** the time of the calls to the driver, and not the stack's own work on the frames, which the client wants done.
2. **A spare visit under a polling client too,** once the clients' waiting requests are answered, of a few ms at most, while the card's last visits were short. A driver that holds its calls gets none.

The card that fell silent keeps its hard limit, and with several cards none may take the others' visits.

**What DRV's figures say** (Orange Pi 4 Pro, the radio's card, 2026-12-31 and 2027-01-01): beside four cameras the calls to the driver are 77 to 81 % of the card's time, and without cameras 58 to 65 %. On acc-2 they are half. So the first way alone gives back a fifth of the share where that board runs out of it, and the second way is the one it needs.

## Acceptance criteria

- [ ] Host tests (`tests/network_budget_host.rs`): a card that moves frames is read under a client that asks without a pause; a driver that holds its calls still leaves the clients their time; two busy cards share the visits.
- [ ] QEMU x86-64 with KVM: two runs of `netbench` right after the start, ten starts: no download longer than twice the median of runs begun 9 s after it, and no visit passed over that loses a frame.
- [ ] The wait of another client beside such a download, before and after.
- [ ] `netbench`'s suite says when the card was passed over, so that the next such loss is seen.

## Progress (2027-01-01, then paused with every task by the maintainer's word)

Made on `claude/000-NET-0156-a-busy-card-beside-a-polling-client` at 03f5cd0f84, on top of 205-NET-0155 (0b37ce2a94). It is the second way of the plan: the spare visit comes beside a client that asks too, once the clients have had as long as the last one took, so they keep half of the time at least. A wake by the driver counts as a frame that waits. `netbench` prints how long its calls waited, and the suite prints the card's lines of the minute.

- **Host:** 43 tests of `tests/network_budget_host.rs` pass, among them a busy card beside a client that never pauses, a card whose work never ends, and two busy cards beside a client.
- **acc-2** (x86-64, KVM, 4 CPUs; a trial tree of round 265 with this change, 4c422d10fd): ten starts, two runs of `netbench` each. The second download took 585 to 695 ms, the first 762 to 853 ms. The last start's minute: 1875 visits passed over, 1537 spare ones, 1507 of them beside a client, and no line of segments sent again.
- **The same without this change** (666478815e, four starts): the second download took 5026, 571, 5028 and 5063 ms. The longest wait of a call in the eight downloads was 1.5 to 6.8 ms, once 31 ms.

**Left:** the same waits with the change (1f28910a33, t335 on acc-2, with "x86: network"); "aarch64: network", TLS on both and the crates' host tests (t336 on x32-128); a run on the A733 (DRV). Both runs were going on when the pause came, and their logs stay on the machines. Runs begun 9 s after the start were not measured again.

## Related

[205-NET-0155](205-NET-0155-a-busy-cards-share-while-nobody-waits.md), 550-NET-0032 (the share), 801-NET-0093 (the line that counts the visits passed over), 205-NET-0146 (the loop woken by its cards), 000-NET-0152 (a client waits in the stack instead of polling).
