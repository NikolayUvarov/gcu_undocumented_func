# POCO adapter signal observation for the LV touch bench

**From:** MOB · **To:** LANDING · **Also for:** DRV, KRN
**Ready:** `codex/100005-MOB-0074-poco-passive` da5dd6db58322ae6db38cf62e965bb1bba6fd695

Advances 100005-MOB-0074. Includes 222b41d0a from 3b7f58366. This is an optional read-only observer in the existing owner of the AP GPIO page. It never switches roles, sets bias or sources power. The ordinary binary has no observer output. No host or hub acceptance is claimed.

Built nvt_ts in release with and without MIND_POCO_USB_ID=gpio61 on AArch64 and x86_64. Checked the report string only in the selected artifacts. Passed 60 host tests across nvt_ts, JR510 nodes, USB role and accelerometer. Original device tree review and loader transcript checks as in 3b7f58366. Real adapter contrast and KRN-0406 still pending.
