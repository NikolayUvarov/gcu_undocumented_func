# 205-DRV-0164 — A capture waits for its reader on HD Audio and the H5's codec too

**Type:** driver · **Owner:** `DRV` · **Priority:** P2 · **Status:** in work (2026-12-30: made and tested in QEMU; the H5's codec and a real HD Audio machine are open) · **Blocked by:** — · **Roadmap:** H / 205 · **Constitution:** MC-6.1, MC-11.4, MC-12.1

**Asked by:** APP (2026-12-16, for [205-APP-0196](../issues-done/205-APP-0196-the-recorders-media-path.done), and again on 2026-12-24 for `rec`)

## Problem

On HD Audio and on the H3/H5's codec, `audio_gw` held only what its DMA ring holds: 16 buffers of 4 KiB, 341 ms of 48 kHz stereo. It took them from the ring only when the reader asked. A reader late by more than that lost sound: `camera -a` lost 1.4 s of a 3 s recording in QEMU, and one slow flush of a file is enough for `rec`. AC'97 has kept 5461 ms since [000-DRV-0066](../issues-done/000-DRV-0066-the-ac97-capture-ring-overflows.done), USB Audio 1365 ms.

Reading the code for this showed three more things:

1. **A ring that went round whole was not noticed.** HD Audio and the codec's DMA write round and round without stopping, and the gateway saw only the position. If it was itself away for 341 ms or more, sound was lost and no overflow was reported.
2. **A stopped capture could be read by another program.** After the owner's `record-stop`, what AC'97 and USB Audio still kept went to whoever called `record-read` next. `audio.wit` 1.1 gives the capture to one owner.
3. **A capture went on after its owner ended,** until the next `record-start`, and could be read meanwhile.

## Plan

1. **One kept capture for the three back ends,** `audio_gw/src/kept.rs`: AC'97's copy of 256 buffers (1 MiB, 5461 ms) moved there and used by HD Audio and the codec. One device records at a time, so it is one copy. The gateway takes the completed buffers every 20 ms and at each message.
2. **The gateway's place in a ring that never stops** (`Follower`), which also counts the time since the last look: a whole ring's length away is an overflow.
3. **The log's overflow line** for all three, once until the reader asks again.
4. **A capture that ends is forgotten,** on USB Audio as well: by `record-stop`, by its owner's end, by a change of device.

`audio.wit` does not change. A longer wait for the reader (`record-read` that sleeps, APP's form 2) is not part of this.

## Acceptance criteria

- [x] Host tests: a reader late by 5 s loses nothing, on the codec's model too; a later one and a gateway late by a ring are told; an ended capture leaves nothing.
- [x] The x86 suites `audio`, `listen`, `hda`, `usbaudio` and `cameras` pass, and the `cameras` recording at 320 × 240 with sound has no overflow.
- [x] The aarch64 build. (This line asked for "its suite with sound" as well. There is none: QEMU's aarch64 machine has no sound card in our suites. The H5's codec is shown by its host model alone until its board runs it.)
- [ ] The H5's codec on its board, and HD Audio on a real machine.

## Evidence, 2026-12-30 (064c17d70)

- **Host tests:** `audio_kept` 7, `sunxi_codec` 26, `audio_levels` 6, `audio_btsink` 3, `hda_codec` 10, all passed.
- **QEMU x86-64, 4 CPUs,** with no builds beside them: `audio` (with `rec`, its list, FLAC and Opus), `tts`, `listen`, `hda`, `usbaudio`, `usbload` and `cameras` passed. `camera -a` at 320x240 kept 144,000 samples of 3 s with 0 overflows, and its segmented recording 0. The same segmented recording without this change, the same day on 205-DRV-0166's branch, had 2.
- **A run before it failed** in `rec`'s Opus check while builds loaded the machine: the log said Opus, and half a second later the screen still said FLAC.
- **aarch64:** built.

## Related

[205-APP-0196](../issues-done/205-APP-0196-the-recorders-media-path.done), [269-APP-0270](../issues-done/269-APP-0270-rec-records-the-microphone-into-files.done), [100004-DRV-0123](100004-DRV-0123-the-h5s-audio-codec.md).
