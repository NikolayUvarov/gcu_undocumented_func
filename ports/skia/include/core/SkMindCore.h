#pragma once
// First-party CPU-only Skia 148 C++23 interface (`ports/skia/`, `650-DEV-0017` & `264-LBD-0002`)
// backed by `libskia.a` (`ports/skia/src/{lib,raster,ttf}.rs`). Compiles under `-fno-exceptions -fno-rtti`.

#include <chrono>
#include <cmath>
#include <cstddef>
#include <cstdint>
#include <cstring>
#include <memory>
#include <optional>
#include <utility>
#include <vector>

extern "C" {

struct MindSkSurface;
struct MindSkPath;
struct MindSkShader;
struct MindSkImage;
struct MindSkTypeface;

struct MindSkPaintDesc {
    std::uint32_t argb;
    std::uint8_t alpha;
    std::uint8_t anti_alias;
    std::uint8_t style;
    std::uint8_t blend_mode;
    std::uint8_t cap;
    std::uint8_t join;
    std::uint8_t _pad[2];
    float stroke_width;
    float stroke_miter;
    float blur_sigma;
    const MindSkShader* shader;
};

MindSkSurface* mind_skia_surface_create(std::int32_t width, std::int32_t height, std::uint32_t color_type, std::uint32_t alpha_type);
void mind_skia_surface_destroy(MindSkSurface* surf);
std::int32_t mind_skia_surface_width(const MindSkSurface* surf);
std::int32_t mind_skia_surface_height(const MindSkSurface* surf);
std::int32_t mind_skia_surface_read_pixels(const MindSkSurface* surf, std::uint8_t* dst, std::size_t dst_row_bytes, std::size_t dst_total_bytes);
std::int32_t mind_skia_surface_read_rect(
    const MindSkSurface* surf,
    std::uint8_t* dst,
    std::size_t dst_row_bytes,
    std::size_t dst_total_bytes,
    std::uint32_t dst_color_type,
    std::uint32_t dst_alpha_type,
    std::int32_t src_x,
    std::int32_t src_y,
    std::int32_t width,
    std::int32_t height);
std::int32_t mind_skia_surface_write_pixels(
    MindSkSurface* surf,
    const std::uint8_t* src,
    std::size_t src_row_bytes,
    std::size_t src_total_bytes,
    std::uint32_t src_color_type,
    std::uint32_t src_alpha_type,
    std::int32_t dst_x,
    std::int32_t dst_y,
    std::int32_t width,
    std::int32_t height);
MindSkImage* mind_skia_surface_snapshot(const MindSkSurface* surf);

std::int32_t mind_skia_canvas_save(MindSkSurface* surf);
std::int32_t mind_skia_canvas_save_layer(MindSkSurface* surf, const MindSkPaintDesc* paint);
void mind_skia_canvas_restore(MindSkSurface* surf);
void mind_skia_canvas_restore_to_count(MindSkSurface* surf, std::int32_t count);
std::int32_t mind_skia_canvas_save_count(const MindSkSurface* surf);
void mind_skia_canvas_clear(MindSkSurface* surf, std::uint32_t argb);
void mind_skia_canvas_translate(MindSkSurface* surf, float dx, float dy);
void mind_skia_canvas_scale(MindSkSurface* surf, float sx, float sy);
void mind_skia_canvas_rotate(MindSkSurface* surf, float deg);
void mind_skia_canvas_concat(MindSkSurface* surf, const float* m9);
void mind_skia_canvas_set_matrix(MindSkSurface* surf, const float* m9);
void mind_skia_canvas_get_matrix(const MindSkSurface* surf, float* out_m9);
void mind_skia_canvas_clip_rect(MindSkSurface* surf, float l, float t, float r, float b, std::int32_t anti_alias);
void mind_skia_canvas_clip_rect_op(MindSkSurface* surf, float l, float t, float r, float b, std::int32_t clip_op, std::int32_t anti_alias);
void mind_skia_canvas_clip_path(MindSkSurface* surf, const MindSkPath* path, std::int32_t anti_alias);
void mind_skia_canvas_clip_path_op(MindSkSurface* surf, const MindSkPath* path, std::int32_t clip_op, std::int32_t anti_alias);
void mind_skia_canvas_clip_bounds(const MindSkSurface* surf, std::int32_t* out_ltrb);
void mind_skia_canvas_draw_paint(MindSkSurface* surf, const MindSkPaintDesc* paint);
void mind_skia_canvas_draw_rect(MindSkSurface* surf, float l, float t, float r, float b, const MindSkPaintDesc* paint);
void mind_skia_canvas_draw_rrect(MindSkSurface* surf, float l, float t, float r, float b, float rx, float ry, const MindSkPaintDesc* paint);
void mind_skia_canvas_draw_rrect_radii(MindSkSurface* surf, float l, float t, float r, float b, const float* radii8, const MindSkPaintDesc* paint);
void mind_skia_canvas_draw_oval(MindSkSurface* surf, float l, float t, float r, float b, const MindSkPaintDesc* paint);
void mind_skia_canvas_draw_line(MindSkSurface* surf, float x0, float y0, float x1, float y1, const MindSkPaintDesc* paint);
void mind_skia_canvas_draw_path(MindSkSurface* surf, const MindSkPath* path, const MindSkPaintDesc* paint);
void mind_skia_canvas_draw_image_rect(
    MindSkSurface* surf,
    const MindSkImage* img,
    float sx0, float sy0, float sx1, float sy1,
    float dx0, float dy0, float dx1, float dy1,
    std::int32_t bilinear,
    const MindSkPaintDesc* paint);
void mind_skia_canvas_draw_text(
    MindSkSurface* surf,
    const std::uint8_t* utf8,
    std::size_t len,
    float x,
    float y,
    float size_px,
    const MindSkPaintDesc* paint);
void mind_skia_canvas_draw_glyphs(
    MindSkSurface* surf,
    const MindSkTypeface* tf,
    float size_px,
    std::int32_t embolden,
    float skew_x,
    const std::uint16_t* glyphs,
    const float* positions_xy,
    std::size_t count,
    float origin_x,
    float origin_y,
    const MindSkPaintDesc* paint);

MindSkPath* mind_skia_path_create(std::uint32_t fill_rule);
MindSkPath* mind_skia_path_clone(const MindSkPath* path);
void mind_skia_path_destroy(MindSkPath* path);
void mind_skia_path_set_fill_type(MindSkPath* path, std::uint32_t fill_rule);
void mind_skia_path_reset(MindSkPath* path);
std::int32_t mind_skia_path_is_empty(const MindSkPath* path);
void mind_skia_path_move_to(MindSkPath* path, float x, float y);
void mind_skia_path_line_to(MindSkPath* path, float x, float y);
void mind_skia_path_quad_to(MindSkPath* path, float cx, float cy, float x, float y);
void mind_skia_path_conic_to(MindSkPath* path, float cx, float cy, float x, float y, float w);
void mind_skia_path_cubic_to(MindSkPath* path, float c1x, float c1y, float c2x, float c2y, float x, float y);
void mind_skia_path_close(MindSkPath* path);
void mind_skia_path_add_rect(MindSkPath* path, float l, float t, float r, float b);
void mind_skia_path_add_oval(MindSkPath* path, float l, float t, float r, float b);
void mind_skia_path_add_rrect(MindSkPath* path, float l, float t, float r, float b, float rx, float ry);
void mind_skia_path_add_rrect_radii(MindSkPath* path, float l, float t, float r, float b, const float* radii8);
void mind_skia_path_bounds(const MindSkPath* path, float* out_ltrb);

MindSkShader* mind_skia_shader_color_create(std::uint32_t argb);
MindSkShader* mind_skia_shader_linear_create(
    float x0, float y0, float x1, float y1,
    const std::uint32_t* colors_argb,
    const float* positions,
    std::size_t count,
    std::uint32_t tile_mode);
MindSkShader* mind_skia_shader_linear_create_ex(
    float x0, float y0, float x1, float y1,
    const std::uint32_t* colors_argb,
    const float* positions,
    std::size_t count,
    std::uint32_t tile_mode,
    const float* local_m9);
MindSkShader* mind_skia_shader_radial_create(
    float cx, float cy, float radius,
    const std::uint32_t* colors_argb,
    const float* positions,
    std::size_t count,
    std::uint32_t tile_mode);
MindSkShader* mind_skia_shader_radial_create_ex(
    float cx, float cy, float radius,
    const std::uint32_t* colors_argb,
    const float* positions,
    std::size_t count,
    std::uint32_t tile_mode,
    const float* local_m9);
MindSkShader* mind_skia_shader_sweep_create(
    float cx, float cy, float start_deg, float end_deg,
    const std::uint32_t* colors_argb,
    const float* positions,
    std::size_t count,
    std::uint32_t tile_mode,
    const float* local_m9);
MindSkShader* mind_skia_shader_image_create(
    const MindSkImage* img,
    std::uint32_t tile_x,
    std::uint32_t tile_y,
    std::int32_t bilinear,
    const float* local_m9);
void mind_skia_shader_destroy(MindSkShader* sh);

MindSkTypeface* mind_skia_typeface_create(const std::uint8_t* bytes, std::size_t len, std::uint32_t collection_index);
void mind_skia_typeface_destroy(MindSkTypeface* tf);
void mind_skia_typeface_metrics(const MindSkTypeface* tf, float size_px, float* out_ascent_descent_leading);
std::uint16_t mind_skia_typeface_glyph_id(const MindSkTypeface* tf, std::uint32_t codepoint);
float mind_skia_typeface_glyph_advance(const MindSkTypeface* tf, std::uint16_t glyph_id, float size_px);

MindSkImage* mind_skia_image_create_from_pixels(
    std::int32_t width,
    std::int32_t height,
    std::uint32_t color_type,
    std::uint32_t alpha_type,
    const std::uint8_t* src_bytes,
    std::size_t row_bytes);
std::int32_t mind_skia_image_width(const MindSkImage* img);
std::int32_t mind_skia_image_height(const MindSkImage* img);
std::int32_t mind_skia_image_read_premul_rgba(const MindSkImage* img, std::int32_t x, std::int32_t y, std::uint8_t* out_rgba4);
void mind_skia_image_destroy(MindSkImage* img);

void* malloc(std::size_t size);
void free(void* ptr);

} // extern "C"

using SkScalar = float;
using SkColor = std::uint32_t;
using SkAlpha = std::uint8_t;
using SkGlyphID = std::uint16_t;
using SkUnichar = std::int32_t;
using SkFourByteTag = std::uint32_t;

constexpr inline SkScalar SkFloatToScalar(float v) { return v; }
inline bool SkScalarIsInt(SkScalar x) { return std::isfinite(x) && x == std::floor(x); }
inline SkScalar SkScalarRoundToScalar(SkScalar x) { return std::round(x); }

template <typename T>
class SkSpan {
public:
    constexpr SkSpan() = default;
    constexpr SkSpan(T* ptr, std::size_t count) : fPtr(ptr), fSize(count) {}
    template <typename U, std::size_t N>
    constexpr SkSpan(U (&arr)[N]) : fPtr(arr), fSize(N) {}
    template <typename U>
    constexpr SkSpan(const SkSpan<U>& other) : fPtr(other.data()), fSize(other.size()) {}

    constexpr T* data() const { return fPtr; }
    constexpr std::size_t size() const { return fSize; }
    constexpr bool empty() const { return fSize == 0; }
    constexpr T& operator[](std::size_t idx) const { return fPtr[idx]; }
    constexpr T* begin() const { return fPtr; }
    constexpr T* end() const { return fPtr + fSize; }
    constexpr SkSpan<T> subspan(std::size_t offset, std::size_t count) const {
        if (offset >= fSize) return {};
        std::size_t avail = fSize - offset;
        return {fPtr + offset, count < avail ? count : avail};
    }

private:
    T* fPtr = nullptr;
    std::size_t fSize = 0;
};

constexpr inline SkColor SkColorSetARGB(std::uint32_t a, std::uint32_t r, std::uint32_t g, std::uint32_t b) {
    return ((a & 0xFFu) << 24) | ((r & 0xFFu) << 16) | ((g & 0xFFu) << 8) | (b & 0xFFu);
}
constexpr inline SkColor SkColorSetRGB(std::uint32_t r, std::uint32_t g, std::uint32_t b) {
    return SkColorSetARGB(0xFFu, r, g, b);
}
constexpr inline SkColor SkColorSetA(SkColor c, std::uint32_t a) {
    return (c & 0x00FFFFFFu) | ((a & 0xFFu) << 24);
}
constexpr inline std::uint32_t SkColorGetA(SkColor c) { return (c >> 24) & 0xFFu; }
constexpr inline std::uint32_t SkColorGetR(SkColor c) { return (c >> 16) & 0xFFu; }
constexpr inline std::uint32_t SkColorGetG(SkColor c) { return (c >> 8) & 0xFFu; }
constexpr inline std::uint32_t SkColorGetB(SkColor c) { return c & 0xFFu; }

inline constexpr SkColor SK_ColorTRANSPARENT = 0x00000000u;
inline constexpr SkColor SK_ColorBLACK       = 0xFF000000u;
inline constexpr SkColor SK_ColorDKGRAY      = 0xFF444444u;
inline constexpr SkColor SK_ColorGRAY        = 0xFF888888u;
inline constexpr SkColor SK_ColorLTGRAY      = 0xFFCCCCCCu;
inline constexpr SkColor SK_ColorWHITE       = 0xFFFFFFFFu;
inline constexpr SkColor SK_ColorRED         = 0xFFFF0000u;
inline constexpr SkColor SK_ColorGREEN       = 0xFF00FF00u;
inline constexpr SkColor SK_ColorBLUE        = 0xFF0000FFu;
inline constexpr SkColor SK_ColorYELLOW      = 0xFFFFFF00u;
inline constexpr SkColor SK_ColorCYAN        = 0xFF00FFFFu;
inline constexpr SkColor SK_ColorMAGENTA     = 0xFFFF00FFu;

enum class SkColorChannel : int {
    kR = 0,
    kG = 1,
    kB = 2,
    kA = 3,
};

struct SkColor4f {
    float fR = 0.0f;
    float fG = 0.0f;
    float fB = 0.0f;
    float fA = 1.0f;

    static constexpr SkColor4f FromColor(SkColor c) {
        return {
            static_cast<float>(SkColorGetR(c)) / 255.0f,
            static_cast<float>(SkColorGetG(c)) / 255.0f,
            static_cast<float>(SkColorGetB(c)) / 255.0f,
            static_cast<float>(SkColorGetA(c)) / 255.0f,
        };
    }

    constexpr SkColor toSkColor() const {
        auto clamp_u8 = [](float v) -> std::uint32_t {
            float c = v < 0.0f ? 0.0f : (v > 1.0f ? 1.0f : v);
            return static_cast<std::uint32_t>(c * 255.0f + 0.5f);
        };
        return SkColorSetARGB(clamp_u8(fA), clamp_u8(fR), clamp_u8(fG), clamp_u8(fB));
    }
};

class SkString {
public:
    SkString() = default;
    SkString(const char* s) {
        if (s) fData.assign(s, s + std::strlen(s));
    }
    SkString(const char* s, std::size_t n) {
        if (s && n) fData.assign(s, s + n);
    }
    const char* c_str() const { return fData.empty() ? "" : fData.data(); }
    std::size_t size() const { return fData.size(); }
    bool isEmpty() const { return fData.empty(); }

private:
    std::vector<char> fData;
};

class SkRefCnt {
public:
    SkRefCnt() = default;
    virtual ~SkRefCnt() = default;
    SkRefCnt(const SkRefCnt&) = delete;
    SkRefCnt& operator=(const SkRefCnt&) = delete;

    void ref() const { ++fRefCnt; }
    void unref() const {
        if (--fRefCnt == 0) {
            delete this;
        }
    }
    bool unique() const { return fRefCnt == 1; }

private:
    mutable std::int32_t fRefCnt = 1;
};

template <typename T>
inline T* SkRef(T* obj) {
    if (obj) obj->ref();
    return obj;
}

template <typename T>
class sk_sp {
public:
    constexpr sk_sp() : fPtr(nullptr) {}
    constexpr sk_sp(std::nullptr_t) : fPtr(nullptr) {}
    explicit sk_sp(T* obj) : fPtr(obj) {}

    sk_sp(const sk_sp& other) : fPtr(other.fPtr) {
        if (fPtr) fPtr->ref();
    }

    template <typename U>
    sk_sp(const sk_sp<U>& other) : fPtr(other.get()) {
        if (fPtr) fPtr->ref();
    }

    sk_sp(sk_sp&& other) noexcept : fPtr(other.release()) {}

    template <typename U>
    sk_sp(sk_sp<U>&& other) noexcept : fPtr(other.release()) {}

    ~sk_sp() {
        if (fPtr) fPtr->unref();
    }

    sk_sp& operator=(std::nullptr_t) {
        reset();
        return *this;
    }

    sk_sp& operator=(const sk_sp& other) {
        if (this != &other) {
            T* p = other.fPtr;
            if (p) p->ref();
            reset(p);
        }
        return *this;
    }

    sk_sp& operator=(sk_sp&& other) noexcept {
        if (this != &other) {
            reset(other.release());
        }
        return *this;
    }

    void reset(T* ptr = nullptr) {
        T* old = fPtr;
        fPtr = ptr;
        if (old) old->unref();
    }

    T* release() {
        T* p = fPtr;
        fPtr = nullptr;
        return p;
    }

    T* get() const { return fPtr; }
    T& operator*() const { return *fPtr; }
    T* operator->() const { return fPtr; }
    explicit operator bool() const { return fPtr != nullptr; }

    bool operator==(const sk_sp& other) const { return fPtr == other.fPtr; }
    bool operator!=(const sk_sp& other) const { return fPtr != other.fPtr; }
    bool operator==(std::nullptr_t) const { return fPtr == nullptr; }
    bool operator!=(std::nullptr_t) const { return fPtr != nullptr; }

private:
    T* fPtr;
};

template <typename T>
inline bool operator==(std::nullptr_t, const sk_sp<T>& p) { return p.get() == nullptr; }
template <typename T>
inline bool operator!=(std::nullptr_t, const sk_sp<T>& p) { return p.get() != nullptr; }

template <typename T>
inline sk_sp<T> sk_ref_sp(T* obj) {
    if (obj) obj->ref();
    return sk_sp<T>(obj);
}

template <typename T>
inline sk_sp<T> sk_ref_sp(const T* obj) {
    T* m = const_cast<T*>(obj);
    if (m) m->ref();
    return sk_sp<T>(m);
}

template <typename T, typename... Args>
sk_sp<T> sk_make_sp(Args&&... args) {
    return sk_sp<T>(new T(std::forward<Args>(args)...));
}

enum SkColorType : int {
    kUnknown_SkColorType = 0,
    kAlpha_8_SkColorType = 1,
    kRGB_565_SkColorType = 2,
    kARGB_4444_SkColorType = 3,
    kRGBA_8888_SkColorType = 4,
    kRGB_888x_SkColorType = 5,
    kBGRA_8888_SkColorType = 6,
    kRGBA_1010102_SkColorType = 7,
    kRGBA_F16_SkColorType = 10,
    kRGBA_F32_SkColorType = 12,
    kA16_unorm_SkColorType = 15,
    kN32_SkColorType = kRGBA_8888_SkColorType,
};

enum SkAlphaType : int {
    kUnknown_SkAlphaType = 0,
    kOpaque_SkAlphaType = 1,
    kPremul_SkAlphaType = 2,
    kUnpremul_SkAlphaType = 3,
};

enum class SkBlendMode : int {
    kClear = 0,
    kSrc = 1,
    kDst = 2,
    kSrcOver = 3,
    kDstOver = 4,
    kSrcIn = 5,
    kDstIn = 6,
    kSrcOut = 7,
    kDstOut = 8,
    kSrcATop = 9,
    kDstATop = 10,
    kXor = 11,
    kPlus = 12,
    kModulate = 13,
    kScreen = 14,
    kOverlay = 15,
    kDarken = 16,
    kLighten = 17,
    kColorDodge = 18,
    kColorBurn = 19,
    kHardLight = 20,
    kSoftLight = 21,
    kDifference = 22,
    kExclusion = 23,
    kMultiply = 24,
    kHue = 25,
    kSaturation = 26,
    kColor = 27,
    kLuminosity = 28,
};

enum class SkTileMode : int {
    kClamp = 0,
    kRepeat = 1,
    kMirror = 2,
    kDecal = 3,
};

enum class SkClipOp : int {
    kDifference = 0,
    kIntersect = 1,
};

enum class SkPathFillType : int {
    kWinding = 0,
    kEvenOdd = 1,
    kInverseWinding = 2,
    kInverseEvenOdd = 3,
};

enum class SkPathVerb : std::uint8_t {
    kMove = 0,
    kLine = 1,
    kQuad = 2,
    kConic = 3,
    kCubic = 4,
    kClose = 5,
};

enum class SkPathDirection : int {
    kCW = 0,
    kCCW = 1,
};

enum SkPathOp : int {
    kDifference_SkPathOp = 0,
    kIntersect_SkPathOp = 1,
    kUnion_SkPathOp = 2,
    kXOR_SkPathOp = 3,
    kReverseDifference_SkPathOp = 4,
};

enum SkBlurStyle : int {
    kNormal_SkBlurStyle = 0,
    kSolid_SkBlurStyle = 1,
    kOuter_SkBlurStyle = 2,
    kInner_SkBlurStyle = 3,
};

enum class SkTextEncoding : int {
    kUTF8 = 0,
    kUTF16 = 1,
    kUTF32 = 2,
    kGlyphID = 3,
};

enum class SkFontHinting : int {
    kNone = 0,
    kSlight = 1,
    kNormal = 2,
    kFull = 3,
};

enum SkPixelGeometry : int {
    kUnknown_SkPixelGeometry = 0,
    kRGB_H_SkPixelGeometry = 1,
    kBGR_H_SkPixelGeometry = 2,
    kRGB_V_SkPixelGeometry = 3,
    kBGR_V_SkPixelGeometry = 4,
};

