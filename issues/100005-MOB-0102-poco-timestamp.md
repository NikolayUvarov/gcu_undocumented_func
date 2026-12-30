# 100005-MOB-0102 — Reject a stale POCO channel timestamp before upload

**Type:** tooling · **Owner:** MOB · **Priority:** P1 · **Status:** in progress · **Blocked by:** — · **Roadmap:** H / 100005 · **Constitution:** MC-9.1, MC-12.1, MC-12.3

## Problem

On boot 211 A155 refused B156 after receiving 42,708,757 bytes. The
fresh staging tree had produced stable timestamp 1. The running updater
had already accepted 148. Neither a higher release version nor a correct
bundle signature checks this per-channel counter against the handset.

## Plan

Use the rings already checked by the POCO client. Reject a lower stable
counter before upload and on the second route check. Preserve handset
enforcement, the saved USB receipt, offline verification and resume.

## Acceptance criteria

- [ ] A lower counter stops before upload on a current ring and on a saved USB receipt.
- [ ] A later observation can still stop submission after upload.
- [ ] Test equality, forward progress, missing evidence and unrelated log sources.
- [ ] Document rebuilding from the preceding signed metadata and the handset result.

## Related

[Paired update](../issues-done/100005-MOB-0081-poco-effector-update.done),
[POCO client](../tools/jr510_uboot/README.md).
