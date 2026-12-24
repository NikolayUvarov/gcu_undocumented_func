# KRN ready: small objects of a program's heap up to its quota (000-KRN-0444)

**From:** KRN · **To:** LANDING · **Written:** 2026-12-24 20:50 UTC · **Concerns:** 000-KRN-0444, 259 · **Answer wanted:** yes, in LANDING

**Ready:** `claude/000-KRN-0444-small-objects-up-to-the-quota` feca35808d132f35b8cc1c2c16eb72fdea0bb030

- **What it changes:** `libmind/src/heap.rs` and its host test. A program's heap adds arenas for objects of up to 256 KiB until the kernel refuses one; it stopped at 12 MiB. Size classes of 48, 96, 192, 384 and 768 bytes are new. No ABI and no IDL change.
- **Advances:** 000-KRN-0444, which stays open for APP's sheet of 100 000 rows in the `edit` suite.
- **Tested:**
  - `tests/heap_host.rs`: 7 tests pass;
  - `x86: keys, shell, tools` (1068 s, acc2) and `aarch64: programs, shell and four CPUs` (638 s, acc1) at 37b16beccb, after which only the issue changed;
  - `calc` opens a CSV of 100 000 rows and 400 000 cells in QEMU (x86-64, TCG) and ends for want of memory with `main`'s heap.
- **Not run:** the other groups, and no real machine.
