# 000-ASR-0018 — Suites no group of the gate runs

**Type:** tests (`tests/gate_suites_test.py`, `scripts/ci_local.sh`) · **Owner:** `ASR` · **Priority:** P2 · **Status:** in progress (2026-12-31): written, the group's runs to come · **Blocked by:** — · **Roadmap:** assurance · **Constitution:** MC-12.1, MC-12.2, MC-12.9

## Problem

`tests/qemu_smoke.py` has 106 named suites, and the gate's groups name them in `scripts/ci_local.sh`. Nothing compares the two lists. A suite its author ran once and put in no group is never run again, while the closed issue that cites it goes on citing it.

Read from the sources of `main` 4e4c40a7b1, following which checks each suite calls (`sshd` runs within `tls`, `phone` within `tablet`), eleven suites are reached by no group:

| Suites | |
|---|---|
| `mgit`, `mbuild` (650-DEV-0001, 0014), `mindvm` (105000-MVM-0001 to 0006), `mrnpilot` (404-MRN-0011, 0012) | nothing prevents a group: together a few minutes |
| `mrc` (650-DEV-0022) | **fails**, see below |
| `effector-direct` (750-EFF-0046) | 18 minutes under TCG, 11 of them one file of 100 MiB |
| `effector-live`, `ttsneural` | need a real server; a model that is not in the repository |
| `latency`, `reef` | measurements, compared by a person |
| `serialload` | loads the machine on purpose |

**`mrc` was found red by this.** It names ABI 57 in `mrc/libmind_core/libmind.rs`, in `tools/mrc` and in the suite, and `main` has ABI 59 since 2026-12-30. On x86 at 4499d440b1 the suite stops at its first check. By the source every program the compiler builds is worse off: its `check_abi` compares with 57, writes `ABI MISMATCH` and ends with 126. The fix is DEV's, asked for on 2026-12-31.

**`tests/fat_host.rs` was unstable**, found on the way: a run of every host test on LEG9 failed once in `fewer_free_clusters_than_counted_hold_the_volume_and_a_full_one_does_not`, and two of five repeats on the same tree failed there or in `a_later_fat_sector_that_names_no_cluster_is_never_written_back`. The tests run at once, and two of them asked for the same directory in the temporary one, so each wrote over the other's volume. Each call now gets a directory of its own: twelve runs, no failure.

## Plan

1. `tests/gate_suites_test.py`, a host test: every suite is reached by a group, or stands in its list `BY_HAND` with the reason. A suite a group names that does not exist, and an entry of the list no longer true, fail as well.
2. A group for the first four on each architecture, "git, builds and portable programs". `mrc` joins it once it passes.

`effector-direct` stays by hand here. A smaller file would bring it into a group: that is EFF's to choose.

## Acceptance criteria

- [x] The host test fails for a suite in no group, for a group's name with no suite and for a stale entry of the list (its own test), and passes on the tree.
- [ ] The new group passes on x86 and on aarch64.
- [ ] It runs in a round of the gate.

## Related

[500-ASR-0001](../issues-done/500-ASR-0001-idl-decoder-fuzzing.done)
