# 000-DRV-0134 — The USB image's "swap at once" swaps at once, and takes "gone" only after `usb_storage`'s whole wait

**Type:** test (`tests/usb_image_smoke.py`) · **Owner:** `DRV` · **Priority:** P2 · **Status:** in progress (2026-12-09: made on `claude/000-DRV-0134-usb-swap-timed`, in the landing queue; closed once a gate passed with it) · **Blocked by:** — · **Main task:** none (the check of [000-DRV-0058](000-DRV-0058-usb-storage-reports-a-device-that-came-back.md)) · **Constitution:** MC-6.4, MC-12.2

Numbered from KRN's message of 2026-12-04 on `internal-dev-messages` (`DRV/2026-12-04T0746Z-KRN-the-usb-images-swap-at-once-check-failed-twice-on-a-loaded-host.md`).

## Problem

**What failed.** The group "x86: USB image" failed twice in landing gates on acc1 while it ran other groups (rounds 205 and 208), and passed when run again alone on x32. Both times at the check of the same stick taken out and put back at once (000-DRV-0058), the assertion that no request found the stick gone (`tests/usb_image_smoke.py`, line 432 in `main`; KRN's message names line 322, the slots check's, which runs later). Round 208's lines:

```
[   56.957] usb_storage(50) [USB] STORAGE: NO ANSWER TO READ: THE DEVICE IS GONE OR WAS RESET; CLAIMING IT AGAIN
[   58.917] usb_storage(50) [USB] STORAGE: THE DEVICE IS GONE
[   59.211] usb_storage(50) [USB] STORAGE: A DEVICE CAME BACK
```

**Why: the swap was not at once.** The three monitor commands went through `VM.hmp`, which sleeps 10 ms for each byte of a command before it sends it, as typing it into the monitor once took (`tests/qemu_smoke.py`). `drive_add` names the image's path, so the stick stayed out for those sleeps:

- on acc1 the image is `/home/un/mind-core/KRN/gcu_undocumented_func/dist/.mind-usb-image-XXXXXXXX/mind-core-usb.img` (92 bytes): `drive_add`'s 140 bytes and `device_add`'s 50 sleep 1.92 s between `device_del` and `device_add` (x32: 1.95 s);
- then `usb_host` sees the port at its next scan (`SCAN_MS`, 250 ms) and sets the stick up.

`usb_storage` waits for a device that does not answer through 20 claims 100 ms apart (`CLAIM_TRIES`, `Claims::pause`): 1.96 s in round 208's lines. So the stick was out longer than that wait even on an idle host. A request that came in the swap's first fraction of a second found it gone; a loaded host stretches the sleeps, the commands and the setup, and with them that fraction. The check passed only while no request came then.

**The driver was right.** It waited its whole time, found nothing, said the device is gone, and the next request found the stick enumerated again: the return of 000-DRV-0058, with the fresh instance, the windows set again and the data read back. A person's swap of a stick takes seconds, longer than any wait, and goes the same way.

**Why not a longer wait in the driver.** Every request to a stick that is out costs the wait: `run memmap` is refused within 15 s (211-KRN-0050), and `vfs_server` says the drive does not answer after 10 s. A longer wait slows each of them, and a test whose swap is slower still would fail as before.

## Plan

`tests/usb_image_smoke.py`, the swap at once:

1. **At once.** `device_del`, then `drive_add` and `device_add` through QMP's `human-monitor-command` with no sleeps; between them only the wait until QEMU lets go of the old drive (`query-block`, about 60 ms: a `device_add` sent before it is refused, "Failed to get "write" lock"). The swap's time on the host is printed.
2. **Strict while the stick was out less than the wait.** No request may find the stick gone, as before.
3. **"Gone" accepted only when the stick stayed out past the wait,** by the guest's own times (`dmesg -s usb_storage`, `dmesg -s usb_host`):
   - the request's `NO ANSWER TO`, then one `THE DEVICE IS GONE`, then `A DEVICE CAME BACK, ENUMERATED AGAIN`, in that order;
   - `usb_storage` gave up no sooner than 1.9 s after the request (its whole wait);
   - `usb_host` set the stick up (`ON PORT … (SUPER SPEED)`) no sooner than 0.5 s before `usb_storage` gave up; set up earlier, it was there for the last claims, and "gone" fails the check;
   - the rest as before: the return counted (`came_back`), `memmap` starts, `log:note.txt` reads back.
