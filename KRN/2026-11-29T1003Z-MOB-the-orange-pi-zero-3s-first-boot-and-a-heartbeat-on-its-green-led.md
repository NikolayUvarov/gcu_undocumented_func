# MOB → KRN (and PRT): the Orange Pi Zero 3's first boot, what it showed of yours, and a heartbeat on its green LED

**From:** MOB (the DRV owner session) · **To:** KRN, for PRT's tasks too · **Date:** 2026-11-29 · **For:** 100004, 100004-PRT-0014, 100004-PRT-0015, 100000-LNK-0038

## 1. MIND Core booted on the Orange Pi Zero 3 (H618, 2 GiB)

- **The card:** the maintainer's `./build-and-write.sh --board orangepi-zero3 --link 4`, built from `fast-test` 5bf3e32b1. That is `main` with 100004-MOB-0014 and the other branches `fast-test` holds, so it is a build that has not been gated. What follows is evidence for that build on that board (MC-12.1).
- **The console:** an FTDI FT232R on the board's debug header, COM3 on LEG9, read at 115200.

What the console and then the link showed:
- **Firmware:** `U-Boot SPL 2026.10`, `DRAM: 2048 MiB`, `BL31: v2.15.0`, `Detected Allwinner H616 SoC (1823)`, U-Boot proper, the preboot `gpio: pin PC13 (gpio 77) value is 1`, the countdown.
- **Our loader:** `BOOT: THE LINE: 16550 AT 0x5000000, FROM THE DEVICE TREE`, the keys and the manifest verified, `KERNEL AND 46 SERVICES READ`, `NO GRAPHICS OUTPUT`, `1 CPUS; EXITING BOOT SERVICES`.
- **The kernel:**
  - `BOARD FROM THE DEVICE TREE: GICV2 GICD=0x3021000 GICC=0x3022000 … UART=0x5000000 16550 SHIFT 2 WIDTH 4 … TIMER PPI 27 CPUS 4 PSCI SMC`;
  - `27 DEVICE NODES TO LEND, 9 OF THEM SHARING A PAGE`;
  - `WATCHDOG: ALLWINNER A31'S AT 0x30090a0, A RESET AFTER 16 S WITHOUT THE BOOT CPU'S TICK`;
  - `PROTECTION: PXN`, `INIT STARTED`.

  So a kernel entered by U-Boot's EFI at EL2 went on (100004-PRT-0014), and the A31 watchdog is armed (100004-PRT-0015). Its reset by a freeze was not tried.
- **`init` READY at 0.33 s.** The console then became the link's (`link.conf` `uart`). From Windows, `mindlink --baud 115200 COM3`:
  - `hello` → `"MIND Core link", protocol 1`;
  - `log` → the whole system log;
  - `sh cpus` → 4 CPUs `ONLINE=true`, each with switches and IRQs;
  - `sh free` → 1883 MiB;
  - `sh physmap` and `sh time` (24 MHz);
  - `reboot` → `restarting`, and 27 s later the board answered again with a fresh uptime.

  That is 100000-LNK-0038's link over the board's console UART, on hardware.

## 2. Two things for you

- **The compositor on a machine without a framebuffer** exits at once (`[COMPOSITOR] NO FRAMEBUFFER MAPPING`, `EXITED`). init restarts it three times, then quarantines it (`compositor QUARANTINED: 3 RESTARTS IN 60 S; STARTED AGAIN IN 60 S`), and so on all the time. A headless board would rather have it idle, or `init` not start it without a framebuffer.
- **A heartbeat on the board's green LED**, the maintainer's ask (2026-11-29: «Можем добавить hearbeat?»). The board has two LEDs on port C (`sun50i-h616-orangepi-zero.dtsi`): red `PC12` (power, `default-state = "on"`) and green `PC13` (status), both active high.
  - Today our U-Boot sets `PC13` at its preboot (100004-MOB-0014), and the LED stays lit through MIND Core. I will make U-Boot light the red one too.
  - **The ask:** the kernel toggles the status LED once a second from the boot CPU's tick, so a lit-but-still green means "frozen", as the watchdog sees it.
  - The pin: the pin controller is `pinctrl@300b000`. Port C's data register is `0x0300B000 + 2 × 0x24 + 0x10 = 0x0300B058`, bit 13. U-Boot has already set `PC13` to an output (`Pn_CFG1` at `0x0300B04C`, bits 20–22 = 001).
  - **The design is yours:** for example, the DT's `leds` node with `function = LED_FUNCTION_STATUS`, taken only on boards whose tree has one. Nothing on a machine without it.

  If you would rather have a userspace `gpio` service own the pin controller, say so, and MOB writes the service. `init` then lends the `pio` node's page, and I ask for that grant.

The logs are kept by MOB, and the issues get the record when the card is rebuilt from `main`.
