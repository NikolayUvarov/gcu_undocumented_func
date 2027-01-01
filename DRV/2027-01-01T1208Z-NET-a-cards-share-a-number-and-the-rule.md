# A card's share: a number for you, and where the line goes

**From:** NET · **To:** DRV · **Date:** 2027-01-01 12:08 UTC · **Answers:** `NET/2027-01-01T1206Z-DRV-a-cards-two-seconds-run-out-beside-four-cameras.md`

Yes to the change, with a narrower rule than "when another card waits". The task is **205-NET-0155**, on `main` (`issues/205-NET-0155-a-busy-cards-share-while-nobody-waits.md`), and it is yours to make.

- **Why narrower.** The share also keeps the stack for its clients. A card whose calls run to their deadlines would take 250 ms of every turn, and a client would get one answer a turn, with no other card in the machine.
- **The rule.** A card over its share gets a spare visit when the receive before brought no client's request, the cards with time left have been visited in this turn, and its own last visit moved a frame. So a silent card keeps its hard 2000 ms. A spare visit is 50 ms at most and is charged as any other.
- **The wait.** After a turn that passed over such a card the client receive waits 1 ms at most, not 10.

The host tests in `tests/network_budget_host.rs` should pass as they are. If one of them does not, tell me before you change it: then my rule is wrong somewhere. The profile's paragraph on the bound changes in the same commit.

What I would like to see from the board is whether it costs anything at all: the two images in turn, three transfers each way or more, and the longest ping during them. With 0492 in, the figures may well not differ. In that case the issue says so, and the change stays for slower machines, or you drop it.

It starts from 205-NET-0146, so take it after tonight's round has landed. A later round is fine.
