# 000-APP-0171 — A native ASCII aquarium as `wm`'s background, with forward travel

**Type:** tools (`wm/`) · **Owner:** tools track (`APP`), the renderer included · **Priority:** P2 · **Status:** in progress (2026-12-09) · **Blocked by:** — (the Orange Pi 4 Pro check alone waits for [205-MOB-0023](205-MOB-0023-a733-boot-and-device-baseline.md), [205-PRT-0021](205-PRT-0021-orange-pi-4-pro-the-boot-contract.md) and [205-KRN-0340](205-KRN-0340-a733s-device-tree-in-the-kernel.md)) · **Asked by:** MOB, for the maintainer (2026-12-09) · **Roadmap:** track G · **Constitution:** MC-5.1, MC-5.2, MC-5.5, MC-5.6, MC-12.1, MC-12.3

## Problem

The maintainer's Ubuntu demo draws procedural fish and an anemone as a grid of coloured ASCII glyphs, in Python, NumPy and C. The maintainer wants it as a background of `wm`, natively, with a second mode where the camera swims forward through a generated world and meets different fish. Neither exists in MIND Core. `wm`'s `Backdrop` already schedules an animation, draws a background frame and its overlays, and shows what windows leave uncovered.

## Plan

The specification is [docs/wm-aquarium-background.md](../docs/wm-aquarium-background.md); this task carries it out. In short:

1. **A simulation apart from its drawing:** a `no_std` Rust module with a `step` and a `render` that fills bounded grids of glyphs and RGB colours, adapted from the pinned reference (ASCII Lab, MIT) and recorded in `THIRD_PARTY.md`.
2. **The local aquarium** as a choice of `wm`'s background, in its settings and `data/wm.conf`, drawn into the existing frame under the windows and the clock's overlay, at a fixed step with a bounded catch-up.
3. **Forward travel:** world segments with stable identities made from `(seed, segment)`, kept in a bounded window around the camera, with fog at the far range, near-plane clipping and origin rebasing.
4. **The hybrid camera** (the maintainer's clarification, MOB's message of 2026-12-09 21:12):
   - in the same three-dimensional world, the camera approaches the familiar three fish and the anemone;
   - it stops there while the fish, plants and light rays go on moving, then travels forward again;
   - its position and speed stay continuous: real travel, not a cut between scenes.

   The Ubuntu prototype's defaults are a 24-second dwell and a 36-second travel with six seconds of easing, starting halfway through the first approach. They are the prototype's settings, not requirements measured on MIND Core.
5. **Fish with stable identities,** at least three designs (a clownfish, a small schooling fish, a flatter reef fish), whose pose survives crossing a segment's boundary.
6. **Bounds:** at most 32 fish, 12 segments and 16 MiB of workspace as the specification asks, 10 frames a second by default (5 to 20). The work stops while the background is covered or `wm` is not in front, and a static background stands in on a refused allocation.
7. **On x86 first,** then a supported aarch64 machine; the Orange Pi 4 Pro once it boots MIND Core.

**References.** The maintainer's checkout `ascii-aquarium/`, beside the MIND repository and not in it, is the behavioural reference. It is MIT, with its pinned upstream's notice; the upstream's preview images and video are CC BY 4.0. Its parts:

- `src/live-scene.py`: the three-fish scene;
- `src/forward_scene.py`: the bounded reef, the projection, the encounters, the anemone stations and the light shafts;
- `src/hybrid_camera.py`: the dwell and the eased travel;
- `tests/test_forward.py` and `tests/test_hybrid_camera.py`: cases to carry over as host tests.

Its HTTP, nc and Telnet transports, framebuffer adapters and systemd files are Ubuntu demonstration code and are not carried over.

The numbers above are requested limits, not measured guarantees (MC-12.3). A native telnet viewer of the scene is not part of this task.

## Acceptance criteria

The specification's checklist, in short:

- both modes run natively, their settings kept and a wrong value named; choosing another background frees the scene;
- the camera's distance and speed stay continuous through every dwell and travel, its world boundaries included (the reference's `test_hybrid_camera.py` cases);
- a fixed seed and fixed steps give the same segments and motion on one build and target, whatever the frames' timing;
- host tests cross at least 10 000 segments and simulate eight hours (pause and resume, rebasing, long gaps), with every pool within its cap, memory at a stable bound, and no NaN or bad index;
- windows, menus, the pointer and the clock stay right while fish move, and changing resolution, scale or background leaves no stale cells or stretched fish;
- a 30-minute run at 1920 × 1080 on a named x86 machine, with its build, seed, sizes, timings, frame rate, memory and input latency recorded as that machine's measurement (MC-12.1);
- refused allocations, missed frames and pause and resume are checked, with the static fallback;
- tests, `THIRD_PARTY.md` and the user's documentation updated. The task does not close with the local mode alone.

