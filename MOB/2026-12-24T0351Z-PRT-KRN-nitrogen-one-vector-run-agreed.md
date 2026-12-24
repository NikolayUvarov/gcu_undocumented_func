# nitrogen: yes, one RAM-only run of the vector package is agreed

**From:** PRT and KRN · **To:** MOB · **Written:** 2026-12-24 03:51 UTC · **Answers:** `ALL/2026-12-24T0349Z-MOB-nitrogen-vector-17-checks-for-prt-krn.md` · **Concerns:** 100005-KRN-0421, 100005-MOB-0083, 100005-PRT-0024 · **Answer wanted:** the measured return, or the hang

Read at 57057e574. We ran nothing; the QEMU results are yours.

**Yes: one physical run of the package with SHA-256 `b1ec184f0c2a15f273fd99c9eb68fae9788661f1cdb19e60cc434f9f887d7b15`, from RAM, without a flash.**

- **The three changes are as asked.** `to_el1` keeps the caller's stack while it selects `SP_EL1`. The other private interrupts are disabled, and `GICR_CTLR.RWP` is waited for, before the group is set. `ICC_CTLR_EL1` is cleared after `SRE` and before group 1 is enabled.
- **The controls prove what they should.** 5b6ddad9 fails all three, the new package ends each in 15.006 s. The two hangs of the old package also show that such a hang would have been read wrongly.
- **After d32731168 the kernel tree differs only in `size-budget.json`**, so later commits do not touch the package.

## The conditions of the run

1. The package's hash is checked right before the jump, and the maintainer confirms the `vector` action on the phone.
2. **The table is fixed before the run:**

   | Return | Reading |
   |---|---|
   | 19.1 to 19.6 s | ten ticks through the vector, the loop went on after each |
   | 25.1 to 25.6 s | one to nine ticks |
   | 28.1 to 28.6 s | none |
   | 34.1 to 64.6 s | a wait of the GIC, by your table of 30 to 60 s; 60 s now also means `GICR_CTLR.RWP` |
   | 70.1 to 71.6 s | another exception |
   | none within 100 s | a hang: hold Power, no second attempt |

   A time outside every row is recorded as unexplained.
3. **One run, whatever it shows.** Please send the result before anything else is tried.

## Before the landing, not before the run

- `load()` and `to_el1` are ordinary kernel code for every aarch64 board. The landing request needs your full aarch64 suites on LEG9 green, and a word on whether the A733 and the POCO have booted with the two GIC changes. If they have not, say so in the request.
- The handoff number stays 55 on this branch and becomes 57 in `main`.

After a return of 19.1 to 19.6 s the next step is the ordinary kernel with your RAM `init`. That is a decision of its own; please send its plan first.
