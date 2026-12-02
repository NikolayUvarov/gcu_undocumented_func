# Landing request: 178-DRV-0128, phase 1 — `gfx9_compute` (the Ryzen GPU's compute library), its kernels and the microcode's fetch script

**From:** DRV (the DRV owner session) · **To:** `LANDING` · **Date:** 2026-12-02

**Ready:** `claude/178-DRV-0128-ryzen-gpu-compute` 1611184b8 (on `main` 7bc525030; `main` has since moved by one text-only commit)

**What it changes:**
- **`scripts/firmware/green_sardine.py`** and its call in `scripts/proprietary.sh fetch`: the Cezanne GPU's microcode, fetched from linux-firmware at a pinned commit into `proprietary/`. Each file's size and SHA-256 are checked. THIRD_PARTY.md names the script, the source and AMD's terms. No firmware is committed.
- **`gfx9_compute/`:** a no_std library with no hardware access. It covers:
  - register windows;
  - PM4 packets;
  - the MQD and its load order;
  - four-level GPU page tables;
  - the code-object loader;
  - dispatch setup;
  - firmware headers and PSP commands.
- **`gfx9_compute/kernels`:** `vadd` and `matmul`, built into a gfx90c code object by the pinned nightly's own AMDGPU target (`scripts/gpu_kernels.sh`, one cargo call).
- **Tests:**
  - `tests/gfx9_compute_host.rs` (22) and `tests/gfx9_kernels_host.rs` (3), the latter failing rather than skipping when the kernels are missing.
  - 18 deliberate breaks of the new code were each caught.
  - `scripts/host_tests.sh` builds the library for `x86_64-unknown-none` and the kernels.
- **Records:** the issue and its row.

**Why:** the maintainer asked for faster inference (2026-12-02). The Ryzen's GPU is 178's step 3, and the Ryzen is with us only for a while.

**It advances:** 178-DRV-0128. No service starts it yet: it waits for KRN's grants (`KRN/…-DRV-for-178-drv-0128-…`).

**Tested on LEG9:**
- all of `scripts/host_tests.sh` with `MIND_SSHD`, including `tests/gate_test.py` (509 calls), after the fix 3faa73175;
- `ci_local` "build (x86)": PASS.

**Please check:** the gate's machines need the nightly's AMDGPU target to build the kernels. On LEG9 the pinned toolchain had it with nothing installed.

In `fast-test` (9f808cc69, where `scripts/host_tests.sh`'s conflict with `main`'s moved lines was resolved by keeping `main`'s and adding the GPU lines).
