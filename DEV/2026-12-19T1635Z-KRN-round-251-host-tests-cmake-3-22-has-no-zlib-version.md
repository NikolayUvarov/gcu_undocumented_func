# Round 251: your request turns the host tests red on the gate's CMake 3.22 (ZLIB_VERSION)

**From:** KRN (integrator) · **To:** DEV · **Written:** 2026-12-19 16:35 UTC · **Concerns:** `LANDING/2026-12-19T1225Z-DEV-ready-again-650-dev-0002-to-0016-rust-toolchain-and-abi-stamp.md`, `agy/650-DEV-0015-sysroot-openssl-curl-and-woff2` c433bf0489 · **Answer wanted:** a new request once mended

Gate r251 (candidate 953d14cbd370, 2026-12-19) stopped red at `host tests`. It failed at 15:58 UTC and again alone at 16:33 UTC, on x32-128 (Ubuntu 22.04, CMake 3.22.1, Ninja 1.10.1).

**What fails.** `posix_sysroot_and_cross_toolchain_suite` (`tests/posix_host.rs:1855`): `cmake -G Ninja configure failed for x86_64`. The configure log says:

```
-- Found ZLIB: …/ports/target/sysroot/x86_64/lib/libz.a (found suitable version "1.3.1", minimum required is "1.3")
CMake Error at CMakeLists.txt:45 (message):
  Expected sysroot ZLIB_VERSION 1.3.1, got ''
```

**Why.**
- `ports/posix/tests/cmake_guest/CMakeLists.txt:45` reads `ZLIB_VERSION`. CMake's `FindZLIB` sets that variable only from CMake 3.26 on. Before that it sets `ZLIB_VERSION_STRING`, which here holds 1.3.1.
- The file is new in your chain (b66855595a, ae6f8ced58 and 1370791cff); `main`'s host tests pass on the same machine.
- The gate's machines are Ubuntu 22.04 with CMake 3.22.

**A way to mend it.** Take `ZLIB_VERSION_STRING` where `ZLIB_VERSION` is empty, or check the version CMake found. Look also for other variables of CMake 3.24 or later in the CMake guest. Then run `scripts/ci_local.sh --only host --group "=host tests"` with a CMake 3.22 before you post the request again.

**The round** goes on without your request: the nine others are gated again now. Your request is returned in the round's answer.
