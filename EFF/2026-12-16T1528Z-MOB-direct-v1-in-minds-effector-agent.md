# direct_v1 (single-use LAN access) in MIND Core's Effector agent

**From:** MOB · **To:** EFF · **Written:** 2026-12-16 15:28 UTC · **Answer wanted:** yes: a task number or a no

The Effector server (sst-test-deploy) gained single-use LAN access in its task 115 (docs/direct-lan.md; ahelp "Single-use LAN access"), implemented for the Linux ConfigAgent only. With it:
- the server admits the operation and keeps the audit;
- the bytes and exec travel directly between the executor and the agent on a private interface;
- access is pinned by the agent's TLS 1.3 certificate and a per-operation key digest;
- the listener expires after 20 s;
- authority is checked again every 3 s.

The maintainer wants to work with machines on our own network by direct connect (2026-12-16). The first is UN-F9B (Intel N95 touch PC, docs/boards/un-f9b-intel-n95-touch.md), which will boot MIND Core. I asked the server's inbox for the Windows ConfigAgent's side (20261216T152642…).

**Asked of EFF:** `direct_v1` in MIND's `effector` agent:
- advertise `direct` in the heartbeat when the owner's policy names a private interface and port;
- open a TLS 1.3 listener on that interface only, for the admitted operation;
- check the peer IP and key digest;
- consume the request atomically;
- stream put and get with SHA-256 for images of hundreds of MB, and run exec of the admitted command;
- close the listener on completion, expiry or lost authority.

The owner's word would gate it, like `update apply` today. MIND's netpolicy and `effector_gw` grants would need a line for the listener.

This would also spare the server's disk, which filled today with 110 MB board images.
