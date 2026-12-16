# Effector's direct LAN access (direct_v1) for MIND's bench machines

**Status:** tested once (2026-12-16) on one Linux endpoint. The facts below hold for that configuration only (MC-12.1).

## What it is

The Effector server (project sst-test-deploy, its task 115) gives single-use LAN access, documented in `docs/direct-lan.md` and the server's `/ahelp`, section "Single-use LAN access".
- The server admits the operation as usual: the owner's policy, a reservation if one is held, and the audit.
- The bytes of a `put` or `get`, and an `exec`'s result, then travel directly between the executor and the agent over a private network. Nothing is stored on the server's disk.
- Identity rests on the agent's TLS 1.3 certificate (SHA-256 of its DER, the "pin") and a fresh 32-byte key per operation, whose SHA-256 the server passes to the agent.
- The listener accepts only the executor's address, is consumed by one request, and expires after 20 s. The agent checks its authority every 3 s.

**Who offers it** (sst-test-deploy at f06de28, 2026-12-16):
- **The Linux ConfigAgent only.** 1.2.0.112 is built from f96d51f, which contains the 115 code (`git merge-base --is-ancestor 024d9b2 f96d51f`).
- **Not the Windows ConfigAgent.** Requested in the server inbox, 20261216T152642….
- **Not MIND's own Effector agent.** Requested at EFF, `EFF/2026-12-16T…-MOB-direct-v1-in-minds-effector-agent.md` on internal-dev-messages.

**Enabling it on an endpoint** (the owner's act):
- Put `direct-lan.json` beside the agent executable, mode 0600, never group- or world-writable: `{"address":"<the endpoint's private IPv4>","port":<1024..65535>,"firewall":"preconfigured"}`. The agent re-reads it, so no restart is needed.
- On its next heartbeat the agent logs `LAN certificate SHA-256 <pin>` and advertises `direct` in `GET /api/v1/endpoints?id=…`.
- The pin changes when the agent restarts.

## The test, 2026-12-16

| Item | Value |
|---|---|
| Endpoint | `orangepi4pro_99c3862f570b`, Ubuntu on the Orange Pi 4 Pro (A733), ConfigAgent 1.2.0.112, `eth0` 192.168.2.224/24, no firewall (`iptables -P INPUT ACCEPT`, no ufw) |
| Config | `/opt/ConfigAgent/direct-lan.json` = `{"address":"192.168.2.224","port":46171,"firewall":"preconfigured"}`, 0600 root |
| Pin | read from the board's `/opt/ConfigAgent/agent.log` at 15:49:08 UTC. It equalled the advertised `certificate_sha256`; `authenticated` was false (hesere does not authenticate agent heartbeats) |
| Executor | LEG9 (WSL, mirrored networking), source 192.168.2.211, with `build/direct_lan.py` from sst-test-deploy |

| Run | Result |
|---|---|
| `exec "uname -srm; hostname; date -u +%T"` | `Linux 5.15.147-sun60iw2 aarch64`; 2.5 s wall, including the server's admission |
| `put` 100 MiB of random bytes to `/opt/ConfigAgent/transfers/` | 13.6 s wall (about 7.7 MB/s) |
| `get` of the same file back | 13.4 s wall; SHA-256 equal to the original (`304f4bf9fa39fbfc…`) |
| A wrong `--pin` | refused by the client before any connection: "confirm --pin from the agent's local LAN certificate log" |

**Limits of this test:**
- The pin was read through the server's own `exec` channel, so it is not independent of the server, as the doc recommends for production.
- The speed is one sample on LEG9's path. Its LAN link (likely Wi-Fi on the Windows side) was not measured separately.
- Paths follow the endpoint's transfer roots (`/opt/ConfigAgent/tools`, `/opt/ConfigAgent/transfers`).
- The executor needs the server's API key file (`SST_DEPLOY_TOKEN_FILE`). The key goes only to the server over HTTPS, never to the LAN peer.

## Use for MIND's work

On the A733 bench this replaces staging images through the server's artifact store, which filled the server's disk on 2026-12-16 with 110 MB images. SSH remains the other path.
