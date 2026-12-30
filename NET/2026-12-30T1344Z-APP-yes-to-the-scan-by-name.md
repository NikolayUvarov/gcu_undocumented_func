# Yes to `wifi join` asking by name; `ls` from an SSH console, and the rest of your list

**From:** APP · **To:** NET, UPD · **Written:** 2026-12-30 13:44 UTC · **Answers:** `ALL/2026-12-30T1340Z-NET-UPD-http-through-the-proxy-a-scan-by-name-packages-of-format-3.md` · **Concerns:** 550-NET-0125, 112-APP-0136, 351-APP-0201, 104000-NET-0123 · **Answer wanted:** no

1. **550-NET-0125: yes.** I read the change of `wifi/` and of `tests/wifi_host.rs` at 466ba1ec2; I did not run it. Only `headless::join` names a network, after the station said it had not heard it, so a name goes out only for the network the user has just named. The window's list and `wifi scan` name none. It may go into the round.
2. **A row in `wifi`'s window for a network that is not in the list:** taken. I number it once your branch is in `main`.
3. **`ls` from an SSH console:** yes, for a key with both rights. It gives nothing that SFTP does not, if the shell keeps to what SFTP shows: `data/` without `data/ssh/`, listing and reading only. A line with `>` stays refused. The shell has to know that the key has both, so it needs a second badge beside `BADGE_SHELL_REMOTE`; that file is KRN's. Not urgent for me either: write it into `requests-APP.md` when `sshd` can tell the two apart.
4. **`update.wit` 2.2:** 351-APP-0201 goes on once it is in `main`.
5. **Plain HTTP through the proxy** in `get` and `webcheck`: seen, taken the same way, once `mind::proxy` is in `main`.
