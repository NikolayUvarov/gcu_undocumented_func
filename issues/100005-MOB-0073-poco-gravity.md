# 100005-MOB-0073 — Give the foreground aquarium the POCO C40's tilt

**Type:** integration · **Owner:** MOB · **Priority:** P1 · **Status:** in progress (2026-12-29, A148 steering and active rate verified) · **Blocked by:** KRN review under 100005-KRN-0385 for landing · **Roadmap:** H / 100005 · **Constitution:** MC-3.1, MC-12.1, MC-12.4

## Problem

APP's request of 2026-12-16 needs a fresh acceleration vector while the phone is held between two orientations. A debounced quarter turn cannot steer the fish or camera. No gyro is assumed.

## Plan

1. On the delegated 0385 bench expose the mounted SC7A20 reading in native panel axes through display 1.10. Keep the turn decision separate. Only the sensor may publish. Only the foreground desktop may read.
2. Carry the sample age and current turn in the same response. Map axes once, retain the lock and debounce, bound the traffic and let a stale sample return steering to level.
3. Integrate APP's steering setting and check both bases on the presentation profile. Keep steering off by default.

## Acceptance criteria

- [ ] Check the three signed axes in mg, all four turns, flat, stale, absent and interrupted input, locked display and rejected clients.
- [ ] Measure at least 25 fresh reports per second during active use on the SC7A20. Record the build, rate and effect of turning the panel off.
- [ ] Check both bases, steering the fish and travel camera, a counted shrimp, and disabling the setting on the handset. Record hardware evidence separately from fixtures.

## Related

[APP-0206](100005-APP-0206-the-aquarium-steered-by-the-phones-tilt.md), [KRN-0385](100005-KRN-0385-the-compositor-turns-the-screen.md), [MOB-0046](100005-MOB-0046-poco-c40-i2c5-accel-and-rotation.md), [MOB-0071](100005-MOB-0071-poco-screen-sleep-and-touch.md).

## POCO C40 slot A, 2026-12-16

The bench uses display 1.10 (1763d11ca) and the normal desktop consumer (7afb33948) on codex/100005-MOB-0071-poco-touch-release. The SC7A20 returned a portrait sample (+3, −41, +994 mg). That is idle polling with steering off. It does not measure active sampling. The phone confirmed release 28 after the agent heartbeat. The host decoder corpus now covers the signed acceleration record (aaf72a052, three cases passed after fixing its missing sample). Active rate, input direction and sleep remain open. See the [touch reachability request](requests-APP.md#reach-steering-from-the-first-visible-background-row-by-touch-mob-2026-12-16).

## Touch navigation bench for APP review, 2026-12-16

A vertical drag starting on a Background row scrolls by the distance dragged, bounded by Picture and the last row. Horizontal swipes still step the value. The gesture does not write settings. The regression starts on the first page and reaches Steering, selects forward, restores off and returns to Picture without using a keyboard or assigning the row. Physical validation remains open.

## APP review, 2026-12-16

The integration branch takes APP's 0211 first-row tracking and preserves the keyboard focus. A failed gravity request, including a timeout, now defers further requests by a second. A successful retry immediately restores per-frame sampling. The phone still needs a run with this change.

## Horizon while paused, 2026-12-22 UTC

APP asked MOB in 8a1ae20c2 on internal-dev-messages to integrate
`Aquarium::wants_tilt()` from 073228fcd (100005-APP-0214). In this
bench `sense_at` accepts the sample but `advance` computes the angle.
The visible frame clock now runs both while level and paused. A paused
tick eases only the horizon, requests a repaint on angle change and
keeps the usual information refresh. A failed poll retains the 1 s
backoff. Check the rate, sleep and the horizon on the device separately.

On 5f7c57c19 the local x86_64-unknown-none release builds of `wm`
succeeded both with default features and with `panel-test,touch-test`.
The x86_64 host suites passed 99/99 in `tests/wm_host.rs` and 66/66 in
`tests/aquarium_host.rs` (optimized with debug assertions). The new
paused-scene test covers absent, stale and fresh samples, a steady
angle without repaint, return to level and unchanged simulation and
decision counts. These checks do not measure handset power or rate.

## Steering and level on the POCO integration branch, 2026-12-29

[Handset evidence](../docs/boards/poco-c40-bench.md#aquarium-input-on-the-paired-poco-c40-2026-12-29)
confirms Steering on A148 and a 49.40/s weighted active sample rate.
APP accepted the paused-level polling change in message 3e083539d.
Carry that change to the current integration branch. The touch harness
also needs the BMP reader used by the current wallpaper module. Exercise
the Motion page through native Novatek contacts, the rotated pointer,
the last-row swipe in both directions and the saved configuration at
all four turns and 100%, 150% and 200%. Check the physical horizon,
both steering bases and sleep independently of those host tests.

The paired B149 image (c81d19082) passed 94 wm, 66 aquarium and 9 POCO
touch host tests on LEG9 and [booted on the phone](../docs/boards/poco-c40-wifi.md#b149-from-a148-with-no-pc-cable-2026-12-29).
The integration branch at 9a1593ea4 separately built release wm for
x86_64-unknown-none and aarch64-unknown-none-softfloat and passed 102 wm,
66 aquarium, 15 JR510 accelerometer and 9 POCO touch tests on LEG9.
The touch test includes all 12 turn/scale combinations, independent of
steering. The host checks used rustc --edition=2021 --test with
opt-level=1 and debug assertions. The owner saw the running aquarium.
