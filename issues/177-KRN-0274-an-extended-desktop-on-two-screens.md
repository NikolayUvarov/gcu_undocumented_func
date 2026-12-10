# 177-KRN-0274 — The desk over all the screens: one desktop shown across every monitor, the compositor's part of 177's step 2

**Type:** `compositor`, IDL (`display.wit`), design with APP · **Owner:** `KRN` (the kernel session) · **Priority:** P1 · **Status:** in progress (2026-12-10: `display.wit` 1.7 in `main` since round 217; the mirror's return host-tested and the run on the Ryzen remain) · **Blocked by:** — · **Main task:** [177](177-display-output.md) (step 2), for [213](213-amd-ryzen-pc.md)'s three monitors · **Constitution:** MC-3.11, MC-6.1, MC-12.3, MC-12.4

## Problem

The maintainer asked for this twice.
- **2026-11-22:** the desktop extended over both monitors, the second placed relative to the first (`KRN/2026-11-22T0829Z-DRV-the-maintainer-saw-the-mirror-and-asks-for-stretch-fit-and-an-extended-desktop.md` on `internal-dev-messages`).
- **2026-11-27, of the three screens:** «и по поводу "зеркало". Это только один и самый простой случай, а нужно разделение рабочего стола на все устройства..». That is, the mirror is only the first and simplest case; the desktop is to be divided over all the screens (`ALL/2026-11-27T1033Z-DRV-the-maintainers-word-the-desktop-spread-over-all-screens-not-only-a-mirror.md`).

**What there is today:**
- Since round 180 ([213-KRN-0285](213-KRN-0285-three-screens-a-client-of-the-compositor-per-driver-screen.md), `display.wit` 1.5), up to two screens offered by drivers, each mirroring the first.
- [213-KRN-0273](213-KRN-0273-the-second-screen-stretched.md)'s fit shapes the mirror.
- The compositor copies one screen per task, the one in front, of the boot screen's size (`COMPOSITOR_PULL`). Nothing can draw a picture larger than the first screen.
- The pointer and the windows are `wm`'s (APP). Its [177-APP-0094](177-APP-0094-wm-over-several-monitors.md) lays out several monitors and waits for this.

**The Ryzen's three screens:** DP-2 2560x1600 (over USB-C, the firmware's, the first), HDMI-A-1 3440x1440 and HDMI-A-2 1366x768.

**This plan replaces the one of 2026-11-22.** That one had `display.wit` 1.5 with `extend` and one side for a second screen. 1.5 went to the three screens (0285), so the desk is 1.6. A side for one screen does not place three.

## Plan (to agree with APP before code)

1. **One desk.** The screens side by side, each at its own size, at a place `wm` sets.
   - Without one, they stand in the order offered, left to right, tops aligned.
   - The layout is kept in `data/displays.txt`, as 177's step 2 plans.
2. **`display.wit` 1.7**, a new version (1.6 went to the flip, 100004-KRN-0323):
   - `screens`: each screen's name, size and place on the desk. The first is the firmware's; the others are named by their driver.
   - `place`: a screen's place, set by a client with no badge, as `fit` is.
   - `name-screen`: a call a driver makes after its offer, naming the connector (`HDMI-A-1`, `HDMI-A-2`). `offer-screen` keeps its shape, so display need not land with the compositor.
   - `desk-surface`: the task in front lends the compositor a memory capability of the desk's size, row after row.
3. **The picture comes from the task in front, as now.**
   - While the task that lent the desk is in front, the compositor copies each screen's own part of it, 1:1, not scaled, between that task's frames.
   - When another task comes in front, or the surface is withdrawn, every driver screen mirrors the first again, as now.
   - So no program but the one in front draws on any screen.
   - **No ABI change.** Every task keeps its screen of the boot screen's size, and a program that knows nothing of the desk runs as it does. KRN's message of 2026-11-27 (`ALL/…T1320Z-KRN-re-the-desktop-over-all-screens-…`) planned a kernel screen as large as the desk for the task in front instead. The lent surface does the same without touching the kernel, and leaves every other program as it is.
4. **The marks** (capture, camera, remote) are drawn by the compositor on every screen. So no program can hide them on any.
5. **`wm`'s part (APP, 177-APP-0094):**
   - the desk as one surface (or one per screen, if APP answers so);
   - the bars and the pointer's area over the whole desk, the pointer crossing each edge;
   - windows moved between screens, and a full-screen program on any of them.
6. **A monitor's own mode** (213-DRV-0095) changes a screen's size. `wm` reads `screens` again after each offer and lends the desk again at its new size.

## Acceptance criteria

- [x] `display.wit` 1.7 agreed with APP (one desk, 2026-12-02; `place` relative, 2026-12-03; `desk-drawn` and `desk-error` asked 2026-12-03, taken 2026-12-09, `KRN/2026-12-09T0503Z-APP-…`), versioned, the fuzzer with it.
- [ ] Host tests:
  - [x] each screen's part of the desk, for 1, 2 and 3 screens of different sizes and places (`tests/compositor_desk_host.rs`);
  - [x] the copy within each screen's bounds and the surface's;
  - the mirror back when the task in front changes or the surface goes.
