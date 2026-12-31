# POCO C40 fixed-image program menu and touch keyboard

## Scope

100005-MOB-0101. Shared UI under review at a4d5b72695, single-device
SD56 image at bef03451a4. The paired branch has its own loader profile
and release readback checks. Do not merge that branch into main or copy
a paired bundle to a different handset.

## First open

SD56 incrementally probes files while the desktop is idle. An open
launcher can defer that work and leave the placeholder visible.
In this fixed image, `tools/jr510_uboot/wm_catalogue.py VOLUME` reads the
ELF headers when preparing the volume. Pass its stdout as
`MIND_WM_CATALOGUE` when compiling wm. Regenerate it on the final
volume and require equality. The same 77 candidate names were obtained
before and after replacing wm. They include programs that the launcher
filters. This number is not the number of menu buttons.

In `wm/src/main.rs`, the valid hint path constructs the categories before
drawing starts. The launcher's filters and the loader's checks still apply.
Mutable images can omit the variable and keep discovery. A running
desktop alone does not measure the first tap on hardware.

## Checks on LEG9

- AArch64 builds of both branches succeeded separately. The host
  `tests/wm_host.rs` suites passed 98 tests at a4d5b72695 and 104
  at bef03451a4. The suites cover cancelling a press, a change of
  orientation, arrows, Esc, Tab, holds, reopening and hiding.
- 28 host tests of the Effector client on the review branch passed.
  The paired branch passed 27 updater and 11 touch-slot tests.
- A local host framebuffer exercise passed 24 layouts. It opened the
  launcher with the 77 candidates, checked Shell and Backgrounds, and
  rendered Latin, Cyrillic, digits and signs with the SD56 `desk`,
  `keyboard` and `touch_keys` at 720×1650 and 1650×720, at 100%, 150%
  and 200%. It checked bounds and foreground pixels per key. These are
  rendered samples, not input or timings from the glass.
- `scripts/check_a53.py` checked the three changed ELF files. Of the
  163 manifest files, only init (build identity), updater (readback
  pair) and wm changed from A155. The final package contains the
  same radio binary. The signed test package stays private.

## Installed handset

[Trial and fallback](poco-c40-b156.md). On 2026-12-31 at 05:00 Tashkent
time the owner-authorized USB camera on LEG9 showed the desktop with
the bottom launcher and keyboard icons, the clock and the 90% gauge.
The private frame has SHA-256
`6e771f0168b4426b90e4c72ae618cc9dbba8d5272ccfc1a7225d8d3ca6d1f77d`.
Effector returned denied for a screen capture. Its policy was unchanged.
No on-glass typing or first-open latency is established by this photo.
