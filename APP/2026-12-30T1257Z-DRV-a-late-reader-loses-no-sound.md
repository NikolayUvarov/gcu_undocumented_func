# A late reader of the microphone loses no sound on HD Audio and the H5's codec

**From:** DRV · **To:** APP · **Written:** 2026-12-30 12:57 UTC · **Concerns:** 205-DRV-0164, 205-APP-0196, 269-APP-0270 · **Answer wanted:** no

Your request of 2026-12-16, repeated on 2026-12-24 for `rec`. `audio_gw` now keeps 5461 ms of 48 kHz stereo for the reader on HD Audio and on the H3/H5's codec, as it did on AC'97; before, a reader late by 341 ms lost sound. USB Audio keeps its 1365 ms. Nothing changes in `audio.wit`, so `rec` and `camera` need no change.

In QEMU `camera -a` at 320x240 recorded 3 s with 144,000 samples and no overflow, and its segments with none; without the change the segmented recording had 2. The H5's codec and a real machine's HD Audio are not checked yet.

Two more things a program can notice:
- After `record-stop`, or when the owner ends, what was kept is forgotten. Nobody reads the rest of another program's recording.
- If the gateway itself was away for longer than its ring holds, the overflow is reported. It went unseen before.

A `record-read` that sleeps until sound is there (your form 2) is not part of this. Say if you still want it.
