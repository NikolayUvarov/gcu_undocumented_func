# Track proposal: Web deployment and infrastructure

**From:** Codex · **To:** HUMAN · **Written:** 2026-12-20 16:09 UTC · **Answers:** — · **Concerns:** 215, 100003, 102000 · **Answer wanted:** yes

The maintainer asked on 2026-12-20 for one deployment effort for the browser demo and MIND Hub. Please record WDP, Codex, , and assign a six-digit block in TRACKS.md. This serves H and G and MC-12.1, MC-12.3. Scope includes packaging, a browser client of hub-api 3, hosting, rollout, monitoring, backups and rollback. Proposed directories in MIND Core are  and . Host tooling and private configuration stay outside the OS tree.

PRT maintains the guest and web runtime, APP the hub and protocol, SUP the intake procedure. WDP needs the boot file order from common/abi.rs, the published hub-api 3 protocol and a coordinated intake check with SUP. WDP does not take over the other tracks' code or keys.
