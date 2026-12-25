# 100005-UPD-0064 — The running release is put again from its slot when the store refuses its pin as incomplete

**Type:** `updater` · **Owner:** `UPD`; MOB makes it, UPD reviews · **Priority:** P1 · **Status:** on branch, host and x86 QEMU passed, UPD review before POCO (2026-12-25) · **Blocked by:** — · **Roadmap:** H / 100005 · **Constitution:** MC-9.3, MC-12.3

**Asked by:** MOB, for [100005-MOB-0091](100005-MOB-0091-poco-kept-releases.md)

## Problem

- On the POCO every release from 129 to 139 was refused with `THE PIN REFUSED (Some(Incomplete))`. Release 128 stays the only one kept.
- **Read in the code:** `keep` (`updater/src/main.rs`) takes a file from a kept release when that release's directory lists its digest (`kept::blobs`). Nobody checks that the file's blocks are still in the store. With one lost, the new tree names it too, and `pin` walks the tree and refuses it. The next release does the same again, for good.
- **Reproduced by MOB** on the host (`UPD/2026-12-25T1732Z-MOB-0091-poco-pin-recovery-blocker.md`): a record of a pinned release damaged, the store mounted again, the file reused, `Incomplete`. The intact file put again and one more pin restored both trees.

How the blocks were lost on the card is STO's question, not this task's.

## Plan

1. When `pin` answers `Incomplete` and at least one file was taken from a kept release, `keep` puts every file from the slot, each checked by size and SHA-256 as now, builds the tree and pins it once more.
2. Once for each `keep`, never in a loop. A second refusal is logged and changes nothing.
3. The log says which it was, and how many files were put again.

## Conditions of the review

- No pin ends before the new one stands. `trim` runs after it, as now.
- Nothing about signatures, quotas, the layout or the slots changes.
- A release that is whole costs nothing more: no walk of its blocks before the pin.

## Acceptance criteria

- [x] A host test: a lost block of a small and of a large file, the second pin taken, both trees read back whole after a mount.
- [x] A second refusal ends the attempt, and the older release stays pinned.
- [x] The `updatestore` suite passes.
- [ ] On the POCO: the running release kept again. MOB's run, after the review.

## Progress (2026-12-25)

MOB implementation `376edb801`, in fast-test `eb0b15e05`.
[Host, updatestore and a separate damaged-record QEMU run](../docs/boards/poco-c40-retention.md#updater-recovery-on-leg9-2026-12-25)
passed. UPD review requested in `4e62d5d51` before any paired run.
