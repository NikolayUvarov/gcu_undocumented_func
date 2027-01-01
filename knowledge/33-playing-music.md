# Playing music through the audio gateway

What [268-APP-0255](../issues-done/268-APP-0255-play-wav-and-flac.done) learned while writing `play` (`play/src/`) on `mind::flac` and `mind::resample`, and while checking it in QEMU.

## Keys reach a program with a screen, not a console program

- **A console program gets no keys.** A program that asks for `REQUEST_CONSOLE` runs inside the shell. The shell keeps the focus and pumps the program's output into its console. Of the keys typed meanwhile, Esc and Ctrl+C kill the program; the shell drops the rest (`shell/src/main.rs`, `fn key`: "other keys are not for the shell").
- **Seen in QEMU** (x86-64, QEMU 8.2.2, this track's container, 2026-12-23): `play` built as a console program played a 24 s file through to its end. Neither keys sent as PS/2 scancodes (`sendkey right`, `spc`, `n`) nor the same keys as UART bytes (`ESC [ C`, a space, `n`) reached it.
- **A program with a screen is in front** and gets both. `play` therefore has a screen of its own, or a `wm` window, drawn with `mind::tui` (`Terminal::open`). It writes its log lines with `mind::println!` as before.

## What the gateway does with a buffer given in part

- **HD Audio pads it with silence.** `audio_gw/src/hda.rs`, `submit`, zero-fills the rest of each 4 KiB buffer after the bytes it was given. A player that hands over each chunk as it is made leaves a gap of up to one buffer (21 ms) after every chunk.
- **AC'97 does not.** `audio_gw/src/main.rs`, `submit`, writes the bytes given into the buffer descriptor's length, so a buffer given in part plays as long as it is.
- **So `play` hands over whole buffers** (1024 frames of 16-bit stereo) and only a file's last one in part. `libmind`'s `audio::Stream` flushes at 16 KiB, four whole buffers, and pads only at `flush()`.

## Pacing by the gateway's free buffers

- `audio.wit`'s `wait(1)` answers at once with the free buffers when one is free. While nothing plays, AC'97 gives 31, one less than the 32 of its ring (`audio_gw/src/main.rs`, `free`).
- `play` takes the most it has seen as the empty ring's count, and what is queued as that count less the free ones, in 1024-frame buffers. What has played is what was written less what is queued, by the device's own clock.
- It writes while less than 600 ms is queued, 400 ms until [268-APP-0388](../issues-done/268-APP-0388-the-sound-goes-on-while-a-cover-is-read.done). With 400 ms, `play`'s check heard no silence inside any file on AC'97 or HD Audio (QEMU 8.2.2, 4 CPUs, TCG; 2026-12-23).
- An underrun is counted when a write finds the queue empty after the first. `audio.wit` has no underrun counter of its own.
- **A file's first write gives four buffers.** With one buffer first, one run of the suite counted an underrun at the start of the 96 kHz six-channel WAV (AC'97, 2026-12-23). The next buffer was made from two 1024-frame reads, a mixdown and a 2:1 resampling, and it had to come within the first buffer's 21 ms. The other runs counted none. Four buffers (85 ms, `audio::play`'s most at once) were then made before the first write.
- **Four were too few on a busy machine.** A file of 0.6 s played 20 times in a boot (HD Audio, QEMU TCG, x86-64) had underruns in 7 of 60 runs while 4 or 8 loops kept the container's 4 processors busy, twice two in one run, and in none of 20 with nothing else running. With eight buffers (171 ms) made whenever nothing is queued, after an underrun too, it had them in 0 of 80 ([268-APP-0268](../issues-done/268-APP-0268-a-sounds-start-holds-out-longer.done)).
- **On HD Audio the count runs one buffer ahead** once the device has started: `audio_gw/src/hda.rs`, `update`, takes a buffer off the queue when the position enters the next one, and a sound that joins a running, silent ring begins one buffer after the position. So the queue reads as empty while its last buffer still plays. This was read in the code, not measured.

## Costs measured in QEMU