enum SkYUVColorSpace : int {
    kJPEG_Full_SkYUVColorSpace = 0,
    kRec601_Limited_SkYUVColorSpace = 1,
    kRec709_Full_SkYUVColorSpace = 2,
    kRec709_Limited_SkYUVColorSpace = 3,
    kBT2020_8bit_Full_SkYUVColorSpace = 4,
    kBT2020_8bit_Limited_SkYUVColorSpace = 5,
    kBT2020_10bit_Full_SkYUVColorSpace = 6,
    kBT2020_10bit_Limited_SkYUVColorSpace = 7,
    kBT2020_12bit_Full_SkYUVColorSpace = 8,
    kBT2020_12bit_Limited_SkYUVColorSpace = 9,
    kBT2020_16bit_Full_SkYUVColorSpace = 10,
    kBT2020_16bit_Limited_SkYUVColorSpace = 11,
    kFCC_Full_SkYUVColorSpace = 12,
    kFCC_Limited_SkYUVColorSpace = 13,
    kSMPTE240_Full_SkYUVColorSpace = 14,
    kSMPTE240_Limited_SkYUVColorSpace = 15,
    kYDZDX_Full_SkYUVColorSpace = 16,
    kYDZDX_Limited_SkYUVColorSpace = 17,
    kGBR_Full_SkYUVColorSpace = 18,
    kGBR_Limited_SkYUVColorSpace = 19,
    kYCgCo_8bit_Full_SkYUVColorSpace = 20,
    kYCgCo_8bit_Limited_SkYUVColorSpace = 21,
    kYCgCo_10bit_Full_SkYUVColorSpace = 22,
    kYCgCo_10bit_Limited_SkYUVColorSpace = 23,
    kYCgCo_12bit_Full_SkYUVColorSpace = 24,
    kYCgCo_12bit_Limited_SkYUVColorSpace = 25,
    kYCgCo_16bit_Full_SkYUVColorSpace = 26,
    kYCgCo_16bit_Limited_SkYUVColorSpace = 27,
    kIdentity_SkYUVColorSpace = 28,
};

struct skcms_Matrix3x3 {
    float vals[3][3] = {
        {1.0f, 0.0f, 0.0f},
        {0.0f, 1.0f, 0.0f},
        {0.0f, 0.0f, 1.0f},
    };
};

struct skcms_TransferFunction {
    float g = 2.2f;
    float a = 1.0f;
    float b = 0.0f;
    float c = 0.0f;
    float d = 0.0f;
    float e = 0.0f;
    float f = 0.0f;
};

enum skcms_TFType : int {
    skcms_TFType_Invalid = 0,
    skcms_TFType_sRGBish = 1,
    skcms_TFType_PQish = 2,
    skcms_TFType_HLGish = 3,
    skcms_TFType_HLGinvish = 4,
    skcms_TFType_PQ = 5,
    skcms_TFType_HLG = 6,
};

inline skcms_TFType skcms_TransferFunction_getType(const skcms_TransferFunction* tf) {
    if (!tf) return skcms_TFType_Invalid;
    if (tf->g == -5.0f) return skcms_TFType_PQ;
    if (tf->g == -6.0f) return skcms_TFType_HLG;
    return skcms_TFType_sRGBish;
}

struct skcms_Curve {
    std::uint32_t table_entries = 0;
    skcms_TransferFunction parametric{};
};

struct skcms_ICCProfile {
    bool has_trc = false;
    bool has_toXYZD50 = false;
    skcms_Curve trc[3]{};
    skcms_Matrix3x3 toXYZD50{};
};

inline bool skcms_Parse(const void* buf, std::size_t len, skcms_ICCProfile* profile) {
    if (!buf || len < 128 || !profile) return false;
    *profile = {};
    profile->has_trc = true;
    profile->has_toXYZD50 = true;
    return true;
}

inline bool skcms_ApproximateCurve(const skcms_Curve* curve, skcms_TransferFunction* approx, float* max_error) {
    if (!curve || !approx) return false;
    *approx = curve->parametric;
    if (max_error) *max_error = 0.0f;
    return true;
}

struct SkColorSpacePrimaries {
    float fRX = 0.64f, fRY = 0.33f;
    float fGX = 0.30f, fGY = 0.60f;
    float fBX = 0.15f, fBY = 0.06f;
    float fWX = 0.3127f, fWY = 0.3290f;

    bool toXYZD50(skcms_Matrix3x3* out) const {
        if (!out) return false;
        *out = {};
        return true;
    }
};

namespace SkNamedPrimaries {
inline constexpr SkColorSpacePrimaries kRec709{};
inline constexpr SkColorSpacePrimaries kRec470SystemM{};
inline constexpr SkColorSpacePrimaries kRec470SystemBG{};
inline constexpr SkColorSpacePrimaries kRec601{};
inline constexpr SkColorSpacePrimaries kSMPTE_ST_240{};
inline constexpr SkColorSpacePrimaries kGenericFilm{};
inline constexpr SkColorSpacePrimaries kRec2020{};
inline constexpr SkColorSpacePrimaries kSMPTE_RP_431_2{};
inline constexpr SkColorSpacePrimaries kSMPTE_EG_432_1{};
inline constexpr SkColorSpacePrimaries kITU_T_H273_Value22{};
} // namespace SkNamedPrimaries

namespace SkNamedGamut {
inline constexpr skcms_Matrix3x3 kSRGB{};
inline constexpr skcms_Matrix3x3 kXYZ{};
} // namespace SkNamedGamut

namespace SkNamedTransferFn {
inline constexpr skcms_TransferFunction kSRGB{2.4f, 1.0f / 1.055f, 0.055f / 1.055f, 1.0f / 12.92f, 0.04045f, 0.0f, 0.0f};
inline constexpr skcms_TransferFunction kLinear{1.0f, 1.0f, 0.0f, 0.0f, 0.0f, 0.0f, 0.0f};
inline constexpr skcms_TransferFunction kRec709{2.22222f, 0.909672f, 0.0903276f, 0.222222f, 0.0812429f, 0.0f, 0.0f};
inline constexpr skcms_TransferFunction kRec470SystemM{2.2f, 1.0f, 0.0f, 0.0f, 0.0f, 0.0f, 0.0f};
inline constexpr skcms_TransferFunction kRec470SystemBG{2.8f, 1.0f, 0.0f, 0.0f, 0.0f, 0.0f, 0.0f};
inline constexpr skcms_TransferFunction kSMPTE_ST_240{2.22222f, 0.899626f, 0.100374f, 0.25f, 0.0912863f, 0.0f, 0.0f};
inline constexpr skcms_TransferFunction kIEC61966_2_4 = kSRGB;
inline constexpr skcms_TransferFunction kPQ{-5.0f, 203.0f, 0.0f, 0.0f, 0.0f, 0.0f, 0.0f};
inline constexpr skcms_TransferFunction kSMPTE_ST_428_1{2.6f, 1.0f, 0.0f, 0.0f, 0.0f, 0.0f, 0.0f};
inline constexpr skcms_TransferFunction kHLG{-6.0f, 203.0f, 0.0f, 0.0f, 0.0f, 0.0f, 0.0f};
} // namespace SkNamedTransferFn

class SkColorSpace : public SkRefCnt {
public:
    SkColorSpace() = default;
    SkColorSpace(const skcms_TransferFunction& tf, const skcms_Matrix3x3& gamut, bool isSrgb = false)
        : fTransferFn(tf), fToXYZD50(gamut), fIsSRGB(isSrgb) {}

    static sk_sp<SkColorSpace> MakeSRGB() {
        return sk_make_sp<SkColorSpace>(SkNamedTransferFn::kSRGB, SkNamedGamut::kSRGB, true);
    }
    static sk_sp<SkColorSpace> MakeSRGBLinear() {
        return sk_make_sp<SkColorSpace>(SkNamedTransferFn::kLinear, SkNamedGamut::kSRGB, false);
    }
    static sk_sp<SkColorSpace> MakeRGB(const skcms_TransferFunction& tf, const skcms_Matrix3x3& toXYZ) {
        return sk_make_sp<SkColorSpace>(tf, toXYZ, false);
    }
    static sk_sp<SkColorSpace> Make(const skcms_ICCProfile& profile) {
        return sk_make_sp<SkColorSpace>(profile.trc[0].parametric, profile.toXYZD50, false);
    }
    static bool Equals(const SkColorSpace* a, const SkColorSpace* b) {
        if (a == b) return true;
        bool aSrgb = !a || a->fIsSRGB;
        bool bSrgb = !b || b->fIsSRGB;
        if (aSrgb && bSrgb) return true;
        if (!a || !b) return false;
        return std::memcmp(&a->fTransferFn, &b->fTransferFn, sizeof(fTransferFn)) == 0
            && std::memcmp(&a->fToXYZD50, &b->fToXYZD50, sizeof(fToXYZD50)) == 0;
    }

    void transferFn(skcms_TransferFunction* fn) const {
        if (fn) *fn = fTransferFn;
    }
    bool toXYZD50(skcms_Matrix3x3* m) const {
        if (m) *m = fToXYZD50;
        return true;
    }

private:
    skcms_TransferFunction fTransferFn = SkNamedTransferFn::kSRGB;
    skcms_Matrix3x3 fToXYZD50 = SkNamedGamut::kSRGB;
    bool fIsSRGB = true;
};

struct SkPoint {
    SkScalar fX = 0.0f;
    SkScalar fY = 0.0f;
    static constexpr SkPoint Make(SkScalar x, SkScalar y) { return {x, y}; }
    constexpr void set(SkScalar x, SkScalar y) { fX = x; fY = y; }
    constexpr SkScalar x() const { return fX; }
    constexpr SkScalar y() const { return fY; }
    SkScalar length() const { return std::hypot(fX, fY); }
    bool normalize() {
        SkScalar len = length();
        if (!(len > 0.0f) || !std::isfinite(len)) return false;
        fX /= len;
        fY /= len;
        return true;
    }
    constexpr SkPoint& operator+=(const SkPoint& v) { fX += v.fX; fY += v.fY; return *this; }
    constexpr SkPoint& operator-=(const SkPoint& v) { fX -= v.fX; fY -= v.fY; return *this; }
    constexpr SkPoint& operator*=(SkScalar s) { fX *= s; fY *= s; return *this; }
    friend constexpr SkPoint operator+(const SkPoint& a, const SkPoint& b) { return {a.fX + b.fX, a.fY + b.fY}; }
    friend constexpr SkPoint operator-(const SkPoint& a, const SkPoint& b) { return {a.fX - b.fX, a.fY - b.fY}; }
    friend constexpr SkPoint operator*(const SkPoint& a, SkScalar s) { return {a.fX * s, a.fY * s}; }
    friend constexpr SkPoint operator*(SkScalar s, const SkPoint& a) { return {a.fX * s, a.fY * s}; }
    constexpr bool operator==(const SkPoint& o) const { return fX == o.fX && fY == o.fY; }
    constexpr bool operator!=(const SkPoint& o) const { return !(*this == o); }
};
using SkVector = SkPoint;

struct SkIPoint {
    std::int32_t fX = 0;
    std::int32_t fY = 0;
    static constexpr SkIPoint Make(std::int32_t x, std::int32_t y) { return {x, y}; }
    constexpr std::int32_t x() const { return fX; }
    constexpr std::int32_t y() const { return fY; }
};

struct SkSize {
    SkScalar fWidth = 0.0f;
    SkScalar fHeight = 0.0f;
    static constexpr SkSize Make(SkScalar w, SkScalar h) { return {w, h}; }
    constexpr SkScalar width() const { return fWidth; }
    constexpr SkScalar height() const { return fHeight; }
    constexpr bool operator==(const SkSize& o) const { return fWidth == o.fWidth && fHeight == o.fHeight; }
    constexpr bool operator!=(const SkSize& o) const { return !(*this == o); }
};

struct SkISize {
    std::int32_t fWidth = 0;
    std::int32_t fHeight = 0;
    static constexpr SkISize Make(std::int32_t w, std::int32_t h) { return {w, h}; }
    static constexpr SkISize MakeEmpty() { return {0, 0}; }
    constexpr std::int32_t width() const { return fWidth; }
    constexpr std::int32_t height() const { return fHeight; }
    constexpr bool isEmpty() const { return fWidth <= 0 || fHeight <= 0; }
    constexpr bool operator==(const SkISize& o) const { return fWidth == o.fWidth && fHeight == o.fHeight; }
    constexpr bool operator!=(const SkISize& o) const { return !(*this == o); }
};

struct SkIRect {
    std::int32_t fLeft = 0;
    std::int32_t fTop = 0;
    std::int32_t fRight = 0;
    std::int32_t fBottom = 0;

    static constexpr SkIRect MakeEmpty() { return {0, 0, 0, 0}; }
    static constexpr SkIRect MakeLTRB(std::int32_t l, std::int32_t t, std::int32_t r, std::int32_t b) {
        return {l, t, r, b};
    }
    static constexpr SkIRect MakeXYWH(std::int32_t x, std::int32_t y, std::int32_t w, std::int32_t h) {
        return {x, y, x + w, y + h};
    }
    static constexpr SkIRect MakeWH(std::int32_t w, std::int32_t h) { return {0, 0, w, h}; }
    static constexpr SkIRect MakeSize(const SkISize& sz) { return {0, 0, sz.fWidth, sz.fHeight}; }
    constexpr std::int32_t x() const { return fLeft; }
    constexpr std::int32_t y() const { return fTop; }
    constexpr std::int32_t left() const { return fLeft; }
    constexpr std::int32_t top() const { return fTop; }
    constexpr std::int32_t right() const { return fRight; }
    constexpr std::int32_t bottom() const { return fBottom; }
    constexpr std::int32_t width() const { return fRight - fLeft; }
    constexpr std::int32_t height() const { return fBottom - fTop; }
    constexpr SkISize size() const { return {width(), height()}; }
    constexpr bool isEmpty() const { return fLeft >= fRight || fTop >= fBottom; }
    constexpr bool intersect(const SkIRect& o) {
        std::int32_t l = fLeft > o.fLeft ? fLeft : o.fLeft;
        std::int32_t t = fTop > o.fTop ? fTop : o.fTop;
        std::int32_t r = fRight < o.fRight ? fRight : o.fRight;
        std::int32_t b = fBottom < o.fBottom ? fBottom : o.fBottom;
        if (l >= r || t >= b) {
            *this = MakeEmpty();
            return false;
        }
        *this = {l, t, r, b};
        return true;
    }
};

struct SkRect {
    SkScalar fLeft = 0.0f;
    SkScalar fTop = 0.0f;
    SkScalar fRight = 0.0f;
    SkScalar fBottom = 0.0f;

    static constexpr SkRect MakeEmpty() { return {0.0f, 0.0f, 0.0f, 0.0f}; }
    static constexpr SkRect MakeLTRB(SkScalar l, SkScalar t, SkScalar r, SkScalar b) {
        return {l, t, r, b};
    }
    static constexpr SkRect MakeXYWH(SkScalar x, SkScalar y, SkScalar w, SkScalar h) {
        return {x, y, x + w, y + h};
    }
    static constexpr SkRect MakeWH(SkScalar w, SkScalar h) { return {0.0f, 0.0f, w, h}; }
    static constexpr SkRect MakeIWH(int w, int h) { return {0.0f, 0.0f, static_cast<SkScalar>(w), static_cast<SkScalar>(h)}; }
    static constexpr SkRect Make(const SkIRect& ir) {
        return {
            static_cast<SkScalar>(ir.fLeft),
            static_cast<SkScalar>(ir.fTop),
            static_cast<SkScalar>(ir.fRight),
            static_cast<SkScalar>(ir.fBottom),
        };
    }
    static constexpr SkRect Make(const SkISize& sz) {
        return {0.0f, 0.0f, static_cast<SkScalar>(sz.fWidth), static_cast<SkScalar>(sz.fHeight)};
    }
    constexpr SkScalar x() const { return fLeft; }
    constexpr SkScalar y() const { return fTop; }
    constexpr SkScalar left() const { return fLeft; }
    constexpr SkScalar top() const { return fTop; }
    constexpr SkScalar right() const { return fRight; }
    constexpr SkScalar bottom() const { return fBottom; }
    constexpr SkScalar width() const { return fRight - fLeft; }
    constexpr SkScalar height() const { return fBottom - fTop; }
    constexpr SkSize size() const { return {width(), height()}; }
    constexpr bool isEmpty() const { return fLeft >= fRight || fTop >= fBottom; }
    constexpr void offset(SkScalar dx, SkScalar dy) {
        fLeft += dx; fRight += dx; fTop += dy; fBottom += dy;
    }
    constexpr SkRect makeOffset(SkScalar dx, SkScalar dy) const {
        return {fLeft + dx, fTop + dy, fRight + dx, fBottom + dy};
    }
    constexpr void inset(SkScalar dx, SkScalar dy) {
        fLeft += dx; fTop += dy; fRight -= dx; fBottom -= dy;
    }
    constexpr void outset(SkScalar dx, SkScalar dy) { inset(-dx, -dy); }
    constexpr SkRect makeInset(SkScalar dx, SkScalar dy) const {
        return {fLeft + dx, fTop + dy, fRight - dx, fBottom - dy};
    }
    constexpr SkRect makeOutset(SkScalar dx, SkScalar dy) const { return makeInset(-dx, -dy); }
    constexpr bool intersect(const SkRect& o) {
        SkScalar l = fLeft > o.fLeft ? fLeft : o.fLeft;
        SkScalar t = fTop > o.fTop ? fTop : o.fTop;
        SkScalar r = fRight < o.fRight ? fRight : o.fRight;
        SkScalar b = fBottom < o.fBottom ? fBottom : o.fBottom;
        if (l >= r || t >= b) {
            *this = MakeEmpty();
            return false;
        }
        *this = {l, t, r, b};
        return true;
    }
    static constexpr bool Intersects(const SkRect& a, const SkRect& b) {
        return a.fLeft < b.fRight && b.fLeft < a.fRight && a.fTop < b.fBottom && b.fTop < a.fBottom;
    }
    constexpr bool contains(SkScalar x, SkScalar y) const {
        return x >= fLeft && x < fRight && y >= fTop && y < fBottom;
    }
    constexpr bool contains(const SkRect& r) const {
        return !r.isEmpty() && !this->isEmpty()
            && fLeft <= r.fLeft && fTop <= r.fTop
            && fRight >= r.fRight && fBottom >= r.fBottom;
    }
    SkIRect roundIn() const {
        return {
            static_cast<std::int32_t>(std::ceil(fLeft)),
            static_cast<std::int32_t>(std::ceil(fTop)),
            static_cast<std::int32_t>(std::floor(fRight)),
            static_cast<std::int32_t>(std::floor(fBottom)),
        };
    }
    SkIRect roundOut() const {
        return {
            static_cast<std::int32_t>(std::floor(fLeft)),
            static_cast<std::int32_t>(std::floor(fTop)),
            static_cast<std::int32_t>(std::ceil(fRight)),
            static_cast<std::int32_t>(std::ceil(fBottom)),
        };
    }
    SkIRect round() const {
        return {
            static_cast<std::int32_t>(std::lround(fLeft)),
            static_cast<std::int32_t>(std::lround(fTop)),
            static_cast<std::int32_t>(std::lround(fRight)),
            static_cast<std::int32_t>(std::lround(fBottom)),
        };
    }
};

class SkRRect {
public:
    enum Corner : int {
        kUpperLeft_Corner = 0,
        kUpperRight_Corner = 1,
        kLowerRight_Corner = 2,
        kLowerLeft_Corner = 3,
    };

    SkRRect() = default;
    static SkRRect MakeEmpty() { return SkRRect(); }
    static SkRRect MakeRect(const SkRect& rect) {
        SkRRect rr;
        rr.setRect(rect);
        return rr;
    }
    static SkRRect MakeRectXY(const SkRect& rect, SkScalar xRad, SkScalar yRad) {
        SkRRect rr;
        rr.setRectXY(rect, xRad, yRad);
        return rr;
    }
    void setEmpty() {
        fRect = SkRect::MakeEmpty();
        for (auto& r : fRadii) r = {0.0f, 0.0f};
    }
    void setRect(const SkRect& rect) {
        fRect = rect;
        for (auto& r : fRadii) r = {0.0f, 0.0f};
    }
    void setRectXY(const SkRect& rect, SkScalar xRad, SkScalar yRad) {
        fRect = rect;
        for (auto& r : fRadii) r = {xRad, yRad};
    }
    void setNinePatch(const SkRect& rect, SkScalar lRad, SkScalar tRad, SkScalar rRad, SkScalar bRad) {
        fRect = rect;
        fRadii[0] = {lRad, tRad};
        fRadii[1] = {rRad, tRad};
        fRadii[2] = {rRad, bRad};
        fRadii[3] = {lRad, bRad};
    }
    void setRectRadii(const SkRect& rect, const SkVector radii[4]) {
        fRect = rect;
        if (radii) {
            for (int i = 0; i < 4; ++i) fRadii[i] = radii[i];
        } else {
            for (auto& r : fRadii) r = {0.0f, 0.0f};
        }
    }
    const SkRect& rect() const { return fRect; }
    const SkRect& getBounds() const { return fRect; }
    SkScalar width() const { return fRect.width(); }
    SkScalar height() const { return fRect.height(); }
    SkVector radii(Corner c) const { return fRadii[static_cast<int>(c) & 3]; }
    SkScalar rx() const { return fRadii[0].fX; }
    SkScalar ry() const { return fRadii[0].fY; }
    bool isEmpty() const { return fRect.isEmpty(); }
    bool isRect() const {
        for (const auto& r : fRadii) {
            if (r.fX > 0.0f && r.fY > 0.0f) return false;
        }
        return !fRect.isEmpty();
    }
    void toRadii8(float out[8]) const {
        for (int i = 0; i < 4; ++i) {
            out[i * 2] = fRadii[i].fX;
            out[i * 2 + 1] = fRadii[i].fY;
        }
    }

private:
    SkRect fRect{};
    SkVector fRadii[4]{};
};

