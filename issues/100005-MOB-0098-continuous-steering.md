# 100005-MOB-0098 — Continuous swimming under tilt control on POCO

**Type:** enhancement · **Owner:** MOB · **Priority:** P1 · **Status:** in progress · **Blocked by:** [APP review](requests-APP.md) for integration · **Roadmap:** H / 100005 · **Constitution:** MC-3.1, MC-12.1, MC-12.3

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
