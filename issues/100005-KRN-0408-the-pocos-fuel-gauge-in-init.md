# 100005-KRN-0408 — The POCO C40's fuel gauge in `init`

**Type:** init (aarch64) · **Owner:** `KRN`; MOB makes it, delegated (2026-12-16) · **Priority:** P2 · **Status:** B154 reader and supervisor started on the phone (2026-12-30 UTC) · **Blocked by:** integration gate and power transition checks · **Roadmap:** H / 100005 · **Constitution:** MC-3.1, MC-3.3, MC-12.1, MC-12.3

## Problem

MOB's request in `issues/requests-KRN.md`, POCO C40 fuel gauge access (2026-12-16), for [100005-MOB-0076](100005-MOB-0076-poco-status.md).

- The status beside the camera wants the battery's charge. Release 28 has no battery service.
- The paired loader reads an SH366101 at 0x55 on the DesignWare I2C6 at 0x30706000, with SMBus Read Word of 0x04 and 0x1c. The charger on I2C4 is separate.

## Plan

KRN's decisions of 2026-12-16:

1. **One board-only reader of I2C6.** Grant its 4 KiB page and the cable status read only. No interrupt is needed for polling.
2. **The clock is the loader's** (KRN, 2026-12-30, in place of a narrow call to a clock's owner). The loader opens I2C6's two gates, reads them back, and only then sets the node to `okay`. It leaves them open, as it does for I2C5, the touch panel's bus and the SD host. Nobody changes them at run time, and no clock page or call goes to anyone. A node that is not `okay` gets no grant and no access, since a register read with the gate shut may hang the bus.
3. **Only the reading leaves it.**
   - Its clients get a read-only call: the charge, whether it is known, and its age. The interface is PRT's ([100005-PRT-0026](100005-PRT-0026-a-battery-sample-with-its-unknowns.md)).
   - The shell and `wm` get that client, and no bus, address or register (MC-3.3).
   - Reads are bounded in rate, no faster than once every few seconds, never once a frame.
   - A reader that stops leaves no old charge behind: its clients get `unknown`, not the last value.
4. **The gauge's address and words are fixed in the reader.** A client cannot name another address on the bus.

## Acceptance criteria

1. Host tests: the reader's SMBus words and their decoding, its rate bound, and `unknown` after a failed or stale read.
2. QEMU: `init` builds for aarch64, and the aarch64 groups pass unchanged.
3. On the POCO C40 (MC-12.1, MOB's bench): the charge read while charging and on battery, and gone from the status when the reader is stopped.

## Reader boundary, 2026-12-29

The board-only reader requests fixed SH366101 words through the
existing DesignWare bus interface. See [the board notes](../docs/boards/poco-c40-gauge.md).
All five gauge cases and 13 accelerometer cases passed on LEG9.
No change to init, active grants, power control or the service ABI.
A client still needs a bounded call and a liveness signal so it can
drop cached values immediately when the reader stops.

## Related

- [100005-MOB-0076](100005-MOB-0076-poco-status.md), PRT's and APP's requests (POCO C40 battery status; POCO status beside the camera).
- [100005-KRN-0409](100005-KRN-0409-the-compositors-marks-clear-of-a-rounded-corner.md): the marks beside that status.

## B151 field report, 2026-12-29

The archived ring confirms the battery service lacked a device at
0.648 s. Init can now check the proposed I2C6 handoff without accessing
the hardware. The paired loader has no runtime gauge node. Clock ownership,
a service for partial readings and physical validation remain open.
See [the configuration and evidence](../docs/boards/poco-c40-gauge.md#missing-charge-on-b151-2026-12-29).

The [host and QEMU runs](../docs/boards/poco-c40-gauge.md#host-checks-2026-12-29)
cover a disabled and an enabled fixture, rejection of invalid resources,
the two words on the model and the return from a failed poll. Two
four-CPU AArch64 suites passed. The complete gate is outstanding.

## Runtime candidate, 2026-12-30

The loader, reader, narrow supply grant and battery 1.1 clients follow
the agreement in 75e319fd2. The clock witness is mandatory. The A152
observation and remaining checks are in [the board notes](../docs/boards/poco-c40-gauge.md#a152-and-the-live-reader-candidate).

## B154 handset, 2026-12-30 UTC

With the same slot and a new loader the two services started. The
reader returned 82% and 4216 mV. Supply changed from Unknown to External.
See [boots 207 and 208](../docs/boards/poco-c40-gauge.md#b154-live-charge-2026-12-30-utc).