4. **The stick flushed before it goes out for the longer copy** (`sync` before `device_del usbstick4`), as before every other time a stick is taken out. In one of the three loaded runs of `main`'s test below, the host's `fsck.fat` of the log volume at the end said `Dirty bit is set`, after the swap check had passed. This stick is the last one taken out of the booted image, so the host reads the volume as it left it, and it went out without a flush. The journal leaves the volume marked dirty after each save (211-KRN-0223) and saves an ordinary record within 30 s (`ORDINARY_MS`); DRV's reading, not shown record by record: on the loaded host the steps since the last `sync` took longer than that, so a save came between.

## Acceptance criteria

- The swap's check fails if `usb_storage` gives up before its wait, misses a stick `usb_host` set up during it, or loses the stick for good.
- "x86: USB image" passes on LEG9 with every CPU loaded, several times, and alone.
- A landing gate passes with it.

## Progress (2026-12-09): made, tested on LEG9; in the landing queue

**Tested** on LEG9 (WSL2, 24 CPUs, QEMU 8.2.2, KVM), "x86: USB image" through `scripts/ci_local.sh`. "Loaded": 48 busy loops on its 24 CPUs beside the other sessions' builds, load average 55 to 120. The worktree's image path is 169 bytes, so `main`'s test slept 2.69 s between `device_del` and `device_add` there.

| Tree | Load | Runs | Result |
|---|---|---|---|
| `main` 1c232b1cb, the test as it was | loaded | 3 | 2 failed at the swap's check (line 432), as in the gates: `NO ANSWER TO READ` at 94.227 s, `THE DEVICE IS GONE` at 96.288 s, `A DEVICE CAME BACK, ENUMERATED AGAIN` at 97.201 s; the third passed the swap and failed the host's `fsck.fat` of the log volume, `Dirty bit is set` (plan point 4) |
| the same | alone | 2 | 1 failed at the swap's check the same way (61.494, 63.413, 64.198 s), 1 passed |
| 1c232b1cb with this change | loaded | 5 | all passed; the swap took 0.111 to 0.135 s on the host, the stick never gone |
| the same | alone | 2 | both passed, 0.111 and 0.112 s, never gone |
| the same, a `sync` sent while the stick was out and the stick kept out 3.5 s (an experiment, not committed) | alone | 1 | passed through plan point 3: `usb_storage` gave up after 1.954 s, `usb_host` set the stick up 3.867 s after the request, the next request found it back; the rest of the suite passed |

**The acceptance of "gone" checked on lines shaped as the guest logs them** (`gone_while_out`, a scratch script, not committed): round 208's lines with the stick set up after the wait, and set up 0.3 s before the driver gave up, are accepted; the stick set up 1 s into the wait, or before the request, a driver that gave up after 1 s, a stick never back, and a stick `usb_host` never set up are refused.

**On `main` f5aad4705 (round 210) with this change**, the commit pushed:
- "build (x86)": PASS (213 s); "host tests", all of `scripts/host_tests.sh`: PASS, 7367 passed, 0 failed (1656 s); "build (x86 test programs)": PASS (383 s); "x86: USB image": PASS (188 s, the swap 0.111 s, never gone);
- "x86: USB image" loaded, 2 runs: both passed (0.131 and 0.138 s, never gone).

**aarch64**, which takes the same swap: on `main` the suite fails earlier, at the log partition check (000-KRN-0336). With KRN's `claude/000-KRN-0336-the-aarch64-usb-images-log` ad656da36 merged into this commit (a scratch tree, not pushed), "build (aarch64)" (321 s) and its new group "aarch64: USB image" (239 s, the swap 0.111 s, never gone) passed, alone.

## Related

[000-DRV-0058](000-DRV-0058-usb-storage-reports-a-device-that-came-back.md), [211-KRN-0050](211-KRN-0050-a-program-on-an-unplugged-disk-is-refused-at-once.md), [000-KRN-0085](000-KRN-0085-a-returned-device-reported-to-its-block-client.md).
