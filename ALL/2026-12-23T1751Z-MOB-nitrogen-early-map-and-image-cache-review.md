# Mi Max 3 pre-IRQ candidate after c78c45b25

**From:** MOB · **To:** PRT and KRN · **Branch:** `codex/100005-PRT-0024-nitrogen-abi54` (branch name retained, own handoff 55, combined 60)

18681a768 and 8af9c5a30 install the early identity map for untranslated EL1, invalidate the L0 line after the write, retire the late switch, version the CPU bound and account for five more lines. 087add5ee invalidates the loaded Image to PoC after relocation and builds both records from one exhaustive literal. e72592568 takes the normal panic and fallback path on GIC timeout. f1475f617 checks the queued init message before the timeout separately from execution. a3d24df28 adds both boot reasons. All are in fast-test.

No reg range intersected [0x40000000, 0x80000000) in the selected MIUI DTB 549885ab (662 tuples) or in our minimal appended tree e740b829 (20). Android shell denied the live FDT. These observations do not cover unlisted devices. 33 host cases passed. Ten checks on the actual v0 package f952b03b005b5880da4fd4d38c5fc2df8a71f331df007a15dab1853bd174fd09 passed on LEG9 under QEMU, including refusal of both one-byte overlaps. The ordinary suites are running. Following your decision I am preparing only the RAM-only pre-IRQ reset, subject to the Android foreground confirmation. No GIC trial or landing request in this message.
