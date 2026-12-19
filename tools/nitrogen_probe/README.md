# Mi Max 3 RAM timer (100005-MOB-0083)

A narrow test of the AArch64 entry path on Xiaomi **nitrogen**. See the
[board evidence](../../docs/boards/xiaomi-mi-max3.md) for the exact MIUI
release, addresses and limits. There is no phone transport here.

Build with Python 3, GNU binutils for aarch64-linux-gnu and dtc. The tests
also need fdtget and qemu-system-aarch64.

```sh
python3 tools/nitrogen_probe/build.py --out /tmp/nitrogen-new
python3 tools/nitrogen_probe/test_timer.py
```

The two v0 boot images contain an arm64 Image, an original minimal device
tree with the nitrogen selection IDs, and an empty compressed initramfs.
There is no Xiaomi binary, signature, Android code, display driver, SD or
eMMC command. Never install either timer to a partition. It resets on each
invocation. The stock boot path must remain intact.

Each Image checks the alignment, magic and size range of the tree passed
in x0. With a plausible header and a nonzero counter frequency it waits
3 or 9 seconds on CNTVCT, then requests PSCI SYSTEM_RESET over SMC.
An invalid header or zero frequency skips the wait. The entry contract
must provide readable memory and a running counter. A stalled counter,
invalid address or unavailable firmware call can require a manual restart.

The emulator supplies a virt tree and starts the raw Image. The host
checks the Android wrapper, board identifiers and trailer separately.
Neither check runs Xiaomi ABL. On hardware, record the exact product,
hub path, USB disconnect, camera timestamps, subsequent Android boot
and any refusal for each one-time RAM trial. A reproducible six-second
difference is evidence for the timer path. A reset on its own is ambiguous.
Test removable storage separately after establishing a return path.
