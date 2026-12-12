# 000-APP-0177 — The moray turns along its body

**Type:** tools (`wm/`) · **Owner:** tools track (`APP`) · **Priority:** P2 · **Status:** in progress (2026-12-11): written, with host tests; the QEMU wm and reef suites pass on x86-64; in `main` since 2026-12-12 (707b0e9d5); MOB's check on the A733 to come · **Blocked by:** — · **Asked by:** MOB, for the maintainer (`requests-APP.md`, "Operator follow-up: moray turns and light brightness", 2026-12-11; `APP/2026-12-11T0933Z-MOB-…` on `internal-dev-messages`) · **Roadmap:** track G · **Constitution:** MC-5.1, MC-5.5, MC-12.1, MC-12.3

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

## Progress (2026-12-11)

- `fish::Spine` (`wm/src/aquarium/fish.rs`): 16 joints, each a heading and a pitch against the head's, 128 bytes in each fish, kept straight for all but the long fish (the designs drawn as a ribbon, the moray).
- `Spine::follow`, each 50 ms step: the joints keep their way while the head turns; then, from the tail up, each takes the way of the joint before it as far as the fish swam, in joints (so a turn reaches the tail when the fish has swum its length), and two joints a second while it is still. Then they are bounded from the head down: 0.04 of a turn from the joint before and 0.2 from the head.
- A long fish's head turns no sharper than its spine can follow: 0.2 of a turn for each length it swims, and 0.03 of a turn a second on the spot. Without that bound a moray turned nearly on the spot while barely moving, and the joints stood at their bounds, the rear half again a stick.
- `Spine::at` places the body's points along the joints, forward, up and sideways in the fish's own frame. `Fish::bent` adds this to the swimming wave, for the body, the fins, the eye and the mouth, in place of the C-bend from the rate of turn the other fish keep.
- The others are drawn as before: their offsets are 0.
- Host test `a_moray_turns_along_its_body_from_head_to_tail`:
  - straight on, a straight spine;
  - a turn to one side: each joint's largest turn comes later than the one before it (steps 24 to 55), the tail's more than the head's;
  - the tail is off the head's line by more than a fifth of the length, and straight again after swimming on;
  - every joint within its bounds;
  - the same steps give the same spine; another design keeps none;
  - the spines of morays met over half an hour of a travelling reef stay within their bounds.
- 34 aquarium host tests pass; `wm` builds for x86-64 and aarch64 without warnings.

**QEMU, on i9 (2026-12-11):**
- the wm suite on x86-64 passed at 2bfca711c;
- the travelling reef on x86-64, 3 minutes at 1920×1080, passed at 2bfca711c: 10.1 frames a second, 25 ms each, none dropped, the scene's memory 323 KiB throughout (319 KiB before the spines);
- the reef on aarch64 in its three motions passed at 95c56542f.

What remains is MOB's check on the A733.

## Related

[000-APP-0173](000-APP-0173-food-new-fish-and-world-light-in-the-aquarium.md), [docs/wm-aquarium-background.md](../docs/wm-aquarium-background.md), [205-MOB-0023](205-MOB-0023-a733-boot-and-device-baseline.md).
