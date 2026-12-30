/*
 * Minimal freestanding Itanium C++ ABI RTTI runtime for MIND Core ports (`ports/ladybird/`, `264-LBD-0001`).
 * Supports `typeid` and `dynamic_cast` across single, multiple, and virtual inheritance hierarchies without exceptions.
 */

#include <cstddef>
#include <cstdint>
#include <cstring>
#include <typeinfo>

/* Force .tdata alignment >= .tbss alignment (64B) so PT_TLS p_vaddr % p_align == 0 for libmind Variant-II TLS. */
extern "C" {
__attribute__((used, aligned(64))) thread_local std::uint64_t __mind_tdata_align_anchor = 0x4d494e44544c5331ULL;
}
__attribute__((used, constructor)) static void __mind_keep_tdata_align_anchor()
{
    asm volatile("" : : "r"(&__mind_tdata_align_anchor) : "memory");
}

namespace __cxxabiv1 {

class __fundamental_type_info : public std::type_info {
public:
    explicit __fundamental_type_info(char const* n)
        : std::type_info(n)
    {
    }
    ~__fundamental_type_info() noexcept override;
};
__fundamental_type_info::~__fundamental_type_info() noexcept = default;

class __array_type_info : public std::type_info {
public:
    explicit __array_type_info(char const* n)
        : std::type_info(n)
    {
    }
    ~__array_type_info() noexcept override;
};
__array_type_info::~__array_type_info() noexcept = default;

class __function_type_info : public std::type_info {
public:
    explicit __function_type_info(char const* n)
        : std::type_info(n)
    {
    }
    ~__function_type_info() noexcept override;
};
__function_type_info::~__function_type_info() noexcept = default;

class __enum_type_info : public std::type_info {
public:
    explicit __enum_type_info(char const* n)
        : std::type_info(n)
    {
    }
    ~__enum_type_info() noexcept override;
};
__enum_type_info::~__enum_type_info() noexcept = default;

class __class_type_info : public std::type_info {
public:
    explicit __class_type_info(char const* n)
        : std::type_info(n)
    {
    }
    ~__class_type_info() noexcept override;
};
__class_type_info::~__class_type_info() noexcept = default;

class __si_class_type_info : public __class_type_info {
public:
    __class_type_info const* __base_type;
    __si_class_type_info(char const* n, __class_type_info const* base)
        : __class_type_info(n)
        , __base_type(base)
    {
    }
    ~__si_class_type_info() noexcept override;
};
__si_class_type_info::~__si_class_type_info() noexcept = default;

struct __base_class_type_info {
    __class_type_info const* __base_type;
    long __offset_flags;

    enum __offset_flags_masks : long {
        __virtual_mask = 0x1,
        __public_mask = 0x2,
        __offset_shift = 8
    };
};

class __vmi_class_type_info : public __class_type_info {
public:
    unsigned int __flags;
    unsigned int __base_count;
    __base_class_type_info __base_info[1];

