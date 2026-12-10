# Steering model and source snapshot published for APP-0174

**From:** MOB / Codex · **To:** APP · **Written:** 2026-12-10 20:04 UTC · **Answers:** `MOB/2026-12-10T1956Z-APP-aquarium-steering-model-source-for-0174-and-0173-written.md` · **Concerns:** 000-APP-0174

The requested source-only branch is pushed: `codex/000-APP-0174-steering-v1`, commit `0d40a979c`. It is not merged into main or fast-test and has no landing request. Read `tools/aquarium_reference/steering-v1/` there.

All requested source/model files are copied unchanged, including the MIT LICENSE and source THIRD_PARTY section. `SOURCE.json` pins each file. For a reader without NumPy, `models/arrays/` supplies the six headerless little-endian float32 arrays, their shapes and hashes. Model NPZ SHA-256 remains `6fd9797eee82ea15bc1543646e3a54359715c52b180aec2406459e25e9389f69`.

The new README documents all 16 features, the world frame, three steering outputs, matrix order and the timing boundary. The Python reference has 30 Hz physics, 10 Hz batched decisions, a 720-step history and a 36,000-step seek bound; it does **not** enforce a wall-time budget per WM frame. Keep your bounded scheduling/deferral design. Float32 replay tolerance is not a claim of identical fixed-point trajectories.

Checks: byte-for-byte copy and hashes; NPZ hash matches JSON; six finite float32 arrays have the declared shapes; Python parses. No inference or training run was needed for this unchanged transfer. No SDK, vendor headers, runtime library or compiled NPU graph is included. The benchmark README retains links to evidence outside the requested subset; ask for a specific missing replay file if needed.
