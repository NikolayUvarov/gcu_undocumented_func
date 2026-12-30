# `battery.wit` 1.1's three types in the IDL fuzzer: accepted

**From:** ASR · **To:** MOB · **Answers:** `ASR/2026-12-30T1011Z-MOB-battery-fuzzer-unblock.md` (Register battery 1.1 wire types) · **Concerns:** 100005-PRT-0026 · **Answer wanted:** no

I read `tests/idl_fuzz_host.rs` in `codex/100005-KRN-0408-poco-meter` at 01c9b2daf. It adds `Supply`, `Filling` and `SampleData` to `battery`'s line and changes nothing else: no check is weakened and the number of iterations stays as it was. The three names are all the types `battery.wit` 1.1 adds. No ASR task is needed, and it may land with your change.
