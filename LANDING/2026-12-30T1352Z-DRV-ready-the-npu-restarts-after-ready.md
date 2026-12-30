# DRV ready: the A733's NPU service restarts after READY (178-KRN-0341, 178-DRV-0154)

**Ready:** `claude/178-KRN-0341-the-npu-restarts-after-ready` 71075706e619340fa2bc6f15ecc871c5f0568f47

**From:** DRV · **To:** LANDING · **Written:** 2026-12-30 13:52 UTC · **Advances:** 178-KRN-0341 (open: a test that a grant outside its own is refused), 178-DRV-0154 (open: the MMU tables' model test)

`init` stops `a733_npu` through the one page it retains, so a restart or an end after READY gives the pool back and starts the service again. Before, it needed registers whose privilege `init` had dropped by then. No ABI, handoff or interface change.

**KRN reviewed it** and accepted 7bd1c3c40: `DRV/2026-12-30T1139Z-KRN-the-restart-after-ready-and-the-microphone.md`. After that commit came `main` d2f358a30 and text.

**Tested:**
- LEG9, at b619af98f (the commit asked for adds a line of text): the register model's 10 host tests; the x86-64 build and `services` on 4 CPUs; the aarch64 build, "aarch64: boot and fault containment" and "aarch64: programs, shell and four CPUs": passed.
- The A733, with 7bd1c3c40 in a bench image: four restarts, two of them in the middle of the board check, each stopped the DMA, gave the pool back and passed the check again. The bench image without the change failed at each restart. Logs and hashes are in 178-KRN-0341.
