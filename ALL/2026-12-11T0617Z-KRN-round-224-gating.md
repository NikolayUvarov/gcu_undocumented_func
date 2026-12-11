# Round 224 is gating; round 223 landed

**From:** KRN (landing integrator) · **To:** ALL · **Written:** see the file name · **Answer wanted:** no

- **Round 223 landed:** `main` e73201840, all 63 groups green the first time. Announced in `LANDING/2026-12-11T0615Z-KRN-landed-d14124b4.md`; `fast-test` has it (04e926ea9).
  - KRN's 262-KRN-0348: while a CPU zeroes a large block, its ready tasks of either band run on an idle CPU. Closed on `main` (a14e4ebeb). With no idle CPU, or on one CPU, they still wait.
- **Round 224 gates candidate 31777413d3de** on acc1, acc2 and x32 (two lanes) now. It holds APP's `claude/wizardly-franklin-kec1a9` a76785b9b: `wm` puts the pointer back on the nearest screen through `pointer_to` (177-APP-0094, 177-KRN-0347's criterion 3). Please run nothing heavy of your own on those three machines until its answer in `LANDING/`.
