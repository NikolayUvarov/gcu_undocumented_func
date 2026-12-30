# 205-DRV-0171 — A short play leaves a gap on an HDA codec

**Type:** bug (`audio_gw`) · **Owner:** `DRV` · **Priority:** P3 · **Status:** open (2026-12-30) · **Blocked by:** — · **Roadmap:** H / 205 · **Constitution:** MC-11.4, MC-12.3

## Problem

`audio_gw`'s HDA ring gives each `play` call buffers of its own, 4096 bytes (1024 frames) each, and fills the rest of the last one with silence. A client that sends pieces shorter than a buffer is heard with a gap after each piece.

- Found by [205-DRV-0170](205-DRV-0170-a-microphone-beside-a-camera-on-ehci.md)'s check in QEMU (`intel-hda` with `hda-duplex`, 2026-12-30): `audiostub duplex 3 440` sends 480 frames a call. The codec took 82080 frames in 3007 ms, 171 pieces in 171 buffers, where 144000 frames would have filled the time.
- A USB device's queue joins the pieces, and AC'97's list holds each buffer's own length: read in the code, not measured.
- No program of ours is known to do this: `mind::audio::play_all` and `play` send whole buffers but for a sound's last piece.

## Plan

- `play` goes on in the last buffer of the ring while the codec has not come near it (at least one whole buffer between them), then takes the next. The buffer the codec plays is never written.
- `sunxi_codec`'s ring is looked at for the same.
- The check of 205-DRV-0170 then asks for the frames themselves, not for buffers.

## Acceptance criteria

- [ ] A host test of the ring's arithmetic: pieces of any length are heard without a gap while the queue holds two buffers or more.
- [ ] In QEMU: 480 frames a call for 3 s are at least 0.95 of the time's frames on the HDA codec, and the recorded tone has no silence within it.
- [ ] The x86 suites `audio`, `usbaudio`; the aarch64 build.

## Related

[205-DRV-0170](205-DRV-0170-a-microphone-beside-a-camera-on-ehci.md), 000-DRV-0093 (`audio_stub`), 551-DRV-0010
