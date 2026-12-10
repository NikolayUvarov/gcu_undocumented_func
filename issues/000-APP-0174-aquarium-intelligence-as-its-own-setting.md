# 000-APP-0174 — The aquarium's intelligence, a setting of its own with a bounded cost

**Type:** tools (`wm/`) · **Owner:** tools track (`APP`) · **Priority:** P2 · **Status:** in progress (2026-12-10): the setting, the backend's choice, the bounded decisions and the reference's steering-v1 in fixed point written, with host tests and checks in the QEMU wm and reef suites; the native timings with the model on per target and the Settings page's row to come · **Blocked by:** — (an accelerator's backend, where one is wanted, is its own follow-up) · **Asked by:** MOB, for the maintainer (`requests-APP.md`, 2026-12-10; `APP/2026-12-10T1844Z-MOB-…` on `internal-dev-messages`) · **Roadmap:** track G · **Constitution:** MC-5.1, MC-5.2, MC-5.5, MC-12.1, MC-12.3

## Problem

The maintainer wants the fish's intelligent behaviour behind a switch of its own, so that its computing load is the user's choice. No camera mode may turn it on. [000-APP-0171](000-APP-0171-a-native-ascii-aquarium-in-wm.md)'s fish steer by simple rules, with no model and no inference. The Ubuntu reference (`ascii-aquarium/`, `src/fish_brain.py`) steers with a small model. Its measurements found the CPU faster than the A733's NPU at every batch size tried: an NPU's presence is no acceleration by itself.

## Plan

1. **The switch:** `aquarium-intelligence = off | on`, off by default, in `data/wm.conf` and the Settings page, apart from the camera modes. Off, no inference runs and no costly decision is made; the rules steer as now.
2. **On:**
   - each fish's decisions at a bounded rate, a bounded number of them a step within a time budget;
   - a decision the budget cannot take is put off, with a bounded state: nothing queues without bound and nothing waits in `wm`'s input path;
   - switching it either way keeps the fish's identities and the camera's continuity.
3. **The backend:** `aquarium-brain = cpu`, and others only where they exist. An unavailable one is named and refused, never replaced by a costlier one in silence. `wm` logs the backend, the decisions made and put off, and their measured cost.
4. **The model:** a steering model's weights and code are third-party data. They come with their source and licence (THIRD_PARTY.md), or are trained here and recorded as such; `mind::nn` runs them on the CPU (178-APP-0166).
5. **Checks:**
   - host tests: no inference call while off; bounded work and deferral while on; the setting saved and refused by name;
   - native timings per target, CPU first, render and input included. No Ubuntu figure is claimed for MIND Core.

## Acceptance criteria

- A saved, validated intelligence setting apart from the camera modes, off by default; with it off, the aquarium works with no inference or costly decisions.
- A backend choice, a bounded decision rate and budget while on; the backend and the decisions' cost measured and logged; an unavailable backend named.
- Decisions over the budget put off within a bounded state, never blocking the desktop's input; identities and the camera continuous across a switch.
- Native checks: no inference while off, bounded work while on, the setting's persistence and validation, and per-target CPU (and NPU where supported), render and input timings.

## Progress (2026-12-10): the setting, its bounded decisions and steering-v1

