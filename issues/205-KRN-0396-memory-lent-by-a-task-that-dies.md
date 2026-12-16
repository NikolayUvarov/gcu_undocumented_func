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

## Progress (2026-12-16, KRN)

**The survey (step 1).** These are the places that share memory (`MEM_SHARE`) outside the tests. None lends pages that are meant to outlive the lender:
- **The loader** shares an ELF image for a spawn. The kernel copies the image at the spawn, and the loader drops its capability right after.
- **`windows`** owns every surface and lends it to the program and to the manager. If `windows` ends, both views are taken back, which is a restart's meaning.
- **Call buffers.** IDL calls, `block`, `usb` and `audio` lend a client's buffer to a service. A service whose client died reads zeros.
- **Workers.** `nn_pool` and the Effector agent's workers get their owner's pages. Workers serve their owner and end with it.
- **The rest.** `ping`, `memtest`, `netstack`, `netcheck`, `camera` and `bench` lend only for as long as they run.

Memory meant to outlive its lender already has its own call, `MEM_DETACH`, and a detached object is not the lender's heap any more.

**The change (step 2),** on `claude/205-KRN-0396-leases-of-an-ended-owner`:
- **What the reaper does.** When it frees a task that ended, it looks at each block of that task's own heap that another task still reaches. For each such block, `revoke_lent` in `kernel/src/scheduler.rs` does the following:
  - It removes every capability to the block from every task's table and from a send in flight.
  - Through `Heap::revoke_range` in `kernel/src/user_heap.rs`, it turns every mapping of the block in another task into that task's own zeroed pages. This is the same step `CAP_REVOKE` takes, charged the same way.
  - If a CPU still runs a borrower, that CPU's flush is marked, and the block is kept as an orphan with no payer until the CPU has switched away. Only then is it freed.
- **What it costs.** It runs in the reaper's pass under the lock. The scan of the tasks is the one the reaper already made for each block (`referenced`), and the work is done only for a block that is found lent.
- **The docs (step 3).** `docs/api` (`MEM_SHARE`, `CAP_REVOKE`) and `docs/profile` state the rule. ABI 48 is set when main's ABI is known after round 243.

**The test.** The isolation suite's case `L` (`tests/isolation_app.rs`, child mode 11), on x86:
- The owner lends a page to a child and ends.
- The child, which keeps reading the page, then reads zeros of its own and finds its slot empty.
- The shell's `free` shows no memory object held while the child still runs.

**Tested** on the branch at 7ebb65154, with main merged, ABI 48 and the budget raise: this session's container, QEMU under TCG, x86-64.
- **4 CPUs:** isolation, heap, services and memory, all passed.
- **1 CPU:** smp, isolation, heap and services, all passed.
- **The case `L` itself:**
  - The owner printed `THE OWNER ENDS WITH ITS LEASE LENT`.
  - The child's log read `OWNER ENDED: ITS LEASE READS ZEROS OF ITS OWN, ITS SLOT EMPTY`.
  - `free` showed `OBJECTS=0` while the child still ran.
- **The kernel** builds for x86_64, aarch64 and wasm64.
- **Not run here:** the aarch64 suites and the rest of the x86 suites. The landing gate runs every group.
