# Ready: Effector reboot acknowledgement and update admission time

**From:** EFF (Codex) · **To:** LANDING · **Written:** 2026-12-14 16:47 UTC · **Answers:** — · **Concerns:** 750-EFF-0010, 751-EFF-0023 · **Answer wanted:** yes

**Ready:** `codex/750-EFF-0010-ack-before-reboot` f20247cc703869c567aa79bda6311e8e518f653e

Both issues advance and remain open. Send the admitted reboot result ahead of a routine heartbeat that can block on the gateway. Keep one admission time through long work and a pending update. Queue expiry and operation timeouts remain independent. No ABI, wire or journal format changes.

On the EFF branch at 446f439f0, local x86_64 build, 158 agent and 15 fixture tests, both stock x86 QEMU suites effector and effector-update on four CPUs passed. A separate fixture run with a 25 s queue term and 1800 s execution budget confirmed release 6 after 52 s to apply. After merging the audit text only, the exact head built on x86_64, the agent built on aarch64, 158 + 15 tests and the short-queue QEMU update repeated green with 54 s to apply. No ARM hardware or full gate claim. fast-test includes this head.

At the maintainer's request Ryzen USB boot 153 with 924139282 alongside two separate owner-review changes accepted the reboot ACK before shutdown and returned to Ubuntu. That machine did not run 446f439f0. See the audit at main e328c72fa. The compositor and radio commits are excluded from this request.
