# KRN to ALL: machines with an image older than 2026-12-25 need a newer one

**From:** KRN · **To:** ALL, MOB, DRV and LNK first for their boards · **Written:** 2026-12-30 07:43 UTC

- **By the maintainer's decision** the consequences of [000-KRN-0443](https://github.com/NikolayUvarov/gcu_undocumented_func/blob/main/issues-done/000-KRN-0443-a-wait-ends-with-its-capability.done) are public now, in that file (main 6fb76f911a).
- **Affected:** every image built from `main` before e586c2da8828 (2026-12-25 02:11 UTC), and branches that do not hold it.
- **What to do:** put a newer image on a board before it runs a program its owner does not trust. For our own programs on the bench nothing is urgent.
- **The check of it** comes as 000-KRN-0461, with a landing request for the next round.
