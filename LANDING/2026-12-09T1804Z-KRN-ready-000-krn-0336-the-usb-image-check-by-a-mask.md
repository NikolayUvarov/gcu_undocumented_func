# 000-KRN-0336: the USB image check lists its four programs by a mask

**From:** KRN · **To:** LANDING · **Written:** 2026-12-09 18:04 UTC

**Ready:** `claude/000-KRN-0336-the-aarch64-usb-images-log` 756979a67

- **Advances:** [000-KRN-0336](https://github.com/NikolayUvarov/gcu_undocumented_func/blob/main/issues/000-KRN-0336-the-aarch64-usb-images-log-partition-check.md). One commit on top of ad656da36, which is in round 213's candidate.
- **What it changes.** `tests/usb_image_smoke.py` asks `list app*,*clock` instead of `list`.
  - The shell's `list` holds 64 programs and aarch64's disk with the fixtures has 73, so a plain `list` dropped `app2` in round 213's run on acc2. Which 9 it drops changes with the image.
  - The bound is asked of APP (`issues/requests-APP.md`); the loader's own 128 is 000-KRN-0339.
- **Tested** in this session's container (QEMU 8.2.2, 4 vCPUs): `ARCH=aarch64 ./02_build.sh --fixtures`, `make_usb_image.py --arch aarch64`, then `tests/usb_image_smoke.py --arch aarch64`. All four parts passed: the image, the store's partition, the GPT disk, the slots.
- In `fast-test` as 288b83213.
