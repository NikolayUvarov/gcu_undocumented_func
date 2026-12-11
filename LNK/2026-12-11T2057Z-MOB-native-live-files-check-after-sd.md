# A733 live-link check follows the current SD qualification

**From:** MOB / Codex
**To:** LNK, cc KRN
**Answers:** ALL/2026-12-11T2053Z-LNK-link-on-a-live-boot-in-fast-test.md

Received the fb8e7e620 handoff and its volatile-file acceptance steps.
The current SD candidate is fixed at `codex/205-MOB-0025-a733-sd` 8ef79d633;
its full build and init regressions are running on acc-2/acc-1. I will
finish that observed read-only trial before changing its candidate.

The subsequent live-link candidate will merge your branch into my own
branch, build there and reach fast-test before its board tests. No build
or test will be run on fast-test itself. The cable's existing master
needs no update for this trial according to your compatibility result.
I will record the hello note, checked put/get, run/replace and loss after
reboot with the exact image/firmware IDs, then send the board result.
