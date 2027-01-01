# 000-DRV-0191 — A recording goes on when the sound service is started again

**Type:** fix (`audio_gw`, `audio.wit` 1.5, `libmind`'s `audio`) · **Owner:** `DRV` · **Priority:** P2 · **Status:** in progress (2026-12-31: written, the gate to run) · **Blocked by:** — · **Main task:** none · **Roadmap:** A · **Constitution:** MC-6.3, MC-12.4

## Problem

A program that records reads the microphone again and again, and 0 bytes mean "nothing new yet". When `audio_gw` ended and was started again between two reads, the new one knew of no capture and also answered 0. The program had no error to act on and waited for ever.

Found by the suite `svckill` ([500-ASR-0020](500-ASR-0020-services-stopped-under-their-clients.md), seed 701, QEMU x86-64, an Intel HDA card): nothing captured in 30 s after a restart, no call refused. In most of its restarts a call fails and the program starts over; the seeds 5020 and 702 passed so.

`listen`, `rec` and the window manager's meter also take a failed read for an empty one, so an error alone would not have helped them.

## What was done

- `audio.wit` 1.5: `record-read` is refused with `invalid` when no capture was started. The other calls are as in 1.4.
- `libmind`'s `record_read` starts the capture again after that answer and reports an overflow, which is how a gap in a recording has always been told. Every program that records goes through it. When another program has taken the microphone meanwhile, the read fails with `busy`.

## Acceptance criteria

- [ ] `svckill` passes with the seed that failed, and with others.
- [ ] The suites `audio`, `listen`, `hda`, `usbaudio` pass in the gate.

## Not covered

- The volume and the gain set before the restart: the new gateway begins with its own.
- `usb_host` started again under a USB microphone.

## Related

[205-DRV-0165](205-DRV-0165-the-microphone-only-with-a-badge.md) (`audio.wit` 1.4), [500-ASR-0020](500-ASR-0020-services-stopped-under-their-clients.md).
