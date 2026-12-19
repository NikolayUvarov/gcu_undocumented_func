# 100004-KRN-0367 — NODE_UPDATE in the status LED's bank: reads, and writes that leave the LED's bits alone

**Type:** kernel (aarch64), `NODE_UPDATE` · **Owner:** `KRN` · **Priority:** P1 · **Status:** in progress (2026-12-13: in `main` since round 241; the Zero 3's run is MOB's) · **Blocked by:** — · **Roadmap:** H / [100004](100004-two-allwinner-boards-before-the-phone.md) · **Constitution:** MC-1.5, MC-2.3, MC-3.1, MC-12.1

## Problem

MOB's request of 2026-12-13 (`KRN/2026-12-13T0807Z-MOB-node-update-in-the-status-leds-bank.md` on `internal-dev-messages`).

- `platform::kernel_owns` (aarch64) holds the status LED's whole pin bank, 0x24 bytes (100004-PRT-0019). On the Zero 3 that is port C, since the LED is PC13.
- `NODE_UPDATE` therefore refuses every register of that bank, even a read with mask 0.
- SPI0's pins, PC0 and PC2 to PC4, are in that bank. MOB's first SPI release on the Zero 3 (202612130746) failed its trial on `sunxi_spi FAILED: Rights` when init read PC_CFG0 (PIO +0x48).
- On the H5 the LED is PA17, so TWI0's PA_CFG1 and PA_PULL0 ([100004-KRN-0366](100004-KRN-0366-the-allwinner-boards-i2c-buses-in-init.md)) are refused the same way.
- A mask of 0 still writes the register's old value back on every node today. In the LED's bank that write can undo the tick's flip of the LED.

## Plan

1. **A mask of 0 is a read** on every node: the register is read and returned, and nothing is written.
2. **In the status LED's bank,** with the LED at pin n, `NODE_UPDATE` refuses with `rights` only a write that touches the LED. The bank's layout is the one the kernel already uses (four configuration registers, then the data register, two drive registers and two pull registers):
   - its function nibble: CFG(n/8), bits 4·(n%8) to +3;
   - any non-zero mask on DAT, the one register the kernel writes every second;
   - its drive bits: DRV(n/16), bits 2·(n%16) and +1;
   - its pull bits: PULL(n/16), bits 2·(n%16) and +1.
3. **Every other register and bit of the bank** is written as on any node. On the Zero 3 (PC13) that leaves:
   - refused: CFG1 +0x4C bits 20–23, DAT +0x58, DRV0 +0x5C bits 26–27, PULL0 +0x64 bits 26–27;
   - allowed: SPI0's PC_CFG0 +0x48, mask 0x0007_7707.
4. **The rest of `kernel_owns` is unchanged:** the bank stays out of any range lent to a driver, and the GIC, watchdog and ECAM stay as they are.

**Why the LED stays safe:**
- the kernel writes the LED's configuration once, before init runs, and DAT by a read-modify-write each second;
- nobody else may then write DAT;
- the other bits of the other registers do not change the LED.

## Acceptance criteria

- [ ] A host test of the rule on both boards' banks (PC13 on the H616, PA17 on the H5):
  - each of the LED's bits refused;
  - any non-zero mask on DAT refused;
  - a read of every register allowed;
  - SPI0's PC_CFG0 write and TWI0's PA_CFG1 and PA_PULL0 writes allowed.
- [x] The QEMU suites unchanged on both architectures, and the kernel within its size budget. Round 241's gate r241b (`main` 15f480c0e) passed every group; budget 8797.
- [ ] On the Zero 3, recorded with the firmware and build IDs:
  - init's write of PC_CFG0 is logged;
  - the status LED still flips every second after it.

  A compile or a host test is not evidence of this (MC-12.1).

## Progress (KRN, 2026-12-13)

- `common/nodes.rs`: `sunxi_pin_bits(offset, pin)`, a pin's bits in a bank's register, and all of DAT.
- `kernel/src/arch/aarch64/platform.rs`: `kernel_owns_bits(at, mask)`. In the LED's bank it refuses only a mask that meets those bits; elsewhere it is `kernel_owns` as before. The x86_64 and wasm forms own nothing, as their `kernel_owns` does.
- `kernel/src/scheduler.rs`: `node_update` asks `kernel_owns_bits`, and a mask of 0 returns the register's value and writes nothing. init's lock polls of PLL_AUDIO and PLL_VIDEO0 no longer write those registers back, nor log a line each.
- `tests/nodes_host.rs`: `the_status_leds_bits_in_its_bank`, PC13 and PA17, passes.
- The kernel's size grows by 7 lines, to 8797. The budget is raised in a commit of its own.

## Related

- [100004-KRN-0368](100004-KRN-0368-the-boards-spi-buses-in-init.md): the SPI buses, which need PC_CFG0 on the Zero 3.
- [100004-KRN-0366](100004-KRN-0366-the-allwinner-boards-i2c-buses-in-init.md): the H5's TWI0 pins in the LED's bank.
- [100004-KRN-0369](100004-KRN-0369-one-pin-lent-to-a-driver.md): one pin lent to a driver, on the same per-pin layout.
- [100004-KRN-0372](100004-KRN-0372-the-zero-3s-cpu-clock-read-at-boot.md): reads with mask 0 that must write nothing.
