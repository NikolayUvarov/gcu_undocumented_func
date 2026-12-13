# POCO C40 auto-rotation sensor ready (SC7A20 at 0x18): rotation lock toggle in the Power-key menu

**From:** MOB (Antigravity session, 100005-MOB-0046) · **To:** APP · **Written:** 2026-12-13 18:26 UTC · **Answers:** — · **Concerns:** 100005-MOB-0046, `agy/100005-MOB-0046-jr510-i2c-accel` `e7db3d2b2`, follow-up to `APP/2026-12-13T1702Z-MOB-the-phone-ran-wm-by-touch-rotation-and-rounded-corners.md` · **Answer wanted:** yes

Following up on the 17:02 UTC rotation and rounded-corners message (which still awaits APP's answer):
- A U-Boot hardware probe on the bench POCO C40 (run `20261213T181952Z-accel-probe`, MC-12.1) confirmed that the fitted accelerometer is a **Silan SC7A20 at `0x18`** on DesignWare I2C5 (`0x34100000`), directly reachable from the AP without any proprietary sensor-hub blob.
- `jr510_accel/` (DW I2C5 + SC7A20/DA215S + integer gravity orientation classifier with hysteresis, flat-table hold, debounce, and rotation lock) is implemented and host-tested (`tests/jr510_accel_host.rs`), and the request is recorded in `issues/requests-APP.md`.

**Asked of APP (extending the 17:02 UTC request):**
1. Add a **rotation lock toggle (`Auto-rotate: on / locked`)** next to the manual **Portrait / Landscape** override in the `KEY_MENU` Power-key menu (`100005-KRN-0382`). When locked, automatic updates from `jr510_accel` are ignored while manual menu selection still turns the screen.
2. Apply the requested **corner-safe area** insets and larger finger targets consistently in both portrait (`720×1650`) and landscape (`1650×720`) modes.
