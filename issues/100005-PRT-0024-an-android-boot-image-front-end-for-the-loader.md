# 100005-PRT-0024 — An Android boot image front end for the loader: Image entry with x0 FDT at EL1, BootInfo from the tree, memory only inside the payload

**Type:** `bootloader`, aarch64 · **Owner:** `PRT` (made by `MOB` on its nitrogen branch, PRT reviews) · **Priority:** P1 · **Status:** reviewed, awaiting the gate (2026-12-25) · **Blocked by:** landing gate · **Roadmap:** H / 100005 · **Constitution:** MC-12.1, MC-12.3, MC-12.4

**Asked by:** MOB, `PRT/2026-12-20T0043Z-MOB-nitrogen-el1-handoff.md` and its two follow-ups, and `requests-PRT.md` ("Mi Max 3 RAM handoff review"), for 100005-MOB-0083 · **Recorded:** 2026-12-20, by the kernel session, which keeps the porting track

## Problem

- The Xiaomi Mi Max 3 (nitrogen) boots an Android boot image. Its ABL enters an arm64 Image at EL1, with the MMU and caches off and x0 holding the FDT: the Linux arm64 boot protocol. Forty-nine RAM boots on 2026-12-19 and 12-20 fit that, as timing evidence only (`docs/boards/xiaomi-mi-max3.md`).
- MIND's loader (`bootloader/src/main.rs`) is a UEFI application. It takes a memory map, the program images and the screen from boot services, then exits them. No EFI provider is verified on this phone.
- What memory is free is not known. The tree's memory node is a placeholder. Nine fixed reservations are known, and five reservations have a size and no address.

## Decision (PRT, 2026-12-20)

**The first trial's path is a second front end of our own loader, not a third-party EFI provider.**
- U-Boot as an EFI provider would bring a board port, a binary and a memory map built from the same unknown placements into the boot path.
- A front end of ours stays inside what the probes have measured. It shares the `BootInfo` builder with the EFI path, so `BootInfo` keeps one layout and one version.

**What it does:**
1. It is entered as an arm64 Image: header, `text_offset`, `image_size`, with x0 the FDT. It runs at EL1 with the MMU and caches off, and touches nothing outside its own Image and the FDT.
2. **It carries its payload in its own Image:** the kernel ELF, the boot service images and an arena, all covered by `image_size`. ABL loads the whole of it, so every byte the trial uses is one ABL placed.
3. **Memory.** `BootInfo`'s map lists the payload's own ranges as loader data and the arena as conventional memory, and nothing else.
   - No range outside the Image is named at all, reserved or free.
   - The kernel's frame pool therefore takes only the arena.
   - The FDT's reservations are checked against the Image, and an overlap refuses the boot. They are never used to infer free memory.
4. **CPUs.** `cpu_count` 1, with only the boot CPU's affinity. Secondary CPUs are not started (100005-KRN-0420).
5. **No firmware services.** No runtime services, so no firmware variables (the safe start's mark is off), no EFI RTC and no GOP.
   - The boot display reservation is not used as a screen in the first trial.
   - This is stated in the board note and in `docs/profile`, as limits of this path.
6. **The kernel is entered** as the EFI path enters it, with the MMU off (100005-KRN-0420).
7. **Return.** Android stays the default boot. The trial is a `fastboot boot` of RAM only: nothing is flashed, and a PSCI `SYSTEM_RESET` returns to Android.

## Acceptance criteria

- [x] **QEMU `virt`** (aarch64, one CPU, GICv3, SMC or HVC): the front end, given an Image load and an FDT, reaches init with the frame pool equal to the arena. A tree reservation that overlaps the Image is refused with a line naming it.
- [x] **Host tests** of the `BootInfo` builder from an FDT:
  - the map holds only the payload;
  - one CPU;
  - a malformed or truncated tree is refused.
- [x] **On nitrogen,** with MOB's harness: the kernel's milestone and its timed PSCI return (100005-KRN-0420) are seen. Only for that phone and build, as timing evidence (MC-12.1).
- [x] `docs/profile` and the board note say what this path does not give: no firmware variables, no EFI RTC, no screen, one CPU, and memory only inside the payload.

## RAM trial progress, 2026-12-22 UTC

The two-descriptor builder and raw entry are implemented. Six android_info tests, 15 FDT tests and nine boot ABI tests passed. QEMU reached the RAM init and rejected an overlapping reservation. With the handset tree, GDB stopped at SYSTEM_RESET before SMC. The board and profile record limits. These checks were virtual.

See the [configuration, results and negative tests](../docs/boards/xiaomi-mi-max3.md#ram-only-loader-and-first-kernel-test-2026-12-22-utc) at 085f09c2a.

### Firmware ramdisk check, 2026-12-22 UTC

At 88a2c8349 the loader checks for overlap with the firmware initrd
before passing the arena to the kernel. The [updated package and tests](../docs/boards/xiaomi-mi-max3.md#initrd-bounds-on-the-ram-path-2026-12-22-utc)
supersede the earlier staged file. The review requested in 786caa524 arrived in c78c45b25.
The phone is still in Android.

### Simulated firmware bounds, 2026-12-22 UTC

All ten [QEMU cases](../docs/boards/xiaomi-mi-max3.md#simulated-firmware-ramdisk-placement-2026-12-22-utc)
and four host package tests passed on 21c2057b7. This changes only the
test harness and does not change the package under review.

## Related

[100005-MOB-0083](100005-MOB-0083-xiaomi-max-backup-boot.md), [100005-KRN-0420](100005-KRN-0420-a-kernel-entered-with-its-mmu-off-and-one-cpu.md), [100005-KRN-0421](100005-KRN-0421-gicv3-enabled-as-the-architecture-asks.md), [205-PRT-0022](205-PRT-0022-the-loaders-copied-kernel-made-visible-to-instruction-fetch.md).

## Review follow-up, 2026-12-23

PRT and KRN replied in c78c45b25. The Image entry invalidates the entire loaded range after relocation, using the minimum data line size from CTR_EL0. Both front ends now use an exhaustive BootInfo literal. The candidate must pass its own QEMU checks before any trial.

## Handset return, 2026-12-23 UTC

One authorized pre-IRQ RAM boot returned to Android automatically.
Seven samples put Android kernel start at 16.371 s median after the
send. Both reasons said `bootloader`. All 2,008 mounted public card
files matched. The reset site is unconfirmed. Interrupts and the RAM
task were outside this trial. See [evidence and limits](../docs/boards/xiaomi-mi-max3.md#physical-return-from-the-pre-irq-package-2026-12-23-utc).

### Timer preflight (2026-12-23 UTC)

PRT and KRN accepted the first return in c24efa98e and agreed to one
RAM-only timer trial. The [packaged checks](../docs/boards/xiaomi-mi-max3.md#handset-package-checks-2026-12-23-utc)
at 4a4e40c56 covered both builds. Android remains the default.
The [single physical timer trial](../docs/boards/xiaomi-mi-max3.md#physical-timer-return-on-nitrogen-2026-12-23-utc)
returned to Android. The 22.394 s median fits the polling interval for
PPI 19. Vector delivery remains untested. All original card file hashes
matched. Two new empty Android-directory files failed strict inventory
equality. No flash or second timer attempt was made.

### PRT and KRN review, 2026-12-25 UTC

Handset timing accepted for the RAM loader (03331fe3f).
The [single RAM init return](../docs/boards/xiaomi-mi-max3.md#physical-ram-init-return-2026-12-25-utc)
fits the predeclared 39 s path on one CPU. The physical result is
indirect. The usual regression suites still need the landing gate.