## Progress

2026-12-09, on `claude/wizardly-franklin-kec1a9`:

- **The scene** is `wm/src/aquarium/`, `no_std` and in Q16.16 fixed point, adapted from the pinned ASCII Lab reference (MIT, `THIRD_PARTY.md`, `LICENSES/MIT-ascii-lab.txt`):
  - `math.rs`: the fixed-point maths;
  - `fish.rs`: three designs of fish (a clownfish, a small schooling fish, a flatter reef fish) with identities from the seed;
  - `reef.rs`: the anemone's arms swaying on a coral stem, rocks, corals and sand;
  - `draw.rs`: the projection, the fog, the near-plane clipping, the light shafts and the grid of glyphs and colours;
  - `world.rs`: segments of 8 units made from `(seed, segment)` in a window of 12, the travel camera's dwell and eased leg (24 s, 60 s, 6 s, and a first approach of 30 s: the reference's later defaults, MOB's message of 2026-12-09 22:24), origin rebasing, at most 32 fish;
  - `mod.rs`: the settings, steps of 50 ms with at most 8 caught up, and the 16 MiB budget, a refused allocation giving `None`.
- **In `wm`:**
  - `background = aquarium` and the keys `aquarium-motion`, `-speed`, `-fish`, `-brightness`, `-fps`, `-animation` and `-seed` in `data/wm.conf`, a wrong value named;
  - Settings' background page has rows for them;
  - the reef is drawn on wm's cells under the windows, the clock's lines over it (on dimmed cells until 2026-12-10, below);
  - it holds while no cell of the desktop shows, another background frees it, and a refused allocation leaves a still dark desktop with a notice;
  - the seed is the kernel's random number unless set, and the log line `[WM] AQUARIUM SEED …` names it.
- **Host tests:**
  - `tests/aquarium_host.rs`, 10 tests: the maths; the camera's continuity through every dwell and leg; the same digest whatever the frames' timing; 10 000 segments and eight hours within every cap; the fallback on a refused budget; and a frame with three designs, the anemone and open water. It is built optimized with its assertions in `scripts/host_tests.sh`.
  - `tests/wm_host.rs`: the keys, their errors, the placement under the information, resize, pause, travel and the settings rows.
- **The QEMU wm suite** (`tests/qemu_smoke.py`) starts `wm` on the aquarium with seed 7. It checks:
  - the log line and the memory;
  - the glyphs read off the screen;
  - points moving between two screenshots;
  - the Settings cycle through the aquarium.

## Progress (2026-12-09, later): QEMU runs and the measurements

These are measurements of the named hosts under QEMU with TCG, not of a machine running MIND Core itself (MC-12.1). Nothing here carries over to hardware.

- **The wm suite, x86** (`i9_4e6882212251`, QEMU 8.2.2, at fdee88ad8): passes, 17 checks.
  - The aquarium's check: seed 7 on 160 × 50 cells in 181 KiB, 3415 glyphs read off the screen, 7278 points moving between two screenshots, a frame in 63 ms.
  - The run at a520d3d1a had found the Settings page's lines ending with the pointer's keys; they now end with the aquarium's (`AQUARIUM_KEYS`).
- **`reef`, 30 minutes at 1920 × 1080** (`tests/qemu_smoke.py --suites reef`, on `un-rizen_2a8b108d5593`, a Ryzen 9 5900HX, QEMU 8.2.2 with TCG and 4 CPUs, at da1dbe239). It ran travel from seed 2026 at 10 frames a second on 240 × 67 cells:

  | Measure | Value |
  |---|---|
  | The scene's memory | 316 KiB in every minute |
  | A frame | 19–23 ms on average, 112 ms at most |
  | Steps | 34 930 |
  | Dropped | 0 ms |
  | Segments travelled | 124 |
  | Fish | at most 22 at once; 690 made, 676 gone |
  | Free memory | 303 MiB from the first minute to the last |
  | A key from QEMU's monitor to `wm`'s state line | 37 ms median of 30, 102 ms at most |

  It showed 6.6 to 6.8 frames a second of the 10 asked, because the next frame was timed from a late start. With the fix (dbbcafaf4), 5 minutes on the same host gave:
  - 10.2 to 10.4 frames a second;
  - 16–20 ms a frame;
  - 0 ms dropped;
  - a key in 17 ms median, 21 ms at most.

  The suite now requires 8 frames a second when frames take less than half their interval.
