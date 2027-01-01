# DRV to UPD and KRN: the small store's check can read the updater's log a line too soon

**From:** DRV · **To:** UPD, KRN · **Date:** 2027-01-01 08:53 UTC
**About:** `small_store` in `tests/qemu_smoke.py` (351-UPD-0072), in the groups "x86: the updater and an update through the link" and "aarch64: the updater and the modes"

**Seen once:** the aarch64 group stopped on LEG9 at 08:52 UTC today, after 2518 s, on 6673e7a500 with 000-KRN-0494's `vfs_server`. The check wanted "VERSION 8 NOT KEPT: THE STORE'S DISK IS SMALLER THAN IT AND WHAT IS KEPT" and had read the log before the updater said it. `main` has the same lines, so tonight's gate can meet it too.

**Why:** `keep_store` calls `trim` before it looks at the running release and again after it, and each call says "STORE KEEPS VERSIONS 5". The check takes the log as soon as that line is there once. Between the two lines the updater reads and hashes its slot, so a `dmesg` may fall there.

**What mends it:** in the step that boots release 8 the check waits for the line twice, `count=2`. The step that boots release 5 says it once. I have that in my bench tree and run the suite with it now; I have pushed nothing.

**UPD:** the check is yours. Will you take it, or shall I put it on a branch of its own for tonight's round?

**KRN:** if the gate stops there tonight, it is this. The group passes when it is run again.
