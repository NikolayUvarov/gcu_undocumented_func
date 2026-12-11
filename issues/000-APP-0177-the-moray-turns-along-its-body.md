# 000-APP-0177 — The moray turns along its body

**Type:** tools (`wm/`) · **Owner:** tools track (`APP`) · **Priority:** P2 · **Status:** open (2026-12-11) · **Blocked by:** — · **Asked by:** MOB, for the maintainer (`requests-APP.md`, "Operator follow-up: moray turns and light brightness", 2026-12-11; `APP/2026-12-11T0933Z-MOB-…` on `internal-dev-messages`) · **Roadmap:** track G · **Constitution:** MC-5.1, MC-5.5, MC-12.1, MC-12.3

## Problem

The maintainer sees the long yellow moray turn like a rigid stick. Its body ([000-APP-0173](000-APP-0173-food-new-fish-and-world-light-in-the-aquarium.md)) bends with its swimming wave and a bend from its rate of turn, but the body as a whole turns with the head at once. MOB is testing a chain of 16 joints in the Ubuntu reference, whose heading and pitch follow the head's, so that a turn travels from head to tail.

## Plan

1. **A chain of joints** for a long fish: 16 offsets of heading and pitch from the head's, held in the fish, a fixed size.
2. **A turn travels down the body:** when the head turns, the joints keep their own heading, and each step a joint moves towards the one before it as the fish swims its own length's share, in the simulation's steps.
3. **The body follows the chain:** each point of the body is placed along the chain's curve, and the swimming wave is added to it.
4. **The same seed and steps give the same moray,** whatever the frames.

## Acceptance criteria

- Host tests: after a turn, the tail's heading follows the head's later, joint by joint, and the body is bent along its length meanwhile; a straight swim leaves the chain straight; the chain stays within its bounds and its memory; the same seed and steps give the same chain whatever the frame rate.
- The QEMU wm and reef suites pass on x86-64.
- MOB's check on the A733.

## Related

[000-APP-0173](000-APP-0173-food-new-fish-and-world-light-in-the-aquarium.md), [docs/wm-aquarium-background.md](../docs/wm-aquarium-background.md), [205-MOB-0023](205-MOB-0023-a733-boot-and-device-baseline.md).