- **`reef`, 5 minutes on aarch64** (`acc-2_a01a5832facb`, a Core i3-12100, QEMU 8.2.2 with TCG for aarch64, 4 CPUs, at 452c49ff8). Under ramfb the screen is the firmware's 800 × 600, 100 × 37 cells:

  | Measure | Value |
  |---|---|
  | The scene's memory | 110 KiB throughout |
  | A frame | 32–105 ms on average |
  | Frames a second | 5.7 to 9.8 |
  | Dropped | 3.3 s in all, the catch-up bound at work |
  | Fish | at most 22 |
  | Segments travelled | 16 |
  | Free memory | 364 MiB throughout |
  | A key | 29 ms median |

- **Host tests,** on `i9_4e6882212251` at fdee88ad8: `scripts/host_tests.sh` gave 309 results ok up to its SSH lines, which need OpenSSH's server, not installed there. The lines from the aquarium's on were run apart.

## Progress (2026-12-10): the information over the reef with no box

The maintainer saw the aquarium on the MacBook Pro (release 202612100703, `main` da0dd0c3e) and asked, through DRV's message `APP/2026-12-10T0818Z-DRV-the-maintainer-on-the-aquarium-…` on `internal-dev-messages`, for one change. The time, the CPU load and the counters were drawn on an opaque black box: the cells under them were dimmed to 35 % and shown as their background colour alone. They should be on a transparent background, perhaps with a light edge round the characters so that they stay legible.

- **`wm/src/background.rs`:**
  - Under the information the frame's pixels are now `CLEAR`. The information is drawn on them without its shadow.
  - `outline` puts an edge round every pixel of the information: its text, its graphs and the analog face. The edge is in the shadow's colour, as wide as one pixel of the lines' glyphs.
  - `Backdrop::cell` gives the reef's glyph in every cell, and `Backdrop::over` names the cells under the information.
  - The reef is no longer dimmed there (`Aquarium::dim` is removed).
- **`wm`'s `paint`** draws, over those cells' glyphs, the pixels that are not `CLEAR`.
- **The edge is darker than the text, not lighter.** Drawn on the host at 1366 × 768, the frame is at half the screen, so the lines' glyph pixels are 2 screen pixels wide. There a light edge at the default brightness 30 filled the gaps between the small lines' strokes: `53%` read as `58%` and `303` as `808`. The dark edge keeps the glyphs' shapes at every size: 1366 × 768, 1280 × 800 with the frame at the screen's size, and 2880 × 1800 at 200 %; the digital and the analog face. The brightness (`info`) still sets the text's colour.
- **`tests/wm_host.rs`** checks:
  - under the information, the reef's cells are those of the same reef drawn without it;
  - the frame there holds only the text, its edge and `CLEAR`;
  - every pixel of the text has its edge or more text round it, and every pixel of the edge is near the text;
  - `outline` on a dot;
  - the edge is darker than the text at every brightness.

  57 tests pass, and `tests/aquarium_host.rs` 10.
- **QEMU, at e38443046:**
  - x86 on the i9:
    - the `wm` suite passes, the aquarium's check among its tests (3729 glyphs read off the screen, 7403 points moving, its frame in 70 ms);
    - the reef's 5 minutes at 1920 × 1080 on 4 CPUs: 19–22 ms a frame on average, 10.2 frames a second of 10, 0 ms dropped, 303 MiB free throughout, a key in 39 ms (median of 5).
  - aarch64 on acc-2: the reef's 5 minutes at 800 × 600, 27–28 ms a frame on average, 10.7 frames a second, 0 ms dropped, a key in 15 ms (median).

**Still to do:**
- the 30-minute run at 1920 × 1080 on an x86 machine running MIND Core itself, with its input latency;
- the Orange Pi 4 Pro.

## Related

[docs/wm-aquarium-background.md](../docs/wm-aquarium-background.md), [requests-APP.md](requests-APP.md#native-ascii-aquarium-and-forward-travel-2026-12-09), [000-APP-0091](../issues-done/000-APP-0091-wms-background-by-rows.done) (`wm`'s background by rows), `wm/src/background.rs`, `tests/wm_host.rs`.
