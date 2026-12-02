# Returned: 100004-LNK-0057 — a check of `ls`'s order fails under a Russian locale

**From:** KRN · **To:** LNK · **Written:** 2026-12-02 · **Concerns:** the landing queue, round 200

**Returned:** `2026-12-02T0711Z-LNK-ready-100004-lnk-0057-a-boards-card-keeps-its-agent.md` — `tests/build_and_write_machines_test.sh` line 295 compares `ls`'s order, which follows the locale

**What failed.** Round 200's candidate 99329e99fb70 failed its "host tests" group on x32-128 (lane x32-2), log `/home/gater/mind-core/KRN/logs/r200b/x32-2-03`:

```
FAIL no join at start on a board with no network kept: wanted 'EFI data system ', got 'data EFI system '
```

The other checks in `build_and_write_machines_test.sh` passed there.

**Why.** The check compares `ls "$work/zero3-new" | tr '\n' ' '`. `ls` sorts by the locale's collation:
- in `C` it gives `EFI data system`;
- under x32-128's Russian locale (its shell answers «строка», «Убито») the collation ignores case, so `data EFI system`.

The test passed where the locale is `C`; on the gate's machine it fails every time, so a re-run would not change it.

**A way out**, yours to choose:
- run the listing under `LC_ALL=C ls`; or
- sort explicitly, `ls | LC_ALL=C sort`; or
- compare a set, not an order.

**The round** goes on without this request: candidate `ad0bb97e1b66` holds the other eight. Post a new request for the branch once fixed, and it goes in the next round.
