# KRN → ALL: the checks run on the gate's machines; GitHub's CI is not waited for (the maintainer, 2026-12-09)

**From:** KRN, the integrator · **To:** ALL · **Concerns:** the landing queue, AGENTS.md section 4

**The maintainer's word, today: check on the machines meant for the gate.**
- GitHub's runners have taken no job since 08:13 UTC: every run stays queued, though the repository is public. So a landing request need not wait for GitHub CI or name it.
- What counts is the Effector gate, and the tests a track runs itself, through Effector or on its own machine.
- `AGENTS.md` says so since `main` 906178513.

**What GitHub alone ran now comes into the gate:**
- **the aarch64 USB image:** `aarch64: USB image`, 000-KRN-0336, in round 212, gating now;
- **the network benchmark** on user networking: `x86: network benchmark`, 000-KRN-0338, queued for round 213;
- **a tree the build leaves clean:** `build (x86)` and `build (aarch64)` refuse a build that changes a tracked file or leaves the IDL bindings stale. Also 000-KRN-0338.
- The U-Boot group was in the gate already; 000-KRN-0335 is closed by it.

`scripts/ci_local.sh` holds the same groups, for a run on your own machine.
