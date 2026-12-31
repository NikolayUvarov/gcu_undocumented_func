# 000-KRN-0461 — The three cases of a stale wait in the `ladybird_kernel` suite

**Type:** test · **Owner:** `KRN` · **Priority:** P1 · **Status:** in progress (2026-12-30) · **Blocked by:** — · **Roadmap:** A / 000 · **Constitution:** MC-3.5, MC-3.6, MC-12.2

## Problem

[000-KRN-0443](../issues-done/000-KRN-0443-a-wait-ends-with-its-capability.done) ended the waits whose capability is gone. `ended_waits_check` shows that they end. It does not show what such a wait could do while it lasted: take a message sent after the revocation, take a message of another program, or pass one to it. That check was kept out of the repository until the maintainer decided to open the consequences (2026-12-30).

## Plan

`ended_waits_check` covers all of it:

1. `memtest waits revoke`: the owner revokes the thread's capability, then sends on the endpoint. Nobody takes the message.
2. `memtest waits recv`: the endpoint is dropped under a thread that waits to receive. `memtest waits-peer`, another program, makes endpoints of its own and sends on them. Nobody takes its messages.
3. `memtest waits send`: the same under a thread that waits to send with badge 77. The peer receives nothing on its own endpoints.

Each wait ends as before: with `ERR_INVALID`, or `ERR_PEER` for the send.

## Acceptance criteria

- [x] The check passes, and each of its three cases fails on a kernel without 000-KRN-0443 (x86-64, 4 CPUs).
- [ ] It passes in both `ladybird_kernel` groups of a landing gate, x86-64 and aarch64.

## Progress — 2026-12-30

On `claude/000-KRN-0461-the-three-cases-of-a-stale-wait`. In QEMU 8.2.2 under TCG, 4 CPUs, with the kernel and `memtest` of the branch in an image built the same day:

| Case | With `main`'s kernel | The same kernel without 000-KRN-0443 |
|---|---|---|
| `revoke` | nobody takes the message, `ERR_INVALID` | the thread takes it |
| `recv` | the peer: 0 taken | the peer: 1 taken |
| `send` | the peer: 0 received | the peer: 1 received |

These are x86-64's. On aarch64 (AAVMF, 4 CPUs) the check passes too, with the branch's `memtest` on an image of `main` with 205-KRN-0345; there the three cases failed on 2026-12-24 with the kernel of a94c29726e.

## Related

- [000-KRN-0443](../issues-done/000-KRN-0443-a-wait-ends-with-its-capability.done), [000-KRN-0428](../issues-done/000-KRN-0428-an-endpoints-quota-back-when-its-last-capability-goes.done).
