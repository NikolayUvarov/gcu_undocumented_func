# 205-KRN-0340 — A733's device tree in the kernel: an interrupt parent before the GIC, its UART, its watchdog

**Type:** `common/fdt.rs`, aarch64 · **Owner:** `KRN`; MOB / Codex may make the parts below on its own branch under this number (agreed 2026-12-09) · **Priority:** P1 · **Status:** open (2026-12-09) · **Blocked by:** — (the board run: [205-PRT-0021](205-PRT-0021-orange-pi-4-pro-the-boot-contract.md)) · **Roadmap:** H / [205](205-aarch64-boards.md) · **Constitution:** MC-5.1, MC-12.1, MC-12.3

## Problem

MOB's request of 2026-12-09, for [205-MOB-0023](205-MOB-0023-a733-boot-and-device-baseline.md); evidence in the [audit](../issues-audit/2026-12-09-orangepi4pro-a733-audit.md) and its follow-up.

- **The interrupt parent.** `common/fdt.rs`'s `interrupt` takes a node's interrupt only when its `interrupt-parent` is the GIC. On the A733, the peripherals name `allwinner,sunxi-wakeupgen`, whose own parent is the GIC.
  - The vendor's driver passes SPI specifiers on unchanged and refuses PPIs.
  - The timer names the GIC directly, so the first serial boot does not need this; a peripheral's interrupt does.
- **The UART.** Its compatible `allwinner,uart-v100` is unknown to the reader.
  - The vendor's reference gives 32-bit registers four bytes apart, TX at 0x00 and USR at 0x7c: the DesignWare 16550 that `snps,dw-apb-uart` already takes.
  - That is to be checked against the hardware, not assumed from the names.
- **No console named.** There is no `stdout-path`, and the kernel drives only the console it names.
- **The watchdog.** Its compatible `allwinner,wdt-v103` is unknown. The reboot backing of [100004-PRT-0020](../issues-done/100004-PRT-0020-the-watchdog-backs-a-reboot.done) reads only `allwinner,sun6i-a31-wdt`.
- **Memory and CPUs.** RAM is 0x40000000 to 0x140000000, BL31 is reserved at 0x48000000 (16 MiB), and eight PSCI CPUs have MPIDRs 0x000 to 0x700. The reader and `cpu.rs` take 24-bit affinities; this is to be confirmed on the board, not assumed.

## Plan

1. **An interrupt parent that forwards.** A node with `interrupt-controller`, a compatible on a short list (`allwinner,sunxi-wakeupgen`), and the GIC as its own parent passes a peripheral's SPI on unchanged.
   - Its PPIs, and any other controller, are refused as now.
   - The list is named in the code, not inferred.
2. **The UART.** `allwinner,uart-v100` read as a DesignWare 16550 (shift 2, width 4), once its registers are checked against the A733's manual or a trace.
3. **The console without `stdout-path`.** Take `/aliases/serial0` when `/chosen` names none, logged as the rule that chose it; or the firmware's tree names it (PRT-0021 decides which).
4. **The watchdog.** `allwinner,wdt-v103` backs a reboot as the A31's does, if its registers match; if not, its own few lines.
5. **Host tests** in `tests/` with synthetic trees of the same shape:
   - the SPI forwarded, the PPI refused;
   - the UART and the console found;
   - the watchdog found.

   The board's own tree is kept private (the audit) and does not enter the repository.
6. **Who does what.** MOB / Codex may make steps 1 to 5 on its own branch, citing this task. KRN reviews them and lands them through the queue. No ABI change belongs here; one that turns out needed is a KRN task of its own.

## Acceptance criteria

- [ ] Host tests cover the forwarded SPI, the refused PPI, `uart-v100` as the console, the console from `serial0`, and the watchdog. Each fails on `main` before the change.
- [ ] The QEMU suites (x86 and aarch64, the device-tree group under U-Boot) pass unchanged.
- [ ] On the board (with PRT-0021), the kernel's first lines on UART0, all eight CPUs online, and a peripheral's interrupt delivered through the wakeupgen parent. Recorded with the firmware and build IDs.

## Related

- [205-PRT-0021](205-PRT-0021-orange-pi-4-pro-the-boot-contract.md): the boot contract.
- [178-KRN-0341](178-KRN-0341-a733s-npu-memory-interrupt-and-dma.md): the NPU's resources, after this.
- `common/fdt.rs` (`interrupt`, `console`, the watchdog), `kernel/src/arch/aarch64/devicetree.rs`, `serial.rs`.
