# 000-KRN-0434 — A launch hashes the program's image while it holds the scheduler's lock

**Type:** kernel · **Owner:** `KRN` · **Priority:** P2 · **Status:** open (2026-12-23) · **Blocked by:** 264-KRN-0358, which brings 262-KRN-0356's shared images · **Roadmap:** A / 000 · **Constitution:** MC-6.3, MC-1.2, MC-12.1

**Found by:** KRN, reading `agy/264-KRN-0358-package-helpers` d37750a72 for its landing

## Problem

- Since 262-KRN-0356 the running instances of one program share its read-only segments. The kernel finds them by the SHA-256 of the program's file (`spawn_internal` in `kernel/src/scheduler.rs`).
- It hashes the whole file in software, holding the scheduler's lock. Until it is done, no CPU can switch tasks or finish a system call. `IMAGE_MAX` allows a file of 512 MiB.
- The branch's authors met it at boot: hashing about 25 MB of boot images held CPU 0 long enough that `netstack` missed a 500 ms deadline, in QEMU under TCG. Without it the start to `[INIT] READY` fell from about 2.3 s to 0.68 s (0e18a57ee's message). They took the boot images out of the hash. A program started from the disk is still hashed.
- **Not measured:** the time on real hardware. The slow boards, the H5's Cortex-A53 among them, are the ones to look at: an audio stream or a pointer waits for as long as the hash takes.

## Plan

1. **Measure:** the longest time the lock is held at a launch, for programs of about 0.1, 1 and 5 MB, on x86-64 and aarch64 in QEMU and on one slow board. `kbench` has the launch times already.
2. **Take the hash out of the lock.** The ways to weigh:
   - the loader gives the digest with the launch. It has read the file and checked it against the signed manifest, and it alone starts programs beside `init`. This changes `SPAWN`, so the ABI (MC-12.4);
   - the kernel hashes before it takes the lock, over the segments it has already copied to frames of its own, and looks for a match after. A launch that finds one gives its copy back.
3. The key of a shared image stays bound to the bytes that are mapped, in either way.

## The way chosen, 2026-12-24 (a plan, nothing is made yet)

Read at candidate afef9f622 of round 256. **The spawner names the image, and the kernel does not hash at all.**

- **Why not the kernel's own hash after the lock is let go.** Between the hash and the copy another CPU could revoke or write the memory, so the kernel would have to hold it or hash its own copy. Each launch would then make a copy of the read-only segments first, also when a running one is found.
- **`SPAWN` gets an image number:** 0 shares nothing. The kernel shares read-only segments between two children only if the same task spawned both with the same number and the segments have the same layout. A relocation that would change a shared byte is refused, as now.
- **What this trusts.** Only a holder of the spawn privilege can spawn, and it chooses the bytes its child runs already. A wrong number could give a child the read-only pages of another child of the same spawner and nothing more. So no one gains authority (MC-3.11), and SHA-256 leaves the kernel (MC-1.2).
- **The loader** gives out the numbers. It keeps the SHA-256 digests of the images it started that still run, each with its number, and compares whole digests. It hashes on its own time with `libmind`'s `sha256`, which uses the processor's instructions where it has them. For an installed package the check against the signed manifest has computed the digest already.
- **A worker** takes the number of the program it copies. Today each worker's start hashes the kept file again, since `worker_start` goes through the same `spawn_internal`.
- **`init`'s replaced services** pass 0. Boot images stay keyed by their index.
- **The ABI** gets a new version (MC-12.4). 000-KRN-0431 changes the same functions, so this starts after it is in `main`.

The copy of the segments stays under the lock, as before 262-KRN-0356. Step 1 measures it apart from the hash.

## Acceptance criteria

- [ ] The figures of step 1, recorded with their configurations.
- [ ] A launch holds the scheduler's lock no longer for a large file than for a small one, but for the copy of its writable segments. Shown by the same measurement.
- [ ] `ladybird_kernel`'s checks of shared images pass on both architectures, on 4 CPUs and on 1.

## Related

262-KRN-0356 (shared images), [000-KRN-0349](../issues-done/000-KRN-0349-a-programs-start-beside-another-gate-lane.done) (slow launches), [000-KRN-0433](000-KRN-0433-the-programs-request-words-in-the-loaders-list.md).