- **The switch** (`wm/src/aquarium/mod.rs`, `wm/src/background.rs`): `aquarium-intelligence = off | on`, off by default, and `aquarium-brain = cpu | npu`, in `aquarium::Settings` apart from the camera's motion, read and written back in `data/wm.conf` with the other aquarium keys; a wrong value is named (`aquarium-intelligence is off or on`, `aquarium-brain is cpu or npu`) and the default kept. Off, no model is held or asked and nothing of the brain runs: the rules of 000-APP-0171 steer, and the scene is the same, step for step, as one with a model in but off.
- **The model** (`wm/src/aquarium/steering.rs`): steering-v1 of the maintainer's ASCII aquarium, as MOB passed it on (`codex/000-APP-0174-steering-v1` at `0d40a979c`; `APP/2026-12-10T2004Z-MOB-…` on `internal-dev-messages`): 16 features, two layers of 64 with ReLU, 3 outputs, MIT (THIRD_PARTY.md, `LICENSES/MIT-ascii-aquarium.txt`). Its six float32 arrays are in `wm/src/aquarium/steering-v1/` unchanged (their SHA-256 are those of MOB's `SOURCE.json`), read once into Q16.16, each weight the nearest, and run in integers with 64-bit sums: the same on every target, with no floating point. `mind::nn`'s f32 GEMM was not used: `wm`'s targets build soft-float, and the aquarium runs on the host for its tests. The features are taken from the reef as `School.decide` takes them from its school: the way to the fish's aim (its rules' target), its velocity, apart from those within 1.25, towards and along those within 3, the water's top (0.9) and the sand (0.2 above the floor) within 0.65, its hunger, its tail's beat, a boldness from its identity. The reef has no side walls and its fish keep no energy: those features are 0 and 0.7. The output is the way the fish wants to swim (`Fish::steer`): it turns, climbs and beats its tail for it, a weaker wish slowing it; its rules still choose where to (food, home, a place in the reef or by its school), and the food, the bite and the rest go on as before.
- **Refused by name** (`Aquarium::mind`): `npu`, which MIND Core has no backend for, `[WM] AQUARIUM INTELLIGENCE ON REFUSED: NO NPU BACKEND ON MIND CORE YET; THE FISH STEER BY THEIR RULES`, never replaced by the CPU; a model the aquarium's memory budget cannot hold, `ON REFUSED: NO MEMORY FOR THE STEERING MODEL; …`; on, `[WM] AQUARIUM INTELLIGENCE ON: CPU, STEERING-V1, EACH FISH AT MOST 4 TIMES A SECOND, AT MOST 8 DECISIONS A STEP WITHIN 2000 US`; off, `[WM] AQUARIUM INTELLIGENCE OFF: THE FISH STEER BY THEIR RULES`. Each is logged at the start and when it changes. Its weights (22 KiB) are counted in the scene's memory, and held only while it is on.
- **Bounded decisions** (`wm/src/aquarium/brain.rs`): on, each fish is due at most once in 5 steps (four times a second); at most 8 decisions a step, and none once 2 ms of the step's time (wm's monotonic clock) is spent. A due fish waits in a line of at most `MAX_FISH` (32) fish, each in it once; what the count or the time cannot take stays at its head for the next step, counted as put off, as is a fish due again while it waits. The line lives in the scene's step, not in wm's input path. Switching either way keeps the reef, its fish and the camera; off empties the line and gives the fish back to their rules. The minute's line: `[WM] AQUARIUM BRAIN CPU: N DECISIONS, M PUT OFF, K WAITING, X US A STEP ON AVERAGE, Y US AT MOST`. With the time budget the scene depends on the machine's speed: the same seed gives the same scene only while no decision is put off for time.
- **Host tests** (`tests/aquarium_host.rs`, 28 pass):
  - off by default, no model held, a model in but off never called and the scene the same as without it; on calls it at most once a fish in 5 steps;
  - on, steering-v1 in and its weights counted; `on` refused by name on the NPU and without room in the budget, the rules steering the same scene meanwhile, told once and again at each change;
  - with time to spare at most 8 decisions a step and the rest put off to the next; with a clock of 700 µs a reading two a step, each fish in the line once, the line within the pool and the fish, most fish decided;
  - switching on and off every 15 s in `travel` and `fish-eye` keeps the fish, the camera's place and its seed;
  - every weight the nearest Q16.16 of its float32; the outputs on 4,000 inputs over the training's ranges and 5,348 taken from a reef within 1e-3 of the network in float64, a limit declared before the run: 1.18e-4 at most;
  - with the clock still, the same seed gives the same scene and another than the rules'; five minutes in each motion with the scene sane, fish fed (29, 24, 14 and 14 morsels at density 4) and none out of the water (y from -1.13 to 0.71); a fish at the water's top is sent down, one over the sand up.
- **`tests/wm_host.rs`** (60 pass): the keys read and written back, wrong values named.
- **QEMU checks** (`tests/qemu_smoke.py`): the wm suite needs the OFF line with the defaults, steering-v1 on the CPU under `fish-eye` with `on`, and the NPU's refusal under `showcase` with no BRAIN line; `data/wm.conf`'s saved line ends with `aquarium-intelligence = off; aquarium-brain = cpu`. The reef suite needs the OFF line once and no decision logged by default; with `--reef-intelligence on`, the ON line, decisions growing each minute and the line within 32, their counts and time a step printed with the frame times.
- **Still to do:** the native timings with the model on per target (`--suites reef --reef-intelligence on`), render and input included; the Settings page's row (the background page's 19 rows fill it while the aquarium is shown).

## Related

[000-APP-0171](000-APP-0171-a-native-ascii-aquarium-in-wm.md), [000-APP-0172](000-APP-0172-fish-first-person-and-showcase-in-the-aquarium.md), [000-APP-0173](000-APP-0173-food-new-fish-and-world-light-in-the-aquarium.md), [178-APP-0166](178-APP-0166-the-cpu-fully-neon-and-several-cores-for-mind-nn.md) (`mind::nn` on the CPU), [docs/wm-aquarium-background.md](../docs/wm-aquarium-background.md).