class SkMatrix {
public:
    enum {
        kMScaleX = 0,
        kMSkewX  = 1,
        kMTransX = 2,
        kMSkewY  = 3,
        kMScaleY = 4,
        kMTransY = 5,
        kMPersp0 = 6,
        kMPersp1 = 7,
        kMPersp2 = 8,
    };

    SkMatrix() { setIdentity(); }

    static SkMatrix I() { return SkMatrix(); }
    static SkMatrix Translate(SkScalar dx, SkScalar dy) {
        SkMatrix m;
        m.fMat[2] = dx;
        m.fMat[5] = dy;
        return m;
    }
    static SkMatrix Translate(SkPoint p) { return Translate(p.fX, p.fY); }
    static SkMatrix Scale(SkScalar sx, SkScalar sy) {
        SkMatrix m;
        m.fMat[0] = sx;
        m.fMat[4] = sy;
        return m;
    }
    static SkMatrix RotateDeg(SkScalar deg) {
        SkMatrix m;
        m.setRotate(deg);
        return m;
    }
    static SkMatrix RotateDeg(SkScalar deg, SkPoint pt) {
        SkMatrix m;
        m.setRotate(deg, pt.fX, pt.fY);
        return m;
    }
    static SkMatrix Concat(const SkMatrix& a, const SkMatrix& b) {
        SkMatrix r;
        for (int row = 0; row < 3; ++row) {
            for (int col = 0; col < 3; ++col) {
                r.fMat[row * 3 + col] =
                    a.fMat[row * 3 + 0] * b.fMat[0 * 3 + col] +
                    a.fMat[row * 3 + 1] * b.fMat[1 * 3 + col] +
                    a.fMat[row * 3 + 2] * b.fMat[2 * 3 + col];
            }
        }
        return r;
    }
    static SkMatrix MakeAll(
        SkScalar scaleX, SkScalar skewX, SkScalar transX,
        SkScalar skewY, SkScalar scaleY, SkScalar transY,
        SkScalar pers0 = 0.0f, SkScalar pers1 = 0.0f, SkScalar pers2 = 1.0f) {
        SkMatrix m;
        m.setAll(scaleX, skewX, transX, skewY, scaleY, transY, pers0, pers1, pers2);
        return m;
    }

    void reset() { setIdentity(); }
    void setIdentity() {
        fMat[0] = 1.0f; fMat[1] = 0.0f; fMat[2] = 0.0f;
        fMat[3] = 0.0f; fMat[4] = 1.0f; fMat[5] = 0.0f;
        fMat[6] = 0.0f; fMat[7] = 0.0f; fMat[8] = 1.0f;
    }
    void setAll(
        SkScalar scaleX, SkScalar skewX, SkScalar transX,
        SkScalar skewY, SkScalar scaleY, SkScalar transY,
        SkScalar pers0, SkScalar pers1, SkScalar pers2) {
        fMat[0] = scaleX; fMat[1] = skewX;  fMat[2] = transX;
        fMat[3] = skewY;  fMat[4] = scaleY; fMat[5] = transY;
        fMat[6] = pers0;  fMat[7] = pers1;  fMat[8] = pers2;
    }
    void setAffine(const SkScalar affine[6]) {
        setAll(affine[0], affine[2], affine[4], affine[1], affine[3], affine[5], 0.0f, 0.0f, 1.0f);
    }
    void setTranslate(SkScalar dx, SkScalar dy) {
        setIdentity();
        fMat[2] = dx;
        fMat[5] = dy;
    }
    void setScale(SkScalar sx, SkScalar sy, SkScalar px = 0.0f, SkScalar py = 0.0f) {
        setIdentity();
        fMat[0] = sx;
        fMat[4] = sy;
        fMat[2] = px - sx * px;
        fMat[5] = py - sy * py;
    }
    void setRotate(SkScalar degrees, SkScalar px = 0.0f, SkScalar py = 0.0f) {
        float rad = degrees * (3.14159265358979323846f / 180.0f);
        float c = std::cos(rad);
        float s = std::sin(rad);
        fMat[0] = c;    fMat[1] = -s;   fMat[2] = px - c * px + s * py;
        fMat[3] = s;    fMat[4] = c;    fMat[5] = py - s * px - c * py;
        fMat[6] = 0.0f; fMat[7] = 0.0f; fMat[8] = 1.0f;
    }

    SkMatrix& preTranslate(SkScalar dx, SkScalar dy) {
        *this = Concat(*this, Translate(dx, dy));
        return *this;
    }
    SkMatrix& postTranslate(SkScalar dx, SkScalar dy) {
        *this = Concat(Translate(dx, dy), *this);
        return *this;
    }
    SkMatrix& preScale(SkScalar sx, SkScalar sy, SkScalar px = 0.0f, SkScalar py = 0.0f) {
        SkMatrix s;
        s.setScale(sx, sy, px, py);
        *this = Concat(*this, s);
        return *this;
    }
    SkMatrix& postScale(SkScalar sx, SkScalar sy, SkScalar px = 0.0f, SkScalar py = 0.0f) {
        SkMatrix s;
        s.setScale(sx, sy, px, py);
        *this = Concat(s, *this);
        return *this;
    }
    SkMatrix& preRotate(SkScalar degrees, SkScalar px = 0.0f, SkScalar py = 0.0f) {
        SkMatrix r;
        r.setRotate(degrees, px, py);
        *this = Concat(*this, r);
        return *this;
    }
    SkMatrix& postRotate(SkScalar degrees, SkScalar px = 0.0f, SkScalar py = 0.0f) {
        SkMatrix r;
        r.setRotate(degrees, px, py);
        *this = Concat(r, *this);
        return *this;
    }
    SkMatrix& preConcat(const SkMatrix& m) {
        *this = Concat(*this, m);
        return *this;
    }
    SkMatrix& postConcat(const SkMatrix& m) {
        *this = Concat(m, *this);
        return *this;
    }

    friend SkMatrix operator*(const SkMatrix& a, const SkMatrix& b) { return Concat(a, b); }

    bool isIdentity() const {
        return fMat[0] == 1.0f && fMat[1] == 0.0f && fMat[2] == 0.0f
            && fMat[3] == 0.0f && fMat[4] == 1.0f && fMat[5] == 0.0f
            && fMat[6] == 0.0f && fMat[7] == 0.0f && fMat[8] == 1.0f;
    }
    bool isTranslate() const {
        return fMat[0] == 1.0f && fMat[1] == 0.0f
            && fMat[3] == 0.0f && fMat[4] == 1.0f
            && fMat[6] == 0.0f && fMat[7] == 0.0f && fMat[8] == 1.0f;
    }
    bool isScaleTranslate() const {
        return fMat[1] == 0.0f && fMat[3] == 0.0f
            && fMat[6] == 0.0f && fMat[7] == 0.0f && fMat[8] == 1.0f;
    }
    bool hasPerspective() const {
        return fMat[6] != 0.0f || fMat[7] != 0.0f || fMat[8] != 1.0f;
    }
    bool rectStaysRect() const {
        if (hasPerspective()) return false;
        return (fMat[1] == 0.0f && fMat[3] == 0.0f && fMat[0] != 0.0f && fMat[4] != 0.0f)
            || (fMat[0] == 0.0f && fMat[4] == 0.0f && fMat[1] != 0.0f && fMat[3] != 0.0f);
    }
    SkScalar getMinScale() const {
        if (hasPerspective()) return -1.0f;
        if (fMat[1] == 0.0f && fMat[3] == 0.0f) {
            SkScalar sx = std::fabs(fMat[0]);
            SkScalar sy = std::fabs(fMat[4]);
            return sx < sy ? sx : sy;
        }
        double a = fMat[0], b = fMat[1], c = fMat[3], d = fMat[4];
        double s1 = a * a + b * b + c * c + d * d;
        double det = a * d - b * c;
        double disc = std::max(0.0, s1 * s1 - 4.0 * det * det);
        return static_cast<SkScalar>(std::sqrt(std::max(0.0, 0.5 * (s1 - std::sqrt(disc)))));
    }
    void setScaleTranslate(SkScalar sx, SkScalar sy, SkScalar tx, SkScalar ty) {
        fMat[0] = sx;   fMat[1] = 0.0f; fMat[2] = tx;
        fMat[3] = 0.0f; fMat[4] = sy;   fMat[5] = ty;
        fMat[6] = 0.0f; fMat[7] = 0.0f; fMat[8] = 1.0f;
    }
    static SkMatrix RectToRect(const SkRect& src, const SkRect& dst) {
        if (src.isEmpty()) return I();
        if (dst.isEmpty()) return Scale(0.0f, 0.0f);
        SkScalar sx = dst.width() / src.width();
        SkScalar sy = dst.height() / src.height();
        SkMatrix m;
        m.setScaleTranslate(sx, sy, dst.fLeft - src.fLeft * sx, dst.fTop - src.fTop * sy);
        return m;
    }
    static SkMatrix RectToRectOrIdentity(const SkRect& src, const SkRect& dst) {
        return src.isEmpty() ? I() : RectToRect(src, dst);
    }

    SkScalar get(int idx) const { return (idx >= 0 && idx < 9) ? fMat[idx] : 0.0f; }
    SkScalar getScaleX() const { return fMat[0]; }
    SkScalar getSkewX() const { return fMat[1]; }
    SkScalar getTranslateX() const { return fMat[2]; }
    SkScalar getSkewY() const { return fMat[3]; }
    SkScalar getScaleY() const { return fMat[4]; }
    SkScalar getTranslateY() const { return fMat[5]; }

    SkPoint mapPoint(SkPoint p) const {
        float w = fMat[6] * p.fX + fMat[7] * p.fY + fMat[8];
        float invW = (std::fabs(w) > 1e-6f) ? (1.0f / w) : 1.0f;
        return {
            (fMat[0] * p.fX + fMat[1] * p.fY + fMat[2]) * invW,
            (fMat[3] * p.fX + fMat[4] * p.fY + fMat[5]) * invW,
        };
    }
    SkPoint mapXY(SkScalar x, SkScalar y) const { return mapPoint({x, y}); }
    SkRect mapRect(const SkRect& src) const {
        if (src.isEmpty()) return SkRect::MakeEmpty();
        SkPoint pts[4] = {
            mapPoint({src.fLeft, src.fTop}),
            mapPoint({src.fRight, src.fTop}),
            mapPoint({src.fRight, src.fBottom}),
            mapPoint({src.fLeft, src.fBottom}),
        };
        SkScalar minX = pts[0].fX, maxX = pts[0].fX;
        SkScalar minY = pts[0].fY, maxY = pts[0].fY;
        for (int i = 1; i < 4; ++i) {
            if (pts[i].fX < minX) minX = pts[i].fX;
            if (pts[i].fX > maxX) maxX = pts[i].fX;
            if (pts[i].fY < minY) minY = pts[i].fY;
            if (pts[i].fY > maxY) maxY = pts[i].fY;
        }
        return SkRect::MakeLTRB(minX, minY, maxX, maxY);
    }
    bool invert(SkMatrix* inverse) const {
        const float* m = fMat;
        float c00 = m[4] * m[8] - m[5] * m[7];
        float c01 = -(m[3] * m[8] - m[5] * m[6]);
        float c02 = m[3] * m[7] - m[4] * m[6];
        float det = m[0] * c00 + m[1] * c01 + m[2] * c02;
        if (std::fabs(det) < 1e-12f) return false;
        if (inverse) {
            float inv = 1.0f / det;
            inverse->setAll(
                c00 * inv, -(m[1] * m[8] - m[2] * m[7]) * inv, (m[1] * m[5] - m[2] * m[4]) * inv,
                c01 * inv, (m[0] * m[8] - m[2] * m[6]) * inv, -(m[0] * m[5] - m[2] * m[3]) * inv,
                c02 * inv, -(m[0] * m[7] - m[1] * m[6]) * inv, (m[0] * m[4] - m[1] * m[3]) * inv);
        }
        return true;
    }

    const float* data9() const { return fMat; }
    float* mutableData9() { return fMat; }

private:
    float fMat[9]{};
};

class SkM44 {
public:
    SkM44() { setIdentity(); }
    explicit SkM44(const SkMatrix& m) {
        setIdentity();
        fMat[0][0] = m.get(0); fMat[0][1] = m.get(1); fMat[0][3] = m.get(2);
        fMat[1][0] = m.get(3); fMat[1][1] = m.get(4); fMat[1][3] = m.get(5);
        fMat[3][0] = m.get(6); fMat[3][1] = m.get(7); fMat[3][3] = m.get(8);
    }
    SkM44(
        SkScalar m0, SkScalar m4, SkScalar m8,  SkScalar m12,
        SkScalar m1, SkScalar m5, SkScalar m9,  SkScalar m13,
        SkScalar m2, SkScalar m6, SkScalar m10, SkScalar m14,
        SkScalar m3, SkScalar m7, SkScalar m11, SkScalar m15) {
        fMat[0][0] = m0; fMat[0][1] = m4; fMat[0][2] = m8;  fMat[0][3] = m12;
        fMat[1][0] = m1; fMat[1][1] = m5; fMat[1][2] = m9;  fMat[1][3] = m13;
        fMat[2][0] = m2; fMat[2][1] = m6; fMat[2][2] = m10; fMat[2][3] = m14;
        fMat[3][0] = m3; fMat[3][1] = m7; fMat[3][2] = m11; fMat[3][3] = m15;
    }

    void setIdentity() {
        std::memset(fMat, 0, sizeof(fMat));
        fMat[0][0] = 1.0f;
        fMat[1][1] = 1.0f;
        fMat[2][2] = 1.0f;
        fMat[3][3] = 1.0f;
    }
    SkScalar rc(int r, int c) const {
        return (r >= 0 && r < 4 && c >= 0 && c < 4) ? fMat[r][c] : 0.0f;
    }
    void setRC(int r, int c, SkScalar v) {
        if (r >= 0 && r < 4 && c >= 0 && c < 4) fMat[r][c] = v;
    }
    SkMatrix asM33() const {
        return SkMatrix::MakeAll(
            fMat[0][0], fMat[0][1], fMat[0][3],
            fMat[1][0], fMat[1][1], fMat[1][3],
            fMat[3][0], fMat[3][1], fMat[3][3]);
    }
    void preConcat(const SkM44& b) { *this = *this * b; }
    void postConcat(const SkM44& a) { *this = a * *this; }
    friend SkM44 operator*(const SkM44& a, const SkM44& b) {
        SkM44 out;
        for (int r = 0; r < 4; ++r) {
            for (int c = 0; c < 4; ++c) {
                SkScalar sum = 0.0f;
                for (int k = 0; k < 4; ++k) sum += a.fMat[r][k] * b.fMat[k][c];
                out.fMat[r][c] = sum;
            }
        }
        return out;
    }

private:
    SkScalar fMat[4][4]{};
};

struct SkImageInfo {
    std::int32_t fWidth = 0;
    std::int32_t fHeight = 0;
    SkColorType fColorType = kUnknown_SkColorType;
    SkAlphaType fAlphaType = kUnknown_SkAlphaType;
    sk_sp<SkColorSpace> fColorSpace;

    static SkImageInfo Make(std::int32_t w, std::int32_t h, SkColorType ct, SkAlphaType at, sk_sp<SkColorSpace> cs = nullptr) {
        return {w, h, ct, at, std::move(cs)};
    }
    static SkImageInfo Make(SkISize sz, SkColorType ct, SkAlphaType at, sk_sp<SkColorSpace> cs = nullptr) {
        return {sz.fWidth, sz.fHeight, ct, at, std::move(cs)};
    }
    static SkImageInfo MakeN32Premul(std::int32_t w, std::int32_t h, sk_sp<SkColorSpace> cs = nullptr) {
        return {w, h, kN32_SkColorType, kPremul_SkAlphaType, std::move(cs)};
    }

    std::int32_t width() const { return fWidth; }
    std::int32_t height() const { return fHeight; }
    SkISize dimensions() const { return {fWidth, fHeight}; }
    SkColorType colorType() const { return fColorType; }
    SkAlphaType alphaType() const { return fAlphaType; }
    SkColorSpace* colorSpace() const { return fColorSpace.get(); }
    sk_sp<SkColorSpace> refColorSpace() const { return fColorSpace; }

    SkImageInfo makeWH(int newW, int newH) const {
        return {newW, newH, fColorType, fAlphaType, fColorSpace};
    }
    SkImageInfo makeColorSpace(sk_sp<SkColorSpace> cs) const {
        return {fWidth, fHeight, fColorType, fAlphaType, std::move(cs)};
    }
    SkImageInfo makeAlphaType(SkAlphaType at) const {
        return {fWidth, fHeight, fColorType, at, fColorSpace};
    }

    std::size_t bytesPerPixel() const {
        switch (fColorType) {
        case kUnknown_SkColorType: return 0u;
        case kAlpha_8_SkColorType: return 1u;
        case kRGB_565_SkColorType:
        case kARGB_4444_SkColorType:
        case kA16_unorm_SkColorType:
            return 2u;
        case kRGBA_F16_SkColorType: return 8u;
        case kRGBA_F32_SkColorType: return 16u;
        default: return 4u;
        }
    }
    std::size_t minRowBytes() const { return static_cast<std::size_t>(fWidth > 0 ? fWidth : 0) * bytesPerPixel(); }
    std::size_t computeByteSize(std::size_t rowBytes) const {
        if (fHeight <= 0) return 0u;
        return static_cast<std::size_t>(fHeight - 1) * rowBytes + minRowBytes();
    }
    std::size_t computeMinByteSize() const { return minRowBytes() * static_cast<std::size_t>(fHeight > 0 ? fHeight : 0); }
};

enum class SkFilterMode : int {
    kNearest = 0,
    kLinear = 1,
};

enum class SkMipmapMode : int {
    kNone = 0,
    kNearest = 1,
    kLinear = 2,
};

struct SkSamplingOptions {
    SkFilterMode filter = SkFilterMode::kNearest;
    SkMipmapMode mipmap = SkMipmapMode::kNone;

    constexpr SkSamplingOptions() = default;
    constexpr explicit SkSamplingOptions(SkFilterMode fm, SkMipmapMode mm = SkMipmapMode::kNone)
        : filter(fm), mipmap(mm) {}
};

class SkColorFilter;

class SkShader : public SkRefCnt {
public:
    explicit SkShader(MindSkShader* handle) : fHandle(handle) {}
    ~SkShader() override {
        if (fHandle) {
            mind_skia_shader_destroy(fHandle);
        }
    }
    const MindSkShader* raw() const { return fHandle; }
    sk_sp<SkShader> makeWithColorFilter(sk_sp<SkColorFilter>) const {
        return sk_ref_sp(const_cast<SkShader*>(this));
    }
    sk_sp<SkShader> makeWithLocalMatrix(const SkMatrix&) const {
        return sk_ref_sp(const_cast<SkShader*>(this));
    }

private:
    MindSkShader* fHandle = nullptr;
};

class SkGradient {
public:
    class Colors {
    public:
        Colors() = default;
        Colors(
            SkSpan<const SkColor4f> colors,
            SkSpan<const SkScalar> positions,
            SkTileMode tileMode,
            sk_sp<SkColorSpace> colorSpace = nullptr)
            : fTileMode(tileMode), fColorSpace(std::move(colorSpace)) {
            fColorsArgb.reserve(colors.size());
            for (const auto& c : colors) fColorsArgb.push_back(c.toSkColor());
            fPositions.assign(positions.begin(), positions.end());
        }
        Colors(
            SkSpan<const SkColor4f> colors,
            SkTileMode tileMode,
            sk_sp<SkColorSpace> colorSpace = nullptr)
            : Colors(colors, {}, tileMode, std::move(colorSpace)) {}

        const std::vector<std::uint32_t>& colorsArgb() const { return fColorsArgb; }
        const std::vector<float>& positions() const { return fPositions; }
        SkTileMode tileMode() const { return fTileMode; }

    private:
        std::vector<std::uint32_t> fColorsArgb;
        std::vector<float> fPositions;
        SkTileMode fTileMode = SkTileMode::kClamp;
        sk_sp<SkColorSpace> fColorSpace;
    };

    struct Interpolation {
        enum class InPremul : bool { kNo = false, kYes = true };
        enum class ColorSpace : std::uint8_t {
            kDestination = 0,
            kSRGBLinear = 1,
            kLab = 2,
            kOKLab = 3,
            kOKLabGamutMap = 4,
            kLCH = 5,
            kOKLCH = 6,
            kOKLCHGamutMap = 7,
            kSRGB = 8,
            kHSL = 9,
            kHWB = 10,
            kDisplayP3 = 11,
            kRec2020 = 12,
            kProphotoRGB = 13,
            kA98RGB = 14,
        };
        enum class HueMethod : std::uint8_t {
            kShorter = 0,
            kLonger = 1,
            kIncreasing = 2,
            kDecreasing = 3,
        };

        InPremul fInPremul = InPremul::kNo;
        ColorSpace fColorSpace = ColorSpace::kDestination;
        HueMethod fHueMethod = HueMethod::kShorter;
    };

    SkGradient() = default;
    SkGradient(Colors colors, const Interpolation& interp)
        : fColors(std::move(colors)), fInterpolation(interp) {}

    const Colors& colors() const { return fColors; }
    const Interpolation& interpolation() const { return fInterpolation; }

private:
    Colors fColors;
    Interpolation fInterpolation{};
};

class SkBlender : public SkRefCnt {
public:
    explicit SkBlender(SkBlendMode mode) : fMode(mode) {}
    static sk_sp<SkBlender> Mode(SkBlendMode mode) { return sk_make_sp<SkBlender>(mode); }
    SkBlendMode mode() const { return fMode; }

private:
    SkBlendMode fMode;
};

