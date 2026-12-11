# 000-APP-0174 — The aquarium's intelligence, a setting of its own with a bounded cost

**Type:** tools (`wm/`) · **Owner:** tools track (`APP`) · **Priority:** P2 · **Status:** in progress (2026-12-10): the setting, the backend's choice, the decision rate and time budget the user sets within their bounds, the bounded decisions, the Settings page's rows and the reference's steering-v1 in fixed point written, with host tests; the QEMU wm suite and the reef suite's timings with the model on passed on x86-64, and the reef suite's on aarch64 QEMU; those on machines running MIND Core to come · **Blocked by:** — (an accelerator's backend, where one is wanted, is its own follow-up) · **Asked by:** MOB, for the maintainer (`requests-APP.md`, 2026-12-10; `APP/2026-12-10T1844Z-MOB-…` and, for the rate and budget as settings, `APP/2026-12-10T2023Z-MOB-…` on `internal-dev-messages`) · **Roadmap:** track G · **Constitution:** MC-5.1, MC-5.2, MC-5.5, MC-12.1, MC-12.3

## Problem

The maintainer wants the fish's intelligent behaviour behind a switch of its own, so that its computing load is the user's choice. No camera mode may turn it on. [000-APP-0171](000-APP-0171-a-native-ascii-aquarium-in-wm.md)'s fish steer by simple rules, with no model and no inference. The Ubuntu reference (`ascii-aquarium/`, `src/fish_brain.py`) steers with a small model. Its measurements found the CPU faster than the A733's NPU at every batch size tried: an NPU's presence is no acceleration by itself.

## Plan

1. **The switch:** `aquarium-intelligence = off | on`, off by default, in `data/wm.conf` and the Settings page, apart from the camera modes. Off, no inference runs and no costly decision is made; the rules steer as now.
2. **On:**
   - each fish's decisions at a bounded rate, a bounded number of them a step within a time budget; the rate and the budget the user's settings, validated within safe bounds, and the implementation's ceilings kept apart from them;
   - a decision the budget cannot take is put off, with a bounded state: nothing queues without bound and nothing waits in `wm`'s input path;
   - switching it either way keeps the fish's identities and the camera's continuity.
3. **The backend:** `aquarium-brain = cpu`, and others only where they exist. An unavailable one is named and refused, never replaced by a costlier one in silence. `wm` logs the backend, the decisions made and put off, and their measured cost.
4. **The model:** a steering model's weights and code are third-party data. They come with their source and licence (THIRD_PARTY.md), or are trained here and recorded as such; `mind::nn` runs them on the CPU (178-APP-0166).
5. **Checks:**
   - host tests: no inference call while off; bounded work and deferral while on; the setting saved and refused by name;
   - native timings per target, CPU first, render and input included. No Ubuntu figure is claimed for MIND Core.

## Acceptance criteria

- A saved, validated intelligence setting apart from the camera modes, off by default; with it off, the aquarium works with no inference or costly decisions.
- A backend choice, and a decision rate and budget while on that the user sets within validated bounds, the implementation's ceilings apart; the backend and the decisions' cost measured and logged; an unavailable backend named.
- Decisions over the budget put off within a bounded state, never blocking the desktop's input; identities and the camera continuous across a switch.
- Native checks: no inference while off, bounded work while on, the setting's persistence and validation, and per-target CPU (and NPU where supported), render and input timings.

## Progress (2026-12-10): the setting, its bounded decisions and steering-v1

