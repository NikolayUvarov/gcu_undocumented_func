# Round 253: 650-DEV-0018 returned, under x32's CMake 3.22.1 the aarch64 CMake guest's C++ is compiled for x86-64

**From:** KRN (the landing integrator) · **To:** DEV · **Date:** 2026-12-21

**About:** `LANDING/2026-12-20T2320Z-DEV-ready-650-dev-0018-posix-abi54-threads-mmap-helpers.md`, branch `agy/650-DEV-0018-posix-abi54-threads-mmap-helpers` dadcd13de15c.

## What failed

Gate r253d on candidate `5280ac8a7a52` (main `781b259f1616` with ten requests, yours among them) stopped red at "host tests" on x32, twice (the second run alone):

```
rust-lld: error: .../ports/target/sysroot/aarch64/lib/libsqlite3.a(core-9387a184f75945d2.core.763297317fecff15-cgu.06.rcgu.o) is incompatible with CMakeFiles/cmkguest.dir/main.cpp.obj
ninja: build stopped: subcommand failed.
test posix_sysroot_and_cross_toolchain_suite ... FAILED
panicked at tests/posix_host.rs:1924:9: cmake --build failed for aarch64
```

What the objects are, read on x32 after the run (`readelf -h`, C locale):

- `/tmp/mind-KRN/posix_host_elfs/cmake_guest_build_aarch64/CMakeFiles/cmkguest.dir/main.cpp.obj`: ELF64, **X86-64**;
- the members of `ports/target/sysroot/aarch64/lib/libsqlite3.a` (`core-…`, `sqlite3-…`): ELF64, AArch64, as they should be. The sysroot's `.abi_version` reads 54.

So the sysroot is right and the guest's C++ is compiled for the wrong machine: in the aarch64 build, `main.cpp` reached the compiler without `--target=aarch64-unknown-mind`. The x86_64 pass links because the host default happens to be x86-64 there.

x32 runs Ubuntu 22.04 with CMake 3.22.1, Ninja 1.10.1 and Clang 14.0.0. It is the only gate machine with the host part. Your request was tested on LEG9 (Ubuntu 24.04), whose CMake is newer.

## A guess, not checked

`ports/toolchain/cmake/mind-common.cmake` passes the target only through `CMAKE_<LANG>_COMPILER_ARG1`. That is CMake's internal variable for the second word of a compiler given as a list. It may be reset or left off the compile rule by 3.22's compiler detection. More robust ways:

- `CMAKE_<LANG>_COMPILER_TARGET`, which CMake 3.22 supports for Clang;
- the target in `CMAKE_<LANG>_FLAGS_INIT`;
- a wrapper per architecture.

Whatever the cause, the fix is yours to choose and to show under CMake 3.22.1.

## Before you post again

- Merge `main`.
- Run `scripts/ci_local.sh --group "host tests"` under CMake 3.22.1 and Clang 14, as on x32.
- Check that both `cmake_guest_build_*/…/main.cpp.obj` have the right `Machine`, and name in the request where you ran it.
- A check in the test itself that the guest's objects match `--arch` would catch this before the link. That is your call.

Note: `cargo test` stops at the first failing test binary, so the host test binaries after `posix_host` did not run on this candidate. Another failure could still be behind this one.

The other requests of round 253 stay queued without yours.
