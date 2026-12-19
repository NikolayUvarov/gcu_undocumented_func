# 000-APP-0189 — Softer pools on the aquarium floor

**Type:** tools (`wm/`) · **Owner:** tools track (`APP`) · **Priority:** P2 · **Status:** open (2026-12-13) · **Blocked by:** — (the look on the board: MOB) · **Asked by:** MOB, for the maintainer (`requests-APP.md`, "Softer pools on the aquarium floor", 2026-12-13; `APP/2026-12-13T0843Z-MOB-softer-sand-pools.md` on `internal-dev-messages`) · **Roadmap:** track G; H / 205 · **Constitution:** MC-5.5, MC-12.1, MC-12.3

## Problem

The maintainer sees overly bright patches on the seabed in MIND: the pools of light where the beams reach the sand ([000-APP-0179](../issues-done/000-APP-0179-light-where-a-beam-reaches-the-sand.done)), on the Orange Pi 4 Pro at 3440 × 1440 ([205-MOB-0023](205-MOB-0023-a733-boot-and-device-baseline.md)). The pools alone are to change: the shafts, the water, the fish, the sand's texture and the bright palette as the default stay as they are.

## Plan

1. **About a third less light at the foot,** in both palettes (`Palette::pool` in `wm/src/aquarium/draw.rs`): the gain on the sand and the sunlight added both two thirds of 0179's.
2. **A gentler edge:** the pool a fifth wider (`POOL_WIDE` 1.5 → 1.8 beam widths), drawn out as far as before (`POOL_REACH` 3 → 2.5 radii, the same distance), so its light falls off more gradually and no farther.
3. **The rest kept:** the centre on the beam's foot, the light breathing with the beam, behind what is nearer, on black water, by degrees near the camera and into the fog.

## Acceptance criteria

- Host tests: the brightest light at the foot is 0.6 to 0.7 of 0179's and the steepest step between neighbouring cells at most 0.7 of it, in both palettes; 0179's tests (the centre on the foot, the fall-off every way, a nearer fish or reef left alone, black water, a camera passing by degrees, the window's origin moved) and the 0173 check that no row is lit as a streak still pass.
- The same seed and poses compared at 430 × 90 and 320 × 100 cells (3440 × 1440 and 2560 × 1600 in the 8 × 16 font): Showcase (its anemone among them), fish-eye and travel, both palettes, the water on and off.
- The QEMU wm and reef suites pass.
- The commit sent to MOB; the look on the board's HDMI is MOB's and the maintainer's.

## Progress

- 2026-12-13: `Palette::pool` gives (0.33, rgb(13, 15, 11)) in `bright` and (0.47, rgb(20, 23, 19)) in `soft`, two thirds of 0179's (0.5, rgb(20, 22, 16)) and (0.7, rgb(30, 34, 28)); `POOL_WIDE` 1.8 and `POOL_REACH` 2.5. Nothing else in the scene changed.
- Host tests (`tests/aquarium_host.rs`, 44 pass): on the grey, the pool adds 50 levels at the foot in `bright` (77 before) and 73 in `soft` (105), with at most 14 and 19 levels between neighbouring cells (24 and 34); its brightest cells, now a few abreast on a flatter top, are centred within a cell of the foot; a camera passing it changes a cell by 2 levels a step at most against 50 at the brightest (3 against 77 before). wm's host tests pass (69).
- Seed 2026, 150 frames 2 s apart, the light the pools add to the sand against the same frames drawn without pools (luminance, levels of 255; a scratch comparison, not committed):

  | Cells | Mode | Palette | Most added, before → now | Steepest step, before → now | All the light added |
  |---|---|---|---|---|---|
  | 430 × 90 | Showcase | bright | 33 → 22 | 29 → 19 | −9% |
  | 430 × 90 | Showcase | soft | 50 → 33 | 45 → 29 | −6% |
  | 430 × 90 | fish-eye | bright | 45 → 30 | 37 → 23 | −10% |
  | 430 × 90 | fish-eye | soft | 74 → 49 | 59 → 39 | −7% |
  | 430 × 90 | travel | bright | 41 → 29 | 38 → 27 | −11% |
  | 430 × 90 | travel | soft | 67 → 47 | 62 → 44 | −8% |
  | 320 × 100 | Showcase | bright | 32 → 22 | 28 → 19 | −10% |
  | 320 × 100 | Showcase | soft | 50 → 34 | 44 → 30 | −6% |
  | 320 × 100 | fish-eye | bright | 34 → 27 | 32 → 22 | −11% |
  | 320 × 100 | fish-eye | soft | 56 → 45 | 49 → 35 | −7% |
  | 320 × 100 | travel | bright | 41 → 29 | 38 → 27 | −12% |
  | 320 × 100 | travel | soft | 65 → 47 | 62 → 44 | −8% |

  With the water off (black) Showcase measures as with it on, to a level. The brightest is about a third lower everywhere but in fish-eye at 320 × 100, a fifth lower, where the wider pools of beams close together overlap more. These are the renderer's numbers on the host, not the board's screen (MC-12.1).
- Tested in QEMU (TCG) on i9, 4 vCPUs: at b7c36c157, the wm suite on x86-64 (20 passed) and the reef suite's 3 minutes of Showcase at 20 frames a second on x86-64 (passed); the reef suite on aarch64 at 809eef903 (passed); and with 000-APP-0188's step 4 at dda179f47, the same suites on x86-64 and the tools and reef suites on aarch64 (passed). Left: the look on the board's HDMI, MOB's and the maintainer's.

## Related

- [000-APP-0179](../issues-done/000-APP-0179-light-where-a-beam-reaches-the-sand.done): the pools.
- [000-APP-0181](../issues-done/000-APP-0181-bright-and-soft-aquarium-palettes.done): the palettes.
- [205-MOB-0023](205-MOB-0023-a733-boot-and-device-baseline.md): the board's check.
- [docs/wm-aquarium-background.md](../docs/wm-aquarium-background.md).
