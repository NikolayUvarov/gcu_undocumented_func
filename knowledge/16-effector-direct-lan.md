# Effector's direct LAN access (direct_v1) for MIND's bench machines

**Status:** tested once on one Linux endpoint (2026-12-16), and MIND's own agent in QEMU only (2026-12-16, 750-EFF-0046). Each fact below holds for its stated configuration only (MC-12.1). Revised 2026-12-17.

## What it is

The Effector server (project sst-test-deploy, its task 115) gives single-use LAN access, documented in `docs/direct-lan.md` and the server's `/ahelp`, section "Single-use LAN access".
- The server admits the operation as usual: the owner's policy, a reservation if one is held, and the audit.
- The bytes of a `put` or `get`, and an `exec`'s result, then travel directly between the executor and the agent over a private network. Nothing is stored on the server's disk.
- Identity rests on the agent's TLS 1.3 certificate (SHA-256 of its DER, the "pin") and a fresh 32-byte key per operation, whose SHA-256 the server passes to the agent.
- The listener accepts only the executor's address, is consumed by one request, and expires after 20 s. The agent checks its authority every 3 s.

**Who offers it** (sst-test-deploy at f06de28; MIND at `fdf02a263`; 2026-12-17):
- **The Linux ConfigAgent only.** 1.2.0.112 is built from f96d51f, which contains the 115 code (`git merge-base --is-ancestor 024d9b2 f96d51f`).
- **Not the Windows ConfigAgent.** Requested in the server inbox, 20261216T152642….
- **MIND's own Effector agent, since `fdf02a263`** (750-EFF-0046, landed 2026-12-16). Tested in QEMU only (below); not yet on a board.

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

## MIND's own agent in QEMU, 2026-12-16

The code: `effector/src/direct.rs` and `effector/src/direct_op.rs` at `fdf02a263`; the contract as the agent keeps it: [docs/effector/protocol.md](../docs/effector/protocol.md), section "Single-use LAN operations".

**How a MIND machine enables it** (the owner's act, all three needed):
- `direct A.B.C.D:PORT` in `data/effector/effector.conf`: a private IPv4 of the machine, a port of 1024 or more;
- `direct on` in the policy (`effector.wit` 2.3's `direct-allowed`), with the `deliver` and `collect` roots and `max-bytes` the files need (at most 1 GiB, `direct::BYTES_MAX`);
- a `listen effector tcp PORT from <executor's net>` line in `netpolicy.txt`. The agent's `tls` client may listen but may not sign in as the device (750-NET-0124's `BADGE_TLS_LISTEN`).

The pin is the SHA-256 of the device certificate's DER (`tls cert` prints its PEM). That certificate comes from the key service (`tls/src/device.rs`), not from the agent, so by the code an agent's restart keeps the pin, unlike the Linux ConfigAgent's. Whether it survives a reboot depends on the key service's store; not tested.

**The run.** `tests/qemu_smoke.py --suites effector-direct` (`effector_direct_suite`):
- the fixture `tests/effector_server.py` stands in for the server: `queue_direct`, `revoke_direct`, the `direct_check` ACK;
- the client has `build/direct_lan.py`'s shape: TLS 1.3, the leaf pinned before anything is sent, `POST /direct/{id}` with `X-Effector-Local-Key`;
- QEMU's user network forwards a host port to the guest's 10.0.2.15:46171, so the peer the guest sees is 10.0.2.2;
- host LEG9 (WSL2), QEMU under TCG, `-cpu qemu64,+rdrand` (x86_64) or `-cpu max` (aarch64).

| Check | x86_64 | aarch64 |
|---|---|---|
| The heartbeat's offer: `{"address":"10.0.2.15","port":46171,"certificate_sha256":<pin>}` | yes | yes |
| `exec health`, answered `healthy: up …`; the server's ACK has the same stdout | yes | yes |
| The same key again: no listener (consumed by its one request) | refused | refused |
| 100 MiB `deliver_file` then `collect_file`, SHA-256 equal, `X-Content-Sha256` given | 314 s put, 308 s get | 78 s put, 88 s get |
| None of the file's bytes in the fixture's uploads or files | yes | yes |
| A wrong key: `403`; with no right one within 20 s, the ACK says `direct_unreachable_or_firewall` | yes | yes |
| Revoked by the server before the request: the 3 s check ends it, `direct_cancelled_or_expired` | yes | yes |

**Limits of this run:**
- QEMU's user network and TCG, one sample each, host load not recorded. The speeds say nothing about a board's LAN (MC-12.1). Why x86_64 was four times slower than aarch64 here was not investigated.
- The fixture is not the Effector server: the server's admission, reservation and audit were not exercised.
- The listener's refusals of a wrong source and of a wrong pin are covered by host tests (`tests/effector_direct_host.rs`), not by this run.

**A negative result on the way.** The first 100 MiB runs aborted operations whose authority was still valid. The agent's 3 s authority check (a `direct_check` ACK) went out on the kept HTTP connection to the server, which the server side had closed during the long transfer; the request got no answer, and the agent took that as "not active". The fix (in `fdf02a263`): one retry on a new connection when the request gets no answer at all. A server's explicit "not active" still ends the operation at once.

## Use for MIND's work

On the A733 bench this replaces staging images through the server's artifact store, which filled the server's disk on 2026-12-16 with 110 MB images. SSH remains the other path.
