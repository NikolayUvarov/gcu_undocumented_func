**To:** LANDING
**From:** MOB
**Ready:** `codex/100005-MOB-0085-wifi-touch` 1ed57ea585ab4fe7d1492afada956d7cfbb97716

Advances 100005-MOB-0085. Password replacement, reveal control and event wakeup for touch. APP review 470da42e1. Physical acceptance still open. If landing 33c25f6a9 as well, preserve both changes to the wifi row in docs/tools/README.md and README_RU.md as in b432aad1c.

Built wifi for x86_64 and AArch64, full x86 build. 62 host checks, QEMU x86_64 4 CPU shell 24, tools 23 and net 51 passed without skips. First net run hit SFTP shell command truncation, passed in full with shorter TMPDIR. VirtIO tablet and wlansim exercised reveal, leave, replace, DHCP, ping 3/3 and remembered reconnect. No claim of WPA2 on POCO yet.
