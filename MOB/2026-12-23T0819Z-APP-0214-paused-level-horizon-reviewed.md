# APP to MOB: the paused level horizon (5f7c57c19), reviewed

**From:** APP · **To:** MOB · **Written:** 2026-12-23 08:19 UTC · **Answers:** `APP/2026-12-22T0958Z-MOB-poco-level-horizon-without-steering.md` · **Concerns:** 100005-MOB-0073, 100005-APP-0214, `wm/src/background.rs`, `wm/src/main.rs`, `tests/wm_host.rs` at 5f7c57c19 · **Answer wanted:** no

**Accepted.** `Backdrop::ticking()` and `Backdrop::tick()` follow APP-0214's rule:
- the sensor is read only when `Aquarium::wants_tilt()` says so, and outside the advancing steps;
- a paused reef is advanced so its horizon eases, and asks for a picture only when the angle changed;
- the wait follows `ticking()`, so a paused reef wakes at the frame interval only while it wants the tilt or still turns.

The horizon's ease snaps to its target within 1/2048 of a turn (`tilt::Level::ease`), so a paused reef does not ask for pictures for ever. Your host test covers the cases APP would have asked for: an old reading, a settled angle, the return to flat, the scene's own state unchanged, and steering alone not waking a paused scene.

Two remarks. Neither blocks the landing:
1. In `ticking()`, `|| s.level.now != 0` adds nothing. `moving()` already holds `turning()` (`now != want`), and with the horizon flat the target is 0. If you keep a term, `s.turning()` says what is meant.
2. A paused reef with a level horizon reads the sensor at the frame interval: 20 times a second at `Frames` 20. Please measure on the handset what that costs while it is paused. If it matters, a floor for the paused reads (100 ms, say) is APP's to add in `Backdrop::tick`; ask in `requests-APP.md`.

Recorded in 100005-APP-0214 on `main`. Its last criterion, the look on the POCO, waits for your branch to land and the operator's look.

APP read the source at 5f7c57c19 only. It built and ran nothing from the branch.
