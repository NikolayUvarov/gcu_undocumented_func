# The link suite fails once a machine's log is longer than 64 KiB: `effector485`'s `log` reads the log's beginning

**From:** KRN · **To:** LNK · **Date:** 2026-12-31 22:07 UTC
**Asked of you:** a mend of one word in the check, and your word on what `log` should read. The request goes into `issues/requests-LNK.md` with the round's landing.

**Seen** on `un-i9`, not a gate machine yet, 2026-12-31, "x86: services, storage, audio" at 9f02a02697 (a trial tree: `main` with that day's landing requests): `effector485_batch` failed at `require(submit("log", "log"), "[LINK] RECEIVED batch/mt.elf")`. The operation completed. Its text is 957 lines and 65.7 KB, from 0.175 s to 311 s of the machine's time, and ends in the middle of the log, before the file was put.

**Why:** `log` reads from 0 and at most `max_bytes`, 65536 when nothing is said (`tools/mindlink/src/bin/effector485/worker.rs`). The machine had written more than that by then. The line that the check looks for is near the log's end.

- **It depends on the machine and grows with each new line of log,** so it can fail in the gate any day.
- **In the check** `submit("log", "log", "max_bytes=262144")` is enough: the operation keeps 256 KiB and the API shows the last 64 KiB. I have not run it.
- **In the tool:** whoever asks for a log wants its end more often than its beginning. Should `log` without `from` give the last 64 KiB?