In QEMU 8.2.2 (x86-64, TCG, 4 CPUs, this track's container, 2026-12-23), with `play`'s soft-float table set-up (`mind::resample`). The time is from `play`'s log line, over four runs:

| From | Filter made in |
|---|---|
| 44.1 kHz | 44–61 ms |
| 96 kHz | 21–55 ms |
| 8 kHz | 20–53 ms |

**On a busy machine the filter took a third to a half of the queue** (PCU, 4 CPUs at a load of 12 to 16, QEMU TCG, x86-64, 2026-12-31): 202, 74, 147 and 67 ms in one run of `play`'s check, made at the join while at most 400 ms was queued. The run had one underrun, in the file after such a join. Since [268-APP-0388](../issues-done/268-APP-0388-the-sound-goes-on-while-a-cover-is-read.done) the filter is made once the next file is read, with the queue full, and the last one used is kept. Side by side in one boot, the check's seven files 8 times each beside 8 busy loops on this container's 4 CPUs: 73 underruns before, 50 after; without the loops none in 6 runs of either.

**Then the disk.** A scratch build that told each step over 60 ms showed the others (this container, 4 CPUs, x86-64, QEMU 8.2.2 under TCG beside 4 busy loops and another QEMU, 2026-12-31):

- At each change of files the place in the list was written in one go (open, write, flush, close): 361 to 1736 ms, with at most 600 ms queued. Five of the 24 underruns seen came right after it.
- The next file was read 128 KiB at a time: up to 830 ms each.

Both were then cut into calls, with sound made between them: the place is written once enough is queued, and a file was read for 40 ms at a time. The longest call to the disk was then 384 ms, one of those that keep the place, which are made only with the queue full.

| Beside | Files | Underruns before 268-APP-0388's filter and steps | After |
|---|---|---|---|
| 1 busy loop and another QEMU (load 4.5) | 8 times 7 | 1 | 0 |
| 4 busy loops and another QEMU (load 8) | 6 times 7 | 44 | 25 |

**Short steps came too late for a short file.** On PCU (4 CPUs at a load of 2 to 6, QEMU TCG, x86-64, 2026-12-31) the 1.4 MB WAV that follows a sound of 1.5 s was not read when that sound ended, in both of two runs of `play`'s check: one counted an underrun at its start, the other heard 613 ms of silence before it. The file was read only while the queue was full. Since then a thread of the program reads the next file, 256 KiB a call into pages lent to the file service, opens it and makes its filter, from the moment a quarter of the queue is there. The sound is made meanwhile. Begun later, with the whole queue full, it was compared side by side: beside 8 busy loops it gave no fewer underruns than the short steps did (34 and 26 in 8 times 7 files, this container, one boot); beside 1 and 4 loops neither had any in 6 times 7.

**The emulated disk is about as fast as that file's own sound.** `play`'s seven files 8 times (HD Audio, QEMU 8.2.2 under TCG, this container, nothing beside it): the thread read the 1.4 MB in 653 to 1005 ms, so at 1.4 to 2.1 MB/s, while the six channels of 24 bits at 96 kHz are 1.7 MB for each second. A disk image instead of QEMU's directory as a disk changed nothing (708 to 901 ms, 4 times). A sound of 1.5 s leaves such a machine no time to spare: one of two whole runs of the check in this container heard 164 ms of silence there. In `play`'s check 3.5 s of the same tones now come between, which leaves the reading 2.3 times as long. With both the thread and these tones the whole suite `audio` passed twice on PCU at 3e892bc9b6, at a load of 1 to 2; the higher load of the failures was not there to be tried again.

**A cover that takes longer than its file plays is not seen.** The files go on while it is read, and the next one takes it from the screen. The check looks at its large cover in a file of 9 s.

**What is left is the processor itself.** At the load of 8 above the sound was made more slowly than it plays for longer than the queue lasts, with no long step in it. QEMU's `-icount`, which counts the guest's time by its instructions, does not help the check: at `shift=2` (250 million a second for all processors together) the guest was too slow for the same files and had underruns of its own, and at `shift=1` it did not reach the shell in 90 s beside the 4 loops.

The spread between runs is larger than between rates. It is likely TCG's pace on a shared host, not the work (a guess).

The gap between two files, from the capture: 0.40 s after the 1.5 s FLAC and before the 1.4 MB WAV, 0.12 s before the next small WAV. Most of it is likely reading the next file whole before it starts (a guess: the read was not timed). Gapless playback is not done.

## QEMU's `wav` backend and what a capture can tell

- **A device that ran dry writes silence; a stopped one writes nothing.** In `play`'s AC'97 capture the 3.3 s between two runs of `play` are zeros in the file. The 1 s pause, during which `play` had called `audio::stop()`, left nothing: the sound before and after it is joined. The likely reason, not checked in QEMU's source: `stop()` resets the gateway's DMA, and QEMU's AC'97 writes samples only while its bus master runs.
- **A pause is therefore checked by time, not by silence.** Between → and ← the check heard 3.05 s of sound in 4 s of wall time, the pause's second missing.
- **Telling 440 Hz from 479 Hz needs a long window.** A file played at 48 kHz without resampling sounds 8.8 % high. With 40 ms windows the bins are 25 Hz wide, and a 440 Hz tone leaked into the 479 Hz measure at about a fifth of its strength, so a 20× test failed. A window of 0.2 s holds a whole number of cycles of each test tone (440, 660, 700, 1000 and 1500 Hz), and the leak at 479 Hz falls to about 2 %.

## Mixing more channels down

- `play` mixes in FLAC's and WAV's channel order (front left, front right, centre, LFE, back or side left and right, then side left and right for 7.1).
  - The centre goes to both sides at −3 dB.
  - The surrounds go to their own side at −3 dB, and a 6.1 back centre to both at −6 dB.
  - The LFE is left out.
- Each side's weights are scaled to sum to one, so a full-scale signal in every channel stays at full scale.
- The price is level: a 5.1 front channel alone plays at 16384 / 39554 of its stereo level, −7.66 dB. The QEMU check measured that ratio within 2 %.

## Sources

- `play/src/` and `tests/play_host.rs` (268-APP-0255); `play_check` in `tests/qemu_smoke.py`'s `audio` suite.
- `audio_gw/src/hda.rs` and `audio_gw/src/main.rs` (`submit`, `free`); `idl/audio.wit`.
- `shell/src/main.rs` (`fn key`, `fn started`).
