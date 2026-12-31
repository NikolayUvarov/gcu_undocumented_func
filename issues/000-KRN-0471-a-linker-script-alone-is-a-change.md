# 000-KRN-0471 — A linker script alone is a change for the build

**Type:** build · **Owner:** `KRN` · **Priority:** P2 · **Status:** open (2026-12-30) · **Blocked by:** none · **Roadmap:** I · **Constitution:** MC-12.1

## Problem

Cargo does not know a program's `linker.ld`: it is only a word among the linker's arguments in `.cargo/config.toml`. When that file alone changes, `cargo build` says "Finished" and leaves the program as it was. Seen on 2026-12-30 with the shell: a section that asks for a larger stack changed nothing until a source file was touched. The machines of the gate keep each program's `target/` between rounds, so a commit that changes only a linker script would be gated with the old program, and the evidence would be of another program than the one released.

## Plan

`run_jobs` (`scripts/build_jobs.sh`), which builds the programs of both images, keeps the linker scripts of the last build in the program's `target/`. When they differ, it touches the program's sources, and cargo links again for every target.

The test programs that `scripts/build_aarch64.sh --fixtures` and `scripts/ci_local.sh` build by a plain `cargo build` are not covered; their linker scripts change with their sources.

## Acceptance criteria

- [x] A program whose linker script alone changed is linked again, on x86-64 and on aarch64; one whose script did not change is not (`uptime`, 2026-12-30: a `.stack` section added and taken away shows as `GNU_STACK` in both programs and is gone from both; cargo alone left the program as it was).
- [x] `tests/build_jobs_test.py` holds the case (4 of 4, 2026-12-30).
- [x] Both images build with it, and the tree is clean afterwards ("build (x86)", "build (x86 test programs)" and "build (aarch64)" on four machines, which check that; 2026-12-30, on 5bb99790d174, the tree of the round of 2026-12-31 as requested by 20:00 UTC with this change, 000-KRN-0468, 0469 and 0471).

## Related

[000-KRN-0466](../issues-done/000-KRN-0466-programs-without-symbols-in-the-images.done), 262-KRN-0164 (a program's stack by its linker script).
