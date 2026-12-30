#pragma once
// First-party CPU-only Skia 148 C++23 interface (`ports/skia/`, `650-DEV-0017`) backed by
// `libskia.a` (`ports/skia/src/{lib,raster}.rs`). Compiles cleanly under `-fno-exceptions -fno-rtti`.

#include <cstddef>
#include <cstdint>
#include <cstring>
#include <cmath>
#include <utility>

extern "C" {

struct MindSkSurface;
struct MindSkPath;
struct MindSkShader;
struct MindSkImage;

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
void mind_skia_canvas_clip_path(MindSkSurface* surf, const MindSkPath* path, std::int32_t anti_alias);
void mind_skia_canvas_draw_paint(MindSkSurface* surf, const MindSkPaintDesc* paint);
void mind_skia_canvas_draw_rect(MindSkSurface* surf, float l, float t, float r, float b, const MindSkPaintDesc* paint);
void mind_skia_canvas_draw_rrect(MindSkSurface* surf, float l, float t, float r, float b, float rx, float ry, const MindSkPaintDesc* paint);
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

MindSkShader* mind_skia_shader_linear_create(
    float x0, float y0, float x1, float y1,
    const std::uint32_t* colors_argb,
    const float* positions,
    std::size_t count,
    std::uint32_t tile_mode);
MindSkShader* mind_skia_shader_radial_create(
    float cx, float cy, float radius,
    const std::uint32_t* colors_argb,
    const float* positions,
    std::size_t count,
    std::uint32_t tile_mode);
void mind_skia_shader_destroy(MindSkShader* sh);

MindSkImage* mind_skia_image_create_from_pixels(
    std::int32_t width,
    std::int32_t height,
    std::uint32_t color_type,
    std::uint32_t alpha_type,
    const std::uint8_t* src_bytes,
    std::size_t row_bytes);
std::int32_t mind_skia_image_width(const MindSkImage* img);
std::int32_t mind_skia_image_height(const MindSkImage* img);
void mind_skia_image_destroy(MindSkImage* img);

void* malloc(std::size_t size);
void free(void* ptr);

} // extern "C"

using SkScalar = float;
using SkColor = std::uint32_t;
using SkAlpha = std::uint8_t;
using SkGlyphID = std::uint16_t;
using SkUnichar = std::int32_t;

constexpr inline SkColor SkColorSetARGB(std::uint32_t a, std::uint32_t r, std::uint32_t g, std::uint32_t b) {
    return ((a & 0xFFu) << 24) | ((r & 0xFFu) << 16) | ((g & 0xFFu) << 8) | (b & 0xFFu);
}
constexpr inline SkColor SkColorSetRGB(std::uint32_t r, std::uint32_t g, std::uint32_t b) {
    return SkColorSetARGB(0xFFu, r, g, b);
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
            reset(other.fPtr);
            if (fPtr) fPtr->ref();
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

private:
    T* fPtr;
};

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
    kMultiply = 24,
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

enum class SkPathDirection : int {
    kCW = 0,
    kCCW = 1,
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

class SkColorSpace : public SkRefCnt {
public:
    static sk_sp<SkColorSpace> MakeSRGB() { return sk_make_sp<SkColorSpace>(); }
    static sk_sp<SkColorSpace> MakeSRGBLinear() { return sk_make_sp<SkColorSpace>(); }
};

struct SkPoint {
    SkScalar fX = 0.0f;
    SkScalar fY = 0.0f;
    static constexpr SkPoint Make(SkScalar x, SkScalar y) { return {x, y}; }
    constexpr SkScalar x() const { return fX; }
    constexpr SkScalar y() const { return fY; }
};

struct SkIPoint {
    std::int32_t fX = 0;
    std::int32_t fY = 0;
    static constexpr SkIPoint Make(std::int32_t x, std::int32_t y) { return {x, y}; }
};

struct SkSize {
    SkScalar fWidth = 0.0f;
    SkScalar fHeight = 0.0f;
    static constexpr SkSize Make(SkScalar w, SkScalar h) { return {w, h}; }
    constexpr SkScalar width() const { return fWidth; }
    constexpr SkScalar height() const { return fHeight; }
};

struct SkISize {
    std::int32_t fWidth = 0;
    std::int32_t fHeight = 0;
    static constexpr SkISize Make(std::int32_t w, std::int32_t h) { return {w, h}; }
    constexpr std::int32_t width() const { return fWidth; }
    constexpr std::int32_t height() const { return fHeight; }
};

struct SkIRect {
    std::int32_t fLeft = 0;
    std::int32_t fTop = 0;
    std::int32_t fRight = 0;
    std::int32_t fBottom = 0;

