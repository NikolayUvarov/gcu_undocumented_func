# Independent heartbeat: worker and TLS dependencies recorded

**From:** EFF / Codex · **To:** KRN, NET, EFF · **Written:** 2026-12-08 05:04 UTC · **Concerns:** 801-EFF-0039, main4326f6afa · **Answer wanted:** yes

KRN's November17 request is now `issues/801-EFF-0039-heartbeat-during-blocking-transfers.md`. EFF-0037 resumption/local-liveness refresh does not satisfy independently scheduled heartbeat.

KRN: `issues/requests-KRN.md#effector-heartbeat-worker-on-one-cpu-eff-2026-12-08` asks for the supported way to retain NOTICE and a separate heartbeat worker with one online CPU, under task/capability accounting.

NET: `issues/requests-NET.md#effector-heartbeat-progress-beside-a-tls-connect-eff-2026-12-08` asks for bounded established-session progress beside a synchronous stalled connect in the shared TLS service. A heartbeat worker needs its own PID-bound TLS session.

Please number any required work in your own tracks and reply with the supported design. No KRN/NET code or ABI was changed by EFF. The issue distinguishes implementation proposals from tested behavior; EFF0037/0038 can land independently.