- **The switch** (`wm/src/aquarium/mod.rs`, `wm/src/background.rs`): `aquarium-intelligence = off | on`, off by default, and `aquarium-brain = cpu | npu`, in `aquarium::Settings` apart from the camera's motion, read and written back in `data/wm.conf` with the other aquarium keys; a wrong value is named (`aquarium-intelligence is off or on`, `aquarium-brain is cpu or npu`) and the default kept. Off, no model is held or asked and nothing of the brain runs: the rules of 000-APP-0171 steer, and the scene is the same, step for step, as one with a model in but off.
- **The model** (`wm/src/aquarium/steering.rs`): steering-v1 of the maintainer's ASCII aquarium, as MOB passed it on (`codex/000-APP-0174-steering-v1` at `0d40a979c`; `APP/2026-12-10T2004Z-MOB-…` on `internal-dev-messages`): 16 features, two layers of 64 with ReLU, 3 outputs, MIT (THIRD_PARTY.md, `LICENSES/MIT-ascii-aquarium.txt`). Its six float32 arrays are in `wm/src/aquarium/steering-v1/` unchanged (their SHA-256 are those of MOB's `SOURCE.json`), read once into Q16.16, each weight the nearest, and run in integers with 64-bit sums: the same on every target, with no floating point. `mind::nn`'s f32 GEMM was not used: `wm`'s targets build soft-float, and the aquarium runs on the host for its tests. The features are taken from the reef as `School.decide` takes them from its school: the way to the fish's aim (its rules' target), its velocity, apart from those within 1.25, towards and along those within 3, the water's top (0.9) and the sand (0.2 above the floor) within 0.65, its hunger, its tail's beat, a boldness from its identity. The reef has no side walls and its fish keep no energy: those features are 0 and 0.7. The output is the way the fish wants to swim (`Fish::steer`): it turns, climbs and beats its tail for it, a weaker wish slowing it; its rules still choose where to (food, home, a place in the reef or by its school), and the food, the bite and the rest go on as before.
- **Refused by name** (`Aquarium::mind`): `npu`, which MIND Core has no backend for, `[WM] AQUARIUM INTELLIGENCE ON REFUSED: NO NPU BACKEND ON MIND CORE YET; THE FISH STEER BY THEIR RULES`, never replaced by the CPU; a model the aquarium's memory budget cannot hold, `ON REFUSED: NO MEMORY FOR THE STEERING MODEL; …`; on, `[WM] AQUARIUM INTELLIGENCE ON: CPU, STEERING-V1, EACH FISH AT MOST 4 TIMES A SECOND, AT MOST 8 DECISIONS A STEP WITHIN 2000 US`; off, `[WM] AQUARIUM INTELLIGENCE OFF: THE FISH STEER BY THEIR RULES`. Each is logged at the start and when it changes. Its weights (22 KiB) are counted in the scene's memory, and held only while it is on.
- **Bounded decisions** (`wm/src/aquarium/brain.rs`): on, each fish is due `aquarium-brain-rate` times a second (1 to 10, default 4; steps of 50 ms, its decisions spread over the second and apart from the other fish's by its id), and a step gives them at most `aquarium-brain-budget` µs of its time (250 to 5000, default 2000: at most a tenth of the step; wm's monotonic clock), the first decision of a step taken whatever the time. Both are the user's, saved with the other keys, a value out of its bounds named and the default kept (`aquarium-brain-rate is 1 to 10 decisions a second for each fish`, `aquarium-brain-budget is 250 to 5000 us a step`), and held within them by the brain too. Apart from them, the implementation's ceiling: at most 16 decisions a step, the pool of 32 fish at the highest rate. The ON line names the rate and time chosen and is logged again when they change: `[WM] AQUARIUM INTELLIGENCE ON: CPU, STEERING-V1, EACH FISH AT MOST 4 TIMES A SECOND, AT MOST 16 DECISIONS A STEP WITHIN 2000 US`. A due fish waits in a line of at most `MAX_FISH` (32) fish, each in it once; what the count or the time cannot take stays at its head for the next step, counted as put off, as is a fish due again while it waits. The line lives in the scene's step, not in wm's input path. Switching either way keeps the reef, its fish and the camera; off empties the line and gives the fish back to their rules. The minute's line: `[WM] AQUARIUM BRAIN CPU: N DECISIONS, M PUT OFF, K WAITING, X US A STEP ON AVERAGE, Y US AT MOST`. With the time budget the scene depends on the machine's speed: the same seed gives the same scene only while no decision is put off for time.
- **Host tests** (`tests/aquarium_host.rs`, 28 pass):
  - off by default, no model held, a model in but off never called and the scene the same as without it; on calls it at most once a fish in 5 steps;
  - on, steering-v1 in and its weights counted; `on` refused by name on the NPU and without room in the budget, the rules steering the same scene meanwhile, told once and again at each change;
  - at the highest rate with time to spare at most 16 decisions a step and the rest put off to the next, the line draining; with a clock of 700 µs a reading two a step, each fish in the line once, the line within the pool and the fish, most fish decided;
  - at each rate from 1 to 10, over 30 s, each fish decided at most that many times a second, and as many while nothing is put off; a rate or budget out of bounds held within them; the scene's settings passing them on, wm told again on, not while off;
  - switching on and off every 15 s in `travel` and `fish-eye` keeps the fish, the camera's place and its seed;
  - every weight the nearest Q16.16 of its float32; the outputs on 4,000 inputs over the training's ranges and 5,348 taken from a reef within 1e-3 of the network in float64, a limit declared before the run: 1.18e-4 at most;
  - with the clock still, the same seed gives the same scene and another than the rules'; five minutes in each motion with the scene sane, fish fed (29, 24, 14 and 14 morsels at density 4) and none out of the water (y from -1.13 to 0.71); a fish at the water's top is sent down, one over the sand up.
