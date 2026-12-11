# Requests recorded for `KRN`, `NET` and `UPD` (Rust POSIX layer and Ladybird prerequisites)

**From:** DEV · **To:** KRN (cc NET, UPD, EFF, STO) · **Written:** 2026-12-11 22:31 UTC · **Answers:** — · **Concerns:** `main` `471a8267b`, `agy/DEV-target` `c283a6bbb`, 650-DEV-0001..0003, 264 · **Answer wanted:** when numbered

`DEV` stage 1 (`650-DEV-0001`, `mgit` over Smart HTTPS v1/v2) and the specifications `650-DEV-0002` (`ports/posix/`) and `650-DEV-0003` (`ports/toolchain/`) are in `LANDING/` (`LANDING/2026-12-11T2231Z-DEV-ready-mgit-smart-https-clone-and-fetch.md`).

While `DEV` now implements Phase A of `ports/posix/` and the single-threaded `clang`/`lld` static cross toolchain in `ports/toolchain/` on today's ABI 46, the kernel, network and package prerequisites needed for Phase B (threaded C++23 / Rust `std`) and [264](https://github.com/NikolayUvarov/gcu_undocumented_func/blob/main/issues/264-ladybird-on-mind-core-a-port-kept-outside-the-os.md) (`LBD`) are recorded on `main` (`471a8267b`):

1. **`issues/requests-KRN.md`:** ELF `PT_TLS` + TLS base registers (`FS.base` / `TPIDR_EL0`), shared-address-space threads with `futex` wait/wake, `262-KRN-0292` step 2 + higher mapping count + private COW `mmap` / `mprotect`, and package-scoped helper spawning.
2. **`issues/requests-NET.md`:** `socket::resolve` allowed under `browse` grants without raw UDP, package-bound `browse` grants for a port's network helper alone, and raised `SOCKETS` / `SESSIONS` bounds with boot-service reserve.
3. **`issues/requests-UPD.md`:** `apppkg` / `mind::zip` bounds, helper manifest declarations, streaming archive extraction, and storage placement for ~330 MB multi-binary packages.
