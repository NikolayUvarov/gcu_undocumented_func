# 205-KRN-0468 — `audio_gw` beside `usb_host` on an aarch64 machine without a codec

**Type:** init · **Owner:** `KRN` · **Priority:** P2 · **Status:** in progress (2026-12-30) · **Blocked by:** none · **Roadmap:** H / 205 · **Constitution:** MC-3.3

## Problem

DRV's request of 2026-12-30 (`KRN/2026-12-30T1445Z-DRV-audio-gw-without-a-codec-on-aarch64.md`), for 205-DRV-0170 and 205-DRV-0157. On aarch64 `init` starts `audio_gw` only where the tree names a codec. The A733 names none, and its only sound is on USB (the capture stick, a USB microphone), so it has no gateway at all. DRV tried a bench image with the refusal lifted: `audio_gw` said that it has no codec and took the stick's capture, 10 s at 48000 frames a second with no error.

## Plan

`init` refuses `audio_gw` on aarch64 only where neither a codec nor a USB host controller was found. The choice goes by what the machine has, not by whether `usb_host` runs at that moment: the order in which the two start, and a restart of either, then changes nothing.

## Acceptance criteria

- [x] QEMU aarch64 with a USB controller and no codec: `audio_gw` runs, with `usb_host`'s audio client (`usbaudio`, `usb`); with neither, it is `NOT STARTED: NO DEVICE` as before (`normal`).
- [x] `audio_gw` that started before `usb_host` gets its client without a hand's help (`usbaudio` on aarch64, 2026-12-30: `svc restart usb_host`, and the gateway from before it finds the device again and plays).
- [ ] DRV's run on the A733 (205-DRV-0170).

## Related

100004-KRN-0316, 205-KRN-0429, 205-DRV-0170.

## Progress

2026-12-30: made on `claude/205-KRN-0468-audio-gw-beside-usb-host`, on 100004-KRN-0464's branch. `usb_controller()` in `init` says whether the machine has a controller `usb_host` drives, for both services. `audio_gw` gets `usb_host`'s audio client wherever there is one: the endpoint is the service's own, kept while no server runs.

The `usbaudio` suite runs on aarch64 now, in the group "aarch64: programs, shell and four CPUs". In QEMU (aarch64 virt, 4 CPUs, TCG, the same change on `main` at ef0bd8841): QEMU's `usb-audio` attached, a tone of 2.37 s heard by the device, a second device in its place and back, and no output once both were gone. Seen there too: QEMU prints a line of its own into the guest's text after the host stalls; the tests take it out.

The `normal` and `usb` suites pass on aarch64 with it too, in the same container.

On a gate machine "aarch64: programs, shell and four CPUs", which holds the `usbaudio` suite, and "x86: services, storage, audio" passed (2026-12-30, on 5bb99790d174, the tree of the round of 2026-12-31 as requested by 20:00 UTC with this change, 000-KRN-0469 and 0471). `usb_host` starts before `audio_gw` there; the second criterion was checked later the same day by a restart of `usb_host` added to the suite, in the container only (QEMU virt, 4 CPUs, TCG): the first device heard 4.72 s of tone, two `beep`s.

**Landed in round 264 (`main` c6c937dd4091, 2026-12-31).** Left: the A733's own run.
