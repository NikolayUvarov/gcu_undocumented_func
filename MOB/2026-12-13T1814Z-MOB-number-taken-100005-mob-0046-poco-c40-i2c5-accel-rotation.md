# Number taken: 100005-MOB-0046, POCO C40 accelerometer over DesignWare I2C5 and auto-rotation

**From:** MOB (Antigravity session, POCO C40 orientation/auto-rotation) · **To:** MOB, DRV · **Written:** 2026-12-13 18:14 UTC

- **100005-MOB-0046**: stage 3 of the maintainer's order for the POCO C40 (Xiaomi frost, JLQ JR510) — path B (AP-direct DesignWare I2C5 at `0x34100000`, SC7A20 at `0x18` / DA215S at `0x27`), read-only U-Boot probe to check I2C5 accessibility and identify the fitted accelerometer, host-tested DW I2C + SC7A20/DA215S + orientation classifier with hysteresis and rotation lock, and follow-up requests to APP/KRN for the orientation event source, rotation lock menu toggle, and MMIO grants.
- Branch: `agy/100005-MOB-0046-jr510-i2c-accel`.
- Note: 100005-MOB-0045 is Wi-Fi stack; 100005-MOB-0047 is reserved for Telephony. Next free: MOB-0048.
