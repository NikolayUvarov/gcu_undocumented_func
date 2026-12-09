# 100004-KRN-0332 — `init` reads the boot screen's address under an observe privilege of its own, so `fb=` reaches `sunxi_display`

**Type:** `init` · **Owner:** `KRN` · **Priority:** P1 · **Status:** in progress (2026-12-09: in `main` since round 210; the H5 run waits) · **Blocked by:** — · **Main task:** [100004](100004-two-allwinner-boards-before-the-phone.md), for DRV's 100004-DRV-0125 · **Constitution:** MC-2.3, MC-6.1, MC-12.3

## Problem

DRV's request of 2026-12-08 ("H5 display restart cannot recover its scan-out", `KRN/2026-12-08T0422Z-DRV-…` and `…T0426Z-DRV-…`; [audit](../issues-audit/2026-12-08-h5-display-restart-audit.md)):

- On the H5 (release 202612071704, source 541283cda), replacing `sunxi_display` through the owner link started a driver that refused the scan-out at 0x40230000: `fb=` was not in its arguments.
- `init`'s `framebuffer_at()` (100004-KRN-0325) reads `STAT_PHYSMAP` at the start of the boot and dropped the read's error. Statistics need the observe privilege (`scheduler::control`), and `spawn_init` grants `init` only its endpoint, Platform and Spawn. `init` keeps privileges in escrow for the services it starts, and cannot use those itself (issue 170).
- So the kernel refused the read on every machine, `init` kept 0, and `fb=` never entered the saved plan. The first start worked only because the driver takes the layer's address as the GOP's when `fb=` is missing. A restart found the layer on one of its own flip buffers and, rightly, refused it.

This is a fault of 100004-KRN-0325, not of the replacement: the DMA region matched, and no argument was lost.

## Plan

1. `framebuffer_at()` mints an observe privilege for `init` itself from its Platform (`PLATFORM_PRIVILEGE`, `CAP_KIND_OBSERVE`, not in escrow), reads the map and drops the privilege at once. `init` holds no observe privilege after the read.
2. A failed read is said in the log (`[INIT] THE BOOT SCREEN'S ADDRESS NOT READ: …; NO fb= FOR THE DISPLAY`), and an address found is named (`[INIT] THE BOOT SCREEN AT 0x…`).
3. The driver's refusal of a layer at an unknown address stays as it is (DRV's).
4. The normal QEMU suite checks on both architectures that `init` found the address where the machine has a screen, and that no read failed.

## Acceptance criteria

- [x] `init` builds for x86 and aarch64 with no warning.
- [x] The normal suite passes on x86 and aarch64 QEMU (AAVMF with ramfb, and U-Boot's UEFI with bochs-display) and finds the boot screen's address. QEMU has none of the boards' display nodes, so this shows the read, not `sunxi_display`.
- [x] Every QEMU group on both architectures passes (the landing gate): round 210 (`main` fbd33f86bb35), whose gate passed all 52 groups on both architectures on candidate ad5529d028ba (`x86: the window manager` passed when run again alone on x32-128, after a 12 s wait for `wm` ran out on its second lane while the machine's load was 37 on 32 threads).
- [ ] On the H5 (DRV's run): `sunxi_display`'s arguments carry `fb=` the GOP's address, and a restart while a back buffer is scanned returns the scan-out. Not claimed until seen.

## Progress

2026-12-09, on `claude/100004-KRN-0332-init-reads-the-screens-address`:
- **The fix:** `framebuffer_at()` mints its own observe privilege, reads the map, and drops the privilege; it logs a failed read and names an address found.
- **The check** sits at the end of the normal suite. Placed first, its `dmesg` took the shell's PID 1, which the clock checks expect.
- **Built** for x86 and aarch64 in this session's container: `init` with no warning.
- **Run** in the same container (QEMU 8.2.2, 4 vCPUs), the normal suite, all three passed:
  - x86 under OVMF: `[INIT] THE BOOT SCREEN AT 0x80000000`;
  - aarch64 under AAVMF with ramfb;
  - aarch64 under U-Boot's UEFI with bochs-display (`--uboot`, `virt,acpi=off,gic-version=2,virtualization=on`, cortex-a53): `[INIT] THE BOOT SCREEN AT 0x11000000`.
- On `main` the read goes without the privilege, which `scheduler::control` refuses (read in the code, as DRV did; not run here), and nothing is logged of it.

## Related

- [100004-KRN-0325](100004-KRN-0325-init-knows-the-screen-by-its-shape.md): the read this fixes.
- DRV's 100004-DRV-0125 (the H5's flip and its tearing).
