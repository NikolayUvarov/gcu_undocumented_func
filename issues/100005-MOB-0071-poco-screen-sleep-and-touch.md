# 100005-MOB-0071 — POCO C40 display sleep and a touch desktop

**Type:** phone integration · **Owner:** MOB · **Priority:** P1 · **Status:** in progress (2026-12-16) · **Blocked by:** [APP menu arrows](requests-APP.md#menu-arrows-on-the-screen-keyboard-mob-2026-12-16), [APP keyboard](requests-APP.md#a-keyboard-one-can-both-open-and-dismiss-by-touch-mob-2026-12-16), [KRN](requests-KRN.md) and [APP](100005-APP-0205-the-aquarium-sleeps-while-the-screen-is-off.md) integration review, phone run after presentation · **Roadmap:** H / 100005 · **Constitution:** MC-3.1, MC-12.1, MC-12.3, MC-12.4

## Problem

On signed POCO release 21, a short Power press outside the menu sends DCS brightness zero. Neither compositor nor wm learns of it. A visible aquarium can continue advancing in the dark. The maintainer also reports a camera cutout over the tiny top bar, uneven glyphs at 150% and unavailable 200%. An improvement request should be possible with a finger.

## Plan

1. Advertise the last successful brightness command to the compositor through a narrowly badged client. Keep polling the physical buttons. A failed write must never claim a transition.
2. Pause the aquarium simulation and rendering, including decisions and clock catch-up. Restore the same scene on wake. Refresh the reported state after restarts.
3. Give the compositor an explicit POCO inset profile which turns with its screen. Verify the board values with the owner. APP owns layout, the touch launcher and shortcuts.
4. Check the installed improve client and the path to a new request without sending an actual ticket.

## Acceptance criteria

- [ ] Navigate the top menu and launcher with four on-screen direction keys and Enter, without a physical keyboard. Check that the selected item stays visible, only one action fires and Hide retains the selection in both orientations. [APP menu arrows](requests-APP.md#menu-arrows-on-the-screen-keyboard-mob-2026-12-16).

- [ ] Touch only, no hardware keyboard. Open the keyboard explicitly, type into the focused field, hide it and reopen it without submitting, losing focus or changing the draft. Repeat in both orientations and in the improvement form. [APP request](requests-APP.md#a-keyboard-one-can-both-open-and-dismiss-by-touch-mob-2026-12-16), [100005-APP-0197](100005-APP-0197-wms-touch-mode.md) item 5.

- [ ] Hold the picture off for 60 seconds. No simulation steps, decisions or reef renders in that interval. A short press and a hold wake the same reef without skipped scene time. Test a failed DSI command and lost notifications.
- [ ] At 720×1650 and 1650×720 keep controls and their targets clear of the camera in all turns. Leave the wallpaper full bleed.
- [ ] Test the launcher's hierarchy, a long press to pin one item, and a new improvement request with touch against a test hub.
- [ ] Verify the signed slot on the handset after the presentation and record the build, timings, connectivity and fallback.

## Integration progress, 2026-12-16

Display 1.9 on the bench supplies the acknowledged panel state and rotating margins. The presentation phone remains on release 21. APP owns the touch layout, [long-press shortcuts](100005-APP-0203-desk-shortcuts-pinned-by-a-long-press.md), [scaling](100005-APP-0204-wms-scale-on-a-phone.md) and [persistent sleep control](100005-APP-0205-the-aquarium-sleeps-while-the-screen-is-off.md). The default here is to sleep.

The installed image includes improve. Its command line creates requests through a registered hub. The window lists and replies, with a touch form for a new request still pending. The local client, protocol and server checks used an isolated test hub. No request was filed with a live hub.

## Related

[100005-KRN-0385](100005-KRN-0385-the-compositor-turns-the-screen.md), [100005-APP-0197](100005-APP-0197-wms-touch-mode.md), [100005-APP-0198](100005-APP-0198-the-screens-safe-areas.md), [100003-APP-0202](100003-APP-0202-improve-on-a-phones-live-boot.md).

## Results for f50d5d933, 2026-12-16

- Branch codex/100005-KRN-0385-poco-presentation, merged into fast-test in 1c589c0e9 before running checks on the branch. The integration bench includes a temporary wm consumer. APP owns its production version. KRN and APP received the review request in dd200a9ce. The code awaits integration.
- The host suites passed 402 cases including wm, IDL fuzzing, the panel transform, PMIC, the accelerometer, touch and the aquarium. The radio library passed 33 and the Python JR510 suites passed 39. The IDL check and kernel line budget passed. The separate improve and hub tests passed 70 cases.
- Local AAVMF on four CPUs passed normal and the panel sleep fixture. The compositor denied a forged report from the unbadged client. During 60976 ms of simulated screen-off time, the same scene stayed at 70 steps, 38 renders and 222 decisions, with no dropped time. Checked the same seed and digest before the first redraw. The button and failed writes were covered separately by host tests.
- The signed test package for version 22 passed archive and panel-only slot checks. No test feature in the package. It remains local. No update was queued. Confirm on hardware after the presentation, including both wake gestures, the top inset and the corners. The phone remains on version 21.

## Version 23 prepared, 2026-12-16

APP's reflow f447f5812 is included in the phone bench at cadaefc7c. It reached fast-test via cdcc2edd7 before rerunning tests on the bench. This supersedes the local 22 package. The new signed test archive passed its integrity, release and panel-only checks. The phone remains on 21.

- 403 host cases (73 for wm), 33 radio library and 39 JR510 Python tests passed. AArch64 normal passed on four QEMU CPUs. The separate panel fixture held 71 steps, 38 renders and 225 decisions unchanged for 61006 ms.
- The standard AAVMF ramfb exposed 800 × 600 here. In two separate boots, a disposable loader provided a linear memory framebuffer of the size asked for in data/displays.txt. The ordinary compositor reported 720 × 1650 and 1650 × 720. In Settings, Screen, Scale, keyboard input selected 100%, 150%, 200%, 150% and 200%. The log reported 45 × 51 and 103 × 22 cells at 200%, respectively. The test loader is outside the archive. This is functional evidence for the grids, with physical touch, cutout fit and fractional glyph quality still open. APP notified in 3f2f17263.

## Touch keyboard integration bench

The owner requested manual show and hide after the presentation phone was disconnected. This private presentation profile overlays a KBD control on the desk, opening a keyboard for the active window or Run on an empty desk. Hide dismisses it, retaining the draft. It never submits text on a toggle. The keyboard can move to the opposite edge of the screen. It follows the visible text cursor and reserves the camera edge. Russian, English, digits and punctuation use ordinary window key events. Pinning the production implementation and automatic field activation remain with APP under 100005-APP-0197. No new input capability or global key injection.

## Version 24 prepared, 2026-12-16

Bench acc78b73b on codex/100005-MOB-0071-poco-keyboard reached fast-test in e01f4bcc0 before tests on the MOB branch. The signed presentation bundle passed the release, archive, and panel-only checks. It supersedes local 23. The phone remains on 21. No update has been queued.

- AArch64 normal passed on four QEMU CPUs. The 362 host cases included 73 wm cases and four POCO touch cases. The latter check all four panel orientations at 100%, 150% and 200%, draft and caret retention, mixed Russian and English input, and cancellation on drag, rotation or focus change. The radio library passed 33 cases and the JR510 Python suite passed 39.
- In six AArch64 QEMU boots the compositor reported 720 × 1650 or 1650 × 720, each at 100%, 150% and 200%. The same disposable memory framebuffer as for 23 and the wm touch-test switch enabled a virtual tablet exercise with the aquarium and desk = always. After starting wm, the tablet alone tapped KBD, f, Hide, KBD, m and Enter. Exactly one fm window opened. KBD, Tab and Hide switched the focused file manager from left to right exactly once, without a pointer click reaching it. Its own log was read after the interaction.
- The test loader and touch-test switch are absent from the signed package. Still pending are physical touch and cutout checks on release 24, general touch mode and automatic activation in text fields. This bench applies only to the POCO presentation desktop and does not add input before wm.

## POCO C40 slot A, 2026-12-16

The signed release 28 (7afb33948) uses normal wm settings with a first-run phone default. The screen showed the launcher and keyboard controls. After USB returned, the trial boot recorded A confirmed at sequence 65 with B27 retained. The current log establishes the activation of the new slot. It cannot exclude a separate reset in an earlier session. AArch64 normal ran on four QEMU CPUs. A separate AAVMF test returned to 27 on an unconfirmed trial and on a modified component. That rollback was in emulation. Physical taps to dismiss Run, touch access to the last aquarium rows and sleep with steering remain to be checked.

## Production touch keyboard, 2026-12-16

APP review d30453386 identified the risk of covering Run with the phone overlay. The phone now uses wm's keyboard (100005-APP-0197) and its placement of Run above the keys. The bench overlay requires touch-test with production touch mode off. Background uses APP's scrolling (100005-APP-0211). Configuration parsing is shared. The phone-specific defaults still apply only when no configuration was read. This follows release 28 and needs a new handset run.

## Direction keys, 2026-12-16

The signed 28 keyboard has Left and Right and ignores the two program
menus. On the integrated branch the phone overlay runs only in the
touch-test fixture with production touch disabled. Keep that separation.

- MOB commit `7dded2a3c` entered fast-test through `b2ba66d27`. The x86-64
  touch-test build succeeded. On the MOB branch five POCO host tests and
  88 wm host tests passed. The fixture draws four distinct keys, sends
  ordinary direction events with no text and accepts the top menu and
  launcher. The tests navigate into Files, change selection, return,
  hide and reopen the keyboard and launch a program with Enter. The
  glyphs and hit regions were checked at three scales and four turns.
- A separate host probe of wm's own keyboard at the same commit found
  no direction events in the Latin, Cyrillic, digit or sign layouts.
  The keyboard icon could not open the panel while retaining either
  menu. Both results reproduced with the POCO portrait and landscape
  grids at 100%, 150% and 200%. APP was notified in `eead216bf`.
- Keep the [production request](requests-APP.md#menu-arrows-on-the-screen-keyboard-mob-2026-12-16)
  and physical checks open. No phone update was performed for this run.
