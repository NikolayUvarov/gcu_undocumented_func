# POCO C40 charge sample boundary

[100005-KRN-0408](../../issues/100005-KRN-0408-the-pocos-fuel-gauge-in-init.md),
frost BOE, 2026-12-29. On LEG9 the merged owner tree, SHA-256
`e137e82e56123116b1b76ce6bebc45bd86a11187da643d1d756d50b7acc0f6d9`,
with overlays 6, 14, 17, gave these results with fdtget -tx.

| Node | Property | Hex cells |
|---|---|---|
| /soc@0/i2c@30706000 | reg | 30706000 1000 |
| /soc@0/i2c@30706000 | interrupts | 0 36 4 |
| /soc@0/i2c@30706000 | clock-frequency | 186a0 |
| /soc@0/i2c@30706000 | clocks | f5 f6 |
| /soc@0/i2c@30706000/SH366101@55 | reg | 55 |

The paired loader's gauge.h in tools/jr510_uboot/files/board/jlq/jr510
at c6586df5c uses only SMBus word 04 for voltage, then 1c for charge,
low byte first. Voltage outside 2000 to 5000 mV or charge above 100
invalidates the reading. Its boot-time clock setup is unsuitable for
granting the shared clock page to a runtime client.

The host model uses the existing DesignWare I2C interface with a
synthetic bus. A failed attempt also consumes the five-second polling
interval. A stopped reader or a failed transfer must yield unknown.
The ten-second expiry limits old client data even when a fresh call is
missed. A clock regression invalidates the local reading. The consumer
receives only percentage and monotonic sample time. The reader infers
no charging state, power source, time remaining or battery current.

Run `rustc --edition=2021 --test tests/jr510_gauge_host.rs -o /tmp/gauge-host`
and run the resulting test executable. The hardware requires an exclusive
I2C6 grant, gate ownership, permission for the fixed words and a service
that reports loss of its reader. No reader starts on the handset from
this change.

On LEG9 at 82e22c5cf, the five reader cases passed with the repository
Rust toolchain. The cases exercise the exact bus words, the 0 and 100
boundaries, an invalid high byte, failure of either transfer, polling
every millisecond, time regression, loss of the clock and expiry at
10 seconds. All 13 jr510_accel_host cases on this branch also passed.
The A148 trial on the handset still reported no battery device.
That boot used paired 2fc7aeb51 and did not contain this reader.
