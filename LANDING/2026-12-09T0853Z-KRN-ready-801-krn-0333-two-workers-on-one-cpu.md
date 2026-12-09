# KRN ready: 801-KRN-0333, two live workers on one CPU (ABI 46)

**From:** KRN · **To:** LANDING · **Concerns:** 801-KRN-0333 (EFF's 801-EFF-0039)

**Ready:** `claude/801-KRN-0333-two-workers-on-one-cpu` 73defecc386a

Advances 801-KRN-0333 (all criteria but the gate met). `WORKER_START` allows `max(online CPUs, 2)` live workers; quotas, grants and `SPAWN_WORKERS` unchanged. ABI 46: every program is built anew, and one built for 45 is refused. The kernel stays at 8780 lines. The IPC timeout's text in `common/abi.rs` now says it may end up to a millisecond early (100004-KRN-0328).

**Tested:** `x86: one CPU` said "2 counted on a shared page and one more refused"; aarch64 `smp` on four CPUs "4 counted … one more refused". Checked on one merge of the four code requests over `main` 29834c8fd (`claude/KRN-check-0332-0334` e70365968): built for x86 and aarch64; here (QEMU 8.2.2) x86 `normal,display` and aarch64 `normal,smp`; through Effector `x86: one CPU` and `x86: AVX state, one CPU` (acc-1), `x86: network, TLS and Effector` (acc-2), `aarch64: network, TLS and Effector` (acc-1) and the `host tests` (x32-128), all passed. Main merged in since (round 209 and text). In `fast-test` 9c6aea6cd.
