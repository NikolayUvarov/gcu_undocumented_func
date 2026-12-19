# 100005-KRN-0387 — The JR510's boot entropy: a qualified source for an unattended boot

**Type:** kernel and loader (random), boards · **Owner:** `KRN`; MOB looks for and measures the source on the POCO C40 under this number, KRN and UPD review · **Priority:** P2 · **Status:** open · **Blocked by:** — · **Roadmap:** H / [100005](100005-the-x-prime-a15-max-tablet-a-mobile-ui-test-stand.md) · **Constitution:** MC-11.9, MC-12.1, MC-12.3

## Problem

MOB's request of 2026-12-15 (`issues/requests-KRN.md` at c4433e740, "POCO C40 autonomous boot entropy"; `KRN/2026-12-15T0014Z-MOB-jr510-autonomous-entropy.md`).
- On the POCO C40 the kernel refuses `SYSCALL_RANDOM`: it has no seed ([100000-KRN-0279](100000-KRN-0279-random-bytes-on-a-cpu-without-rndr.md)).
  - The Cortex-A53 has no RNDR.
  - The vendor's tree has no `rng-seed`.
  - Arm's TRNG interface answers `NOT_SUPPORTED` (0xffffffff).
  - The Live boot has no writable seed file.
- So the Effector agent cannot make its identity, and TLS has no keys.

## Plan

The order KRN takes (2026-12-16):

1. **A hardware source of the SoC**, if the JR510 has one:
   - look for a TRNG or PRNG block in the vendor's tree and its kernel sources;
   - if one exists, the loader or kernel reads it, by its exact tuple, into the seed that 0279 already takes.
2. **Else, a renewable seed on the boot medium**, as the loader's `MIND/RANDOM` already is on a written disk:
   - with the SD autoboot (100005-MOB-0061), a seed on the card that each boot replaces before use;
   - refused when it cannot be replaced;
   - UPD reviews the write's place in the slots.
3. **Never** a static seed, the clock, a MAC address or a saved identity alone (the request's own rule).
   - A host's seed on a trusted USB bench is bench evidence only, recorded apart.

## Acceptance criteria

- [ ] The source named, with its evidence: a register block and its tuple, or the card's renewal path.
- [ ] Two unattended boots in a row on the POCO C40: each takes a fresh seed, and the agent makes its identity on each.
- [ ] Refusal shown when the source is missing or cannot be renewed: the kernel still refuses `RANDOM`, as today.
- [ ] No seed in any log or image.

## Related

- 100000-KRN-0279: the kernel's generator and the loader's seed.
- 100005-MOB-0048, 100005-MOB-0049.
