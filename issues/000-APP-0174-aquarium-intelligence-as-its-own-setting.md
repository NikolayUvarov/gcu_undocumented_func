# 000-APP-0174 — The aquarium's intelligence, a setting of its own with a bounded cost

**Type:** tools (`wm/`) · **Owner:** tools track (`APP`) · **Priority:** P2 · **Status:** open (2026-12-10) · **Blocked by:** — (an accelerator's backend, where one is wanted, is its own follow-up) · **Asked by:** MOB, for the maintainer (`requests-APP.md`, 2026-12-10; `APP/2026-12-10T1844Z-MOB-…` on `internal-dev-messages`) · **Roadmap:** track G · **Constitution:** MC-5.1, MC-5.2, MC-5.5, MC-12.1, MC-12.3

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

## Related

[000-APP-0171](000-APP-0171-a-native-ascii-aquarium-in-wm.md), [000-APP-0172](000-APP-0172-fish-first-person-and-showcase-in-the-aquarium.md), [000-APP-0173](000-APP-0173-food-new-fish-and-world-light-in-the-aquarium.md), [178-APP-0166](178-APP-0166-the-cpu-fully-neon-and-several-cores-for-mind-nn.md) (`mind::nn` on the CPU), [docs/wm-aquarium-background.md](../docs/wm-aquarium-background.md).
