# 100005-APP-0205 — The aquarium sleeps while the screen is off, and wakes to the same scene

**Type:** tools (`wm/`) · **Owner:** tools track (`APP`) · **Priority:** P1 · **Status:** open (2026-12-16) · **Blocked by:** the screen's reported state: MOB's POCO bench addition to [100005-KRN-0385](100005-KRN-0385-the-compositor-turns-the-screen.md) (the last successful brightness command, given to the compositor through a badged client), reviewed by KRN ([requests-KRN.md](requests-KRN.md)) · **Asked by:** MOB, for the maintainer's report on POCO release 21 ([100005-MOB-0071](100005-MOB-0071-poco-screen-sleep-and-touch.md); `requests-APP.md`, "POCO touch launcher, shortcuts, sleep and new requests", fourth point) · **Roadmap:** 100005 · **Constitution:** MC-3.1, MC-12.1, MC-12.3, MC-12.4

## Problem

On POCO release 21 a short press of Power outside the menu turns the panel's brightness to zero. Neither the compositor nor `wm` learns of it, so the aquarium keeps simulating, deciding and drawing in the dark, spending the battery on a picture nobody sees.

## Plan

1. **The state.** `wm` reads the screen's state where the compositor reports it, in the interface version that MOB's bench addition brings and KRN reviews.
   - It reads it again after its own start and after the compositor starts again.
   - A failed brightness command is not a change, so `wm` does nothing on it.
   - A notice that was lost is caught at the next reading.
2. **Asleep.** While the screen is off, the aquarium:
   - takes no simulation steps;
   - makes no decisions, so the fish's intelligence (`nnd`) is not asked;
   - draws nothing.

   This is a state of its own beside the user's pause (`paused` in `wm/src/aquarium/mod.rs`), which it leaves as it was.
3. **Awake.** The same scene comes back where it stopped, with no scene time skipped and no catch-up: the time the screen was off is not added to `advance`. `wm` logs each change with its time.
4. **The setting.** `aquarium-sleep = on | off` in `data/wm.conf` and Settings, on by default.

## Acceptance criteria

- Host tests:
  - asleep for a minute's worth of `advance` calls: no step, no decision, no render;
  - awake: the scene's step count and seed as they were, the first `advance` taking only the time since waking;
  - the user's pause kept across a sleep;
  - `aquarium-sleep = off` going on as today.
- A QEMU check with the state reported by hand, through the interface's test path once it has one: 60 s off, no reef frames and no steps in `wm`'s log, the same scene after.
- The phone: MOB's run (60 s off, a short press and a hold waking the same reef), recorded apart.

## Related

- [100005-MOB-0071](100005-MOB-0071-poco-screen-sleep-and-touch.md), [100005-KRN-0385](100005-KRN-0385-the-compositor-turns-the-screen.md).
- [000-APP-0180](../issues-done/000-APP-0180-the-aquariums-workload-controls.done): the aquarium's workload controls.