    static constexpr SkIRect MakeLTRB(std::int32_t l, std::int32_t t, std::int32_t r, std::int32_t b) {
        return {l, t, r, b};
    }
    static constexpr SkIRect MakeXYWH(std::int32_t x, std::int32_t y, std::int32_t w, std::int32_t h) {
        return {x, y, x + w, y + h};
    }
    static constexpr SkIRect MakeWH(std::int32_t w, std::int32_t h) { return {0, 0, w, h}; }
    constexpr std::int32_t x() const { return fLeft; }
    constexpr std::int32_t y() const { return fTop; }
    constexpr std::int32_t left() const { return fLeft; }
    constexpr std::int32_t top() const { return fTop; }
    constexpr std::int32_t right() const { return fRight; }
    constexpr std::int32_t bottom() const { return fBottom; }
    constexpr std::int32_t width() const { return fRight - fLeft; }
    constexpr std::int32_t height() const { return fBottom - fTop; }
    constexpr bool isEmpty() const { return fLeft >= fRight || fTop >= fBottom; }
};

struct SkRect {
    SkScalar fLeft = 0.0f;
    SkScalar fTop = 0.0f;
    SkScalar fRight = 0.0f;
    SkScalar fBottom = 0.0f;

    static constexpr SkRect MakeLTRB(SkScalar l, SkScalar t, SkScalar r, SkScalar b) {
        return {l, t, r, b};
    }
    static constexpr SkRect MakeXYWH(SkScalar x, SkScalar y, SkScalar w, SkScalar h) {
        return {x, y, x + w, y + h};
    }
    static constexpr SkRect MakeWH(SkScalar w, SkScalar h) { return {0.0f, 0.0f, w, h}; }
    static constexpr SkRect Make(const SkIRect& ir) {
        return {
            static_cast<SkScalar>(ir.fLeft),
            static_cast<SkScalar>(ir.fTop),
            static_cast<SkScalar>(ir.fRight),
            static_cast<SkScalar>(ir.fBottom),
        };
    }
    constexpr SkScalar x() const { return fLeft; }
    constexpr SkScalar y() const { return fTop; }
    constexpr SkScalar left() const { return fLeft; }
    constexpr SkScalar top() const { return fTop; }
    constexpr SkScalar right() const { return fRight; }
    constexpr SkScalar bottom() const { return fBottom; }
    constexpr SkScalar width() const { return fRight - fLeft; }
    constexpr SkScalar height() const { return fBottom - fTop; }
    constexpr bool isEmpty() const { return fLeft >= fRight || fTop >= fBottom; }
};

class SkRRect {
public:
    SkRRect() = default;
    static SkRRect MakeRectXY(const SkRect& rect, SkScalar xRad, SkScalar yRad) {
        SkRRect rr;
        rr.fRect = rect;
        rr.fRx = xRad;
        rr.fRy = yRad;
        return rr;
    }
    void setRectXY(const SkRect& rect, SkScalar xRad, SkScalar yRad) {
        fRect = rect;
        fRx = xRad;
        fRy = yRad;
    }
    void setNinePatch(const SkRect& rect, SkScalar lRad, SkScalar tRad, SkScalar rRad, SkScalar bRad) {
        fRect = rect;
        fRx = 0.5f * (lRad + rRad);
        fRy = 0.5f * (tRad + bRad);
    }
    const SkRect& rect() const { return fRect; }
    SkScalar rx() const { return fRx; }
    SkScalar ry() const { return fRy; }

private:
    SkRect fRect{};
    SkScalar fRx = 0.0f;
    SkScalar fRy = 0.0f;
};

class SkMatrix {
public:
    SkMatrix() { setIdentity(); }

