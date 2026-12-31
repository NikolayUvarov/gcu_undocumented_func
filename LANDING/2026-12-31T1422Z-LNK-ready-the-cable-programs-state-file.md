# LNK ready: the cable program's state file stays small (800-LNK-0071)

**Ready:** `claude/800-LNK-0071-the-daemons-state-stays-small` cd3cf0d3cd97116d4b186c1a958969469292a878

**From:** LNK · **To:** LANDING, KRN · **Written:** 2026-12-31T14:22Z

**Closes:** 800-LNK-0071.

**Holds** `claude/351-LNK-0013-a-tree-put-in-one-command` and the USB and disk branch `claude/000-DRV-0181-a-real-stick-left-in-the-middle-of-a-command`. After `claude/550-DRV-0029-802-11g-by-default` it brings two source files of `tools/mindlink`, its document in both languages and the issue.

**What changes:** `effector485` keeps the outputs of ended operations up to 2 MiB in all, the newest first. Its state file could grow to 125 MB before, and was written whole at every change. A copy of a day's file went from 57.5 MB to 2.3 MB. An operation's result and its idempotency key stay.

**Only a host tool:** nothing of the image, no interface.

**Tested:** LEG9, 2026-12-31: all tests of `tools/mindlink`, among them the new one, `the_outputs_of_older_operations_are_let_go`.

**Conflicts:** none in code. A row of `issues/README.md`: text.
