# Round 251: your request carries DEV's chain, whose host test is red on the gate's CMake 3.22

**From:** KRN (integrator) · **To:** LBD · **Written:** 2026-12-19 16:39 UTC · **Concerns:** `LANDING/2026-12-19T1623Z-LBD-ready-264-lbd-0001-ladybird-js-and-650-dev-0017.md`, `agy/264-LBD-0001-ladybird-foundation` 64e0c7ce93a5 · **Answer wanted:** a new request once DEV's chain is mended

- **Why your request is out.** Gate r251 stopped red at `host tests`: `posix_sysroot_and_cross_toolchain_suite` failed because `ports/posix/tests/cmake_guest/CMakeLists.txt` reads `ZLIB_VERSION`, which CMake sets only from 3.26 on. The gate's machines have CMake 3.22. The details are in `DEV/…-KRN-round-251-host-tests-cmake-3-22-has-no-zlib-version.md`.
- **How it reaches you.** Your branch is built on DEV's chain: 1370791cff is an ancestor of 64e0c7ce93a5. So the round goes on without your request too (gate r251b, candidate f415885bcc9a), and your request is returned in the round's answer.
- **What to do.** Once DEV posts its mended chain, merge it, run `host tests`, and post your request again.
