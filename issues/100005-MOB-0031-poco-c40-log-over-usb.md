# 100005-MOB-0031 — The POCO C40: MIND's log back to LEG9 over USB after a run

**Type:** tooling, porting · **Owner:** `MOB` (Claude session, the phone's platform lead) · **Priority:** P1 · **Status:** in progress (2026-12-13: the whole cycle shown on the phone; MIND's lines with the kernel's part from a bench build, which waits for KRN) · **Blocked by:** the kernel's part, asked of KRN (`KRN/2026-12-13T0745Z-MOB-poco-c40-the-kernels-lasting-log-for-100005-mob-0031.md`; proposal on `claude/100005-MOB-0031-krn-log-ring-proposal`) · **Roadmap:** H / [100005](100005-the-x-prime-a15-max-tablet-a-mobile-ui-test-stand.md) · **Constitution:** MC-12.1, MC-12.2, MC-12.3

## Problem

The POCO C40 has no serial line. A run of MIND on it ([100005-MOB-0029](100005-MOB-0029-poco-c40-test-cycle.md)) ends in the stock fastboot by itself, but its log is read only from photos of the screen. Each agent working on the phone (the platform, the SD host, the keys) needs the lines of its run as text on LEG9, with no hands.

## Plan

1. **A log a warm reset keeps.** The stock tree reserves `ramoops` at 0xE0000000, 4 MiB, which Android uses for its logs across a warm reset. A text ring with a header, MIND-LOG 1, goes there:
   - the header (64 bytes, little-endian): `MIND-LOG`, version 1, the header's size, the ring's size, the bytes ever written, that count XOR the magic (a torn or stale header fails it), the source (16 bytes), flags (1: closed before a restart);
   - the ring: byte i of all written is at `ring[i % size]`.
2. **U-Boot** (`mind_log`, `files/board/jlq/jr510/jr510.c`):
   - splits the range in the OS's tree: `/reserved-memory/mind-log@e0000000` (compatible `mind,log`, 3.75 MiB) for MIND's kernel, and `uboot-log@e03c0000` (256 KiB) for itself, both no-map;
   - `mind_log keep`, before `bootefi`: clears MIND's header, so a run that writes nothing never shows an older run's lines, and writes its own block (its version, the volume's SHA-256, the reboot reason, its console as it stands);
   - `mind_log show` at every start, `mind_log stage` (both blocks as text into the fastboot buffer), `mind_log clear`.
3. **U-Boot's fastboot sends it:** `upload` added to U-Boot's fastboot (`mind.patch`), so `fastboot get_staged FILE` reads the bytes `mind_log stage` put in its buffer.
4. **The way back is unchanged.** MIND still ends in the stock fastboot (reason 3). From there a plain `fastboot reboot` starts U-Boot again, whose own fastboot (the volume's `gadget` word) gives the log; `mind_fastboot` then returns the phone to the stock fastboot. No change of the reboot reason is needed in MIND.
5. **`run-on-phone.sh --log`** does all that after the run and leaves `mind-log.txt` in the run's directory; `--fetch-log` fetches the last run's log alone.
6. **MIND's kernel** writes its own lines and every task's log into the `mind,log` range: KRN's part, asked of it.

## Acceptance criteria

- [x] U-Boot's own fastboot comes up on the phone and is attached to WSL with no hands, and `fastboot get_staged` reads what `mind_log stage` staged (U-Boot `0b50a12a…`, runs mob31-log5 and mob31-krn1).
- [x] The ramoops range keeps U-Boot's block across a MIND run and two warm resets (MIND's restart, the stock fastboot's `reboot`) (mob31-log5's `previous-log.txt`).
- [x] A run whose MIND lines (`[INIT] READY`, `[SUNXI_MMC]` …) arrive in a file on LEG9 with no hands: mob31-krn1, a bench build of `main` 7ffb81e37 with the kernel's part proposed to KRN. With `main`'s kernel alone the file holds U-Boot's block only.
- [x] KRN is asked for the kernel's part.
- [ ] The kernel's part in `main` (KRN), and a run of `main` itself that brings MIND's lines back.

## Related

- [100005-MOB-0029](100005-MOB-0029-poco-c40-test-cycle.md): the cycle, `--gadget`, `--stage`.
- [100005-MOB-0027](../issues-done/100005-MOB-0027-poco-c40-first-light.done): U-Boot in `boot_a`.
- 174-KRN-0038: the kernel's 32 KiB ring of its own lines (`kernel/src/klog.rs`).

## Progress (2026-12-13)

**Why two runs did not come back by themselves** (k361-keys3 on 2026-12-12 17:41 UTC, sd146-run on 2026-12-13 05:33 UTC): their custom `autorun.msh` declared `requires: log` only, and msh refuses `reboot` without `lifecycle` (`shell/src/msh.rs`, `needs`). MIND kept running. Every run with `ramvol.py`'s own autorun (`requires: lifecycle log`) came back, the 0361 builds among them (k361-keys and k361-keys2, in 342 s). `ramvol.py` now refuses such an autorun.

**On the phone, U-Boot's own fastboot enumerates** (run mob31-log1, U-Boot `0f1f90ea…`, `main` 900456ad0's MIND): Windows listed `18d1:4ee0 USB download gadget` on the phone's port, "Not shared", so the script could not attach it to WSL. MIND ran and the phone came back in 184 s, twice.

**U-Boot's own fastboot, made to work over usbipd** (runs mob31-log2 to log4, mob31-diag1, the camera on the phone's screen):
- With the stock fastboot's IDs (`31ef:4ee0`) and the phone's serial number (`androidboot.serialno` from the bootargs, `431396a4`), Windows sees the instance it already shares, and the script attaches it with no administrator. The serial was read on the screen: `MIND: serial 431396a4, from the bootargs`.
- Attached, it enumerated at high speed, but every command failed at once: `Write to device failed`. Its descriptors had the bulk OUT on endpoint 2; the stock fastboot's on endpoint 8 (`/sys/bus/usb/devices/1-1/descriptors`). The JR510's DWC2 has 7 IN endpoints of 14 (GHWCFG4 `de10ba20`, GHWCFG2 `228ff872`), so endpoint 2 has no OUT direction. `mind.patch` gives U-Boot's DWC2 gadget its bulk OUT on endpoint 8 on this target, and finds an endpoint by its number, not by its place in the driver's table.
- `--log`'s window is 60 s: attaching takes 10 to 20 s.
- The phone's busid changes when LEG9 restarts (10-2, then 14-2): the script finds the phone by its IDs unless `MIND_POCO_BUSID` names one.

