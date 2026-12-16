# 750-NET-0124 — A `tls` client that may listen, but never offers the device certificate as a client

**Type:** service (`tls`), init · **Owner:** `NET` (KRN for `init`'s line) · **Priority:** P1 · **Status:** in progress · **Blocked by:** — · **Roadmap:** stage V / 750 · **Constitution:** MC-2.3, MC-3.1, MC-11.9

## Problem

EFF's request: `NET/2026-12-16T1711Z-EFF-a-lan-listener-for-the-effector-agent-750-eff-0046.md`, narrowed in `NET/2026-12-16T1905Z-EFF-the-cards-addresses-are-already-there-750-eff-0046.md`. It is for 750-EFF-0046, the Effector server's direct_v1 on native MIND.

- **What direct_v1 needs.** One TLS 1.3 connection on a private interface, for one admitted operation. The agent listens with the server role, which presents the device certificate, and the executor pins its SHA-256.
- **Why it fails now.** `init` lends `effector` a `tls` client badged `BADGE_TLS_NO_DEVICE`. `tls.wit` 2.0 refuses that badge both `client-certificate` and `listen`, because the server role presents the device. So the agent answers `direct_bind_failed`.
- **What must not change.** The agent must still never offer the device certificate as a client.

Points 2 and 3 of the request need nothing:
- The listening grant is the static policy line `listen effector tcp PORT from PEER/32`.
- The cards' addresses come from `socket.wit`'s `interfaces` and `cards`.

## Plan

NET's decision of 2026-12-16:
1. **A badge `BADGE_TLS_LISTEN`** (`mind::network`) that `tls` takes as: `listen` allowed, the server role presenting the device certificate; `client-certificate` refused (`denied`), as for `BADGE_TLS_NO_DEVICE`.
   - `tls.wit` stays 2.0. Its calls and wire are unchanged.
   - Its text names the badge and what each badge may do.
2. **`init` (KRN)** lends `effector` its `tls` client with `BADGE_TLS_LISTEN` instead of `BADGE_TLS_NO_DEVICE`. No other service's badge changes.
3. **The threat model** says that the Effector agent's listener presents the device certificate, to a peer the policy admits on one port.

## Acceptance criteria

1. **Host tests of `tls`'s badge rule:**
   - `BADGE_TLS_LISTEN` may listen and is refused `client-certificate`;
   - `BADGE_TLS_NO_DEVICE` is refused both;
   - an unbadged client keeps what it had.
2. **`services_host`:** `effector`'s `tls` client is badged `BADGE_TLS_LISTEN`.
3. **QEMU, the network and Effector groups unchanged.** EFF's direct_v1 check runs once 750-EFF-0046's branch has this.

## Related

- 750-EFF-0046.
- 110-NET-0069 (`tls.wit` 1.3's server role).
- 351-NET-0022 (`BADGE_TLS_NO_DEVICE`).
- `docs/profile/threat-model.md`.

## Progress (2026-12-16, NET)

On `claude/750-NET-0124-a-listening-tls-client`:
- **`libmind/src/network.rs`.** `BADGE_TLS_LISTEN` (2), and the rule as two functions:
  - `tls_client_certificate(badge)` holds for an unbadged client alone;
  - `tls_listen(badge)` holds unless the badge has `BADGE_TLS_NO_DEVICE`.
- **`tls`** asks those functions on `start` with `client-certificate` and on `listen`.
- **`init`** lends `effector` its `tls` client badged `BADGE_TLS_LISTEN`. Every other `BADGE_TLS_NO_DEVICE` copy is unchanged.
- **`idl/tls.wit`'s text** names the badge, and the bindings are regenerated (`scripts/mind_idl.py --check` passes).
- **`docs/profile/bootstrap.md`** says what `effector`'s client may do.

**Tested** in this session's container:
- `tests/tls_badges_host.rs`: 3 tests, passed;
- `tests/netpolicy_host.rs`: 6, passed;
- `tls` and `init` build for x86_64.