- [x] **No screen's part of the desk is scaled** (DRV's ask, 2026-11-27): text drawn on the desk is copied 1:1 to each screen. A host test shows each screen's part copied pixel for pixel, and no scaled copy can pass for it. The mirror, while another task is in front, blends what it shrinks ([213-KRN-0290](../issues-done/213-KRN-0290-the-mirror-averages-what-it-shrinks.done)).
- [x] QEMU: every gate group passes with no driver screen (round 217's gate on 26aaf9a19210, 2026-12-10).
- [ ] **On the Ryzen with its three monitors** (MC-12.1): one desk across them; the pointer and a window cross each edge; the marks show on all three.

## Progress

**2026-12-03, on `claude/177-KRN-0274-one-desk`:**
- **`display.wit` 1.7.** The calls agreed with APP, and two more:
  - `screens`: each screen's name, size, place and the first marked; the desk's size; the `generation`.
  - `place NAME SIDE OTHER ALIGN`, relative, from a client with no badge; up to 8 names, kept until the compositor restarts.
  - `name-screen`, a driver's connector name for its own screen.
  - `desk-surface` (the lease, of one generation's size), **`desk-drawn`** and `desk-gone`.
  - **Why `desk-drawn`.** The plan copied the desk "between that task's frames", but a task's frames are the kernel's marks on its own screen (`COMPOSITOR_PULL`). `wm` draws into the lent desk, which the kernel does not watch. So `wm` says which rectangle it drew; the compositor copies it to every screen it covers before it answers, and no screen shows half a frame.
  - **`desk-error`**, an enum of its own. `display`'s driver (DRV's) matches every case of `error`, so new cases there would break its build.
- **The layout** (`compositor/src/desk.rs`):
  - the screens left to right in the order offered, tops aligned, unless placed;
  - a place against a screen not on the desk, in a loop, or overlapping one laid before it, falls back, so no two screens overlap.
- **The compositor:**
  - while the lender is in front, each screen shows its own part 1:1, the first through the shadow, as a frame;
  - the marks are drawn over each screen's part;
  - a change of layout makes the lease stale and the screens mirror again; so does another task in front, `desk-gone`, or the lender's end.
- **Tested:**
  - host tests `compositor_desk` (6), `idl_fuzz` (the new types listed), `display_screen` and `display_light`;
  - the compositor builds for x86 and aarch64, and so do `display`, `shell`, `record`, `effector_gw` and `wm`.
- **Not yet:**
  - the mirror's return is not host-tested;
  - no QEMU run;
  - no run on the Ryzen.

**2026-12-10:** APP took 1.7 and `desk-drawn` (2026-12-09) and asked for it in `main`, which `wm`'s desk (177-APP-0094) waits for.
- **`main` merged in** (d7f5e5903). The one conflict, in `compositor/src/main.rs` with 100004-KRN-0334's minute of copies, kept both sides.
- **Tested on that tree:**
  - host tests `compositor_desk` (6), `compositor_flip`, `compositor_mirror`, `compositor_second` and `idl_fuzz`;
  - on acc1 (x86, QEMU with no driver screen), the `boot`, `display`, `normal` and `wm` suites: 62 checks passed;
  - here (aarch64), the build and `tests/aarch64_smoke.py`.

  The first x86 run here stopped in `boot`'s `bar_move_check`: the edu device's MSI storm was not seen within 120 s while this container ran builds beside it. The same check passed on acc1. The gate runs every group.
- **Still not done:** the mirror's return host-tested, and the run on the Ryzen.

**In `main` since round 217** (26aaf9a19210, 2026-12-10), with APP's 000-APP-0171 and 265-NET-0111. Its gate passed all 54 groups on acc1, acc2 and x32, QEMU with no driver screen; this machine's x86 `bar_move_check` stop did not recur there. `wm`'s desk (177-APP-0094, part 2) can take 1.7 from `main`.

## Related

- [177](177-display-output.md), [177-APP-0094](177-APP-0094-wm-over-several-monitors.md), [213](213-amd-ryzen-pc.md).
- [213-KRN-0285](213-KRN-0285-three-screens-a-client-of-the-compositor-per-driver-screen.md) (the mirror on three screens), [213-KRN-0273](213-KRN-0273-the-second-screen-stretched.md) (the fit), [213-KRN-0272](../issues-done/213-KRN-0272-a-second-screen-for-the-compositor.done) (the first mirror).
- [213-DRV-0113](../issues-done/213-DRV-0113-display-both-hdmi-sockets-lit-at-once.done) (both HDMI sockets lit), [213-DRV-0095](../issues-done/213-DRV-0095-display-the-second-outputs-mode-from-its-edid.done) (a monitor's own mode).
