// End-to-end multi-threaded DWARF C++23 exceptions (`-fexceptions`) & Itanium RTTI (`-frtti`)
// verification suite for MIND Core (`ports/libunwind/`, `ports/posix/src/cxx_rt.rs`, 650-DEV-0020).
#include <atomic>
#include <cmath>
#include <cstdint>
#include <cstdio>
#include <cstring>
#include <exception>
#include <new>
#include <optional>
#include <stdexcept>
#include <string>
#include <thread>
#include <typeinfo>
#include <variant>
#include <vector>

#include <mind/request.h>

MIND_REQUEST(MIND_REQUEST_CONSOLE | MIND_REQUEST_FILES, 64);
MIND_ABOUT("eh_rtti_smoke — DWARF C++23 exceptions & Itanium RTTI verification (650-DEV-0020)");

namespace {

// ============================================================================
// 1. Multi-frame stack unwinding, LIFO RAII destructors, FP & >6-arg stack CFA
// ============================================================================

struct OrderLog {
    int steps[16]{};
    int count = 0;

    void record(int id) noexcept {
        if (count < 16) {
            steps[count++] = id;
        }
    }
};

struct RaiiProbe {
    OrderLog *log;
    int id;
    int *uncaught_out;

    RaiiProbe(OrderLog *l, int i, int *u = nullptr) noexcept
        : log(l), id(i), uncaught_out(u) {}

    ~RaiiProbe() {
        if (uncaught_out) {
            *uncaught_out = std::uncaught_exceptions();
        }
        if (log) {
            log->record(id);
        }
    }
};

struct NestedDtorProbe {
    int *outer_uncaught;
    int *inner_uncaught;

