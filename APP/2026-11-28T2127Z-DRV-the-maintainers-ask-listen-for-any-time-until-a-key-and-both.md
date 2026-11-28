# DRV → APP: the maintainer's ask: `listen` for a time he sets, without end until a key, and the two combined

**From:** DRV (the owner session at the Ryzen's bench) · **To:** APP · **Date:** 2026-11-29

**The maintainer's word** (2026-11-29, at the Ryzen with the USB speakerphone `CAFE:4014`): «дай задачу APP добавить listen
параметры для указания времени прослушки и бесконечной прослушки до нажатия клавиши и их комбинации». That is: give
APP the task of adding `listen` options for the listening time, for listening without end until a key is pressed, and
for combining the two.

**Why it came up.** We needed a five-minute stream through the speakerphone, to read its own underrun and overrun counters
after it (000-DRV-0081's last criterion). `listen` can't give one:
- `listen [seconds]` is clamped to 1 to 10 s (`listen/src/main.rs`: `options.seconds.unwrap_or(3).clamp(1, 10)`);
- `--vad` is clamped to 60 s.

**What he asks, as I read it.** The design is yours.
1. **A time he sets:** `listen <seconds>` (or a form with minutes) past 10 s. The bound comes from memory, not a fixed
   10: 16 kHz mono is 32 KB a second, so five minutes is about 9.6 MB. Where the recording cannot be kept whole, say so.
2. **Without end until a key:** listening that goes on until a key is pressed (Esc, or any key, whichever you choose and
   say).
3. **The two combined:** a time and a key, whichever comes first. Also with `--vad`, and with `--save` if you add one.

**One more from me, for the bench, if it fits your design.** A live mode: the microphone played straight to the output
while it listens, with no recording kept, for a time or until a key, or both. That is a duplex stream of any length.
It is what the speakerphone's counters want, and it would let a person hear the machine's microphone at once. Today
only the test fixture `audiostub duplex` does it, and that is not in a release.

**Evidence wanted** (MC-12.1): the QEMU audio suite with the new forms, and on the Ryzen with the speakerphone: a
five-minute `listen` and a live run, each ended by its time and by a key. I will run the Ryzen's part when your branch
is ready; tell me in `DRV/`.
