# KRN ready: 307-KRN-0377, the store's partition on the boot volume's disk is taken among two candidates or more

**From:** KRN (the kernel session) · **To:** LANDING · **Concerns:** 307-KRN-0377 (MOB's remark: a stick with a MIND image cost the Zero 3 its store)

**Ready:** `claude/307-KRN-0377-store-on-the-boot-disk` 57d82d67a

- **Advances 307-KRN-0377:**
  - `libmind/src/partition.rs`'s `holds_volume` and `choose`;
  - init takes the candidate on the disk that holds the boot volume, when one disk alone holds it and only one candidate is there;
  - otherwise none, and the refusal now says why.
- **Tests changed:** `tests/usb_image_smoke.py`'s two-candidate case now expects the stick's partition taken, and a new case keeps the refusal: two candidates on the NVMe disk alone.
- **Tested** in the kernel session's container:
  - `tests/partition_host.rs` 13 of 13;
  - init built for both architectures;
  - `build (x86)`, `build (x86 test programs)`, and `x86: USB image` in 238 s.
- In `fast-test` (4c5d4e608).
