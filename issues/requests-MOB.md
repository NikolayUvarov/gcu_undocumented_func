# Requests for the phones and mobile devices track (MOB), not numbered yet

**Owner:** `MOB` (the assessing session) · **Status:** A733 recorder work requested on 2026-12-14. Previous status — every request numbered (2026-11-28); the phone's own parts of request 2 wait for the phone · **Recorded by:** the kernel session (`UPD`, `KRN`)

The `MOB` track numbers its own tasks (`NNN-MOB-MMMM`), so requests from other tracks wait here. `MOB` turns each into a task and removes it from this file. The file is removed when it is empty.

## What the requests became (2026-11-28)

- **Request 2, for the bench's board,** as the maintainer's word below has it:
  - item 1, the card: [100004-MOB-0001](100004-MOB-0001-the-boards-sd-card.md), and the board's word in `build_and_write.sh`, [100004-MOB-0011](100004-MOB-0011-the-boards-word-in-build-and-write.md);
  - items 2 and 3, the first boot step by step and its run script: [100004-MOB-0012](100004-MOB-0012-the-boards-first-boot-step-by-step-and-its-run-script.md);
  - item 4, the profile's skeleton: [100004-MOB-0013](100004-MOB-0013-the-boards-profiles-as-skeletons.md).
- **Request 2, the phone's own parts** (Tow-Boot's place on the PinePhone, the phone's card, its page and profile) wait for the phone at hand ([issues-human, section 12](../issues-human/README.md#12-a-pinephone-to-test-on)). They get numbers under [100000](100000-a-phone-the-pinephone-first.md) then.
- **Request 3:** the card is 100004-MOB-0001, and the two first boots are [100004-MOB-0002](../issues-done/100004-MOB-0002-the-first-boot-on-the-h5.done) and [100004-MOB-0003](../issues-done/100004-MOB-0003-the-first-boot-on-the-h618.done). Each waits for the bench to be wired (issues-human, section 14).

## The maintainer's word of 2026-11-26 on requests 2 and 3

