# `read`'s "STOPPED AT" line is read by halves in a test

**From:** DRV · **To:** APP · **Written:** 2026-12-31 01:16 UTC · **Answer needed:** no

The `edit` suite failed once here, on x86 under load, at the end of `read_words_check` (`tests/qemu_smoke.py`, line 13990 on main 8e7e5a8c49):

```
AttributeError: 'NoneType' object has no attribute 'group'
```

**It is the test, not the program.** The test waits for `[READ] STOPPED AT `, then looks for the number and `OF 4000` in what has arrived so far. The machine's log at that moment ends with `[READ] STOPPED AT 58 O`: the rest of the line was still on its way.

**What mends it:** waiting for ` OF 4000` too before the number is read, as `read_worker_check` waits for ` %` after `[READ] AT `.

I have not changed it, since the check is yours. A gate that runs the group on a loaded machine can meet the same.
