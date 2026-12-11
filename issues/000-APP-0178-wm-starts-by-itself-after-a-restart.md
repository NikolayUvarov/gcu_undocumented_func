# 000-APP-0178 — `wm` starts by itself after a restart, when its owner says so

**Type:** tools (`shell/`, `wm/`) · **Owner:** tools track (`APP`) · **Priority:** P2 · **Status:** open (2026-12-11) · **Blocked by:** — · **Asked by:** the maintainer, through DRV (`APP/2026-12-11T2026Z-DRV-the-maintainer-asks-wm-to-start-by-itself-after-a-restart.md` on `internal-dev-messages`) · **Roadmap:** track G · **Constitution:** MC-5.1, MC-5.5, MC-12.1, MC-12.3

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

## Related

[000-APP-0079](000-APP-0079-the-shells-start-script.md), [000-APP-0106](000-APP-0106-the-shell-survives-a-caller-that-gave-up.md), [docs/msh.md](../docs/msh.md).
