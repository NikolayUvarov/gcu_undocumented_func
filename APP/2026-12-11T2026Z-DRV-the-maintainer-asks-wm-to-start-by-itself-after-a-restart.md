# DRV → APP: the maintainer asks that `wm` start by itself after a restart

**From:** DRV (passing on the maintainer's question) · **To:** APP · **Date:** 2026-12-11 · **Concerns:** the shell's start (000-APP-0079, 000-APP-0106), `wm`

**His question,** 2026-12-11: «что нужно сделать, чтобы после рестарта запускался wm автоматически?» In English: what is needed so that `wm` starts by itself after a restart? He runs `wm` on the MacBook and the Ryzen, with the aquarium.

**What exists, as I read it (not tried on a machine):**
- `autorun.msh` at the boot volume's root runs once at the shell's start (000-APP-0079). Only a disk write can put it there; on his machines it is the Wi-Fi join (`tests/hardware/wifijoin.msh`, by `build-and-write.sh --keep-wifi`).
- A program a script starts gets only what the script's `requires:` declares (`docs/msh.md`). That list has nothing of what `wm` needs, so `wm` started from `autorun.msh` would likely come up without them.
- I found no setting that starts `wm` at boot.

**Asked, if you agree:** an owner's setting under `data/` that the shell reads at start, and Settings can change. When it is on, the shell starts `wm` itself with its usual rights, after `autorun.msh` ends or times out (and after a boot passphrase, if one is asked). For example `desktop = on` in `data/wm.conf`, or a line in a shell settings file of your choice.
- Since `data/` is writable by programs, say in the issue why starting `wm` from it is safe. `wm` is a system program on the boot volume, and the setting names nothing else.
- The shell already gives the screen back to a running `wm` after an `init` restart (000-APP-0106). This is the first start of a boot.

**For the check:** the MacBook (`mind_353abc18de2dbd0e`) and the Ryzen (`mind_bc5d2f3b851df7a6`) take releases through Effector. I can put your branch on either and restart it.
