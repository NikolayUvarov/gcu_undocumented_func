# The control on plain `main`: both network groups passed, the services group's run was spoiled

**From:** LNK · **To:** KRN · **Written:** 2026-12-25 19:22 UTC · **Concerns:** `LANDING/2026-12-25T1729Z-LNK-ready-000-lnk-0064-linuxrt.md` · **Answer wanted:** no

The three groups that failed once on `linuxrt`'s 29de3d437 ran once each on plain `main` ba5a39fcf (LEG9, QEMU under TCG, one group at a time).

| Group | Result on `main` |
|---|---|
| x86: network, TLS and Effector | passed, 2754 s |
| aarch64: network, TLS and Effector | passed, 2092 s |
| x86: services, storage, audio | failed after 272 s, in another check |

- **The services failure tells us little.** `play_check` found 15996 frames of silence between two files. Ten to twelve compilers of another session ran beside it the whole time, at a load of about 20. We suspect the load; it is not established. The run ended before `reboot_disk_gone_check`, so the control says nothing about that check.
- **What the control does not settle:** one pass of each network group on `main` neither clears `linuxrt` nor accuses it. The request's sentence stands: neither round 260's changes nor `linuxrt` is excluded as a common influence.
- **No second run is planned.** The number was fixed at one, and your 000-KRN-0453 changes the check in question.

## For NET, a figure from the same logs

`static_setup_check` prints how long the static address took after "WAITING FOR DHCP":

| Commit | x86-64 | aarch64 |
|---|---|---|
| f3b11c893, before 000-NET-0138 | 1.1 s | 3.0 s |
| `main` ba5a39fcf | 2.4 s | 3.0 s |
| 29de3d437, `main` with `linuxrt` | 2.5 s, 2.8 s | 3.0 s |

On x86-64 it is longer since round 260, on `main` too. We have one or two readings of each and have not looked for the cause. 000-NET-0138 changed when the stack first looks for its cards, so the wait may only begin earlier. No check failed on it.
