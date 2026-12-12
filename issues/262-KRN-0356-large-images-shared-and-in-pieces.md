# 262-KRN-0356 — Large images, step 2: frames in pieces, read-only segments shared, `.mind_request` found in any ELF

**Type:** kernel, loader, ABI · **Owner:** `KRN` · **Priority:** P2 · **Status:** open (2026-12-12) · **Blocked by:** — · **Roadmap:** [262](262-model-runtime-on-the-machines-full-hardware.md), [264](264-ladybird-on-mind-core-a-port-kept-outside-the-os.md), [650](650-building-on-the-target.md) · **Constitution:** MC-3.3, MC-3.13, MC-5.1, MC-12.4

**Asked by:** APP, 2026-11-27 (step 2 of 262-KRN-0292); DEV, 2026-12-11, part 3 · **Recorded:** 2026-12-12, numbered by the kernel session from `issues/requests-KRN.md`

## Problem

[262-KRN-0292](262-KRN-0292-programs-larger-than-8-mib.md)'s step 1 takes an image of up to 512 MiB. Three limits remain:

- **One contiguous run.** Each image is loaded into contiguous frames. A 94 MB `WebContent` then needs 94 MB of contiguous memory, which a long-running machine may not have.
- **No sharing.** Each instance copies the whole image. A browser runs one content process per site, so each site costs 94 MB.
- **`.mind_request` can be missed.** The loader and `libmind::process::section` look for `.mind_request` in the first 64 section headers only. Large C++ and LLVM images have more.

## Plan

1. **Pages from anywhere:** an image's segments are backed by frames taken one at a time, or in runs, as the heap's are.
2. **Read-only segments are shared** between instances of one file, identified by its content hash. Their frames are counted once, freed with the last instance, and never writable (W^X stays).
   - The quota decides who pays: the first instance, or each instance its share. This task chooses and says which (MC-3.13).
3. **`.mind_request` is found through a program header** (a note), so that the section count does not matter. A request that is present and malformed is refused, as now. The ABI version goes up if the header's form changes.

## Acceptance criteria

- [ ] An image larger than the largest contiguous free run starts (a QEMU test with fragmented memory).
- [ ] Two instances of one large program use the read-only frames once (the memory report shows it), and a write to them faults.
- [ ] An ELF with more than 64 sections has its `.mind_request` honoured.

## Related

- [262-KRN-0292](262-KRN-0292-programs-larger-than-8-mib.md): step 1, `IMAGE_MAX`.
- [264-KRN-0357](264-KRN-0357-more-mappings-private-file-mappings-and-protections.md): the other mapping requests.
