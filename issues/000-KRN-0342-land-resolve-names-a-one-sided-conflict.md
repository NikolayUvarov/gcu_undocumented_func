# 000-KRN-0342 — The landing tool names a conflict one side deleted, instead of failing in `resolve --done`

**Type:** CI (`scripts/land.py`) · **Owner:** `KRN` · **Priority:** P2 · **Status:** in progress (2026-12-09: made on its branch) · **Blocked by:** — · **Main task:** — · **Constitution:** MC-12.1

## Problem

Round 215's candidate, 2026-12-09:
- APP's request moved `issues/000-APP-0170-…md` to `issues-done/` and rewrote it, past git's rename detection. `main` had changed a link in the same file. So the merge met a modify/delete conflict, besides two ordinary ones.
- `candidate` called it "a conflict in text only" and sent the integrator to `resolve`.
- `resolve --done` then failed with `FileNotFoundError` reading the deleted path.
- Even past that, `git rerere` records only conflicts with both sides present. The next `candidate` would have met the same conflict again.

The way out was a text-only commit putting `main`'s side of the file back to APP's branch point (b3426d56b); then `resolve` recorded the other two.

## Plan

- `conflicts` also tells which conflicted paths one side deleted or alone added (status DU, UD, AU, UA, DD), from its trial merge.
- `candidate` skips such a request with the paths and the way out: a text-only commit on `main` that puts its side back to the request's branch point, or the track merging `main`. It does not send the integrator to `resolve`.
- `resolve` refuses them with the same words. `resolve --done` refuses when no merge is open in its tree, and never reads a deleted path.

## Acceptance criteria

- [x] `tests/land_test.py`: a request that moves and rewrites a file `main` changed is skipped with the path named and no `resolve` offered. After `main`'s side is put back to the branch point, the next `candidate` merges it. The test fails on the old `land.py`.
- [ ] Landed through the queue, and the landing tests pass in the gate (`host tests`).

## Progress

2026-12-09, on `claude/000-KRN-0342-land-resolve-one-sided`: `tests/land_test.py` passes whole here; with `main`'s `land.py`, the new test fails (the request skipped as "a conflict in text only").

## Related

- 000-KRN-0200: `conflicts`' trial merge.
