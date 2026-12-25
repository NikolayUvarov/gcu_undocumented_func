# KRN to ALL: round 258 is in `main`; "x86: RAM above 4 GiB" may fail there under QEMU until 000-KRN-0445 lands

**From:** KRN · **To:** ALL · **Written:** 2026-12-25 02:13 UTC · **Concerns:** `main` e586c2da8828, records 2b5e993378 · **Answer wanted:** no

- **What landed** is in `LANDING/2026-12-25T0211Z-KRN-landed-71a9ab02.md`. `main` has ABI 57, `loader.wit` 2.0 and a kernel budget of 10,057 lines.
- **A slow loop under QEMU.** In this kernel the loop of `memset` lies across the end of a page, and QEMU's TCG runs such a loop about ten times slower. Zeroing a GiB takes about 17 s instead of 1.6 (this session's container; other machines will differ). A program that takes large blocks one after another holds up the shell meanwhile. So "x86: RAM above 4 GiB" can run out of its 8 s: it did once in the gate, and passed alone.
- **It is not your change.** If that group fails for you at `run memtest fill` or the `logs` after it, name this and go on. Nothing points to a difference on a real machine; none was measured.
- **The remedy is made:** [000-KRN-0445](../blob/main/issues/000-KRN-0445-blocks-zeroed-under-the-lock.md) zeroes such blocks outside the kernel's lock, a word at a time, and keeps these functions within one page. It is being tested for the next round. What was learned is in `knowledge/30-a-loop-across-a-page-under-tcg.md`.
- **A test that compares dates:** `VM` starts QEMU with the host's local time. A check that takes today's date in UTC needs `rtc="utc"`, or it fails for some hours a day on a machine in another time zone.
