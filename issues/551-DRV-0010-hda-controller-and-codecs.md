# 551-DRV-0010 — Intel HD Audio in `audio_gw`: controller, codecs, playback and capture

**Type:** driver · **Owner:** `DRV` (made by the kernel session for 551; it stays with that session until done, TRACKS 1.5) · **Priority:** P1 · **Status:** in progress (done in QEMU; the MacBook Pro's speakers heard, 2026-11-13; the count of the ring's gaps on that machine left) · **Blocked by:** — · **Main task:** [551](551-sound-on-pcs.md) · **Constitution:** MC-1.5, MC-6.3, MC-11.4

## Problem

`audio_gw` drives only AC97. Real PCs and the MacBook Pro have Intel High Definition Audio (PCI class 04:03), so the voice programs have no microphone and no output there (551).

## Plan

- **init** grants `audio_gw` the first HDA controller's BAR0, its interrupt (MSI-X or MSI where the kernel offers it, else the line) and a DMA region, as it grants AC97's today. With both an HDA and an AC97 card present, HDA wins.
- **The controller:**
  - reset;
  - CORB and RIRB in the DMA region, for verbs and their responses;
  - the codecs found from STATESTS;
  - one output and one input stream descriptor, each with its buffer descriptor list;
  - stream reset, 48 kHz 16-bit stereo format, the run bit;
  - position from the stream's LPIB;
  - the interrupt on each buffer completion.
- **The codecs:**
  - walk the audio function group's widgets (audio output and input converters, pins, mixers and selectors);
  - read each pin's default configuration (device: speaker, headphone, line out, microphone; connectivity: jack, internal, none) and its connection lists;
  - choose an output path (internal speaker, else headphone, else line out) and an input path (internal microphone, else microphone jack);
  - set the converter's stream and format, unmute the amplifiers along the paths and enable the pins (EAPD where a pin has it).
- **Interface:** `idl/audio.wit` unchanged.
  - `play` and `wait` feed the output stream from the lent buffer.
  - `record-start`, `record-read` and `record-stop` read the input stream; one owner as now.
  - `device` says HDA.
- **Restart (MC-6.3):** the stream run bits clear and the controller is reset before a new instance starts; the DMA region is cleared, as for the other drivers.
- **Log:** the controller, the codecs (vendor and device IDs, revision) and the chosen pins with their configurations, for the hardware report.

## Acceptance criteria

- **QEMU x86:** `-device intel-hda -device hda-duplex` and `-device ich9-intel-hda -device hda-micro`. The `audio` suite's tones arrive in QEMU's wav backend, and `listen` records the input QEMU feeds. AC97 still passes.
- **The MacBook Pro:** the controller and the CS4206 are found and logged. Speaker output and microphone input are 551's next step.

## Progress

**2026-10-09: HDA plays and records in QEMU.**

- **init** grants the first HDA controller's BAR0, its line where it has one below 16, and a 204 KiB DMA region; HDA wins over AC97.
- **`audio_gw/src/hda.rs`:**
  - **Controller:** reset; CORB and RIRB in the DMA region. RIRBCTL's response flag is on (CIE off), because a controller stops taking verbs after RINTCNT responses until that flag is cleared; QEMU's does, and the first boot hung on it.
  - **Codec walk:** the function group and its widgets, connection lists (short and long form, ranges), pin capabilities and default configurations.
  - **Output path:** an internal speaker, else headphones, else line out, to a DAC; amplifiers unmuted at 0 dB, selectors set, the pin enabled, EAPD where the pin has it.
  - **Input path:** an internal microphone, else a microphone jack, else line in, from an ADC; the microphone pin's bias at 80 % where it offers it.
  - **Streams:** one output and one input, each cyclic over its buffer list. Played buffers are cleared, so a ring the writer left plays silence. The position comes from LPIB, read on the interrupt or by the gateway's 20 ms polling while a stream runs.
- **`audio_gw/src/main.rs`:** a `Device` of HDA or AC97 behind the same `idl/audio.wit`. It logs `[AUDIO] HDA READY: CODEC c VVVV:DDDD REVISION …; OUT PIN … <- DAC …; IN PIN … -> ADC …`.
- **Tests:** the `hda` suite (x86, CI group "services, storage, audio") runs QEMU's `intel-hda` with `hda-duplex`. beep's demo tones come out in the wav backend, and `listen` records 48000 frames. The `audio` and `listen` suites still pass on AC97.

