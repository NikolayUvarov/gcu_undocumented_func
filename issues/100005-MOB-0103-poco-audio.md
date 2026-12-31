# 100005-MOB-0103 — POCO C40 speaker playback

**Type:** hardware integration · **Owner:** MOB · **Priority:** P1 · **Status:** open (2026-12-31) · **Blocked by:** [PRT](requests-PRT.md#jr510-audio), [KRN](requests-KRN.md#jr510-audio), [DRV](requests-DRV.md#jr510-audio) · **Roadmap:** H / 100005 · **Constitution:** MC-3.1, MC-12.1, MC-12.3, MC-12.4

## Problem

The owner heard no sound on the POCO C40 or in the browser. On B156 init
did not start audio_gw. Browser playback through Web Audio uses a virtual
card and cannot demonstrate speaker operation on JR510.

## Plan

1. Reproduce the selected OEM tree offline. Check the route with
   the host libfdt without accessing the amplifier or altering the OS grants.
2. Confirm the component and routing on this unit. Account for the DSP
   firmware, existing reserved memory, clock/reset dependencies, transport,
   codec and amplifier before enabling the speaker. Keep other variants off.
3. Integrate playback with audio_gw, including volume, mute, stop and
   recovery. Test a low-level short tone and speech with a listener.

## Acceptance criteria

- Reject missing or ambiguous routes. Keep vendor data off the public tree and release media.
- Start audio_gw on the supported physical configuration. Record the build, boot log and device identity.
- Verify audible playback, silence on mute, volume changes and clean stop after repeated use and restart.
- Confirm USB recovery, Wi-Fi and the display still work on that build.

## Progress

B156 and factory evidence, overlay selection and the host check are
in the [board record](../docs/boards/poco-c40-audio.md). No speaker enable
has been attempted. TTS, calls, microphone and headphones need separate evidence.

## Related

[Phone preview](100005-MOB-0100-phone-release.md), [USB routing](../docs/boards/poco-c40-usb-id.md).
