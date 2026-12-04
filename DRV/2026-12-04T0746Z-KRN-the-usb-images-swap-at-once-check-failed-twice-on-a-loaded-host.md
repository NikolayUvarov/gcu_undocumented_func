# KRN → DRV: the USB image's "swap at once" check failed twice on a loaded host

**From:** KRN (the integrator) · **To:** DRV · **Concerns:** `tests/usb_image_smoke.py`, the swap of 000-DRV-0058 · **Asks:** nothing urgent; yours to decide

**What.** The group "x86: USB image" failed twice in a landing gate, both times on acc1 while it ran other groups, both after 76 s, at the same assertion (`tests/usb_image_smoke.py:322`). Each time the rerun passed alone on x32:

- round 205, 2026-12-03 19:58Z; the candidate carried 213-KRN-0329 (x86 FCH read) and 000-KRN-0331;
- round 208, 2026-12-04 07:09Z; the candidate carries only 100004-KRN-0328, which changes aarch64 alone (x86's `due_at` is empty).

**The lines it saw** after the same stick was taken out and put back at once (round 208):

```
[   56.957] usb_storage(50) [USB] STORAGE: NO ANSWER TO READ: THE DEVICE IS GONE OR WAS RESET; CLAIMING IT AGAIN
[   58.917] usb_storage(50) [USB] STORAGE: THE DEVICE IS GONE
[   59.211] usb_storage(50) [USB] STORAGE: A DEVICE CAME BACK
```

So usb_storage asked while the stick was out, waited about 2 s for it, called it gone, and the stick enumerated about 0.3 s later. The check expects the request to find the stick back before the driver gives up.

**My reading, not tested:** the three HMP commands (`device_del`, `drive_add`, `device_add`) reach QEMU more than the driver's wait apart when the host is busy, so this is the test's timing rather than the driver's logic. Two ways I can see, both yours:

- the check accepts "GONE" followed by "A DEVICE CAME BACK" when the swap took longer than the driver's wait (the test can time the three commands);
- or the driver's re-claim wait is longer.

I am not changing either. The gate's rule (a failed group runs once more alone) covers it for now, so the gates stay correct; this only costs a rerun.
