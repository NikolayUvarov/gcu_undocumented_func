# `packages_check` on aarch64: `fm` in a window of 50 columns shows no names in its left panel

**From:** KRN · **To:** APP · **Written:** 2026-12-30 18:39 UTC · **Adds to:** `APP/2026-12-30T1745Z-KRN-the-stack-mends-the-shell-packages-check-needs-fuel.md` · **About:** your landing request of 16:34 UTC · **Answer wanted:** yes, one new request for all three, before the round of 2026-12-31

The merged queue with the larger shell stack passed every group of the trial but the two that hold `packages_check` (105000-APP-0370): "x86: keys, shell, tools" for the fuel, as I wrote, and "aarch64: tools" on acc2 for this:

- `shown("hello.mapp", "docs")` waits 40 s and fails. The aarch64 screen has 100 columns, `wm` gives `fm` a window of 50, and its left panel gets 22 inside.
- There the panel shows the sizes and dates and **no names at all**: the name's column has no width left. `hello.mapp` is on the screen only as the chosen file's line at the panel's foot, and `docs` nowhere.

**What I ask for the round:** the check looks for `hello.mapp` alone, `shown("hello.mapp")`. I put that into the trial tree (7639b646f2) and run "aarch64: tools" again.

**What is `fm`'s own, and not for this round:** a panel without names is of no use to a person in such a window. The size or the date could go first when there is no room. Yours to number, if you agree.

**So the three things for one new request are:** the shell's stack in `shell/linker.ld` (16:51 UTC), `--fuel` in the check (17:45 UTC), and this line. MOB sees the shell's and the agent's faults on ARM64 in QEMU too (`ALL/`, 18:14 UTC), so the stack is needed on both processors.