    ~NestedDtorProbe() {
        *outer_uncaught = std::uncaught_exceptions();
        try {
            struct InnerGuard {
                int *dst;
                ~InnerGuard() { *dst = std::uncaught_exceptions(); }
            } ig{inner_uncaught};
            throw std::invalid_argument("nested-in-dtor");
        } catch (const std::logic_error &) {
            // Swallowed locally while outer unwind remains in flight!
        }
    }
};

[[gnu::noinline]] int stack_args_leaf_throw(
    OrderLog *log,
    int a1, int a2, int a3, int a4,
    int a5, int a6, int a7, int a8, int a9) {
    RaiiProbe g4(log, 4);
    int sum = a1 + a2 + a3 + a4 + a5 + a6 + a7 + a8 + a9;
    if (sum > 0) {
        throw std::out_of_range("leaf-9-args-throw");
    }
    return sum;
}

[[gnu::noinline]] double frame_level_3(OrderLog *log, double seed, int *uncaught_in_dtor) {
    RaiiProbe g3(log, 3, uncaught_in_dtor);
    double fp_saved = seed * 1.25 + 3.5;
    int r = stack_args_leaf_throw(log, 1, 2, 3, 4, 5, 6, 7, 8, 9);
    return fp_saved + static_cast<double>(r);
}

[[gnu::noinline]] double frame_level_2(
    OrderLog *log,
    double seed,
    int *uncaught_in_dtor,
    int *nested_outer_u,
    int *nested_inner_u) {
    RaiiProbe g2(log, 2);
    NestedDtorProbe nested{nested_outer_u, nested_inner_u};
    double local_d = seed * 2.0 + 0.75;
    return frame_level_3(log, local_d, uncaught_in_dtor) + local_d;
}

[[gnu::noinline]] double frame_level_1(
    OrderLog *log,
    double seed,
    int *uncaught_in_dtor,
    int *nested_outer_u,
    int *nested_inner_u) {
    RaiiProbe g1(log, 1);
    return frame_level_2(log, seed, uncaught_in_dtor, nested_outer_u, nested_inner_u);
}

int test_multiframe_lifo_unwinding_and_uncaught() {
    if (std::uncaught_exceptions() != 0) {
        std::printf("EH_FAIL: initial uncaught_exceptions=%d\n", std::uncaught_exceptions());
        return 1;
    }

    OrderLog log{};
    int uncaught_in_d3 = -1;
    int nested_outer_u = -1;
    int nested_inner_u = -1;
    int uncaught_in_catch = -1;

    // Live FP variables across throwing call verify AArch64 d8..d15 callee-saved CFI restoration!
    volatile double seed_in = 6.0;
    double fp_a = seed_in * 3.125;   // 18.75
    double fp_b = seed_in + 101.25;  // 107.25
    double fp_c = fp_b - fp_a;       // 88.5
    bool caught = false;

    try {
        double res = frame_level_1(&log, fp_a, &uncaught_in_d3, &nested_outer_u, &nested_inner_u);
        std::printf("EH_FAIL: unexpected return %f\n", res);
        return 2;
    } catch (const std::logic_error &e) {
        caught = true;
        uncaught_in_catch = std::uncaught_exceptions();
        if (std::strcmp(e.what(), "leaf-9-args-throw") != 0) {
            std::printf("EH_FAIL: wrong what()='%s'\n", e.what());
            return 3;
        }
    }

    if (!caught) {
        std::printf("EH_FAIL: logic_error not caught\n");
        return 4;
    }
    if (log.count != 4 || log.steps[0] != 4 || log.steps[1] != 3 || log.steps[2] != 2 || log.steps[3] != 1) {
        std::printf("EH_FAIL: LIFO order mismatch count=%d [%d,%d,%d,%d]\n",
                    log.count, log.steps[0], log.steps[1], log.steps[2], log.steps[3]);
        return 5;
    }
    if (uncaught_in_d3 != 1 || nested_outer_u != 1 || nested_inner_u != 2
        || uncaught_in_catch != 0 || std::uncaught_exceptions() != 0) {
        std::printf("EH_FAIL: uncaught counts d3=%d outer=%d inner=%d catch=%d after=%d\n",
                    uncaught_in_d3, nested_outer_u, nested_inner_u, uncaught_in_catch,
                    std::uncaught_exceptions());
        return 6;
    }
    if (std::fabs((fp_a + fp_b + fp_c) - 214.5) > 1e-9) {
        std::printf("EH_FAIL: callee-saved FP registers corrupted (%f, %f, %f)\n", fp_a, fp_b, fp_c);
        return 7;
    }
    std::printf("EH_MULTIFRAME_LIFO_UNCAUGHT PASS\n");
    return 0;
}

// ============================================================================
// 2. Polymorphic base catches, multiple-inheritance offset adjustment & rethrow
// ============================================================================

struct ExtraTag {
    std::uint64_t pad = 0xABCD1234ULL;
    int code = 0;
    explicit ExtraTag(int c) noexcept : code(c) {}
    virtual ~ExtraTag() = default;
    virtual int tag_code() const noexcept { return code; }
};

struct TrackedDerivedError : std::runtime_error, ExtraTag {
    std::atomic<int> *dtor_counter;
    int detail;

    TrackedDerivedError(const char *msg, int c, std::atomic<int> *cnt)
        : std::runtime_error(msg), ExtraTag(c), dtor_counter(cnt), detail(c * 10) {}

    TrackedDerivedError(const TrackedDerivedError &o) noexcept
        : std::runtime_error(o), ExtraTag(o.code), dtor_counter(o.dtor_counter), detail(o.detail) {}