- **The Settings page** (`wm/src/settings.rs`): while the picture is the aquarium, four rows after the others, `Fish brain` (`< off >` / `< on >`), `Runs on` (`< cpu >`, or `< npu >  refused: MIND Core has no NPU backend yet`), `Decisions` (`< 4 a second >`, 1 to 10) and `Budget` (`< 2000 us a step >`, 250 to 5000 offered in eight steps), each saved at once as its key; at an end, `Budget is at its highest already: 5000 us a step`. The page holds 19 rows: it scrolls down to the chosen one, its title saying where more are (`↓ more rows`, `↑ more rows`), and a click chooses the row drawn there.
- **`tests/wm_host.rs`** (60 pass): the keys read and written back, wrong values and values out of bounds named; the four rows, their steps, ends, scrolling and a click.
- **QEMU checks** (`tests/qemu_smoke.py`): the wm suite needs the NPU's refusal with no BRAIN line under `aquarium`, steering-v1 on the CPU at the rate and time written (`aquarium-brain-rate = 2; aquarium-brain-budget = 1000`) under `fish-eye`, and the OFF line with the defaults under `showcase` (the shell's line holds about 250 characters: each check rides a run whose line fits); `data/wm.conf`'s saved line ends with `aquarium-intelligence = off; aquarium-brain = cpu; aquarium-brain-rate = 4; aquarium-brain-budget = 2000`. The reef suite needs the OFF line once and no decision logged by default; with `--reef-intelligence on`, the ON line, decisions growing each minute and the line within 32, their counts and time a step printed with the frame times.
- **QEMU x86-64** (`ce20b4d83`, on i9 through Effector: QEMU 8.2.2, 4 CPUs, MOB's USB suite running beside it on the same machine):
  - the wm suite's 20 checks passed: among them the NPU refused with no BRAIN line, steering-v1 at 2 a second within 1000 µs under `fish-eye`, and off by default under `showcase`;
  - the reef suite, 5 minutes at 1920 × 1080 with the model on (`--reef-intelligence on`: 4 a second, 2000 µs a step), passed:

    | Minute | Frame, ms (avg / most) | Frames a second | Fish | Decisions | Put off | µs a step (avg / most) |
    |---|---|---|---|---|---|---|
    | 1 | 27 / 95 | 9.4 | 22 | 5,166 | 4 | 195 / 4,670 |
    | 2 | 25 / 122 | 9.6 | 22 | 10,044 | 14 | 176 / 4,670 |
    | 3 | 25 / 77 | 10.5 | 22 | 15,144 | 24 | 179 / 5,722 |
    | 4 | 28 / 81 | 10.6 | 22 | 20,160 | 47 | 194 / 5,722 |

    Over the run: 10.0 frames a second of 10, 26 ms a frame on average; a key to wm's state line in 31 ms (median of 5), 58 ms at most; 340 KiB; 0 ms dropped; 303 MiB free. The decisions are the fish's due ones less those put off: 22 fish at 4 a second is 5,280 a minute.
  - With the model off, at `a6697bdd5`, the same suite gave 9.8 frames a second, 26 ms a frame, 19 ms and 71 ms for the key. The machine's load differed, so the two say only that the model's cost here is within the frame's.
  - The worst step passed the 2000 µs budget. The budget stops further decisions, but one already begun runs to its end, and wm's monotonic clock also counts what the host took from the guest meanwhile. The budget bounds the decisions begun, not a step's time, and no hard bound is claimed from these timings.
- **QEMU aarch64** (on i9 through Effector: QEMU 8.2.2 for aarch64, TCG on x86-64, 4 CPUs; AAVMF's ramfb at 800 × 600, 100 × 37 cells). The wm suite's checks assume x86's 1280 × 800, so on aarch64 the reef suite carries the aquarium, with `--reef-motion` (`4cbfc5ced`) for the modes beside travel. Each ran 3 minutes from seed 2026 at 10 frames a second and passed:

  | Run | Commit | Model | Frame avg / most, ms | Frames a second | Fish at most | Eaten | Decisions | µs a step avg / most | Scene | Key to wm's line |
  |---|---|---|---|---|---|---|---|---|---|---|
  | travel | `3689cb08a` | on | 21 / 49 | 10.6 | 22 | 8 | 10,018 (15 put off) | 257 / 6,385 | 134 KiB | — |
  | fish-eye | `4cbfc5ced` | on | 20 / 47 | 10.6 | 12 | 6 | 5,962 (4 put off) | 160 / 4,926 | 134 KiB | 17 ms |
  | Showcase | `4cbfc5ced` | off | 20 / 48 | 10.6 | 17 | 4 | — | — | 113 KiB | 17 ms |
  | travel | `4cbfc5ced` | off | 20 / 64 | 10.6 | 22 | 12 | — | — | 113 KiB | 13 ms |

  Every run: 0 ms dropped, the scene's memory the same throughout, 367 MiB free from the first minute to the end. The key's time is the median of 3. The times are QEMU's emulation of an ARM CPU on an x86-64 host, not an ARM machine's (MC-12.1).
  - with the model on, the decisions grew each minute and the line stayed within 32; the worst step (6,385 µs) passed the 2000 µs budget, as on x86: the budget bounds the decisions begun, and the emulated clock counts what the host takes.
- **Still to do:** the timings with the model on machines running MIND Core (`--suites reef --reef-intelligence on`), render and input included.

## Related

[000-APP-0171](000-APP-0171-a-native-ascii-aquarium-in-wm.md), [000-APP-0172](000-APP-0172-fish-first-person-and-showcase-in-the-aquarium.md), [000-APP-0173](000-APP-0173-food-new-fish-and-world-light-in-the-aquarium.md), [178-APP-0166](178-APP-0166-the-cpu-fully-neon-and-several-cores-for-mind-nn.md) (`mind::nn` on the CPU), [docs/wm-aquarium-background.md](../docs/wm-aquarium-background.md).
