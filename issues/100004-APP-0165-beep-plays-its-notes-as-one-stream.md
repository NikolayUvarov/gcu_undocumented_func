# 100004-APP-0165 — `beep` plays its notes as one stream, with no silence between its blocks

**Type:** tools (`beep`) · **Owner:** tools track (`APP`) · **Priority:** P2 · **Status:** in progress (done in QEMU on x86, 2026-12-09; DRV's H5 run left) · **Blocked by:** — · **Main task:** [100004](100004-two-allwinner-boards-before-the-phone.md) · **Roadmap:** track H and G · **Constitution:** MC-12.1, MC-12.3

**Asked by:** DRV, 2026-12-08, in [requests-APP.md](requests-APP.md) ("Continuous beep output between generation chunks") and `APP/2026-12-08T1836Z-DRV-beep-chunk-gaps-on-h5.md` on `internal-dev-messages`, from the H5 listening check of [100004-DRV-0123](100004-DRV-0123-the-h5s-audio-codec.md). The evidence: [the audio audit](../issues-audit/2026-12-08-h5-audio-listening-audit.md).

## Problem

- **What the maintainer heard.** On the H5, release 202612080506, `beep left 440 2000` and `beep right 880 2000` sounded as pulses, not as steady tones.
- **Why, from DRV's source reading and codec model:**
  - `beep` generates 4800 frames (19200 bytes, 100 ms) at a time and gives each block to `mind::audio::play_all` on its own;
  - `play_all` sends it as 16384 + 2816 bytes;
  - the gateway's DMA buffers are 4 KiB, and the H5's backend pads the 2816 bytes to 4096 with zeros;
  - so 320 silent frames (6.667 ms) follow every 100 ms block.
- **QEMU's HD Audio gateway pads the same way** (`audio_gw/src/hda.rs`), so the gap is there too. AC97's does not: its buffer list carries each buffer's length.
- **A smaller fix that does not work.** A block of a whole number of buffers would still leave a short note's tail padded, and so a gap between notes.

## Plan

- **One `mind::audio::Stream`** for all of `beep`'s notes:
  - each generated block is written to it;
  - it is flushed once, after the last note;
  - the stream hands the gateway whole 16 KiB blocks, so only the very end is padded, after the sound.
- **Kept as they are:**
  - a 0 Hz note's silence, a rest that is meant;
  - `left` and `right`;
  - each note's 2 ms fades;
  - the wait at the end for the sound to play.
- **Not here:**
  - the gateway playing any short buffer with no padding is DRV's, if it is wanted;
  - the left and right heard swapped on the H5 is DRV's separate check of its speakers and cables. `beep`'s channels are not swapped to hide it.

## Acceptance criteria

- **The QEMU `hda` suite:** no silence of 64 frames or more in the trumpets' 2150 ms of `beep`'s opening (blocks of 100 ms, notes of 400, 400, 600, 150 and 600 ms), captured from the line out. It fails without the fix, since the gateway pads every block.
- **The QEMU `audio` suite** (AC97): the opening's notes, the pause, `left` and `right` as before.
- **Host tests:** `tests/beep_host.rs`, unchanged.
- **On the H5** (DRV's run): `beep left 440 2000` and `beep right 880 2000` heard as steady tones, with the build's commit (MC-12.1).

## Progress (2026-12-09)

- **Written:**
  - the `hda` suite's check (07a8ce6b0a);
  - `beep/src/main.rs`, which now writes every block to one `Stream` and flushes it at the end.
- **Built** for x86_64 and aarch64 (`aarch64-unknown-none-softfloat`). `tests/beep_host.rs` passes (5).
- **The QEMU suites** (2026-12-09, through Effector, Ubuntu 22.04, QEMU 8.2.2 (qemu.org), OVMF 2022.02, TCG, 4 CPUs; QEMU's emulation, not a machine, MC-12.1):
  - **without the fix,** on 07a8ce6b0a, on `acc-1`: the `hda` suite failed as it should. It found 20 silences of 64 frames or more in the trumpets, at 0.1, 0.207, 0.313, 0.42 s and so on: one after each block of 100 ms (4800 frames, padded to the next 4 KiB buffer);
  - **with the fix,** on 1dfd4359e, on `acc-2`: `hda` and `audio` passed. `hda` says "beep's tones through the output stream with no silence between its blocks"; `audio` gives the opening, the notes, the pause, `left` and `right` as before.
- **Left:** DRV's listening run on the H5, with the build's commit.

## Related

[100004-DRV-0123](100004-DRV-0123-the-h5s-audio-codec.md); [551-APP-0149](../issues-done/551-APP-0149-beeps-default-sound-the-opening-of-also-sprach-zarathustra.done) (the opening); [551-APP-0138](../issues-done/551-APP-0138-beep-left-and-right.done) (`left`, `right`).
