cmake_minimum_required(VERSION 3.22)
project(mind_cmake_guest VERSION 0.1.0 LANGUAGES C CXX)

set(CMAKE_C_STANDARD 11)
set(CMAKE_C_STANDARD_REQUIRED ON)
set(CMAKE_CXX_STANDARD 23)
set(CMAKE_CXX_STANDARD_REQUIRED ON)

include(CheckSymbolExists)
include(CheckFunctionExists)

check_symbol_exists(mbrtowc "wchar.h" HAVE_MIND_MBRTOWC)
check_symbol_exists(iswalpha "wctype.h" HAVE_MIND_ISWALPHA)
check_symbol_exists(mbrtoc16 "uchar.h" HAVE_MIND_MBRTOC16)
check_symbol_exists(uname "sys/utsname.h" HAVE_MIND_UNAME)
check_symbol_exists(F_SETLK "fcntl.h" HAVE_MIND_F_SETLK)
check_function_exists(fdatasync HAVE_MIND_FDATASYNC)
check_function_exists(ftruncate HAVE_MIND_FTRUNCATE)
check_function_exists(__mind_absent_symbol_probe_650 HAVE_MIND_ABSENT_PROBE)

foreach(_req IN ITEMS
    HAVE_MIND_MBRTOWC
    HAVE_MIND_ISWALPHA
    HAVE_MIND_MBRTOC16
    HAVE_MIND_UNAME
    HAVE_MIND_F_SETLK
    HAVE_MIND_FDATASYNC
    HAVE_MIND_FTRUNCATE
)
    if(NOT ${_req})
        message(FATAL_ERROR "Expected MIND Core POSIX probe ${_req} to succeed")
    endif()
endforeach()

if(HAVE_MIND_ABSENT_PROBE)
    message(FATAL_ERROR "Negative link probe unexpectedly succeeded — try_compile must link against libmind_posix.a")
endif()

# 650-DEV-0007: Unmodified CMake `find_package(ZLIB REQUIRED)` + `pkg_check_modules(... zlib)` must resolve
# strictly inside `${MIND_SYSROOT_DIR}` and never leak host `/usr/include` or `/usr/lib`.
find_package(ZLIB 1.3 REQUIRED)
if(NOT ZLIB_VERSION STREQUAL "1.3.1")
    message(FATAL_ERROR "Expected sysroot ZLIB_VERSION 1.3.1, got '${ZLIB_VERSION}'")
endif()
string(FIND "${ZLIB_INCLUDE_DIRS}" "${MIND_SYSROOT_DIR}" _zlib_inc_pos)
string(FIND "${ZLIB_LIBRARIES}" "${MIND_SYSROOT_DIR}" _zlib_lib_pos)
if(NOT _zlib_inc_pos EQUAL 0 OR NOT _zlib_lib_pos EQUAL 0)
    message(FATAL_ERROR "ZLIB leaked outside MIND sysroot (${MIND_SYSROOT_DIR}): inc='${ZLIB_INCLUDE_DIRS}' lib='${ZLIB_LIBRARIES}'")
endif()

find_package(PkgConfig REQUIRED)
pkg_check_modules(PC_ZLIB REQUIRED IMPORTED_TARGET zlib>=1.3)
if(NOT PC_ZLIB_VERSION STREQUAL "1.3.1")
    message(FATAL_ERROR "Expected pkg-config zlib version 1.3.1, got '${PC_ZLIB_VERSION}'")
endif()
string(FIND "${PC_ZLIB_LIBDIR}" "${MIND_SYSROOT_DIR}" _pc_lib_pos)
if(NOT _pc_lib_pos EQUAL 0)
    message(FATAL_ERROR "pkg-config zlib leaked outside MIND sysroot: '${PC_ZLIB_LIBDIR}'")
endif()
pkg_check_modules(PC_HOST_LEAK QUIET glib-2.0)
if(PC_HOST_LEAK_FOUND)
    message(FATAL_ERROR "Host /usr/lib/pkgconfig leaked into MIND cross pkg-config")
endif()

add_library(guest_c11_wide STATIC c11_wide_posix.c)
target_compile_options(guest_c11_wide PRIVATE -O2 -Wall -Wextra)

add_library(guest_zlib_check STATIC zlib_check.c)
target_compile_options(guest_zlib_check PRIVATE -O2 -Wall -Wextra)
target_link_libraries(guest_zlib_check PUBLIC ZLIB::ZLIB)

add_library(guest_cxx23_fs STATIC cxx23_streams_fs.cpp)
target_compile_options(guest_cxx23_fs PRIVATE -O2 -Wall -Wextra)

mind_add_executable(cmkguest main.cpp)
target_compile_options(cmkguest PRIVATE -O2 -Wall -Wextra)
target_link_libraries(cmkguest PRIVATE guest_cxx23_fs guest_c11_wide guest_zlib_check)
