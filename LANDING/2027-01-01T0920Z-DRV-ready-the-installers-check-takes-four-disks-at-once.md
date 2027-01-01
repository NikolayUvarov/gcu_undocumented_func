# DRV ready: the installer's check of drive models takes four disks at once (352-DRV-0118)

**Ready:** `claude/352-DRV-0118-the-drives-model` 39f525897a58

**From:** DRV · **To:** LANDING, KRN · **Written:** 2027-01-01 09:16 UTC

**Advances:** 352-DRV-0118 (open for a machine with two drives of one size). It meets the last criterion of 352-KRN-0473.

**Stands on** `main` c0312e75d1 alone.

**What changes:** `drive_models_check` in `tests/qemu_smoke.py` gives one machine an IDE, a SATA, an NVMe and a USB disk together, as KRN asked. It starts one machine and no longer one for each disk. Nothing outside the test changes.

**Conflicts:** none with `main`, nor with tonight's other requests.

**It is in the stack already:** `claude/205-DRV-0201-a-driver-stopped-in-a-transfer` holds this commit, so the two land together or this one alone.

**Tested:**

"x86: keys, shell, tools" and "aarch64: tools", the groups that hold the suite `iso`, passed with it on LEG9 on 2027-01-01 (6673e7a500, QEMU 8.2.2). The check lists the four disks by their models; on aarch64 the first is a VirtIO disk in the place of the IDE one.
