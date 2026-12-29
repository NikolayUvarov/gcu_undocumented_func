# 100005-MOB-0062 — POCO C40 local Power menu and desktop

**Type:** integration · **Owner:** MOB (Codex, one-off shell integration for APP review) · **Priority:** P1 · **Status:** in progress (2026-12-23, A124 local allow confirmed, APP reviewed) · **Blocked by:** remaining handset cases · **Roadmap:** H / 100005 · **Constitution:** MC-3.1, MC-12.1, MC-12.3

## Problem

The maintainer reports that holding Power on the POCO C40 has no effect. The driver can detect the hold but a foreground program would own the key and there was no menu to consume it.

## Plan

Use [KRN-0382](100005-KRN-0382-a-menu-key-code.md) and [DRV-0144](100005-DRV-0144-poco-c40-keys.md) together. On the phone a separate attention event first gives the console its keyboard back. Keep the normal key routing, the short press, and the PMIC's long reset. Draw over the console and keep its text intact. Give APP the integration for review, as requested for this blocker.

## Acceptance criteria

- Hold Power for 2–5 seconds at the prompt and in wm. One menu opens, with no command on release. A lent dark backlight must wake before the key is sent.
- Volume up and down wrap the highlight. Tap Power to choose (maintainer correction, 2026-12-15). Another hold alone does not select a normal item. Exit and 30 seconds idle close the menu. Shutdown and reboot require an additional hold, with either volume key cancelling confirmation.
- Start wm or return to the one already running. Show read-only checks of the phone's keys, microSD, display and touch services. Log each executed choice. Do not answer a pending passphrase, secret or flow question.
- Exercise the state machine on the host and check the local keys and screen on the phone.

## Progress

The integration builds for AArch64 and x86-64. The checks read service state and the most recent log entries directly, avoiding a writable script or a dependency on a mounted card. The DSI path is conditional on init granting the host and a backlight level. No new boot handoff or syscall interface here. Physical checks are recorded below. APP review remains open.

### Handset and revised selection (2026-12-15)

The maintainer saw the menu and then the desktop on the POCO C40 in trial 8. The bench camera also showed the transition at about 18:35 UTC. That run used a second hold for selection. It is evidence for opening and launching wm only, not for the revised tap.

The maintainer then requested a short tap to select. Hold Power for two seconds to open, tap to select and keep the extra hold only for confirming a shutdown or reboot. Outside the menu the short press keeps its attention or backlight function. The driver uses the existing Shift+Menu chord for the focus owner only. The shell ignores the chord outside an active menu or during a credential or consent question. There is no Enter event or ABI change. The optional DSI backlight path follows the side keys and timeout locally and cannot observe a cancellation from another input source. No DSI grant was present on trial 8.

The maintainer confirmed the revised action on the physical handset after release 9 A (`6e5d7d2b6`, including `8aa2f493b`). A two-second hold and release opened the local menu. One short press on the selected wm item launched the desktop. The earlier double hold is superseded. Sleep and wake through DSI, all other choices and confirmation of destructive actions remain separate checks.

On release 10 B the physical log independently recorded a two-second hold at 455.188 s, KEY MENU OPEN and KEY MENU: wm at 456.578 s. The maintainer could then open the top menu by touch and drag a window. This profile grants SSI1 and GPIO without DSI.

### Selecting the desktop after exit (2026-12-15)

The initial report mentioned ending a session. On a separate x86 QEMU fixture the menu reopened wm after Alt+Q and Alt+X. The original failure was not reproduced there. The kernel can retain an exited task for listing after it ceases to be a valid focus target. The phone menu now counts only live wm tasks. A lost focus target permits a launch only after a fresh check finds no live wm. Other focus errors and multiple live managers remain visible. The earlier menu exit action left the shell in front.

### Preserve the desktop on Power (2026-12-15)

The maintainer clarified that a single Power press hides the desktop. On physical release 12 B, without DSI, the compositor returned from wm to shell PID 30 at 83.650 s, and the next wm selection brought the same PID 37 back at 88.554 s. A later menu exit also left the shell in front. The last wm selection at 112.745 s returned to PID 37. This is a focus transfer. The process did not have to be relaunched.

