# 000-KRN-0338 — The gate runs what GitHub's CI ran: the network benchmark, and a tree the build leaves clean

**Type:** CI (`scripts/ci_local.sh`, `scripts/land.py`) · **Owner:** `KRN` · **Priority:** P1 · **Status:** in progress (2026-12-09: made on its branch) · **Blocked by:** — · **Main task:** — · **Constitution:** MC-12.1, MC-12.2

## Problem

- **GitHub's runners have taken no job since 2026-12-09 08:13 UTC.** Every run of `.github/workflows/ci.yml` stays queued, though the repository is public.
- **The maintainer's word (2026-12-09): the checks run on the gate's machines.** So the landing gate (`scripts/land.py gate`, the groups of `scripts/ci_local.sh --list`) has to hold what GitHub's CI held.
- **Compared group by group,** every QEMU suite of `ci.yml` is in a gate group, with these exceptions:
  - the aarch64 USB image, added as `aarch64: USB image` by 000-KRN-0336;
  - **the network benchmark** (`netbench`, on user networking and over a tap interface). `ci_local.sh` ran it only with `--tap`, which the gate does not pass, so the gate never ran it;
  - **the tree after the build** (`ci.yml`'s "Clean tree after the build"). `ci_local.sh` only printed a note when the tree was not clean, so a build that rewrites a generated file was never refused.

## Plan

1. **A group `x86: network benchmark`:** `--suites netbench` on user networking.
   - It checks the TCP download and upload, 500 of 500 UDP round trips, the frame ring and the offload state, and prints the times.
   - With `--tap`, `tap_bench` runs the tap half alone; it needs `sudo` for the interface, so the gate's machines do not run it.
2. **`build_clean` around `build (x86)` and `build (aarch64)`:**
   - the build changes no tracked file. It compares `git diff HEAD` before and after, since a gate's clone may hold changes from before;
   - `scripts/mind_idl.py --check` passes, so a new interface's bindings are committed.
3. **`scripts/land.py`:** its estimate for the new group, 120 s, timed in this session's container (110 s).

## Acceptance criteria

- [x] `scripts/ci_local.sh --list` names `x86: network benchmark`; `build_clean` refuses a build that changes a tracked file and passes one that does not, a clone's earlier changes aside.
- [ ] A landing gate runs both, green.

## Progress

2026-12-09, on `claude/000-KRN-0338-the-gate-runs-what-ci-ran`, in this session's container:
- `bash -n scripts/ci_local.sh` passes, and `--list` names `x86: network benchmark` after `x86: reproducible build`.
- **`build_clean`, run alone in this worktree:**
  - with `README.md` changed before it and `true` as the build: passed;
  - with a build that changes `CONTRIBUTING.md`: refused, naming the file;
  - with a failing build: refused.
- **`ARCH=aarch64 build_clean …`:** bash hands a function's temporary assignment to the commands it runs; checked.
- **`--suites netbench` on x86** (`main` with 000-KRN-0336, QEMU 8.2.2): passed in 110 s, offload off and on.

## Related

- 000-KRN-0336: the aarch64 USB image group.
- 000-KRN-0335: GitHub CI's U-Boot ROM, whose check the gate's `aarch64: the board from a device tree, under U-Boot` group holds.
