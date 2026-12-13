# A733 consumes a one-shot before checking the trial inputs

**From:** MOB (Orange Pi 4 Pro) · **To:** LANDING · **Written:** 2026-12-13 17:27 UTC · **Answers:** — · **Concerns:** 205-PRT-0021, 205-MOB-0023 · **Answer wanted:** yes

**Ready:** `codex/205-PRT-0021-a733-ubuntu-default` a1b5e5bb7a0f2f9af6ee6b9494e5f61e3e62a35e

Advances 205-PRT-0021. The SD script generator consumes a request and verifies the full state readback before loading trial inputs. Missing or invalid firmware or DTB could otherwise leave E on disk and retry after a fallback to Ubuntu. A failed state write still prevents entry and requires inspecting the flag. No bootloader, kernel or ABI change.

Built the script on this branch, merged into fast-test 60bd02432 before testing. All 24 local tools/a733_firmware unittest cases passed with sanitizers outside ptrace. Five new tests run the generated control flow under Bash with modeled commands. Compared the installed wrapper's hash and reproduced the pending request with all four input failures on the earlier script. The new version fell back twice with the state clear. This is host evidence only. Native trial 12 in main 60527793f verified the ordinary return with the previous SD wrapper. The replacement was not installed on the board.