    static SkMatrix I() { return SkMatrix(); }
    static SkMatrix Translate(SkScalar dx, SkScalar dy) {
        SkMatrix m;
        m.fMat[2] = dx;
        m.fMat[5] = dy;
        return m;
    }
    static SkMatrix Scale(SkScalar sx, SkScalar sy) {
        SkMatrix m;
        m.fMat[0] = sx;
        m.fMat[4] = sy;
        return m;
    }
    static SkMatrix MakeAll(
        SkScalar scaleX, SkScalar skewX, SkScalar transX,
        SkScalar skewY, SkScalar scaleY, SkScalar transY,
        SkScalar pers0 = 0.0f, SkScalar pers1 = 0.0f, SkScalar pers2 = 1.0f) {
        SkMatrix m;
        m.setAll(scaleX, skewX, transX, skewY, scaleY, transY, pers0, pers1, pers2);
        return m;
    }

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

    SkScalar get(int idx) const { return (idx >= 0 && idx < 9) ? fMat[idx] : 0.0f; }
    const float* data9() const { return fMat; }
    float* mutableData9() { return fMat; }

private:
    float fMat[9]{};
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
    SkColorType colorType() const { return fColorType; }
    SkAlphaType alphaType() const { return fAlphaType; }
    std::size_t bytesPerPixel() const { return fColorType == kAlpha_8_SkColorType ? 1u : 4u; }
    std::size_t minRowBytes() const { return static_cast<std::size_t>(fWidth > 0 ? fWidth : 0) * bytesPerPixel(); }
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

class SkShader : public SkRefCnt {
public:
    explicit SkShader(MindSkShader* handle) : fHandle(handle) {}
    ~SkShader() override {
        if (fHandle) {
            mind_skia_shader_destroy(fHandle);
        }
    }
    const MindSkShader* raw() const { return fHandle; }

private:
    MindSkShader* fHandle = nullptr;
};

class SkGradientShader {
public:
    static sk_sp<SkShader> MakeLinear(
        const SkPoint pts[2],
        const SkColor colors[],
        const SkScalar pos[],
        int count,
        SkTileMode mode) {
        if (!pts || !colors || count <= 0) return nullptr;
        MindSkShader* h = mind_skia_shader_linear_create(
            pts[0].fX, pts[0].fY, pts[1].fX, pts[1].fY,
            colors, pos, static_cast<std::size_t>(count),
            static_cast<std::uint32_t>(mode));
        return h ? sk_make_sp<SkShader>(h) : nullptr;
    }

    static sk_sp<SkShader> MakeRadial(
        const SkPoint& center,
        SkScalar radius,
        const SkColor colors[],
        const SkScalar pos[],
        int count,
        SkTileMode mode) {
        if (!colors || count <= 0) return nullptr;
        MindSkShader* h = mind_skia_shader_radial_create(
            center.fX, center.fY, radius,
            colors, pos, static_cast<std::size_t>(count),
            static_cast<std::uint32_t>(mode));
        return h ? sk_make_sp<SkShader>(h) : nullptr;
    }
};

class SkBlender : public SkRefCnt {
public:
    explicit SkBlender(SkBlendMode mode) : fMode(mode) {}
    static sk_sp<SkBlender> Mode(SkBlendMode mode) { return sk_make_sp<SkBlender>(mode); }
    SkBlendMode mode() const { return fMode; }

private:
    SkBlendMode fMode;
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

class SkImageFilter : public SkRefCnt {
public:
    explicit SkImageFilter(SkScalar sigma = 0.0f) : fSigma(sigma) {}
    SkScalar sigma() const { return fSigma; }

private:
    SkScalar fSigma = 0.0f;
};

class SkImageFilters {
public:
    static sk_sp<SkImageFilter> Blur(SkScalar sigmaX, SkScalar sigmaY, sk_sp<SkImageFilter> = nullptr) {
        return sk_make_sp<SkImageFilter>(0.5f * (sigmaX + sigmaY));
    }
};

class SkColorFilter : public SkRefCnt {};
class SkPathEffect : public SkRefCnt {};

class SkDashPathEffect {
public:
    static sk_sp<SkPathEffect> Make(const SkScalar[], int, SkScalar) { return sk_make_sp<SkPathEffect>(); }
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
    explicit SkPaint(const SkColor4f& c) { setColor4f(c); }

    void setColor(SkColor c) {
        fColor = c;
        fAlpha = static_cast<std::uint8_t>(SkColorGetA(c));
    }
    void setColor4f(const SkColor4f& c, SkColorSpace* = nullptr) { setColor(c.toSkColor()); }
    SkColor getColor() const { return fColor; }

    void setAlphaf(float a) {
        float c = a < 0.0f ? 0.0f : (a > 1.0f ? 1.0f : a);
        fAlpha = static_cast<std::uint8_t>(c * 255.0f + 0.5f);
    }
    void setAlpha(std::uint8_t a) { fAlpha = a; }
    std::uint8_t getAlpha() const { return fAlpha; }