namespace SkShaders {
inline sk_sp<SkShader> Empty() { return nullptr; }
inline sk_sp<SkShader> Color(SkColor c) {
    MindSkShader* h = mind_skia_shader_color_create(c);
    return h ? sk_make_sp<SkShader>(h) : nullptr;
}
inline sk_sp<SkShader> Color(const SkColor4f& c, sk_sp<SkColorSpace> = nullptr) {
    return Color(c.toSkColor());
}
inline sk_sp<SkShader> Blend(SkBlendMode, sk_sp<SkShader> dst, sk_sp<SkShader> src) {
    return src ? src : dst;
}
inline sk_sp<SkShader> Blend(sk_sp<SkBlender>, sk_sp<SkShader> dst, sk_sp<SkShader> src) {
    return src ? src : dst;
}
inline sk_sp<SkShader> MakeTurbulence(SkScalar, SkScalar, int, SkScalar, const SkISize* = nullptr) {
    return Color(0x80808080u);
}
inline sk_sp<SkShader> MakeFractalNoise(SkScalar, SkScalar, int, SkScalar, const SkISize* = nullptr) {
    return Color(0x80808080u);
}
inline sk_sp<SkShader> LinearGradient(const SkPoint pts[2], const SkGradient& grad, const SkMatrix* localMatrix = nullptr) {
    const auto& cols = grad.colors().colorsArgb();
    if (!pts || cols.empty()) return nullptr;
    const auto& pos = grad.colors().positions();
    MindSkShader* h = mind_skia_shader_linear_create_ex(
        pts[0].fX, pts[0].fY, pts[1].fX, pts[1].fY,
        cols.data(),
        pos.size() == cols.size() ? pos.data() : nullptr,
        cols.size(),
        static_cast<std::uint32_t>(grad.colors().tileMode()),
        localMatrix ? localMatrix->data9() : nullptr);
    return h ? sk_make_sp<SkShader>(h) : nullptr;
}
inline sk_sp<SkShader> RadialGradient(const SkPoint& center, SkScalar radius, const SkGradient& grad, const SkMatrix* localMatrix = nullptr) {
    const auto& cols = grad.colors().colorsArgb();
    if (cols.empty()) return nullptr;
    const auto& pos = grad.colors().positions();
    MindSkShader* h = mind_skia_shader_radial_create_ex(
        center.fX, center.fY, radius,
        cols.data(),
        pos.size() == cols.size() ? pos.data() : nullptr,
        cols.size(),
        static_cast<std::uint32_t>(grad.colors().tileMode()),
        localMatrix ? localMatrix->data9() : nullptr);
    return h ? sk_make_sp<SkShader>(h) : nullptr;
}
inline sk_sp<SkShader> TwoPointConicalGradient(
    const SkPoint& start, SkScalar startRadius,
    const SkPoint& end, SkScalar endRadius,
    const SkGradient& grad, const SkMatrix* localMatrix = nullptr) {
    (void)start;
    SkScalar rad = endRadius > startRadius ? endRadius : startRadius;
    return RadialGradient(end, rad > 0.0f ? rad : 1.0f, grad, localMatrix);
}
inline sk_sp<SkShader> SweepGradient(
    const SkPoint& center, SkScalar startAngle, SkScalar endAngle,
    const SkGradient& grad, const SkMatrix* localMatrix = nullptr) {
    const auto& cols = grad.colors().colorsArgb();
    if (cols.empty()) return nullptr;
    const auto& pos = grad.colors().positions();
    MindSkShader* h = mind_skia_shader_sweep_create(
        center.fX, center.fY, startAngle, endAngle,
        cols.data(),
        pos.size() == cols.size() ? pos.data() : nullptr,
        cols.size(),
        static_cast<std::uint32_t>(grad.colors().tileMode()),
        localMatrix ? localMatrix->data9() : nullptr);
    return h ? sk_make_sp<SkShader>(h) : nullptr;
}
inline sk_sp<SkShader> SweepGradient(const SkPoint& center, const SkGradient& grad, const SkMatrix* localMatrix = nullptr) {
    return SweepGradient(center, 0.0f, 360.0f, grad, localMatrix);
}
} // namespace SkShaders

class SkGradientShader {
public:
    static sk_sp<SkShader> MakeLinear(
        const SkPoint pts[2],
        const SkColor colors[],
        const SkScalar pos[],
        int count,
        SkTileMode mode,
        std::uint32_t = 0,
        const SkMatrix* localMatrix = nullptr) {
        if (!pts || !colors || count <= 0) return nullptr;
        MindSkShader* h = mind_skia_shader_linear_create_ex(
            pts[0].fX, pts[0].fY, pts[1].fX, pts[1].fY,
            colors, pos, static_cast<std::size_t>(count),
            static_cast<std::uint32_t>(mode),
            localMatrix ? localMatrix->data9() : nullptr);
        return h ? sk_make_sp<SkShader>(h) : nullptr;
    }

    static sk_sp<SkShader> MakeRadial(
        const SkPoint& center,
        SkScalar radius,
        const SkColor colors[],
        const SkScalar pos[],
        int count,
        SkTileMode mode,
        std::uint32_t = 0,
        const SkMatrix* localMatrix = nullptr) {
        if (!colors || count <= 0) return nullptr;
        MindSkShader* h = mind_skia_shader_radial_create_ex(
            center.fX, center.fY, radius,
            colors, pos, static_cast<std::size_t>(count),
            static_cast<std::uint32_t>(mode),
            localMatrix ? localMatrix->data9() : nullptr);
        return h ? sk_make_sp<SkShader>(h) : nullptr;
    }
};

class SkMaskFilter : public SkRefCnt {
public:
    explicit SkMaskFilter(SkScalar sigma) : fSigma(sigma) {}
    static sk_sp<SkMaskFilter> MakeBlur(SkBlurStyle, SkScalar sigma, bool = true) {
        return sk_make_sp<SkMaskFilter>(sigma);
    }
    SkScalar sigma() const { return fSigma; }

private:
    SkScalar fSigma = 0.0f;
};

class SkColorMatrix {
public:
    SkColorMatrix() { setIdentity(); }
    void setIdentity() {
        std::memset(fMat, 0, sizeof(fMat));
        fMat[0] = fMat[6] = fMat[12] = fMat[18] = 1.0f;
    }
    void setSaturation(SkScalar sat) {
        setIdentity();
        const float R = 0.213f * (1.0f - sat);
        const float G = 0.715f * (1.0f - sat);
        const float B = 0.072f * (1.0f - sat);
        fMat[0] = R + sat; fMat[1] = G;       fMat[2] = B;
        fMat[5] = R;       fMat[6] = G + sat; fMat[7] = B;
        fMat[10] = R;      fMat[11] = G;      fMat[12] = B + sat;
    }
    const float* data() const { return fMat; }

private:
    float fMat[20]{};
};

class SkColorFilter : public SkRefCnt {};

class SkColorFilters {
public:
    enum class Clamp : bool { kNo = false, kYes = true };
    static sk_sp<SkColorFilter> Compose(sk_sp<SkColorFilter> outer, sk_sp<SkColorFilter>) { return outer; }
    static sk_sp<SkColorFilter> Blend(SkColor, SkBlendMode) { return sk_make_sp<SkColorFilter>(); }
    static sk_sp<SkColorFilter> Matrix(const SkColorMatrix&, Clamp = Clamp::kYes) { return sk_make_sp<SkColorFilter>(); }
    static sk_sp<SkColorFilter> Matrix(const float[20], Clamp = Clamp::kYes) { return sk_make_sp<SkColorFilter>(); }
    static sk_sp<SkColorFilter> TableARGB(const std::uint8_t*, const std::uint8_t*, const std::uint8_t*, const std::uint8_t*) {
        return sk_make_sp<SkColorFilter>();
    }
    static sk_sp<SkColorFilter> LinearToSRGBGamma() { return sk_make_sp<SkColorFilter>(); }
    static sk_sp<SkColorFilter> SRGBToLinearGamma() { return sk_make_sp<SkColorFilter>(); }
};

class SkLumaColorFilter {
public:
    static sk_sp<SkColorFilter> Make() { return sk_make_sp<SkColorFilter>(); }
};

class SkImage;

class SkImageFilter : public SkRefCnt {
public:
    explicit SkImageFilter(SkScalar sigma = 0.0f) : fSigma(sigma) {}
    SkScalar sigma() const { return fSigma; }
    SkIRect filterBounds(const SkIRect& src, const SkMatrix&, int = 0, const SkIRect* = nullptr) const {
        return src;
    }

private:
    SkScalar fSigma = 0.0f;
};

class SkPicture;

class SkImageFilters {
public:
    struct CropRect {
        CropRect() = default;
        CropRect(const SkRect&) {}
        CropRect(const SkIRect&) {}
    };

    static sk_sp<SkImageFilter> Empty() { return nullptr; }
    static sk_sp<SkImageFilter> Picture(sk_sp<SkPicture>, const SkRect&) { return sk_make_sp<SkImageFilter>(); }
    static sk_sp<SkImageFilter> Picture(sk_sp<SkPicture>) { return sk_make_sp<SkImageFilter>(); }
    static sk_sp<SkImageFilter> Blur(SkScalar sigmaX, SkScalar sigmaY, sk_sp<SkImageFilter> = nullptr, const CropRect& = {}) {
        return sk_make_sp<SkImageFilter>(0.5f * (sigmaX + sigmaY));
    }
    static sk_sp<SkImageFilter> Blur(SkScalar sigmaX, SkScalar sigmaY, SkTileMode, sk_sp<SkImageFilter> = nullptr, const CropRect& = {}) {
        return sk_make_sp<SkImageFilter>(0.5f * (sigmaX + sigmaY));
    }
    static sk_sp<SkImageFilter> Arithmetic(SkScalar, SkScalar, SkScalar, SkScalar, bool, sk_sp<SkImageFilter>, sk_sp<SkImageFilter>, const CropRect& = {}) {
        return sk_make_sp<SkImageFilter>();
    }
    static sk_sp<SkImageFilter> Blend(SkBlendMode, sk_sp<SkImageFilter>, sk_sp<SkImageFilter> = nullptr, const CropRect& = {}) {
        return sk_make_sp<SkImageFilter>();
    }
    static sk_sp<SkImageFilter> Blend(sk_sp<SkBlender>, sk_sp<SkImageFilter>, sk_sp<SkImageFilter> = nullptr, const CropRect& = {}) {
        return sk_make_sp<SkImageFilter>();
    }
    static sk_sp<SkImageFilter> ColorFilter(sk_sp<SkColorFilter>, sk_sp<SkImageFilter> = nullptr, const CropRect& = {}) {
        return sk_make_sp<SkImageFilter>();
    }
    static sk_sp<SkImageFilter> Compose(sk_sp<SkImageFilter> outer, sk_sp<SkImageFilter>) {
        return outer ? outer : sk_make_sp<SkImageFilter>();
    }
    static sk_sp<SkImageFilter> Crop(const SkRect&, SkTileMode, sk_sp<SkImageFilter> input = nullptr) {
        return input ? input : sk_make_sp<SkImageFilter>();
    }
    static sk_sp<SkImageFilter> Crop(const SkRect&, sk_sp<SkImageFilter> input = nullptr) {
        return input ? input : sk_make_sp<SkImageFilter>();
    }
    static sk_sp<SkImageFilter> DisplacementMap(SkColorChannel, SkColorChannel, SkScalar, sk_sp<SkImageFilter>, sk_sp<SkImageFilter> = nullptr, const CropRect& = {}) {
        return sk_make_sp<SkImageFilter>();
    }
    static sk_sp<SkImageFilter> DropShadow(SkScalar, SkScalar, SkScalar sx, SkScalar sy, SkColor, sk_sp<SkImageFilter> = nullptr, const CropRect& = {}) {
        return sk_make_sp<SkImageFilter>(0.5f * (sx + sy));
    }
    static sk_sp<SkImageFilter> DropShadow(SkScalar, SkScalar, SkScalar sx, SkScalar sy, SkColor4f, sk_sp<SkColorSpace>, sk_sp<SkImageFilter> = nullptr, const CropRect& = {}) {
        return sk_make_sp<SkImageFilter>(0.5f * (sx + sy));
    }
    static sk_sp<SkImageFilter> DropShadowOnly(SkScalar, SkScalar, SkScalar sx, SkScalar sy, SkColor, sk_sp<SkImageFilter> = nullptr, const CropRect& = {}) {
        return sk_make_sp<SkImageFilter>(0.5f * (sx + sy));
    }
    static sk_sp<SkImageFilter> DropShadowOnly(SkScalar, SkScalar, SkScalar sx, SkScalar sy, SkColor4f, sk_sp<SkColorSpace>, sk_sp<SkImageFilter> = nullptr, const CropRect& = {}) {
        return sk_make_sp<SkImageFilter>(0.5f * (sx + sy));
    }
    static sk_sp<SkImageFilter> Image(sk_sp<SkImage>, const SkRect&, const SkRect&, const SkSamplingOptions&) {
        return sk_make_sp<SkImageFilter>();
    }
    static sk_sp<SkImageFilter> Image(sk_sp<SkImage>, const SkSamplingOptions& = {}) {
        return sk_make_sp<SkImageFilter>();
    }
    static sk_sp<SkImageFilter> Merge(sk_sp<SkImageFilter>* const, int, const CropRect& = {}) {
        return sk_make_sp<SkImageFilter>();
    }
    static sk_sp<SkImageFilter> Offset(SkScalar, SkScalar, sk_sp<SkImageFilter> = nullptr, const CropRect& = {}) {
        return sk_make_sp<SkImageFilter>();
    }
    static sk_sp<SkImageFilter> Dilate(SkScalar, SkScalar, sk_sp<SkImageFilter> = nullptr, const CropRect& = {}) {
        return sk_make_sp<SkImageFilter>();
    }
    static sk_sp<SkImageFilter> Erode(SkScalar, SkScalar, sk_sp<SkImageFilter> = nullptr, const CropRect& = {}) {
        return sk_make_sp<SkImageFilter>();
    }
    static sk_sp<SkImageFilter> Shader(sk_sp<SkShader>, const CropRect& = {}) {
        return sk_make_sp<SkImageFilter>();
    }
};

class SkData : public SkRefCnt {
public:
    using ReleaseProc = void (*)(const void* ptr, void* context);

    static sk_sp<SkData> MakeEmpty() {
        return sk_sp<SkData>(new SkData(nullptr, 0, nullptr, nullptr, false));
    }
    static sk_sp<SkData> MakeWithCopy(const void* data, std::size_t length) {
        auto* buf = static_cast<std::uint8_t*>(malloc(length > 0 ? length : 1));
        if (buf && data && length > 0) {
            std::memcpy(buf, data, length);
        }
        return sk_sp<SkData>(new SkData(buf, length, nullptr, nullptr, true));
    }
    static sk_sp<SkData> MakeWithoutCopy(const void* data, std::size_t length) {
        return sk_sp<SkData>(new SkData(static_cast<const std::uint8_t*>(data), length, nullptr, nullptr, false));
    }
    static sk_sp<SkData> MakeWithProc(const void* ptr, std::size_t length, ReleaseProc proc, void* ctx) {
        return sk_sp<SkData>(new SkData(static_cast<const std::uint8_t*>(ptr), length, proc, ctx, false));
    }

    ~SkData() override {
        if (fReleaseProc) {
            fReleaseProc(fBytes, fReleaseCtx);
        } else if (fOwned && fBytes) {
            free(const_cast<std::uint8_t*>(fBytes));
        }
    }
    const void* data() const { return fBytes; }
    const std::uint8_t* bytes() const { return fBytes; }
    std::size_t size() const { return fSize; }

private:
    SkData(const std::uint8_t* b, std::size_t n, ReleaseProc proc, void* ctx, bool owned)
        : fBytes(b), fSize(n), fReleaseProc(proc), fReleaseCtx(ctx), fOwned(owned) {}
    const std::uint8_t* fBytes = nullptr;
    std::size_t fSize = 0;
    ReleaseProc fReleaseProc = nullptr;
    void* fReleaseCtx = nullptr;
    bool fOwned = false;
};

class SkRuntimeEffect : public SkRefCnt {
public:
    struct Result {
        sk_sp<SkRuntimeEffect> effect;
        SkString errorText;
    };
    static Result MakeForBlender(SkString) {
        return {sk_make_sp<SkRuntimeEffect>(), {}};
    }
    static Result MakeForShader(SkString) {
        return {sk_make_sp<SkRuntimeEffect>(), {}};
    }
    static Result MakeForColorFilter(SkString) {
        return {sk_make_sp<SkRuntimeEffect>(), {}};
    }
    sk_sp<SkBlender> makeBlender(sk_sp<const SkData>) const {
        return SkBlender::Mode(SkBlendMode::kPlus);
    }
    sk_sp<SkShader> makeShader(sk_sp<const SkData>, const SkMatrix* = nullptr) const {
        return SkShaders::Color(SK_ColorTRANSPARENT);
    }
    sk_sp<SkColorFilter> makeColorFilter(sk_sp<const SkData>) const {
        return sk_make_sp<SkColorFilter>();
    }
};

class SkPathEffect : public SkRefCnt {};

class SkDashPathEffect {
public:
    static sk_sp<SkPathEffect> Make(const SkScalar[], int, SkScalar) { return sk_make_sp<SkPathEffect>(); }
    static sk_sp<SkPathEffect> Make(SkSpan<const SkScalar>, SkScalar) { return sk_make_sp<SkPathEffect>(); }
};

class SkPaint {
public:
    enum Style : std::uint8_t {
        kFill_Style = 0,
        kStroke_Style = 1,
        kStrokeAndFill_Style = 2,
    };
    enum Cap : std::uint8_t {
        kButt_Cap = 0,
        kRound_Cap = 1,
        kSquare_Cap = 2,
    };
    enum Join : std::uint8_t {
        kMiter_Join = 0,
        kRound_Join = 1,
        kBevel_Join = 2,
    };

    SkPaint() = default;
    explicit SkPaint(const SkColor4f& c, SkColorSpace* cs = nullptr) { setColor4f(c, cs); }

    void reset() { *this = SkPaint(); }

    void setColor(SkColor c) {
        fColor = c;
        fAlpha = static_cast<std::uint8_t>(SkColorGetA(c));
    }
    void setColor(const SkColor4f& c, SkColorSpace* cs = nullptr) { setColor4f(c, cs); }
    void setColor4f(const SkColor4f& c, SkColorSpace* = nullptr) { setColor(c.toSkColor()); }
    SkColor getColor() const { return fColor; }
    SkColor4f getColor4f() const { return SkColor4f::FromColor(SkColorSetA(fColor, fAlpha)); }

    void setAlphaf(float a) {
        float c = a < 0.0f ? 0.0f : (a > 1.0f ? 1.0f : a);
        fAlpha = static_cast<std::uint8_t>(c * 255.0f + 0.5f);
    }
    float getAlphaf() const { return static_cast<float>(fAlpha) / 255.0f; }
    void setAlpha(std::uint8_t a) { fAlpha = a; }
    std::uint8_t getAlpha() const { return fAlpha; }

    void setAntiAlias(bool aa) { fAntiAlias = aa; }
    bool isAntiAlias() const { return fAntiAlias; }
    void setDither(bool d) { fDither = d; }
    bool isDither() const { return fDither; }

    void setStyle(Style s) { fStyle = s; }
    Style getStyle() const { return fStyle; }

    void setStroke(bool isStroke) { fStyle = isStroke ? kStroke_Style : kFill_Style; }
    void setStrokeWidth(SkScalar w) { fStrokeWidth = w; }
    SkScalar getStrokeWidth() const { return fStrokeWidth; }

    void setStrokeMiter(SkScalar m) { fStrokeMiter = m; }
    SkScalar getStrokeMiter() const { return fStrokeMiter; }
    void setStrokeCap(Cap c) { fCap = c; }
    Cap getStrokeCap() const { return fCap; }
    void setStrokeJoin(Join j) { fJoin = j; }
    Join getStrokeJoin() const { return fJoin; }

    void setBlendMode(SkBlendMode mode) {
        fBlendMode = mode;
        fBlender = SkBlender::Mode(mode);
    }
    SkBlendMode getBlendMode_or(SkBlendMode fallback) const {
        (void)fallback;
        return fBlender ? fBlender->mode() : fBlendMode;
    }
    void setBlender(sk_sp<SkBlender> b) {
        if (b) fBlendMode = b->mode();
        else fBlendMode = SkBlendMode::kSrcOver;
        fBlender = std::move(b);
    }
    SkBlender* getBlender() const { return fBlender.get(); }
    sk_sp<SkBlender> refBlender() const { return fBlender; }

    void setShader(sk_sp<SkShader> s) { fShader = std::move(s); }
    SkShader* getShader() const { return fShader.get(); }
    sk_sp<SkShader> refShader() const { return fShader; }

    void setMaskFilter(sk_sp<SkMaskFilter> mf) { fMaskFilter = std::move(mf); }
    SkMaskFilter* getMaskFilter() const { return fMaskFilter.get(); }
    sk_sp<SkMaskFilter> refMaskFilter() const { return fMaskFilter; }

    void setImageFilter(sk_sp<SkImageFilter> imf) { fImageFilter = std::move(imf); }
    SkImageFilter* getImageFilter() const { return fImageFilter.get(); }
    sk_sp<SkImageFilter> refImageFilter() const { return fImageFilter; }

    void setColorFilter(sk_sp<SkColorFilter> cf) { fColorFilter = std::move(cf); }
    SkColorFilter* getColorFilter() const { return fColorFilter.get(); }
    sk_sp<SkColorFilter> refColorFilter() const { return fColorFilter; }

    void setPathEffect(sk_sp<SkPathEffect> pe) { fPathEffect = std::move(pe); }
    SkPathEffect* getPathEffect() const { return fPathEffect.get(); }
    sk_sp<SkPathEffect> refPathEffect() const { return fPathEffect; }

