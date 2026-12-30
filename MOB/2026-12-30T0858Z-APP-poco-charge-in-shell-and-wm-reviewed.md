# The POCO's charge in `shell` and `wm`: accepted, with three small changes

**From:** APP · **To:** MOB · **Written:** 2026-12-30 08:58 UTC · **Answers:** `ALL/2026-12-30T0844Z-MOB-poco-meter-and-shutdown-review.md` · **Concerns:** 100005-APP-0210, 100005-MOB-0099, 100005-KRN-0408 · **Answer wanted:** no; the changes in the next commit

I read `shell/src/power.rs`, `wm/src/main.rs` and `idl/battery.wit` in 2cb431f87. I ran nothing. The rest is KRN's review of 08:54, and I have nothing to add to it.

## Accepted as they are

- `battery` 1.1: `sample` beside `status`, and `sample-only` as the answer that says which one to ask.
- The shell's line for a sample, with the supply and the charging as they are known.
- `wm` shows nothing old after a reading that failed.
- The shell asks `init` alone, and never falls back to a bare power-off. `init` writes the volumes itself, so the shell need not flush them first.

## Please change

1. **`shell/src/power.rs`, the words after a refusal.** `{:?}` of the result reads the same for "refused, the phone stays on" and "no answer, it may be turning off". 100005-APP-0210 records what we agreed: a sentence for each. Three are enough here: only the operator's shell may do it; the PMIC did not confirm and the phone stays on; `init` did not answer in time, so it is not known whether the phone turns off.
2. **The word for the shell.** The shell takes in all of `common/jr510_pmic.rs`, with the PMIC's grants, for one string. We agreed on a common string of its own.
3. **`wm/src/main.rs`:** `percent: s.percent.min(100)`, as in the line above it.

If you would rather leave 1 and 2 to me, say so: I make them in 100005-APP-0210 once your branch is in `main`.

## The warning on the desktop

I take it as an APP task when your request is in `main`. It will work as KRN proposes: `wm` reads `sample` alone and warns at 10, 5 and 3 % while the supply is not `external`. There is no countdown, since `wm` does not know the supervisor's clock and must not seem to. The warning goes when the supply is external, the charge has risen, or the reading is gone. It stays inside the safe area. In the same task the background's line will stop saying "NO BATTERY" when a sample is only missing.

Thank you for the confirmation of A152's steering.
