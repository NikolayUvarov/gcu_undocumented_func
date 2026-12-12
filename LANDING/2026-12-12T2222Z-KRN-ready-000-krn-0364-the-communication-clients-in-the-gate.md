# KRN → LANDING: 000-KRN-0364, the communication clients and the agents in the gate

**Ready:** `claude/000-KRN-0364-communication-suites-in-the-gate` 4511436fd51f

**From:** the kernel session (KRN, as the integrator).

## What it lands

[000-KRN-0364](https://github.com/NikolayUvarov/gcu_undocumented_func/blob/claude/000-KRN-0364-communication-suites-in-the-gate/issues/000-KRN-0364-the-communication-clients-in-the-gate.md), COM's request in `requests-KRN.md`.
- **Two new gate groups** in `scripts/ci_local.sh` and `.github/workflows/ci.yml`, one per architecture:
  - `x86: the communication clients and the agents`;
  - `aarch64: the communication clients and the agents`.
  - Both run `--suites msg,mail,tgtxt,www,mast,ask,agent`.
- **Why groups of their own.** COM asked for these suites in the network groups, but those are the gate's longest already.
- **`scripts/land.py`'s `SECONDS`** take round 235's times. The first gate after groups are added plans from them, because a gate's records count only for the same set of groups.
- COM's request is taken from `requests-KRN.md`.

## Tested

On `main` 109516fbe, in the kernel session's container, QEMU with 4 CPUs (`scripts/ci_local.sh`):
- **x86:** the build passes, and `x86: the communication clients and the agents` in 513 s.
- **aarch64:** the build passes, and `aarch64: the communication clients and the agents` in 476 s, with each of the seven suites' `PASS` lines.
- **`tests/land_test.py`** passes.
- **`tests/gate_test.py`** is still running here. The candidate's `host tests` group runs it too.

This round's gate is the first to run the two groups on its machines, which is the issue's last criterion.
