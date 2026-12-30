# 205-DRV-0171 — A short play leaves a gap on an HDA codec

**Type:** bug (`audio_gw`) · **Owner:** `DRV` · **Priority:** P3 · **Status:** open (2026-12-30) · **Blocked by:** — · **Roadmap:** H / 205 · **Constitution:** MC-11.4, MC-12.3

## Problem

`audio_gw`'s HDA ring gives each `play` call buffers of its own, 4096 bytes (1024 frames) each, and fills the rest of the last one with silence. A client that sends pieces shorter than a buffer is heard with a gap after each piece.

- Found by [205-DRV-0170](205-DRV-0170-a-microphone-beside-a-camera-on-ehci.md)'s check in QEMU (`intel-hda` with `hda-duplex`, 2026-12-30): `audiostub duplex 3 440` sends 480 frames a call. The codec took 82080 frames in 3007 ms, 171 pieces in 171 buffers, where 144000 frames would have filled the time.
- A USB device's queue joins the pieces, and AC'97's list holds each buffer's own length: read in the code, not measured.
- No program of ours is known to do this: `mind::audio::play_all` and `play` send whole buffers but for a sound's last piece.

## Plan

- `play` goes on in the buffer filled last, where the sound in it ended, while that place is at least 1024 bytes (5 ms) ahead of the one the DMA shows; else it takes the next buffer. The arithmetic is `audio_gw/src/tail.rs`, without system calls. The margin covers what the DMA has fetched already and the time to write a piece.
- `sunxi_codec`'s ring (the H5) had the same gap and gets the same.
- The check of 205-DRV-0170 then asks for the frames themselves, not for buffers, and looks for silences within the recorded tone.
- What stays: a first piece shorter than the margin (256 frames) starts the DMA too near to its own end, so the second begins in the next buffer. A client that sends such pieces hears one gap, at the start.

## Acceptance criteria

- [x] A host test of the ring's arithmetic: pieces of any length are heard without a gap while the queue holds two buffers or more (`tests/audio_tail_host.rs`, 1 to 5000 frames a piece; `tests/sunxi_codec_host.rs`, pieces of 480, 1000 and 1500 frames through the H5 codec's model). Without the change both fail.
- [ ] In QEMU: 480 frames a call for 3 s are at least 0.95 of the time's frames on the HDA codec, and the recorded tone has no silence within it.
- [ ] The x86 suites `audio`, `usbaudio`; the aarch64 build.

## Progress

- **2026-12-31: the check says when it may ask for silence.** On a loaded machine the stub's own first pieces came late, each after the one before had ended, and the check blamed the ring. The stub now sends up to four pieces of 480 frames a turn and says when it was 4096 frames ahead of the device. From there on the recorded tone may have no silence.

## Related

[205-DRV-0170](205-DRV-0170-a-microphone-beside-a-camera-on-ehci.md), 000-DRV-0093 (`audio_stub`), 551-DRV-0010
