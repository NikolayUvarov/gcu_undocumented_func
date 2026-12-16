# A level horizon in character cells

**Task.** 100005-APP-0214: `wm`'s aquarium keeps its horizon level with the ground as the phone turns like a wheel.
**Code.** `wm/src/aquarium/tilt.rs` (`roll`, `Level`) and `wm/src/aquarium/draw.rs` (`turned_frame`, `widest_frame`, `sample`).
**Revision date.** 2026-12-16.
**Scope.** The figures below are from host tests and one host measurement, with the configuration named at each. Nothing here has been seen on a phone: no tilt reading reaches `wm` yet.

## The angle from gravity

**Facts** (tests/aquarium_host.rs, `the_roll_from_gravity_for_each_turn_of_the_desk_and_none_lying_flat`):
- **What the sensor reports.** Android's accelerometer reports the reaction to gravity. On a still phone the vector points up, in the panel's axes: x to the right edge, y to the top edge, z out of the face.
- **The formula.** The phone's turn as a wheel is `atan2(-x, y)`, taken after the panel's axes are turned into the desk's (`tilt::desk`). It is positive when the phone turns clockwise, right edge down.
  - It holds within 0.003 of a turn for each of the four desk turns.
  - It was tested with the face from 40° down to 60° up, and the wheel at 0°, ±10°, 45°, −90°, 135° and 179°.
- **Near flat** the gravity across the face shrinks as the cosine of the face's angle: 174 mg at 80° from upright, 342 mg at 70°.
  - Below 250 mg (about 75°) `wm` holds the last angle instead of following it.
  - **A guess, not measured:** that 250 mg is enough margin over the noise of the POCO C40's accelerometer. Its noise has not been measured.

## Why the cells are turned and not the camera

- **The problem with rolling the camera.** The aquarium is drawn as glyph cells, and several of its passes assume a camera that does not roll:
  - the background's colour is per row;
  - a beam's pool on the sand takes one depth per row;
  - the sand's scan assumes level rows.
- **Wrong approach.** Rolling the camera would have meant rewriting each of them.
- **What was done.** The scene is drawn unturned, through the same lens, into a larger grid around the screen's. Each screen cell then takes the cell its middle falls on, turned about the lens's middle.
- **The cell's shape.** A cell is 8 × 16 pixels, so a row counts as two columns in the turn.
- **How big the larger grid is.** The bound is the farthest corner's reach from the lens's middle, plus one cell. Every angle's frame fits inside it on screens from 1×1 to 480×135. At 480×135 the grid is held to 512 × 256 cells, and the corners then take the nearest edge cell.

| Screen (cells) | Larger grid | Cells, times the screen's | Bytes (17 a cell) |
|---|---|---|---|
| 45 × 51 (POCO at 200 %) | 141 × 72 | 4.4 | 172,584 |
| 90 × 103 (POCO at 100 %) | 278 × 141 | 4.2 | 666,366 |
| 103 × 22 | 121 × 62 | 3.3 | 127,534 |
| 160 × 48 | 204 × 104 | 2.8 | 360,672 |
| 480 × 135 | 512 × 256 | 2.0 | 2,228,224 |

These are computed from `widest_frame`'s formula. The 45 × 51 figure agrees with the measured workspace below: 94 KiB unturned, 263 KiB turned.

## Exactness unturned, and what differs at the edge

**Test.** `unturned_the_turned_path_draws_the_screen_cell_for_cell`, on 160×48, 45×51, 103×22 and 90×103, in four camera modes.

**The first run** found 5 cells that differed out of 7,680 at 160×48 in `travel`. There were two causes:
- **Four cells inside the screen.** The fish's outline is broken at cells chosen by hashing the cell's grid coordinates. The larger grid's coordinates are offset, so the breaks fell elsewhere.
  - **Fix:** the hash now takes the cell's place on the screen (`Frame::at`). It is unchanged for the screen's own grid.
- **One cell on the top row.** A beam's dust starts from the first row drawn. On the screen's own grid that is row 0. On the larger grid the beam goes on above the screen.
  - **Kept:** the larger grid is the more faithful one here.

**After the fix:**
- every cell inside the screen's edge is identical in glyph, colour, depth and owner;
- at least 99 % of all cells are identical, the edge included.

## The turn's slope on the picture

**Test.** `level_the_horizon_stays_with_the_ground_as_the_phone_turns`, at 160×48:
- **The measure.** The sand's first row in each column is found by drawing the picture with sand and without it.
- **The angles.** 8° and 15° either way, on each of the four desk turns.
- **The result.** The median over columns 130–150 lies above the median over columns 10–30 for a clockwise turn. The difference matches `120 · tan θ / 2` rows within 2.5.

## Cost on the host

**Configuration** (MC-12.1: these numbers hold only here):
- an x86_64 container with 4 CPUs, Intel Xeon at 2.10 GHz;
- `rustc -O`;
- a scratch program calling `advance(50)` and then `render()` 300 times;
- `travel`, seed 5, face 30° up.

| Screen | Flat | 15° | 45° | 90° |
|---|---|---|---|---|
| 45 × 51 | 713 µs | 919 µs | 1215 µs | 1224 µs |
| 90 × 103 | 955 µs | 1339 µs | 1778 µs | 1819 µs |
| 160 × 48 | 1073 µs | 1371 µs | 1566 µs | 1293 µs |

**What this suggests.**
- A turned frame costs 1.3 to 1.9 times a flat one here.
- **A guess:** the phone's share is similar, because the extra work is the same drawing over more cells. Not measured on the POCO.