    void setAntiAlias(bool aa) { fAntiAlias = aa; }
    bool isAntiAlias() const { return fAntiAlias; }

    void setStyle(Style s) { fStyle = s; }
    Style getStyle() const { return fStyle; }

    void setStrokeWidth(SkScalar w) { fStrokeWidth = w; }
    SkScalar getStrokeWidth() const { return fStrokeWidth; }

    void setStrokeMiter(SkScalar m) { fStrokeMiter = m; }
    void setStrokeCap(Cap c) { fCap = c; }
    void setStrokeJoin(Join j) { fJoin = j; }

    void setBlendMode(SkBlendMode mode) { fBlendMode = mode; }
    SkBlendMode getBlendMode_or(SkBlendMode fallback) const {
        return fBlender ? fBlender->mode() : fBlendMode;
    }
    void setBlender(sk_sp<SkBlender> b) {
        if (b) fBlendMode = b->mode();
        fBlender = std::move(b);
    }

    void setShader(sk_sp<SkShader> s) { fShader = std::move(s); }
    void setMaskFilter(sk_sp<SkMaskFilter> mf) { fMaskFilter = std::move(mf); }
    void setImageFilter(sk_sp<SkImageFilter> imf) { fImageFilter = std::move(imf); }
    void setColorFilter(sk_sp<SkColorFilter> cf) { fColorFilter = std::move(cf); }
    void setPathEffect(sk_sp<SkPathEffect> pe) { fPathEffect = std::move(pe); }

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
    SkPath() : fHandle(mind_skia_path_create(0)) {}
    explicit SkPath(SkPathFillType ft)
        : fHandle(mind_skia_path_create(ft == SkPathFillType::kEvenOdd ? 1u : 0u)), fFillType(ft) {}

    SkPath(const SkPath& other)
        : fHandle(mind_skia_path_clone(other.fHandle)), fFillType(other.fFillType) {}

    SkPath(SkPath&& other) noexcept : fHandle(other.fHandle), fFillType(other.fFillType) {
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
        }
        return *this;
    }

    SkPath& operator=(SkPath&& other) noexcept {
        if (this != &other) {
            if (fHandle) mind_skia_path_destroy(fHandle);
            fHandle = other.fHandle;
            fFillType = other.fFillType;
            other.fHandle = nullptr;
        }
        return *this;
    }

    void setFillType(SkPathFillType ft) {
        fFillType = ft;
        mind_skia_path_set_fill_type(fHandle, ft == SkPathFillType::kEvenOdd ? 1u : 0u);
    }
    SkPathFillType getFillType() const { return fFillType; }

    void reset() { mind_skia_path_reset(fHandle); }
    bool isEmpty() const { return mind_skia_path_is_empty(fHandle) != 0; }

    SkPath& moveTo(SkScalar x, SkScalar y) {
        mind_skia_path_move_to(fHandle, x, y);
        return *this;
    }
    SkPath& moveTo(const SkPoint& p) { return moveTo(p.fX, p.fY); }

    SkPath& lineTo(SkScalar x, SkScalar y) {
        mind_skia_path_line_to(fHandle, x, y);
        return *this;
    }
    SkPath& lineTo(const SkPoint& p) { return lineTo(p.fX, p.fY); }

    SkPath& quadTo(SkScalar cx, SkScalar cy, SkScalar x, SkScalar y) {
        mind_skia_path_quad_to(fHandle, cx, cy, x, y);
        return *this;
    }
    SkPath& conicTo(SkScalar cx, SkScalar cy, SkScalar x, SkScalar y, SkScalar w) {
        mind_skia_path_conic_to(fHandle, cx, cy, x, y, w);
        return *this;
    }
    SkPath& cubicTo(SkScalar c1x, SkScalar c1y, SkScalar c2x, SkScalar c2y, SkScalar x, SkScalar y) {
        mind_skia_path_cubic_to(fHandle, c1x, c1y, c2x, c2y, x, y);
        return *this;
    }
    SkPath& close() {
        mind_skia_path_close(fHandle);
        return *this;
    }
    SkPath& addRect(const SkRect& r, SkPathDirection = SkPathDirection::kCW) {
        mind_skia_path_add_rect(fHandle, r.fLeft, r.fTop, r.fRight, r.fBottom);
        return *this;
    }
    SkPath& addOval(const SkRect& r, SkPathDirection = SkPathDirection::kCW) {
        mind_skia_path_add_oval(fHandle, r.fLeft, r.fTop, r.fRight, r.fBottom);
        return *this;
    }
    SkPath& addCircle(SkScalar cx, SkScalar cy, SkScalar radius, SkPathDirection = SkPathDirection::kCW) {
        mind_skia_path_add_oval(fHandle, cx - radius, cy - radius, cx + radius, cy + radius);
        return *this;
    }
    SkPath& addRRect(const SkRRect& rr, SkPathDirection = SkPathDirection::kCW) {
        const SkRect& r = rr.rect();
        mind_skia_path_add_rrect(fHandle, r.fLeft, r.fTop, r.fRight, r.fBottom, rr.rx(), rr.ry());
        return *this;
    }

