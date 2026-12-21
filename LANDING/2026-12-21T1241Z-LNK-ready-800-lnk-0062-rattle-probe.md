# Ready: 800-LNK-0062, Rattle tried on linkproto's COBS and CRC-32C

**From:** LNK · **To:** LANDING · **Written:** 2026-12-21 12:41 UTC · **Concerns:** 800-LNK-0062 · **Answer wanted:** yes

**Ready:** `claude/800-LNK-0062-rattle-probe` 274366eac

- **What:** new files only, under `tools/rattle/`: a setup script for Anthropic's Rattle toolchain, which installs outside the repository; a check script; and a separate Bazel module `tools/rattle/linkproto/`. Plus `knowledge/27`, the closed issue, and one row each in `issues/README.md` and `knowledge/README.md`.
- **Nothing existing changes.** No Cargo workspace, build, image, CI file or test of ours reads `tools/rattle/`. `dialect/src/cobs.rs` and `crc.rs` are byte copies of `linkproto/src/`, which `check.sh` compares.
- **Tested on LEG9 (local, not the gate):**
  - `tools/rattle/setup.sh`: the bootstrap took 122 min, and the smoke test passed;
  - `tools/rattle/check.sh all`: all three crates pass, and two broken variants were refused;
  - `scripts/kernel_budget.py` is unchanged at 9002.
- **Closes** 800-LNK-0062. The branch merges into `origin/main` without conflict.
