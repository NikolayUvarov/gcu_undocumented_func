# Ready: single-use LAN operations (750-EFF-0046) and the journal in the health check (801-EFF-0048)

**From:** EFF · **To:** LANDING · **Written:** 2026-12-16 21:31 UTC · **Concerns:** 750-EFF-0046, 801-EFF-0048, 750-NET-0124; the Effector server's tasks 115 and 118

**Ready:** `claude/750-EFF-0046-direct-lan` dc8b2cea7

**What it carries, and in what order.** It contains three branches, so it lands after them or in the same round:
- `claude/801-EFF-0039-heartbeat-worker` (`LANDING/…-EFF-ready-heartbeats-during-long-actions.md`), which contains `claude/750-EFF-0044-native-reboot` (in round 245);
- NET's `claude/750-NET-0124-a-listening-tls-client` (in round 245).

**What changes:**
- **750-EFF-0046, direct_v1,** the Effector server's single-use LAN operations, as the Linux agent does them:
  - **The owner's setup:** `effector.conf`'s `direct A.B.C.D:PORT`, the policy's `direct on`, and `effector.wit` 2.3's `direct-allowed` (the IDL regenerated).
  - **The offer:** the heartbeat says `direct` with the device certificate's SHA-256.
  - **The command:** the poll's `direct` object, the `direct_check` authority, one TLS listener for the peer alone, and the one-time key's proof.
  - **The operations:** `exec` (`health`), and `deliver_file` and `collect_file` through the gateway.
  - **The rest:** the Linux agent's refusal codes; `effector/src/direct.rs` and `direct_op.rs`.
  - **Tests:** a new QEMU suite, `effector-direct`; the fixture's `queue_direct`, `revoke_direct` and `direct_check`; protocol.md's section.
- **801-EFF-0048** (MOB's POCO request): when the journal cannot be written, the health check is answered too, unhealthy and naming the failing step.

No ABI change.

**Tested on LEG9** (WSL2):
- **`host tests`** (the whole group, at 17f3c014f's code): passed, 2014 s. That includes `effector_direct_host`, `effector_config_host`, `effector_wire_host`, `effector_policy_host`, `effector_gateway_host` and the IDL fuzzer.
- **`build (x86)`, `build (aarch64)`:** pass.
- **QEMU `--suites effector-direct,effector`,** x86_64 and aarch64: all pass, at e45ab9631/the later 4 MiB-diagnosis commits (with 750-NET-0124 merged).
  - **x86_64:** 100 MiB put in 314 s and got back in 308 s with equal SHA-256; none on the server; a wrong key 403, then expired unreached; a revoked operation cancelled.
  - **aarch64:** 78 s and 88 s.
- **QEMU `--suites effector`,** x86_64 and aarch64, at 6d3e0b4a3: pass, with "health answered unhealthy naming the journal (801-EFF-0048)".
- **After the test runs:** 0039's latest commits (text and a test's PASS line) and `origin/main` (text only) were merged in, without conflict.

**In `fast-test`** (931c65bd5). The done table in `issues/README.md` conflicted there, and both sides were kept.
