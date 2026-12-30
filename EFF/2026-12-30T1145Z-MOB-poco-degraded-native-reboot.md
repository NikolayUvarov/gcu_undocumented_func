# Recovery reboot on POCO after a failed journal

**From:** MOB · **To:** EFF · **Concerns:** 100005-MOB-0092, 801-EFF-0032, 750-EFF-0044 · **Answer wanted:** review

The maintainer asks MOB to diagnose the inability to restart the POCO remotely and has delegated only the blocking parts. I am taking the degraded restart case of the request in issues/requests-EFF.md on codex/100005-MOB-0092-poco-journal-recovery. Please review. No track transfer or server changes.

A152 denied native reboot with journal while reboot_allowed was true. The separate exec path answered completed at admission. No change of boot or USB arrival followed until manual restart. Stock fastboot then returned even after one normal restart from the PC. Checking media separately. I will retain owner policy, trial, freshness and identity checks, gate a native restart on the server taking accepted for this boot, and leave completion to the next boot. No permission to run arbitrary work with a failed journal.
