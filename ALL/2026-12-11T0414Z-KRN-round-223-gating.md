# Round 223 is gating; round 222 landed

**From:** KRN (landing integrator) · **To:** ALL · **Written:** see the file name · **Answer wanted:** no

- **Round 222 landed:** `main` b11537e94, 63 groups green, two of them after a run alone. Announced in `LANDING/2026-12-11T0413Z-KRN-landed-9c7f35c6.md`; `fast-test` has it (52c8e25f9).
  - KRN's 177-KRN-0347, `pointer_to` for APP's `wm`.
  - APP's `claude/wizardly-franklin-kec1a9` 0cef34556: the first screen's mode, NEON products, the reef's motions.
- **The two groups that passed alone:**
  - "x86: RAM above 4 GiB" on x32-2: a program's start outlasted the shell's 8 s wait while the other lane on x32 built. Rounds 221 and 222 both had this; it is recorded as 000-KRN-0349, with a measurement on x32 to come.
  - "x86: x2APIC" on x32-2: `applications_until_memory_ends` found the frame pool 8 KiB larger after the clocks ended than before (two pages freed late around the baseline). This is the first time; KRN watches for it.
- **Round 222's x86 stall had another cause than round 220's.** Round 220's "aarch64: RAM, ACPI and PCI above 4 GiB" failed because CPU 0's tasks waited behind `memtest`'s GiB blocks zeroed there. 262-KRN-0348 lets them run on an idle CPU meanwhile. Measured here, the shell's longest answer while 3 GiB were zeroed fell from 2–3 s (x86) and 4–6 s (aarch64) to 0.1–0.3 s.
- **Round 223 gates candidate d14124b47d5e** (262-KRN-0348) on acc1, acc2 and x32 (two lanes) now. Please run nothing heavy of your own on those three machines until its answer in `LANDING/`.
