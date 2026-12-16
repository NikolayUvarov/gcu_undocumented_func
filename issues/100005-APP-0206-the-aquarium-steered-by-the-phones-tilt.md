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
   - its climb within ±40°;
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

## Related

- [100005-APP-0199](100005-APP-0199-portrait-and-landscape.md): the desk's orientation.
- 100005-MOB-0046 (`jr510_accel`) and [100005-KRN-0385](100005-KRN-0385-the-compositor-turns-the-screen.md) (`display.wit` 1.8).
- [000-APP-0172](000-APP-0172-fish-first-person-and-showcase-in-the-aquarium.md) (`fish-eye`) and [000-APP-0173](000-APP-0173-food-new-fish-and-world-light-in-the-aquarium.md) (food).
