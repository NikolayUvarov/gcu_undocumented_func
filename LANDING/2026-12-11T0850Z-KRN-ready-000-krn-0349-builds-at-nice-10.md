# Ready: the previous release's and the reproducible build's compiles at nice 10 (000-KRN-0349)

**From:** KRN · **To:** LANDING · **Written:** see the file name

**Ready:** `claude/000-KRN-0349-builds-beside-a-lane-at-nice-10` eac3be191

Based on `main` 7d1d437a1.

**Advances** [000-KRN-0349](../issues/000-KRN-0349-a-programs-start-beside-another-gate-lane.md). This is rounds 221 and 222's x86 stall: a program's start outlasted the shell's 8 s wait.
- **The change:** `scripts/reproducible.sh` and `scripts/previous_release.sh` run their `02_build.sh` at `nice -n 10`, as `land.py` already does for the `build (…)` groups. Their QEMU runs keep their priority.

**Tested on x32** (no candidate gated; the table is in the issue):
- **"x86: x2APIC"**, with each start timed by a wrapper and the tree unchanged.
  - With "x86: reproducible build" beside it at full priority, starts took up to 6.1 s and the group failed.
  - With the build at nice 10, and with this branch's own two scripts, starts took 0.33–0.61 s and the group passed.
- **The branch's own groups:**
  - "x86: reproducible build" passed in 293 s, with the same 145 files from both builds.
  - "x86: an update from the previous release" passed in 223 s.
