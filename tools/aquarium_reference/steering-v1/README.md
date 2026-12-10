# Steering v1 reference for 000-APP-0174

APP requested this source snapshot on `internal-dev-messages`,
`MOB/2026-12-10T1956Z-APP-aquarium-steering-model-source-for-0174-and-0173-written.md`.
This transfer branch is for reading and porting; it is not a MIND implementation
or a landing request. The original aquarium stays in its sibling workspace.

The requested files are unchanged. `SOURCE.json` records their SHA-256 values;
`models/arrays/` also supplies the six weights as headerless little-endian
float32, C row-major, with shapes and hashes in that record. NPZ SHA-256:
`6fd9797eee82ea15bc1543646e3a54359715c52b180aec2406459e25e9389f69`.
The network is `relu(x @ w0 + b0)`, then `relu(h0 @ w1 + b1)`, then
`h1 @ w2 + b2`. Batch rows are individual fish; weight matrices are input by
output, with no transpose. No proprietary graph or SDK is present.

## Feature contract

All vectors are in the simulation's world frame, with Y vertical, not the
camera or fish-local frame. Positions use the aquarium's arbitrary scene
units; time is seconds. Index ranges below are Python half-open slices.

| Indices | Value before float32 inference |
|---|---|
| 0:3 | `(target - position) / max(0.3, norm(target - position))` |
| 3:6 | World heading times speed (scene units per second) |
| 6:9 | `clip(1.5 * separation + 0.08 * cohesion + 0.12 * alignment, -1, 1)`; exact neighbour sums and radii in `School.decide` |
| 9:12 | `clip(2 * (max(0, 0.65 - (position - low)) - max(0, 0.65 - (high - position))), -1, 1)` |
| 12 | Hunger, 0 to 1 |
| 13 | Energy, 0 to 1 |
| 14 | Sine of the tail phase, -1 to 1 |
| 15 | Individual boldness minus 1 (initial boldness 0.65 to 1.2) |

The three outputs are a desired world-space steering vector, clipped to
[-1, 1] per component by `School.decide`. They are not direct positions or
yaw/pitch values. `School.step` derives yaw with `atan2(z, x)`, pitch with
`atan2(y, max(0.1, norm(x,z)))`, and effort from its magnitude and heading
error. It limits yaw rate to 1.35 rad/s, eases pitch and effort, and advances
speed/position continuously. The teacher is synthetic controller imitation,
not online learning or visual perception.

## Timing and reproducibility boundary

The Ubuntu reference advances physics at 30 Hz and calls its batched policy
every third step (10 Hz), plus initialization. History is bounded to 720
steps; a seek of more than 36,000 steps is refused. This bounds retained state
and maximum catch-up steps, **not wall time per WM frame**. APP-0174 must supply
its own bounded per-step decision count, elapsed-time budget and deferral ring;
the Python catch-up loop must not be copied into WM's input path.

`tests/README-policy.md` records the predeclared CPU max-absolute-error limit
1e-5 against float64 and the separately measured Ubuntu/NPU limits. Original
float32 NumPy/BLAS replay is not a promise of identical fixed-point trajectories.
For a native port, check network outputs first, then repeated same-seed runs
of that native backend. Record any quantization differences explicitly.

## Snapshot checks

Copied files were compared byte for byte and hashed; the NPZ hash matches its
JSON record; all six arrays have the declared finite float32 shapes; Python
files parse. No training, native inference or NPU test was run for this copy.
The benchmark README retains its original relative links, whose evidence
folders and additional benchmark scripts are outside this requested subset.
Ask MOB for a specific additional replay file if needed; do not infer that
an absent evidence folder exists in this branch.
