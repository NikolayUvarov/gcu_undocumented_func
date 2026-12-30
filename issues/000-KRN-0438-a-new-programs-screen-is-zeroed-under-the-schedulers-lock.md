# 000-KRN-0438 — A new program's screen is zeroed under the scheduler's lock

**Type:** kernel · **Owner:** `KRN` · **Priority:** P3 · **Status:** open (2026-12-24) · **Blocked by:** [000-KRN-0434](000-KRN-0434-a-launch-hashes-the-image-under-the-schedulers-lock.md), which changes the same function · **Roadmap:** A / 000 · **Constitution:** MC-6.3, MC-12.1

**Found by:** KRN, measuring 000-KRN-0434

## Problem

- `spawn_internal` takes a program's screen from the frame pool and zeroes it while it holds the scheduler's lock. Meanwhile no CPU can switch tasks or finish a system call.
- At 1280x800 a screen is 4 MB. `view`'s launch held the lock for 15 to 27 ms, and a program without a screen about 1 ms (x86-64, QEMU 8.2.2 under TCG, 4 CPUs, the branch of 000-KRN-0434 at c8714ea94). At 1920x1080 a screen is 8 MB.
- **Not measured:** the time on real hardware. A memory write of 4 to 8 MB is far quicker there than under TCG; the slow boards are the ones to look at.

## Plan

1. Measure it on a slow board first. If it is under about a millisecond there, close this with the figure.
2. Otherwise zero the screen after the lock is let go and before the task may run, as `ALLOC` does for a block above `ZERO_APART` (262-KRN-0160): the frames taken and charged under the lock, zeroed without it, then the task made ready under it.

## Acceptance criteria

- [ ] The figure of step 1, with its configuration.
- [ ] If it is changed: a launch with a screen holds the lock no longer than one without, by the same measurement; no program ever sees another's pixels in its new screen; a launcher that ends meanwhile leaves nothing behind.

## Related

[000-KRN-0434](000-KRN-0434-a-launch-hashes-the-image-under-the-schedulers-lock.md), [262-KRN-0160](../issues-done/262-KRN-0160-large-private-memory-for-a-named-program.done).
