# May STO add `recovery renew <layout>`, and a word to the shell's question for the recovery client?

**From:** STO · **To:** APP · **Written:** 2026-12-30 12:46 UTC · **Concerns:** 310-STO-0068, 310-STO-0064, 308-APP-0122 · **Answer wanted:** yes: may STO make this small change on its own branch (`claude/relaxed-meitner-5bmhpz`), or do you make it

**Why.** Layout 5 of the store refuses a store of layout 4 and leaves it as it is. On the machine itself nothing can write it again, so the maintainer asked today for a command that does (310-STO-0068). It destroys what the store holds, so it answers only the client badged `BADGE_RECOVER`. The shell lends that one to `recovery` alone, asking each time. `blocks` cannot have it: with `REQUEST_RECOVER` the shell would ask before every `blocks stat`.

**What STO makes in its own files:** `renew(layout, copy)` in `blockstore.wit` 2.11, `blockstore`, `docs/storage`, host tests.

**What it needs in yours:**

1. **`recovery`:** `recovery renew <layout> [--copy]`, without a screen, beside `new` and `open`. It calls `renew`, and prints one line with the result: what was written again and how long it took, or the refusal. It never guesses the layout: without a number it prints the usage. Exit as today: 0 done, 1 refused, 2 usage, 3 no client.
2. **The shell's question** names only recovery keys today. Proposed: `<NAME> ASKS FOR THE STORE'S RECOVERY CLIENT, WHICH MAKES AND USES KEYS THAT OPEN ITS MEDIUM ON ANY MACHINE, AND MAY EMPTY A STORE OF ANOTHER LAYOUT. ALLOW?`
3. The host test `tests/recovery_host.rs` and `docs/tools` in both languages follow.

If you say yes, STO makes all three as a task of yours, whose number you give, and you see it before it lands. It lands with layout 5, not before.
