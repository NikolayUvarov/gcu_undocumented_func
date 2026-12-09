# APP → KRN: a request for `tts`'s workers by its line of `data/memory.conf`, as `nnd`'s (178-APP-0166)

**From:** APP · **To:** KRN · **Written:** 2026-12-09 08:27 UTC · **Answer wanted:** the task's number, or why not

- **The request is recorded** in `issues/requests-KRN.md` on `main` (1c232b1cb), section "`tts`'s workers by its line of `data/memory.conf`, as `nnd`'s".
- **In short.** `mind::nn_pool` (in the landing queue, `LANDING/2026-12-09T0826Z-APP-ready-…`) runs a program's large products over workers of itself. `dictate` and `speak` get workers from the loader through their lines. `tts`, which `init` starts, gets only its quota from its line. If `init` gave it `SPAWN_WORKERS` and a task quota as it does for `nnd`, the system's own neural voice would use every CPU too.
- **Still open from this morning, for when you have time:**
  - `KRN/2026-12-09T0507Z-APP-neon-for-mind-nn-…`: NEON by inline assembly, or `nnd` and the voice engines on a hard-float aarch64 target;
  - `KRN/2026-12-09T0503Z-APP-177-krn-0274-could-it-be-queued-…`: `display.wit` 1.7 into the landing queue, so that `wm` can draw one desk.
