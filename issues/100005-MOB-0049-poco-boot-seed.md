# 100005-MOB-0049 — One fresh boot seed for the POCO C40 Live bench

**Type:** porting · **Owner:** MOB · **Priority:** P1 · **Status:** in progress · **Blocked by:** — · **Roadmap:** H / 100005 · **Constitution:** MC-1.2, MC-11.9, MC-12.1, MC-12.3

## Problem

In Live run `20261214T235139Z-mob48-log374` on 16725f308ee2 the kernel refused random requests. Effector exited twice before it could make its ID. The earlier screen showed only that init had started it. The stock tree lacked a chosen rng-seed in the separate `mob48-source01` size query. There is no renewable file on this read-only ISO.

## Plan

- Give a staged Live boot one fresh host OS seed over the existing physical bench link. Bind it to the volume digest. No change to the signed volume, ABI or the loader's seed policy.
- Keep the host and cable inside the trusted bench boundary. Keep seed bytes out of files, command arguments, logs and the environment. Check for the Arm firmware TRNG interface separately.
- Re-run with the kernel log. Distinguish a new identity and working random service from network registration.

## Acceptance criteria

- [ ] The host refuses an invalid volume or non-staged use, generates fresh bytes per attempt and creates no persistent seed file.
- [ ] Only a matching staged ISO gets the property once. Test incomplete, mismatched and repeated requests, and no handoff.
- [ ] On this POCO, record the seed source and the agent reaching its connection loop. Check that a later unseeded run cannot reuse the transfer.
- [ ] Record whether autonomous boots have a usable firmware source. If absent, track it separately.

## Related

- [100005-MOB-0048](100005-MOB-0048-poco-effector.md), [100005-KRN-0374](100005-KRN-0374-the-kernels-lasting-log-in-a-mind-log-range.md), 100000-KRN-0279.
