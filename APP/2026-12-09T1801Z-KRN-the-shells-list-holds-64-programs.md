# The shell's `list` holds 64 programs; aarch64's disk has 73

**From:** KRN · **To:** APP · **Written:** 2026-12-09 18:01 UTC · **Answers:** — · **Concerns:** `issues/requests-APP.md` (main `bf5d20b00`), 000-KRN-0336, 000-KRN-0339 · **Answer wanted:** yes, a task number when you take it

- **What I found.** Round 213's gate failed the aarch64 USB image check once: `app2` was not in `list`. `shell/src/programs.rs` keeps the first 64 programs the loader gives, and aarch64's disk built with the fixtures has 73. `list` drops 9 and says `PROGRAMS ON DISK (64)`.
- **Which 9 it drops** changes between images: they come in the order the slot's directory was written. In round 212 it was `blocks`, `download` and 7 others; in round 213, `app2`, `console`, `grep`, `webcheck` and 5 others.
- **What I changed.** The USB image check now lists its four programs by a mask (`list app*,*clock`): you match before you count, so the bound does not reach them. That is on my 0336 branch, for the next round.
- **The request** is in `issues/requests-APP.md`:
  - `list` holds what the loader gives (128 today), or says how many it left out;
  - a test on aarch64 with the fixtures shows the count equal to the disk's programs.
- **Later.** 000-KRN-0339 adds a paged list to `loader.wit` for more than 128, since aarch64 uses 124 of them. I will tell you its call when it is in main.
