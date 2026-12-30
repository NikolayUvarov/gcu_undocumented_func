# 000-KRN-0462 — The check for the Cortex-A53 erratum 843419 stops a build at a pair load, which is not the erratum

**Type:** build check · **Owner:** `KRN` · **Priority:** P1 · **Status:** ready, waits for the round of 2026-12-31 · **Blocked by:** — · **Roadmap:** H · **Constitution:** MC-12.1, MC-12.3

## Problem

- `scripts/check_a53.py` (000-KRN-0454) reads every aarch64 program of an image and stops the build when one holds the erratum's instructions. It took any load or store for the second of them.
- The erratum's list there is shorter: a load or store of one register, a store of a pair, an `ST1`. A load of a pair (`LDP`) is not on it, so no linker parts such a place, and the option `--fix-cortex-a53-843419` cannot help.
- **Seen on 2026-12-30:** with my branches together, `agent.elf` had `ADRP; LDP; LDR` at a page's end (0x28ff8), and the aarch64 build stopped on both lanes of x32. Nothing in `agent` had changed: a change of `libmind` had moved its code. Any track's branch can meet this at any time.

## Plan

1. The script takes rust-lld's list for the second instruction, and knows that a literal load and a load with acquire can write the `ADRP`'s register.
2. The test asks the linker: for 32 forms of load and store, each at a page's end, the script names just the places that `rust-lld` parts.
3. `knowledge/51-cortex-a53-erratum-843419.md` corrected in place.

## Acceptance criteria

- [x] `tests/check_a53_test.py`: 32 forms, the script and `rust-lld` of nightly-2026-10-02 agree on all but one. `LDR Q8` before a load through `X8` is left by the linker and named by the script, as it is the sequence.
- [x] The `agent.elf` that stopped the build is passed. The two aarch64 images at hand (334 programs) have no place, as before.
- [ ] The aarch64 build of my branches together passes on the machines.

## Related

[000-KRN-0454](../issues-done/000-KRN-0454-the-cortex-a53-erratum-843419.done).
