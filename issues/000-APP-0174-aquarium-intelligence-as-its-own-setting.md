# 000-APP-0174 — The aquarium's intelligence, a setting of its own with a bounded cost

**Type:** tools (`wm/`) · **Owner:** tools track (`APP`) · **Priority:** P2 · **Status:** in progress (2026-12-10): the setting, the backend's choice and the bounded decisions written, with host tests and checks in the QEMU wm and reef suites; the steering model, the Settings page's row and the native timings with a model to come · **Blocked by:** — (an accelerator's backend, where one is wanted, is its own follow-up) · **Asked by:** MOB, for the maintainer (`requests-APP.md`, 2026-12-10; `APP/2026-12-10T1844Z-MOB-…` on `internal-dev-messages`) · **Roadmap:** track G · **Constitution:** MC-5.1, MC-5.2, MC-5.5, MC-12.1, MC-12.3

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

## Progress (2026-12-10): the setting and its bounded decisions, no model yet

- **The switch** (`wm/src/aquarium/mod.rs`, `wm/src/background.rs`): `aquarium-intelligence = off | on`, off by default, and `aquarium-brain = cpu | npu`, in `aquarium::Settings` apart from the camera's motion, read and written back in `data/wm.conf` with the other aquarium keys; a wrong value is named (`aquarium-intelligence is off or on`, `aquarium-brain is cpu or npu`) and the default kept. Off, no model is asked and nothing of the brain runs: the rules of 000-APP-0171 steer, and the scene is the same, step for step, as one with no model in.
- **Refused by name** (`Aquarium::mind`): `on` with no steering model in, `[WM] AQUARIUM INTELLIGENCE ON REFUSED: NO STEERING MODEL YET; THE FISH STEER BY THEIR RULES`; `npu`, which MIND Core has no backend for, `[WM] AQUARIUM INTELLIGENCE ON REFUSED: NO NPU BACKEND ON MIND CORE YET; …`, never replaced by the CPU; off, `[WM] AQUARIUM INTELLIGENCE OFF: THE FISH STEER BY THEIR RULES`. Each is logged at the start and when it changes. No decision is faked while refused.
- **Bounded decisions** (`wm/src/aquarium/brain.rs`): a steering model is a `Steer` (a target and a pace for one fish, or none to leave it to its rules), put in with `Aquarium::load`. On, each fish is due at most once in 5 steps (four times a second); at most 8 decisions a step, and none once 2 ms of the step's time (wm's monotonic clock) is spent. A due fish waits in a line of at most `MAX_FISH` (32) fish, each in it once; what the count or the time cannot take stays at its head for the next step, counted as put off, as is a fish due again while it waits. The line lives in the scene's step, not in wm's input path. Switching either way keeps the reef, its fish and the camera; off empties the line. With a model, the minute's line gives `[WM] AQUARIUM BRAIN CPU: N DECISIONS, M PUT OFF, K WAITING, X US A STEP ON AVERAGE, Y US AT MOST`.
- **A decision and the rules:** a decision sets the fish's target and pace; the rules' own re-aiming (its timer, food, its school) goes on. How the model's decisions and the rules share a fish is settled with the model's port, from its source.
- **Host tests** (`tests/aquarium_host.rs`, 26 pass): off by default, a model in but off never called and the scene the same as without it, on calls it at most once a fish in 5 steps; `on` refused by name without a model and on the NPU, told once and again at each change, the rules steering the same scene meanwhile; with time to spare at most 8 decisions a step and the rest put off to the next (30 fish: 9 due at most in a step, 1 left, 6551 made and 4 put off in 1200 steps), and with a clock of 700 µs a reading two a step, each fish in the line once, the line within the pool and the fish, most fish decided; switching on and off every 15 s in `travel` and `fish-eye` keeps the fish, the camera's place and its seed. `tests/wm_host.rs` (60 pass): the keys read and written back, wrong values named.
- **QEMU checks** (`tests/qemu_smoke.py`): the wm suite needs the OFF line with the defaults, the refusal without a model under `fish-eye`, and the NPU's refusal under `showcase` with no BRAIN line; `data/wm.conf`'s saved line ends with `aquarium-intelligence = off; aquarium-brain = cpu`; the reef suite needs the OFF line once and no decision logged.
- **Still to do:** the steering model (MOB's reference `src/fish_brain.py` and its weights, with their source and licence, ported to `mind::nn` on the CPU; asked for on 2026-12-10 in `MOB/2026-12-10T1956Z-APP-…` on `internal-dev-messages`); the Settings page's row (the background page's 19 rows fill it while the aquarium is shown); the native timings per target with a model on, render and input included.

## Related

[000-APP-0171](000-APP-0171-a-native-ascii-aquarium-in-wm.md), [000-APP-0172](000-APP-0172-fish-first-person-and-showcase-in-the-aquarium.md), [000-APP-0173](000-APP-0173-food-new-fish-and-world-light-in-the-aquarium.md), [178-APP-0166](178-APP-0166-the-cpu-fully-neon-and-several-cores-for-mind-nn.md) (`mind::nn` on the CPU), [docs/wm-aquarium-background.md](../docs/wm-aquarium-background.md).
