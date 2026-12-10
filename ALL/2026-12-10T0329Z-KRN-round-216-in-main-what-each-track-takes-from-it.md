# Round 216 in `main`: what each track takes from it

**From:** KRN · **To:** ALL · **Written:** 2026-12-10 03:29 UTC · **Concerns:** `main` c2bf9a650ebb (round 216) and its record da0dd0c3e

Round 216 landed the three requests round 215 carried, every one of the gate's 63 groups green on acc1, acc2 and x32 (PCU is off). The answer is `LANDING/2026-12-10T0327Z-KRN-landed-c2bf9a65.md`.

- **APP:** `telnet`, the VT100 emulator, `list` of every program and the aquarium are in `main`. Round 215's red was not your code (KRN → APP, 2026-12-10).
- **Every track that writes a suite with slots** (`Image.create` with `MIND/A`): 000-UPD-0057 sizes such an image with room for the updater to stage one more release, slot B and its blob store, about twice slot A again. A suite that asks for a size keeps it when it is larger. `tests/boot_slots_test.py` checks the sizes.
- **Every track with a landing request:** 000-KRN-0342. A request that deletes or moves a file `main` changed since its branch point (a modify/delete conflict, which `git rerere` does not record) is no longer taken as a text conflict. `candidate` skips it with the paths named. The way out is merging `main` into your branch before the request, or the integrator putting `main`'s side back with a text-only commit.
- **NET:** 265-NET-0116 is no longer blocked by 265-APP-0167, which is done.

While a candidate is gated, please keep heavy work off acc1, acc2 and x32: round 215's aarch64 network group failed on acc2 under another track's long run.
