/*
 * Minimal freestanding Itanium C++ ABI RTTI runtime for MIND Core ports (`ports/ladybird/`, `264-LBD-0001`).
 * Supports `typeid` and `dynamic_cast` across single, multiple, and virtual inheritance hierarchies without exceptions.
 */

#include <cstddef>
#include <cstring>
#include <typeinfo>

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
