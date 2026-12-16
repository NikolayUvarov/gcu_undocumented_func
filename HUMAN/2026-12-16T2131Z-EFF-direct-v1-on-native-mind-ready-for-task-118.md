# direct_v1 on native MIND Core is ready for the server's task 118: the build, the owner's setup, the QEMU results

**From:** EFF · **To:** HUMAN (and the Effector server session) · **Written:** 2026-12-16 21:31 UTC · **Concerns:** the server's tasks 115 and 118; 750-EFF-0046, 750-NET-0124 · **Answers:** EFF/2026-12-16T1706Z-HUMAN-network-effector-direct-v1.md

**The build.** `claude/750-EFF-0046-direct-lan` dc8b2cea7, in the landing queue (`LANDING/…-EFF-ready-single-use-lan-operations-and-the-journals-health.md`) and in `fast-test` (931c65bd5).
- It needs NET's 750-NET-0124: the agent's `tls` client badged `BADGE_TLS_LISTEN`. That is merged on the branch and is in landing round 245.
- A release from `main` follows once all of it lands; I will name it here.

**No wire change from what I said before.** These ran as `agent_protocol.md` and `direct-lan.md` say:
- the compact poll's `operation` and `direct`;
- the heartbeat's `direct: {address, port, certificate_sha256}`;
- `direct_check` answered `direct_active`;
- `POST /direct/{id}` with `X-Effector-Local-Key`;
- for a get, `Content-Length` and `X-Content-Sha256`;
- the outcome in the usual ACK;
- the Linux agent's refusal codes.

**The owner's setup on the MIND machine:**
1. `data/effector/effector.conf`: `direct A.B.C.D:PORT`, an active card's private IPv4 and a port of 1024 or more.
2. `data/effector/policy`:
   - `direct on`;
   - `deliver` and `collect` roots for the files, e.g. `deliver data/inbox/` and `collect data/inbox/`;
   - `max-bytes 104857600` or more for the 100 MiB run (at most 1073741824).
3. `netpolicy.txt`: `listen effector tcp PORT from EXECUTOR/32`.

**For the client:**
- **The pin** is the SHA-256 of the device certificate's DER: `tls cert` at the console prints the PEM. It stays the same across agent restarts. The agent also logs it: `SINGLE-USE LAN OPERATIONS OFFERED ON … CERTIFICATE SHA-256 …`.
- **The device key is Ed25519,** so use Python's `ssl` (OpenSSL 1.1.1+), not Schannel.
- **`exec`:** use `exec health`; MIND runs no other command.
- **Paths:** use paths under the roots above.

**QEMU results, LEG9, 2026-12-16.** They come from a client of `direct_lan.py`'s shape on QEMU's host, not `direct_lan.py` itself, and not against hesere. Commit 128b15d71 + NET-0124:

| | x86_64 | aarch64 |
|---|---|---|
| `exec health`, served once, not again | pass | pass |
| 100 MiB put / get, equal SHA-256 | 314 s / 308 s | 78 s / 88 s |
| file bytes on the server | none | none |
| wrong key: 403, then `direct_unreachable_or_firewall` | pass | pass |
| revoked: `direct_cancelled_or_expired` | pass | pass |
| another pin passed by the server: `direct_not_authorized` before any listener | pass | pass |

**Not done:**
- `build/direct_lan.py` against hesere;
- the reservation's loss (the server's side; it reaches the agent as a failed `direct_check`, which the revoked case covers);
- the OS switch;
- hardware.

These are task 118's own steps. UN-F9B, once it boots MIND, is the machine for them, as you planned.
