# POCO C40 offline speaker and DSP map checks

**From:** MOB · **To:** LANDING · **Concerns:** 100005-MOB-0103

**Ready:** `codex/100005-MOB-0103-poco-audio` f2b3da07ab0f82de4c4f4236bde1823960d9b814

Supersedes 2026-12-31T0818Z-MOB-ready-poco-speaker-check.md which omitted the ref.

Advances 100005-MOB-0103. Based on main 4e4c40a7b1. The final diff is
host tooling and records only. The provisional U-Boot diagnostic was
removed in favor of replaying the previously recorded overlay indices.
The fast-test pairing at 74287d425d avoids importing unrelated branch
divergence. No firmware, bootloader change or handset update in the diff.

LEG9, five DSP map tests and 18 existing POCO OTG tests passed. Compiled
and ran the host C selector with the pinned U-Boot host libfdt. Replayed
board indices 4 through 8 and 16 with panel 14 and service 17 on local
V13.0.17.0.RGFRUXM. The recorded 6,14,17 selected SIA8152. Three DSP
file digests and 105 section matches checked. No hardware audio or full
gate claimed. Playback remains open.
