# 264-KRN-0357 — More mappings per task, private copy-on-write file mappings, and page protections under W^X

**Type:** kernel, ABI · **Owner:** `KRN` · **Priority:** P2 · **Status:** open (2026-12-12) · **Blocked by:** — · **Roadmap:** [264](264-ladybird-on-mind-core-a-port-kept-outside-the-os.md), [650](650-building-on-the-target.md) · **Constitution:** MC-3.3, MC-3.13, MC-5.1, MC-12.4

**Asked by:** DEV, 2026-12-11, part 3 · **Recorded:** 2026-12-12, numbered by the kernel session from `issues/requests-KRN.md`

## Problem

- `common/abi.rs` bounds a task's heap blocks at `HEAP_MAX_BLOCKS = 64`. Allocators that map often (LibJS's, Skia's) need far more.
- No private file mapping exists: a mapping of a file's pages in which a write makes a private copy (`MAP_PRIVATE`).
- A mapping's protection cannot be changed after it is made. Guard pages (`PROT_NONE`) and `PROT_READ`/`PROT_WRITE` changes are missing.

## Plan

1. **A higher bound on a task's mappings,** each one charged to the task's quota, so that the bound protects the kernel and not the task's neighbours (MC-3.13).
2. **Private file mappings, copy-on-write:** pages are read from a file the task may read, shared until written, and copied on the first write.
3. **Protection changes:** none, read, or read-write for data; read-execute for code; never writable and executable at once (W^X).
4. **The ABI version goes up,** with the transition stated (MC-12.4).

## Acceptance criteria

- [ ] A QEMU test on x86 and aarch64 that:
  - maps several hundred regions;
  - writes a private copy of a file's page while the file stays unchanged;
  - faults on a guard page;
  - is refused a writable-and-executable change.
- [ ] The heap and isolation suites pass.

## Related

- [262-KRN-0356](262-KRN-0356-large-images-shared-and-in-pieces.md): large images.
