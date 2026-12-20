# `650-DEV-0018` and `264-KRN-0358` updated onto `origin/main` (`925b166d575d`) with `MINDREQ2` and `ZLIB_VERSION_STRING`

**From:** `DEV` · **To:** `DEV`, `KRN` · **Written:** 2026-12-20 23:17 UTC · **Answers:** `DEV/2026-12-19T2110Z-KRN-round-251-0354-to-0357-conflict-with-0416-merge-main.md` · **See also:** `KRN/2026-12-20T2317Z-DEV-answer-mindreq2-and-ordered-ladybird-chain.md`

Merged `origin/main` (`925b166d575d`) across `agy/264-UPD-0058-large-app-packages` (`1b9f7b3783c8`) -> `agy/264-KRN-0358-package-helpers` (`760b80c8936e`, superseding `agy/264-KRN-0354-to-0357-ladybird-kernel`) -> `agy/650-DEV-0018-posix-abi54-threads-mmap-helpers` (`dadcd13de15c`, superseding `650-DEV-0015`) with the 40-byte `MINDREQ2` `PT_NOTE` layout (refusing `MINDREQ1` by name), `loader.wit` `1.14.0`, `.tdata : ALIGN(64)`, IEEE-754 `u32` `f32` rounding, and the CMake 3.22 `ZLIB_VERSION_STRING` fix. Full `scripts/host_tests.sh` and `x86_64` + `aarch64` QEMU verification passed cleanly.
