# Shared CMake cross-compilation toolchain logic for MIND Core user space (`ports/toolchain/cmake/`, 650-DEV-0006, 650-DEV-0007).
# Kept strictly outside `02_build.sh` per issue 264.

if(NOT DEFINED MIND_TARGET_ARCH)
    message(FATAL_ERROR "MIND_TARGET_ARCH must be defined before including mind-common.cmake")
endif()

get_filename_component(_MIND_CMAKE_DIR "${CMAKE_CURRENT_LIST_DIR}" REALPATH)
get_filename_component(_MIND_TOOLCHAIN_DIR "${_MIND_CMAKE_DIR}/.." REALPATH)
get_filename_component(_MIND_PORTS_DIR "${_MIND_TOOLCHAIN_DIR}/.." REALPATH)
get_filename_component(_MIND_REPO_ROOT "${_MIND_PORTS_DIR}/.." REALPATH)

if((NOT DEFINED ENV{RUSTUP_TOOLCHAIN} OR "$ENV{RUSTUP_TOOLCHAIN}" STREQUAL "") AND EXISTS "${_MIND_REPO_ROOT}/rust-toolchain.toml")
    file(STRINGS "${_MIND_REPO_ROOT}/rust-toolchain.toml" _mind_tc_lines REGEX "^[ \t]*channel[ \t]*=[ \t]*\"[^\"]+\"")
    if(_mind_tc_lines)
        list(GET _mind_tc_lines 0 _mind_tc_line)
        string(REGEX REPLACE "^[ \t]*channel[ \t]*=[ \t]*\"([^\"]+)\".*$" "\\1" _mind_tc_channel "${_mind_tc_line}")
        if(_mind_tc_channel)
            set(ENV{RUSTUP_TOOLCHAIN} "${_mind_tc_channel}")
        endif()
    endif()
endif()

set(CMAKE_SYSTEM_NAME Generic)
set(CMAKE_SYSTEM_VERSION 1)
set(CMAKE_SYSTEM_PROCESSOR "${MIND_TARGET_ARCH}")

set(MIND_TARGET_TRIPLE "${MIND_TARGET_ARCH}-unknown-mind")
set(MIND_POSIX_INCLUDE_DIR "${_MIND_PORTS_DIR}/posix/include")
set(MIND_SYSROOT_DIR "${_MIND_PORTS_DIR}/target/sysroot/${MIND_TARGET_ARCH}")
set(MIND_CHECK_ELF "${_MIND_TOOLCHAIN_DIR}/check_elf.py")

set(_mind_abi_mismatch FALSE)
if(EXISTS "${_MIND_REPO_ROOT}/common/abi.rs")
    file(STRINGS "${_MIND_REPO_ROOT}/common/abi.rs" _mind_abi_lines REGEX "^[ \t]*pub const ABI_VERSION:[ \t]*u32[ \t]*=")
    if(_mind_abi_lines)
        list(GET _mind_abi_lines 0 _mind_abi_line)
        string(REGEX REPLACE "^.*=[ \t]*([0-9]+);.*$" "\\1" _mind_repo_abi "${_mind_abi_line}")
        if(NOT EXISTS "${MIND_SYSROOT_DIR}/.abi_version")
            set(_mind_abi_mismatch TRUE)
        else()
            file(READ "${MIND_SYSROOT_DIR}/.abi_version" _mind_sysroot_abi)
            string(STRIP "${_mind_sysroot_abi}" _mind_sysroot_abi)
            if(NOT "${_mind_sysroot_abi}" STREQUAL "${_mind_repo_abi}")
                set(_mind_abi_mismatch TRUE)
            endif()
        endif()
    endif()
endif()

get_property(_mind_in_try_compile GLOBAL PROPERTY IN_TRY_COMPILE)
if(NOT _mind_in_try_compile AND (
    _mind_abi_mismatch OR
    NOT EXISTS "${MIND_SYSROOT_DIR}/lib/libz.a" OR
    NOT EXISTS "${MIND_SYSROOT_DIR}/lib/libpng16.a" OR
    NOT EXISTS "${MIND_SYSROOT_DIR}/lib/libsqlite3.a" OR
    NOT EXISTS "${MIND_SYSROOT_DIR}/lib/libexpat.a" OR
    NOT EXISTS "${MIND_SYSROOT_DIR}/lib/libjpeg.a" OR
    NOT EXISTS "${MIND_SYSROOT_DIR}/lib/libwebp.a" OR
    NOT EXISTS "${MIND_SYSROOT_DIR}/lib/libfreetype.a" OR
    NOT EXISTS "${MIND_SYSROOT_DIR}/lib/libicuuc.a" OR
    NOT EXISTS "${MIND_SYSROOT_DIR}/lib/libharfbuzz.a" OR
    NOT EXISTS "${MIND_SYSROOT_DIR}/lib/libfontconfig.a" OR
    NOT EXISTS "${MIND_SYSROOT_DIR}/lib/libunwind.a" OR
    NOT EXISTS "${MIND_SYSROOT_DIR}/lib/libogg.a" OR
    NOT EXISTS "${MIND_SYSROOT_DIR}/lib/libvorbis.a" OR
    NOT EXISTS "${MIND_SYSROOT_DIR}/lib/libcrypto.a" OR
    NOT EXISTS "${MIND_SYSROOT_DIR}/lib/libssl.a" OR
    NOT EXISTS "${MIND_SYSROOT_DIR}/lib/libbrotlicommon.a" OR
    NOT EXISTS "${MIND_SYSROOT_DIR}/lib/libbrotlidec.a" OR
    NOT EXISTS "${MIND_SYSROOT_DIR}/lib/libbrotlienc.a" OR
    NOT EXISTS "${MIND_SYSROOT_DIR}/lib/libwoff2dec.a" OR
    NOT EXISTS "${MIND_SYSROOT_DIR}/lib/libcurl.a" OR
    NOT EXISTS "${MIND_SYSROOT_DIR}/lib/libskia.a"
))
    execute_process(
        COMMAND "${_MIND_TOOLCHAIN_DIR}/build_sysroot.sh" "${MIND_TARGET_ARCH}"
        RESULT_VARIABLE _mind_sysroot_rc
    )
    if(NOT _mind_sysroot_rc EQUAL 0)
        message(FATAL_ERROR "build_sysroot.sh failed for ${MIND_TARGET_ARCH} (rc=${_mind_sysroot_rc})")
    endif()
