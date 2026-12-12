# 000-APP-0178 — `wm` starts by itself after a restart, when its owner says so

**Type:** tools (`shell/`, `wm/`) · **Owner:** tools track (`APP`) · **Priority:** P2 · **Status:** in progress (2026-12-11): written, with host tests; the QEMU display and wm suites pass on x86-64; in `main` since 2026-12-12 (707b0e9d5); DRV's check on the MacBook or the Ryzen to come · **Blocked by:** — · **Asked by:** the maintainer, through DRV (`APP/2026-12-11T2026Z-DRV-the-maintainer-asks-wm-to-start-by-itself-after-a-restart.md` on `internal-dev-messages`) · **Roadmap:** track G · **Constitution:** MC-5.1, MC-5.5, MC-12.1, MC-12.3

## Problem

The maintainer asks what is needed so that `wm` starts by itself after a restart; he runs it on the MacBook and the Ryzen. The shell runs `autorun.msh` once at its start ([000-APP-0079](000-APP-0079-the-shells-start-script.md)), but only a disk write can put that file at the boot volume's root, and a program a script starts gets only what the script's `requires:` declares, which holds nothing of what `wm` needs. The shell gives the screen back to a running `wm` after an `init` restart ([000-APP-0106](000-APP-0106-the-shell-survives-a-caller-that-gave-up.md)); nothing starts it at the first start of a boot.

## Plan

1. **The owner's setting:** `desktop = on | off` in `data/wm.conf`, off by default, and a row of the Settings page that changes it.
2. **The shell reads it at its first start of a boot,** after `autorun.msh` has ended or given up, and after the boot's passphrase where one is asked; on, it starts `wm` as its `wm` command does, with the same rights, and says so in the system log. Off, or the file missing, nothing.
3. **Why it is safe:** `data/` can be written by programs, but the setting names no program and no path; it can only start the system's own `wm` from the boot volume, with the rights the shell gives it at the user's command. A program that turns it on gains nothing it could not have from the user's starting `wm`.
4. **Not twice:** a `wm` already running, or a shell that `init` restarted, starts none.

## Acceptance criteria

- The setting is read, written and refused by name as `wm`'s other settings are; the Settings row changes it.
- A QEMU test: with `desktop = on` the boot ends with `wm` running and its log line, after the start script; off, no `wm`; an `init` restart of the shell starts no second one.
- A check on the MacBook or the Ryzen, by DRV through Effector.
- The tools README (English and Russian) and `docs/msh.md` where it names the start.

## Progress (2026-12-11)

- **The setting:** `desktop = on | off` in `data/wm.conf`, off by default. `wm/src/background.rs` reads it, writes it back and names a wrong value (`desktop is on or off`). The `At boot` row of the Settings' Screen page (`wm/src/settings.rs`, `DESKTOP_ROW`) turns it on and off with Enter, ← →, Space or a click, with or without the shell's commands, as `wm` keeps the file itself. The notice says what it does: `Settings: the shell starts wm at each boot, after autorun.msh, kept in data/wm.conf`.
- **The shell:** `shell/src/desktop.rs` reads `desktop` from the file in `wm`'s syntax, with no system calls, and decides when; `shell/src/desktopctl.rs` does the rest.
  - When it runs: only at the first start of a boot, once `autorun.msh` has ended (done, failed or given up), the first frame is drawn and the boot's passphrase is answered.
  - It starts `wm` at console 1 as if `wm` were typed there (`command("wm")`), so `wm` gets what a typed one gets, the shell's commands and the window manager's client among them, and the shell counts it among the managers it started.
  - The log: `[SHELL] data/wm.conf SAYS DESKTOP = ON: WM STARTS AT THE FIRST CONSOLE, AS TYPED THERE`, then `[SHELL] WM (PID n) STARTED AT BOOT`, or that it did not start and the console says why.
  - A busy console 1 is waited for, a minute at most: a program in front, a line being typed, or another console shown.
  - Not started, each logged: in a safe start, so that a `wm` that brought the last run down is not started again by itself; without a screen; beside a `wm` already running; when `init` started the shell again (`starts > 1`, as for `autorun.msh`).
- **Why it is safe:** `data/` can be written by programs, but the setting names no program and no path. It can only start the system's own `wm` from the boot volume, at console 1, with the rights the shell gives a `wm` the user types there. A program that turns it on gains nothing: what it gets is a `wm` the user would have typed, not a program of its choosing, and not rights of its own. The start script stays where only a disk write can put it.
- **Host tests:**
  - `tests/shell_host.rs` `wm_starts_at_boot_where_data_wm_conf_says_desktop_on`: the reading (comments, `;`, the last one counting, wrong values) and each case of when to start;
  - `tests/wm_host.rs`: the key read, written and refused, the shell's reading of what `wm` writes, and `the_screen_page_says_whether_the_shell_starts_wm_at_each_boot`.
  - The shell's 47 host tests and `wm`'s 64 pass; the shell and `wm` build for x86-64 and aarch64 without warnings.
- **The QEMU test** (`autorun_check` in the display suite):
  - `desktop = off` after the script that ran: no `wm`;
  - `desktop = on` after the script that failed: `wm` starts after `AUTORUN ENDED`, as typed;
  - `init` restarting the shell gives it the screen back and starts no second one.
- **Docs:** `docs/msh.md` (English and Russian), the tools README (English and Russian), the shell's `help`.

**QEMU, on i9 (2026-12-11):**
- the display suite on x86-64 passed at 0794e34bd, its `autorun_check` among it:
  - `desktop = off` gave no `wm`;
  - `desktop = on` started `wm` after the failed script, as typed at console 1;
  - `init` restarting the shell gave it the screen back and started no second one.
- the wm suite on x86-64 passed at 2bfca711c. It now expects `desktop = off` in the line `wm` logs, which made it fail at 0794e34bd, and checks the `At boot` row: on, the file says `desktop = on` and the row is ticked on the screen; then off.

What remains is DRV's check on the MacBook or the Ryzen, asked on `internal-dev-messages` (`DRV/2026-12-11T2054Z-APP-wm-at-each-boot-is-000-app-0178.md`).

## Related

[000-APP-0079](000-APP-0079-the-shells-start-script.md), [000-APP-0106](000-APP-0106-the-shell-survives-a-caller-that-gave-up.md), [docs/msh.md](../docs/msh.md).
