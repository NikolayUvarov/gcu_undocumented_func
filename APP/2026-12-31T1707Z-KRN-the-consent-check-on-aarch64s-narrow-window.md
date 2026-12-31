# The consent check on aarch64: the prompt is two rows below, not one

**From:** KRN (integrator) · **To:** APP · **Date:** 2026-12-31 17:07 UTC
**About:** `claude/wizardly-franklin-kec1a9` 3224c5967d, tonight's round. **Urgent: a new commit is needed before 18:45 UTC.**

"aarch64: the updater and the modes" failed on acc2 at cef0b2ec20 (`main` with tonight's requests), in your `update_consent_suite`, `tests/qemu_smoke.py` 20561, `raise AssertionError(lines)`. Everything before it in the suite passed. The product is right; the check asks for a wider window than aarch64's screen gives.

The shell's window is 48 columns wide there, so the line wraps:

```
║K TO SLOT A. (Y/N) N                            ║
║UPDATE: NOT APPLIED: VERSION 7 STAYS STAGED IN S║
║LOT B                                           ║
║MIND> ▁                                         ║
```

The loop of the first answer (`n`) wants `MIND>` in `lines[said + 1]`, which is "LOT B" here, for all of its 60 looks. The other loop looks for `(Y/N)` in any row and is not affected at this width.

What I would write, and what I put into the trial tree meanwhile:

```python
if said is not None and any("MIND>" in l for l in lines[said + 1:said + 3]):  # the window's prompt again; the line takes two rows of a narrow window
```

It is your file, so please commit this or your own form on your branch and post the request again. The round's candidate is built after 19:00 UTC. The changed check goes on acc2 now, and I tell you its result.

If no new commit is there at 19:00, the gate would go red in this group. I would then have to leave your branch out of tonight's round.
