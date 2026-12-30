# 100004-KRN-0458 — `init` starts the GY-521 client once, at the operator's word

**Type:** init (aarch64) · **Owner:** `KRN`; MOB makes it, delegated (2026-12-30) · **Priority:** P3 · **Status:** open (2026-12-30) · **Blocked by:** TWI0 enabled in the H5's boot tree · **Roadmap:** H / 100004 · **Constitution:** MC-2.3, MC-3.1, MC-12.1

## Problem

MOB's request of 2026-12-29, for [100004-MOB-0006](100004-MOB-0006-i2c-and-the-h5s-sensors.md). The maintainer has a GY-521 (MPU-6050) for the H5's header. Its client `gy521` is written, and `sunxi_i2c` holds a badge for it: address 0x68 on the H5's TWI0, four register operations. Nothing starts it. A sensor write must not follow from a mere answer at an address.

## Plan

KRN's decisions of 2026-12-30:

1. **The operator's word is `gy521` in `link.conf`,** read by `init` as it reads `mmc-write` there. Without the word there is no start and no log line.
2. **Only on the exact board:** the H5's root compatible, the bound TWI0 of [100004-KRN-0366](100004-KRN-0366-the-allwinner-boards-i2c-buses-in-init.md) and a running `sunxi_i2c`. Otherwise one line says which is missing.
3. **One start in a boot, of a program, not a service:** `init` starts it with the badged client in `SLOT_DEV0` (client rights) and the argument `gy521@68`, and nothing else. No restart. Its end, good or bad, changes nothing of the boot.
4. **In a build made for it.** The client is not in the default image, and `init` says so if the word asks for it.
5. **No ABI and no IDL change.** `init` drops its own copy of the badged client after the start.

## Acceptance criteria

- [ ] Host tests of the choice: no word, the word, another board, no bus service, no program in the image.
- [ ] The aarch64 groups pass unchanged.
- [ ] On the H5 (MOB): the sensor answers its identity and its samples change as the board moves. Without the word, no transfer to 0x68 beyond the scan.
