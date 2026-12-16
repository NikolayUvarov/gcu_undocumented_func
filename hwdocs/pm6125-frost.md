# POCO C40 power events and charge display

The MOB bench on 2026-12-16 used the enrolled BOE handset with JLQ JR510, PM6125 on SPMI SID 0, a private card and USB to the host. See [100005-MOB-0072](../issues/100005-MOB-0072-poco-power-off.md). Raw private logs stay on the bench. All register values below are hexadecimal.

## Measured events

The diagnostic loader read type 01 and subtype 04 at 0804 and 0805. During one boot it printed 03 from 0808 while the Gen2 PON latch at 08c0 held 41. That earlier diagnostic cannot identify a Gen2 wake. Log SHA-256 `cb99f4605d7ed3a2fdaaa1c2b8895a26324080ed9674f1501c157e67cbf0481d`.

| Operation | PON 08c0 | WARM 08c2 | POFF 08c5 | SEQ 08c7 | Private ring SHA-256 |
|---|---|---|---|---|---|
| USB update boot to B 27 | 41 | 00 | 02 | 80 | `a8875416d798f6866651d19bba328d197c8168e02b595356cf24fb0e3c7704e5` |
| Menu shutdown with cable, B 27 | 40 | 00 | 02 | 80 | `072e2c2160fff6a60e60d5c1924014051f985aa20686a1604ef162d56a95337f` |
| Hold Power with cable, A 26 | c0 | 00 | 80 | 80 | `c92535ccfee8fc026c0e1d28f9eeae6d2332c261b2f7d95961e8e11bbcdbae4e` |

In the second row the camera recorded a new logo. USB disappeared at 14:36:03 UTC and returned at 14:36:49. PMIC register 0880 read e4 at each start and a4 after setup. A readback of a4 during MIND did not prevent external power from starting this phone. The latches do not establish whether firmware restored the mask, nor which input arrived first in the last row. A bootloader screen can stop normal startup only after the firmware has handed over control.

## Sources and scope

Xiaomi's frost-r-oss kernel, revision 47cd8bd80c2c910ed35feadf16e41785fd114603, Linux GPL-2.0, is the source for these register and board facts.

- [Power-on driver](https://github.com/MiCode/Xiaomi_Kernel_OpenSource/blob/47cd8bd80c2c910ed35feadf16e41785fd114603/drivers/soc/jlq/pmic/pon/qpnp-power-on.c) and [JLQ power-off notifier](https://github.com/MiCode/Xiaomi_Kernel_OpenSource/blob/47cd8bd80c2c910ed35feadf16e41785fd114603/drivers/soc/jlq/pmic/pon/jlq-poweroff.c). The first three bits of 0810 report Power, Volume Down and cable. The RTC reboot request is distinct from the PON latch.
- [C3MN board](https://github.com/MiCode/Xiaomi_Kernel_OpenSource/blob/47cd8bd80c2c910ed35feadf16e41785fd114603/arch/arm64/boot/dts/jlq/jr510_c3mn.dts#L159-L198) and [gauge driver](https://github.com/MiCode/Xiaomi_Kernel_OpenSource/blob/47cd8bd80c2c910ed35feadf16e41785fd114603/drivers/soc/jlq/power/supply/sh366101_fg.c). The SH366101 on I2C6 at 55 provides SMBus little-endian words at 04 for millivolts and 1c for charge percent. The charger is on I2C4. A valid reading alone says nothing about charge current or thermal regulation.
- [Clock tree](https://github.com/MiCode/Xiaomi_Kernel_OpenSource/blob/47cd8bd80c2c910ed35feadf16e41785fd114603/arch/arm64/boot/dts/jlq/jr510_clock.dtsi), [clock offsets](https://github.com/MiCode/Xiaomi_Kernel_OpenSource/blob/47cd8bd80c2c910ed35feadf16e41785fd114603/include/dt-bindings/jlq/jr510/offset-top_crg.h) and [I2C controllers](https://github.com/MiCode/Xiaomi_Kernel_OpenSource/blob/47cd8bd80c2c910ed35feadf16e41785fd114603/arch/arm64/boot/dts/jlq/jr510_i2c.dtsi). I2C6 is at 30706000. Its peripheral clock uses bit 1 at 345111c0 and its source uses bits 2 to 0 at 34511124.