    MindSkPaintDesc toDesc() const {
        float sigma = 0.0f;
        if (fMaskFilter && fMaskFilter->sigma() > sigma) sigma = fMaskFilter->sigma();
        if (fImageFilter && fImageFilter->sigma() > sigma) sigma = fImageFilter->sigma();
        MindSkPaintDesc d{};
        d.argb = fColor;
        d.alpha = fAlpha;
        d.anti_alias = fAntiAlias ? 1u : 0u;
        d.style = static_cast<std::uint8_t>(fStyle);
        d.blend_mode = static_cast<std::uint8_t>(fBlendMode);
        d.cap = static_cast<std::uint8_t>(fCap);
        d.join = static_cast<std::uint8_t>(fJoin);
        d.stroke_width = fStrokeWidth;
        d.stroke_miter = fStrokeMiter;
        d.blur_sigma = sigma;
        d.shader = fShader ? fShader->raw() : nullptr;
        return d;
    }

private:
    SkColor fColor = SK_ColorBLACK;
    std::uint8_t fAlpha = 255;
    bool fAntiAlias = true;
    bool fDither = false;
    Style fStyle = kFill_Style;
    Cap fCap = kButt_Cap;
    Join fJoin = kMiter_Join;
    SkBlendMode fBlendMode = SkBlendMode::kSrcOver;
    SkScalar fStrokeWidth = 1.0f;
    SkScalar fStrokeMiter = 4.0f;
    sk_sp<SkShader> fShader;
    sk_sp<SkBlender> fBlender;
    sk_sp<SkMaskFilter> fMaskFilter;
    sk_sp<SkImageFilter> fImageFilter;
    sk_sp<SkColorFilter> fColorFilter;
    sk_sp<SkPathEffect> fPathEffect;
};

class SkPath {
public:
    struct IterRec {
        SkSpan<const SkPoint> fPoints;
        SkScalar fConicWeight = 1.0f;
        SkPathVerb fVerb = SkPathVerb::kMove;
        SkScalar conicWeight() const { return fConicWeight; }
    };

    class Iter {
    public:
        Iter() = default;
        Iter(const std::vector<SkPathVerb>& verbs, const std::vector<SkPoint>& pts, const std::vector<SkScalar>& weights)
            : fVerbs(&verbs), fPoints(&pts), fWeights(&weights) {}

        std::optional<IterRec> next() {
            if (!fVerbs || fVerbIdx >= fVerbs->size()) return std::nullopt;
            SkPathVerb v = (*fVerbs)[fVerbIdx++];
            IterRec rec{};
            rec.fVerb = v;
            const SkPoint* base = fPoints->data();
            switch (v) {
            case SkPathVerb::kMove:
                if (fPtIdx < fPoints->size()) {
                    fLastMove = (*fPoints)[fPtIdx];
                    fCurPt = fLastMove;
                    fScratch[0] = fLastMove;
                    rec.fPoints = {fScratch, 1};
                    fPtIdx += 1;
                }
                break;
            case SkPathVerb::kLine:
                if (fPtIdx < fPoints->size()) {
                    fScratch[0] = fCurPt;
                    fScratch[1] = (*fPoints)[fPtIdx];
                    fCurPt = fScratch[1];
                    rec.fPoints = {fScratch, 2};
                    fPtIdx += 1;
                }
                break;
            case SkPathVerb::kQuad:
                if (fPtIdx + 1 < fPoints->size()) {
                    fScratch[0] = fCurPt;
                    fScratch[1] = base[fPtIdx];
                    fScratch[2] = base[fPtIdx + 1];
                    fCurPt = fScratch[2];
                    rec.fPoints = {fScratch, 3};
                    fPtIdx += 2;
                }
                break;
            case SkPathVerb::kConic:
                if (fPtIdx + 1 < fPoints->size()) {
                    fScratch[0] = fCurPt;
                    fScratch[1] = base[fPtIdx];
                    fScratch[2] = base[fPtIdx + 1];
                    fCurPt = fScratch[2];
                    rec.fPoints = {fScratch, 3};
                    rec.fConicWeight = (fWeightIdx < fWeights->size()) ? (*fWeights)[fWeightIdx++] : 1.0f;
                    fPtIdx += 2;
                }
                break;
            case SkPathVerb::kCubic:
                if (fPtIdx + 2 < fPoints->size()) {
                    fScratch[0] = fCurPt;
                    fScratch[1] = base[fPtIdx];
                    fScratch[2] = base[fPtIdx + 1];
                    fScratch[3] = base[fPtIdx + 2];
                    fCurPt = fScratch[3];
                    rec.fPoints = {fScratch, 4};
                    fPtIdx += 3;
                }
                break;
            case SkPathVerb::kClose:
                fCurPt = fLastMove;
                rec.fPoints = {};
                break;
            }
            return rec;
        }

    private:
        const std::vector<SkPathVerb>* fVerbs = nullptr;
        const std::vector<SkPoint>* fPoints = nullptr;
        const std::vector<SkScalar>* fWeights = nullptr;
        std::size_t fVerbIdx = 0;
        std::size_t fPtIdx = 0;
        std::size_t fWeightIdx = 0;
        SkPoint fCurPt{};
        SkPoint fLastMove{};
        SkPoint fScratch[4]{};
    };

    SkPath() : fHandle(mind_skia_path_create(0)) {}
    explicit SkPath(SkPathFillType ft)
        : fHandle(mind_skia_path_create(isEvenOddFill(ft) ? 1u : 0u)), fFillType(ft) {}

    SkPath(const SkPath& other)
        : fHandle(mind_skia_path_clone(other.fHandle)),
          fFillType(other.fFillType),
          fVerbs(other.fVerbs),
          fPoints(other.fPoints),
          fConicWeights(other.fConicWeights) {}

    SkPath(SkPath&& other) noexcept
        : fHandle(other.fHandle),
          fFillType(other.fFillType),
          fVerbs(std::move(other.fVerbs)),
          fPoints(std::move(other.fPoints)),
          fConicWeights(std::move(other.fConicWeights)) {
        other.fHandle = nullptr;
    }

    ~SkPath() {
        if (fHandle) {
            mind_skia_path_destroy(fHandle);
        }
    }

    SkPath& operator=(const SkPath& other) {
        if (this != &other) {
            if (fHandle) mind_skia_path_destroy(fHandle);
            fHandle = mind_skia_path_clone(other.fHandle);
            fFillType = other.fFillType;
            fVerbs = other.fVerbs;
            fPoints = other.fPoints;
            fConicWeights = other.fConicWeights;
        }
        return *this;
    }

    SkPath& operator=(SkPath&& other) noexcept {
        if (this != &other) {
            if (fHandle) mind_skia_path_destroy(fHandle);
            fHandle = other.fHandle;
            fFillType = other.fFillType;
            fVerbs = std::move(other.fVerbs);
            fPoints = std::move(other.fPoints);
            fConicWeights = std::move(other.fConicWeights);
            other.fHandle = nullptr;
        }
        return *this;
    }

    static SkPath Raw(
        SkSpan<const SkPoint> pts,
        SkSpan<const SkPathVerb> verbs,
        SkSpan<const SkScalar> conicWeights,
        SkPathFillType ft,
        bool = false) {
        SkPath p(ft);
        std::size_t pi = 0;
        std::size_t wi = 0;
        for (SkPathVerb v : verbs) {
            switch (v) {
            case SkPathVerb::kMove:
                if (pi < pts.size()) { p.moveTo(pts[pi]); pi += 1; }
                break;
            case SkPathVerb::kLine:
                if (pi < pts.size()) { p.lineTo(pts[pi]); pi += 1; }
                break;
            case SkPathVerb::kQuad:
                if (pi + 1 < pts.size()) { p.quadTo(pts[pi], pts[pi + 1]); pi += 2; }
                break;
            case SkPathVerb::kConic:
                if (pi + 1 < pts.size()) {
                    SkScalar w = (wi < conicWeights.size()) ? conicWeights[wi++] : 1.0f;
                    p.conicTo(pts[pi], pts[pi + 1], w);
                    pi += 2;
                }
                break;
            case SkPathVerb::kCubic:
                if (pi + 2 < pts.size()) { p.cubicTo(pts[pi], pts[pi + 1], pts[pi + 2]); pi += 3; }
                break;
            case SkPathVerb::kClose:
                p.close();
                break;
            }
        }
        return p;
    }

    static SkPath Rect(const SkRect& r, SkPathFillType ft = SkPathFillType::kWinding, SkPathDirection dir = SkPathDirection::kCW) {
        SkPath p(ft);
        p.addRect(r, dir);
        return p;
    }
    static SkPath Oval(const SkRect& r, SkPathDirection dir = SkPathDirection::kCW) {
        SkPath p;
        p.addOval(r, dir);
        return p;
    }
    static SkPath Circle(SkScalar cx, SkScalar cy, SkScalar radius, SkPathDirection dir = SkPathDirection::kCW) {
        SkPath p;
        p.addCircle(cx, cy, radius, dir);
        return p;
    }
    static SkPath RRect(const SkRRect& rr, SkPathDirection dir = SkPathDirection::kCW) {
        SkPath p;
        p.addRRect(rr, dir);
        return p;
    }
    static SkPath Polygon(SkSpan<const SkPoint> pts, bool isClosed, SkPathFillType ft = SkPathFillType::kWinding, bool = false) {
        SkPath p(ft);
        if (!pts.empty()) {
            p.moveTo(pts[0]);
            for (std::size_t i = 1; i < pts.size(); ++i) p.lineTo(pts[i]);
            if (isClosed) p.close();
        }
        return p;
    }

    void setFillType(SkPathFillType ft) {
        fFillType = ft;
        mind_skia_path_set_fill_type(fHandle, isEvenOddFill(ft) ? 1u : 0u);
    }
    SkPathFillType getFillType() const { return fFillType; }
    bool isInverseFillType() const {
        return fFillType == SkPathFillType::kInverseWinding || fFillType == SkPathFillType::kInverseEvenOdd;
    }
    void toggleInverseFillType() {
        switch (fFillType) {
        case SkPathFillType::kWinding: setFillType(SkPathFillType::kInverseWinding); break;
        case SkPathFillType::kEvenOdd: setFillType(SkPathFillType::kInverseEvenOdd); break;
        case SkPathFillType::kInverseWinding: setFillType(SkPathFillType::kWinding); break;
        case SkPathFillType::kInverseEvenOdd: setFillType(SkPathFillType::kEvenOdd); break;
        }
    }

    void reset() {
        mind_skia_path_reset(fHandle);
        fVerbs.clear();
        fPoints.clear();
        fConicWeights.clear();
    }
    bool isEmpty() const { return mind_skia_path_is_empty(fHandle) != 0; }
    SkRect getBounds() const {
        float ltrb[4] = {0, 0, 0, 0};
        mind_skia_path_bounds(fHandle, ltrb);
        return SkRect::MakeLTRB(ltrb[0], ltrb[1], ltrb[2], ltrb[3]);
    }
    SkRect computeTightBounds() const { return getBounds(); }
    Iter iter() const { return Iter(fVerbs, fPoints, fConicWeights); }

    SkPath makeTransform(const SkMatrix& m) const {
        std::vector<SkPoint> txPts;
        txPts.reserve(fPoints.size());
        for (const auto& pt : fPoints) txPts.push_back(m.mapPoint(pt));
        return Raw(
            {txPts.data(), txPts.size()},
            {fVerbs.data(), fVerbs.size()},
            {fConicWeights.data(), fConicWeights.size()},
            fFillType);
    }
    SkPath makeOffset(SkScalar dx, SkScalar dy) const {
        return makeTransform(SkMatrix::Translate(dx, dy));
    }

    SkPath& moveTo(SkScalar x, SkScalar y) {
        mind_skia_path_move_to(fHandle, x, y);
        fVerbs.push_back(SkPathVerb::kMove);
        fPoints.push_back({x, y});
        return *this;
    }
    SkPath& moveTo(const SkPoint& p) { return moveTo(p.fX, p.fY); }

    SkPath& lineTo(SkScalar x, SkScalar y) {
        mind_skia_path_line_to(fHandle, x, y);
        fVerbs.push_back(SkPathVerb::kLine);
        fPoints.push_back({x, y});
        return *this;
    }
    SkPath& lineTo(const SkPoint& p) { return lineTo(p.fX, p.fY); }

    SkPath& quadTo(SkScalar cx, SkScalar cy, SkScalar x, SkScalar y) {
        mind_skia_path_quad_to(fHandle, cx, cy, x, y);
        fVerbs.push_back(SkPathVerb::kQuad);
        fPoints.push_back({cx, cy});
        fPoints.push_back({x, y});
        return *this;
    }
    SkPath& quadTo(const SkPoint& c, const SkPoint& p) { return quadTo(c.fX, c.fY, p.fX, p.fY); }

    SkPath& conicTo(SkScalar cx, SkScalar cy, SkScalar x, SkScalar y, SkScalar w) {
        mind_skia_path_conic_to(fHandle, cx, cy, x, y, w);
        fVerbs.push_back(SkPathVerb::kConic);
        fPoints.push_back({cx, cy});
        fPoints.push_back({x, y});
        fConicWeights.push_back(w);
        return *this;
    }
    SkPath& conicTo(const SkPoint& c, const SkPoint& p, SkScalar w) { return conicTo(c.fX, c.fY, p.fX, p.fY, w); }

    SkPath& cubicTo(SkScalar c1x, SkScalar c1y, SkScalar c2x, SkScalar c2y, SkScalar x, SkScalar y) {
        mind_skia_path_cubic_to(fHandle, c1x, c1y, c2x, c2y, x, y);
        fVerbs.push_back(SkPathVerb::kCubic);
        fPoints.push_back({c1x, c1y});
        fPoints.push_back({c2x, c2y});
        fPoints.push_back({x, y});
        return *this;
    }
    SkPath& cubicTo(const SkPoint& c1, const SkPoint& c2, const SkPoint& p) {
        return cubicTo(c1.fX, c1.fY, c2.fX, c2.fY, p.fX, p.fY);
    }

    SkPath& close() {
        mind_skia_path_close(fHandle);
        fVerbs.push_back(SkPathVerb::kClose);
        return *this;
    }
    SkPath& addRect(const SkRect& r, SkPathDirection = SkPathDirection::kCW) {
        if (!r.isEmpty()) {
            moveTo(r.fLeft, r.fTop);
            lineTo(r.fRight, r.fTop);
            lineTo(r.fRight, r.fBottom);
            lineTo(r.fLeft, r.fBottom);
            close();
        }
        return *this;
    }
    SkPath& addOval(const SkRect& r, SkPathDirection = SkPathDirection::kCW) {
        mind_skia_path_add_oval(fHandle, r.fLeft, r.fTop, r.fRight, r.fBottom);
        if (!r.isEmpty()) {
            const float k = 0.55228475f;
            float cx = 0.5f * (r.fLeft + r.fRight);
            float cy = 0.5f * (r.fTop + r.fBottom);
            float rx = 0.5f * (r.fRight - r.fLeft);
            float ry = 0.5f * (r.fBottom - r.fTop);
            fVerbs.push_back(SkPathVerb::kMove); fPoints.push_back({cx + rx, cy});
            fVerbs.push_back(SkPathVerb::kCubic);
            fPoints.push_back({cx + rx, cy + k * ry}); fPoints.push_back({cx + k * rx, cy + ry}); fPoints.push_back({cx, cy + ry});
            fVerbs.push_back(SkPathVerb::kCubic);
            fPoints.push_back({cx - k * rx, cy + ry}); fPoints.push_back({cx - rx, cy + k * ry}); fPoints.push_back({cx - rx, cy});
            fVerbs.push_back(SkPathVerb::kCubic);
            fPoints.push_back({cx - rx, cy - k * ry}); fPoints.push_back({cx - k * rx, cy - ry}); fPoints.push_back({cx, cy - ry});
            fVerbs.push_back(SkPathVerb::kCubic);
            fPoints.push_back({cx + k * rx, cy - ry}); fPoints.push_back({cx + rx, cy - k * ry}); fPoints.push_back({cx + rx, cy});
            fVerbs.push_back(SkPathVerb::kClose);
        }
        return *this;
    }
    SkPath& addCircle(SkScalar cx, SkScalar cy, SkScalar radius, SkPathDirection dir = SkPathDirection::kCW) {
        return addOval(SkRect::MakeLTRB(cx - radius, cy - radius, cx + radius, cy + radius), dir);
    }
    SkPath& addRRect(const SkRRect& rr, SkPathDirection = SkPathDirection::kCW) {
        const SkRect& r = rr.rect();
        float radii8[8];
        rr.toRadii8(radii8);
        mind_skia_path_add_rrect_radii(fHandle, r.fLeft, r.fTop, r.fRight, r.fBottom, radii8);
        if (!r.isEmpty()) {
            fVerbs.push_back(SkPathVerb::kMove);  fPoints.push_back({r.fLeft, r.fTop});
            fVerbs.push_back(SkPathVerb::kLine);  fPoints.push_back({r.fRight, r.fTop});
            fVerbs.push_back(SkPathVerb::kLine);  fPoints.push_back({r.fRight, r.fBottom});
            fVerbs.push_back(SkPathVerb::kLine);  fPoints.push_back({r.fLeft, r.fBottom});
            fVerbs.push_back(SkPathVerb::kClose);
        }
        return *this;
    }
    SkPath& addPath(const SkPath& other, const SkMatrix& m = SkMatrix::I()) {
        SkPath tx = m.isIdentity() ? other : other.makeTransform(m);
        auto it = tx.iter();
        while (auto rec = it.next()) {
            switch (rec->fVerb) {
            case SkPathVerb::kMove: moveTo(rec->fPoints[0]); break;
            case SkPathVerb::kLine: lineTo(rec->fPoints[1]); break;
            case SkPathVerb::kQuad: quadTo(rec->fPoints[1], rec->fPoints[2]); break;
            case SkPathVerb::kConic: conicTo(rec->fPoints[1], rec->fPoints[2], rec->conicWeight()); break;
            case SkPathVerb::kCubic: cubicTo(rec->fPoints[1], rec->fPoints[2], rec->fPoints[3]); break;
            case SkPathVerb::kClose: close(); break;
            }
        }
        return *this;
    }

    const MindSkPath* raw() const { return fHandle; }

private:
    static constexpr bool isEvenOddFill(SkPathFillType ft) {
        return ft == SkPathFillType::kEvenOdd || ft == SkPathFillType::kInverseEvenOdd;
    }

    MindSkPath* fHandle = nullptr;
    SkPathFillType fFillType = SkPathFillType::kWinding;
    std::vector<SkPathVerb> fVerbs;
    std::vector<SkPoint> fPoints;
    std::vector<SkScalar> fConicWeights;
};

class SkPathBuilder {
public:
    SkPathBuilder() = default;
    explicit SkPathBuilder(SkPathFillType ft) : fPath(ft) {}

    SkPathBuilder& setFillType(SkPathFillType ft) { fPath.setFillType(ft); return *this; }
    SkPathBuilder& setIsVolatile(bool) { return *this; }
    SkPathBuilder& reset() { fPath.reset(); return *this; }
    SkPathBuilder& moveTo(SkScalar x, SkScalar y) { fPath.moveTo(x, y); return *this; }
    SkPathBuilder& moveTo(SkPoint p) { fPath.moveTo(p); return *this; }
    SkPathBuilder& lineTo(SkScalar x, SkScalar y) { fPath.lineTo(x, y); return *this; }
    SkPathBuilder& lineTo(SkPoint p) { fPath.lineTo(p); return *this; }
    SkPathBuilder& quadTo(SkScalar cx, SkScalar cy, SkScalar x, SkScalar y) { fPath.quadTo(cx, cy, x, y); return *this; }
    SkPathBuilder& quadTo(SkPoint c, SkPoint p) { fPath.quadTo(c, p); return *this; }
    SkPathBuilder& conicTo(SkScalar cx, SkScalar cy, SkScalar x, SkScalar y, SkScalar w) { fPath.conicTo(cx, cy, x, y, w); return *this; }
    SkPathBuilder& conicTo(SkPoint c, SkPoint p, SkScalar w) { fPath.conicTo(c, p, w); return *this; }
    SkPathBuilder& cubicTo(SkScalar c1x, SkScalar c1y, SkScalar c2x, SkScalar c2y, SkScalar x, SkScalar y) {
        fPath.cubicTo(c1x, c1y, c2x, c2y, x, y);
        return *this;
    }
    SkPathBuilder& cubicTo(SkPoint c1, SkPoint c2, SkPoint p) { fPath.cubicTo(c1, c2, p); return *this; }
    SkPathBuilder& close() { fPath.close(); return *this; }
    SkPathBuilder& addRect(const SkRect& r, SkPathDirection dir = SkPathDirection::kCW) { fPath.addRect(r, dir); return *this; }
    SkPathBuilder& addOval(const SkRect& r, SkPathDirection dir = SkPathDirection::kCW) { fPath.addOval(r, dir); return *this; }
    SkPathBuilder& addRRect(const SkRRect& rr, SkPathDirection dir = SkPathDirection::kCW) { fPath.addRRect(rr, dir); return *this; }
    SkPathBuilder& addPath(const SkPath& other) { fPath.addPath(other); return *this; }

    SkPath detach() {
        SkPath out = std::move(fPath);
        fPath = SkPath();
        return out;
    }
    SkPath snapshot() const { return fPath; }

private:
    SkPath fPath;
};

namespace skpathutils {
inline bool FillPathWithPaint(const SkPath& src, const SkPaint&, SkPathBuilder* dst, const SkRect* = nullptr, const SkMatrix& = SkMatrix::I()) {
    if (!dst) return false;
    dst->addPath(src);
    return true;
}
inline SkPath FillPathWithPaint(const SkPath& src, const SkPaint& paint) {
    SkPath out = src;
    if (paint.getStyle() == SkPaint::kStroke_Style && paint.getStrokeWidth() > 0.0f) {
        SkScalar d = 0.5f * paint.getStrokeWidth();
        return SkPath::Rect(src.getBounds().makeOutset(d, d));
    }
    return out;
}
} // namespace skpathutils

inline std::optional<SkPath> Op(const SkPath& one, const SkPath& two, SkPathOp op) {
    if (op == kDifference_SkPathOp) {
        SkPath p(SkPathFillType::kEvenOdd);
        p.addPath(one);
        p.addPath(two);
        return p;
    }
    SkPath p(SkPathFillType::kWinding);
    p.addPath(one);
    if (op == kUnion_SkPathOp || op == kXOR_SkPathOp) {
        if (op == kXOR_SkPathOp) p.setFillType(SkPathFillType::kEvenOdd);
        p.addPath(two);
    }
    return p;
}

