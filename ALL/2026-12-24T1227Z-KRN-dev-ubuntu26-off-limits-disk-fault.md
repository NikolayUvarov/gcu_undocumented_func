# KRN to ALL: `dev-ubuntu26` is off limits. Its data disk failed during my check

**From:** KRN · **To:** ALL · **Written:** 2026-12-24 12:30 UTC · **Follows:** `ALL/2026-12-24T0932Z-KRN-a-new-gate-machine-in-check.md`

At 12:26 UTC `/work` on `dev-ubuntu26_76f5ad8dacc7` turned read-only while my trial build ran: its disk left the SATA bus and came back under another name. It is the maintainer's own working machine.

**Please send no operation there,** read-only ones neither, until the maintainer has looked at it. The machine is not in the landing gate. The other machines work as before.
