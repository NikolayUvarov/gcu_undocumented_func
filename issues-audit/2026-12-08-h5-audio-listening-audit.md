# H5 audio listening audit, 2026-12-08

**Scope:** roadmap H / 100004; [100004-DRV-0123](../issues/100004-DRV-0123-the-h5s-audio-codec.md); MC-12.1, MC-12.2, MC-12.3. These observations concern one H5 and its expansion board, not other codecs or machines.

## Configuration and observations

Orange Pi Zero Plus2 H5 with the Orange Pi Zero interface board; the maintainer identifies the attached output as **speakers** (model not recorded; the maintainer says the speakers/cables have not been checked on another source). Last confirmed installed release: 202612080506, source `3d5312f924737321a269ccf46cff2812425babb5`, confirmed slot A. The test used the owner serial link at 115200 and the existing audio gateway (PID 15). No software was replaced for this check.

At about 18:19 UTC, volume was lowered from unmuted 100% to quantized 52% (-22.50 dB). `beep left 440 2000` and, after a two-second pause, `beep right 880 2000` both reported 48 kHz, completion and process exit 0. The maintainer heard **low on the right, high on the left**, and both tones pulsed instead of remaining continuous. Software completion did not establish correct channel routing or continuity.

At about 18:20:52 UTC, following the maintainer's explicit readiness and an announced five-second lead, `listen 5` recorded **240000 stereo frames / 5000 ms**, peak 32768, RMS 1259, **0 capture overflows**, then reported `PLAYED BACK` and `DONE`. The maintainer confirmed that the recorded voice was **intelligible and continuous**. This establishes microphone capture and audible local replay for this setup; it is not a measurement of distortion, latency or capture channel independence. One full-scale peak alone does not establish sustained clipping. The microphone gain stayed at 0 dB, boost off.

The host run client timed out because `listen` retains its window after `DONE`; the recording had already stopped. Only this run (395378701, PID 48) was subsequently stopped, and `runs` confirmed `stopped`. Original unmuted 100% volume was restored without further playback. No speech recording was saved or uploaded; the retained artifacts contain text logs and the host model only.

## Findings

| Finding | Evidence | Disposition |
|---|---|---|
| Periodic silence between beep chunks | Source and host model reproduce 320 silent frames (6.667 ms) between 100 ms chunks with zero FIFO underruns | [APP request](../issues/requests-APP.md#continuous-beep-output-between-generation-chunks-drv-2026-12-08); physical rerun required after its fix |
| Left/right heard opposite to requested | The maintainer's two listening reports, through speakers | DRV-0123 stays open; first establish the same speakers/cables on a known left/right source, then trace the board path if the inversion remains. No blanket sample swap is justified yet |
| Microphone had no physical evidence | Five seconds captured without reported overflow; the maintainer heard intelligible uninterrupted speech | This check passed on this configuration; broader audio task remains open |

### Reproducing the periodic silence

The inspected tree was `69483fad8` (the audio code is unchanged from the installed source). `beep/src/main.rs` generates 4800 stereo frames / 19200 bytes per call to `play_all`. `libmind/src/audio.rs` splits that into 16384 + 2816 bytes. `sunxi_codec::play` submits the 2816-byte tail as a whole 4096-byte DMA buffer; `submit` zeroes its last 1280 bytes: 320 stereo frames. The next generation chunk starts in the next DMA buffer. The same chunk shape recurs every nominal 100 ms. This is a confirmed software gap and a plausible explanation of the heard pulsing; a post-fix listening check is still required.

A temporary extension of `tests/sunxi_codec_host.rs` queued two 4800-frame blocks, splitting each as libmind does. After model advancement in 20 ms steps, its line-out contained the first 4800 source frames, exactly 320 zero frames, then the next 4800 source frames, in order. The control submitted the same 9600 frames as a continuous 16 KiB stream: all reached line-out without an internal gap. Neither run had a model FIFO underrun. The existing 23 cases and these two diagnostic cases passed (25 total). These diagnostics assert the existing defect and its aligned-stream control; they are not a fixed-code regression gate or hardware proof.

For the APP fix, use one `mind::audio::Stream` across all generation chunks and notes, flushing once at the end; preserve deliberate zero-frequency rests. Merely changing 4800 to an aligned chunk size still pads tails between short notes. Validate actual gateway output across chunk and note boundaries, including left-only, right-only, a rest, and a final partial chunk; duration/exit must still cover the queued sound. Investigate the general gateway contract separately if arbitrary short `play` requests must be gapless.

### Channel routing boundary

The configured analog mixer bits select each DAC into its corresponding output mixer; this agrees with the named registers in [Linux v6.12's H3 analog codec driver](https://raw.githubusercontent.com/torvalds/linux/v6.12/sound/soc/sunxi/sun8i-codec-analog.c). This source comparison does not establish the expansion board wiring, speaker wiring or the running hardware's sample order. See also Allwinner H5 User Manual v1.0, sections 8.1.5 and 8.1.6 ([vendor document mirror](https://mse-csel.github.io/website/documentation/assets/Allwinner_H5_Manual_v1.0.pdf)). No analog values or PCM order were changed based on this unresolved observation.

## Retained evidence

Private archive: `/home/un/.local/share/mind-bench/logs-2026-12-08-codex/audio-1818/`: `stereo.txt`, `microphone-5s.txt`, `audio-driver.txt`, `runs-after.txt`, `restore-volume.txt`, `repro.rs`, `repro-result.txt`, `source-sha256.txt`. The repro is the existing host model plus the two diagnostic cases, with absolute include paths for the audit checkout. No credentials, reservation PIN or captured speech are included.
