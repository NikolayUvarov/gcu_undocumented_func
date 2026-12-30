# 800-LNK-0070 — `effector485` starts after a power cut damaged its state, and its state files reach the disk whole

**Type:** tool · **Owner:** `LNK` · **Priority:** P1 · **Status:** in progress (2026-12-31) · **Blocked by:** — · **Main task:** [800](800-mind-link.md) · **Constitution:** MC-6.1, MC-6.3, MC-12.1

## Problem

The development PC (LEG9, Windows) restarted on 2026-12-30 at 21:03:39 UTC, in the middle of a run over the cable. Seen after it:
- **`operations.json` had its full length, 3,794,039 bytes, all zeros.** `effector485` writes a new file and renames it over the old one, but never asks for the data to be put on the disk. NTFS keeps the rename and the length in its journal, not the data.
- **The daemon refused to start:** `operations.json: JSON: a value expected at byte 0`. So the cable, the way back to a machine whose network is gone, was down until someone moved the file by hand.

## Plan

1. **The state files are flushed before the rename** (`operations.json`, `reservation*.json`).
2. **A damaged state file is set aside,** as `operations.damaged-<unix time>`, and said in the daemon's messages. The daemon starts:
   - without the operations, the queue and the results are empty, and an idempotency key used before is new again;
   - without a lease, its holder reserves the machine again.
3. **A file that cannot be read at all** (rights, a disk error) still refuses the start, as before: writing over it would lose what it holds.

## Acceptance criteria

- [x] A host test: files of zeros, cut short, of another shape, not UTF-8 and empty are set aside, the daemon's state starts empty and works, and the next start reads what it wrote.
- [x] The Windows daemon starts with the damaged file of 2026-12-30 in place, and the machine on the cable answers. (2026-12-30, 21:43 UTC, below.)

Evidence for the tool on this PC only (MC-12.1). That the flush is enough on a power cut follows from what Windows promises for it, and is not shown by a cut made on purpose (MC-12.3).

## Progress

- **2026-12-31, made** (`tools/mindlink/src/bin/effector485/ops.rs`: `write_whole`, `read_kept`). The tool's tests pass (48).
- **2026-12-30, 21:43 UTC, on LEG9 with the file of zeros put back in place** (3,794,039 bytes). The daemon started and said: `operations.json: damaged (JSON: a value expected at byte 0); kept as …operations.damaged-1798667008. The queue and the results start empty: an idempotency key used before is new again`. The MacBook Pro on the cable answered a `list` through it 34 s later. Then the last good history was put back, and the daemon read its 165 operations.

## Related

[800-LNK-0022](../issues-done/800-LNK-0022-effector485-hangs-after-a-cancel.done), [800-LNK-0017](../issues-done/800-LNK-0017-effector485-page.done), `tools/mindlink`.
