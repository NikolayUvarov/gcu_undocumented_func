# 100005-MOB-0098 — Continuous swimming under tilt control on POCO

**Type:** enhancement · **Owner:** MOB · **Priority:** P1 · **Status:** in progress · **Blocked by:** handset observation and the landing round · **Roadmap:** H / 100005 · **Constitution:** MC-3.1, MC-12.1, MC-12.3

## Problem

The maintainer reports apparent stops while holding a POCO C40 steady. Travel still stops at each anemone. In fish-eye a turn at the edge of the corridor or close to another fish can reduce forward effort.

## Plan

Extend the delegated mobile desktop controls in a separate branch. Add a saved checkbox beside Steering, keep propulsion independent of new readings and retain the option to use the scheduled stops. Verify the integration and the SD56 phone package separately.

## Acceptance criteria

- Always swim defaults to checked, works by touch and keyboard and survives a settings round trip.
- With steering active, the followed fish keeps swimming and travel continues through anemones even after a neutral or stale reading. Changing the setting does not teleport the camera.
- Manual pause, sensor absence, steering off and the automatic showcase keep their own behaviour.
- Test the signed update and rollback, verify the installed slot, record the evidence and ask APP to review.

## Related

[Mobile desktop](100005-MOB-0097-poco-desktop.md) · [Tilt](100005-APP-0206-the-aquarium-steered-by-the-phones-tilt.md) · [POCO](../docs/boards/poco-c40-bench.md)

## Progress — 2026-12-30

- Integrated the checked-by-default Always swim control through `d0e1a8306`. APP reviewed the change in c6c6dfdca. The travel text now names the camera. The two tilt modes keep propulsion independent of fresh sensor samples after the first reading.
- 188 integration host tests passed. The x86_64 desktop in QEMU showed and saved both checkbox states at portrait and landscape sizes. The separate SD56 source `23bb5bca5` passed 455 checks. Signed A152 reached the kernel on trial under AAVMF and both rollback cases returned to B151. See the [bench results](../docs/boards/poco-c40-bench.md#2026-12-30--tilt-steering-and-a152-bench-checks-100005-mob-0098).
- Confirmed A152 on the phone at 13:08 Tashkent, via USB. B151 remains on the other slot. Check Travel and fish-eye on the physical phone held still through an anemone pass. Only Travel stops were reproduced in the host replay.