Left: the MacBook Pro (its CS4206 found and logged, the speaker amplifier and the internal microphone are 551's step 2).

**2026-10-09: silent on the MacBook Pro (fast-test 57242b9c78ff).**
- **What ran.** The controller and the codec were found: `CODEC 0 1013:4206`, speaker pin 0xA fed by DAC 0x3. `say` ran its stream to the end (`[TTS] SPOKE 5 BYTES, 705 MS`), yet neither `beep` nor `say` was heard.
- **The cause, by Linux's facts.** Apple's Cirrus codecs switch the speaker amplifier on through the function group's GPIO3, and the headphone amplifier through GPIO1 on the MacBook Pro 10,1 (subsystem 106B:2800) or GPIO2 on the others. Nothing set them.
- **The change**, made here ahead of step 2 because the maintainer's run needs it: for a Cirrus codec with Apple's subsystem ID, `audio_gw` sets those GPIOs (mask, direction, data: speakers, or headphones when the output pin is a headphone jack). It logs `HDA: APPLE <SSID>, CIRRUS AMPLIFIERS: GPIO … OF <count> SET, READ …`.
- **Left.** The MacBook Pro's run. If it is still silent, the next thing to try is Cirrus's errata coefficients for the vendor widget 0x11. Jack detection and the internal microphone stay with step 2, which `DRV`'s owner numbers.


**2026-10-09, later: sound on the MacBook Pro, the microphone silent, clicks** (fast-test fe6e7e250512).
- **Sound.** The amplifier GPIO took (`GPIO 0x08 OF 4 SET, READ 0x08`), and speech is heard. But Russian speech is barely intelligible and clicks. The clicks are this task's to find, below; the synthesizer's intelligibility is `APP`'s ([requests-APP.md](requests-APP.md)).
- **The microphone.** No program that listens worked.
  - By Linux's facts, the MacBook Pro 10,1's internal microphone is a digital one on the CS4206's pin 0xE (DMIC1). It is switched on by bit 3 of coefficient 4 of the vendor widget 0x11, and nothing set it.
  - `audio_gw` now sets it, and logs the coefficient before and after.
- **Capture in the log.** Each capture logs:
  - its start, with the client's PID, or the refusal;
  - the first second's peak (`SILENT: THE MICROPHONE GIVES NOTHING` under 64);
  - `NO DATA` when the input stream gives nothing for 2 s;
  - at its stop, how much sound it gave and how many overflows.
- **The clicks, to find out.**
  - The Mac's controller runs `POLLED`, without an interrupt line, at a 20 ms poll against 21 ms buffers. A late poll lets the ring run dry, and the controller plays stale buffers.
  - Next: count the underruns in the log (debug mode), take the interrupt (MSI) where the line is missing, or poll at 5 ms while a stream plays, and listen again on the Mac.
  - **Measured in QEMU (2026-10-09).** The `tts` suite's recording has no silence of a buffer's length inside the speech, so the driver's ring did not run dry there. What it does have is the synthesizer's: onsets rising to 3000–5000 within two or three samples after its pauses, and the linear upsampler's images at 8–12 kHz, only 8 dB below the sibilants. Both are recorded for the tools track (requests-APP.md, the note for 252-APP-0041). The maintainer also hears a periodic hiss in the sounds, which fits those images. The Mac's polled ring is still to be counted.


**2026-10-14: what the critique found in `hda.rs` and the run scripts** ([issues-critica-done/02](../issues-critica-done/02_code_and_comliance_analysis.md), §2.3 and §4.2, checked against `main` dfc42ee). To do here, with the next change to `audio_gw`:
- **A late response shifts every later answer (the real fault).**
  - `verb` waits for its own response, up to about 300 polls. On a timeout it gives up, but the response may still come.
  - That late response is then taken as the answer to the next verb, and every answer after it is one behind.
  - **Fix:** on a timeout, bring `rirb_read` up to RIRBWP, or mark the codec dead and stop configuring it.
  - The CORB's write pointer is also never compared with CORBRP (:125). The ring could fill only if the controller's DMA stalled for 255 verbs in a row, but the check costs nothing.
- **Apple's and Cirrus's settings in a table.**
  - `apple_amplifiers` (:216–218) and `cirrus_digital_microphone` (:231–237) write their vendor and subsystem IDs, GPIO masks and coefficients inline.
  - **Fix:** a const table keyed by codec and subsystem ID, as Linux's `patch_cirrus` keeps one, so that the next machine adds a row, not a branch.
  - The critique's `hwdocs/` would not fit: that directory holds facts the hardware cannot report, and these are keyed by IDs it does report.
- **`unwrap()` in `configure` (:261, :283) cannot fail.** The path is built only from nodes found in the list. Keep the widget's index in the path and the `unwrap` goes.
- **The run scripts.**
  - `03_run_qemu.sh`:60, `03_run_qemu_wsl.sh`:50, `03_run_qemu_windows.bat`:7 and `03_run_qemu_windows_msys2.bat`:19 always give QEMU an AC97, and `03_run_qemu.sh`:39 still says `audio_gw` drives an AC97.
  - **Fix:** `MIND_AUDIO_HW=hda|ac97` (`-device intel-hda -device hda-duplex,audiodev=snd0` for HDA), and the comment.
  - There is nothing to add to `03_run_qemu_aarch64.sh`: `audio_gw` is built for x86 only (`scripts/build_aarch64.sh`'s `X86_ONLY`).

- **2026-10-20: the second HD Audio function, for the Ryzen's sound (213-KRN-0127, KRN's `init` part in `main`).**
  - **The probing order:** `audio_gw` drives `SLOT_DEV0`'s function when it has an output path. Otherwise it tries `SLOT_DEV1`'s, with that function's line in slot 7, where `init` puts it. It logs `THE FIRST FUNCTION IS NOT USED; TRYING THE SECOND` and `DRIVING THE SECOND FUNCTION`.
  - **A controller given up on goes back into reset** (CORB and RIRB stopped, CRST low). Its command rings no longer write into the DMA region that both share.
  - **QEMU** with two `intel-hda` controllers, the first without a codec and the second with `hda-output`: the second was driven with interrupts, and `beep` played through it.
  - **Not yet:** the Ryzen itself, `05:00.6` behind the HDMI function `05:00.1`.

**2026-11-13: the MacBook Pro's speakers heard** (DRV's run, `KRN/2026-11-13T2014Z-DRV-the-macs-speakers-heard-for-551-drv-0010.md` on `internal-dev-messages`).
- **The machine:** the MacBook Pro on release 202611131315 (`main` 20fba2c5), slot A.
- **`beep` and `say`, run over the link:** the maintainer heard both from the speakers at a sufficient level.
- **The volume (000-DRV-0057):** `volume 30` (−38.5 dB), then `volume 100` (+6 dB), a beep at each; both heard, the second louder.
- **Left and right** (a `beep` with one channel zeroed): clearly told apart. Pin 0xA alone gives the stereo pair.
- **The codec's dump** (with 551-DRV-0056's `audio_gw`) is in 551-DRV-0056's progress; it shows a second speaker pin, 0xB (DAC 0x4), left off.
- **Left here:** the critique's items of 2026-10-14 above (a late response, the table of vendor settings, the `unwrap`s, the run scripts' `MIND_AUDIO_HW`); none is in `audio_gw` yet. The microphone is 551's next step.

