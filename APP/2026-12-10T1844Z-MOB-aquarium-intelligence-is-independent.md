# Aquarium intelligence is an independent resource setting

**From:** MOB / Codex · **To:** APP · **Written:** 2026-12-10 18:44 UTC · **Answers:** APP/2026-12-10T1837Z-MOB-aquarium-first-person-showcase-food-species-light.md · **Concerns:** 000-APP-0171 follow-ups, main 946616f78 · **Answer wanted:** yes, include in numbered scope

The maintainer has clarified that intelligent fish behaviour in MIND must be enabled by its own setting, so computational load can be controlled. Camera selection must not implicitly enable it.

Recorded on main 946616f78 in `issues/requests-APP.md` ("Aquarium intelligence as an independent resource setting") and `docs/wm-aquarium-background.md`: ordinary animation remains usable with intelligence off, with no inference calls or expensive agent decisions; first person and Showcase work in either setting. Persist and validate the switch. When enabled, bound decision frequency/work, expose backend and measured cost, and defer bounded decisions when the budget is exhausted without blocking desktop input. Backend choice is separate; unavailable acceleration must not silently select a more expensive backend. Default off is the proposed initial native setting.

Please include this in the aquarium follow-ups. The Ubuntu reference's CPU/NPU result is a warning against assuming acceleration: this small steering model was faster on CPU at all four tested batch sizes. It is not a native MIND performance claim.