    const MindSkPath* raw() const { return fHandle; }

private:
    MindSkPath* fHandle = nullptr;
    SkPathFillType fFillType = SkPathFillType::kWinding;
};

class SkPathBuilder {
public:
    SkPathBuilder() = default;
    explicit SkPathBuilder(SkPathFillType ft) : fPath(ft) {}

    SkPathBuilder& setFillType(SkPathFillType ft) { fPath.setFillType(ft); return *this; }
    SkPathBuilder& moveTo(SkScalar x, SkScalar y) { fPath.moveTo(x, y); return *this; }
    SkPathBuilder& lineTo(SkScalar x, SkScalar y) { fPath.lineTo(x, y); return *this; }
    SkPathBuilder& quadTo(SkScalar cx, SkScalar cy, SkScalar x, SkScalar y) { fPath.quadTo(cx, cy, x, y); return *this; }
    SkPathBuilder& conicTo(SkScalar cx, SkScalar cy, SkScalar x, SkScalar y, SkScalar w) { fPath.conicTo(cx, cy, x, y, w); return *this; }
    SkPathBuilder& cubicTo(SkScalar c1x, SkScalar c1y, SkScalar c2x, SkScalar c2y, SkScalar x, SkScalar y) {
        fPath.cubicTo(c1x, c1y, c2x, c2y, x, y);
        return *this;
    }
    SkPathBuilder& close() { fPath.close(); return *this; }
    SkPathBuilder& addRect(const SkRect& r) { fPath.addRect(r); return *this; }
    SkPathBuilder& addOval(const SkRect& r) { fPath.addOval(r); return *this; }
    SkPathBuilder& addRRect(const SkRRect& rr) { fPath.addRRect(rr); return *this; }

    SkPath detach() {
        SkPath out = std::move(fPath);
        fPath = SkPath();
        return out;
    }
    SkPath snapshot() const { return fPath; }

private:
    SkPath fPath;
};

class SkData : public SkRefCnt {
public:
    static sk_sp<SkData> MakeWithCopy(const void* data, std::size_t length) {
        auto* buf = static_cast<std::uint8_t*>(malloc(length > 0 ? length : 1));
        if (buf && data && length > 0) {
            std::memcpy(buf, data, length);
        }
        return sk_sp<SkData>(new SkData(buf, length));
    }
    ~SkData() override {
        if (fBytes) free(fBytes);
    }
    const void* data() const { return fBytes; }
    const std::uint8_t* bytes() const { return fBytes; }
    std::size_t size() const { return fSize; }

private:
    SkData(std::uint8_t* b, std::size_t n) : fBytes(b), fSize(n) {}
    std::uint8_t* fBytes = nullptr;
    std::size_t fSize = 0;
};

class SkPixmap {
public:
    SkPixmap() = default;
    SkPixmap(const SkImageInfo& info, const void* addr, std::size_t rowBytes)
        : fInfo(info), fPixels(addr), fRowBytes(rowBytes) {}

    const SkImageInfo& info() const { return fInfo; }
    const void* addr() const { return fPixels; }
    std::size_t rowBytes() const { return fRowBytes; }
    int width() const { return fInfo.width(); }
    int height() const { return fInfo.height(); }

private:
    SkImageInfo fInfo{};
    const void* fPixels = nullptr;
    std::size_t fRowBytes = 0;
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