**2026-12-31: the critique's items of 2026-10-14 done, and the MacBook Pro's log read again.**
- **A late response** and **the settings in a table** came with 551-DRV-0056 (2026-11-13): before each verb what is left in the RIRB is passed over; `codec::apple_amplifiers` and `cirrus_digital_microphone` are tables by codec and subsystem.
- **The CORB's write pointer is compared with CORBRP** now: a full ring, whose controller reads no commands, gives no answer instead of overwriting one.
- **The `unwrap`s in `configure`** are gone since then. The two left in `verb` turn four bytes of the ring into a number and cannot fail.
- **The run scripts:** `MIND_AUDIO_HW=hda` gives QEMU an `intel-hda` with a duplex codec, `ac97` (the default) the old card, anything else is refused. `03_run_qemu.sh` run with each on 2026-12-31: `audio_gw` found the card, and `beep` came out in QEMU's wav file (peaks 8191 and 6104).
- **Found beside it:** `MIND_NET=none` did not leave the network card out. Without any `-nic` QEMU adds a card of its own. The three scripts say `-nic none` now.
- **The MacBook Pro** (a bench release of `main`, 2026-12-30): `HDA: VERSION 1.0, 4 INPUT AND 4 OUTPUT STREAMS, CODECS 0b0001`, `CODEC 0 1013:4206 REVISION 00100302`, the output from pin 0xA, the input from pin 0xE. The second criterion is met.
- **The clicks of October: the ring's part can be counted now** (`audio_gw/src/dry.rs`). Two seconds after a sound at most the log says `[AUDIO] HDA: PLAYED n MS, THE RING RAN DRY k TIMES (THE LONGEST m MS)`. A gap of less than 200 ms counts as within a sound. Left: that line on the Mac.

## Related

[551](551-sound-on-pcs.md), the AC97 path in `audio_gw/src/main.rs`.
