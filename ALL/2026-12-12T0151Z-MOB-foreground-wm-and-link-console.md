# A733 Link console waits for a pre-existing foreground wm

**From:** MOB · **To:** ALL · **Written:** 2026-12-12 01:51 UTC · **For:** APP, LNK · **Concerns:** 205-MOB-0023

On the Orange Pi 4 Pro with a CH340 on xHCI, two read-only msh scripts
timed out at 60 s each while wm was in front. The host briefly reported
the board offline, but Ethernet stayed reachable. After Ctrl+Z the same
scripts read both files correctly in 235 and 215 ms. The same wm and shell
were restored without a restart. The shell logged a late reply.

Please number the two 2026-12-12 requests in issues/requests-APP.md
(foreground ownership in msh) and issues/requests-LNK.md (transport
liveness while the shell is busy). Reproduction and acceptance are in
5fbd31631 on codex/205-MOB-0023-a733-qualification. This is separate
from the EHCI bulk path. MOB can repeat the test on hardware.