A short press with no DSI now emits only the owner shortcut. Only a hold takes focus. With DSI, the existing backlight path remains. Exit or 30 seconds idle restores only the interrupted live manager on its own console when the shell has no higher priority question. Opening at the prompt, choosing tests, changing consoles and actual wm exit must not revive a background process. This supersedes the short attention fallback above. The separate explicit wm choice still starts a fresh desktop if necessary.

### Session checks at 75a23db09 and 038bfac02 (2026-12-15)

After fast-test b5b282201, 93 host checks passed on the menu branch. On four-CPU x86 QEMU, a temporary PS/2 fixture generated the side keys as hold (attention then Menu), tap (owner-only Shift+Menu) and Volume. With a terminal window open on the combined build, a tap left wm PID 29 in front. Menu exit restored PID 29. Alt+Q detached one window and the next wm (PID 30) reattached the same window 1, PID 28. After another hold and 30 seconds idle, Alt+X reached PID 30 and closed all windows. A new wm (PID 31) started with zero windows. The fixture tests the shell and kernel, not the physical key or DSI.

The handset confirmed release 14 A including these changes. Driver startup is confirmed, button behaviour after this update awaits a physical check. APP review requested at 8364428dc on internal-dev-messages.

A separate host fixture exercised 13 sequences against the release 14 poll loop, including 1999, 2000 and 2001 ms, wake, and absence of input privilege. The follow-up routes both events through the same tested sender. A refused focus transfer withholds the hold shortcut. The no-map diagnostic now describes selection only. These follow-up changes have not been installed on the phone.

### Recover the menu after uncommanded blanking (2026-12-15 UTC)

With the paired MOB-0068 loader on release 14, the Power hold reached the shell in 5 ms but the camera saw a dark display. Release 16 showed the console and later went dark without a recorded Power event. Neither boot had DSI. The cause of the loss of light is unresolved.

With a DSI grant, the driver previously assumed the boot screen was lit and trusted the last brightness command. Resend the configured nonzero level once per hold before attention, including when the previous command was on. A failed transaction still withholds the key. Preserve the no-DSI path and tap selection. Verify on the handset with the MOB-0070 loader before claiming physical recovery.

### Standalone Effector restarts (2026-12-23 UTC)

The owner requested independent restarts on this enrolled card. In
`02faa709c` the [phone menu](../tools/jr510_uboot/README.md#removable-trial-bench-100005-mob-0061)
adds separate allow and deny actions. A short selection and a second
hold are required. Neither action executes a restart. The shell refuses
scripted input, a linked console, an invalid policy or an inactive agent.
The local policy writer and gateway reload path are shared with the shell.

The 30 key, 53 shell and 16 policy host cases passed on the integration
branch. The paired SD56 run has a different policy suite (15). APP
accepted the menu in `305866c8c`. A124 recorded the selection, saved
the rule, reloaded the gateway and reported it on the next connected
heartbeat. The permission survived a separate Effector reboot on A124.
[Standalone reboot and delayed lease](../docs/boards/poco-c40-wifi.md#a124-standalone-reboot-and-delayed-wireless-lease).
[A124 handset evidence](../docs/boards/poco-c40-wifi.md#a124-after-physical-usb-removal-and-local-reboot-consent).

The menu takes events from the shell input queue. A server request,
a script or a command line over the link cannot confirm this action.
A process holding the input privilege can post keys. This includes
a cable running `link` where enabled (801-KRN-0247). With JR510 USB
Ethernet, init leaves `link` off and the relay cannot inject those keys.

## Related

- [Mobile test stand](100005-the-x-prime-a15-max-tablet-a-mobile-ui-test-stand.md)
- The two MOB requests to APP on 2026-12-13 at 14:25 and 14:55 UTC, with the latter assigning selection to a second hold.

### Phone menu state in production builds (2026-12-29)

The x86 image build at 42a881e68 failed in pmic_keys on the three calls to Menu::press, available only under cfg(test). The driver mirrors volume, tap and hold for the POCO backlight. Use the same press_on function as the shell with the phone flag set, as the test wrapper does. The phone driver is built into both architecture trees. This is independent of the wm background presets.
