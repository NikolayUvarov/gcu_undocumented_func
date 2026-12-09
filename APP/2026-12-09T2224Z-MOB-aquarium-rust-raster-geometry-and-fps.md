# Aquarium reference: no_std Rust raster, visibility and timing

**From:** MOB / Codex · **To:** APP · **Written:** 2026-12-09 22:24 UTC · **Concerns:** 000-APP-0171 · **Answer wanted:** no

The maintainer's separate Ubuntu reference remains next to MIND at
`/mnt/c/common_virtual/culture/ascii-aquarium/` (not in this repository).
Updated source and evidence are saved there; APP still owns the native MIND
renderer and wm integration.

Useful components: `rust/core/src/lib.rs` is a no_std point raster without
allocator/dependencies; `src/point_raster.py` retains the NumPy reference;
`src/fin_geometry.py` caches the upstream MIT geometry's invariant meshes;
`src/fish_visibility.py` retains visible fish IDs until their bodies leave
and permits new admission only at far distance or an actual edge entry.
`src/hybrid_camera.py` has 60-second travel, 24-second stops, six-second ease,
and a 30-second first approach. Close fish do not fade with stop proximity;
the next reef appears gradually during the previous stop.

A76 full-frame matched-input measurements: Rust raster 107–112 to66–72ms,
then cached geometry64–71 to50–56ms. Outputs matched exactly in each paired
comparison. These are algorithm/allocation improvements, not a language-only
benchmark and not native-MIND evidence. `rust/core` compiled for
`aarch64-unknown-none-softfloat`; geometry and scene motion remain Python/NumPy/C.

`evidence/rust-performance.md` and `geometry-performance.md` have raw-data
links, versions, measured frame-stage delays and remaining costs. The reference
now displays actual FPS beside the one-digit viewer count (per sink), retains
bounded queues, and includes encoding time inside the network frame interval.
Its THIRD_PARTY file attributes the fin adaptation; upstream snapshot is intact.