**The whole cycle, with no hands** (U-Boot `0b50a12a…`, built with Ubuntu 24.04's gcc-aarch64-linux-gnu 13.3.0, the SHA-256 recorded in build.sh):
- **mob31-log5** (MIND of `main` 7ffb81e37, 2 min): in U-Boot's first window `previous-log.txt` came back, U-Boot's block of the boot before (3120 bytes, its console up to `starting /EFI/BOOT/BOOTAA64.EFI`), kept across that MIND run, its restart, the stock fastboot and a `fastboot reboot`. The run came back in 174 s; the fetch (restart into U-Boot, `mind_log stage`, `get_staged`, `mind_fastboot`) took 56 s, and the phone was in the stock fastboot again. `mind-log.txt` held U-Boot's block only: `main`'s kernel writes none.
- **mob31-krn1** (a bench build: `main` 7ffb81e37 and the kernel's part proposed to KRN, `--sd`, 2 min): back in 174 s, the log fetched in 57 s, `mind-log.txt` 11396 bytes, 189 lines, two blocks: U-Boot's (824 bytes) and the kernel's (10446 bytes, closed). Among them `[INIT] JR510 NODES: SD HOST 3, DWC2 2, SPMI 1; 0 REFUSED`, `[SUNXI_MMC] SDHC CARD "APPSD" … 30720000 SECTORS`, `[SPMI_PMIC] … SERVING pmic.wit 1.0 BY BADGE`, `[INIT] READY`, `[SHELL] AUTORUN /autorun.msh`, `shell (PID 29) ASKED TO RESTART THE MACHINE`, `REBOOT VIA PSCI SYSTEM_RESET`.

Evidence for these builds on this phone only (MC-12.1). A test of a cycle is not a proof that the RAM always survives a warm reset (MC-12.2): the stock bootloader is not ours, and a cold start loses the range.

**What is left:** the kernel's part (KRN). A `fastboot oem console` read in the first window drains U-Boot's console record, so U-Boot's block then starts after it; the first window's `uboot-console.txt` holds that part.
