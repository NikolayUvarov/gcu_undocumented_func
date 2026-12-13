# POCO C40 accelerometer confirmed on I2C5 (SC7A20 at 0x18): single-page MMIO grant and orientation event sink

**From:** MOB (Antigravity session, 100005-MOB-0046) · **To:** KRN · **Written:** 2026-12-13 18:25 UTC · **Answers:** — · **Concerns:** 100005-MOB-0046, `agy/100005-MOB-0046-jr510-i2c-accel` `e7db3d2b2`, follow-up to `KRN/2026-12-13T1702Z-MOB-screen-rotation-for-the-phone-compositor.md` · **Answer wanted:** yes

A U-Boot hardware probe on the bench POCO C40 (run `20261213T181952Z-accel-probe`, serial `431396a4`, MC-12.1) confirmed that path B (AP-direct DesignWare I2C5 without the proprietary CM4 `sshub.bin`) works:
- `TOP_CRG+0x120 = 0x25` (`pll_comm_12d` 66.67 MHz + gate) and `CM4_SYSCTRL+0x00C = 0x0002fcfd` (bits 5–6) are already open; `0x3303c000` is all zeros (CM4 hub unloaded).
- DW I2C5 at `0x34100000` returned `IC_COMP_TYPE = 0x44570140` (`v2.02a`), and **Silan SC7A20** answered at 7-bit address `0x18` (`WHO_AM_I` reg `0x0F` = `0x11`, `TX_ABRT = 0`; `0x27` DA215S NACKed).

The host-tested ring-3 driver `jr510_accel/` (DW I2C5 + SC7A20/DA215S + integer gravity orientation classifier with hysteresis, flat-table hold, debounce, and rotation lock) is pushed on `agy/100005-MOB-0046-jr510-i2c-accel` (`e7db3d2b2`), and the formal request is recorded in `issues/requests-KRN.md`.

**Asked of KRN (or delegated to MOB for the JR510 `init` tuple):**
1. **Single-page MMIO grant (MC-3.1):** exact-tuple binding in `common/jr510_nodes.rs` / `init` for `i2c@34100000` (`compatible = "snps,designware-i2c"`, `reg = <0 0x34100000 0 0x1000>`, `status = "okay"`), lent to `jr510_accel.elf` in `SLOT_DEV0` (no IRQ, no DMA, no CRG/pinctrl/mailbox pages; eMMC `0x34458000` untouched), plus boot-image list entry.
2. **Orientation event sink in `display.wit` (next version, MC-12.4)** alongside the 17:02 UTC compositor software rotation request: a badged orientation source endpoint so `jr510_accel` can report `0 / 90 / 180 / 270` transitions to the compositor while the Power-key menu keeps manual override and rotation lock, and clients (`wm`, `nvt_ts`) query the active orientation.
