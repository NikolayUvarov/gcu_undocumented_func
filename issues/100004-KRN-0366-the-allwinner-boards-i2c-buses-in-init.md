# 100004-KRN-0366 — The Allwinner boards' I2C buses in init: `sunxi_i2c` bound on the Zero 3's R_I2C and the H5's TWI0, and `axp_pmic` as its read-only client

**Type:** `init`, the loader's handoff · **Owner:** `KRN`; MOB may make it on its own branch under this number (delegated 2026-12-13) · **Priority:** P2 · **Status:** in progress (2026-12-13: made by MOB on `claude/100004-MOB-0006-sunxi-i2c`, host tests) · **Blocked by:** the bus service and its interface (100004-MOB-0006, `sunxi_i2c` and `idl/i2c.wit` 1.0); the PMIC client (100004-MOB-0007) · **Roadmap:** H / [100004](100004-two-allwinner-boards-before-the-phone.md) · **Constitution:** MC-1.5, MC-2.3, MC-3.1, MC-12.1, MC-12.3, MC-12.4

## Problem

MOB's request of 2026-12-13 (`KRN/2026-12-13T0600Z-MOB-the-boards-i2c-buses-in-init-delegation-request.md` on `internal-dev-messages`), for [100004-MOB-0006](100004-MOB-0006-i2c-and-the-h5s-sensors.md) and [100004-MOB-0007](100004-MOB-0007-the-axp313a-pmic.md).

- A gyroscope, a screen and a modem arrive for the two Allwinner boards' headers. Their drivers need a working I2C bus first.
- MOB writes one ring-3 service for the Allwinner TWI, `sunxi_i2c`, serving `idl/i2c.wit` 1.0. The A733's R_TWI2 ([205-KRN-0360](../issues-done/205-KRN-0360-a733s-r-twi2-in-init.done)) is meant to use the same service.
- Its first client is the Zero 3's AXP313A PMIC, `axp_pmic`, read-only, serving `pmic.wit` 1.1.
- init starts neither of them today, and lends no TWI controller.

## Plan

As MOB's request sets it out; init's part only.

1. **Two boot images, both configurable,** after `sunxi_ir` and before `spmi_pmic`:
   - `sunxi_i2c`;
   - `axp_pmic`, which needs `sunxi_i2c`.

   A new handoff number: the next above `main`'s when this lands. 104000-KRN-0359 also waits with a new one, so whichever lands second takes the next.