    const SkImageInfo& info() const { return fInfo; }
    void* getPixels() const { return fPixels; }
    std::size_t rowBytes() const { return fRowBytes; }
    int width() const { return fInfo.width(); }
    int height() const { return fInfo.height(); }
    SkPixmap pixmap() const { return SkPixmap(fInfo, fPixels, fRowBytes); }

private:
    SkImageInfo fInfo{};
    void* fPixels = nullptr;
    std::uint8_t* fOwnedPixels = nullptr;
    std::size_t fRowBytes = 0;
};

class SkImage : public SkRefCnt {
public:
    explicit SkImage(MindSkImage* handle) : fHandle(handle) {}
    ~SkImage() override {
        if (fHandle) mind_skia_image_destroy(fHandle);
    }
    int width() const { return mind_skia_image_width(fHandle); }
    int height() const { return mind_skia_image_height(fHandle); }
    const MindSkImage* raw() const { return fHandle; }

private:
    MindSkImage* fHandle = nullptr;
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
    return h ? sk_make_sp<SkImage>(h) : nullptr;
}
inline sk_sp<SkImage> RasterFromBitmap(const SkBitmap& bm) {
    return RasterFromPixmapCopy(bm.pixmap());
}
} // namespace SkImages

class SkTypeface : public SkRefCnt {
public:
    static sk_sp<SkTypeface> MakeEmpty() { return sk_make_sp<SkTypeface>(); }
};

class SkFontMgr : public SkRefCnt {
public:
    static sk_sp<SkFontMgr> RefEmpty() { return sk_make_sp<SkFontMgr>(); }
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
    SkFont() = default;
    explicit SkFont(sk_sp<SkTypeface> tf, SkScalar size = 12.0f)
        : fTypeface(std::move(tf)), fSize(size) {}

    void setSize(SkScalar s) { fSize = s; }
    SkScalar getSize() const { return fSize; }
    SkScalar getMetrics(SkFontMetrics* m) const {
        if (m) {
            SkScalar sc = fSize / 12.0f;
            m->fTop = -12.0f * sc;
            m->fAscent = -10.0f * sc;
            m->fDescent = 3.0f * sc;
            m->fBottom = 4.0f * sc;
            m->fLeading = 1.0f * sc;
        }
        return fSize * 1.15f;
    }

private:
    sk_sp<SkTypeface> fTypeface;
    SkScalar fSize = 12.0f;
};

class SkSurfaceProps {
public:
    SkSurfaceProps() = default;
    SkSurfaceProps(std::uint32_t, int) {}
};

class SkCanvas {
public:
    enum SrcRectConstraint : int {
        kStrict_SrcRectConstraint = 0,
        kFast_SrcRectConstraint = 1,
    };

    explicit SkCanvas(MindSkSurface* surf) : fSurface(surf) {}

