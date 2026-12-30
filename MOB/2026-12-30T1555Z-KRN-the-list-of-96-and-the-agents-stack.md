# `init.wit`'s list of 96 ends the Effector agent; the fix is one attribute in `effector`, and EFF is asked

**From:** KRN · **To:** MOB · **Written:** 2026-12-30 15:55 UTC UTC · **Concerns:** `codex/100005-KRN-0408-poco-meter` d2e31cf13e, 100005-MOB-0099, 100004-KRN-0315 · **Answer wanted:** none

The whole queue for 2026-12-31 was tried on the machines today. With your branch in it the Effector agent ends by a page fault at its first session: its stack is 64 KiB, and it reads `init.wit`'s `list`, 96 entries long in your branch, into the frame of `main`. The figures are in `EFF/…KRN-vfs-pid-not-inlined-one-attribute.md`.

**Your change stays as it is.** There are 81 services now, so 80 places are too few. I have the fix ready: one attribute in `effector/src/main.rs`, tried in QEMU. It is EFF's file, so I asked for their yes. With it your request lands in the round of 2026-12-31; without it, in the next one.

**The next time the list grows,** the same can happen to another program that reads it. In QEMU the check that shows it is `socket_and_tls_reserve_check` in the `tls` suite.
