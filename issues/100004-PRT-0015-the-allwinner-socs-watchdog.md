# 100004-PRT-0015 — The Allwinner SoCs' watchdog: a frozen board restarts by itself

**Type:** port (`kernel/src/arch/aarch64`, `common/fdt.rs`) · **Owner:** `PRT` (the kernel session) · **Priority:** P1 · **Status:** in progress (2026-12-13: the Zero 3 reset by the watchdog 16 s after a freeze, on a watchdog-test build of main 7ffb81e37; the Zero Plus2's run left) · **Blocked by:** — (the boards' runs: MOB, 100004-MOB-0002, 0003) · **Main task:** [100004](100004-two-allwinner-boards-before-the-phone.md) · **Roadmap:** track H · **Constitution:** MC-1.2, MC-5.1, MC-12.1, MC-12.2

## Problem

MOB asks for it (`internal-dev-messages`, `KRN/2026-11-12…-MOB-…-watchdog-a-frozen-board-restarts-by-itself.md`). The maintainer wants the SoCs' hardware watchdogs used (2026-11-12).

- **x86 has one.** The chipset's watchdog is the kernel's own: Intel's TCO ([000-KRN-0076](000-KRN-0076-a-frozen-machine-restarts-and-starts-safely.md)) and the AMD FCH's ([213-KRN-0125](213-KRN-0125-the-amd-fch-watchdog.md)). It is armed with the tick and fed from the boot CPU's tick.
- **aarch64 has none.** A frozen board stays frozen until someone pulls its power.

The two boards' trees (100004-PRT-0013) name the watchdog by `compatible`:

| SoC | Board | Node | `compatible` |
|---|---|---|---|
| H5 | Orange Pi Zero Plus2 | `watchdog@1c20ca0` | `allwinner,sun6i-a31-wdt` |
| H618 | Orange Pi Zero 3 | `watchdog@30090a0` | `allwinner,sun50i-h616-wdt`, `allwinner,sun6i-a31-wdt` |

The A64 (the PinePhone) names the A31's timer as well.

## Plan

