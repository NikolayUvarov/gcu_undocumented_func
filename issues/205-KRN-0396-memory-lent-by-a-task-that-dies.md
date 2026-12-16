# 205-KRN-0396 — Memory lent by a task that dies: its leases are revoked, as `CAP_REVOKE` would

**Type:** kernel, ABI · **Owner:** `KRN` · **Priority:** P2 · **Status:** open · **Blocked by:** — · **Roadmap:** H / [205](205-aarch64-boards.md) · **Constitution:** MC-3.5, MC-3.6, MC-3.13, MC-12.3, MC-12.4

## Problem

APP's request (`issues/requests-KRN.md`, "Leases of a killed owner", 2026-12-16, for [205-APP-0195](205-APP-0195-the-native-recorders-integration-checks.md) step 2).
- APP's example `lend` shares 64 KiB and lends a read-only child to a program it started. It takes the child back with `ipc::revoke`, after which the borrower reads zeros (ABI 17). Then it lends the pages again, and the owner is killed by the shell.
- After the kill, the borrower gets `Peer` on its next call, but its slot still holds the lease and its mapping still reads the owner's last bytes. This was seen in QEMU (TCG), x86-64, 4 CPUs.
- So a kill takes back nothing an owner lent. The owner cannot take its pages back itself either, since a kill gives it no notice.
- MC-3.5 asks that the lifetime and revocation of each kind of authority be defined. For memory lent by a task that ends, nothing defines them.

## Plan

KRN's rule (2026-12-16):
- **What a death does.** When a task ends, by its own exit or a kill, the kernel revokes the memory capabilities derived from its memory, as `CAP_REVOKE` on each would:
  - each borrower keeps its range, read as a zeroed page of its own;
  - its slot is emptied;
  - the pages go back to the pool once nothing maps them.
- **Why this rule.**
  - It is what an owner gets from `CAP_REVOKE` today.
  - A dead task's pages are not held by others past its end, so the budget has its payer (MC-3.13).
  - A service's restart then begins from revoked rights, as recovery asks.

Steps:
1. **A survey first.** Find every place where lent memory is meant to outlive its lender: `init`, the loader, the compositor, `libmind`'s launcher. Any such place moves the pages explicitly instead.
2. **The change.** The kernel change, with its ABI version and note (MC-12.4), in `docs/api` (Memory, Capabilities).
3. **The docs.** They state the rule (MC-3.5, MC-3.6), with how completion is observed.

Until it lands, today's behaviour stands as observed, not as a guarantee: APP's `lend_check` asserts it, so the change shows. APP turns that check around in the same round.

## Acceptance criteria

- A host or QEMU test: a borrower of a killed owner reads zeros and its slot is empty; the frames return to the pool.
- The isolation, memory and services suites pass on 4 CPUs and 1 CPU.

## Related

[205-APP-0195](205-APP-0195-the-native-recorders-integration-checks.md), 000-KRN-0152 (ABI 17), 000-KRN-0104 (revocation in steps).
