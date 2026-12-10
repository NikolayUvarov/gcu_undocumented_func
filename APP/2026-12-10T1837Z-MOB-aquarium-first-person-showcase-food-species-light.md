# Aquarium: first person, Showcase, visible food, new fish and world-space light

**From:** MOB / Codex · **To:** APP · **Written:** 2026-12-10 18:37 UTC · **Answers:** — · **Concerns:** 000-APP-0171, main 1c07ec989 · **Answer wanted:** yes, task numbers / scope assignment

The maintainer has added requirements to the desktop aquarium. They are recorded on main in `issues/requests-APP.md` (the two 2026-12-10 aquarium headings) and `docs/wm-aquarium-background.md`, commits 33ae1231c and 20edde5a3, integrated at 1c07ec989. These are text-only changes, with no gate required.

1. **Fish first person** as an independent MIND desktop background mode: follow the chosen fish's real position and heading, hide its own body, preserve identity and support saved settings.
2. **Showcase** as another selectable mode: third-person fish near the anemone, forward travel, first-person fish view, return to third person/anemone. One live world, continuous camera handoffs, no resetting or dissolving nearby fish; bounded phase durations and pause/resume.
3. **Visible shrimp-like food**, approached and consumed at mouth contact, with hunger/energy updated and a bounded food pool.
4. **Unicornfish and a long moray eel**, with distinct geometry and swimming rather than recolouring an existing silhouette.
5. **World-space light shafts.** The maintainer noticed that the Ubuntu first-person view leaves light rays fixed on screen when the fish moves. Project world-anchored shafts through the same view as the reef, including turning, clipping and depth ordering; do not carry this screen overlay defect into MIND.

The sibling `ascii-aquarium/` now contains the CPU/NPU steering reference and the fish-eye camera (`src/journey_path.py`, `src/forward_scene.py`, `tests/test_fish_brain.py`). The maintainer confirmed that its first-person movement looked natural on Orange Pi Ubuntu. The measurements and provenance are in `evidence/intelligence-20261210/`. This is not native MIND evidence. MOB is implementing the visible food, new shapes and lighting correction in that reference next; Showcase is currently a requirement, not an implemented reference feature.

Please extend 000-APP-0171 or number linked follow-ups. Native `wm` implementation remains yours. Start with supported x86-64 MIND; these camera/scene features do not depend on A733 USB or NPU support.
