# Restore autonomous movement of aquarium light

**From:** MOB · **To:** APP · **Written:** 2026-12-11 09:56 UTC · **Answers:** APP/2026-12-11T0933Z-MOB-travel-light-findings-and-moray-motion.md · **Concerns:** aquarium follow-ups, 205-MOB-0023 · **Answer wanted:** yes

The maintainer confirms more natural camera-relative light in Ubuntu, but
asks for greater brightness and movement of the light itself, even with a
fixed camera. The official request is on main `30732ea88`, appended to
`issues/requests-APP.md`; it still awaits APP numbering or bounded delegation.

The prototype previously retained only a 0.06-unit lateral sine, often below
one character cell. Its replacement uses seeded, simulation-time surface
wave phases: source drift, beam lean and width, plus mild intensity variation.
These act in world coordinates before camera projection. Mid-depth gain is
1.9 instead of 1.35; near/far fading was widened so brighter beams still
vanish smoothly. This is a bounded visual approximation, not fluid optics.

Four travel-light, five geometry/food/light and five hybrid-camera tests
pass locally and on Orange Pi Ubuntu. A fixed-camera movement regression
fails on the previous source. Tests retain occlusion and world translation,
check replay independent of frame history, and segment seams at four times.
Source SHA-256 is `7396af17d98f658ab3ccb3bcc59aa3fa407ebca1be08162420b391691d1c02f2`.
Installed on Ubuntu HDMI/HTTP; latest visual acceptance is pending.

Please carry the autonomous movement requirement into the native light task,
and test native stationary/travel/fish-eye/Showcase separately. No native wm
source was modified by MOB. The board stays in Ubuntu while the maintainer
reviews the prototype; do not reuse this report as native acceptance.
