# 100004-KRN-0325 — `init` knows the boot screen by its shape and passes `fb=` as a physical address

**Type:** `init` · **Owner:** `KRN` · **Priority:** P1 · **Status:** in progress (2026-12-03: in `main` since round 202, 0a15309711ae; DRV's runs on the boards wait) · **Blocked by:** — · **Main task:** [100004](100004-two-allwinner-boards-before-the-phone.md), for DRV's 100004-DRV-0122 and 0125 · **Constitution:** MC-2.3, MC-12.3

## Problem

DRV found two faults in `init`'s grants to `sunxi_display` (`KRN/2026-12-02T2201Z-DRV-…` and `KRN/2026-12-02T2235Z-DRV-…`, read in the code and seen on the Zero 3):

- **`init` never sees a screen.** It decided by `self.fb.0`, its own `BootInfo.fb_ptr`. The kernel spawns `init` without `SPAWN_SCREEN`, so that pointer is null on every machine. As a result:
  - the Zero 3 got its own 8 MiB region and no `screen=`, so the monitor scanned the driver's region, not the compositor's frame (100004-KRN-0321's way A never ran);
  - the H5's `sunxi_display` would not start (`NO DEVICE`), and the compositor got no `SLOT_FLIP` region or flip quota (100004-KRN-0319, 0323).
- **`fb=` was a virtual address.** Where a task's `fb_ptr` is set, it is the task's own mapping (`paging::USER_SCREEN`). The H5's driver compares `fb=` with the layer's address, which is physical.

## Plan

1. Decide by the screen's shape. `BootInfo`'s `width`, `height` and `stride` are copied into every task's, `init`'s included, and are all 0 without a screen.
2. Take the framebuffer's physical address from the kernel's physical map (`STAT_PHYSMAP`'s `PHYS_FRAMEBUFFER` record). Pass `fb=` only when the map names one. Without `fb=`, the driver takes the layer's address at its first start as the GOP's.

## Acceptance criteria

- [x] `init` builds for x86 and aarch64 with no warning.
- [x] The QEMU suites on both architectures pass (round 202's gate, green on 0a15309711ae). Neither machine has the boards' display nodes, so this shows only that nothing else changed.
- [ ] On the Zero 3: `sunxi_display` says `, THE FIRST SCREEN` and the monitor shows the compositor's frame (DRV's run). Not claimed until seen.
- [ ] On the Zero Plus2 with a monitor: `sunxi_display` starts with `fb=` the GOP's physical address, and the compositor flips through `SLOT_FLIP` (DRV's run). Not claimed until seen.

## Progress

2026-12-03, on `claude/100004-KRN-0325-init-screen-by-shape`:
- **The screen by its shape:** `Init::screen()` is true when the frame's bytes, width and height are not 0. `flip_bytes()`, the Zero 3's `screen=` and region, and the H5's grant use it.
- **`fb=`:** `framebuffer_at()` reads `STAT_PHYSMAP` page by page for `PHYS_FRAMEBUFFER`. It gives 0 when the record has no pages, and `fb=` is then left out.
- **Docs:** `docs/profile/bootstrap.md`'s `sunxi_display` row.
- **Built:** `init` for both architectures, no warning.
- **Run here, x86 QEMU, `--suites normal,display`:** 11 checks passed, the screen mode and the colours on VGA std, virtio-vga and ramfb among them. QEMU has none of the boards' display nodes, so this shows only that nothing else changed.

## Progress — 2026-12-13: the Zero 3's criterion (MOB)

Met on exact main 1ce4c4de3 (release 202612071701: `REGION 8100 KIB AT 0x40050000, THE FIRST SCREEN`, the console seen on the monitor) and again on release **202612130657**, exact `main` **7ffb81e37** (built on LEG9 from `claude/100004-MOB-zero3-devices` at that commit), Effector operation `20261213065834.711858282_001120` (slot A confirmed, B fallback); boot log collected by Effector (33848 bytes, SHA-256 `27735e305a6a83fac55b97f1bdd9905d0f0f160c7d48ea19bc0ae994e2611204`); the maintainer's Orange Pi Zero 3, its card, U-Boot SPL/U-Boot 2026.10 and TF-A BL31 v2.15.0 by the console's banner. The Zero Plus2's criterion is the H5's lead session's run.

## Related

- 100004-KRN-0319, 0321, 0323: the grants this fixes.
- DRV's 100004-DRV-0122 (the Zero 3's HDMI) and 100004-DRV-0125 (the H5's flip).
