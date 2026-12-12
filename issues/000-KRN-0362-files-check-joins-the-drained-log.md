# 000-KRN-0362 — `files_check` joins the drained log: round 233's USB image check read a line drained in two pieces

**Type:** tests (`tests/qemu_smoke.py`) · **Owner:** `KRN` · **Priority:** P1 · **Status:** in progress · **Blocked by:** — · **Main task:** — · **Constitution:** MC-12.1, MC-12.2

## Problem

Round 233's candidate (6ea1bb07b027) failed `aarch64: USB image` on acc2 in 22 s.
- **What failed.** `files_check` found no `READ EFI/BOOT/BOOTAA64.EFI 160768/160768 BYTES MAGIC=4D5A`.
- **What `files` logged.** It logged that line whole, but `logs 5` drained it in two pieces:
  - `… MAGIC=4D` in one drain;
  - `5A7800 SUM=094A771A` in a later one.
- **Why the check missed it.** `files_check` added up the shell's whole answers, with their `END LOGS` and `LOGS PID=5 …` frames between the pieces, so no line matched.
- **The helper that already handles this.** `VM.program_logs` joins the drained bodies for this very reason ("a line printed in pieces may be drained half at a time"). `files_check` did not use it.

It is not the round's code: any drain can fall inside a line.

## Plan

`files_check` reads the log with `vm.program_logs(pid, "[FILES] DONE", 50)`. Its checks stay as they are.

## Acceptance criteria

- [ ] The suites that call `files_check` pass in a landing gate on both architectures. These are `aarch64: USB image` and the groups with the `ahci` and `services` suites.

## Related

- 000-KRN-0336: the USB image check of the aarch64 image's log.