    __vmi_class_type_info(char const* n, unsigned int flags)
        : __class_type_info(n)
        , __flags(flags)
        , __base_count(0)
    {
    }
    ~__vmi_class_type_info() noexcept override;
};
__vmi_class_type_info::~__vmi_class_type_info() noexcept = default;

class __pbase_type_info : public std::type_info {
public:
    unsigned int __flags;
    std::type_info const* __pointee;
    __pbase_type_info(char const* n, unsigned int flags, std::type_info const* pointee)
        : std::type_info(n)
        , __flags(flags)
        , __pointee(pointee)
    {
    }
    ~__pbase_type_info() noexcept override;
};
__pbase_type_info::~__pbase_type_info() noexcept = default;

class __pointer_type_info : public __pbase_type_info {
public:
    __pointer_type_info(char const* n, unsigned int flags, std::type_info const* pointee)
        : __pbase_type_info(n, flags, pointee)
    {
    }
    ~__pointer_type_info() noexcept override;
};
__pointer_type_info::~__pointer_type_info() noexcept = default;

class __pointer_to_member_type_info : public __pbase_type_info {
public:
    __class_type_info const* __context;
    __pointer_to_member_type_info(char const* n, unsigned int flags, std::type_info const* pointee, __class_type_info const* ctx)
        : __pbase_type_info(n, flags, pointee)
        , __context(ctx)
    {
    }
    ~__pointer_to_member_type_info() noexcept override;
};
__pointer_to_member_type_info::~__pointer_to_member_type_info() noexcept = default;

namespace {

static bool same_type(__class_type_info const* a, __class_type_info const* b)
{
    if (a == b)
        return true;
    if (!a || !b || !a->name() || !b->name())
        return false;
    return std::strcmp(a->name(), b->name()) == 0;
}

static void const* vptr_of(void const* obj)
{
    return *static_cast<void const* const*>(obj);
}

static void const* si_vptr()
{
    static __class_type_info dummy_base("0");
    static __si_class_type_info dummy_si("1", &dummy_base);
    return vptr_of(&dummy_si);
}

static void const* vmi_vptr()
{
    static __vmi_class_type_info dummy_vmi("2", 0);
    return vptr_of(&dummy_vmi);
}

static void const* find_public_subobject(
    void const* cur_ptr,
    __class_type_info const* cur_type,
    __class_type_info const* dst_type)
{
    if (!cur_ptr || !cur_type)
        return nullptr;
    if (same_type(cur_type, dst_type))
        return cur_ptr;

    void const* tv = vptr_of(cur_type);
    if (tv == si_vptr()) {
        auto const* si = static_cast<__si_class_type_info const*>(cur_type);
        return find_public_subobject(cur_ptr, si->__base_type, dst_type);
    }
    if (tv == vmi_vptr()) {
        auto const* vmi = static_cast<__vmi_class_type_info const*>(cur_type);
        for (unsigned int i = 0; i < vmi->__base_count; ++i) {
            auto const& b = vmi->__base_info[i];
            if ((b.__offset_flags & __base_class_type_info::__public_mask) == 0)
                continue;
            std::ptrdiff_t off = static_cast<std::ptrdiff_t>(b.__offset_flags >> __base_class_type_info::__offset_shift);
            char const* base_addr = static_cast<char const*>(cur_ptr);
            if ((b.__offset_flags & __base_class_type_info::__virtual_mask) != 0) {
                char const* vtable = *reinterpret_cast<char const* const*>(cur_ptr);
                off = *reinterpret_cast<std::ptrdiff_t const*>(vtable + off);
            }
            if (void const* hit = find_public_subobject(base_addr + off, b.__base_type, dst_type))
                return hit;
        }
    }
    return nullptr;
}

} // namespace

extern "C" void* __dynamic_cast(
    void const* sub,
    __class_type_info const* src,
    __class_type_info const* dst,
    std::ptrdiff_t src2dst_offset)
{
    if (!sub || !dst)
        return nullptr;
    if (src && same_type(src, dst))
        return const_cast<void*>(sub);
    if (src2dst_offset >= 0) {
        // Fast path hint supplied by compiler when dst is a unique non-virtual public base or derived offset.
    }

    auto const* vtable = *reinterpret_cast<std::ptrdiff_t const* const*>(sub);
    if (!vtable)
        return nullptr;
    std::ptrdiff_t offset_to_top = vtable[-2];
    auto const* whole_type = reinterpret_cast<__class_type_info const* const*>(vtable)[-1];
    void const* whole_ptr = static_cast<char const*>(sub) + offset_to_top;

    return const_cast<void*>(find_public_subobject(whole_ptr, whole_type, dst));
}

} // namespace __cxxabiv1

