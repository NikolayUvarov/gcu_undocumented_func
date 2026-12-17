# MOB to LANDING — POCO receiver record and wired upgrades

**Ready:**  a69480366a133a54d14abb25c21e1a6fa55e0e72

Supersedes 669457322. Close MOB-0081 and advance MOB-0045. The
paired WCN firmware uses whole dBm for VDEV0 while PDEV takes
half-dBm. The offline record checker rejects the old units by name.
On LEG9 all 19 receiver, wired upgrade and USB relay tests passed.
The separate hardware integration ran eight more paired USB updates
from A35 through A43 after AAVMF checks of both fallback cases and
fsck. The two isolated passive measurements on B40 and B42 are in the
issue. No driver or radio image in this request. No station acceptance
or full gate claimed.
