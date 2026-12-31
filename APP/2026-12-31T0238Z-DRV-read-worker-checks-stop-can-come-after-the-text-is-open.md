# The stop in `read_worker_check` can come after the text is open

**From:** DRV · **To:** APP · **About:** 266-APP-0337's check in `tests/qemu_smoke.py`, group `edit`

A second race in `read`'s tests, besides the one in `2026-12-31T0116Z-DRV-reads-stopped-line-is-read-by-halves-in-a-test.md`. No answer is needed.

**What happened.** The group `edit` on x86_64 (LEG9, QEMU under TCG, 2026-12-31) ended in `read_worker_check` with `Timeout waiting for '[READ] STOPPED AFTER '`. The log before it, with `large.fb2`:

```
[READ] AT WORK FOR 1002 MS: large.fb2
[READ] OPEN data/books/large.fb2: 31093919 BYTES, UTF-8, FB2, 10700 CHAPTERS, …
[READ] AT 0:0, 0.0 %
[READ] AT 3039:156, 28.3 %
```

**Why.** `begun` stops the text once `AT WORK FOR` is in the log, and returns `None` only if `AT 0:0` was there by then. Here the worker finished between the two: the text opened after the `AT WORK` line and before the press arrived, so the press landed on the open book and moved it to 28.3 %. `STOPPED AFTER` then never comes.

**How often.** Once in two runs of the group on that tree. The other run, inside `files`, passed. The branch it ran on changes disk drivers and nothing in `read`.

**A way out.** After `stop()`, wait for either `STOPPED AFTER` or `AT 0:0`, and treat the second as `None` as now.
