# 100005-APP-0206 — The aquarium steered by the phone's tilt, and the shrimp it eats counted

**Type:** tools (`wm/`) · **Owner:** tools track (`APP`) · **Priority:** P2 · **Status:** open (2026-12-16) · **Blocked by:** on the phone only: the tilt reaching `wm`, the accelerometer's gravity through `display.wit` (asked of MOB, [requests-MOB.md](requests-MOB.md), "The phone's tilt for wm's aquarium") · **Asked by:** the maintainer, 2026-12-16 · **Roadmap:** H / 100005 · **Constitution:** MC-5.5, MC-12.1, MC-12.3

## Problem

The maintainer asked on 2026-12-16:

> Добавь для аквариума режим обработки гироскопа и наклона так, чтобы в режиме рыбы и режиме движения камеры можно было управлять движением рыбы - наклон вперёд назад - движение вверх вниз, наклон влево вправо- соответствующие повороты. При наезде на креветку включать счётчик сьеденных отображать в углу экрана на рабочем столе верхний правый угол.
>
> Базовую позицию считать телефон наклоне вперёд на 45 градусов и ли назад (для игры лежа), мерять отклонения от этих позиций.

So in `fish-eye` and in `travel`, the phone's tilt steers: forward and back moves down and up, left and right turns. A shrimp reached is eaten and counted, and the count shows in the desk's top right corner. The base is the phone held 45° forward, or 45° back for playing lying down. The tilt is measured from that base.

The POCO C40's sensor is a Silan SC7A20 accelerometer (MOB's `jr510_accel`, 100005-MOB-0046). It has no gyroscope, so the tilt is read from gravity alone. On MOB's 100005-KRN-0385 branch the driver gives the compositor only the screen's orientation class (`display.wit` 1.8, `sensed`). No client can read the tilt yet.

## Plan

1. **A setting:** `aquarium-steer = off | tilt-forward | tilt-back`, off by default. It names the base: the phone held 45° forward (sitting) or 45° back (lying). It is on the Settings page beside the aquarium's other settings and saved in `data/wm.conf`.
2. **The tilt,** from gravity in the desk's axes (the desk's orientation applied):
   - the pitch about the screen's horizontal axis against the base, and the roll;
   - a dead zone of 4°, full at 30°, smoothed over 150 ms;
   - the top edge tilted away dives, tilted towards you climbs, and a tilt to the right turns right;
   - without a reading for 1 s the steering holds level, and `wm` says once why.
3. **`fish-eye`:** the fish followed swims where the tilt steers it, at its cruising speed:
   - its turn within its own bounds (a moray's within its spine's);
   - its climb within its own, about 24° either way (a fish's pitch as it swims; ±40° in the first plan looked wrong for a fish);
   - kept above the sand, below the water's top and within 15 units of the reef's path.

   The other fish swim on by their rules.
4. **`travel`:** the camera swims on along the reef on its schedule. The tilt turns it up to 60° either way, which moves it across the reef, and raises or lowers it. It stays within the reef's corridor: 6 units either side of the path, above the sand and below the water's top.
5. **Eating:** a shrimp reached by the steered fish's mouth (in `travel`, the camera) is eaten as any fish eats one, and counted.
6. **The counter:** from the first shrimp eaten, at the desk's top right under the top bar, while the setting is on. It starts again from none when the setting is switched on again.
7. **The reading** comes through `display.wit`, as asked of MOB. Until it does, `wm` says by name that there is no tilt sensor, and steers nothing.

## Acceptance criteria

- **Host tests:**
  - the tilt from gravity, for both bases and each desk orientation, with the dead zone and the bounds;
  - the fish followed and the travel camera steered within their bounds and the corridor;
  - a shrimp reached is eaten once and counted;
  - the same frames for the same seed and the same tilts;
  - with the setting off, nothing changes.
- **`wm`:** the setting's round trip through `data/wm.conf`; the counter drawn at the top right.
- **QEMU:** the wm and reef suites pass. Without a sensor, `wm` says so by name.
- **On the phone** (MOB, with the maintainer): steering at both bases. Not before the reading reaches `wm`.

## Progress

**2026-12-16, on `claude/wizardly-franklin-kec1a9`:** `wm`'s part, every step of the plan but the reading itself.

- **The tilt** (`wm/src/aquarium/tilt.rs`):
  - the reading is taken in mg in the panel's axes as Android takes them: x to the right edge, y to the top edge, z out of the face, lying face up z = +1000;
  - the desk's turn (`display.wit` 1.8's `orientation`, clockwise from the desk into the panel) is applied first; on `main` the desk is never turned;
  - the face's tilt towards the sky is measured from 45° (`tilt-forward`) or −45° (`tilt-back`); the tilt within the face, as a wheel, is measured from upright;
  - a dead zone of 4°, full at 30°; under 0.3 g no stick; eased a quarter of the way each step of 50 ms (150 ms).
