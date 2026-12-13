# 100004-MOB-0002 — The first boot on the Orange Pi Zero Plus 2 H5

**Type:** porting (a board) · **Owner:** `MOB` · **Priority:** P1 · **Status:** open · **Blocked by:** [100004-MOB-0001](100004-MOB-0001-the-boards-sd-card.md) (the card); the board wired to a host ([issues-human, section 14](../issues-human/README.md#14-the-two-allwinner-boards-on-the-bench)); for the console past the kernel's lines, the kernel session's answer on the busy-detect and the console channel (100004's message to `KRN`) · **Main task:** [100004](100004-two-allwinner-boards-before-the-phone.md) · **Constitution:** MC-1.3, MC-12.1, MC-12.3

## Problem

MIND Core's aarch64 image has run only in QEMU. The H5 board is the nearest thing to the A64 at hand. Its first boot shows what the port assumes that a real Allwinner board does not give:
- the UEFI map and the tree as U-Boot gives them;
- the GIC-400 and PSCI from TF-A;
- the DesignWare UART at shift 2, width 4;
- 512 MiB;
- no disk the system drives once the loader has run (100004-MOB-0005).

## Plan

1. **On the host first:** the board's device tree (Linux's `sun50i-h5-orangepi-zero-plus2.dts`, as U-Boot installs it) through `common/fdt.rs`'s host tests: the GIC, the timer, the console, PSCI, the memory. That is the kernel session's (`PRT`); asked in 100004's message.
2. **In QEMU, the nearest stand-in:** `virt` under U-Boot's UEFI, 4 × Cortex-A53, GICv2, 512 MiB (the group "aarch64: the board from a device tree, under U-Boot", with `-m 512`). This only shows that the image fits in the memory.
3. **On the board,** over UART0 at 115200, recorded line by line:
   - U-Boot's banner and version, and our loader's lines;
   - the kernel's `BOARD` line: the GIC, the UART, the CPUs, the memory;
   - every CPU through PSCI, the timer's ticks, the shell or `link`;
   - a reboot through PSCI.
4. **What fails** goes to its owner as a request: the kernel to `PRT` and `KRN`, `init` to `KRN`, a driver to `DRV`.

## Acceptance criteria

- **The board boots to the shell or `link`,** with four CPUs, and reboots on command.
- **Its log is kept** in this issue's progress, with:
  - the board's revision;
  - U-Boot's and TF-A's versions;
  - the card;
  - the adapter and the host (MC-12.1).

## Progress (2026-11-10)

**Found before the board: entered at EL2, the kernel stops at `init`'s first system call.**
- **Why EL2:** TF-A hands over to U-Boot at EL2, and U-Boot's defconfigs for both boards do not set `ARMV8_SWITCH_TO_EL1`. So `BOOTAA64.EFI` and the kernel start at EL2.
- **What the code has:** nothing in `bootloader/src` or `kernel/src/arch/aarch64` reads `CurrentEL` or drops to EL1.
- **Reproduced in QEMU** (8.2.2, TCG): the U-Boot group with `virtualization=on` added (`--machine virt,acpi=off,gic-version=2,highmem=off,virtualization=on`).
  - The loader, the kernel's `BOARD` line and `INIT STARTED` come as usual.
  - Then U-Boot's handler reports `"Synchronous Abort" handler, esr 0x56000000`: an SVC taken to EL2, where `VBAR_EL2` is still U-Boot's. The machine resets.
- **Without `virtualization=on`** the same tree passes: `virt` has no EL2 then.
- **Asked of the kernel session** (`KRN/2026-11-10T0700Z-MOB-entered-at-el2-…`): the drop to EL1 for every CPU, and a CI group with `virtualization=on`.

**Without a GOP** (the H618's case), under U-Boot in QEMU, the system boots to `MIND>` and starts programs. The `normal` suite then fails only on its expectation of `PID=1` for the first program.

**The card** for this board is 100004-MOB-0001's `dist/boards/mind-orangepi-zero-plus2-h5.img`.

## Progress (2026-11-29): the first boot on the board

**The setup (MC-12.1):**
- **The board:** Orange Pi Zero Plus2, H5 (SoC ID 0x1718), 512 MiB. Its silkscreen, as the maintainer read it: «Orange Pi2 Rev1.0».
- **The firmware,** as TF-A and U-Boot print it:
  - TF-A `v2.15.0(release)`;
  - U-Boot SPL and U-Boot proper 2026.10, `Model: OrangePi Zero Plus2`, both from `scripts/board_uboot.sh`, settings 5.
- **The card:** a 32 GB SDHC (MID 0x28, OEM "BE"), written by `build-and-write.sh --board` from `fast-test` 537fa428e. This build carries the kernel's heartbeat (100004-PRT-0019) and its watchdog (100004-PRT-0015), and `sunxi_mmc` (100004-MOB-0005).
- **The console:** UART0 at 115200, through a CH340 adapter (USB 1A86:7523) to the Windows host's COM15, using `mindlink`.
- **The power:** the board is powered from a USB hub, and the CH340 hangs on the same hub.

**What the board did:**
- **The first try:** the adapter's TX was on the board's TX. The board booted, and its LEDs showed:
  - U-Boot's preboot lit both LEDs (PL10 and PA17, 100004-MOB-0014);
  - then the red PA17 blinked once a second: the kernel's heartbeat.
  - The adapter heard only 13 zero bytes.
- **With TX and RX swapped,** `mindlink hello` answered at once: `"MIND Core link", protocol 1`.
- **The boot, recorded from SPL on** (a later power-on): SPL, `DRAM: 512 MiB`, TF-A's `Detected Allwinner H5 SoC`, `PMIC: Assuming H5 reference regulator design`, U-Boot's preboot `gpio: pin PL10 (gpio 234) value is 1` and `PA17 (gpio 17)`, the loader's manifest check, then:
  - **the kernel's `BOARD` line:** `GICV2 GICD=0x1c81000 GICC=0x1c82000 … UART=0x1c28000 16550 SHIFT 2 WIDTH 4 … TIMER PPI 27 CPUS 4 PSCI SMC … ENTERED AT EL2`;
  - **the LED and the watchdog:** `STATUS LED: PIN 17 OF THE PORT AT 0x1c20800`, `WATCHDOG: ALLWINNER A31'S AT 0x1c20ca0, A RESET AFTER 16 S`.
- **Over the link:**
  - **`init`:** `READY`.
  - **`sunxi_mmc`:** `SDHC CARD … 4 DATA LINES, HIGH SPEED, U-BOOT'S CARD CLOCK; … READ-ONLY BY ITS ARGUMENT`. `vfs_server` mounted the boot volume and the log volume from it, read-only.
  - **`cpus`:** four CPUs online.
  - **`time`:** `TSC HZ=24000000`, no RTC.
  - **`free`:** `MEMORY: 315 MIB`.
- **Two kernel findings,** sent to the kernel session:
  - **The memory left in U-Boot's areas:** `physmap` shows about 113 MiB of U-Boot's `boot code` and 83 MiB of `loader data`, beside 315 MiB of free RAM. The kernel arena and the boot images account for most of the `loader data`. Whether the `boot code` areas can join the frame pool once boot services exit is the question; on a 512 MiB board they are a fifth of the memory.
  - **The late timed waits:** about a third of the timed waits, 6060 of 18903 a minute, end more than 2 ms late, by up to 21 ms. Every late one is found by the boot CPU's 100 Hz tick, none by a wake IPI.
- **No device key:** `keystore` has no RNDR, so `ssh` and `tls` refuse every connection. This is the Cortex-A53's known gap, recorded in 100000.

**The reboot on command fails** (two tries). `mindlink reboot` gives `restarting`. The console then shows `init (PID 1) ASKED TO RESTART THE MACHINE` and `REBOOT VIA PSCI SYSTEM_RESET`, and nothing more for 75 s: no SPL. The LEDs stay dark.
- **The kernel's side:** the kernel stops its watchdog before the call (`acpi::reboot`).
- **TF-A's side:** TF-A v2.15's `sunxi_system_reset` arms the watchdog at `SUNXI_R_WDOG_BASE` (0x01f01000, the A64's map, which TF-A uses for the H5 too) for 0.5 s. It waits 1 s, then panics. Its boot console is not a runtime console, so a panic would not show.
- **Not settled yet:** whether the H5 resets through that timer and then fails to start, or never resets. U-Boot's own `reset` (its watchdog driver, at 0x1c20ca0) is the next try. It has not run yet: the adapter came back only after the 2 s autoboot was over.
- **Asked of the kernel session:** to arm the A31 watchdog it knows, at its shortest interval, before the PSCI call, rather than stop it. A reset that TF-A does not make is then the watchdog's.

**A power-on that hangs:** taking the board's power away alone, then back, twice stopped U-Boot after `Loading Environment from FAT… Unable to read "uboot.env"`. Both times the LEDs stayed dark, and once the host lost the CH340 at the same moment. Turning the whole hub off and on, adapter too, booted the board each time. Two suspects, neither tested yet:
- the adapter's TX line feeding a board that is meant to be off;
- the hub's 5 V sagging.

**Settled later the same day,** with an FTDI adapter (FT232R, set to 3.3 V) on the host's COM16:
- **The hang at power-on is the adapter's TX feeding the board.** A script held TX low (a break) while the board was off and released it when SPL started. The board, powered off alone and on again, then booted cleanly, with no stop at `Loading Environment`.
- **With the FTDI wired right, no break is needed:** the board, powered off alone and on again, came up to the link 23 s later (`UPTIME MS=23060`), as the maintainer saw it do once before with this adapter. The CH340 had no voltage jumper and was likely at 5 V.
- **A held break does not stop the kernel:** the heartbeat went on blinking under it.
- **A warm reset through the A31 watchdog works.**
  - U-Boot's `reset` at its prompt answered `resetting ...`, and SPL started again 0.7 s later.
  - That U-Boot has `CONFIG_SYSRESET_WATCHDOG` and `CONFIG_WDT_SUNXI`, not `CONFIG_SYSRESET_PSCI`, so the reset went through 0x1c20ca0.
  - The board then booted MIND to `vfs_server` 11 s after the reset.
  - The maintainer saw the LEDs go on, off, on, then the red blink.
- **So the H5 can restart;** what does not bring it back is MIND's PSCI `SYSTEM_RESET`. Our U-Boot has no `CONFIG_CMD_SMC`, so whether TF-A's reset fails without MIND too is not shown.
- **Asked of the kernel session,** with this run: arm the A31 watchdog before the PSCI call. Its 0.5 s comes before TF-A's 1 s wait.
- **A frozen heartbeat,** red lit steadily, was seen once after the adapters were swapped. It is not explained: it may have been U-Boot after a half power-off.

**The reboot on command works with 100004-PRT-0020** (the card written from `fast-test` 79e8ff7ac, `--link-dev`, the same afternoon).
- **The sequence:** `mindlink reboot` at 15:09:50 UTC. The console then showed:
  - `WATCHDOG: A RESET IN 0.5 S UNLESS THE FIRMWARE'S COMES FIRST`;
  - `REBOOT VIA PSCI SYSTEM_RESET`;
  - SPL, U-Boot's preboot with both LEDs, the kernel's watchdog line;
  - `init`, `sunxi_mmc` and `vfs_server`.
- **After it,** the link answered with `UPTIME MS=69440`.
- **The LEDs (PRT-0019), the maintainer's words:** green (PL10) lit, red (PA17) blinking.

The criteria are met on that `fast-test` build: four CPUs, the shell and `link`, and a reboot on command. The board's revision is read (Rev1.0, above). Left: a card built of `main` once PRT-0020 and 100004-KRN-0299 are there.

## Related

[100004-MOB-0003](../issues-done/100004-MOB-0003-the-first-boot-on-the-h618.done), [100000-PRT-0010](100000-PRT-0010-a-16550-uart-in-memory.md), [100000-KRN-0222](100000-KRN-0222-the-kernels-console-as-a-byte-channel.md), [100000](100000-a-phone-the-pinephone-first.md) (stage 1), [100004-PRT-0014](100004-PRT-0014-a-kernel-entered-at-el2-goes-on-at-el1.md) (the kernel leaving EL2, in `main`; no longer a block).
