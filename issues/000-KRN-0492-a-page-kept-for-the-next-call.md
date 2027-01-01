# 000-KRN-0492 — A thread keeps one wiped page for its next call

**Type:** improvement (`libmind`, the generated clients) · **Owner:** `KRN` (numbered by it, written by `DRV`: `DRV/2026-12-31T2307Z-KRN-what-a-call-costs-yes-0490-to-0492.md` on `internal-dev-messages`) · **Priority:** P2 · **Status:** in progress (2027-01-01) · **Blocked by:** 000-KRN-0491 · **Roadmap:** 000, 205 · **Constitution:** MC-1.8, MC-2.6, MC-3.6, MC-3.13, MC-12.1

## Problem

Every call that carries a buffer takes pages from the kernel, which zeroes them, and frees them after the reply, wiped by the client (000-KRN-0226). With 000-KRN-0490 and 0491 that is most of what a buffer still adds to a call: about 36000 of 51000 instructions are beyond a bare call's, and 12000 of them go into taking and freeing one page.

## What changes

- **`wire::buffer`** gives the generated clients their buffer. One of a single page is the page the thread kept from its last call, where there is one.
- **The whole page is wiped as the call ends,** on every way out of it, by stores the compiler may not drop. The server may have written anywhere in it, and nothing of the call lies there while the thread waits.
- **It is kept only if `CAP_REVOKE` and the drop of its capability were both accepted.** Then no CPU can use the server's mapping any more (MC-3.6). Otherwise it is freed as before, and the kernel keeps its frames back for as long as anybody may reach them.
- **One page a thread at most.** A second buffer at the same time is freed as before, and so is a longer one.
- **The wire format and the ABI stay.**

**The memory:** a program pays for one page a thread that ever made such a call, as long as the program lives; a thread that starts in an ended one's place takes its page over. In an image of today every service has one thread, but for `link` with two. 205-NET-0146 gives `netstack` one more for each card and `wlan` one, and those make calls of words alone, which need no page. So it is 4 KiB a service at most, and none for a service that calls nobody with a buffer.

## Measured

The tables of [000-KRN-0490](000-KRN-0490-select-looks-at-ready-tasks-in-one-pass.md) have this change in a column of its own. A call that sends a frame costs 39230 instructions with it and 50882 without. On the A733 such a call takes 79 to 80 µs, with 000-KRN-0490 and 0491 alone 111, and 204 before all three.

## Acceptance criteria

- [x] Host tests (`tests/idl_host.rs`): the page of the call before, wiped to its end before the next call and not by it; two buffers at once; a page whose revocation or drop was refused is not kept; two threads do not share one.
- [x] QEMU x86-64, `isolation` on 4 CPUs and on 1 (2027-01-01): a program calls two servers in turn, 500 calls, all but the first in one page. Neither server finds a byte past its request, though the server before had filled the page. The mapping one of them keeps of its own call reads zeros while the page is lent to the other (`tests/keptpage_stub`).
- [x] QEMU x86-64: `heap`, `smp`, `services`, `syscalls`, with `busy` and `ladybird_kernel`, on 4 CPUs and on 1; `vfs`, `store`, `audio`, `net` and `slowradio` on 4 (LEG9, QEMU 8.2.2, 2027-01-01). One check was skipped, a download over SFTP, for want of an `sshd` on the host.
- [ ] QEMU aarch64: the gate's groups.
- [x] The A733: the call's cost (above).

## Related

[000-KRN-0490](000-KRN-0490-select-looks-at-ready-tasks-in-one-pass.md), [000-KRN-0491](000-KRN-0491-a-capability-table-counts-its-memory.md), 000-KRN-0226 (the wipe), 100004-KRN-0327 (what a map and a free cost on aarch64).
