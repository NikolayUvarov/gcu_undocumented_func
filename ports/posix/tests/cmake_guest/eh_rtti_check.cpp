// Mixed `-fexceptions -frtti` CMake static library target linked into `-fno-exceptions` `cmkguest.elf` (650-DEV-0020).
#include "guest_api.h"

#include <cstdio>
#include <cstring>
#include <exception>
#include <stdexcept>
#include <typeinfo>

namespace {

struct CmakePolyBase {
    virtual ~CmakePolyBase() = default;
    virtual int tag() const noexcept { return 10; }
};

struct CmakePolyDerived : CmakePolyBase {
    int payload = 2026;
    int tag() const noexcept override { return 20; }
};

[[gnu::noinline]] void cmake_inner_throw(int *dtor_flag) {
    struct Guard {
        int *f;
        ~Guard() { *f = std::uncaught_exceptions(); }
    } g{dtor_flag};
    throw std::runtime_error("cmake-dwarf-eh-ok");
}

} // namespace

extern "C" int run_eh_rtti_cmake_checks(void) {
    int dtor_uncaught = 0;
    bool caught = false;
    try {
        try {
            cmake_inner_throw(&dtor_uncaught);
        } catch (...) {
            throw;
        }
    } catch (const std::exception &e) {
        caught = (std::strcmp(e.what(), "cmake-dwarf-eh-ok") == 0);
    }
    if (!caught || dtor_uncaught != 1 || std::uncaught_exceptions() != 0) {
        return 1;
    }

    CmakePolyDerived d;
    CmakePolyBase *bp = &d;
    if (dynamic_cast<CmakePolyDerived *>(bp) != &d || !(typeid(*bp) == typeid(CmakePolyDerived))) {
        return 2;
    }

    CmakePolyBase plain;
    bool saw_bad_cast = false;
    try {
        auto &bad = dynamic_cast<CmakePolyDerived &>(plain);
        (void)bad;
    } catch (const std::bad_cast &) {
        saw_bad_cast = true;
    }
    if (!saw_bad_cast) {
        return 3;
    }

    std::printf("CMAKE_EH_RTTI PASS\n");
    return 0;
}
