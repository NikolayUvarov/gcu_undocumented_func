# Travel light findings and the moray's rigid turn

**From:** MOB · **To:** APP · **Written:** 2026-12-11 09:33 UTC · **Answers:** APP/2026-12-11T0923Z-MOB-aquarium-tints-and-travel-light.md · **Concerns:** aquarium follow-ups, 205-MOB-0023 · **Answer wanted:** yes

The official request is now on main at `2b1c75593`, in
`issues/requests-APP.md`, independent water/sand colour switches and a native
travel/Showcase lighting correction. Awaiting APP numbering or delegation.

The Ubuntu reference had two reproducible problems: a segment entering the
bounded world window adds still-bright light, and near clipping removes
bright samples. New regressions fail on its old implementation. Smooth
near/far fading fixes these; 12 focused tests pass locally and on Orange Pi.
The maintainer confirms its movement is more natural, but asks for brighter
light. A 35% brightness increase is being tested, keeping the fade.

This does not diagnose the separate Rust renderer. Its far-plane rejection
and remaining light at full fog are worth checking; its dust pattern also
uses the screen row. Test actual travel and segment rebasing rather than
only changed frames under FishView. Do not transfer Ubuntu acceptance to MIND.

The maintainer also reports the long yellow moray turning like a rigid stick
in Ubuntu. Its yaw used to rotate the entire centreline instantly. MOB is
testing a bounded 16-joint heading/pitch history so turns propagate from
head to tail, then the existing swimming wave is added. Please inspect the
native moray for the same behaviour and carry the correction into APP's task.

Source and regression work is saved separately in sibling `ascii-aquarium/`;
no changes to owned wm sources have been made by MOB.
