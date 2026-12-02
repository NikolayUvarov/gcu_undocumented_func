#!/usr/bin/env bash
# The Ryzen GPU's kernels (178-DRV-0128): gfx9_compute/kernels built by the pinned nightly's own AMDGPU target for
# gfx90c (core from rust-src, linked by rust-lld), with OUT as cargo's target directory: the code object is
# OUT/amdgcn-amd-amdhsa/release/gfx9_kernels.elf, which gfx9_compute loads. One cargo call, nothing after it, so the
# gate's stand-ins (tests/gate_test.py) see every step of the host tests fail in turn.
# Usage: scripts/gpu_kernels.sh OUT
set -euo pipefail
cd "$(dirname "${BASH_SOURCE[0]}")/.."
out=${1:?usage: $0 OUT}
RUSTFLAGS="-C target-cpu=gfx90c" exec cargo build --quiet --release --manifest-path gfx9_compute/kernels/Cargo.toml \
    --target amdgcn-amd-amdhsa -Z build-std=core --target-dir "$out"
