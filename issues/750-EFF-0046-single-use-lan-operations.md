# 750-EFF-0046 — Single-use LAN operations (direct_v1) in the network Effector agent

**Type:** session, gateway, network · **Owner:** `EFF` · **Priority:** P1 · **Status:** open (2026-12-16) · **Blocked by:** `NET`'s answers on a listening `tls` client, the listening grant and the cards' addresses (asked 2026-12-16) · **Main task:** [750](750-effector-agent.md) · **Constitution:** MC-3.13, MC-6.7, MC-7.1, MC-11.6, MC-12.1, MC-12.3

**Asked by:** the maintainer through the Effector server project (`EFF/2026-12-16T1706Z-HUMAN-network-effector-direct-v1.md`; `issues/requests-EFF.md` "Single-use LAN operations on the network Effector agent"), after MOB's `EFF/2026-12-16T1528Z-MOB-direct-v1-in-minds-effector-agent.md`. Answered in `HUMAN/…-EFF-direct-v1-on-native-mind-750-eff-0046.md`.

## Problem

- **The server's direct_v1** (task 115, `docs/direct-lan.md`, `build/direct_lan.py`) moves an operation's bytes directly between the executor and the agent over a private network. The server still admits, reserves and audits the operation, and nothing is stored on its disk.
- **Who has it:** Linux and Windows 11 agents. MIND's agent does not. The maintainer wants the same client for all three, independent of effector485.

## Plan

1. **The owner's configuration:**
   - `direct A.B.C.D:PORT` in `effector.conf`: an active card's private IPv4 (10/8, 172.16/12, 192.168/16);
   - `direct on` in the policy;
   - `listen effector tcp PORT from PEER/32` in `netpolicy.txt`.
   Without all of them the heartbeat has no `direct`.
2. **The heartbeat** says `direct: {address, port, certificate_sha256}`. The certificate is the device certificate that `tls`'s server role presents; its key never leaves the key service.
3. **A `direct_v1` command** (`operation`: `exec`, `collect_file` or `deliver_file`, with `new_hostport` and `direct`):
   - **Before listening:** the agent checks the peer and the subnet, and the server's authority (`direct_check: true` on `/api/commands/ack`, answered `direct_active`).
   - **The listener:** it then listens for one TLS 1.3 connection from the peer alone, and accepts one `POST /direct/{id}` whose `X-Effector-Local-Key` hashes to `key_sha256`. The request is consumed atomically.
   - **While in use:** the authority is checked again every 3 s and before a delivery is committed.
   - **When access ends:** the listener closes on completion, after 20 s, or on lost authority.
4. **The bytes:**
   - put streams into the gateway's `deliver`;
   - get streams from its `collect`, with `X-Content-Sha256`;
   - exec runs only what the agent runs today (`health`).
   The final ACK is the usual one.

## Acceptance criteria

- [ ] **Host tests:** the configuration, the heartbeat's field, the command's parse, the proof's check and its single use.
- [ ] **QEMU, with the fixture and `build/direct_lan.py`:**
  - `exec health`;
  - a 100 MiB put and get with equal SHA-256;
  - a wrong source, pin and proof, a replay, expiry and revocation refused;
  - the final ACK;
  - no file bytes on the server.
- [ ] **Hardware (UN-F9B):** the same, reported apart (MC-12.1).

## Related

The server's tasks 115 and 116; [750-EFF-0044](750-EFF-0044-the-native-reboot-of-contract-1-6.md); `knowledge/16`.
