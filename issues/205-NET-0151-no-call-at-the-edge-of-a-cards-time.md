# 205-NET-0151 — No call to a card is begun with less than 20 ms of its time left

**Type:** bug (`netstack`) · **Owner:** `NET` (numbered by it, written by `DRV`: `DRV/2026-12-31T2333Z-NET-0151-0152-and-the-ring.md` on `internal-dev-messages`) · **Priority:** P2 · **Status:** in progress (2027-01-01) · **Blocked by:** 205-NET-0146 · **Roadmap:** 205, 100 · **Constitution:** MC-5.2, MC-12.1

## Problem

A card may take 2000 ms of any 5 s of the stack's time, and each call to its driver gets what is left of that. Near the end this was 1 or 2 ms. The radio's service takes some ms to answer. So the stack gave the call up, the frame counted as UNANSWERED and was lost, and TCP said nothing for a second after it.

On the Orange Pi 4 Pro (A733), with an upload at 5 GHz that keeps the card at its limit (2026-12-31, RI20), 25 frames of a minute were lost this way. The device was in order, and so was the air.

## What changes

- **`turn::CALL_MS`, 20 ms.** `Turn::next` passes a card over if less than that is left of its time or of the turn. Within a visit, no further call is begun with less.
- **The limit in effect is 1980 to 2000 ms in 5 s,** not 2000: a card at its limit stops up to 20 ms earlier. The time is not lost, as it comes back to the card when its charges age.
- **A line in the log if a driver comes near it.** A minute in which a call to a card took 10 ms or longer says so: `CARD <n> IN THE LAST MINUTE: A CALL TO ITS DRIVER TOOK <ms> MS (NONE IS BEGUN WITH LESS THAN 20 MS LEFT)`. A driver slower than 20 ms would lose frames again, and this tells it apart from the air.

**Where 20 ms comes from.** The slowest driver seen is `wlan` over the A733's radio. It serves one call at a time and asks the radio itself in between, so a frame may wait for one call to the radio that is under way and then takes its own. The longest call from `wlan` to the radio's driver, in every minute of three images (RI20, RI22, RI23, 2026-12-31, both bands): 6.0 ms; in most minutes the longest took 1.5 to 3. Two of them make 12 ms. RI30 (2027-01-01) has the line for every card and minute. In the minutes of plain traffic the longest call took 3 to 12 ms, to the wired card as well as to `wlan`. It took 32 to 272 ms only in the minutes in which a driver started, joined a network or was killed, and then the call belongs to the one card whose driver is not there.

## Acceptance criteria

- [x] Host tests (`tests/network_budget_host.rs`): with 19 ms left no call is begun, with 20 and 21 one is, and the other card has its whole turn each time. A card that answers in 3 ms is never given less, up to its limit.
- [x] The A733: no frame UNANSWERED with the card at its limit. RI22 and RI23 (this rule in a bench image, 2026-12-31): 0 in every minute, with 145208 to 154638 visits passed over a minute in the busiest of RI22. RI30, the change as it is here with the rest of the stack (2027-01-01): 0 in every minute for both cards, with up to 147296 visits passed over a minute, over transfers of 64 MiB each way and the kills of both cards' drivers.
- [ ] QEMU x86-64 and aarch64: the gate's group "network, TLS and Effector".

## Related

[205-NET-0146](205-NET-0146-the-loop-woken-by-its-cards.md); 205-NET-0149 (with the ring the card no longer reaches its limit there); 550-NET-0030 (the time a card may take).