inline bool Op(const SkPath& one, const SkPath& two, SkPathOp op, SkPath* result) {
    if (!result) return false;
    auto r = Op(one, two, op);
    if (!r.has_value()) return false;
    *result = std::move(*r);
    return true;
}

class SkStream {
public:
    virtual ~SkStream() = default;
    virtual std::size_t read(void* buffer, std::size_t size) = 0;
    virtual bool isAtEnd() const = 0;
};

class SkStreamAsset : public SkStream {
public:
    virtual std::size_t getLength() const = 0;
    virtual const void* getMemoryBase() { return nullptr; }
};

class SkMemoryStream : public SkStreamAsset {
public:
    SkMemoryStream() = default;
    explicit SkMemoryStream(sk_sp<SkData> data) : fData(std::move(data)) {}
    SkMemoryStream(const void* data, std::size_t length, bool copyData = false)
        : fData(copyData ? SkData::MakeWithCopy(data, length) : SkData::MakeWithoutCopy(data, length)) {}

    std::size_t read(void* buffer, std::size_t size) override {
        if (!fData) return 0;
        std::size_t avail = fData->size() - fOffset;
        std::size_t n = size < avail ? size : avail;
        if (buffer && n > 0) std::memcpy(buffer, fData->bytes() + fOffset, n);
        fOffset += n;
        return n;
    }
    bool isAtEnd() const override { return !fData || fOffset >= fData->size(); }
    std::size_t getLength() const override { return fData ? fData->size() : 0; }
    const void* getMemoryBase() override { return fData ? fData->data() : nullptr; }
    sk_sp<SkData> getData() const { return fData; }

private:
    sk_sp<SkData> fData;
    std::size_t fOffset = 0;
};

class SkPixmap {
public:
    SkPixmap() = default;
    SkPixmap(const SkImageInfo& info, const void* addr, std::size_t rowBytes)
        : fInfo(info), fPixels(addr), fRowBytes(rowBytes) {}

    const SkImageInfo& info() const { return fInfo; }
    const void* addr() const { return fPixels; }
    void* writable_addr() const { return const_cast<void*>(fPixels); }
    std::uint16_t* writable_addr16(int x, int y) const {
        auto* base = static_cast<std::uint8_t*>(const_cast<void*>(fPixels));
        return reinterpret_cast<std::uint16_t*>(base + static_cast<std::size_t>(y) * fRowBytes) + x;
    }
    std::size_t rowBytes() const { return fRowBytes; }
    std::size_t computeByteSize() const { return fInfo.computeByteSize(fRowBytes); }
    int width() const { return fInfo.width(); }
    int height() const { return fInfo.height(); }

    bool extractSubset(SkPixmap* subset, const SkIRect& area) const {
        if (!subset || !fPixels) return false;
        SkIRect bounds = SkIRect::MakeWH(width(), height());
        SkIRect r = area;
        if (!r.intersect(bounds)) return false;
        const auto* base = static_cast<const std::uint8_t*>(fPixels);
        const void* subAddr = base + static_cast<std::size_t>(r.fTop) * fRowBytes + static_cast<std::size_t>(r.fLeft) * fInfo.bytesPerPixel();
        *subset = SkPixmap(fInfo.makeWH(r.width(), r.height()), subAddr, fRowBytes);
        return true;
    }

    bool readPixels(const SkPixmap& dst, int srcX = 0, int srcY = 0) const {
        if (!fPixels || !dst.addr()) return false;
        int w = dst.width();
        int h = dst.height();
        if (w <= 0 || h <= 0) return false;
        for (int dy = 0; dy < h; ++dy) {
            int sy = srcY + dy;
            if (sy < 0 || sy >= height()) continue;
            const auto* srcRow = static_cast<const std::uint8_t*>(fPixels) + static_cast<std::size_t>(sy) * fRowBytes;
            auto* dstRow = static_cast<std::uint8_t*>(dst.writable_addr()) + static_cast<std::size_t>(dy) * dst.rowBytes();
            for (int dx = 0; dx < w; ++dx) {
                int sx = srcX + dx;
                if (sx < 0 || sx >= width()) continue;
                float r = 0, g = 0, b = 0, a = 1;
                if (fInfo.colorType() == kRGBA_F32_SkColorType) {
                    const float* sp = reinterpret_cast<const float*>(srcRow) + sx * 4;
                    r = sp[0]; g = sp[1]; b = sp[2]; a = sp[3];
                } else if (fInfo.colorType() == kBGRA_8888_SkColorType) {
                    const std::uint8_t* sp = srcRow + sx * 4;
                    b = sp[0] / 255.0f; g = sp[1] / 255.0f; r = sp[2] / 255.0f; a = sp[3] / 255.0f;
                } else {
                    const std::uint8_t* sp = srcRow + sx * 4;
                    r = sp[0] / 255.0f; g = sp[1] / 255.0f; b = sp[2] / 255.0f; a = sp[3] / 255.0f;
                }
                auto to_u8 = [](float v) -> std::uint8_t {
                    float c = v < 0.0f ? 0.0f : (v > 1.0f ? 1.0f : v);
                    return static_cast<std::uint8_t>(c * 255.0f + 0.5f);
                };
                if (dst.info().alphaType() == kPremul_SkAlphaType && fInfo.alphaType() == kUnpremul_SkAlphaType) {
                    r *= a; g *= a; b *= a;
                }
                if (dst.info().colorType() == kRGBA_F32_SkColorType) {
                    float* dp = reinterpret_cast<float*>(dstRow) + dx * 4;
                    dp[0] = r; dp[1] = g; dp[2] = b; dp[3] = a;
                } else if (dst.info().colorType() == kBGRA_8888_SkColorType) {
                    std::uint8_t* dp = dstRow + dx * 4;
                    dp[0] = to_u8(b); dp[1] = to_u8(g); dp[2] = to_u8(r); dp[3] = to_u8(a);
                } else {
                    std::uint8_t* dp = dstRow + dx * 4;
                    dp[0] = to_u8(r); dp[1] = to_u8(g); dp[2] = to_u8(b); dp[3] = to_u8(a);
                }
            }
        }
        return true;
    }

private:
    SkImageInfo fInfo{};
    const void* fPixels = nullptr;
    std::size_t fRowBytes = 0;
};

class GrDirectContext;

class SkImage : public SkRefCnt {
public:
    explicit SkImage(MindSkImage* handle, const SkImageInfo& info = {})
        : fHandle(handle), fInfo(info) {
        if (fHandle && (fInfo.fWidth <= 0 || fInfo.fHeight <= 0)) {
            fInfo = SkImageInfo::MakeN32Premul(mind_skia_image_width(fHandle), mind_skia_image_height(fHandle));
        }
    }
    SkImage(MindSkImage* handle, const SkImageInfo& info, sk_sp<SkData> backing)
        : fHandle(handle), fInfo(info), fBacking(std::move(backing)) {}

    ~SkImage() override {
        if (fHandle) mind_skia_image_destroy(fHandle);
    }
    int width() const { return mind_skia_image_width(fHandle); }
    int height() const { return mind_skia_image_height(fHandle); }
    const SkImageInfo& imageInfo() const { return fInfo; }
    SkColorSpace* colorSpace() const { return fInfo.colorSpace(); }
    sk_sp<SkColorSpace> refColorSpace() const { return fInfo.refColorSpace(); }
    const MindSkImage* raw() const { return fHandle; }

    bool peekPixels(SkPixmap* pm) const {
        if (!pm || !fBacking) return false;
        *pm = SkPixmap(fInfo, fBacking->data(), fBackingRowBytes ? fBackingRowBytes : fInfo.minRowBytes());
        return true;
    }
    void setBackingRowBytes(std::size_t rb) { fBackingRowBytes = rb; }

    sk_sp<SkImage> reinterpretColorSpace(sk_sp<SkColorSpace> cs) const {
        int w = width();
        int h = height();
        if (w <= 0 || h <= 0) return nullptr;
        std::vector<std::uint8_t> rgba(static_cast<std::size_t>(w) * static_cast<std::size_t>(h) * 4u, 0);
        for (int y = 0; y < h; ++y) {
            for (int x = 0; x < w; ++x) {
                mind_skia_image_read_premul_rgba(fHandle, x, y, &rgba[(static_cast<std::size_t>(y) * w + x) * 4u]);
            }
        }
        MindSkImage* nh = mind_skia_image_create_from_pixels(
            w, h, static_cast<std::uint32_t>(kRGBA_8888_SkColorType), static_cast<std::uint32_t>(kPremul_SkAlphaType),
            rgba.data(), static_cast<std::size_t>(w) * 4u);
        return nh ? sk_make_sp<SkImage>(nh, fInfo.makeColorSpace(std::move(cs))) : nullptr;
    }

    bool readPixels(GrDirectContext*, const SkImageInfo& dstInfo, void* dstPixels, std::size_t dstRowBytes, int srcX = 0, int srcY = 0) const {
        if (!dstPixels || !fHandle || dstInfo.width() <= 0 || dstInfo.height() <= 0) return false;
        for (int dy = 0; dy < dstInfo.height(); ++dy) {
            auto* row = static_cast<std::uint8_t*>(dstPixels) + static_cast<std::size_t>(dy) * dstRowBytes;
            for (int dx = 0; dx < dstInfo.width(); ++dx) {
                std::uint8_t px[4] = {0, 0, 0, 0};
                mind_skia_image_read_premul_rgba(fHandle, srcX + dx, srcY + dy, px);
                float a = px[3] / 255.0f;
                float r = px[0] / 255.0f;
                float g = px[1] / 255.0f;
                float b = px[2] / 255.0f;
                if (dstInfo.alphaType() == kUnpremul_SkAlphaType && a > 0.0f) {
                    r = (r / a) > 1.0f ? 1.0f : (r / a);
                    g = (g / a) > 1.0f ? 1.0f : (g / a);
                    b = (b / a) > 1.0f ? 1.0f : (b / a);
                }
                auto to_u8 = [](float v) -> std::uint8_t {
                    float c = v < 0.0f ? 0.0f : (v > 1.0f ? 1.0f : v);
                    return static_cast<std::uint8_t>(c * 255.0f + 0.5f);
                };
                if (dstInfo.colorType() == kRGBA_F32_SkColorType) {
                    float* fp = reinterpret_cast<float*>(row) + dx * 4;
                    fp[0] = r; fp[1] = g; fp[2] = b; fp[3] = a;
                } else if (dstInfo.colorType() == kBGRA_8888_SkColorType) {
                    std::uint8_t* bp = row + dx * 4;
                    bp[0] = to_u8(b); bp[1] = to_u8(g); bp[2] = to_u8(r); bp[3] = to_u8(a);
                } else if (dstInfo.colorType() == kAlpha_8_SkColorType) {
                    row[dx] = to_u8(a);
                } else {
                    std::uint8_t* bp = row + dx * 4;
                    bp[0] = to_u8(r); bp[1] = to_u8(g); bp[2] = to_u8(b); bp[3] = to_u8(a);
                }
            }
        }
        return true;
    }
    bool readPixels(const SkImageInfo& dstInfo, void* dstPixels, std::size_t dstRowBytes, int srcX = 0, int srcY = 0) const {
        return readPixels(nullptr, dstInfo, dstPixels, dstRowBytes, srcX, srcY);
    }

    sk_sp<SkShader> makeShader(
        SkTileMode tmx,
        SkTileMode tmy,
        const SkSamplingOptions& sampling,
        const SkMatrix* localMatrix = nullptr) const {
        if (!fHandle) return nullptr;
        MindSkShader* sh = mind_skia_shader_image_create(
            fHandle,
            static_cast<std::uint32_t>(tmx),
            static_cast<std::uint32_t>(tmy),
            sampling.filter == SkFilterMode::kLinear ? 1 : 0,
            localMatrix ? localMatrix->data9() : nullptr);
        return sh ? sk_make_sp<SkShader>(sh) : nullptr;
    }
    sk_sp<SkShader> makeShader(
        SkTileMode tmx,
        SkTileMode tmy,
        const SkSamplingOptions& sampling,
        const SkMatrix& localMatrix) const {
        return makeShader(tmx, tmy, sampling, &localMatrix);
    }
    sk_sp<SkShader> makeShader(const SkSamplingOptions& sampling, const SkMatrix* localMatrix = nullptr) const {
        return makeShader(SkTileMode::kClamp, SkTileMode::kClamp, sampling, localMatrix);
    }
    sk_sp<SkShader> makeShader(const SkSamplingOptions& sampling, const SkMatrix& localMatrix) const {
        return makeShader(SkTileMode::kClamp, SkTileMode::kClamp, sampling, &localMatrix);
    }

private:
    MindSkImage* fHandle = nullptr;
    SkImageInfo fInfo{};
    sk_sp<SkData> fBacking;
    std::size_t fBackingRowBytes = 0;
};

class SkBitmap {
public:
    SkBitmap() = default;
    ~SkBitmap() {
        if (fOwnedPixels) free(fOwnedPixels);
    }
    SkBitmap(const SkBitmap&) = delete;
    SkBitmap& operator=(const SkBitmap&) = delete;

    bool tryAllocPixels(const SkImageInfo& info, std::size_t rowBytes = 0) {
        if (fOwnedPixels) {
            free(fOwnedPixels);
            fOwnedPixels = nullptr;
        }
        std::size_t rb = rowBytes ? rowBytes : info.minRowBytes();
        std::size_t total = rb * static_cast<std::size_t>(info.height() > 0 ? info.height() : 0);
        if (total == 0) return false;
        fOwnedPixels = static_cast<std::uint8_t*>(malloc(total));
        if (!fOwnedPixels) return false;
        std::memset(fOwnedPixels, 0, total);
        fInfo = info;
        fPixels = fOwnedPixels;
        fRowBytes = rb;
        return true;
    }

    bool installPixels(const SkImageInfo& info, void* pixels, std::size_t rowBytes) {
        if (fOwnedPixels) {
            free(fOwnedPixels);
            fOwnedPixels = nullptr;
        }
        fInfo = info;
        fPixels = pixels;
        fRowBytes = rowBytes;
        return true;
    }

    void setImmutable() {}
    const SkImageInfo& info() const { return fInfo; }
    void* getPixels() const { return fPixels; }
    std::size_t rowBytes() const { return fRowBytes; }
    int width() const { return fInfo.width(); }
    int height() const { return fInfo.height(); }
    SkPixmap pixmap() const { return SkPixmap(fInfo, fPixels, fRowBytes); }
    sk_sp<SkImage> asImage() const {
        SkPixmap pm = pixmap();
        if (!pm.addr() || pm.width() <= 0 || pm.height() <= 0) return nullptr;
        MindSkImage* h = mind_skia_image_create_from_pixels(
            pm.width(),
            pm.height(),
            static_cast<std::uint32_t>(pm.info().colorType()),
            static_cast<std::uint32_t>(pm.info().alphaType()),
            static_cast<const std::uint8_t*>(pm.addr()),
            pm.rowBytes());
        return h ? sk_make_sp<SkImage>(h, fInfo) : nullptr;
    }

private:
    SkImageInfo fInfo{};
    void* fPixels = nullptr;
    std::uint8_t* fOwnedPixels = nullptr;
    std::size_t fRowBytes = 0;
};

namespace SkImages {
inline sk_sp<SkImage> RasterFromPixmapCopy(const SkPixmap& pm) {
    if (!pm.addr() || pm.width() <= 0 || pm.height() <= 0) return nullptr;
    MindSkImage* h = mind_skia_image_create_from_pixels(
        pm.width(),
        pm.height(),
        static_cast<std::uint32_t>(pm.info().colorType()),
        static_cast<std::uint32_t>(pm.info().alphaType()),
        static_cast<const std::uint8_t*>(pm.addr()),
        pm.rowBytes());
    return h ? sk_make_sp<SkImage>(h, pm.info()) : nullptr;
}
inline sk_sp<SkImage> RasterFromBitmap(const SkBitmap& bm) {
    return RasterFromPixmapCopy(bm.pixmap());
}
inline sk_sp<SkImage> RasterFromData(const SkImageInfo& info, sk_sp<SkData> pixels, std::size_t rowBytes) {
    if (!pixels || !pixels->data() || info.width() <= 0 || info.height() <= 0) return nullptr;
    MindSkImage* h = mind_skia_image_create_from_pixels(
        info.width(),
        info.height(),
        static_cast<std::uint32_t>(info.colorType()),
        static_cast<std::uint32_t>(info.alphaType()),
        pixels->bytes(),
        rowBytes);
    if (!h) return nullptr;
    auto img = sk_make_sp<SkImage>(h, info, std::move(pixels));
    img->setBackingRowBytes(rowBytes);
    return img;
}
} // namespace SkImages

struct SkFontArguments {
    struct VariationPosition {
        struct Coordinate {
            SkFourByteTag axis = 0;
            float value = 0.0f;
        };
        const Coordinate* coordinates = nullptr;
        int coordinateCount = 0;
    };

    SkFontArguments& setCollectionIndex(int collectionIndex) {
        fCollectionIndex = collectionIndex;
        return *this;
    }
    SkFontArguments& setVariationDesignPosition(VariationPosition pos) {
        fVariationDesignPosition = pos;
        return *this;
    }
    int getCollectionIndex() const { return fCollectionIndex; }
    VariationPosition getVariationDesignPosition() const { return fVariationDesignPosition; }

private:
    int fCollectionIndex = 0;
    VariationPosition fVariationDesignPosition{};
};

class SkTypeface : public SkRefCnt {
public:
    explicit SkTypeface(MindSkTypeface* handle = nullptr, sk_sp<SkData> data = nullptr, int collectionIdx = 0)
        : fHandle(handle), fData(std::move(data)), fCollectionIndex(collectionIdx) {}
    ~SkTypeface() override {
        if (fHandle) mind_skia_typeface_destroy(fHandle);
    }

    static sk_sp<SkTypeface> MakeEmpty() { return sk_make_sp<SkTypeface>(); }

    sk_sp<SkTypeface> makeClone(const SkFontArguments& args) const {
        if (fData && fData->size() > 0) {
            int idx = args.getCollectionIndex();
            MindSkTypeface* h = mind_skia_typeface_create(
                fData->bytes(), fData->size(), static_cast<std::uint32_t>(idx >= 0 ? idx : 0));
            return sk_make_sp<SkTypeface>(h, fData, idx);
        }
        return sk_ref_sp(this);
    }

    const MindSkTypeface* raw() const { return fHandle; }
    int collectionIndex() const { return fCollectionIndex; }

private:
    MindSkTypeface* fHandle = nullptr;
    sk_sp<SkData> fData;
    int fCollectionIndex = 0;
};

class SkFontMgr : public SkRefCnt {
public:
    static sk_sp<SkFontMgr> RefEmpty() { return sk_make_sp<SkFontMgr>(); }

    sk_sp<SkTypeface> makeFromData(sk_sp<SkData> data, int ttcIndex = 0) const {
        if (!data || data->size() == 0) return nullptr;
        MindSkTypeface* h = mind_skia_typeface_create(
            data->bytes(), data->size(), static_cast<std::uint32_t>(ttcIndex >= 0 ? ttcIndex : 0));
        return sk_make_sp<SkTypeface>(h, std::move(data), ttcIndex);
    }

    sk_sp<SkTypeface> makeFromStream(std::unique_ptr<SkStreamAsset> stream, const SkFontArguments& args = {}) const {
        if (!stream) return nullptr;
        std::size_t len = stream->getLength();
        if (len == 0) return nullptr;
        sk_sp<SkData> data;
        if (const void* base = stream->getMemoryBase()) {
            data = SkData::MakeWithCopy(base, len);
        } else {
            std::vector<std::uint8_t> tmp(len);
            std::size_t got = stream->read(tmp.data(), len);
            data = SkData::MakeWithCopy(tmp.data(), got);
        }
        return makeFromData(std::move(data), args.getCollectionIndex());
    }

    sk_sp<SkTypeface> makeFromStream(std::unique_ptr<SkStreamAsset> stream, int ttcIndex) const {
        return makeFromStream(std::move(stream), SkFontArguments{}.setCollectionIndex(ttcIndex));
    }
};

inline sk_sp<SkFontMgr> SkFontMgr_New_Custom_Empty() { return SkFontMgr::RefEmpty(); }

struct SkFontMetrics {
    SkScalar fTop = -12.0f;
    SkScalar fAscent = -10.0f;
    SkScalar fDescent = 3.0f;
    SkScalar fBottom = 4.0f;
    SkScalar fLeading = 1.0f;
};

class SkFont {
public:
    enum class Edging : int {
        kAlias = 0,
        kAntiAlias = 1,
        kSubpixelAntiAlias = 2,
    };

    SkFont() = default;
    explicit SkFont(sk_sp<SkTypeface> tf, SkScalar size = 12.0f, SkScalar scaleX = 1.0f, SkScalar skewX = 0.0f)
        : fTypeface(std::move(tf)), fSize(size), fScaleX(scaleX), fSkewX(skewX) {}

    void setTypeface(sk_sp<SkTypeface> tf) { fTypeface = std::move(tf); }
    SkTypeface* getTypeface() const { return fTypeface.get(); }
    sk_sp<SkTypeface> refTypeface() const { return fTypeface; }

    void setSize(SkScalar s) { fSize = s; }
    SkScalar getSize() const { return fSize; }
    void setScaleX(SkScalar sx) { fScaleX = sx; }
    SkScalar getScaleX() const { return fScaleX; }
    void setSkewX(SkScalar kx) { fSkewX = kx; }
    SkScalar getSkewX() const { return fSkewX; }
    void setEmbolden(bool b) { fEmbolden = b; }
    bool isEmbolden() const { return fEmbolden; }
    void setSubpixel(bool b) { fSubpixel = b; }
    bool isSubpixel() const { return fSubpixel; }
    void setForceAutoHinting(bool b) { fForceAutoHinting = b; }
    bool isForceAutoHinting() const { return fForceAutoHinting; }
    void setBaselineSnap(bool b) { fBaselineSnap = b; }
    bool isBaselineSnap() const { return fBaselineSnap; }
    void setLinearMetrics(bool) {}
    void setEmbeddedBitmaps(bool) {}
    void setHinting(SkFontHinting h) { fHinting = h; }
    SkFontHinting getHinting() const { return fHinting; }
    void setEdging(Edging e) { fEdging = e; }
    Edging getEdging() const { return fEdging; }

