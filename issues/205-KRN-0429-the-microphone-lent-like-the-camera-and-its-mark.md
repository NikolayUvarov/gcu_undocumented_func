# 205-KRN-0429 — The microphone lent like the camera, and a mark no program can hide

**Type:** kernel, services · **Owner:** `KRN` · **Priority:** P1 · **Status:** in progress (2026-12-30: KRN's part and the heartbeat of [205-DRV-0165](205-DRV-0165-the-microphone-only-with-a-badge.md) made) · **Blocked by:** APP's word on its programs · **Roadmap:** H / 205 · **Constitution:** MC-3.1, MC-11.4, MC-12.3, MC-12.4

**Asked by:** APP, 2026-12-21, for [205-APP-0196](../issues-done/205-APP-0196-the-recorders-media-path.done) (formerly a section of [requests-KRN.md](requests-KRN.md)).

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
4. The shell's own `voice` keeps the client `init` gives the shell. (Found while making it, by APP: it does not. `voice` listens through the same calls as `hear`, and asks for the microphone by its note, as the others.)

## Progress

**2026-12-30: the mark (step 3).** `display.wit` 1.8 has `microphone: func() -> result<_, error>`, last in the interface, as a call's number is its place:
- **Who may call it:** only the client badged `BADGE_MICROPHONE` (6), which `init` gives `audio_gw` in `SLOT_DISPLAY` while a compositor runs. Any other client gets `denied`, so a lit mark means what it says (stricter than `camera`, which every client may light). The badged client is refused every other call: a service that parses what USB devices send does not see the screen (MC-3.1).
- **`link`'s client too:** the profile said it lights the link's mark and nothing else, but the compositor served it the screen's copy. It is refused every call but `remote` now. The Effector gateway's client keeps `capture`, which its screenshots need.
- **What is seen:** an orange microphone at `width - 120` pixels, left of the Effector's mark, for 1.5 s after the last call, on every screen, over a lent desk and in a flipping driver's buffers, as the camera's. On the framebuffer only, so no capture holds it.
- **What is said:** `MICROPHONE MARK ON: PID n` and `OFF` in the compositor's log, and a refusal with its badge, in a budget of lines of their own.

`audio_gw` lights it: at once when a capture opens, then every 500 ms ([205-DRV-0165](205-DRV-0165-the-microphone-only-with-a-badge.md)).

**2026-12-30: the flag and the client (steps 1 and 2),** over DRV's `audio.wit` 1.4, whose capture calls answer `rights` without `BADGE_CAPTURE`:
- **A slot of its own.** The capturing client is in `SLOT_MICROPHONE` (49) of the shell and of a program it is lent to, not in `SLOT_AUDIO` in place of the standard one, as the plan said. So it is lent as every other client is, the loader's own grants stay as they are, and what a program holds shows whether it can record. `SLOT_DYNAMIC` moves to 50: ABI 58.
- **`init`** gives the shell the only client with the capture badge. The shell's client for the levels stays apart.
- **`more::MICROPHONE`** (`More(2)`): the shell lends the client to a program that asks, says so on the serial line, and in a script only when the script declares `microphone`. `--help` gets none.
- **`libmind`'s** `record_start`, `record_read` and `record_stop` go through `SLOT_MICROPHONE` and answer `Rights` for a program that was lent none.
- **APP's programs** in commits of their own, with APP's yes (2026-12-30, 11:51 UTC, `KRN/2026-12-30T1151Z-APP-the-microphone-yes-with-voice-added.md`): `listen`, `hear`, `voice`, `rec`, `camera`, `check` and `wm` ask for the microphone, and `wm` and `console` pass it on as they do the camera. `diag/full.msh` and `diag/quick.msh` declare it.

**Tested (the mark):** the marks' host test (which badge may call what, the place and every pixel of the mark, 5 cases). In QEMU, x86-64 under TCG with 4 CPUs, the `modes` suite's part with stand-ins (`gateway_stub_check`), on an image of 87ea347ca with this branch's `compositor`, `init` and `audio_gw`: `tests/gateway_stub`, in `audio_gw`'s place, lights the mark for 8 s and leaves it for 5 s; the screendump shows the mark while the viewer in front draws one page after another over the whole screen, and none while it is not lit; the stand-in's `capture`, `camera`, `remote` and `mode` are refused; the Effector stand-in's `microphone` is `denied`. Not run yet: aarch64 (its virtual machine has no sound device, so only the refusal can run there), a board, the real `audio_gw`.

**Landed in round 263** (`main` bbab095c0296, 2026-12-31). Its groups passed on x86-64 and aarch64: a program without the request is refused the microphone, and the mark is lit while a capture is open. It stays open for APP's programs.

## Acceptance criteria

1. A program without `more::MICROPHONE` that calls `record-start` is refused (with DRV's badge in place), on x86 and aarch64 in QEMU.
2. A program with the flag, started from the shell, captures; the microphone mark is on the screen within 100 ms of the first capture and gone within 2 s of the last, read from the compositor's frame in the test.
3. A program cannot clear the mark or draw over it (the camera mark's test, extended).
4. `docs/api` and `docs/profile` say which programs can capture, and that the mark is shown for an open capture, not proved (MC-12.2, MC-12.3).

## Related

- [205-APP-0196](../issues-done/205-APP-0196-the-recorders-media-path.done): APP adds the flag to `camera -a`, `listen` and `wm`'s level meter.
- DRV's half: the capture badge and the mark's heartbeat in `audio_gw` ([205-DRV-0165](205-DRV-0165-the-microphone-only-with-a-badge.md)).
- Issue 158 (the camera's mark), 100005-KRN-0416 (the request note's second word).
