# 205-KRN-0429 — The microphone lent like the camera, and a mark no program can hide

**Type:** kernel, services · **Owner:** `KRN` · **Priority:** P1 · **Status:** open (2026-12-21) · **Blocked by:** step 2: DRV's capture badge ([requests-DRV.md](requests-DRV.md#capture-only-with-a-badge-apps-2026-12-21-for-205-app-0196)) · **Roadmap:** H / 205 · **Constitution:** MC-3.1, MC-11.4, MC-12.3, MC-12.4

**Asked by:** APP, 2026-12-21, for [205-APP-0196](205-APP-0196-the-recorders-media-path.md) (formerly a section of [requests-KRN.md](requests-KRN.md)).

## Problem

Any program can hear the room, and nothing on the screen says so:
- the loader gives every program `audio_gw`'s client in `SLOT_AUDIO` (its standard grants);
- `audio.wit` 1.3 lets any client call `record-start`;
- no mark shows that a capture is open.

The camera has both safeguards: its client is lent only to a program that asks for it (`REQUEST_CAMERA`, `SLOT_CAMERA`), and `display.wit`'s `camera` mark cannot be hidden by any program.

## Plan

1. **A request flag:** `more::MICROPHONE` (`More(2)`) in the request note's second word (100005-KRN-0416), read by the loader and the shell like `more::BENCH`.
2. **The capture-badged client** (after DRV's new `audio.wit` with the capture badge):
   - `init` mints `audio_gw`'s client with the capture badge and gives it to the shell alone, as it gives the levels badge (000-KRN-0118);
   - the shell lends it to a program that asked for the flag, in `SLOT_AUDIO` in place of the loader's standard client; starting the program is the user's request, as for the camera (the maintainer, 2026-10-09);
   - the loader's standard client stays without the badge, so `record-start` is refused to it by DRV's gateway.
3. **The microphone mark:** `display.wit` 1.8 adds `microphone: func()`, a heartbeat:
   - `audio_gw` calls it while a capture is open, as `video_gw` calls `camera`;
   - the compositor shows the mark for 1.5 s after the last call, beside the camera mark and clear of a rounded corner (100005-KRN-0409);
   - no program can hide or draw over it;
   - `init` gives `audio_gw` the compositor's client for it.
   Old `display.wit` 1.7 clients keep working: 1.8 only adds a call (MC-12.4, a new minor version).
4. The shell's own `voice` keeps the client `init` gives the shell.

## Acceptance criteria

1. A program without `more::MICROPHONE` that calls `record-start` is refused (with DRV's badge in place), on x86 and aarch64 in QEMU.
2. A program with the flag, started from the shell, captures; the microphone mark is on the screen within 100 ms of the first capture and gone within 2 s of the last, read from the compositor's frame in the test.
3. A program cannot clear the mark or draw over it (the camera mark's test, extended).
4. `docs/api` and `docs/profile` say which programs can capture, and that the mark is shown for an open capture, not proved (MC-12.2, MC-12.3).

## Related

- [205-APP-0196](205-APP-0196-the-recorders-media-path.md): APP adds the flag to `camera -a`, `listen` and `wm`'s level meter.
- DRV's half: the capture badge and the mark's heartbeat in `audio_gw` ([requests-DRV.md](requests-DRV.md)).
- Issue 158 (the camera's mark), 100005-KRN-0416 (the request note's second word).