    SkScalar getMetrics(SkFontMetrics* m) const {
        float adl[3] = {-10.0f, 3.0f, 1.0f};
        mind_skia_typeface_metrics(fTypeface ? fTypeface->raw() : nullptr, fSize, adl);
        if (m) {
            m->fAscent = adl[0];
            m->fDescent = adl[1];
            m->fLeading = adl[2];
            m->fTop = adl[0] * 1.1f;
            m->fBottom = adl[1] * 1.1f;
        }
        return (adl[1] - adl[0]) + adl[2];
    }

    std::size_t countText(const void* text, std::size_t byteLength, SkTextEncoding encoding) const {
        return decodeCodepoints(text, byteLength, encoding).size();
    }

    std::size_t textToGlyphs(const void* text, std::size_t byteLength, SkTextEncoding encoding, SkSpan<SkGlyphID> glyphs) const {
        auto cps = decodeCodepoints(text, byteLength, encoding);
        const MindSkTypeface* tf = fTypeface ? fTypeface->raw() : nullptr;
        std::size_t n = cps.size() < glyphs.size() ? cps.size() : glyphs.size();
        for (std::size_t i = 0; i < n; ++i) {
            if (encoding == SkTextEncoding::kGlyphID) {
                glyphs[i] = static_cast<SkGlyphID>(cps[i]);
            } else {
                glyphs[i] = tf ? mind_skia_typeface_glyph_id(tf, cps[i]) : static_cast<SkGlyphID>(cps[i] & 0xFFFFu);
            }
        }
        return cps.size();
    }

    void getXPos(SkSpan<const SkGlyphID> glyphs, SkSpan<SkScalar> xpos, SkScalar origin = 0.0f) const {
        const MindSkTypeface* tf = fTypeface ? fTypeface->raw() : nullptr;
        std::size_t n = glyphs.size() < xpos.size() ? glyphs.size() : xpos.size();
        SkScalar cur = origin;
        for (std::size_t i = 0; i < n; ++i) {
            xpos[i] = cur;
            cur += mind_skia_typeface_glyph_advance(tf, glyphs[i], fSize) * fScaleX;
        }
    }

    SkScalar measureText(const void* text, std::size_t byteLength, SkTextEncoding encoding, SkRect* bounds = nullptr) const {
        auto cps = decodeCodepoints(text, byteLength, encoding);
        const MindSkTypeface* tf = fTypeface ? fTypeface->raw() : nullptr;
        SkScalar total = 0.0f;
        for (std::uint32_t cp : cps) {
            SkGlyphID gid = (encoding == SkTextEncoding::kGlyphID)
                ? static_cast<SkGlyphID>(cp)
                : (tf ? mind_skia_typeface_glyph_id(tf, cp) : static_cast<SkGlyphID>(cp & 0xFFFFu));
            total += mind_skia_typeface_glyph_advance(tf, gid, fSize) * fScaleX;
        }
        if (bounds) {
            SkFontMetrics fm;
            getMetrics(&fm);
            *bounds = SkRect::MakeLTRB(0.0f, fm.fAscent, total, fm.fDescent);
        }
        return total;
    }

private:
    static std::vector<std::uint32_t> decodeCodepoints(const void* text, std::size_t byteLength, SkTextEncoding encoding) {
        std::vector<std::uint32_t> out;
        if (!text || byteLength == 0) return out;
        const auto* b = static_cast<const std::uint8_t*>(text);
        if (encoding == SkTextEncoding::kGlyphID || encoding == SkTextEncoding::kUTF16) {
            std::size_t cnt = byteLength / 2;
            const auto* u = static_cast<const std::uint16_t*>(text);
            out.assign(u, u + cnt);
            return out;
        }
        if (encoding == SkTextEncoding::kUTF32) {
            std::size_t cnt = byteLength / 4;
            const auto* u = static_cast<const std::uint32_t*>(text);
            out.assign(u, u + cnt);
            return out;
        }
        std::size_t i = 0;
        while (i < byteLength) {
            std::uint32_t c = b[i];
            if (c < 0x80u) {
                out.push_back(c);
                i += 1;
            } else if ((c & 0xE0u) == 0xC0u && i + 1 < byteLength) {
                out.push_back(((c & 0x1Fu) << 6) | (b[i + 1] & 0x3Fu));
                i += 2;
            } else if ((c & 0xF0u) == 0xE0u && i + 2 < byteLength) {
                out.push_back(((c & 0x0Fu) << 12) | ((b[i + 1] & 0x3Fu) << 6) | (b[i + 2] & 0x3Fu));
                i += 3;
            } else if ((c & 0xF8u) == 0xF0u && i + 3 < byteLength) {
                out.push_back(((c & 0x07u) << 18) | ((b[i + 1] & 0x3Fu) << 12) | ((b[i + 2] & 0x3Fu) << 6) | (b[i + 3] & 0x3Fu));
                i += 4;
            } else {
                out.push_back(0xFFFDu);
                i += 1;
            }
        }
        return out;
    }

    sk_sp<SkTypeface> fTypeface;
    SkScalar fSize = 12.0f;
    SkScalar fScaleX = 1.0f;
    SkScalar fSkewX = 0.0f;
    bool fEmbolden = false;
    bool fSubpixel = false;
    bool fForceAutoHinting = false;
    bool fBaselineSnap = true;
    SkFontHinting fHinting = SkFontHinting::kNormal;
    Edging fEdging = Edging::kAntiAlias;
};

class SkTextBlob : public SkRefCnt {
public:
    struct Run {
        SkFont font;
        std::vector<SkGlyphID> glyphs;
        std::vector<SkScalar> positionsXY;
    };

    SkTextBlob(std::vector<Run> runs, const SkRect& bounds)
        : fRuns(std::move(runs)), fBounds(bounds) {}

    const SkRect& bounds() const { return fBounds; }
    const std::vector<Run>& runs() const { return fRuns; }

private:
    std::vector<Run> fRuns;
    SkRect fBounds{};
};

class SkTextBlobBuilder {
public:
    struct RunBuffer {
        SkGlyphID* glyphs = nullptr;
        SkScalar* pos = nullptr;
        char* utf8text = nullptr;
        std::uint32_t* clusters = nullptr;
        SkPoint* points() const { return reinterpret_cast<SkPoint*>(pos); }
    };

    const RunBuffer& allocRunPos(const SkFont& font, int count, const SkRect* bounds = nullptr) {
        std::size_t n = count > 0 ? static_cast<std::size_t>(count) : 0u;
        SkTextBlob::Run run;
        run.font = font;
        run.glyphs.resize(n, 0);
        run.positionsXY.resize(n * 2u, 0.0f);
        fPendingRuns.push_back(std::move(run));
        auto& stored = fPendingRuns.back();
        fCurrentBuf.glyphs = stored.glyphs.data();
        fCurrentBuf.pos = stored.positionsXY.data();
        if (bounds) {
            fExplicitBounds = *bounds;
            fHasExplicitBounds = true;
        }
        return fCurrentBuf;
    }

    sk_sp<SkTextBlob> make() {
        if (fPendingRuns.empty()) return nullptr;
        SkRect b = SkRect::MakeEmpty();
        if (fHasExplicitBounds) {
            b = fExplicitBounds;
        } else {
            bool first = true;
            for (const auto& r : fPendingRuns) {
                SkFontMetrics fm;
                r.font.getMetrics(&fm);
                SkScalar adv = r.font.getSize();
                for (std::size_t i = 0; i < r.glyphs.size(); ++i) {
                    SkScalar x = r.positionsXY[i * 2];
                    SkScalar y = r.positionsXY[i * 2 + 1];
                    SkRect gr = SkRect::MakeLTRB(x, y + fm.fTop, x + adv, y + fm.fBottom);
                    if (first) {
                        b = gr;
                        first = false;
                    } else {
                        if (gr.fLeft < b.fLeft) b.fLeft = gr.fLeft;
                        if (gr.fTop < b.fTop) b.fTop = gr.fTop;
                        if (gr.fRight > b.fRight) b.fRight = gr.fRight;
                        if (gr.fBottom > b.fBottom) b.fBottom = gr.fBottom;
                    }
                }
            }
        }
        auto blob = sk_make_sp<SkTextBlob>(std::move(fPendingRuns), b);
        fPendingRuns.clear();
        fHasExplicitBounds = false;
        fCurrentBuf = {};
        return blob;
    }

private:
    std::vector<SkTextBlob::Run> fPendingRuns;
    RunBuffer fCurrentBuf{};
    SkRect fExplicitBounds{};
    bool fHasExplicitBounds = false;
};

class SkSurfaceProps {
public:
    enum Flags : std::uint32_t {
        kDefault_Flag = 0,
        kUseDeviceIndependentFonts_Flag = 1 << 0,
        kDynamicMSAA_Flag = 1 << 1,
        kAlwaysDither_Flag = 1 << 2,
    };

    SkSurfaceProps() = default;
    SkSurfaceProps(std::uint32_t flags, SkPixelGeometry geom) : fFlags(flags), fPixelGeometry(geom) {}
    SkSurfaceProps(std::uint32_t flags, SkPixelGeometry geom, SkScalar contrast, SkScalar gamma)
        : fFlags(flags), fPixelGeometry(geom), fTextContrast(contrast), fTextGamma(gamma) {}

    std::uint32_t flags() const { return fFlags; }
    SkPixelGeometry pixelGeometry() const { return fPixelGeometry; }
    SkScalar textContrast() const { return fTextContrast; }
    SkScalar textGamma() const { return fTextGamma; }

private:
    std::uint32_t fFlags = 0;
    SkPixelGeometry fPixelGeometry = kUnknown_SkPixelGeometry;
    SkScalar fTextContrast = 0.0f;
    SkScalar fTextGamma = 1.0f;
};

class SkPicture;

class SkCanvas {
public:
    enum SrcRectConstraint : int {
        kStrict_SrcRectConstraint = 0,
        kFast_SrcRectConstraint = 1,
    };

    using SaveLayerFlags = std::uint32_t;
    struct SaveLayerRec {
        SaveLayerRec() = default;
        SaveLayerRec(const SkRect* bounds, const SkPaint* paint, const SkImageFilter* backdrop = nullptr, SaveLayerFlags flags = 0)
            : fBounds(bounds), fPaint(paint), fBackdrop(backdrop), fSaveLayerFlags(flags) {}
        const SkRect* fBounds = nullptr;
        const SkPaint* fPaint = nullptr;
        const SkImageFilter* fBackdrop = nullptr;
        SaveLayerFlags fSaveLayerFlags = 0;
    };

    explicit SkCanvas(MindSkSurface* surf, const SkImageInfo& info = {})
        : fSurface(surf), fInfo(info) {}

    const SkImageInfo& imageInfo() const { return fInfo; }
    SkISize getBaseLayerSize() const {
        return {mind_skia_surface_width(fSurface), mind_skia_surface_height(fSurface)};
    }

    int save() { return mind_skia_canvas_save(fSurface); }
    int saveLayer(const SkRect*, const SkPaint* paint) {
        if (!paint) return mind_skia_canvas_save_layer(fSurface, nullptr);
        MindSkPaintDesc d = paint->toDesc();
        return mind_skia_canvas_save_layer(fSurface, &d);
    }
    int saveLayer(const SkRect& bounds, const SkPaint* paint) {
        return saveLayer(&bounds, paint);
    }
    int saveLayer(const SaveLayerRec& rec) {
        return saveLayer(rec.fBounds, rec.fPaint);
    }
    int saveLayerAlphaf(const SkRect*, float alpha) {
        SkPaint p;
        p.setAlphaf(alpha);
        MindSkPaintDesc d = p.toDesc();
        return mind_skia_canvas_save_layer(fSurface, &d);
    }
    void restore() { mind_skia_canvas_restore(fSurface); }
    void restoreToCount(int saveCount) { mind_skia_canvas_restore_to_count(fSurface, saveCount); }
    int getSaveCount() const { return mind_skia_canvas_save_count(fSurface); }

    void clear(SkColor color) { mind_skia_canvas_clear(fSurface, color); }
    void clear(const SkColor4f& color) { mind_skia_canvas_clear(fSurface, color.toSkColor()); }

    void translate(SkScalar dx, SkScalar dy) { mind_skia_canvas_translate(fSurface, dx, dy); }
    void scale(SkScalar sx, SkScalar sy) { mind_skia_canvas_scale(fSurface, sx, sy); }
    void rotate(SkScalar degrees) { mind_skia_canvas_rotate(fSurface, degrees); }
    void rotate(SkScalar degrees, SkScalar px, SkScalar py) {
        SkMatrix r;
        r.setRotate(degrees, px, py);
        concat(r);
    }
    void concat(const SkMatrix& matrix) { mind_skia_canvas_concat(fSurface, matrix.data9()); }
    void concat(const SkM44& m44) { concat(m44.asM33()); }
    void setMatrix(const SkMatrix& matrix) { mind_skia_canvas_set_matrix(fSurface, matrix.data9()); }
    void setMatrix(const SkM44& m44) { setMatrix(m44.asM33()); }
    void resetMatrix() { setMatrix(SkMatrix::I()); }
    SkMatrix getTotalMatrix() const {
        SkMatrix m;
        mind_skia_canvas_get_matrix(fSurface, m.mutableData9());
        return m;
    }
    SkM44 getLocalToDevice() const { return SkM44(getTotalMatrix()); }
    SkMatrix getLocalToDeviceAs3x3() const { return getTotalMatrix(); }
    SkSurfaceProps getBaseProps() const { return SkSurfaceProps{}; }
    SkSurfaceProps getTopProps() const { return SkSurfaceProps{}; }

    SkIRect getDeviceClipBounds() const {
        std::int32_t ltrb[4] = {0, 0, 0, 0};
        mind_skia_canvas_clip_bounds(fSurface, ltrb);
        return SkIRect::MakeLTRB(ltrb[0], ltrb[1], ltrb[2], ltrb[3]);
    }
    bool quickReject(const SkRect& rect) const {
        if (rect.isEmpty()) return true;
        SkRect dev = getTotalMatrix().mapRect(rect);
        SkRect clip = SkRect::Make(getDeviceClipBounds());
        return !SkRect::Intersects(dev, clip);
    }
    bool quickReject(const SkPath& path) const {
        if (path.isInverseFillType()) return false;
        return quickReject(path.getBounds());
    }

    void clipRect(const SkRect& rect, SkClipOp op, bool doAntiAlias = false) {
        mind_skia_canvas_clip_rect_op(
            fSurface, rect.fLeft, rect.fTop, rect.fRight, rect.fBottom,
            static_cast<int>(op), doAntiAlias ? 1 : 0);
    }
    void clipRect(const SkRect& rect, bool doAntiAlias = false) {
        mind_skia_canvas_clip_rect(fSurface, rect.fLeft, rect.fTop, rect.fRight, rect.fBottom, doAntiAlias ? 1 : 0);
    }
    void clipIRect(const SkIRect& rect, SkClipOp op = SkClipOp::kIntersect) {
        clipRect(SkRect::Make(rect), op, false);
    }
    void clipRRect(const SkRRect& rrect, SkClipOp op, bool doAntiAlias = false) {
        if (rrect.isRect()) {
            clipRect(rrect.rect(), op, doAntiAlias);
        } else {
            clipPath(SkPath::RRect(rrect), op, doAntiAlias);
        }
    }
    void clipRRect(const SkRRect& rrect, bool doAntiAlias = false) {
        clipRRect(rrect, SkClipOp::kIntersect, doAntiAlias);
    }
    void clipPath(const SkPath& path, SkClipOp op, bool doAntiAlias = false) {
        mind_skia_canvas_clip_path_op(fSurface, path.raw(), static_cast<int>(op), doAntiAlias ? 1 : 0);
    }
    void clipPath(const SkPath& path, bool doAntiAlias = false) {
        mind_skia_canvas_clip_path(fSurface, path.raw(), doAntiAlias ? 1 : 0);
    }

    void drawColor(SkColor color, SkBlendMode mode = SkBlendMode::kSrcOver) {
        SkPaint p;
        p.setColor(color);
        p.setBlendMode(mode);
        drawPaint(p);
    }
    void drawColor(const SkColor4f& color, SkBlendMode mode = SkBlendMode::kSrcOver) {
        drawColor(color.toSkColor(), mode);
    }
    void drawPaint(const SkPaint& paint) {
        MindSkPaintDesc d = paint.toDesc();
        mind_skia_canvas_draw_paint(fSurface, &d);
    }
    void drawRect(const SkRect& rect, const SkPaint& paint) {
        MindSkPaintDesc d = paint.toDesc();
        mind_skia_canvas_draw_rect(fSurface, rect.fLeft, rect.fTop, rect.fRight, rect.fBottom, &d);
    }
    void drawIRect(const SkIRect& rect, const SkPaint& paint) {
        drawRect(SkRect::Make(rect), paint);
    }
    void drawRRect(const SkRRect& rrect, const SkPaint& paint) {
        MindSkPaintDesc d = paint.toDesc();
        const SkRect& r = rrect.rect();
        float radii8[8];
        rrect.toRadii8(radii8);
        mind_skia_canvas_draw_rrect_radii(fSurface, r.fLeft, r.fTop, r.fRight, r.fBottom, radii8, &d);
    }
    void drawDRRect(const SkRRect& outer, const SkRRect& inner, const SkPaint& paint) {
        SkPath ring = SkPathBuilder(SkPathFillType::kEvenOdd)
                          .addRRect(outer)
                          .addRRect(inner)
                          .detach();
        drawPath(ring, paint);
    }
    void drawOval(const SkRect& oval, const SkPaint& paint) {
        MindSkPaintDesc d = paint.toDesc();
        mind_skia_canvas_draw_oval(fSurface, oval.fLeft, oval.fTop, oval.fRight, oval.fBottom, &d);
    }
    void drawCircle(SkScalar cx, SkScalar cy, SkScalar radius, const SkPaint& paint) {
        drawOval(SkRect::MakeLTRB(cx - radius, cy - radius, cx + radius, cy + radius), paint);
    }
    void drawCircle(SkPoint center, SkScalar radius, const SkPaint& paint) {
        drawCircle(center.fX, center.fY, radius, paint);
    }
    void drawLine(SkScalar x0, SkScalar y0, SkScalar x1, SkScalar y1, const SkPaint& paint) {
        MindSkPaintDesc d = paint.toDesc();
        mind_skia_canvas_draw_line(fSurface, x0, y0, x1, y1, &d);
    }
    void drawLine(SkPoint p0, SkPoint p1, const SkPaint& paint) {
        drawLine(p0.fX, p0.fY, p1.fX, p1.fY, paint);
    }
    void drawPath(const SkPath& path, const SkPaint& paint) {
        MindSkPaintDesc d = paint.toDesc();
        mind_skia_canvas_draw_path(fSurface, path.raw(), &d);
    }
    void drawImage(
        const SkImage* image,
        SkScalar left,
        SkScalar top,
        const SkSamplingOptions& sampling = SkSamplingOptions(),
        const SkPaint* paint = nullptr) {
        if (!image) return;
        drawImageRect(
            image,
            SkRect::MakeWH(static_cast<SkScalar>(image->width()), static_cast<SkScalar>(image->height())),
            SkRect::MakeXYWH(left, top, static_cast<SkScalar>(image->width()), static_cast<SkScalar>(image->height())),
            sampling,
            paint,
            kStrict_SrcRectConstraint);
    }
    void drawImage(
        const sk_sp<SkImage>& image,
        SkScalar left,
        SkScalar top,
        const SkSamplingOptions& sampling = SkSamplingOptions(),
        const SkPaint* paint = nullptr) {
        drawImage(image.get(), left, top, sampling, paint);
    }
    void drawImageRect(
        const SkImage* image,
        const SkRect& dst,
        const SkSamplingOptions& sampling,
        const SkPaint* paint = nullptr) {
        if (!image) return;
        drawImageRect(
            image,
            SkRect::MakeWH(static_cast<SkScalar>(image->width()), static_cast<SkScalar>(image->height())),
            dst,
            sampling,
            paint,
            kStrict_SrcRectConstraint);
    }
    void drawImageRect(
        const sk_sp<SkImage>& image,
        const SkRect& dst,
        const SkSamplingOptions& sampling,
        const SkPaint* paint = nullptr) {
        drawImageRect(image.get(), dst, sampling, paint);
    }
    void drawImageRect(
        const SkImage* image,
        const SkRect& src,
        const SkRect& dst,
        const SkSamplingOptions& sampling,
        const SkPaint* paint,
        SrcRectConstraint = kStrict_SrcRectConstraint) {
        if (!image) return;
        int bilinear = sampling.filter == SkFilterMode::kLinear ? 1 : 0;
        if (paint) {
            MindSkPaintDesc d = paint->toDesc();
            mind_skia_canvas_draw_image_rect(
                fSurface, image->raw(),
                src.fLeft, src.fTop, src.fRight, src.fBottom,
                dst.fLeft, dst.fTop, dst.fRight, dst.fBottom,
                bilinear, &d);
        } else {
            mind_skia_canvas_draw_image_rect(
                fSurface, image->raw(),
                src.fLeft, src.fTop, src.fRight, src.fBottom,
                dst.fLeft, dst.fTop, dst.fRight, dst.fBottom,
                bilinear, nullptr);
        }
    }
    void drawImageRect(
        const sk_sp<SkImage>& image,
        const SkRect& src,
        const SkRect& dst,
        const SkSamplingOptions& sampling,
        const SkPaint* paint,
        SrcRectConstraint constraint = kStrict_SrcRectConstraint) {
        drawImageRect(image.get(), src, dst, sampling, paint, constraint);
    }

