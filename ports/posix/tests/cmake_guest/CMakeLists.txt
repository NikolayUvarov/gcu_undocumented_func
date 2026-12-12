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

add_library(guest_c11_wide STATIC c11_wide_posix.c)
target_compile_options(guest_c11_wide PRIVATE -O2 -Wall -Wextra)

add_library(guest_cxx23_fs STATIC cxx23_streams_fs.cpp)
target_compile_options(guest_cxx23_fs PRIVATE -O2 -Wall -Wextra)

mind_add_executable(cmkguest main.cpp)
target_compile_options(cmkguest PRIVATE -O2 -Wall -Wextra)
target_link_libraries(cmkguest PRIVATE guest_cxx23_fs guest_c11_wide)
