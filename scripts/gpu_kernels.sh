#!/usr/bin/env bash
# The Ryzen GPU's kernels (178-DRV-0128): gfx9_compute/kernels built by the pinned nightly's own AMDGPU target for
# gfx90c (core from rust-src, linked by rust-lld) into OUT/gfx9_kernels.elf, a code object gfx9_compute loads.
# Usage: scripts/gpu_kernels.sh OUT
set -euo pipefail
cd "$(dirname "${BASH_SOURCE[0]}")/.."
out=${1:?usage: $0 OUT}
mkdir -p "$out"
RUSTFLAGS="-C target-cpu=gfx90c" cargo build --quiet --release --manifest-path gfx9_compute/kernels/Cargo.toml \
    --target amdgcn-amd-amdhsa -Z build-std=core --target-dir "$out/target"
cp "$out/target/amdgcn-amd-amdhsa/release/gfx9_kernels.elf" "$out/gfx9_kernels.elf"
