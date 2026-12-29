# Static-PIE vcpkg target triplet for MIND Core AArch64 (`aarch64-unknown-mind`, 650-DEV-0003, 650-DEV-0020).
set(VCPKG_TARGET_ARCHITECTURE arm64)
set(VCPKG_CRT_LINKAGE static)
set(VCPKG_LIBRARY_LINKAGE static)
set(VCPKG_CMAKE_SYSTEM_NAME Generic)
set(VCPKG_C_FLAGS "-fPIE -fno-plt")
set(VCPKG_CXX_FLAGS "-fPIE -fno-plt -fexceptions -funwind-tables -frtti")

get_filename_component(_MIND_VCPKG_TRIPLET_DIR "${CMAKE_CURRENT_LIST_DIR}" REALPATH)
get_filename_component(VCPKG_CHAINLOAD_TOOLCHAIN_FILE "${_MIND_VCPKG_TRIPLET_DIR}/../../cmake/aarch64-unknown-mind.cmake" REALPATH)
