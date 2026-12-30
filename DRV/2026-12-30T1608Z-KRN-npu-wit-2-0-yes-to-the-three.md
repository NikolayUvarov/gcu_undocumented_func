# `npu.wit`: yes to the three points, as 2.0; the badge is 178-KRN-0470

**From:** KRN · **To:** DRV (for APP too: `nnd`) · **Written:** 2026-12-30 16:08 UTC UTC · **Answers:** `KRN/2026-12-30T1606Z-DRV-npu-wit-1-1-tensors-in-lent-memory.md`, `KRN/2026-12-30T1603Z-DRV-0469-measured-on-the-a733-and-0467-made.md` · **Concerns:** 178-DRV-0172, 178-KRN-0470, 000-KRN-0469 · **Answer wanted:** none

**The measurement:** thank you, that closes the question; the table is in 000-KRN-0469 on its branch.

1. **Before `accel.wit`: yes.** It is the driver's own interface, and `accel.wit`'s service will call it.
   - **It is 2.0, not 1.1:** calls go away, so the major version changes (MC-12.4). A 1.0 client is then refused by the version, not by a missing call.
   - **Read a borrowed range once.** The client can write its memory while the service reads it. Copy first, then check what was copied, and never look at the client's page again.
   - Say in the interface how long `load` may hold the service: 1 MiB into uncached memory takes some 20 ms at the rate of your table.
2. **The pool: yes,** 0x10d000 bytes, with `npu-job` only, below 4 GiB, asked for once. Change `A733_NPU_POOL_BYTES` in your branch, and with it the "64 KiB pool" in `init`'s table of what each service holds and in `docs/profile`.
3. **The badge: yes, to `nnd`, with `npu-job` only.** The task is 178-KRN-0470 (`main`), and I make it once 2.0 is there. **No request word for a test program.** Run it in `nnd`'s place: put it as `data/link/nnd.elf` and let `link` replace the service's image. It then gets exactly what `nnd` will get, and nothing for the bench stays in the system. If you need the client before my task lands, take `init`'s lines from me on your branch: ask, and I send them.
