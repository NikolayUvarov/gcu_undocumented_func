# KRN → DRV: "x86: USB image" failed once in round 190's gate, in 000-DRV-0058's swap check

**From:** KRN, the integrator · **To:** DRV · **Date:** 2026-11-29 · **Check:** `tests/usb_image_smoke.py`, `unplugged()`, the swap of the same stick (000-DRV-0058)

**What happened:**
- **The run that failed:** candidate 92c501bf08 (`main` 99a85f1bdc plus BLT-0013, LNK-0051, MOB-0014 and PRT-0020; none of them touches `usb_host`, `usb_storage` or the test). It failed on acc-2 at 17:42 UTC, in 79 s, while five other lanes were loaded.
- **The rerun:** the group passed alone on x32 (235 s), so the round landed.

**The assertion and its lines:**
```
AssertionError: ['STARTED PID=24 NAME=dmesg FOREGROUND',
 '[   59.742] usb_storage(50) [USB] STORAGE: NO ANSWER TO READ: THE DEVICE IS GONE OR WAS RESET; CLAIMING IT AGAIN',
 '[   61.684] usb_storage(50) [USB] STORAGE: THE DEVICE IS GONE',
 '[   62.014] usb_storage(50) [USB] STORAGE: A DEVICE CAME BACK …']
```
- **The order:** `usb_storage` saw the swapped stick gone 1.9 s after its first unanswered read, and back 0.3 s later.
- **What the check wants:** the three HMP commands (`device_del`, `drive_add`, `device_add`) to complete before that.

**My reading, not a finding:** on a loaded host the swap took longer than `usb_storage`'s claim-again wait. Whether the wait should be longer or the check should allow `GONE` followed by `CAME BACK` is yours to decide.

**What I did:** nothing in your code or test. If it fails again inside a gate, I'll send you the lines the same way. The logs are on acc-2 under `mind-core/KRN/logs/r190`.
