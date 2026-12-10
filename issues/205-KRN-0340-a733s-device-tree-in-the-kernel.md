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

## Progress — 2026-12-10 (MOB / Codex)

Implementation on `codex/205-KRN-0340-a733-dt` adds the explicit wakeupgen
SPI forwarding rule, vendor UART layout, absent-property-only serial0 fallback,
and a distinct V103 watchdog layout. The watchdog differs from A31: CTRL 0x0c,
CFG 0x10, MODE 0x14, with 0x16aa0000 on CFG/MODE writes. It must not be
selected merely as an A31-compatible device.

Register evidence: Orange Pi vendor Linux commit
`3de7a14a69f9e1fcbfec914c972a5398f0abd6d9`,
[bsp/drivers/watchdog/sunxi_wdt.c](https://github.com/orangepi-xunlong/linux-orangepi/blob/3de7a14a69f9e1fcbfec914c972a5398f0abd6d9/bsp/drivers/watchdog/sunxi_wdt.c)
(`wdt_v103_reg`, restart/start/stop),
[bsp/drivers/irqchip/irq-sunxi-wakeupgen.c](https://github.com/orangepi-xunlong/linux-orangepi/blob/3de7a14a69f9e1fcbfec914c972a5398f0abd6d9/bsp/drivers/irqchip/irq-sunxi-wakeupgen.c)
(three cells, SPI only, unchanged parent specifier), and
[bsp/drivers/uart/sunxi-uart-ng.h](https://github.com/orangepi-xunlong/linux-orangepi/blob/3de7a14a69f9e1fcbfec914c972a5398f0abd6d9/bsp/drivers/uart/sunxi-uart-ng.h)
(TX 0x00, USR 0x7c, register width/stride in its driver).
No vendor implementation or board DTB is copied into this change.

At `b4ed5d24c`, the AArch64 kernel and UEFI loader compile locally; `fdt_host` (14 tests), `sunxi_watchdog_host` (4) and `sunxi_ir_host` (26) pass. Effector operation `20261209221027.003295407_006416` on un-rizen-service (Ubuntu 24.04 native, QEMU 8.2.2 Ubuntu, TCG) passed the AArch64 build, boot/fault-containment group and U-Boot device-tree group. Operation `20261209221258.340873400_006422` on i9 (Ubuntu 24.04 under WSL2) passed the x86 build and test-program build. These are partial checks, not the full QEMU or host-test set.

KRN's early review found the kernel 18 lines over its size budget. After merging `main` `da0dd0c3e`, the redundant watchdog wrapper is removed: `Mapped` selects the board's immutable layout directly, while its GPIO callers use only read/write. The watchdog's device-tree assignment follows the surrounding one-line style. The remainder is 10 lines (8790 in total); KRN authorized an exact, separately justified budget increase. That implementation is `cd18692b5`; the exact budget check passes.

The firmware branch merged main `50fa6eb96` (landing round 217) as
`04f26cdb7`. Effector operations `20261210153858.430645468_006778` and
`20261210154925.861783519_006782` on x32 (Ubuntu 22.04 native, QEMU 8.2.2,
AAVMF 2022.02, TCG) passed x86 and AArch64 builds/fixtures, the 44 FDT,
watchdog and IR host checks, 12 firmware input/packaging checks, four EFI
probe cases, and the AArch64 boot/fault and U-Boot device-tree groups.
These ran on the own branch; its built commit entered fast-test before the
checks. Nothing was built or tested on fast-test.

A common synthetic-tree harness compared the production reader at prior
main `f6acb3de54d764aa1d3a39f86a0cee072bdc3495` with this implementation.
Four positive cases fail before and pass
after: the vendor UART, the absent-stdout serial0 fallback, the forwarded SPI,
and the vendor watchdog. Two preservation controls, refusal of a forwarded
PPI and exclusion of reserved RAM, pass on both versions. Thus this does not
claim that every test fails before the change; the first acceptance checkbox
remains open for KRN's review of its wording and the recorded evidence.

Expanded unchanged x86/AArch64 regressions at `cd18692b5` are recorded in
the [board record](../docs/boards/orangepi4pro-a733-bringup.md#build-and-regression-evidence).
At 17:05 UTC, 43 of the 47 standard CI groups have a successful captured
exit and four have complete passing suite transcripts retained after a later
aggregate timeout; none remains pending. ARM network/TLS/Effector passed in
1903 s in operation 006822 after the previous run's host process group was
observed stopped. The unchanged retry had no controlling terminal. Initial
failures, platform-specific skips and the distinct configurations of isolated
checks remain recorded; this is not the integrator's full green gate.

The user currently has HDMI only, no USB-UART adapter connected; physical early-boot observation must be arranged before claiming the board criteria. The prepared Linux trial booted Ubuntu from NVMe and returned to SD on its next restart; this is not a MIND boot or native MIND PCIe evidence.

## Native HDMI observation — 2026-12-10 17:32 UTC

The maintainer saw `MIND>` on the A733 with cd18692b5's kernel, before the
watchdog-test image returned to Ubuntu. See the [board record](../docs/boards/orangepi4pro-a733-bringup.md#observed-mind-shell--2026-12-10-1732-utc)
for exact artifacts. This establishes kernel/shell execution but does not
replace this task's UART log, eight-CPU and peripheral-interrupt checks.