    ~TrackedDerivedError() noexcept override {
        if (dtor_counter) {
            dtor_counter->fetch_add(1, std::memory_order_seq_cst);
        }
    }
};

[[gnu::noinline]] void throw_tracked_error(const char *msg, int code, std::atomic<int> *cnt) {
    throw TrackedDerivedError(msg, code, cnt);
}

int test_polymorphic_catch_and_rethrow() {
    std::atomic<int> dtors{0};
    const void *inner_addr = nullptr;
    const void *outer_rt_addr = nullptr;
    bool saw_rethrow_cleanup = false;

    // A. Polymorphic catch as `std::runtime_error&` after `catch (...) { ...; throw; }`
    try {
        try {
            throw_tracked_error("poly-mind-error", 77, &dtors);
        } catch (...) {
            if (dtors.load() != 0) {
                std::printf("EH_FAIL: exception destroyed before rethrow (%d)\n", dtors.load());
                return 10;
            }
            saw_rethrow_cleanup = true;
            throw;
        }
    } catch (const std::runtime_error &re) {
        outer_rt_addr = &re;
        if (dtors.load() != 0) {
            std::printf("EH_FAIL: exception destroyed while outer catch active (%d)\n", dtors.load());
            return 11;
        }
        if (std::strcmp(re.what(), "poly-mind-error") != 0) {
            std::printf("EH_FAIL: rethrow what()='%s'\n", re.what());
            return 12;
        }
        auto *as_derived = dynamic_cast<const TrackedDerivedError *>(&re);
        if (!as_derived || as_derived->detail != 770 || as_derived->tag_code() != 77) {
            std::printf("EH_FAIL: dynamic_cast on rethrown runtime_error failed\n");
            return 13;
        }
        inner_addr = as_derived;
    }

    if (!saw_rethrow_cleanup || inner_addr == nullptr || outer_rt_addr == nullptr || dtors.load() != 1) {
        std::printf("EH_FAIL: post-rethrow dtor count=%d (expected 1)\n", dtors.load());
        return 14;
    }

    // B. Catch same hierarchy via root `const std::exception&` AND via secondary non-zero-offset base `const ExtraTag&`!
    dtors.store(0);
    try {
        throw_tracked_error("via-std-exception", 91, &dtors);
    } catch (const std::exception &ex) {
        if (std::strcmp(ex.what(), "via-std-exception") != 0) {
            return 15;
        }
    }
    if (dtors.load() != 1) {
        return 16;
    }

    dtors.store(0);
    try {
        throw_tracked_error("via-secondary-base", 53, &dtors);
    } catch (const ExtraTag &tag) {
        if (tag.pad != 0xABCD1234ULL || tag.tag_code() != 53) {
            std::printf("EH_FAIL: secondary base adjusted_ptr wrong pad=%llx code=%d\n",
                        static_cast<unsigned long long>(tag.pad), tag.tag_code());
            return 17;
        }
    }
    if (dtors.load() != 1) {
        return 18;
    }

    // C. Pointer catches (`const ExtraTag*`, `const char*`, `nullptr`) + `std::exception_ptr` + optional/variant!
    TrackedDerivedError local_err("ptr-catch", 64, nullptr);
    try {
        TrackedDerivedError *p = &local_err;
        throw p;
    } catch (const ExtraTag *tp) {
        if (!tp || tp->tag_code() != 64) {
            return 19;
        }
    }

    try {
        throw "mind-cstr-literal";
    } catch (const char *s) {
        if (!s || std::strcmp(s, "mind-cstr-literal") != 0) {
            return 20;
        }
    }

    try {
        throw nullptr;
    } catch (const ExtraTag *np) {
        if (np != nullptr) {
            return 21;
        }
    }

    std::exception_ptr saved_ep;
    dtors.store(0);
    try {
        throw_tracked_error("via-exception-ptr", 33, &dtors);
    } catch (...) {
        saved_ep = std::current_exception();
    }
    if (!saved_ep || dtors.load() != 0) {
        std::printf("EH_FAIL: exception_ptr failed to retain primary exception (dtors=%d)\n", dtors.load());
        return 22;
    }
    try {
        std::rethrow_exception(saved_ep);
    } catch (const std::runtime_error &re) {
        if (std::strcmp(re.what(), "via-exception-ptr") != 0) {
            return 23;
        }
    }
    saved_ep = nullptr;
    if (dtors.load() != 1) {
        std::printf("EH_FAIL: exception_ptr release dtor count=%d\n", dtors.load());
        return 24;
    }

    bool opt_caught = false;
    try {
        std::optional<int> empty_opt;
        (void)empty_opt.value();
    } catch (const std::bad_optional_access &boa) {
        opt_caught = (std::strcmp(boa.what(), "std::bad_optional_access") == 0);
    }

    bool var_caught = false;
    try {
        std::variant<int, std::string> v(123);
        (void)std::get<std::string>(v);
    } catch (const std::bad_variant_access &bva) {
        var_caught = (std::strcmp(bva.what(), "std::bad_variant_access") == 0);
    }
    if (!opt_caught || !var_caught) {
        return 25;
    }

    std::printf("EH_POLYMORPHIC_RETHROW PASS\n");
    return 0;
}

// ============================================================================
// 3. Full Itanium RTTI (`dynamic_cast<T*>`, `dynamic_cast<T&>` `bad_cast`, VMI diamond, `typeid`)
// ============================================================================

struct VBase {
    int vb = 100;
    virtual ~VBase() = default;
    virtual int kind() const noexcept { return 1; }
};

struct VLeft : virtual VBase {
    int vl = 200;
    int kind() const noexcept override { return 2; }
};

struct VRight : virtual VBase {
    int vr = 300;
    int kind() const noexcept override { return 3; }
};

struct VDiamond : VLeft, VRight {
    int vd = 400;
    int kind() const noexcept override { return 4; }
};

struct UnrelatedBranch : virtual VBase {
    int vu = 999;
    int kind() const noexcept override { return 9; }
};

struct AmbigRoot {
    int ar = 10;
    virtual ~AmbigRoot() = default;
};
struct AmbigA : AmbigRoot { int aa = 20; };
struct AmbigB : AmbigRoot { int ab = 30; };
struct AmbigSide {
    int s = 50;
    virtual ~AmbigSide() = default;
};
struct AmbigMost : AmbigA, AmbigB, AmbigSide { int am = 40; };

int test_rtti_dynamic_cast_and_typeid() {
    VDiamond diamond;
    UnrelatedBranch other;

    VBase *base_d = &diamond;
    VBase *base_o = &other;
    VLeft *left_d = &diamond;

    // 1. Virtual base -> most-derived & virtual sibling cross-cast
    auto *dc_diamond = dynamic_cast<VDiamond *>(base_d);
    if (dc_diamond != &diamond || dc_diamond->vd != 400 || dc_diamond->vl != 200 || dc_diamond->vr != 300) {
        std::printf("EH_FAIL: VBase* -> VDiamond* dynamic_cast failed\n");
        return 30;
    }
    auto *dc_cross = dynamic_cast<VRight *>(left_d);
    if (dc_cross != static_cast<VRight *>(&diamond) || dc_cross->vr != 300) {
        std::printf("EH_FAIL: VLeft* -> VRight* cross-cast failed\n");
        return 31;
    }

    // 2. Non-matching pointer dynamic_cast -> nullptr
    if (dynamic_cast<VDiamond *>(base_o) != nullptr || dynamic_cast<UnrelatedBranch *>(base_d) != nullptr) {
        std::printf("EH_FAIL: non-matching dynamic_cast did not return nullptr\n");
        return 32;
    }

    // 3. Duplicate non-virtual diamond: unique branch downcast & cross-cast succeed, while
    //    cross-casting `AmbigSide* -> AmbigRoot*` (duplicate non-virtual base) returns `nullptr`!
    AmbigMost amb;
    AmbigA *amb_a = &amb;
    AmbigRoot *root_via_a = amb_a;
    AmbigSide *amb_side = &amb;
    if (dynamic_cast<AmbigA *>(root_via_a) != amb_a
        || dynamic_cast<AmbigB *>(root_via_a) != static_cast<AmbigB *>(&amb)) {
        std::printf("EH_FAIL: unique branch downcast/cross-cast failed\n");
        return 33;
    }
    if (dynamic_cast<AmbigRoot *>(amb_side) != nullptr) {
        std::printf("EH_FAIL: ambiguous cross-cast to duplicate base must return nullptr\n");
        return 34;
    }

    // 4. `typeid` polymorphic comparison
    if (!(typeid(*base_d) == typeid(VDiamond)) || (typeid(*base_d) == typeid(VLeft))
        || !(typeid(*base_o) == typeid(UnrelatedBranch))) {
        std::printf("EH_FAIL: typeid(*base) mismatch\n");
        return 35;
    }

    // 5. Failed reference `dynamic_cast<VDiamond&>(*base_o)` throws `std::bad_cast`!
    bool caught_bad_cast = false;
    bool caught_bad_cast_as_std_exc = false;
    try {
        VDiamond &ref = dynamic_cast<VDiamond &>(*base_o);
        (void)ref;
    } catch (const std::bad_cast &bc) {
        caught_bad_cast = (std::strcmp(bc.what(), "std::bad_cast") == 0);
    }
    try {
        VRight &ref2 = dynamic_cast<VRight &>(*base_o);
        (void)ref2;
    } catch (const std::exception &ex) {
        caught_bad_cast_as_std_exc =
            (std::strcmp(ex.what(), "std::bad_cast") == 0 && typeid(ex) == typeid(std::bad_cast));
    }
    if (!caught_bad_cast || !caught_bad_cast_as_std_exc) {
        std::printf("EH_FAIL: bad_cast catch failed (%d, %d)\n",
                    int(caught_bad_cast), int(caught_bad_cast_as_std_exc));
        return 36;
    }

    // 6. `typeid(*null_poly_ptr)` throws `std::bad_typeid`!
    bool caught_bad_typeid = false;
    try {
        VBase *null_vb = nullptr;
        const std::type_info &ti = typeid(*null_vb);
        (void)ti;
    } catch (const std::bad_typeid &bt) {
        caught_bad_typeid = (std::strcmp(bt.what(), "std::bad_typeid") == 0);
    }
    if (!caught_bad_typeid) {
        std::printf("EH_FAIL: bad_typeid not thrown on null polymorphic deref\n");
        return 37;
    }

    std::printf("EH_RTTI_DYNAMIC_CAST_TYPEID PASS\n");
    return 0;
}

// ============================================================================
// 4. Concurrent Multi-Threaded Exceptions Across 4 `std::thread`s (4 CPUs)
// ============================================================================

struct WorkerScopeGuard {
    std::atomic<int> *raii_counter;
    int *uncaught_seen;
    ~WorkerScopeGuard() {
        *uncaught_seen = std::uncaught_exceptions();
        raii_counter->fetch_add(1, std::memory_order_relaxed);
    }
};

[[gnu::noinline]] void mt_inner_throw(
    int tid,
    int iter,
    std::atomic<int> *exc_dtors,
    std::atomic<int> *raii_dtors,
    int *uncaught_seen) {
    WorkerScopeGuard guard{raii_dtors, uncaught_seen};
    if ((iter % 5) == 4) {
        UnrelatedBranch wrong;
        VBase &bref = wrong;
        VDiamond &dref = dynamic_cast<VDiamond &>(bref);
        (void)dref;
    }
    char buf[48];
    std::snprintf(buf, sizeof(buf), "mt-t%d-i%d", tid, iter);
    throw TrackedDerivedError(buf, tid * 1000 + iter, exc_dtors);
}

[[gnu::noinline]] void mt_middle_rethrow(
    int tid,
    int iter,
    std::atomic<int> *exc_dtors,
    std::atomic<int> *raii_dtors,
    int *uncaught_seen) {
    try {
        mt_inner_throw(tid, iter, exc_dtors, raii_dtors, uncaught_seen);
    } catch (...) {
        if ((iter & 1) != 0) {
            throw;
        }
        // Even iterations rethrow too after verifying current uncaught_exceptions == 0 inside catch!
        if (std::uncaught_exceptions() != 0) {
            std::terminate();
        }
        throw;
    }
}

int test_multithreaded_concurrent_exceptions() {
    constexpr int kThreads = 4;
    constexpr int kItersPerThread = 60;

    std::atomic<int> ready{0};
    std::atomic<bool> go{false};
    std::atomic<int> failures{0};
    std::atomic<int> exc_dtors{0};
    std::atomic<int> raii_dtors{0};
    std::atomic<int> bad_casts_caught{0};
    std::atomic<int> tracked_caught{0};

    std::vector<std::thread> workers;
    workers.reserve(kThreads);

    for (int t = 0; t < kThreads; ++t) {
        workers.emplace_back([&, t]() {
            ready.fetch_add(1, std::memory_order_acq_rel);
            while (!go.load(std::memory_order_acquire)) {
                std::this_thread::yield();
            }

            for (int i = 0; i < kItersPerThread; ++i) {
                if (std::uncaught_exceptions() != 0) {
                    failures.fetch_add(1);
                    return;
                }
                int uncaught_in_dtor = 0;
                try {
                    mt_middle_rethrow(t, i, &exc_dtors, &raii_dtors, &uncaught_in_dtor);
                    failures.fetch_add(1);
                } catch (const std::bad_cast &bc) {
                    if (uncaught_in_dtor != 1 || std::uncaught_exceptions() != 0
                        || std::strcmp(bc.what(), "std::bad_cast") != 0) {
                        failures.fetch_add(1);
                    }
                    bad_casts_caught.fetch_add(1, std::memory_order_relaxed);
                } catch (const std::runtime_error &re) {
                    char expected[48];
                    std::snprintf(expected, sizeof(expected), "mt-t%d-i%d", t, i);
                    auto *der = dynamic_cast<const TrackedDerivedError *>(&re);
                    if (uncaught_in_dtor != 1 || std::uncaught_exceptions() != 0
                        || std::strcmp(re.what(), expected) != 0
                        || !der || der->tag_code() != (t * 1000 + i)) {
                        failures.fetch_add(1);
                    }
                    tracked_caught.fetch_add(1, std::memory_order_relaxed);
                }
                if (std::uncaught_exceptions() != 0) {
                    failures.fetch_add(1);
                }
            }
        });
    }

    while (ready.load(std::memory_order_acquire) < kThreads) {
        std::this_thread::yield();
    }
    go.store(true, std::memory_order_release);

    for (auto &th : workers) {
        th.join();
    }

    constexpr int kTotalThrows = kThreads * kItersPerThread;       // 240
    constexpr int kExpectedBadCasts = kThreads * (kItersPerThread / 5); // 48
    constexpr int kExpectedTracked = kTotalThrows - kExpectedBadCasts;  // 192

    if (failures.load() != 0
        || raii_dtors.load() != kTotalThrows
        || bad_casts_caught.load() != kExpectedBadCasts
        || tracked_caught.load() != kExpectedTracked
        || exc_dtors.load() != kExpectedTracked) {
        std::printf("EH_FAIL: MT summary failures=%d raii=%d bad_cast=%d tracked=%d exc_dtors=%d\n",
                    failures.load(), raii_dtors.load(), bad_casts_caught.load(),
                    tracked_caught.load(), exc_dtors.load());
        return 40;
    }

    std::printf("EH_MT_4THREADS_240THROWS PASS\n");
    return 0;
}

} // namespace

int main() {
    if (int rc = test_multiframe_lifo_unwinding_and_uncaught(); rc != 0) {
        return rc;
    }
    if (int rc = test_polymorphic_catch_and_rethrow(); rc != 0) {
        return rc;
    }
    if (int rc = test_rtti_dynamic_cast_and_typeid(); rc != 0) {
        return rc;
    }
    if (int rc = test_multithreaded_concurrent_exceptions(); rc != 0) {
        return rc;
    }
    std::printf("EH_RTTI_SMOKE PASS\n");
    return 0;
}
