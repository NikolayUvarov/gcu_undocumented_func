# X-Powers AXP313A — the Orange Pi Zero 3's PMIC

**Scope:** the AXP313A on the maintainer's Orange Pi Zero 3 (H618), read by `axp_pmic` through `sunxi_i2c` on R_I2C, 2026-12-13. The phone's AXP803 is another chip. Recorded by [100004-MOB-0082](../issues-done/100004-MOB-0082-the-boards-knowledge.done).

**Sources:** Linux v6.12's tree of the board; Linux's `axp20x-regulator.c` ranges as `axp_pmic/src/axp313.rs` carries them; U-Boot v2026.10's built `.config` for the board and `board/sunxi/board.c`; TF-A v2.15.0's `plat/allwinner/sun50i_h616/sunxi_power.c`; [100004-MOB-0007](../issues/100004-MOB-0007-the-axp313a-pmic.md), [100004-KRN-0366](../issues/100004-KRN-0366-the-allwinner-boards-i2c-buses-in-init.md); the run in the Zero 3's [profile evidence](../docs/profile/aarch64-orangepi-zero3/evidence.md) (release 202612130721, branch 72f0b75d4, now in `main`). **Status words** as in [allwinner-h5.md](allwinner-h5.md).

## Wiring

- Address 0x36 on R_I2C (0x07081400); its interrupt on PC9, level low; its inputs from the 5 V supply. *source*.
- **The rails and what they feed** (the tree's names and limits, all always-on): DCDC1 `vdd-gpu-sys` 0.81–0.99 V; DCDC2 `vdd-cpu` 0.81–1.10 V; DCDC3 `vdd-dram` 1.10 V; ALDO1 `vcc1v8` 1.8 V (port PG, where the UWE5622's SDIO pins are); DLDO1 `vcc3v3` 3.3 V (ports PC, PF, PH, PI, the microSD and the EMAC). *source*.

## Registers read

- **Version (0x03, masked with 0xCF): 0x4B, the AXP313A.** U-Boot's table also names 0x48 (AXP1530) and 0x4C (AXP313B); TF-A accepts all three. *board*, *source*.
- **Outputs (0x10): 0x1F**, all five on. *board*.
- **Rails, decoded:** DCDC1 0.900 V, DCDC2 1.000 V, DCDC3 1.100 V, ALDO1 1.800 V, DLDO1 3.300 V (selectors 40, 50, 60, 13, 28). These are the registers decoded by Linux's ranges, **not a voltmeter's reading**. *board*, 2026-12-13, the same after a reboot.
- **Selector ranges:** DCDC1 0.5–1.2 V by 10 mV (0–70), 1.22–1.54 V by 20 mV (71–87), 1.6–3.4 V by 100 mV (88–106); DCDC2 the first two ranges; DCDC3 0.5–1.2 V and 1.22–1.84 V (71–102); the LDOs 0.5–3.5 V by 100 mV. *source*.
- Three reads took 3468 µs (`READ IN 3468 US`) at the bus's polled rate. *board*.
- The host test's values (DCDC1 0.92 V, DCDC2 1.1 V) are a model's, not the board's.

## Who sets the rails

- **U-Boot's SPL** sets DCDC2 to 1000 mV and DCDC3 (the DRAM's) to 1100 mV before the DRAM (`CONFIG_AXP_DCDC2_VOLT=1000`, `CONFIG_AXP_DCDC3_VOLT=1100`, `CONFIG_R_I2C_ENABLE=y`); both match what MIND read. *source*, *board*.
- **TF-A** reads the version and sets no regulator; at PSCI `SYSTEM_OFF` it sets register 0x1A bit 7 to power the board off. *source*; not run.
- **MIND Core sets nothing:** `axp_pmic`'s badge on `sunxi_i2c` allows address 0x36 only, a register byte then a read, registers 0x00–0x2F; a write is refused (shown on the host only). *main*, *host*.

## Not done

Setting a rail; a refused rail shown on the board; the power key and the interrupt; a power-off from the shell with `axp_pmic` running (it needs the maintainer to power the board on again). MOB-0007.
