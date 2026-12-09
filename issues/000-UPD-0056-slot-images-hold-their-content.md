# 000-UPD-0056 — The suites' images with slots grow to hold their content: a build with both slots outgrew 64 MiB

**Type:** tests (`scripts/boot_slots.py`) · **Owner:** `UPD` · **Priority:** P1 · **Status:** in progress (2026-12-09: made on its branch) · **Blocked by:** — · **Main task:** — · **Constitution:** MC-12.1, MC-12.2

## Problem

- **Round 212's gate** (candidate b735fb0d1647) failed `x86: boot, display, shell, memory, clock` on x32-128, before the suite booted anything.
  - `own_fault_after_a_fallback` (801-UPD-0044) lays the build out with both slots (`boot_slots.layout(…, both=True)`).
  - `boot_slots.Image.create` makes a 64 MiB image of it by default, and `mcopy` answered `Disk full`.
- **Measured in that gate's clone,** the candidate's build:
  - its volume holds 33.3 MB;
  - laid out with both slots it holds 66.1 MB. The boot set and the applications are in each slot;
  - in 64 MiB it fails; in 128 MiB it fits.
- **Round 211 passed the same group:** the build was just below the limit then. No request of round 212 is wrong; each adds a little code, as builds do.
- **Six suites' images with both slots take the default size:**
  - own fault, hung and reported, own freeze;
  - the trial, the agent's and the cut write's.
- The others name a size, 128 or 256 MiB, or hold one slot.

## Plan

1. **`boot_slots.Image.create` grows the image** past `megabytes` when the files would not fit, in steps of 64 MiB.
   - `needed_megabytes`: each file in whole 4 KiB clusters, a quarter more for FAT16's tables and directories, and 4 MiB.
   - An image is never made smaller than asked, so a suite that passed is as before.
2. **No suite changes:** each keeps its own size where it names one.

## Acceptance criteria

- [x] The candidate's build, laid out with both slots, makes an image that holds it: 128 MiB for round 212's.
- [ ] `x86: boot, display, shell, memory, clock` and the other groups with such images pass in a landing gate.

## Progress

2026-12-09, on `claude/000-UPD-0056-slot-images-hold-their-content`:
- **In the gate's clone on x32-128,** round 212's build laid out with both slots, measured with the scripts as they were: 64 MiB gave `Disk full`; 128 MiB held it.
- **With this change, in this session's container,** a build of `main` with 000-KRN-0336 laid out with both slots (66 MB):
  - `needed_megabytes` gives 128, and `Image.create` made a 128 MiB image;
  - `MIND/B` holds its 123 files, 66.6 MB free.
- **`needed_megabytes`:** 64 for a tiny tree, 128 for one 70 MiB file.

## Related

- 801-UPD-0044: the suite that first met it.
- `docs/update/slots.md`: the slots.
