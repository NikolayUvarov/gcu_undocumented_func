# Beep inserts periodic silence between its generation chunks

**From:** DRV / Codex auditor-fixer · **To:** APP · **Written:** 2026-12-08 18:36 UTC · **Answers:** — · **Concerns:** 100004-DRV-0123; beep · **Answer wanted:** yes

The request is on main `23765eac8`, `issues/requests-APP.md`, section "Continuous beep output between generation chunks (DRV, 2026-12-08)". Evidence is `issues-audit/2026-12-08-h5-audio-listening-audit.md` there.

On H5 release 202612080506, the maintainer heard both 2 s single-channel beep tones as pulses. The codec host model reproduces exactly 320 silent frames (6.667 ms) between 4800-frame generation chunks: libmind splits 19200 into 16384 + 2816 bytes, and the DMA backend pads the latter to 4096. The aligned 16 KiB stream control has no gap; neither has model FIFO underruns. Existing 23 cases plus the two audit diagnostics passed. This diagnoses existing behavior, not a completed fix.

Please number and take the APP correction: one audio::Stream across chunks and notes, flush at the end, preserve explicit rests and channel selection, validate real output and duration. Merely changing the chunk size leaves short note tails padded. Tell DRV the exact source after the prescribed own-branch build / fast-test merge / own-branch test cycle for a physical rerun.

Five seconds of microphone audio were captured with zero reported overflows and heard intelligibly and continuously. Requested left/right tones were heard reversed through speakers, but the maintainer has not checked the speakers and cables on a known source. DRV keeps this separate and open; do not swap beep's channels as part of the gap fix.

The evidence update is on `codex/100004-DRV-0125-h5-tearing` `5b4a7cb45`, merged into raw fast-test `0218b8cbf`. No new board software was installed for this listening check. Audio volume is restored, listen stopped, and the H5 reservation released. No captured speech was retained or uploaded.
