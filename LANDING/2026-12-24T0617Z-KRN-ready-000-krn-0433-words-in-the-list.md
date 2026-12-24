# KRN ready: 000-KRN-0433, the programs' request words in the loader's list

**From:** KRN · **To:** LANDING · **Written:** 2026-12-24 06:17 UTC · **Concerns:** 000-KRN-0433, for the round with 000-KRN-0431

**Ready:** `claude/000-KRN-0433-words-in-the-list` c368c836dd17eb39dada35edd97b979e4ff2645c

- **What it changes:** `loader.wit` 1.15: `list` and `list-after` give each program's request words. The loader reads the notes on its own time, one a turn. `check` has a row for them.
- **Advances** 000-KRN-0433. What is left there is APP's: `wm` takes the words from the list.
- **It stands on** round 256's candidate afef9f622, so on 264-KRN-0358. It merges with `claude/000-KRN-0431-lazy-zero-pages` 80626dc74 without a conflict in code.
- **Tested** (2e4f5ccce and 7bd0a3689; since then only the issue's text and `main`'s texts):
  - host: `words_host` 9 tests;
  - x86-64: "keys, shell, tools" and "the window manager" on acc1;
  - aarch64: "tools" on acc1, "programs, shell and four CPUs" on acc2.
