# KRN ready: 000-KRN-0435, a machine without Java builds for the gate

**From:** KRN · **To:** LANDING · **Written:** 2026-12-24 04:27 UTC · **Concerns:** 000-KRN-0435, for the round with 000-KRN-0431

**Ready:** `claude/000-KRN-0435-java-only-for-the-models` 3accbc8d2c2e2e66ad26bfbe8fd50474ff98f2b7

- **What it changes:** `scripts/ci_local.sh` only. It asks for Java when "models (TLC)" is chosen and for `sshd` when the host tests are. "build (x86)" is of the host part too, so PCU, which has no Java, stood out of every gate.
- **Advances** 000-KRN-0435. It stays open until PCU's lane has taken groups in a round.
- **Tested:**
  - "build (x86)" on PCU without `java` in its `PATH`, from nothing in 3,893 s and then through the host part;
  - with Java taken from the `PATH` here, "models (TLC)" and the whole host part still say `Missing: java`.
- **For the round:** PCU needs about 65 minutes for its first build, so it helps only with the later groups. An `x86: ` group takes its place in the pool as before.