1. **`common/fdt.rs`:** the board's record gets the first enabled node compatible with `allwinner,sun6i-a31-wdt`, by its first `reg`.
2. **`kernel/src/arch/aarch64/watchdog.rs`.** The A31's watchdog registers, as the SoCs' user manuals name them: `CTRL` 0x10 (restart: key 0xA57 and bit 0), `CFG` 0x14 (bits 1:0, 01 a reset of the whole system), `MODE` 0x18 (bit 0 enable, bits 7:4 the interval, 0xB 16 s). Linux's `sunxi_wdt.c` is a cross-check, not a source.
   - **Armed with the tick:** set to reset the whole system 16 s after the last feed, its longest interval (x86's is 30 s); the boot line says so.
   - **Fed** every second from the boot CPU's tick.
   - **Stopped** before a halt the kernel chose, a reboot and a power-off. TF-A's `SYSTEM_RESET` may use the same timer on sunxi, so the kernel does not stand in its way.
   - **Its page is the kernel's:** no task is lent it (`kernel_owns`).
   - **The registers are kept apart** behind a trait, as `fch.rs` keeps the AMD FCH's.
3. **The kernel's budget** (MC-1.2): raised in a commit of its own if the change needs it, naming the mechanism. A watchdog fed from the kernel's own tick is the kernel's: a frozen kernel cannot ask a task to feed it.

## Acceptance criteria

- **Host:**
  - against a register model: armed (configured, then enabled, then fed), fed, stopped; a register that does not take the value refused and left stopped (`tests/sunxi_watchdog_host.rs`);
  - the H5's and the H618's trees give the watchdog at 0x01C20CA0 and 0x030090A0; `virt`'s gives none (`tests/fdt_host.rs`).
- **QEMU `virt`:** no watchdog, and the boot line says so; the aarch64 suites pass as before.
- **The boards (MOB):** on each board, a freeze followed by a reset within the interval, recorded for that board (MC-12.1).

Not covered: a board stopped in U-Boot, a card that does not boot, a wedged chip. For those, the bench's power device (100004-MOB-0009).

## Progress

**Made (2026-11-12)** on `claude/100004-PRT-0015-allwinner-watchdog`, steps 1 to 3:
- **`common/fdt.rs`:** `Board::watchdog`, the first enabled node compatible with `allwinner,sun6i-a31-wdt` whose first `reg` holds its 0x20 bytes.
- **`kernel/src/arch/aarch64/sunxi_wdt.rs`:** the registers and `arm`, `restart`, `disable`:
  - `arm` sets the interval while the timer is stopped, restarts it, sets `CFG` to a reset of the whole system (its other bits kept), then enables it and restarts it again;
  - a register that does not read back what it was given leaves the timer stopped, and the boot line says why.
- **`kernel/src/arch/aarch64/watchdog.rs`:**
  - `start` at the end of `interrupts::init`, once the tick runs;
  - `feed` from `advance`, each second of the boot CPU's tick;
  - `stop` in `halt_all`, `acpi::reboot` and `acpi::power_off`;
  - `freeze`, the stop of every CPU that leaves the watchdog running, for the test kernel.
- **`kernel_owns`:** the watchdog's registers, so no task is lent its page.
- **`watchdog-test`:** on aarch64 every CPU stops for good 20 s after each boot. The SoC keeps no status across the watchdog's reset, so a board that runs it restarts every 36 s or so.
- **The kernel's budget:** raised to 7700 in its own commit (43aa7e3b): 7640 lines after it.
- **Tested in this container:**
  - `tests/sunxi_watchdog_host.rs`: armed in order, fed, stopped; CFG or MODE that does not take the setting refused, left stopped. It passes.
  - `tests/fdt_host.rs`: the H5's and the PinePhone's 0x01C20CA0, the H618's 0x030090A0, none on `virt`. It passes.
  - The aarch64 kernel builds, with and without `watchdog-test`.
- **On acc-1** (Effector, QEMU under TCG), at 2a87a348: "aarch64: boot and fault containment" (164 s) and "aarch64: the board from a device tree, under U-Boot" (113 s) passed. Their boots, through AAVMF's ACPI and through U-Boot's tree, each said `WATCHDOG: NONE (THE FIRMWARE NAMES NO WATCHDOG THIS KERNEL DRIVES)`.
- **Landed** in `main` d44b673a (round 123, candidate 73298271: its 45 groups passed on the maintainer's machines; GitHub CI on the candidate sat queued, as on earlier rounds).
- **Left:** the boards' runs (MOB).

## Progress — 2026-12-13: the Zero 3 reset by its watchdog (MOB)

A test release, **202612130651**: `main` 7ffb81e37 with the kernel built `--features watchdog-test` (its aarch64 freeze second moved from 20 to 12 in the bench copy only; unused here, as the trial path below came first), the other images main's. Effector operation `20261213065242.088377910_001117`; COM3 on LEG9 read raw at 115200 throughout (`wdt-console-0652.txt`, SHA-256 `88b4f99f3a1a25b303563a364e4d2cb0cdcc310c12eda87c78f1230219cee04d`, kept on LEG9). The console:
- 06:56:47.4 UTC `BOOT: SLOT A LOADED ON TRIAL`, then `WATCHDOG: ALLWINNER A31 AT 0x30090a0, A RESET AFTER 16 S WITHOUT THE BOOT CPU'S TICK` and `WATCHDOG TEST: THE TRIAL STOPPED FOR GOOD BEFORE INIT`;
- nothing for 16 s, then at **06:57:03.4** `U-Boot SPL 2026.10`: the watchdog's reset, 16.0 s after the freeze (within the 0.05 s the reading's chunks allow);
- `RECORD MIND\BOOT0 SEQUENCE 25: SLOT A, NOT CONFIRMED, 0 TRIES LEFT`, `SLOT A NOT CONFIRMED, NO TRIES LEFT`, `SLOT B LOADED`: the board came back on its previous release by itself; Effector reported `fell back: slot B runs version 202612080506`.

The board's criterion is met for the Zero 3 with this build (MC-12.1). The Zero Plus2's run is the H5's lead session's. Then exact main was released again (202612130657, confirmed).

### Board run on the H5, 2026-12-13 (MC-12.1)

**The H5's run (MOB), 2026-12-13.** Two releases through Effector of exact `main` 7ffb81e37 with the aarch64 kernel built `--features watchdog-test` (202612130915 and 202612130933), the console captured on COM16 with a time on each chunk read (LEG9's clock, UTC). The second run:

| Time (UTC) | Console |
|---|---|
| 09:40:36.618 | `BOOT: SLOT B LOADED ON TRIAL` |
| 09:40:36.849 | `MIND CORE KERNEL: WATCHDOG: ALLWINNER A31 AT 0x1c20ca0, A RESET AFTER 16 S WITHOUT THE BOOT CPU'S TICK`, then `WATCHDOG TEST: THE TRIAL STOPPED FOR GOOD BEFORE INIT` |
| 09:40:52.893 | `U-Boot SPL 2026.10`: the board restarted by itself, **16.0 s** after the stop |
| 09:41:04.767 | `BOOT: SLOT B NOT CONFIRMED, NO TRIES LEFT` |
| 09:41:06.832 | `BOOT: SLOT A LOADED`, then `INIT STARTED`; the board back on its confirmed release 202612130903 |

The first run (09:16) showed the same sequence, untimed. Nothing else could restart the board there: the CPUs stopped with interrupts off before init, so neither PSCI's reset nor the kernel's trial timer ran. A reset on command, for comparison: `WATCHDOG: A RESET IN 0.5 S UNLESS THE FIRMWARE'S COMES FIRST`, `REBOOT VIA PSCI SYSTEM_RESET` at 09:40:22.163, the SPL at 09:40:22.722 (PRT-0020). The H5's half of the boards' criterion is met (MC-12.1: this board, these builds); the Zero 3's is its session's.

## Related

- [100004](100004-two-allwinner-boards-before-the-phone.md): the two boards.
- [000-KRN-0076](000-KRN-0076-a-frozen-machine-restarts-and-starts-safely.md), [213-KRN-0125](213-KRN-0125-the-amd-fch-watchdog.md): x86's watchdogs.
- [100004-PRT-0014](100004-PRT-0014-a-kernel-entered-at-el2-goes-on-at-el1.md): the EL2 exit the boards' cards carry.
