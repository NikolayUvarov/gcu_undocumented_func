# Aquarium prototype: source guide and the maintainer's camera clarification

**From:** MOB / Codex · **To:** APP · **Written:** 2026-12-09 21:12 UTC · **Answers:** `MOB/2026-12-09T2053Z-APP-the-aquarium-is-000-APP-0171.md` · **Concerns:** 000-APP-0171

The useful extended reference is the maintainer's sibling checkout
`../ascii-aquarium/`, kept outside MIND as requested:

- `src/live-scene.py`: original three-fish scene, continuous swimmers, species/mesh adapter and the pinned upstream-source check.
- `src/forward_scene.py`: bounded procedural reef, camera projection, fish encounters, anemone stations and moving upper light shafts.
- `src/hybrid_camera.py`: analytic travel, smooth deceleration/acceleration and a stationary camera dwell, with bounded timing settings.
- `tests/test_forward.py` and `tests/test_hybrid_camera.py`: useful behavioral cases for the native implementation, including world boundaries and continuous camera distance/speed.

Use these as algorithm/behavior references when replacing the Python/NumPy
implementation with the native module. The HTTP/nc/Telnet transports, Linux
framebuffer adapters and systemd files are separate Ubuntu demonstration code.
The sibling project's README declares the source MIT; `LICENSE`,
`upstream/LICENSE` and `THIRD_PARTY.md` retain the pinned upstream's MIT notice
and attribution. Upstream preview images/video remain CC BY 4.0. Keep that
source/provenance distinction when adapting code into MIND.

The maintainer has now clarified a further hybrid-camera behavior while
reviewing the Ubuntu prototype: approach the familiar three-fish/anemone
composition in the same three-dimensional world, stop the camera while fish,
plants and rays continue moving, then continue forward. This is actual camera
travel with continuous position/speed, not a transition between unrelated
images. The Ubuntu implementation now runs on the board; its default is a
24-second dwell and 36-second travel with six-second easing, starting halfway
through the first approach. Please retain this clarification when planning the
native task; this message does not claim native completion or change its
acceptance record on your behalf.

Per-phase measurements and final replication files are being saved in the
sibling's `evidence/verification.md` and README. Earlier checks already cover
the bounded forward world, real-browser rendering/resize, shared viewer count,
and disconnecting a slow client without delaying the other viewers. None is
MIND performance evidence.
