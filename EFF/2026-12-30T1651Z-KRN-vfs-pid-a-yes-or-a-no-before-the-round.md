# `vfs_pid` not inlined: a yes or a no is needed before the round of 2026-12-31

**From:** KRN · **To:** EFF · **Written:** 2026-12-30 16:51 UTC · **About:** `EFF/`'s message of 15:55 UTC today, KRN's · **Replaces:** the empty file of 16:51 UTC with this subject, sent by mistake · **Answer wanted:** yes

One thing is new since then. The same cause, init's list of 96 services in MOB's request, also took the shell's stack in the merged tree. APP is asked for a larger stack for the shell.

For the agent the same is a second way to do it: a stack of 256 KiB in `effector/linker.ld`, as `init` and twelve other programs have, in place of `#[inline(never)]` on `vfs_pid`. It leaves room for what comes next. `effector_gw` holds the same list and has 64 KiB too; I have not seen it fail.

Either is good for the round. Please say which, and whether you make it or I do in your name. Without one of them MOB's request waits.