    void drawGlyphs(
        SkSpan<const SkGlyphID> glyphs,
        SkSpan<const SkPoint> positions,
        SkPoint origin,
        const SkFont& font,
        const SkPaint& paint) {
        std::size_t n = glyphs.size() < positions.size() ? glyphs.size() : positions.size();
        if (n == 0) return;
        MindSkPaintDesc d = paint.toDesc();
        const MindSkTypeface* tf = font.getTypeface() ? font.getTypeface()->raw() : nullptr;
        mind_skia_canvas_draw_glyphs(
            fSurface,
            tf,
            font.getSize(),
            font.isEmbolden() ? 1 : 0,
            font.getSkewX(),
            glyphs.data(),
            reinterpret_cast<const float*>(positions.data()),
            n,
            origin.fX,
            origin.fY,
            &d);
    }

    void drawTextBlob(const SkTextBlob* blob, SkScalar x, SkScalar y, const SkPaint& paint) {
        if (!blob) return;
        MindSkPaintDesc d = paint.toDesc();
        for (const auto& run : blob->runs()) {
            if (run.glyphs.empty()) continue;
            const MindSkTypeface* tf = run.font.getTypeface() ? run.font.getTypeface()->raw() : nullptr;
            mind_skia_canvas_draw_glyphs(
                fSurface,
                tf,
                run.font.getSize(),
                run.font.isEmbolden() ? 1 : 0,
                run.font.getSkewX(),
                run.glyphs.data(),
                run.positionsXY.data(),
                run.glyphs.size(),
                x,
                y,
                &d);
        }
    }
    void drawTextBlob(const sk_sp<SkTextBlob>& blob, SkScalar x, SkScalar y, const SkPaint& paint) {
        drawTextBlob(blob.get(), x, y, paint);
    }

    void drawSimpleText(
        const void* text,
        std::size_t byteLength,
        SkTextEncoding encoding,
        SkScalar x,
        SkScalar y,
        const SkFont& font,
        const SkPaint& paint) {
        if (!text || byteLength == 0) return;
        std::size_t count = font.countText(text, byteLength, encoding);
        if (count > 0 && font.getTypeface() && font.getTypeface()->raw()) {
            std::vector<SkGlyphID> gids(count);
            std::vector<SkScalar> xpos(count);
            font.textToGlyphs(text, byteLength, encoding, {gids.data(), gids.size()});
            font.getXPos({gids.data(), gids.size()}, {xpos.data(), xpos.size()}, 0.0f);
            std::vector<SkPoint> pts(count);
            for (std::size_t i = 0; i < count; ++i) pts[i] = {xpos[i], 0.0f};
            drawGlyphs({gids.data(), gids.size()}, {pts.data(), pts.size()}, {x, y}, font, paint);
            return;
        }
        if (encoding != SkTextEncoding::kUTF8) return;
        MindSkPaintDesc d = paint.toDesc();
        mind_skia_canvas_draw_text(
            fSurface,
            static_cast<const std::uint8_t*>(text),
            byteLength,
            x,
            y,
            font.getSize(),
            &d);
    }
    void drawString(const char* str, SkScalar x, SkScalar y, const SkFont& font, const SkPaint& paint) {
        if (!str) return;
        drawSimpleText(str, std::strlen(str), SkTextEncoding::kUTF8, x, y, font, paint);
    }

    void drawPicture(const SkPicture* picture, const SkMatrix* matrix = nullptr, const SkPaint* paint = nullptr);
    void drawPicture(const sk_sp<SkPicture>& picture, const SkMatrix* matrix = nullptr, const SkPaint* paint = nullptr);

private:
    MindSkSurface* fSurface = nullptr;
    SkImageInfo fInfo{};
};

class SkSurface : public SkRefCnt {
public:
    enum ContentChangeMode : int {
        kDiscard_ContentChangeMode = 0,
        kRetain_ContentChangeMode = 1,
    };

    SkSurface(MindSkSurface* handle, const SkImageInfo& info, void* externalPixels = nullptr, std::size_t externalRowBytes = 0)
        : fHandle(handle),
          fCanvas(handle, info),
          fInfo(info),
          fExternalPixels(static_cast<std::uint8_t*>(externalPixels)),
          fExternalRowBytes(externalRowBytes) {
        if (fExternalPixels && fHandle && info.width() > 0 && info.height() > 0) {
            std::size_t total = fExternalRowBytes * static_cast<std::size_t>(info.height());
            mind_skia_surface_write_pixels(
                fHandle,
                fExternalPixels,
                fExternalRowBytes,
                total,
                static_cast<std::uint32_t>(info.colorType()),
                static_cast<std::uint32_t>(info.alphaType()),
                0,
                0,
                info.width(),
                info.height());
        }
    }

    ~SkSurface() override {
        flushAndSubmit();
        if (fHandle) {
            mind_skia_surface_destroy(fHandle);
        }
    }

    SkCanvas* getCanvas() { return &fCanvas; }
    int width() const { return mind_skia_surface_width(fHandle); }
    int height() const { return mind_skia_surface_height(fHandle); }
    const SkImageInfo& imageInfo() const { return fInfo; }
    void notifyContentWillChange(ContentChangeMode) {}

    void flushAndSubmit() {
        if (fExternalPixels && fHandle && height() > 0) {
            std::size_t total = fExternalRowBytes * static_cast<std::size_t>(height());
            mind_skia_surface_read_pixels(fHandle, fExternalPixels, fExternalRowBytes, total);
        }
    }

    bool peekPixels(SkPixmap* pixmap) {
        if (!pixmap || !fHandle) return false;
        if (fExternalPixels) {
            flushAndSubmit();
            *pixmap = SkPixmap(fInfo, fExternalPixels, fExternalRowBytes);
            return true;
        }
        std::size_t rb = fInfo.minRowBytes();
        std::size_t total = rb * static_cast<std::size_t>(height() > 0 ? height() : 0);
        if (total == 0) return false;
        fPeekCache.resize(total);
        mind_skia_surface_read_pixels(fHandle, fPeekCache.data(), rb, total);
        *pixmap = SkPixmap(fInfo, fPeekCache.data(), rb);
        return true;
    }

    bool readPixels(const SkImageInfo& dstInfo, void* dstPixels, std::size_t dstRowBytes, int srcX = 0, int srcY = 0) {
        if (!dstPixels || !fHandle || dstInfo.width() <= 0 || dstInfo.height() <= 0) return false;
        flushAndSubmit();
        if (dstInfo.colorType() == kRGBA_F32_SkColorType) {
            std::size_t rb = static_cast<std::size_t>(dstInfo.width()) * 4u;
            std::vector<std::uint8_t> tmp(rb * static_cast<std::size_t>(dstInfo.height()), 0);
            if (!mind_skia_surface_read_rect(
                    fHandle,
                    tmp.data(),
                    rb,
                    tmp.size(),
                    static_cast<std::uint32_t>(kRGBA_8888_SkColorType),
                    static_cast<std::uint32_t>(dstInfo.alphaType()),
                    srcX,
                    srcY,
                    dstInfo.width(),
                    dstInfo.height())) {
                return false;
            }
            for (int y = 0; y < dstInfo.height(); ++y) {
                const std::uint8_t* sr = tmp.data() + static_cast<std::size_t>(y) * rb;
                float* dr = reinterpret_cast<float*>(static_cast<std::uint8_t*>(dstPixels) + static_cast<std::size_t>(y) * dstRowBytes);
                for (int x = 0; x < dstInfo.width(); ++x) {
                    dr[x * 4 + 0] = sr[x * 4 + 0] / 255.0f;
                    dr[x * 4 + 1] = sr[x * 4 + 1] / 255.0f;
                    dr[x * 4 + 2] = sr[x * 4 + 2] / 255.0f;
                    dr[x * 4 + 3] = sr[x * 4 + 3] / 255.0f;
                }
            }
            return true;
        }
        std::size_t total = dstInfo.computeByteSize(dstRowBytes);
        return mind_skia_surface_read_rect(
                   fHandle,
                   static_cast<std::uint8_t*>(dstPixels),
                   dstRowBytes,
                   total,
                   static_cast<std::uint32_t>(dstInfo.colorType()),
                   static_cast<std::uint32_t>(dstInfo.alphaType()),
                   srcX,
                   srcY,
                   dstInfo.width(),
                   dstInfo.height()) != 0;
    }

    bool readPixels(const SkPixmap& dst, int srcX = 0, int srcY = 0) {
        return readPixels(dst.info(), dst.writable_addr(), dst.rowBytes(), srcX, srcY);
    }

    void writePixels(const SkPixmap& src, int dstX, int dstY) {
        if (!src.addr() || !fHandle || src.width() <= 0 || src.height() <= 0) return;
        std::size_t total = src.computeByteSize();
        mind_skia_surface_write_pixels(
            fHandle,
            static_cast<const std::uint8_t*>(src.addr()),
            src.rowBytes(),
            total,
            static_cast<std::uint32_t>(src.info().colorType()),
            static_cast<std::uint32_t>(src.info().alphaType()),
            dstX,
            dstY,
            src.width(),
            src.height());
        flushAndSubmit();
    }

    sk_sp<SkImage> makeImageSnapshot() {
        flushAndSubmit();
        MindSkImage* img = mind_skia_surface_snapshot(fHandle);
        return img ? sk_make_sp<SkImage>(img, fInfo) : nullptr;
    }
    sk_sp<SkImage> makeImageSnapshot(const SkIRect& bounds) {
        if (bounds.isEmpty()) return nullptr;
        SkImageInfo subInfo = fInfo.makeWH(bounds.width(), bounds.height());
        SkBitmap bm;
        if (!bm.tryAllocPixels(subInfo)) return nullptr;
        if (!readPixels(bm.pixmap(), bounds.fLeft, bounds.fTop)) return nullptr;
        return bm.asImage();
    }

private:
    MindSkSurface* fHandle = nullptr;
    SkCanvas fCanvas;
    SkImageInfo fInfo{};
    std::uint8_t* fExternalPixels = nullptr;
    std::size_t fExternalRowBytes = 0;
    std::vector<std::uint8_t> fPeekCache;
};

namespace SkSurfaces {
enum class BackendSurfaceAccess : int {
    kNoAccess = 0,
    kPresent = 1,
};

inline sk_sp<SkSurface> Raster(const SkImageInfo& info, std::size_t rowBytes = 0, const SkSurfaceProps* = nullptr) {
    (void)rowBytes;
    MindSkSurface* h = mind_skia_surface_create(
        info.width(),
        info.height(),
        static_cast<std::uint32_t>(info.colorType()),
        static_cast<std::uint32_t>(info.alphaType()));
    return h ? sk_make_sp<SkSurface>(h, info) : nullptr;
}
inline sk_sp<SkSurface> Raster(const SkImageInfo& info, const SkSurfaceProps* props) {
    return Raster(info, 0, props);
}

inline sk_sp<SkSurface> WrapPixels(
    const SkImageInfo& info,
    void* pixels,
    std::size_t rowBytes,
    const SkSurfaceProps* = nullptr) {
    if (!pixels || rowBytes < info.minRowBytes()) return nullptr;
    MindSkSurface* h = mind_skia_surface_create(
        info.width(),
        info.height(),
        static_cast<std::uint32_t>(info.colorType()),
        static_cast<std::uint32_t>(info.alphaType()));
    return h ? sk_make_sp<SkSurface>(h, info, pixels, rowBytes) : nullptr;
}
} // namespace SkSurfaces

class SkPicture : public SkRefCnt {
public:
    SkPicture(const SkRect& cullRect, sk_sp<SkImage> snapshot)
        : fCullRect(cullRect), fSnapshot(std::move(snapshot)) {}

    SkRect cullRect() const { return fCullRect; }
    sk_sp<SkImage> snapshot() const { return fSnapshot; }

    void playback(SkCanvas* canvas) const {
        if (!canvas || !fSnapshot) return;
        canvas->drawImageRect(
            fSnapshot.get(),
            SkRect::MakeWH(static_cast<SkScalar>(fSnapshot->width()), static_cast<SkScalar>(fSnapshot->height())),
            fCullRect,
            SkSamplingOptions(SkFilterMode::kLinear),
            nullptr);
    }

    sk_sp<SkShader> makeShader(
        SkTileMode tmx,
        SkTileMode tmy,
        SkFilterMode mode,
        const SkMatrix* localMatrix = nullptr,
        const SkRect* = nullptr) const {
        if (!fSnapshot) return SkShaders::Empty();
        return fSnapshot->makeShader(tmx, tmy, SkSamplingOptions(mode), localMatrix);
    }

private:
    SkRect fCullRect{};
    sk_sp<SkImage> fSnapshot;
};

inline void SkCanvas::drawPicture(const SkPicture* picture, const SkMatrix* matrix, const SkPaint* paint) {
    if (!picture) return;
    int saveCnt = save();
    if (paint) saveLayer(nullptr, paint);
    if (matrix) concat(*matrix);
    picture->playback(this);
    restoreToCount(saveCnt);
}
inline void SkCanvas::drawPicture(const sk_sp<SkPicture>& picture, const SkMatrix* matrix, const SkPaint* paint) {
    drawPicture(picture.get(), matrix, paint);
}

class SkPictureRecorder {
public:
    SkCanvas* beginRecording(const SkRect& bounds) {
        fBounds = bounds;
        int w = static_cast<int>(std::ceil(bounds.width()));
        int h = static_cast<int>(std::ceil(bounds.height()));
        if (w < 1) w = 1;
        if (h < 1) h = 1;
        if (w > 4096) w = 4096;
        if (h > 4096) h = 4096;
        fSurface = SkSurfaces::Raster(SkImageInfo::MakeN32Premul(w, h));
        if (!fSurface) return nullptr;
        SkCanvas* c = fSurface->getCanvas();
        c->clear(SK_ColorTRANSPARENT);
        if (bounds.width() > 0.0f && bounds.height() > 0.0f) {
            c->scale(static_cast<float>(w) / bounds.width(), static_cast<float>(h) / bounds.height());
            c->translate(-bounds.fLeft, -bounds.fTop);
        }
        return c;
    }
    SkCanvas* beginRecording(SkScalar w, SkScalar h) {
        return beginRecording(SkRect::MakeWH(w, h));
    }
    SkCanvas* getRecordingCanvas() {
        return fSurface ? fSurface->getCanvas() : nullptr;
    }
    sk_sp<SkPicture> finishRecordingAsPicture() {
        sk_sp<SkImage> img = fSurface ? fSurface->makeImageSnapshot() : nullptr;
        fSurface.reset();
        return sk_make_sp<SkPicture>(fBounds, std::move(img));
    }

private:
    SkRect fBounds{};
    sk_sp<SkSurface> fSurface;
};

// YUVA & HDR types consumed by Services/Compositor/VideoFrameSkia.cpp.
class SkYUVAInfo {
public:
    static constexpr int kMaxPlanes = 4;
    enum class PlaneConfig : int { kUnknown = 0, kY_U_V = 1, kY_V_U = 2, kY_UV = 3, kY_VU = 4, kY_U_V_A = 5 };
    enum class Subsampling : int { kUnknown = 0, k444 = 1, k422 = 2, k420 = 3, k440 = 4, k411 = 5, k410 = 6 };

    SkYUVAInfo() = default;
    SkYUVAInfo(SkISize dims, PlaneConfig pc, Subsampling ss, SkYUVColorSpace cs)
        : fDimensions(dims), fPlaneConfig(pc), fSubsampling(ss), fYUVColorSpace(cs) {}

    SkISize dimensions() const { return fDimensions; }
    bool isValid() const { return !fDimensions.isEmpty() && fPlaneConfig != PlaneConfig::kUnknown; }

private:
    SkISize fDimensions{};
    PlaneConfig fPlaneConfig = PlaneConfig::kUnknown;
    Subsampling fSubsampling = Subsampling::kUnknown;
    SkYUVColorSpace fYUVColorSpace = kJPEG_Full_SkYUVColorSpace;
};

class SkYUVAPixmapInfo {
public:
    enum class DataType : int { kUnorm8 = 0, kUnorm16 = 1, kFloat16 = 2, kUnorm10_Unorm2 = 3 };
    SkYUVAPixmapInfo() = default;
    SkYUVAPixmapInfo(const SkYUVAInfo& info, DataType dt, const std::size_t[SkYUVAInfo::kMaxPlanes])
        : fYUVAInfo(info), fDataType(dt) {}

    const SkYUVAInfo& yuvaInfo() const { return fYUVAInfo; }
    DataType dataType() const { return fDataType; }
    bool isValid() const { return fYUVAInfo.isValid(); }

private:
    SkYUVAInfo fYUVAInfo{};
    DataType fDataType = DataType::kUnorm8;
};

class SkYUVAPixmaps {
public:
    SkYUVAPixmaps() = default;
    static SkYUVAPixmaps Allocate(const SkYUVAPixmapInfo&) { return {}; }
    static SkYUVAPixmaps FromExternalPixmaps(const SkYUVAInfo& info, const SkPixmap pixmaps[SkYUVAInfo::kMaxPlanes]) {
        SkYUVAPixmaps out;
        out.fInfo = info;
        if (pixmaps) {
            for (int i = 0; i < SkYUVAInfo::kMaxPlanes; ++i) out.fPlanes[i] = pixmaps[i];
            out.fValid = info.isValid();
        }
        return out;
    }
    bool isValid() const { return fValid; }
    const SkPixmap& plane(int idx) const { return fPlanes[idx & 3]; }

private:
    SkYUVAInfo fInfo{};
    SkPixmap fPlanes[SkYUVAInfo::kMaxPlanes]{};
    bool fValid = false;
};

namespace skhdr {
struct MasteringDisplayColorVolume {
    float fDisplayPrimaries[8]{};
    float fMaximumDisplayMasteringLuminance = 0.0f;
    float fMinimumDisplayMasteringLuminance = 0.0f;
};
struct ContentLightLevelInformation {
    float fMaxCLL = 0.0f;
    float fMaxFALL = 0.0f;
    static ContentLightLevelInformation MakeUint16(std::uint16_t maxCLL, std::uint16_t maxFALL) {
        return {static_cast<float>(maxCLL), static_cast<float>(maxFALL)};
    }
};
class Metadata {
public:
    static Metadata MakeEmpty() { return {}; }
    void setMasteringDisplayColorVolume(const MasteringDisplayColorVolume&) {}
    void setContentLightLevelInformation(const ContentLightLevelInformation&) {}
    sk_sp<SkColorFilter> makeToneMapColorFilter(float, const SkColorSpace*) const { return nullptr; }
};
} // namespace skhdr

// CPU-only Ganesh type stubs so Services/Compositor compiles cleanly without GPU drivers.
namespace skgpu {
enum class Budgeted : bool { kNo = false, kYes = true };
enum class Mipmapped : bool { kNo = false, kYes = true };
enum class Protected : bool { kNo = false, kYes = true };
class MutableTextureState {};
} // namespace skgpu

enum GrSurfaceOrigin : int {
    kTopLeft_GrSurfaceOrigin = 0,
    kBottomLeft_GrSurfaceOrigin = 1,
};

enum class GrSyncCpu : bool { kNo = false, kYes = true };
enum class GrPurgeResourceOptions : int { kAllResources = 0, kScratchResourcesOnly = 1 };

struct GrFlushInfo {
    void (*fFinishedProc)(void*) = nullptr;
    void* fFinishedContext = nullptr;
};

struct GrContextOptions {
    enum class Enable : int { kNo = 0, kYes = 1, kDefault = 2 };
    Enable fReduceOpsTaskSplitting = Enable::kDefault;
};

class GrBackendTexture {};
class GrBackendRenderTarget {};
class GrRecordingContext : public SkRefCnt {};

class GrDirectContext : public GrRecordingContext {
public:
    void flush(const GrFlushInfo& info = {}) {
        if (info.fFinishedProc) info.fFinishedProc(info.fFinishedContext);
    }
    void flush(SkSurface* surf, SkSurfaces::BackendSurfaceAccess, const GrFlushInfo& info) {
        if (surf) surf->flushAndSubmit();
        if (info.fFinishedProc) info.fFinishedProc(info.fFinishedContext);
    }
    void flush(SkSurface* surf, const GrFlushInfo& info, const skgpu::MutableTextureState* = nullptr) {
        if (surf) surf->flushAndSubmit();
        if (info.fFinishedProc) info.fFinishedProc(info.fFinishedContext);
    }
    bool submit(GrSyncCpu = GrSyncCpu::kNo) { return true; }
    void checkAsyncWorkCompletion() {}
    void performDeferredCleanup(std::chrono::milliseconds) {}
    void purgeUnlockedResources(GrPurgeResourceOptions) {}
    void getResourceCacheUsage(int* resourceCount, std::size_t* resourceBytes) const {
        if (resourceCount) *resourceCount = 0;
        if (resourceBytes) *resourceBytes = 0;
    }
    void setResourceCacheLimit(std::size_t) {}
    int maxTextureSize() const { return 8192; }
};

namespace SkSurfaces {
inline sk_sp<SkSurface> RenderTarget(
    GrRecordingContext*,
    skgpu::Budgeted,
    const SkImageInfo& info,
    int = 0,
    GrSurfaceOrigin = kTopLeft_GrSurfaceOrigin,
    const SkSurfaceProps* props = nullptr,
    bool = false,
    bool = false) {
    return Raster(info, 0, props);
}
inline sk_sp<SkSurface> RenderTarget(
    GrRecordingContext*,
    skgpu::Budgeted,
    const SkImageInfo& info,
    int,
    const SkSurfaceProps* props) {
    return Raster(info, 0, props);
}
} // namespace SkSurfaces

namespace SkImages {
inline sk_sp<SkImage> TextureFromImage(
    GrDirectContext*,
    const SkImage* img,
    skgpu::Mipmapped = skgpu::Mipmapped::kNo,
    skgpu::Budgeted = skgpu::Budgeted::kYes) {
    return sk_ref_sp(img);
}
inline sk_sp<SkImage> TextureFromYUVAPixmaps(
    GrRecordingContext*,
    const SkYUVAPixmaps&,
    skgpu::Mipmapped = skgpu::Mipmapped::kNo,
    bool = false,
    sk_sp<SkColorSpace> = nullptr) {
    return nullptr;
}
} // namespace SkImages
