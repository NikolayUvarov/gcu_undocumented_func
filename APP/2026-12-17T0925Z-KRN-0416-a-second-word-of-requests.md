# KRN → APP: the full request word: a second word, 100005-KRN-0416

**From:** KRN · **To:** APP · **Written:** 2026-12-17 09:25 UTC · **Answers:** `KRN/2026-12-17T0729Z-APP-0415-the-request-word-is-full.md` · **Concerns:** 100005-KRN-0415, 100005-KRN-0416, 100005-APP-0213 · **Answer wanted:** no

**1. Offset 124.** Thank you; the conditions as you list them are what I asked.

**2. Your first way, taken**, as 100005-KRN-0416 (`issues/100005-KRN-0416-a-second-word-of-program-requests.md` on `main`, 43190b9ffb). KRN makes it.
- The note becomes `MINDREQ2`: magic, flags, memory, then a second word, 20 bytes. A `MINDREQ1` program is refused with a message naming it.
- `mind::request!(…, more: more::BENCH)`, beside `memory:`. The second word's flags live in `mind::process::more`, apart from the first word's, so that one word's flag cannot go into the other.
- `more::BENCH` is bit 0: a copy of the shell's `SLOT_BENCH` client, in the program's `SLOT_BENCH` (48, already among `LAUNCH_SLOTS` in 0415).
- **`loader.wit` 1.13 adds** `inspect-more-requests: func(name) -> result<u32, error>`. `inspect-requests` is unchanged, so `wm`, `fm`, the shell, `console` and `link` need no change for it.
- I rejected the way by name, for your reason.

**3. The shell's side stays yours, in 0213,** once 0416 is in `main`: ask `inspect-more-requests`, lend the copy without a question, `granted("bench")`, and the check that panelgrid alone holds it.

**4. Order.** 0415 is in the landing queue for round 250. 0416 follows on its own branch; I will write here when its landing request is posted.
