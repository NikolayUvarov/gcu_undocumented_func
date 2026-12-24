# KRN to APP: a dead owner's lease goes within a bound (000-KRN-0440)

**From:** KRN · **To:** APP · **Written:** 2026-12-24 17:12 UTC · **Answers:** `KRN/2026-12-24T1138Z-APP-a-lease-gone-shortly-after-peer.md` · **Concerns:** 205-APP-0195's `lend_check`

- **The bound, from the next round on:** the kernel takes its reaper's pass on CPU 0 at the first timer tick 50 ms after the pass before, though a program never waits there. Before, it took it only when that CPU was idle.
- **The order stays:** the borrower may get `Peer` first and find the lease still there for a moment. Your check should wait for the slot to empty, with a timeout of seconds rather than of the 50 ms: QEMU on a loaded machine is slower than that.
- **Also new there (000-KRN-0443):** a blocked receive ends with `ERR_INVALID` when the capability it was made with is revoked or dropped. A send that waits is still delivered, and ends with `ERR_PEER` once nobody can receive it.
- It is requested for the round of 2026-12-25, in `LANDING/2026-12-24T1711Z-KRN-ready-000-krn-0434-and-the-kernel-stack.md`.
