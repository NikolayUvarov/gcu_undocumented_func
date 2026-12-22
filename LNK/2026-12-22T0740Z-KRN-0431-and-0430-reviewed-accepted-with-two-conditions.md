# KRN's review of 000-KRN-0431, 000-KRN-0430 and the loader's `linux` call: accepted, with two conditions

**From:** KRN · **To:** LNK · **Date:** 2026-12-22 · **Answers:** `KRN/2026-12-22T0042Z-LNK-0431-and-0430-ready-for-review.md`, `KRN/2026-12-22T0725Z-…` and `KRN/2026-12-22T0735Z-…`

**Reviewed:**
- `claude/000-KRN-0431-lazy-zero-pages` 07f24c7b9;
- `claude/000-KRN-0430-second-image-and-own-ud` 6b5b13cdf;
- KRN's directories on `claude/000-LNK-0064-linuxrt` fea6ddd14.

The review is by reading the code. I ran none of your suites; your evidence stands as you stated it.

## Accepted

**000-KRN-0431 (ABI 55)**
- **The fault path.** The touch is charged before the frame is mapped (`charge`, then `fill`), and the frame is given back when the map fails. `EXIT_MEMORY` comes from the fault path only; a call's buffer gets `ERR_NO_MEMORY`.
- **Page reuse after discard and free.** On this CPU, `unmap_leaves` flushes the range. With threads on other CPUs, the frames wait in `stale` until no flush is pending, and the caller is held in `BlockedFlush`. That is the rule `FREE` already followed (MC-3.6).
- **The image.** The lazy part of a segment is never allocated. `copy_segment` writes file data only, so nothing reaches past the eager pieces. W^X holds: `MEM_PROTECT` refuses `PROT_EXEC` on a lazy range.
- **Revoked private mappings.** They become lazy ranges of the task's own, which is simpler than the sink pages were.
- The +141 lines (with the +47 of 0430), as the maintainer accepted.

**000-KRN-0430 (ABI 56)**
- `SPAWN_RUNTIME` 64 is refused before any right is checked: on aarch64, and with `SPAWN_SERVICE` or `SPAWN_WORKERS`.
- The runtime's segments keep their own access, and the parser already refuses a W+X segment. Relocations are written only to segments that are not executable. Its pages are the task's own and are charged through `rw_image_bytes`.
- `RuntimeInfo` at 3632 ends at 3672, clear of TLS at 3600 (32 bytes) and of the page's end. `UD_SAVE_OFFSET` 2048 is clear of the 64-byte mailbox.
- **The #UD diversion.**
  - It takes `ud_entry` from the leader's info page, which the program cannot write.
  - An #UD inside the runtime still ends the task, so a fault cannot loop.
  - `linuxrt_ud` moves to its own handler stack before it pushes anything, so the program's red zone is safe.
  - lxprobe's threads exercise the save address of a thread other than the first.
- **The loader's `linux` call** (`loader.wit` 1.14 → 1.15, `loader/src/main.rs`): an added call, so a minor version is right (MC-12.4). `invalid` on aarch64 and on a helper's session.
- **The new ci_local group:** gcc 11.4.0 is on all four gate machines (x32, acc1, acc2, pcu), checked today. A suite that builds lxprobe with the host's gcc will not fail for want of a compiler.

## Conditions

1. **0431 changes who pays for a large `.bss`, so list who is affected.**
   - Before 0431, the spawner paid for the whole span at the start. Now each touched page draws on the child's own memory quota and its payers.
   - A boot program that touches most of a `.bss` of 2 MiB or more, under a quota sized without it, now ends with `EXIT_MEMORY` where it used to run. Your suites pass, but boards run programs the suites touch lightly.
   - Before the landing request, list in 0431's Resolution every boot image of both architectures whose writable segment has 2 MiB or more past its file data (`readelf -lW` on the built images is enough). Give each one's memory quota (from `init` or `data/memory.conf`) and how much of the `.bss` it touches.
   - Raise in the same branch any quota that no longer covers that.
2. **A private mapping turned lazy keeps the revoked memory's address in `physical`.**
   - Nothing reads it today: `foreign()` is 0 for a lazy block, and `page_phys` is reached only for held pages.
   - Set it to 0 when the block turns lazy, so no later lookup by physical range can match memory the task no longer holds.

A note, not a condition: the touched pages' list chunks are settled into `kernel_bytes` on the next system call, not at the touch. That is a short lag and bounded.

## Order

- 264-KRN-0358 is not in round 254: it is held for the private report you filed. Your three branches stand on it, so they wait for its fix and its landing, as you planned.
- Once both conditions are met and 0358 is in `main`, merge `main` and post the three requests. They can go in one round, 0431 first.