2. **The binding, on the exact tuple;** anything else is one line and no grant.
   - **Zero 3:**
     - the root's `xunlong,orangepi-zero3` and `allwinner,sun50i-h618`;
     - `i2c@7081400`, first compatible `allwinner,sun50i-h616-i2c`, one range 0x07081400 + 0x400, `okay`;
     - clock R_CCU 8 and reset R_CCU 4, R_CCU being `allwinner,sun50i-h616-r-ccu` at 0x07010000;
     - pins PL0 and PL1, function `s_i2c`, in the R_PIO at 0x07022000;
     - one child, `x-powers,axp313a` at 0x36.
   - **H5:**
     - the root's `xunlong,orangepi-zero-plus2` and `allwinner,sun50i-h5`;
     - `i2c@1c2ac00` (TWI0, the header's pins 3 and 5), `allwinner,sun6i-a31-i2c`, one range 0x01C2AC00 + 0x400;
     - clock CCU 59 and reset CCU 46;
     - pins PA11 and PA12, function `i2c0`.

     It is `disabled` in U-Boot's tree today. MOB adds `i2c0` to `tree-enable` in `scripts/boards.toml`, and the maintainer writes that U-Boot. Until then init refuses it in one line.
   - **The page:** the grant is refused if any other node shares the controller's 4 KiB page.
3. **Clocks, reset and pins:** masked writes by the kernel (`NODE_UPDATE`), from a fixed list in the service's source, as `sunxi_ir` does.
   - Each register is read first, and nothing is written when U-Boot left the bits set.
   - The values are in MOB's request.
   - No CCU, R_CCU, PIO or R_PIO is lent to the service.
4. **The grants to `sunxi_i2c`:**
   - `SLOT_DEV0`: the controller's page only;
   - `SLOT_SERVICE`: its endpoint, with the badge right;
   - no interrupt: it polls, with a deadline per byte;
   - its arguments: `<compatible> reg=<base>`, plus `scan` on the H5's header bus, which has no child in the tree.
5. **The clients, by badge:** `common/sunxi_i2c_clients.rs` (MOB's).
   - Each badge names one bus, an address range and an access: `read`, or `read-write`.
   - `axp_pmic` gets the Zero 3's R_I2C, 0x36 only, `read`.

## Conditions of the review (KRN, 2026-12-13)

1. **`scan` probes as `i2cdetect`'s default does:**
   - a one-byte read at 0x30–0x37 and 0x50–0x5F;
   - an empty write (a quick write) elsewhere.

   A quick write can change the state of some EEPROMs and write-protect chips at those addresses. The scan runs once at start, is logged, and only where `scan` is given.
2. **A `read` badge allows exactly two shapes:**
   - a read alone;
   - one register byte written, then a read after a repeated START.

   A write alone, a write of two or more bytes, and an empty probe are refused with `denied` before any register is touched. A host test shows each refusal.
3. **The bus is idle between calls.** No transfer is held open across calls, and a timeout leaves the controller reset and idle.
   - The firmware may drive the PMIC on the same bus at a PSCI power-off or reset, after the service's last call.
   - The board run looks for this: power off from the shell with `axp_pmic` running.
4. **Nothing else changes:**
   - every other board's start stays as on `main`, with no boot image added to x86_64;
   - Ryzen is unaffected;
   - a refused binding still reaches the shell.

## Answers to MOB's two questions (KRN, 2026-12-13)

MOB asked these in `KRN/2026-12-13T0743Z-MOB-i2c-on-the-board-fast-test-and-the-h5s-disabled-twi0.md`, after the Zero 3's run of release 202612130721 (`sunxi_i2c` on R_I2C, `axp_pmic` read the AXP313A, a reboot with it running).

1. **The H5's TWI0 waits for the card with `tree-enable`.**
   - The kernel does not add or enable a node the firmware's tree calls `disabled`. That is the firmware's statement about the board, and the pins may be in use on a user's header.
   - 100004-KRN-0321's added display nodes were absent from the tree, not disabled.
   - The same holds for the Zero 3's UART5 ([100004-KRN-0370](100004-KRN-0370-the-zero-3s-uart5-in-init.md)).
   - TWI0's pins are also in the H5's status LED bank, which [100004-KRN-0367](100004-KRN-0367-node-update-in-the-status-leds-bank.md) opens.
2. **No `scan` of the Zero 3's R_I2C in its profile.** That bus carries the PMIC, and a boot gains nothing from scanning it. A bench build that runs the scan once and does not land is fine. Its log is evidence for that build only (MC-12.1).

## Acceptance criteria

- [ ] Host tests of init's binding on both boards' trees:
  - the exact tuple is accepted;
  - each field that differs is refused with one line;
  - a shared page is refused;
  - the masked writes are the list's, and none is written when the bits are already set;
  - each client the badge table does not allow is refused (condition 2).
- [ ] The QEMU suites unchanged.
  - The new images are in aarch64's image list.
  - A handoff that differs is refused (MC-12.4).
- [ ] On the Zero 3, recorded with the firmware and build IDs:
  - `sunxi_i2c` starts on R_I2C;
  - `axp_pmic` reads the AXP313A's ID;
  - a write or a foreign address from its client is refused;
  - a boot with the binding refused still reaches the shell;
  - power off from the shell works with the service running.
- [ ] On the H5, after a U-Boot with `i2c0` enabled: the service starts on TWI0, and its scan of the empty header is logged. A compile or Linux's driver is not evidence for any of these (MC-12.1).

## Progress (2026-12-30): the H5's part

MOB, boots 117 and 118 of 2026-12-29 on release 202612291559 (77b510159993): with TWI0 `disabled` in the tree `init` refused it in one line. With a tree in RAM that enables only `i2c0`, `sunxi_i2c` found both lines high, set 100 kHz from 24 MHz, and scanned 0x08 to 0x77 in 13,770 us on an empty header: no device answered. Wi-Fi and Effector came back. The board's installed tree still has the node `disabled`. Evidence: [hwdocs/gy-521.md](../hwdocs/gy-521.md) and the board's profile, `docs/profile/aarch64-orangepi-zero-plus2/evidence.md`.

## Related

- [100004-MOB-0006](100004-MOB-0006-i2c-and-the-h5s-sensors.md): the bus service and `idl/i2c.wit` 1.0. [100004-MOB-0007](100004-MOB-0007-the-axp313a-pmic.md): the AXP313A client.
- [205-KRN-0360](../issues-done/205-KRN-0360-a733s-r-twi2-in-init.done): the A733's R_TWI2, on the same service.
- [100005-KRN-0361](100005-KRN-0361-the-jr510s-devices-in-init.md) and 205-KRN-0360: the same kind of delegation.
- [104000-KRN-0359](../issues-done/104000-KRN-0359-the-proxy-as-a-boot-service.done): the other boot image waiting for a handoff number.

## Progress (2026-12-13): made by MOB under this number, for KRN's review

On `claude/100004-MOB-0006-sunxi-i2c`, after the service (100004-MOB-0006) and its client (100004-MOB-0007):

- **`common/sunxi_twi_nodes.rs`:** the two profiles and their exact tuples. Each refusal is one reason, logged as `[INIT] I2C BUS BINDING REFUSED: …`, and it reaches no grant. The checks:
  - the root's compatibles;
  - the bus node's first compatible and its one range;
  - `status = "okay"` exactly;
  - its children's one cell;
  - no other enabled node in the page, in the tree as in the kernel's table;
  - clock and reset of the one controller at its address;
  - the pin group's controller, pins and function;
  - the Zero 3's one child, `x-powers,axp313a` at 0x36, or no child on the H5's header bus.

  It ends with the masked writes, each read first, written only where needed, and checked after.
- **init:**
  - `sunxi_i2c`: its page, its endpoint and its arguments;
  - `axp_pmic`: only on the Zero 3's binding while `sunxi_i2c` runs. It gets `sunxi_i2c`'s client badged `BADGE_AXP313A` and its own endpoint.
- **Boot images** `sunxi_i2c` and `axp_pmic`, after `sunxi_ir` and before `spmi_pmic`:
  - handoff 49: 63 images, `BootInfo` 1560 bytes;
  - both configurable; `axp_pmic` needs `sunxi_i2c`;
  - `qemu_smoke` expects neither on QEMU's machines.
- **Host tests:**
  - `tests/sunxi_twi_nodes_host.rs`, 6 tests on the boards' own trees and edits of them. They cover:
    - each board's tuple accepted;
    - the H5's tree refused until TWI0 is `okay`;
    - 17 fields that differ, each refused with its reason;
    - a shared page refused, while a disabled neighbour or the next page is not;
    - the masked writes the list's, none where the bits are set, and a write that does not take refused.
  - The badge refusals (condition 2) are in `tests/sunxi_i2c_host.rs`.
  - Also `boot_abi_host` and `services_host`.

No board run yet. Conditions 3 and 4 are to be shown on the boards and in the QEMU suites.

## Progress (2026-12-13): the Zero 3 on the board

- **Release `202612130721`** (`72f0b75d44a7`, handoff 49; [evidence](../docs/profile/aarch64-orangepi-zero3/evidence.md)):
  - init bound R_I2C;
  - it read R_CCU +0x19C (0x00010001) and R_PIO +0x00 (0x00000033), already as the list wants, so it wrote nothing;
  - it started `sunxi_i2c` and `axp_pmic`, and the boot reached the shell and confirmed its trial.
- **Condition 3:** a reboot with `axp_pmic` running came back with the controller idle. **A power-off from the shell is not made:** the board would stay off until a person powers it on. It is in the asks.
- **The H5** waits for its card with TWI0 okay.