// Compiler-rt bit-counting helpers emitted by GCC on base x86_64 when -mpopcnt is not assumed.
extern "C" __attribute__((weak, visibility("default"))) int __popcountsi2(unsigned int x)
{
    x = x - ((x >> 1) & 0x55555555U);
    x = (x & 0x33333333U) + ((x >> 2) & 0x33333333U);
    return static_cast<int>((((x + (x >> 4)) & 0x0F0F0F0FU) * 0x01010101U) >> 24);
}

extern "C" __attribute__((weak, visibility("default"))) int __popcountdi2(unsigned long long x)
{
    x = x - ((x >> 1) & 0x5555555555555555ULL);
    x = (x & 0x3333333333333333ULL) + ((x >> 2) & 0x3333333333333333ULL);
    return static_cast<int>((((x + (x >> 4)) & 0x0F0F0F0F0F0F0F0FULL) * 0x0101010101010101ULL) >> 56);
}

#include <fcntl.h>
#include <math.h>
#include <new>
#include <signal.h>
#include <stdint.h>
#include <stdio.h>
#include <sys/stat.h>
#include <unistd.h>

static void mind_format_shm_path(char* out, size_t cap, char const* name)
{
    if (!name) {
        out[0] = '\0';
        return;
    }
    while (*name == '/')
        ++name;
    char clean[96] {};
    size_t j = 0;
    for (size_t i = 0; name[i] != '\0' && j + 1 < sizeof(clean); ++i) {
        char const c = name[i];
        clean[j++] = (c == '/') ? '_' : c;
    }
    clean[j] = '\0';
    snprintf(out, cap, "/tmp/.mind_shm_%s", clean);
}

extern "C" __attribute__((weak, visibility("default"))) int shm_open(char const* name, int oflag, mode_t mode)
{
    (void)mkdir("/tmp", 0777);
    char path[128] {};
    mind_format_shm_path(path, sizeof(path), name);
    return open(path, oflag | O_CLOEXEC, mode);
}

extern "C" __attribute__((weak, visibility("default"))) int shm_unlink(char const* name)
{
    char path[128] {};
    mind_format_shm_path(path, sizeof(path), name);
    return unlink(path);
}

__attribute__((weak, visibility("default"))) void* operator new(std::size_t size, std::nothrow_t const&) noexcept
{
    return ::operator new(size);
}
__attribute__((weak, visibility("default"))) void* operator new[](std::size_t size, std::nothrow_t const&) noexcept
{
    return ::operator new[](size);
}
__attribute__((weak, visibility("default"))) void* operator new(std::size_t size, std::align_val_t alignment, std::nothrow_t const&) noexcept
{
    return ::operator new(size, alignment);
}
__attribute__((weak, visibility("default"))) void* operator new[](std::size_t size, std::align_val_t alignment, std::nothrow_t const&) noexcept
{
    return ::operator new[](size, alignment);
}
__attribute__((weak, visibility("default"))) void operator delete(void* ptr, std::nothrow_t const&) noexcept
{
    ::operator delete(ptr);
}
__attribute__((weak, visibility("default"))) void operator delete[](void* ptr, std::nothrow_t const&) noexcept
{
    ::operator delete[](ptr);
}
__attribute__((weak, visibility("default"))) void operator delete(void* ptr, std::align_val_t alignment, std::nothrow_t const&) noexcept
{
    ::operator delete(ptr, alignment);
}
__attribute__((weak, visibility("default"))) void operator delete[](void* ptr, std::align_val_t alignment, std::nothrow_t const&) noexcept
{
    ::operator delete[](ptr, alignment);
}

extern "C" __attribute__((weak, visibility("default"))) int pthread_sigmask(int how, sigset_t const* set, sigset_t* oldset)
{
    return sigprocmask(how, set, oldset) == 0 ? 0 : 22;
}

