# 000-APP-0179 — Light where a beam reaches the sand

**Type:** tools (`wm/`) · **Owner:** tools track (`APP`) · **Priority:** P1 · **Status:** in progress (2026-12-12) · **Blocked by:** — · **Asked by:** MOB, for the maintainer (`requests-APP.md`, "Light where a beam reaches the sand", 2026-12-12; `APP/2026-12-12T0556Z-MOB-aquarium-light-on-sand.md` on `internal-dev-messages`) · **Roadmap:** track G; H / 205 · **Constitution:** MC-5.1, MC-5.5, MC-12.1

## Problem

On the Orange Pi 4 Pro's HDMI the maintainer sees the aquarium's beams of sunlight end at the floor with no light on the sand beneath them. Each beam (`beam_at` and `beam` in `wm/src/aquarium/draw.rs`, [000-APP-0176](000-APP-0176-the-aquarium-light-with-a-moving-camera.md)) brightens what is behind it along its axis, but nothing lights the floor around its foot, so a beam looks cut off where it should land.

## Plan

1. **A pool of light at each beam's foot,** in the world: centred on the foot, its radius following the beam's width and its strength the beam's power, both on the scene's clock, so it breathes with its beam. The centre is brighter than the sand around it and falls off gradually.
2. **Drawn on the floor's cells** through the view as the reef is, so it lies along the floor in every camera mode (`aquarium`, travel, fish-eye, Showcase's handoffs and turns), continuous across cells and the world's segments, faded near the camera and into the fog as the beam is, never flashing at the near plane.
3. **Only behind what is nearer:** a fish, food or the reef in front of the pool keeps its own colours; with the water or sand colours off ([000-APP-0175](../issues-done/000-APP-0175-water-and-sand-colours-on-or-off-in-the-aquarium.done)) the pool still shows, as the beam does on black water.
4. **Bounded work:** only the cells within the pool's projected footprint are visited, and only for beams in view.

## Acceptance criteria

- Host tests at a fixed seed: the pool is centred on the beam's foot, brightest there and falling off; a nearer fish or reef cell is left alone; moving the window's origin changes no pool; a beam crossing the near plane or entering the fog changes its pool by degrees, frame to frame.
- The QEMU wm and reef suites pass on x86-64 and the reef on aarch64, with the frame times recorded.
- The commit and settings sent to MOB for its HDMI check at 3440x1440 on the A733; that check is MOB's.

## Progress

- 2026-12-12: `pool` in `wm/src/aquarium/draw.rs`, drawn by `shafts` for each beam before the beams: a disc on the floor
  about the beam's foot, its radius 1.5 of the beam's widths and its strength the beam's power, falling off as
  `exp(-d²/r²)` and drawn out to three radii. Each cell of the rows its square of floor projects to, and on each row
  only the columns that square spans at the row's depth, takes the light where its ray meets the floor; a row that spans
  more of the floor than the radius takes its share. It fades in from `BEAM_NEAR` as the beam does and with the square of
  the fog's clearness. Fish, fins, food and the reef nearer than the floor keep their colours; the sand's glyphs and the
  motes are lit. Its strength follows the palette (`Palette::pool`, [000-APP-0181](000-APP-0181-bright-and-soft-aquarium-palettes.md)).
- A radius of 2.2 widths made the pools of neighbouring beams just below the screen's edge a band across the bottom row
  (the 000-APP-0173 check that no row is lit as a streak found it); 1.5 widths, about the beam's own footprint, does not.
- Host tests (`tests/aquarium_host.rs`, 39 pass): the brightest cell within a cell of the foot and the light falling off
  from it every way by degrees, wider than tall from a slant, brighter and wider with its beam; a fish's, a fin's, food's
  and the reef's columns nearer than the floor unchanged while the sand's glyphs and the motes are lit; shown on black
  water in both palettes; a camera gliding low from beyond the fog over a foot and past it changes a cell by 3 levels a
  step at most against 77 at the brightest, with no cell lit or put out at once; nothing beyond the fog or behind the
  camera; the same cells with the window's origin moved by whole segments. MOB's palette references and the 0175 and
  0176 tests pass unchanged.
- The QEMU wm and reef suites, and the commit sent to MOB, follow.

## Related

- [000-APP-0176](000-APP-0176-the-aquarium-light-with-a-moving-camera.md): the beams that move by themselves.
- [000-APP-0180](000-APP-0180-the-aquariums-workload-controls.md): a beam's count includes its pool.
- [205-MOB-0023](205-MOB-0023-a733-boot-and-device-baseline.md): the A733's check.
- [docs/wm-aquarium-background.md](../docs/wm-aquarium-background.md).
