# Shared CMake cross-compilation toolchain logic for MIND Core user space (`ports/toolchain/cmake/`, 650-DEV-0006).
# Kept strictly outside `02_build.sh` per issue 264.

if(NOT DEFINED MIND_TARGET_ARCH)
    message(FATAL_ERROR "MIND_TARGET_ARCH must be defined before including mind-common.cmake")
endif()

get_filename_component(_MIND_CMAKE_DIR "${CMAKE_CURRENT_LIST_DIR}" REALPATH)
get_filename_component(_MIND_TOOLCHAIN_DIR "${_MIND_CMAKE_DIR}/.." REALPATH)
get_filename_component(_MIND_PORTS_DIR "${_MIND_TOOLCHAIN_DIR}/.." REALPATH)

set(CMAKE_SYSTEM_NAME Generic)
set(CMAKE_SYSTEM_VERSION 1)
set(CMAKE_SYSTEM_PROCESSOR "${MIND_TARGET_ARCH}")

set(MIND_TARGET_TRIPLE "${MIND_TARGET_ARCH}-unknown-mind")
set(MIND_POSIX_INCLUDE_DIR "${_MIND_PORTS_DIR}/posix/include")
set(MIND_CHECK_ELF "${_MIND_TOOLCHAIN_DIR}/check_elf.py")

set(CMAKE_C_COMPILER "${_MIND_TOOLCHAIN_DIR}/mind-cc")
set(CMAKE_C_COMPILER_ARG1 "--target=${MIND_TARGET_TRIPLE}")
set(CMAKE_CXX_COMPILER "${_MIND_TOOLCHAIN_DIR}/mind-cxx")
set(CMAKE_CXX_COMPILER_ARG1 "--target=${MIND_TARGET_TRIPLE}")
set(CMAKE_ASM_COMPILER "${_MIND_TOOLCHAIN_DIR}/mind-cc")
set(CMAKE_ASM_COMPILER_ARG1 "--target=${MIND_TARGET_TRIPLE}")

set(CMAKE_AR "${_MIND_TOOLCHAIN_DIR}/mind-ar" CACHE FILEPATH "MIND archiver")
set(CMAKE_RANLIB "${_MIND_TOOLCHAIN_DIR}/mind-ranlib" CACHE FILEPATH "MIND ranlib")
set(CMAKE_NM "${_MIND_TOOLCHAIN_DIR}/mind-nm" CACHE FILEPATH "MIND nm")
set(CMAKE_STRIP "${_MIND_TOOLCHAIN_DIR}/mind-strip" CACHE FILEPATH "MIND strip")
set(PKG_CONFIG_EXECUTABLE "${_MIND_TOOLCHAIN_DIR}/mind-pkg-config" CACHE FILEPATH "MIND isolated pkg-config")

set(CMAKE_C_FLAGS_INIT "-fPIE -fno-plt")
set(CMAKE_CXX_FLAGS_INIT "-fPIE -fno-plt -fno-exceptions -fno-rtti -fno-threadsafe-statics")
set(CMAKE_POSITION_INDEPENDENT_CODE ON)
set(BUILD_SHARED_LIBS OFF CACHE BOOL "MIND Core ports link static-PIE only" FORCE)

# Full static-PIE link against libmind_posix.a runs during try_compile (so CheckFunctionExists/CheckSymbolExists
# verify real archive symbols), relaxing only the `.mind_request` note check on synthetic CMake scratch programs.
set(CMAKE_TRY_COMPILE_TARGET_TYPE EXECUTABLE)
get_property(_mind_in_try_compile GLOBAL PROPERTY IN_TRY_COMPILE)
if(_mind_in_try_compile)
    set(CMAKE_EXE_LINKER_FLAGS_INIT "${CMAKE_EXE_LINKER_FLAGS_INIT} -Wl,--no-require-request")
endif()

set(CMAKE_FIND_ROOT_PATH
    "${_MIND_PORTS_DIR}/posix"
    "${_MIND_PORTS_DIR}/sysroot/${MIND_TARGET_ARCH}"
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
