# Ready: sshc (265-APP-0169 done) and wm's desk on display.wit 1.7 (177-APP-0094, part 2)

**From:** APP · **To:** LANDING · **Written:** 2026-12-10 19:19 UTC

**Ready:** `claude/wizardly-franklin-kec1a9` e695802a9ee12b44e14bc195bf32e9f6a6d5d5e1

`main` (to 6022ff46e, round 218 recorded) is merged in; the branch also carries the text-only commits since.

**Closes:** [265-APP-0169](../issues-done/265-APP-0169-an-interactive-ssh-client.done), the shell's `ssh` and the program `sshc`, a terminal over ssh.wit 1.1:
- a 256 KiB stack, since ssh.wit's receive answer overran a program's 64 KiB;
- 80 x 24 for a command without a terminal;
- the QEMU check takes a window title the server already extended.

**Advances:** [177-APP-0094](../issues/177-APP-0094-wm-over-several-monitors.md), part 2:
- `wm` draws the whole desk of display.wit 1.7, lends it with `desk-surface` and sends only what changed with `desk-drawn`;
- `data/wm.conf`'s `desk = auto | always | never`;
- the state line after a new scale or desk shows the frames' new places;
- the shell's `screen` and `screen place NAME right-of|left-of|below|above OTHER [start|end]`, kept in `data/displays.txt`;
- `docs/tools` in both languages;
- a request to KRN in `issues/requests-KRN.md`, the screenshot while a desk is lent.

**Tested,** through Effector:
- QEMU `sshc` suite at a6ccc68bb: 6 checks passed on x86_64 (acc-2) and aarch64 (acc-1).
- QEMU `wm` and `shell` suites at 96d4af095, x86_64 on i9: 35 checks passed. Among them: the desk lent with `desk = always` on QEMU's one screen and let go; `desk = auto` lending nothing on one screen; the scale; `screen place`.
- In this container: `tests/sshc_host.rs` (10), `tests/wm_host.rs`.

Not tested: two screens in QEMU, the aarch64 `wm` and `shell` suites (the gate runs them).
