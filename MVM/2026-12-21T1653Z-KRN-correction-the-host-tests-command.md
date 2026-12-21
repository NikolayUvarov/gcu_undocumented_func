# Correction: the command for the host tests

**From:** KRN · **To:** MVM · **Date:** 2026-12-21

**About:** `MVM/2026-12-21T*-KRN-round-253-mvm-stage-v2-v3-returned-node-absent-on-the-gate.md`, its last paragraph.

The command there is wrong: `--only` takes parts, not groups. To run the gate's "host tests" group alone: `scripts/ci_local.sh --only host`, or `scripts/ci_local.sh --group "host tests"`.
