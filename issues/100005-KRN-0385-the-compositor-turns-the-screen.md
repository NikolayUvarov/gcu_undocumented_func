# 100005-KRN-0385 — The compositor turns the screen: orientation in `display.wit`, a sensor's source and a safe area

**Type:** compositor, service interface (`display.wit`) · **Owner:** `KRN`; MOB may make it on its own branch under this number (delegated 2026-12-16), and KRN reviews it before its landing request · **Priority:** P2 · **Status:** in progress (2026-12-16, POCO A/B desktop exercised) · **Blocked by:** — · **Roadmap:** H / [100005](100005-the-x-prime-a15-max-tablet-a-mobile-ui-test-stand.md) · **Constitution:** MC-12.1, MC-12.4, MC-12.7

## Problem

MOB's requests of 2026-12-13 on `internal-dev-messages`:
- `KRN/2026-12-13T1702Z-MOB-screen-rotation-for-the-phone-compositor.md`;
- `KRN/2026-12-13T1825Z-MOB-poco-c40-i2c5-accel-grant-and-orientation-sink.md`, point 2.

The maintainer wants portrait and landscape on the POCO C40, switched from the Power-key menu (`KEY_MENU`, [100005-KRN-0382](../issues-done/100005-KRN-0382-a-menu-key-code.done)) and from its accelerometer (`jr510_accel`, 100005-MOB-0046).
- The panel scans portrait only (720x1650).
- MIND does not drive the JR510's display layer: the boot screen is reused.
- So the turn is the compositor's, in software.

## Plan

The shape KRN takes (2026-12-16):

1. **`display.wit` 1.8:**
   - an `orientation` enum: `up`, `right`, `down`, `left` (0°, 90°, 180°, 270° clockwise from the panel's scan);
   - `orientation() -> orientation`, and the screen's size as clients see it (turned);
   - `set-orientation(orientation, locked: bool)`, on the client the shell and wm hold: the menu's manual choice, and its lock;
   - a client badged for a sensor (`BADGE_ORIENTATION`) whose only call is `sensed(orientation)`. The compositor takes it only while not locked, and that client can do nothing else;
   - a `safe-area` record: insets in pixels for each edge, and the corners' radius, answered with the size. It is read from a board setting the compositor is given, not guessed.

   Version 1.7 is refused with a message naming it (AGENTS.md section 3).
2. **The compositor:**
   - it draws into the framebuffer through the turn, rotating each damage box and its pixels on the copy to the panel;
   - clients see the turned size;
   - a change is a new screen generation (177-KRN-0274's), so clients draw again at the new size;
   - 0° costs nothing more than today.
3. **Input:** the compositor is not on the input path, so `nvt_ts` turns its absolute coordinates.
   - It holds a client that reads the orientation (no other right).
   - It reads the orientation again when the generation changes.
4. **Measured:** the time of a full turned copy on the handset (ms per 720x1650 frame), and of a typical damage box, against the unturned copy.

## Acceptance criteria

- [x] Host tests:
  - the turn of boxes and pixels at the four angles, with odd sizes and boxes at the edges;
  - a box's turn and its inverse are the same box;
  - `display.wit` 1.8 in the IDL fuzzer;
  - the lock: `sensed` ignored while locked.
- [ ] QEMU: a client sees the turned size at 90°, and a pixel it draws lands where the turn puts it (a screenshot's pixel); 0° unchanged in every display suite.
- [ ] On the POCO C40, recorded with the build ID: the four orientations from the menu, the accelerometer's turn with and without the lock, the touch aligned at each, and the measured copy times. A compile is not evidence (MC-12.1).

## Related

- 177-KRN-0274: screen generations.
- 000-KRN-0381: the compositor's comparison a word at a time.
- 100005-MOB-0043 (`nvt_ts`), 100005-MOB-0046 (`jr510_accel`).
- APP: wm's side (its layout at the new size, the safe area).

## Enrolled POCO presentation bench (2026-12-16)

The maintainer requests an autonomous aquarium desktop with automatic rotation. Use the private AArch64 build flag `MIND_POCO_PRESENTATION=1`, USB networking and no enrolled WCN opt-in. On 720×1650 A/B boots the shell starts one ordinary wm. Its showcase uses a lent desktop and follows the compositor generation. On the earlier paired loader the accelerometer remains absent and the desk stays upright. The I2C5 loader must be checked against both slots before the sensor run.

The bench loader and kernel move together to handoff 56 (68 images, ABI 47). The public handoff number is assigned only after integration. Display 1.8 retires selectors 1 through 16 because the wire header carries only the major version. A stale desk must be lent again. The initial scope is the desktop. The firmware console, capture orientation, an explicit safe area, menu lock UI and full acceptance checks remain separate.

### POCO C40 observation, 2026-12-16

Paired loader bdb5c35b0 and signed AArch64 slot A version 21 at 61eae6924, presentation and USB networking enabled, enrolled WCN disabled. Effector completed the update and BOOT0 sequence 53 confirmed A with B version 20 retained. The shell requested wm at 3.671 s. The camera showed the aquarium moving before the first server acknowledgement. The owner confirmed automatic turns, fish in portrait and landscape, and menu input. The compositor recorded 720×1650 → 1650×720 → 720×1650 → 1650×720 with the same wm, then a fresh wm taking the landscape desk. The first full copies took 37,351 µs upright and 121,577 µs at 270°. These are individual samples. The latter exceeds the 83 ms interval requested at 12 fps.

Host tests covered all four scan and inverse touch transforms, clipped damage, the lock and the 1.8 IDL fuzzer. The four-CPU AArch64 normal QEMU suite passed. Separate AAVMF slot tests exercised version 20 → 21 and return to 20 after an unconfirmed trial or a changed sensor executable. The QEMU pixel test, explicit safe area, all four physical angles with a menu lock, independent unplugged restart and full gate remain unverified.
