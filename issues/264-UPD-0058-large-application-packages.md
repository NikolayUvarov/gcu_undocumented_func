# 264-UPD-0058 — Large application packages: the manifest's and ZIP's bounds, helper lines, a streamed install, and where they live

**Type:** `apppkg`, `libmind` `zip`, the updater, with EFF's gateway · **Owner:** `UPD`, coordinating `EFF`, `KRN` and `STO` · **Priority:** P2 · **Status:** open (2026-12-12) · **Blocked by:** — · **Roadmap:** [264](264-ladybird-on-mind-core-a-port-kept-outside-the-os.md), [750-UPD-0019](750-UPD-0019-signed-application-packages.md) · **Constitution:** MC-3.11, MC-9.2, MC-9.4, MC-9.8, MC-12.4, MC-12.7

**Asked by:** DEV, 2026-12-11, for 264 · **Recorded:** 2026-12-12, numbered by the kernel session from `issues/requests-UPD.md`

## Problem

Ladybird's package is about 329 MB unpacked: `WebContent` alone is 94 MB, and there are more than 500 files. Four bounds in `main` refuse it.

1. **`apppkg`'s manifest:** `MIND-APP-MANIFEST 1` holds at most `FILES_MAX = 256` files and `MANIFEST_MAX` = 64 KiB. It has no line that names the helper programs a package's program may start.
2. **`mind::zip`'s limits:** 256 entries, 64 MiB an entry and 256 MiB in all.
3. **The gateway's buffer:** `effector_gw` reads the whole `.incoming.zip` into its 16 MiB heap, so it refuses an archive over 8 MiB (750-EFF-0008).
4. **The boot volume's room:** the FAT16 boot volume is 504 MiB and holds both boot slots, so it cannot hold such a package and its previous version.

## Plan

1. **`MIND-APP-MANIFEST 2`** replaces version 1, and version 1 is refused with a message naming it (AGENTS.md section 3: no compatibility code before the first release).
   - The bounds rise, for example to 4096 files and a 512 KiB manifest.
   - `helper` lines name the programs that 264-KRN-0358 may start. They describe and never grant (MC-3.11).
2. **Separate limits for a verified application package** in `mind::zip`, for example 4096 entries, 256 MiB an entry and 512 MiB in all. The default limits stay small.
3. **A streamed check and extraction,** so that no process holds the archive whole. This includes EFF's `package-begin`. When the work starts, that part goes to `requests-EFF.md`.
4. **Large packages live in `storefs`** or on a data partition, not on the FAT16 boot volume. When the work starts, STO's part goes to `requests-STO.md`.

## Acceptance criteria

- [ ] Host tests:
  - a manifest of version 2 at its bounds is read;
  - version 1 is refused with its name;
  - a `helper` line naming a file that the package does not hold is refused.
- [ ] A QEMU test installs a package larger than 16 MiB through the gateway without reading it whole.

## Related

- [750-UPD-0019](750-UPD-0019-signed-application-packages.md), 750-EFF-0008.
- [264-KRN-0358](264-KRN-0358-a-packages-own-helper-programs.md).