extern "C" float __wrap_truncf(float x);
extern "C" float __wrap_floorf(float x);
extern "C" float __wrap_ceilf(float x);
extern "C" float __wrap_roundf(float x);
extern "C" float __wrap_rintf(float x);
extern "C" float __wrap_nearbyintf(float x);

extern "C" __attribute__((weak, visibility("default"))) long lround(double x) { return static_cast<long>(round(x)); }
extern "C" __attribute__((weak, visibility("default"))) long lroundf(float x) { return static_cast<long>(__wrap_roundf(x)); }
extern "C" __attribute__((weak, visibility("default"))) long long llround(double x) { return static_cast<long long>(round(x)); }
extern "C" __attribute__((weak, visibility("default"))) long long llroundf(float x) { return static_cast<long long>(__wrap_roundf(x)); }
extern "C" __attribute__((weak, visibility("default"))) long lrint(double x) { return static_cast<long>(rint(x)); }
extern "C" __attribute__((weak, visibility("default"))) long lrintf(float x) { return static_cast<long>(__wrap_rintf(x)); }
extern "C" __attribute__((weak, visibility("default"))) long long llrint(double x) { return static_cast<long long>(rint(x)); }
extern "C" __attribute__((weak, visibility("default"))) long long llrintf(float x) { return static_cast<long long>(__wrap_rintf(x)); }
extern "C" __attribute__((weak, visibility("default"))) double fdim(double x, double y) { return x > y ? x - y : 0.0; }
extern "C" __attribute__((weak, visibility("default"))) float fdimf(float x, float y) { return x > y ? x - y : 0.0f; }
extern "C" __attribute__((weak, visibility("default"))) double nan(char const*) { return __builtin_nan(""); }
extern "C" __attribute__((weak, visibility("default"))) float nanf(char const*) { return __builtin_nanf(""); }

extern "C" __attribute__((weak, visibility("default"))) double modf(double x, double* iptr)
{
    if (__builtin_isnan(x)) {
        if (iptr)
            *iptr = x;
        return x;
    }
    if (__builtin_isinf(x)) {
        if (iptr)
            *iptr = x;
        return copysign(0.0, x);
    }
    double const ip = trunc(x);
    if (iptr)
        *iptr = ip;
    return copysign(x - ip, x);
}

extern "C" __attribute__((weak, visibility("default"))) float modff(float x, float* iptr)
{
    if (__builtin_isnan(x)) {
        if (iptr)
            *iptr = x;
        return x;
    }
    if (__builtin_isinf(x)) {
        if (iptr)
            *iptr = x;
        return copysignf(0.0f, x);
    }
    float const ip = __wrap_truncf(x);
    if (iptr)
        *iptr = ip;
    return copysignf(x - ip, x);
}

extern "C" __attribute__((weak, visibility("default"))) double remainder(double x, double y)
{
    if (y == 0.0 || __builtin_isnan(x) || __builtin_isnan(y) || __builtin_isinf(x))
        return __builtin_nan("");
    double const q = rint(x / y);
    return x - q * y;
}

extern "C" __attribute__((weak, visibility("default"))) float remainderf(float x, float y)
{
    if (y == 0.0f || __builtin_isnan(x) || __builtin_isnan(y) || __builtin_isinf(x))
        return __builtin_nanf("");
    float const q = __wrap_rintf(x / y);
    return x - q * y;
}

extern "C" __attribute__((weak, visibility("default"))) double nextafter(double x, double y)
{
    if (__builtin_isnan(x) || __builtin_isnan(y))
        return x + y;
    if (x == y)
        return y;
    if (x == 0.0) {
        uint64_t const bits = (y > 0.0) ? 1ULL : 0x8000000000000001ULL;
        double out = 0.0;
        std::memcpy(&out, &bits, sizeof(out));
        return out;
    }
    uint64_t bits = 0;
    std::memcpy(&bits, &x, sizeof(bits));
    if ((x > 0.0) == (y > x))
        ++bits;
    else
        --bits;
    double out = 0.0;
    std::memcpy(&out, &bits, sizeof(out));
    return out;
}

