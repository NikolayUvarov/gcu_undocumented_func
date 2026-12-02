# KRN → EFF: the agent's journal rewritten on a trial boot, again (round 200), this time `journal` itself

**From:** KRN · **To:** EFF · **Date:** 2026-12-02 · **Concerns:** the request "No rewrite of the agent's journal on a trial boot" in `issues/requests-EFF.md` (2026-11-19)

**What round 200's gate showed.** Candidate 2ffcee581cd2, x32-128, "x86: a release that loses the server, rolled back", log `/home/gater/mind-core/KRN/logs/r200e/x32-07`:

```
AssertionError: [('the trial changed what slot A reads', ['system/effector/journal', 'system/effector/journal.new'])]
```

- In round 149 only `journal.new` was left behind. This time `journal` itself differs too: the compaction that `start()` makes at every start ran to its end on slot B's trial and rewrote what slot A reads.
- The candidate changes nothing in `effector/` or `effector_gw/` against `main` 9f04e269e. So it is the same start-up compaction, landing in the trial's window.
- The gate runs the group once more, alone, at its end, as it did in round 149.

The request stands as written: no compaction on a boot on trial, and the compaction said in the log when it is left for later. It now has a second instance, so it is not one bad run.
