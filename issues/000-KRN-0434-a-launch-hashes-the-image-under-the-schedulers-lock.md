# 000-KRN-0434 — A launch hashes the program's image while it holds the scheduler's lock

**Type:** kernel · **Owner:** `KRN` · **Priority:** P2 · **Status:** in progress (2026-12-24) · **Blocked by:** 264-KRN-0358, which brings 262-KRN-0356's shared images · **Roadmap:** A / 000 · **Constitution:** MC-6.3, MC-1.2, MC-12.1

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

## The way chosen, 2026-12-24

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
- [x] A launch holds the scheduler's lock no longer for a large file than for a small one, but for the copy of its writable segments. Shown by the same measurement.
- [x] `ladybird_kernel`'s checks of shared images pass on both architectures, on 4 CPUs and on 1.

## Progress, 2026-12-24

Made on `claude/000-KRN-0434-the-image-named-by-its-spawner`, on 000-KRN-0431 and 000-KRN-0433:

- **ABI 57** (56 is 000-KRN-0430's)**:** `SPAWN`'s `arg2` is the name's length with the image number above it. The kernel keeps shared segments by (spawner's PID, number), boot images by (0, index), and an image with the number 0 by its own PID.
- **The layout is compared** before segments are shared: an image whose read-only segments lie elsewhere than those kept under its number is refused with `ERR_INVALID`.
- **A worker** shares by the key of its program, without a look at the kept file.
- **`common/images.rs`** in the loader: the last 64 contents it started, each with a number that is never given twice. `tests/images_host.rs` has 4 tests. The digest of an installed package's file is its manifest's, which the file was just checked against.
- **SHA-256 left the kernel.** With 0430 merged it has 9,914 lines, of a budget of 9,915.

**The lock's hold at a launch**, from a line added to both kernels for this measurement. x86-64, QEMU 8.2.2 under TCG, 4 CPUs, this session's container; one program without a screen, its file padded with zeros; 5 launches each, the median and the longest:

| File | Before (2e4f5ccce) | After (c8714ea94) |
|---|---|---|
| 1 MB | 24.7 ms, 39.9 ms | 1.0 ms, 1.1 ms |
| 5 MB | 113.9 ms, 206.4 ms | 0.9 ms, 1.0 ms |

- The file as it is (86 KB) took 0.6 to 23 ms in both kernels, by what ran before it. The longer times come when a program that was just killed is started again. Not explained: under TCG a write to a page that held translated code is slow, which would fit.
- **A program with a screen** (`view`) holds the lock for 15 to 27 ms: its 4 MB screen is zeroed there. That is not this task's.

**A wrong number does no harm.** With a loader changed to give every image the number 1, `app`, `view` and `top` were refused while `clock` ran, with no fault, and a second `clock` shared its segments. Once both had ended, `app` started.

**Passed at c8714ea94** (acc1): aarch64 "programs, shell and four CPUs", `ladybird_kernel` with its shared images on 4 CPUs among its suites, and "boot and fault containment".

**Passed at 81fda2cf0** (2026-12-24, with 000-KRN-0430 at 604e43cf1 and 000-KRN-0433 merged, QEMU under TCG):

| Where | What |
|---|---|
| x32-128 | "host tests" whole (2,639 s), "host tests, crates", "NRL checks" |
| acc-1, aarch64 | "programs, shell and four CPUs" (679 s), "boot and fault containment" (178 s), "tools" (376 s); `ladybird_kernel` on 1 CPU, run by itself |
| this session's container, x86-64 | "scheduling, isolation, heap" (286 s), "one CPU" (313 s), "services, storage, audio" (1,660 s), "the window manager" (1,335 s) |

**Merged with 000-KRN-0430:** a runtime (`SPAWN_RUNTIME`) is the task's own pages, so the image number names the program's image alone.

**The lock's hold on aarch64** (acc-1, QEMU 8.2.2 under TCG, 4 CPUs, 2026-12-24; both kernels with the same marks added; `main` 13f6ae31f and 81fda2cf0 started in turn, three boots each, 33 launches a boot). The step that holds the digest, median over a boot, the same to 1 % in all three:

| File | `main` | 0434 |
|---|---|---|
| 102 KB, no screen | 1.55 ms | 0.01 ms |
| 160 KB, with a screen | 2.4 ms | 0.01 ms |
| 1 MB (the first file with zeros after it) | 15.0 ms | 0.01 ms |
| 5 MB | 74.9 ms | 0.01 ms |

- **The other steps are the same in both:** the copies, the relocation and the cache maintenance take 0.4 to 1.0 ms together.
- **A whole launch** of the 102 KB program held the lock for 0.7 ms after a program of other contents, against 2.3 ms on `main`. The 5 MB file took 0.7 ms, against 75 ms.
- **What ran before costs time in both kernels.** After its own like the 102 KB program took 5.7 ms on `main`, and 3.0 ms on 0434 in two boots and 9.4 ms in the third. After `view`, which has a screen, it took 12 ms and 10 to 11 ms. The time goes after the marks: the address space, the stack, the screen. It is not explained, and is not this change's.
- **A first, single boot of each** had shown the 102 KB program slower on 0434, 36 ms against 12. Three boots each did not show it again.

**Left:** the lock's hold on a slow board (MOB: the H5).

**Landed in round 258** (`main` e586c2da8828, 2026-12-25; gate `r258` of 71a9ab02d138, all 57 groups). The figure on a slow board is asked of MOB.

## Related

262-KRN-0356 (shared images), [000-KRN-0349](../issues-done/000-KRN-0349-a-programs-start-beside-another-gate-lane.done) (slow launches), [000-KRN-0433](../issues-done/000-KRN-0433-the-programs-request-words-in-the-loaders-list.done).
