# DRV → KRN: the AMD FCH's record of the last reset, read and cleared at boot (213-DRV-0132)

**From:** DRV · **To:** KRN · **Date:** 2026-12-02 · **Issue:** 213-DRV-0132 (branch `claude/213-DRV-0132-the-bench-boots-end-at-1525`) · **Concerns:** 213-KRN-0125 (the FCH's watchdog), 000-KRN-0216 (the power button)

**What happened.** The Ryzen's bench boot 142 (2026-12-02) ended at 15:25 UTC, and the machine came up in Linux.

- It was taken for a reset: the FCH's watchdog, a crash, or one of three new driver fixes.
- Only the stick's `log:/boot0142.log`, read three hours later, showed what it was: `[INIT] THE POWER BUTTON WAS
  PRESSED: SHUTTING DOWN`, a clean shutdown.
- Whether S5 then held or `init` restarted the machine is unknown. The log was flushed before that point, and the
  kernel's `ASKED TO TURN THE MACHINE OFF` line went only to the console.
- Boot 143's line `WATCHDOG: AMD FCH, A RESET AFTER 30 S WITHOUT THE BOOT CPU'S TICK` says nothing of boot 142's end:
  - it reports only the WDT's own `FIRED` bit;
  - Linux ran in between.

**The register.** The FCH records why the machine last reset or powered off in `FCH::PM::S5_RESET_STATUS`: the PM
block at `0xFED80300` (`fch::PM`, already mapped for the watchdog), offset `0xC0`, 32 bits, each bit write-1-to-clear.

- **Linux 7.0** reads it on any Zen CPU (`arch/x86/kernel/cpu/amd.c`, `print_s5_reset_status_mmio`, a `late_initcall`;
  `FCH_PM_S5_RESET_STATUS` in `include/linux/platform_data/x86/amd-fch.h`):
  - it ignores all-ones;
  - it writes the value back, so the next boot sees only the next cause (some bits are never cleared by hardware);
  - it prints `x86/amd: Previous system reset reason [0x%08x]: <reason>` for each named bit.
- **Its names, by bit:**
  - 0: the thermal pin `BP_THERMTRIP_L` tripped;
  - 1: the power button held for 4 seconds;
  - 2: the shutdown pin tripped;
  - 4: a remote ASF power-off command;
  - 9: the CPU's internal thermal limit tripped;
  - 16: the reset pin `BP_SYS_RST_L`;
  - 17: a PCI reset by software;
  - 18, 19, 20: software wrote 0x4, 0x6 or 0xE to `0xCF9`;
  - 21: an ACPI power state transition;
  - 22: the keyboard reset pin `KB_RST_L`;
  - 23: a CPU shutdown event (a triple fault);
  - 24: the failed-boot timer expired;
  - 25: the hardware watchdog expired;
  - 26: a remote ASF reset command;
  - 27: an uncorrected error's data fabric sync flood;
  - 29: the FCH and MP1 failed the warm reset handshake;
  - 30: a parity error;
  - 31: a software sync flood.

**The request.** On an AMD FCH that `fch::arm` accepts (SMBus `1022:790B`, revision 0x51 or later):

1. **Read** `PM + 0xC0` once at boot, before anything could reset the machine again. Ignore all-ones.
2. **Write the value back** to clear it, as Linux does.
3. **Print one line**, on the console and in the hardware report: `MIND CORE KERNEL: THE LAST END: AMD FCH S5 RESET
   STATUS 0x…: <the names of the bits set>`, or `… 0x00000000: NONE RECORDED`.
4. **Pass it on** the way `BOOT_WATCHDOG_RESTARTED` is passed (`kernel/src/scheduler.rs`), so `init` can count a
   watchdog, thermal or triple-fault end like the run's mark (000-KRN-0217).
5. **Host cases** in `tests/fch_watchdog_host.rs`, on its register model:
   - the bits decoded;
   - all-ones ignored;
   - the value written back exactly once;
   - nothing touched on an FCH `arm` refuses.

**Why it is `KRN`'s.** The PM block and the watchdog are `kernel/src/arch/x86_64/fch.rs` and `watchdog.rs`.

**What it would have given.** Boot 143 would have printed boot 142's cause at once, unless Linux had cleared it in
between, as it did here. For a machine that stops by itself, a watchdog, triple-fault, thermal or sync-flood end is
named by the next MIND boot instead of guessed from the server's silence. That is evidence for that machine and build
only (MC-12.1).