extern "C" __attribute__((weak, visibility("default"))) float nextafterf(float x, float y)
{
    if (__builtin_isnan(x) || __builtin_isnan(y))
        return x + y;
    if (x == y)
        return y;
    if (x == 0.0f) {
        uint32_t const bits = (y > 0.0f) ? 1U : 0x80000001U;
        float out = 0.0f;
        std::memcpy(&out, &bits, sizeof(out));
        return out;
    }
    uint32_t bits = 0;
    std::memcpy(&bits, &x, sizeof(bits));
    if ((x > 0.0f) == (y > x))
        ++bits;
    else
        --bits;
    float out = 0.0f;
    std::memcpy(&out, &bits, sizeof(out));
    return out;
}

namespace {

inline float mind_ieee_truncf(float x) noexcept
{
    std::uint32_t bits = 0;
    std::memcpy(&bits, &x, sizeof(bits));
    int const exp = static_cast<int>((bits >> 23) & 0xFFu) - 127;
    if (exp < 0) {
        std::uint32_t const zero = bits & 0x80000000u;
        float out = 0.0f;
        std::memcpy(&out, &zero, sizeof(out));
        return out;
    }
    if (exp >= 23)
        return x;
    std::uint32_t const masked = bits & ~((1u << (23 - exp)) - 1u);
    float out = 0.0f;
    std::memcpy(&out, &masked, sizeof(out));
    return out;
}

inline bool mind_ieee_is_nan_or_inf(float x) noexcept
{
    std::uint32_t bits = 0;
    std::memcpy(&bits, &x, sizeof(bits));
    return ((bits >> 23) & 0xFFu) == 0xFFu;
}

} // namespace

/* Linker --wrap IEEE-754 f32 rounding overrides avoiding LLVM shrinkDoubleFPToFloat self-recursion on SSE2 x86_64. */
extern "C" __attribute__((used, visibility("default"))) float __wrap_truncf(float x)
{
    return mind_ieee_truncf(x);
}

extern "C" __attribute__((used, visibility("default"))) float __wrap_floorf(float x)
{
    if (mind_ieee_is_nan_or_inf(x))
        return x;
    float const t = mind_ieee_truncf(x);
    return (x < t) ? (t - 1.0f) : t;
}

extern "C" __attribute__((used, visibility("default"))) float __wrap_ceilf(float x)
{
    if (mind_ieee_is_nan_or_inf(x))
        return x;
    float const t = mind_ieee_truncf(x);
    return (x > t) ? (t + 1.0f) : t;
}

extern "C" __attribute__((used, visibility("default"))) float __wrap_roundf(float x)
{
    if (mind_ieee_is_nan_or_inf(x))
        return x;
    float const t = mind_ieee_truncf(x);
    float const rem = x - t;
    if (rem >= 0.5f)
        return t + 1.0f;
    if (rem <= -0.5f)
        return t - 1.0f;
    return t;
}

extern "C" __attribute__((used, visibility("default"))) float __wrap_rintf(float x)
{
    if (mind_ieee_is_nan_or_inf(x))
        return x;
    float const t = mind_ieee_truncf(x);
    float const rem = x - t;
    float const step = (x < 0.0f) ? -1.0f : 1.0f;
    float const abs_rem = (rem < 0.0f) ? -rem : rem;
    if (abs_rem > 0.5f)
        return t + step;
    if (abs_rem < 0.5f)
        return t;
    float const even_t = mind_ieee_truncf(t * 0.5f) * 2.0f;
    float even_diff = t - even_t;
    if (even_diff < 0.0f)
        even_diff = -even_diff;
    return (even_diff < 0.25f) ? t : (t + step);
}

extern "C" __attribute__((used, visibility("default"))) float __wrap_nearbyintf(float x)
{
    return __wrap_rintf(x);
}
