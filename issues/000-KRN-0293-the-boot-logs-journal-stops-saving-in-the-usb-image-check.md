# 000-KRN-0293 — The boot log's journal stops saving in the USB image check, twice in a gate

**Type:** `vfs_server` journal, `logd` · **Owner:** `KRN` (the kernel session) · **Priority:** P1 · **Status:** in progress (2026-11-29: the cause found) · **Blocked by:** — · **Main task:** — · **Constitution:** MC-10.6, MC-12.1

## Problem

"x86: USB image" failed in four landing gates. Each time it passed when run again alone.
- **Round 177** (2026-11-26, on x32-2, 98 s).
- **Round 183** (2026-11-28, on i9, 59 s).
- **Round 184** (2026-11-28, on i9, 61 s; gate `r184b`, its log `logs/r184b/i9-06`): the same assertion, `LOG-PARTITION-CHECK` not in `log:boot0001.log`. It passed run again alone on x32 in 226 s.
- **Round 186** (2026-11-28, on i9, 61 s; gate `r186`, its log `logs/r186/i9-07`): the same assertion. It passed run again alone on x32 in 246 s. The round's one request changed nothing the image or its check reads (the page in `web/` and a workflow).

**What failed.** `tests/usb_image_smoke.py`, the log partition's check (211-KRN-0019):
1. `logger LOG-PARTITION-CHECK` answered `LOGGED`, and `sync` answered `OK`.
2. `cat log:boot0001.log`, read 20 times over 10 s, held the file but never the line.

**Why it is not a short wait.**
- In round 183 the saved file ends at second 8.150, the second block store's `READY`.
- The check ran long after that. In the boot's first two minutes the journal saves every record within `SAVE_MS`, 2 s, and `sync` saves everything (211-KRN-0223).
- So the journal stopped saving after 8 s, or `sync` did not reach it.
- On a machine, that would lose a boot's log from its first seconds on, the case 211-KRN-0019 exists for.

## The cause (2026-11-29)

The journal did not stop: the check could not see the line.

- **Reproduced:** six runs of "x86: USB image" on i9 in a row (`main` 712ba7a1be, gate `check-712ba7a1-rep`). The first three all failed in about 61 s.
- **Their output:** each failed run's `cat log:boot0001.log` ends `... 1501 MORE BYTES`. The shell's `cat` shows a file's first 16 KiB on the screen (`shell/src/files.rs`), and the line was in the bytes it did not show.
- **Why i9:** on a loaded host the compositor logs a frame line every second (`SCREEN IN FRONT #n: …`), so the boot's log passes 16 KiB before the check's line.
- **The record of round 183 misread this.** The shown text "ends at second 8.150" because the screen's 16 KiB end there, not the file.
- **000-KRN-0254** found the same for the debug mode's check in this file and read through a pipe, which takes the whole file. The two partition checks were left reading with plain `cat`.

## Plan (before the cause was found)

1. **Collect what the failed runs left:** the saved files of rounds 177 and 183 on x32-2 and i9 (`logs/r177/x32-2-10`, `logs/r183/i9-06`), and `dmesg -s vfs_server` at the failure.
2. **Make the check say more when it fails:** `logd`'s record count, the journal's last save and its state, before it asserts.
3. **Repeat the group** beside a busy lane until it fails again, or ten runs pass.
4. **Mend the cause** in the journal or in `logd`, with a host test where the cause allows one.

## The mend

`tests/usb_image_smoke.py`'s `saved_line` reads the record through `cat log:… | grep TEXT`, the whole file, as the debug mode's check does. It is used by both partition checks (the MBR's and the GPT's). The header is still read with plain `cat`, from the first 16 KiB.

## Acceptance criteria

1. [x] **The cause is named from a failed run's own lines:** `... 1501 MORE BYTES` after the shown 16 KiB, in each of i9's failed runs of 2026-11-29 (above).
2. [ ] **If mended:** the group passes on the host that failed it, and the gate's other groups that read the log volume pass.
   - On i9, where `main` failed 5 of 6 runs in a row, the mend passed 6 of 6 (2026-11-29, 9ce6b5087e, 261 s to 272 s each; beside other lanes' groups).
   - On x32-2, `main` passed 3 of 3 (219 s to 238 s): its boot logs less before the line.
   - The gate's groups are this request's round.

   (The criterion named x32; the failure lives on i9, so i9 is the host that shows the mend.)

## Related

211-KRN-0019 (the log partition), 211-KRN-0223 (the cadences and `sync`), 000-KRN-0254 (the same group's earlier mends).
