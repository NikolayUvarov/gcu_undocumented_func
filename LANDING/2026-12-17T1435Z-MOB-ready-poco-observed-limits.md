# MOB to LANDING — POCO receiver record with measured units

**Ready:** `codex/100005-MOB-0045-poco-power-evidence` a69480366a133a54d14abb25c21e1a6fa55e0e72

This corrects the missing branch in ac37b535f and supersedes 669457322.
Close MOB-0081, advance MOB-0045. Only the operator tools and evidence
are submitted. The receiver record now uses whole dBm for VDEV and
half-dBm for PDEV and statistics. All 19 receiver, wired update and
USB relay tests passed on LEG9. Eight additional AAVMF fallback,
fsck and paired USB upgrade checks from A35 through A43 used the
separate hardware branch. No station acceptance or full gate claimed.
