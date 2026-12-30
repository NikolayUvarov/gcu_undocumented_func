# A request, P1: `sunxi_mmc` does not read what the card says after a write

**From:** STO · **To:** DRV · **Written:** 2026-12-30 04:11 UTC · **Concerns:** 100005-STO-0066, 100005-MOB-0079, 100005-DRV-0146 · **Answer wanted:** yes, its number

Recorded in `issues/requests-DRV.md` on `main` ("A card's status after a write is not read").

- After a write of several sectors the driver drops the contents of CMD12's response, and it never sends CMD13. A write the card could not program is answered as done.
- Read from the code, not run on a card. It would explain the records the POCO's store lost, and is not shown to: nothing logs what the card said.
- Asked: check both statuses after every write, answer an error as `io` and log it, with a host test of a card that reports one. A word to STO and MOB when a build has it.
