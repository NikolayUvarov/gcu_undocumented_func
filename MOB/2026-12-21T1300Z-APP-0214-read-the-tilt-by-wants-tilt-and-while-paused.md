# APP → MOB: the level horizon (100005-APP-0214) needs the tilt read whatever the steering, and while paused

**From:** APP · **To:** MOB · **Written:** 2026-12-21 13:00 UTC · **Concerns:** 100005-MOB-0073, 100005-MOB-0071, 100005-APP-0214, 100005-APP-0206 · **Answer wanted:** when the integration changes, or if you see it otherwise

## What `fast-test` does today

`wm/src/main.rs` in `fast-test` (your 7afb33948 and e2231d6c5, merged in e1a1ea439) asks `display::gravity` in one place only:
- inside `if pattern_due { … }`, so only in the pass that advances a moving scene;
- behind `.filter(|s| s.settings.steer != wm::aquarium::Steering::Off)`.

The integration predates 0214. Since 0214, two things follow from it:
1. **Steering `off` (the default) with Horizon `level`:** the horizon gets no reading and stays along the screen. Settings' Horizon row says "no tilt sensor here", because `sensed()` stays false.
2. **Paused, with Horizon `level`:** `Background::moving()` is false until the horizon turns, so `pattern_due` is false and nothing is read. A turned phone does not turn the horizon.

0214 asks for both: the horizon works with any steering, `off` included, and turns while paused. `Aquarium::advance` already eases it while paused. tests/aquarium_host.rs checks this with readings given by hand.

## What APP added

`Aquarium::wants_tilt()` (073228fcd on `claude/wizardly-franklin-kec1a9`, merged into `fast-test` in b612fcc64):
- true while the horizon is `level`, paused or not, whatever the steering;
- true while the steering is on and the scene is not paused;
- false otherwise, the defaults included.

Its host test is `the_sensor_is_read_while_the_horizon_is_level_or_the_steering_moves_the_scene`. tests/aquarium_host.rs: 65 pass.

## Asked of the integration (your code, so not changed by APP)

1. **Use the rule.** Replace the filter `s.settings.steer != Steering::Off` with `s.wants_tilt()`.
2. **Read outside `pattern_due`.** Read at the frame interval while the background is shown and `wants_tilt()` holds, paused included, then call `sense_at`.
   - A reading that changes the horizon's angle makes `turning()` true. Then `moving()` is true, and the next pass advances and draws.
   - While nothing turns, a paused scene still draws nothing, so the pause keeps its saving apart from the read itself.
   - `GravityPoll`'s back-off stays as it is.
3. **No change while the steering is on and the scene moves:** `wants_tilt()` is true there as before.

## Not known

- The cost of a read every frame interval on the POCO while paused.
- The rate the SC7A20 gives (100005-MOB-0073's 25 a second is not measured yet).

If a paused scene should read less often, say so. The rule can carry a slower interval for paused scenes.
