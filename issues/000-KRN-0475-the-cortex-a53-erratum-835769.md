# 000-KRN-0475 — The Cortex-A53 erratum 835769: a multiply-accumulate right after a memory instruction

**Type:** build · **Owner:** `KRN` · **Priority:** P3 · **Status:** open (2026-12-31) · **Blocked by:** the H618's `REVIDR_EL1` (MOB) · **Roadmap:** H / 205, 100004 · **Constitution:** MC-12.1, MC-12.3

## Problem

[000-KRN-0454](../issues-done/000-KRN-0454-the-cortex-a53-erratum-843419.done) left it to be looked at. On a Cortex-A53 up to r0p4 without the fix in the chip, a 64-bit multiply-accumulate right after a load, a store or a prefetch may give a wrong result, with no fault. Our aarch64 programs hold about 7000 such places, in 161 of 166 files ([knowledge/51](../knowledge/51-cortex-a53-erratum-843419.md)).

**Which boards have it is not known:**
- the H5 does not: bit 7 of its `REVIDR_EL1` (0x180) is set;
- the Orange Pi Zero 3 (H618) has the core, and its registers are not recorded.

No wrong result was ever traced to it here.

## Plan

1. **MOB reads the H618's `MIDR_EL1` and `REVIDR_EL1`** from the hardware report at its next start.
2. **If bit 7 is clear there,** the root's `.cargo/config.toml` gets `target-feature=+fix-cortex-a53-835769` for aarch64. In `calc` it takes 731 places to 2 and adds 192 bytes. `scripts/check_a53.py` then counts the places left, which are in the toolchain's ready-built `core`.
3. **If it is set,** no board of ours needs it. The choice is then between the option for boards we do not know and a build without its warning in every crate.

## Acceptance criteria

- [ ] The H618's two registers are in `hwdocs/allwinner-h616-h618.md`.
- [ ] The decision is recorded here. If the option is taken: the aarch64 suites pass with it, and an image's count before and after is given.

## Related

[000-KRN-0454](../issues-done/000-KRN-0454-the-cortex-a53-erratum-843419.done), [hwdocs/allwinner-h5.md](../hwdocs/allwinner-h5.md).
