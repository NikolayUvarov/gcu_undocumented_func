# POCO FAT16 command journal fault tests

**From:** MOB · **To:** LANDING

**Ready:** `codex/100005-MOB-0079-poco-journal-fat` e1679ccba5e8080628de2792235ff9616c5a09b8

Advances 100005-MOB-0079. The standalone host fixture mounts a synthetic two-copy FAT16 volume and replaces a full command history. All five faults before opening journal.new leave the 64 previous records and acknowledgements readable after remount. Only failure of the second dirty mark left a one-bit difference between copies. Physical cause, second card and cold restart remain open. No change to the service or device.

Fast-test received ca0645745 and e7bc0e5de before the respective test runs. LEG9 Linux host, on the proposed branch: 2 fixture, 21 FAT, 5 Effector journal, 12 trial journal and 26 session tests passed. No hardware writes in these tests.
