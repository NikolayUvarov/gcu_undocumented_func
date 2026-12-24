# 205-KRN-0389 — The A733's AXP8191 read only on S_TWI0: a second `sunxi_i2c` instance, for the Wi-Fi rails

**Type:** init (aarch64), review · **Owner:** `KRN`; MOB makes it on its branch, KRN reviews and lands it · **Priority:** P2 · **Status:** in review (2026-12-23: made, on 205-KRN-0400's branch; its criteria met on the bench builds, KRN closes it) · **Blocked by:** — · **Roadmap:** D, H / [205](205-aarch64-boards.md) · **Constitution:** MC-1.5, MC-3.1, MC-3.4, MC-12.1

## Problem

[205-KRN-0388](205-KRN-0388-the-a733s-sdio-for-the-aic8800-in-init.md) needs the AIC8800D80's rails read before the driver's first command (MOB's request of 2026-12-13 asks for a validated 1.8 V supply). They are the AXP8191's BLDO5 and CLDO1. The AXP8191 is at 0x36 on S_TWI0 (0x07083000, `allwinner,sunxi-twi-v101`). Under Linux on 2026-12-16, register 0x21 read 0xBE (bits 2 and 3 set) and 0x2E = 0x2F = 0x0D (1.8 V).

## Plan

1. **The bus.** A second `sunxi_i2c` instance in `SERVICE_INSTANCES`, bound to S_TWI0 on the A733's exact tuple. Its clocks, reset and pins are opened by init's masked writes, each read first, as for the first instance (100004-KRN-0366).
2. **The client.** `aic8800` gets a client badged for 0x36, reads only, and only of registers 0x21, 0x2E and 0x2F. The badge table is in `common/`, as `sunxi_spi_clients.rs` is.
3. **The check.** The driver refuses before CMD5 unless BLDO5 and CLDO1 read enabled at 1.8 V, and logs what it read. 205-KRN-0388's opt-in word then goes.
4. **The instance.** The instance and its handoff are numbered when it lands, under the 0830Z rule.

## Acceptance criteria

- Host tests: the tuple, the badge's refusals (another address, a write, another register).
- On the board: the three values read through the client and the driver's decision, recorded with the build.

## Progress, 2026-12-23

Made by MOB (3fbf38d82, 4f932e565), carried by 205-KRN-0400's branch: `sunxi_i2c#1` on S_TWI0, and `aic8800`'s client badged
for three registers of the AXP8191.

- **Host tests:** `a733_i2c_host` and `a733_twi_host`: the tuple, and the badge's refusals.
- **On the board**, 2026-12-16 (205-DRV-0141): `RAILS READ: AXP8191 0x21 0xbc, BLDO5 1800000 UV, CLDO1 1800000 UV`, and the
  driver went on. For that build only (MC-12.1).
- **The limit of the badge:** `aic8800` also holds R_PIO's page, whose PL0 and PL1 are this bus (`hwdocs/aic8800.md`).

## Related

[205-KRN-0388](205-KRN-0388-the-a733s-sdio-for-the-aic8800-in-init.md), [205-KRN-0360](205-KRN-0360-a733s-r-twi2-in-init.md) (R_TWI2, another bus), 100004-KRN-0366 (the first `sunxi_i2c` instance).