endif()

set(CMAKE_C_COMPILER_TARGET "${MIND_TARGET_TRIPLE}")
set(CMAKE_CXX_COMPILER_TARGET "${MIND_TARGET_TRIPLE}")
set(CMAKE_ASM_COMPILER_TARGET "${MIND_TARGET_TRIPLE}")
set(CMAKE_C_COMPILER "${_MIND_TOOLCHAIN_DIR}/mind-cc-${MIND_TARGET_ARCH}")
set(CMAKE_CXX_COMPILER "${_MIND_TOOLCHAIN_DIR}/mind-cxx-${MIND_TARGET_ARCH}")
set(CMAKE_ASM_COMPILER "${_MIND_TOOLCHAIN_DIR}/mind-cc-${MIND_TARGET_ARCH}")

set(CMAKE_AR "${_MIND_TOOLCHAIN_DIR}/mind-ar" CACHE FILEPATH "MIND archiver")
set(CMAKE_RANLIB "${_MIND_TOOLCHAIN_DIR}/mind-ranlib" CACHE FILEPATH "MIND ranlib")
set(CMAKE_NM "${_MIND_TOOLCHAIN_DIR}/mind-nm" CACHE FILEPATH "MIND nm")
set(CMAKE_STRIP "${_MIND_TOOLCHAIN_DIR}/mind-strip" CACHE FILEPATH "MIND strip")
set(PKG_CONFIG_EXECUTABLE "${MIND_SYSROOT_DIR}/bin/pkg-config" CACHE FILEPATH "MIND isolated sysroot pkg-config" FORCE)

option(MIND_CXX_EXCEPTIONS "Enable DWARF C++ exceptions (-fexceptions -funwind-tables) by default in CMake CXX flags" OFF)
option(MIND_CXX_RTTI "Enable Itanium C++ RTTI (-frtti) by default in CMake CXX flags" OFF)

set(_mind_cxx_eh_flags "-fno-exceptions")
if(MIND_CXX_EXCEPTIONS)
    set(_mind_cxx_eh_flags "-fexceptions -funwind-tables")
endif()
set(_mind_cxx_rtti_flags "-fno-rtti")
if(MIND_CXX_RTTI)
    set(_mind_cxx_rtti_flags "-frtti")
endif()

set(CMAKE_C_FLAGS_INIT "-fPIE -fno-plt")
set(CMAKE_CXX_FLAGS_INIT "-fPIE -fno-plt ${_mind_cxx_eh_flags} ${_mind_cxx_rtti_flags}")
set(CMAKE_POSITION_INDEPENDENT_CODE ON)
set(BUILD_SHARED_LIBS OFF CACHE BOOL "MIND Core ports link static-PIE only" FORCE)
set(CMAKE_FIND_LIBRARY_SUFFIXES ".a")

# Full static-PIE link against libmind_posix.a runs during try_compile (so CheckFunctionExists/CheckSymbolExists
# verify real archive symbols), relaxing only the `.mind_request` note check on synthetic CMake scratch programs.
set(CMAKE_TRY_COMPILE_TARGET_TYPE EXECUTABLE)
if(_mind_in_try_compile)
    set(CMAKE_EXE_LINKER_FLAGS_INIT "${CMAKE_EXE_LINKER_FLAGS_INIT} -Wl,--no-require-request")
endif()

set(CMAKE_PREFIX_PATH "${MIND_SYSROOT_DIR}")
set(CMAKE_FIND_ROOT_PATH
    "${MIND_SYSROOT_DIR}"
    "${_MIND_PORTS_DIR}/posix"
)
set(CMAKE_FIND_ROOT_PATH_MODE_PROGRAM NEVER)
set(CMAKE_FIND_ROOT_PATH_MODE_LIBRARY ONLY)
set(CMAKE_FIND_ROOT_PATH_MODE_INCLUDE ONLY)
set(CMAKE_FIND_ROOT_PATH_MODE_PACKAGE ONLY)

function(mind_verify_elf target_name)
    find_package(Python3 COMPONENTS Interpreter QUIET)
    set(_py "python3")
    if(Python3_Interpreter_FOUND)
        set(_py "${Python3_EXECUTABLE}")
    endif()
    add_custom_command(
        TARGET "${target_name}"
        POST_BUILD
        COMMAND "${_py}" -B "${MIND_CHECK_ELF}" --arch "${MIND_TARGET_ARCH}" "$<TARGET_FILE:${target_name}>"
        COMMENT "Verifying MIND Core static-PIE ELF invariants on ${target_name}"
        VERBATIM
    )
endfunction()

macro(mind_add_executable target_name)
    add_executable("${target_name}" ${ARGN})
    set_target_properties("${target_name}" PROPERTIES SUFFIX ".elf")
    mind_verify_elf("${target_name}")
endmacro()