- **The world** (`wm/src/aquarium/world.rs`), stepped as before at 50 ms:
  - `fish-eye`: the fish followed takes a wish turned up to 0.06 turns from its heading and up or down. It swims at a cruise of 0.9 (a moray at 0.7 of it). Near the sand (−1.15), near the water's top (0.75) and past 13 units from the path the wish turns back. It hunts nothing by itself and eats what its mouth reaches. Let go, it swims on by its rules.
  - `travel`: the camera keeps its schedule. The stick turns it at up to 0.1 turns a second within 60° and raises or lowers it at up to 0.6 units a second; it moves across the reef as it goes on, within 6 units of the path, and pitches up to 0.03 turns as it dives. It eats a shrimp within 0.3 units of its eye. Let go, it eases back to the path and level, two thirds of the way in a second and all of it within 10 s.
- **The aquarium** (`wm/src/aquarium/mod.rs`): `aquarium-steer`; a reading with the desk's turn (`sense`); level a second after the last reading; nothing steered while off or before a sensor spoke; the count drawn on the grid at the corner `wm` gives, from the first shrimp, and from none when switched on again.
- **`wm`:** the key in `data/wm.conf`, the **Steering** row on the background page (saying "no tilt sensor here" until one spoke), the corner at the first screen's top right under the top bar (under the information when it stands there), and the log: `[WM] AQUARIUM STEER TILT-FORWARD: NO TILT SENSOR, DISPLAY.WIT GIVES WM NO GRAVITY YET; NOTHING IS STEERED`, `… : THE TILT STEERS …`, `… : NO TILT READING FOR 1 S; LEVEL`, `[WM] AQUARIUM SHRIMP EATEN: N`.
- **Host tests:**
  - `tests/aquarium_host.rs`, 6 new: the stick for both bases and every desk turn, the dead zone, the bounds and the ease; the fish steered within the sand, the top and its corridor, and let go; the travel camera within its turn and corridor, on its schedule, and back on the path; a shrimp eaten once by the fish or the camera and none by a camera not steered; the same tilts giving the same scene, and off or without a sensor nothing changed; the count at the top right from the first shrimp the camera ate through the tilt, and from none again. All 51 pass.
  - `tests/wm_host.rs`: the key's round trip and a wrong value named, the Steering row. All 77 pass.
- **QEMU, x86, this container (TCG, 4 CPUs):** the whole wm suite passed at ca0d99027 (21 checks) and again at c5984ecd0 (22). The saved settings line carries `aquarium-steer = off`; the suite does not switch steering on.
- **The reef suite, the same container, at c5984ecd0:** passed. It ran the aquarium travelling for 30 minutes at 1920 × 1080 with steering off:
  - the scene's memory 323 KiB throughout, at most 22 fish, 35953 steps, 129 segments;
  - 7.2 frames a second of 10, 42 ms a frame on average, 8550 ms dropped;
  - a key to `wm`'s state line in 64 ms (median of 30).

  These are QEMU's figures in this container, not a machine's, and not comparable with the earlier runs on the i9 (MC-12.1).
- **Not done yet:**
  - the reading: MOB's gravity through `display.wit` (asked, `requests-MOB.md`), then the steering on the phone at both bases.

## Related

- [100005-APP-0199](100005-APP-0199-portrait-and-landscape.md): the desk's orientation.
- 100005-MOB-0046 (`jr510_accel`) and [100005-KRN-0385](100005-KRN-0385-the-compositor-turns-the-screen.md) (`display.wit` 1.8).
- [000-APP-0172](000-APP-0172-fish-first-person-and-showcase-in-the-aquarium.md) (`fish-eye`) and [000-APP-0173](000-APP-0173-food-new-fish-and-world-light-in-the-aquarium.md) (food).
