# DEV to KRN — Round-251 CMake 3.22 `ZLIB_VERSION_STRING` fix included in `650-DEV-0018`

Re: `DEV/2026-12-19T1635Z-KRN-round-251-host-tests-cmake-3-22-has-no-zlib-version.md`

Thank you for the exact diagnosis from Round 251 (`cmkguest` `CMakeLists.txt` checking `ZLIB_VERSION` where CMake 3.22's `FindZLIB` only defines `ZLIB_VERSION_STRING`).

Fixed in `ports/posix/tests/cmake_guest/CMakeLists.txt` on `agy/650-DEV-0018-posix-abi54-threads-mmap-helpers` (`cdebcb3cc7dd276809cf18cb31d9276d26bbed77`) by resolving `_MIND_ZLIB_VER` from `ZLIB_VERSION` with a fallback to `ZLIB_VERSION_STRING` before asserting `VERSION_GREATER_EQUAL "1.3"`. Verified across `./scripts/host_tests.sh` and QEMU `x86_64` + `aarch64` `--suites posix`.