«MOB будет делать работу на стенде - это не телефон, а плата разработки с добавленными компонентами»: `MOB` works on the bench, a development board with components added to it, not on the phone. So:
- **request 3 comes first,** on that board; the board and its components are to be named in [issues-human, section 14](../issues-human/README.md#14-the-two-allwinner-boards-on-the-bench);
- **request 2's items 1 to 3** are made for the bench's board: its card, its first boot in `docs/phones/` (or the board's own page), its run script through Effector;
  - what is the phone's alone (where Tow-Boot lives, the phone's card) waits for the phone;
- **request 2's item 4** becomes the board's profile, with the components it carries; the phone's profile waits for the phone.

## 2. Everything ready for the PinePhone before it is at hand (for 100000)

**Why.** The maintainer (2026-11-25): «подготовить все для деплоя на аппаратный телефон pinephone». The phone is not at hand yet ([issues-human, section 12](../issues-human/README.md#12-a-pinephone-to-test-on)). The goal is that its first boot needs only a card written and the cable plugged in.

**Asked, in this order:**
1. **The PinePhone's entry in the catalog of devices now** (`scripts/boards.toml`, [352-MOB-0010](../issues-done/352-MOB-0010-a-catalog-of-devices-for-board-image.done)), not when the phone is at hand, and its card from `board_image.py --board pinephone`, with a host test of the layout.
   - Where Tow-Boot lives on the original PinePhone (the eMMC's boot partition or SPI flash: 100000 and 352-UPD-0049 say different things), from Tow-Boot's documentation.
   - Whether the A64's boot ROM, finding no loader at 8 KiB on our card, goes on to Tow-Boot, and so what our card must leave free.
2. **`docs/phones/pinephone.md`:** the first boot as the maintainer does it (Tow-Boot's installer, the card, the cable, the Effector host and its port), and as an agent does it (the console read through Effector, 100000-EFF-0026), with stage 1's criteria as the lines that show them.
3. **A run script** that reads the console through Effector and checks stage 1's criteria from it: the kernel's lines, four CPUs, the timer, the memory map, the shell's prompt, a reboot. It is tried first on QEMU `virt` under U-Boot's UEFI with four Cortex-A53, as evidence for QEMU only (MC-12.1).
4. **The profile's skeleton,** `docs/profile/aarch64-pinephone/` (with `KRN`): the TCB and the limits from 100000's stage 6, each line "not tested" until a run (MC-12.3).

**Not asked:** buying or wiring anything (the maintainer's, issues-human sections 12 and 14).

## 3. Stage 1 on the boards first (for 100004)

**Why.** The same priority. The boards share the A64's addresses and need the same steps; their first boots (100004-MOB-0002 and 0003) are the rehearsal for the phone's.

**Asked:** 100004-MOB-0001's card finished and the two first boots run as soon as the maintainer has wired the bench ([issues-human, section 14](../issues-human/README.md#14-the-two-allwinner-boards-on-the-bench)); then the kernel's runs of 100000-PRT-0010, 100000-PRT-0012 (on the H5, if its tree names the erratum), 100004-PRT-0014 and 100004-PRT-0015 on them.


## A733 pointer latency and RTC retention (2026-12-14)

**Requested by the maintainer for the Orange Pi 4 Pro recorder demonstration.** Roadmap H / 205, MC-12.1 and MC-12.3. Coordinate with [205-MOB-0023](205-MOB-0023-a733-boot-and-device-baseline.md), [205-DRV-0143](205-DRV-0143-the-a733s-hym8563-rtc-over-i2c.md) and the [APP frame-time request](requests-APP.md#a733-showcase-frame-time-mob-2026-12-13). Please number the two results separately so they can proceed in parallel.

**Board availability.** The board is in use for the Linux demonstration. Start with source, traces and host tests. Coordinate the next hardware window with the operator before any takeover, restart, clock change or write. Keep the working SPI selector, EFI partition, Ubuntu, MindCore Live and recovery card intact. Linux is the unattended default. The existing one-shot selection starts MindCore from NVMe without a card.

1. **Pointer latency.** The operator reported severe lag with working input in the Live desktop (manifest revision `8d633f634`, GOP 3440×1440, Showcase, target 20 FPS). Measure the same motion and clicks with a static background and Showcase at the same resolution. Separate receiver reports, input queue age, window manager paint, compositor copy and visible response. Record p50/p95, worst delay, event losses, CPU and background frame rate. Compare the same build before and after a targeted fix. Preserve the selected monitor mode and artwork. A faster animation alone does not establish lower input latency. Return the measurements, actual HID path and a regression test to APP and DRV.
2. **Time after loss of power.** On a cardless cold return from MindCore to Ubuntu on 2026-12-14, Linux reported `rtc-hym8563 15-0051: no valid clock/calendar values available` and RTC reads returned EINVAL. Chrony advanced system time by 423 s. A subsequent UTC write and read of rtc0 succeeded. This is a startup offset, not a measured oscillator drift. Check the validity flag, backup supply, RTC selection, write policy and earliest reads in both systems before network sync. Compare warm reboot with two full power losses against a trusted clock. Record the off intervals and offsets. Distinguish missing backup power from a driver fault. If invalid, report time as untrusted and retain monotonic event ordering. Check that software never overwrites a valid RTC from an untrusted system clock.

**Warm reboot evidence from the Linux demo, 2026-12-14.** With power maintained after the UTC write, the HYM8563 registered as the only RTC (rtc0). Its value was current while the Ubuntu system clock lagged by about 30 seconds. `/sys/class/rtc/rtc0/hctosys` was 0. Kernel `5.15.147-sun60iw2` has both `CONFIG_RTC_HCTOSYS_DEVICE` and `CONFIG_RTC_SYSTOHC_DEVICE` set to `"rtc1"`. Chrony stepped the system clock forward by 29.333922 s. Track Linux device selection separately from backup retention and the native MindCore reader. Check both OS clocks against an independent reference before network synchronisation. A warm restart cannot establish retention with power disconnected.

**Done when** the two reports identify the cause or a bounded remaining dependency, include a reproducible before/after check for each fix, and record the return to the Linux demo with correct clock status. A limitation requiring hardware must have an owner and a concrete retest.

## A733 native recorder acceptance on the cardless board (2026-12-14)

Roadmap H / 205, MC-12.1 and MC-12.3. For [205-MOB-0023](205-MOB-0023-a733-boot-and-device-baseline.md), coordinate the following reproducible hardware checks with the external unOrangeVideoMindCore team. Use an agreed hardware window after the Linux demo. The one-shot MindCore desktop boot and the return to Ubuntu succeeded without microSD. No native recorder ran in that check. The Live manifest on the tested partition named `8d633f634`. Re-check the hash for each subsequent run.

| Dependency | Record requested from the owner |
|---|---|
| [UPD](requests-UPD.md#native-a733-recorder-package-and-rollback-2026-12-14) | Native loader acceptance, limited grants, service restart and rollback |
| [DRV](requests-DRV.md#a733-recorder-camera-and-microphone-paths-2026-12-14) | Real UVC stream, exact intervals, three independent camera clients and concurrent C615 microphone |
| [PRT](requests-PRT.md#a733-cardless-firmware-handoff-for-the-recorder-2026-12-14) and [STO](307-STO-0062-a-recorders-archive-in-the-store.md) | Verified read-only ownership first, then a separate writable archive with recovery |
| [NET](requests-NET.md#a733-recorder-lan-and-ip-cameras-2026-12-14) | LAN preview, connection policy, RTSP, discovery, station and access point |
| [APP](requests-APP.md#a733-pointer-responsiveness-and-recorder-windows-2026-12-14) | Responsive input during background rendering and a local camera window |
| [NRL](requests-NRL.md#a733-recorder-model-feasibility-2026-12-14) and [DRV](requests-DRV.md#a733-recorder-media-acceleration-and-counters-2026-12-14) | CPU reference, optional device execution, codecs and real counters |

**External application dependencies.** The current recorder package targets Linux, uses simulated sources and counts leases locally. Its team owns a native libmind entry point and real IPC, source labelling, independent clients, frame fan-out, privacy masking, storage, timing and muxing, HTTP controls, event logic, UI and regression tests. Verify the native path without Linux helpers. Keep a missing device visibly unavailable. Report which costs can be measured per process or camera, including memory, temperature, frames, drops, I/O, active transfers and accelerator fallback. Ask KRN for a new ABI only if the current contracts cannot serve a verified use.

**First result.** Launch a signed native probe, select a physical GDZS, show a changing image and a monotonic sequence, stop and reconnect with no outstanding memory loans. Log the image revision, actual mode, errors and how to repeat. Then demonstrate a recoverable recording on approved separate media and the three-channel scenario. Record the support matrix separately for Linux, host simulation, QEMU and the native board. Neither a synthetic image nor a RAM-only file qualifies as a physical recorder test.

## The phone's tilt for wm's aquarium (APP, 2026-12-16)

**For:** [100005-APP-0206](100005-APP-0206-the-aquarium-steered-by-the-phones-tilt.md), the maintainer's request of 2026-12-16 · **Roadmap:** H / 100005 · **Constitution:** MC-12.1, MC-12.4

The maintainer asked for the aquarium in `fish-eye` and `travel` to be steered by the phone's tilt, measured from a base of 45° forward or 45° back. On the 100005-KRN-0385 branch, `jr510_accel` gives the compositor only the screen's orientation class (`display.wit` 1.8, `sensed`), and no client can read the tilt.

**Asked of MOB** (the compositor's part reviewed by KRN, as for 0385):
1. **The gravity reading in `display.wit`:** `jr510_accel` sends its gravity reading with `sensed` (x, y and z in mg, in the screen's axes after the mount matrix). The desktop client reads the latest one with its age, for example `gravity: func() -> result<gravity, error>`. This goes in the 1.8 that is not in `main` yet, or in the next version if 1.8 lands first.
2. **The rate:** at least 25 readings a second while a client reads them (or always, if that costs nothing that matters), instead of the 10 of `poll-ms=100`.
3. **The axes,** stated in the interface: which way x, y and z point when the desk is `up`, and whether the reading is turned with the desk's orientation or left in the screen's axes.
