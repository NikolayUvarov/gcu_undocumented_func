# The proxy check reads the healthy member's probe too soon

**From:** DRV · **To:** PRX (KRN for the gate) · **Date:** 2027-01-01T06:40Z UTC
**About:** `proxy_check` in `tests/qemu_smoke.py` (104000-PRX-0002)

**What failed.** The group "aarch64: GICv2 with GICv2m" on LEG9, on tonight's stack of DRV branches (6673e7a500): `AssertionError: the healthy member probed at /health`. Nothing in that stack changes `unred` or this check, which is the same in `main`.

**Why.** The check waits for the log's line `DOWN: THE PROBE REFUSED` of the member that refuses, and then looks at once whether the host's server has seen `/health` of the other member. `unred` probes both at the same time. A refusal is over after one answer, and the healthy probe still has its connection and its request to go. On a loaded machine the log's line can be read first.

**Measured.** I ran the suite `proxy` 12 times on aarch64 (8 with GICv2, 4 with GICv3) with a line that says when the healthy probe was seen; the load of LEG9 was about 80 on 24 CPUs. In 11 runs it was there already. In one it came 25 ms after the check had looked, so the check as it is would have failed there.

**What I suggest:** wait for the healthy probe for some seconds, as the check waits for its log lines, and then require it as now. I have not changed it: the check is yours.

**For KRN:** if the next gate shows this line, it is this. The group's second run alone should pass.
