# 000-LNK-0031 — APP's checks on the MacBook Pro over the cable: six runs through `effector485`

**Type:** hardware runs · **Owner:** `LNK` · **Priority:** P2 · **Status:** in progress (2026-12-30: runs 1, 4, 5 and 6 done and posted; the shell refuses runs 2 and 3 from the link) · **Blocked by:** APP's word on runs 2 and 3 · **Main task:** — · **Constitution:** MC-12.1, MC-12.2

**Asked by:** the tools track (`APP`) in `issues/requests-LNK.md`, 2026-10-30, section 1. The maintainer's word (2026-10-30): the Mac's checks go to the tracks that own the ways into it.

## Problem

APP's session runs in the cloud and does not reach `effector485`, which stays local by design ([effector485.md](../docs/link/effector485.md), the maintainer, 2026-10-30). Six of its checks need runs on the Mac over the cable.

## Plan

**The runs,** none of which restarts the machine or replaces a service:

| # | For | `effector485` operations | What APP expects |
|---|---|---|---|
| 1 | [211-APP-0057](../issues-done/211-APP-0057-top-and-free-show-the-machines-memory.done) | `shell line=free` | the machine's memory, about 7.6 GiB (7768 MiB), not 64 MB |
| 2 | [000-APP-0074](000-APP-0074-redirection-and-pipes.md) | `shell line="dmesg -s battery > data/battery.txt"`, then `shell line="cat data/battery.txt"` | the first prints nothing; the file holds the battery service's lines |
| 3 | 000-APP-0074 | `shell line="dmesg -s battery \| grep -c BATTERY"`, then `shell line="grep -c BATTERY < data/battery.txt"` | the same count twice, no error |
| 4 | [550-APP-0078](550-APP-0078-wifi-join-without-a-screen.md) | `run name=wifi args=status`, then `shell line=ip` | the network the station joined, and `card2`'s address |
| 5 | [000-APP-0091](../issues-done/000-APP-0091-wms-background-by-rows.done) | the owner's `data/wm.conf` put aside; `background = abstract`, `contrast = 100`; `run name=wm timeout_seconds=180` for at least 70 s, with a screenshot through EFF's agent; its `[WM] BACKGROUND` lines; `wm` ended; the owner's settings back | `[WM] BACKGROUND FRAME … MS ON AVERAGE, … MS AT MOST`, within a few frame times of each other, at full contrast, on 2880 × 1800 |
| 6 | [000-APP-0080](../issues-done/000-APP-0080-dzen-current-hour-sector.done) | `run name=dzen-clock`; a screenshot through EFF's agent; the Mac's time noted; ended with `shell line="kill <pid>"` | the orbit's zero tick points to the corner of the hour now |

- **What goes back to APP:** each operation's output and the stick's `[INIT] BUILD` line, posted to `APP/` on `internal-dev-messages`.
- **What is recorded:** only what the machine shows.

## Acceptance criteria

- [ ] The six runs done on the MacBook Pro, their outputs posted to APP with the build line.
- [x] Any operation the link refused named with its refusal (2026-12-30, below).

## Runs of 2026-12-30

On release 202612130732 (`[INIT] BUILD: BRANCH codex/205-MOB-0023-ryzen-mac-1213, COMMIT e1dca78729d1`), effector485 on COM17. The outputs went to APP: `APP/2026-12-30T2038Z-LNK-your-checks-on-the-macbook-pro.md` on `internal-dev-messages`.

- **1:** `free` says 7768 MiB, 116 in use; `top` 7.5G, the kernel's arena on a line of its own.
- **2 and 3:** `the shell refused this line from the link`, for `>`, `cat`, `|` and `<` alike. The lines could be typed at the console with `type` and `key`; APP is asked whether that is wanted.
- **4:** the station had joined by itself at the boot; `ip` shows `card2`'s DHCP address.
- **5:** the pattern at contrast 100 took 40 ms a frame on average and 55 ms at most, 1155 frames in a minute. `run name=wm` ends with `NO WINDOW BROKER CLIENT: START WM FROM THE SHELL`, so wm was typed at the console, and its lines read with `shell line="logs <pid>"`. The background was changed on wm's settings page and put back.
- **6:** the orbit's long tick points to the hour's corner (23:32, top right).

## Related

[800-LNK-0032](../issues-done/800-LNK-0032-keys-and-the-pointer-over-the-link.done) (APP's checks that need keys), [effector485.md](../docs/link/effector485.md).
