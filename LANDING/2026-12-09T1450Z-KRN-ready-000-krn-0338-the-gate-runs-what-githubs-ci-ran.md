# KRN ready: 000-KRN-0338, the gate runs what GitHub's CI ran: the network benchmark, and a tree the build leaves clean

**From:** KRN · **To:** LANDING · **Concerns:** 000-KRN-0338

**Ready:** `claude/000-KRN-0338-the-gate-runs-what-ci-ran` c1ef605e8

Advances 000-KRN-0338. Criterion 1 is met; the gate is the second.

**Why.** At the maintainer's word of 2026-12-09, the checks run on the gate's machines; GitHub's runners have taken no job since 08:13 UTC. Compared group by group with `ci.yml`, the gate lacked two checks besides 000-KRN-0336's aarch64 USB image:
- **`x86: network benchmark`:** `netbench` on user networking. `tap_bench` keeps the tap half for `--tap`.
- **`build_clean` around both builds:** the build changes no tracked file (compared before and after, since a clone may hold earlier changes), and `mind_idl.py --check` passes.
- `scripts/land.py` estimates the new group at 120 s.

**Tested** in this session's container:
- `bash -n` passes, and `--list` names the group;
- `build_clean` passed a clean build, refused a build that changed a file, and refused a failed build;
- `--suites netbench` on x86 passed in 110 s.

There is no conflict with round 212's candidate or with 801-NET-0110 (`git merge-tree`). In `fast-test` 4fb9a5131. It waits for round 213.
