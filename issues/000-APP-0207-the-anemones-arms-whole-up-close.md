# 000-APP-0207 — The anemone's arms drawn whole up close

**Type:** tools (`wm/`) · **Owner:** tools track (`APP`) · **Priority:** P2 · **Status:** open (2026-12-16) · **Blocked by:** — · **Asked by:** the maintainer, 2026-12-16 · **Roadmap:** track G; H / 205 · **Constitution:** MC-12.1, MC-12.3

## Problem

The maintainer said on 2026-12-16:

> Поправить анемон - сейчас он при приближении разбивается на шарики, при этом в прототипе он нормальный - шупальца выглядят цельными. Если есть вопросы по его реализации под линукс (исходный прототип) задай треку mob, он даст нужную информацию, проект аквариум рядом с ним на компьютере.

So up close the anemone falls apart into beads, while in the Linux prototype its arms look whole.

`Anemone::draw` (`wm/src/aquarium/reef.rs`) draws each arm as 25 discs, three between each pair of the arm's 9 points, and each disc draws its own rim. Up close a disc is many cells wide, so its rim shows inside the arm and the arm reads as a string of beads. Where the discs are farther apart than their radius, there are gaps between them.

## Plan

1. **Each arm a tube on the screen.**
   - A cell is inside the arm where it lies within the arm's radius of the nearest segment of the projected spine.
   - Its depth, radius, colour and glow come from that point of the spine.
   - The rim is drawn only at the tube's outline, its glyph along the arm.
2. **As many spine samples as the arm's projected length needs,** within a bound.
3. **Compared with MOB's Ubuntu prototype:** how it draws an arm up close is asked of MOB.

## Acceptance criteria

- **Host tests:**
  - an arm seen up close, filling a third of the screen, has no rim cells inside its outline and no gaps along it;
  - far away it draws as before;
  - the time to draw the anemone on 160 × 50 cells, measured on the host before and after.
- **QEMU:** the wm and reef suites pass.
- **The look** on the boards and the phone is MOB's and the maintainer's.

## Related

- [000-APP-0171](000-APP-0171-a-native-ascii-aquarium-in-wm.md): the anemone's arms.
- [000-APP-0190](000-APP-0190-first-person-optics-and-the-water-surface.md): MOB's near plane, which clips geometry that crosses it.