    int save() { return mind_skia_canvas_save(fSurface); }
    int saveLayer(const SkRect*, const SkPaint* paint) {
        if (!paint) return mind_skia_canvas_save_layer(fSurface, nullptr);
        MindSkPaintDesc d = paint->toDesc();
        return mind_skia_canvas_save_layer(fSurface, &d);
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
    void concat(const SkMatrix& matrix) { mind_skia_canvas_concat(fSurface, matrix.data9()); }
    void setMatrix(const SkMatrix& matrix) { mind_skia_canvas_set_matrix(fSurface, matrix.data9()); }
    SkMatrix getTotalMatrix() const {
        SkMatrix m;
        mind_skia_canvas_get_matrix(fSurface, m.mutableData9());
        return m;
    }

    void clipRect(const SkRect& rect, SkClipOp, bool doAntiAlias = false) {
        mind_skia_canvas_clip_rect(fSurface, rect.fLeft, rect.fTop, rect.fRight, rect.fBottom, doAntiAlias ? 1 : 0);
    }
    void clipRect(const SkRect& rect, bool doAntiAlias = false) {
        mind_skia_canvas_clip_rect(fSurface, rect.fLeft, rect.fTop, rect.fRight, rect.fBottom, doAntiAlias ? 1 : 0);
    }
    void clipPath(const SkPath& path, SkClipOp, bool doAntiAlias = false) {
        mind_skia_canvas_clip_path(fSurface, path.raw(), doAntiAlias ? 1 : 0);
    }
    void clipPath(const SkPath& path, bool doAntiAlias = false) {
        mind_skia_canvas_clip_path(fSurface, path.raw(), doAntiAlias ? 1 : 0);
    }

    void drawPaint(const SkPaint& paint) {
        MindSkPaintDesc d = paint.toDesc();
        mind_skia_canvas_draw_paint(fSurface, &d);
    }
    void drawRect(const SkRect& rect, const SkPaint& paint) {
        MindSkPaintDesc d = paint.toDesc();
        mind_skia_canvas_draw_rect(fSurface, rect.fLeft, rect.fTop, rect.fRight, rect.fBottom, &d);
    }
    void drawRRect(const SkRRect& rrect, const SkPaint& paint) {
        MindSkPaintDesc d = paint.toDesc();
        const SkRect& r = rrect.rect();
        mind_skia_canvas_draw_rrect(fSurface, r.fLeft, r.fTop, r.fRight, r.fBottom, rrect.rx(), rrect.ry(), &d);
    }
    void drawOval(const SkRect& oval, const SkPaint& paint) {
        MindSkPaintDesc d = paint.toDesc();
        mind_skia_canvas_draw_oval(fSurface, oval.fLeft, oval.fTop, oval.fRight, oval.fBottom, &d);
    }
    void drawCircle(SkScalar cx, SkScalar cy, SkScalar radius, const SkPaint& paint) {
        drawOval(SkRect::MakeLTRB(cx - radius, cy - radius, cx + radius, cy + radius), paint);
    }
    void drawLine(SkScalar x0, SkScalar y0, SkScalar x1, SkScalar y1, const SkPaint& paint) {
        MindSkPaintDesc d = paint.toDesc();
        mind_skia_canvas_draw_line(fSurface, x0, y0, x1, y1, &d);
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
    void drawSimpleText(
        const void* text,
        std::size_t byteLength,
        SkTextEncoding encoding,
        SkScalar x,
        SkScalar y,
        const SkFont& font,
        const SkPaint& paint) {
        if (!text || byteLength == 0 || encoding != SkTextEncoding::kUTF8) return;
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

private:
    MindSkSurface* fSurface = nullptr;
};

class SkSurface : public SkRefCnt {
public:
    SkSurface(MindSkSurface* handle, const SkImageInfo& info, void* externalPixels = nullptr, std::size_t externalRowBytes = 0)
        : fHandle(handle),
          fCanvas(handle),
          fInfo(info),
          fExternalPixels(static_cast<std::uint8_t*>(externalPixels)),
          fExternalRowBytes(externalRowBytes) {}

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

    void flushAndSubmit() {
        if (fExternalPixels && fHandle) {
            std::size_t total = fExternalRowBytes * static_cast<std::size_t>(height());
            mind_skia_surface_read_pixels(fHandle, fExternalPixels, fExternalRowBytes, total);
        }
    }

    bool readPixels(const SkImageInfo& dstInfo, void* dstPixels, std::size_t dstRowBytes, int srcX = 0, int srcY = 0) {
        (void)dstInfo;
        (void)srcX;
        (void)srcY;
        if (!dstPixels || !fHandle) return false;
        std::size_t total = dstRowBytes * static_cast<std::size_t>(height());
        return mind_skia_surface_read_pixels(
                   fHandle, static_cast<std::uint8_t*>(dstPixels), dstRowBytes, total) != 0;
    }

    bool readPixels(const SkPixmap& dst, int srcX = 0, int srcY = 0) {
        return readPixels(dst.info(), const_cast<void*>(dst.addr()), dst.rowBytes(), srcX, srcY);
    }

    sk_sp<SkImage> makeImageSnapshot() {
        flushAndSubmit();
        MindSkImage* img = mind_skia_surface_snapshot(fHandle);
        return img ? sk_make_sp<SkImage>(img) : nullptr;
    }

private:
    MindSkSurface* fHandle = nullptr;
    SkCanvas fCanvas;
    SkImageInfo fInfo{};
    std::uint8_t* fExternalPixels = nullptr;
    std::size_t fExternalRowBytes = 0;
};

namespace SkSurfaces {
inline sk_sp<SkSurface> Raster(const SkImageInfo& info, std::size_t rowBytes = 0, const SkSurfaceProps* = nullptr) {
    (void)rowBytes;
    MindSkSurface* h = mind_skia_surface_create(
        info.width(),
        info.height(),
        static_cast<std::uint32_t>(info.colorType()),
        static_cast<std::uint32_t>(info.alphaType()));
    return h ? sk_make_sp<SkSurface>(h, info) : nullptr;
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
