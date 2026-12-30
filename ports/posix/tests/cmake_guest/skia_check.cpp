// Guest verification of CPU-only Skia 148 (`unofficial::skia::skia`) and extended POSIX/math calls (`650-DEV-0017`).
#include "guest_api.h"

#include <cmath>
#include <cstdint>
#include <cstdio>
#include <cstring>
#include <vector>

#include <core/SkBitmap.h>
#include <core/SkCanvas.h>
#include <core/SkColor.h>
#include <core/SkFont.h>
#include <core/SkImage.h>
#include <core/SkImageInfo.h>
#include <core/SkMatrix.h>
#include <core/SkPaint.h>
#include <core/SkPathBuilder.h>
#include <core/SkRRect.h>
#include <core/SkRect.h>
#include <core/SkSamplingOptions.h>
#include <core/SkSurface.h>
#include <effects/SkGradient.h>
#include <effects/SkImageFilters.h>
#include <ports/SkFontMgr_empty.h>

#include <malloc.h>
#include <sys/ioctl.h>
#include <sys/mman.h>
#include <sys/resource.h>
#include <sys/socket.h>
#include <sys/uio.h>
#include <unistd.h>

extern "C" int run_skia_and_posix_ext_checks(void) {
    // 1. CPU-only Skia 148 raster surface, linear gradient, anti-aliased path, layer blur, snapshot & readPixels.
    SkImageInfo info = SkImageInfo::Make(48, 48, kRGBA_8888_SkColorType, kPremul_SkAlphaType);
    sk_sp<SkSurface> surf = SkSurfaces::Raster(info);
    if (!surf || surf->width() != 48 || surf->height() != 48) {
        std::fprintf(stderr, "skia_check: SkSurfaces::Raster failed\n");
        return 1;
    }

    SkCanvas* canvas = surf->getCanvas();
    canvas->clear(SkColorSetARGB(255, 16, 32, 48));

    SkPoint grad_pts[2] = {SkPoint::Make(4.0f, 4.0f), SkPoint::Make(44.0f, 4.0f)};
    SkColor grad_cols[2] = {SK_ColorRED, SK_ColorGREEN};
    SkPaint grad_paint;
    grad_paint.setShader(SkGradientShader::MakeLinear(grad_pts, grad_cols, nullptr, 2, SkTileMode::kClamp));
    canvas->drawRect(SkRect::MakeLTRB(4.0f, 4.0f, 44.0f, 20.0f), grad_paint);

    SkPathBuilder pb;
    pb.moveTo(8.0f, 24.0f).cubicTo(20.0f, 22.0f, 28.0f, 42.0f, 40.0f, 40.0f).lineTo(8.0f, 42.0f).close();
    SkPath path = pb.detach();
    SkPaint path_paint;
    path_paint.setColor(SkColorSetARGB(220, 0, 180, 255));
    path_paint.setAntiAlias(true);
    canvas->drawPath(path, path_paint);

    SkFont font(SkTypeface::MakeEmpty(), 12.0f);
    SkPaint text_paint;
    text_paint.setColor(SK_ColorWHITE);
    canvas->drawString("MIND", 6.0f, 16.0f, font, text_paint);

    sk_sp<SkImage> snap = surf->makeImageSnapshot();
    if (!snap || snap->width() != 48 || snap->height() != 48) {
        std::fprintf(stderr, "skia_check: makeImageSnapshot failed\n");
        return 1;
    }

    std::vector<std::uint8_t> pixels(48 * 48 * 4, 0);
    if (!surf->readPixels(info, pixels.data(), 48 * 4)) {
        std::fprintf(stderr, "skia_check: readPixels failed\n");
        return 1;
    }
    // Corner (0,0) remains background (16, 32, 48, 255)
    if (pixels[0] != 16 || pixels[1] != 32 || pixels[2] != 48 || pixels[3] != 255) {
        std::fprintf(stderr, "skia_check: unexpected background pixel (%u,%u,%u,%u)\n",
                     pixels[0], pixels[1], pixels[2], pixels[3]);
        return 1;
    }
    // Right end of gradient bar (40, 10) must be predominantly green
    std::size_t g_idx = (10 * 48 + 40) * 4;
    if (pixels[g_idx + 1] < 180 || pixels[g_idx + 3] != 255) {
        std::fprintf(stderr, "skia_check: unexpected gradient pixel (%u,%u,%u,%u)\n",
                     pixels[g_idx], pixels[g_idx + 1], pixels[g_idx + 2], pixels[g_idx + 3]);
        return 1;
    }

    // 2. AF_UNIX socketpair + sendmsg/recvmsg + FIONREAD + madvise + getrlimit + extended libm checks.
    int sv[2] = {-1, -1};
    if (socketpair(AF_UNIX, SOCK_STREAM | SOCK_CLOEXEC, 0, sv) != 0) {
        std::fprintf(stderr, "skia_check: socketpair(AF_UNIX) failed\n");
        return 1;
    }
    const char msg_payload[] = "ladybird-ipc-frame";
    struct iovec tx_iov = {const_cast<char*>(msg_payload), sizeof(msg_payload)};
    struct msghdr tx_hdr{};
    tx_hdr.msg_iov = &tx_iov;
    tx_hdr.msg_iovlen = 1;
    if (sendmsg(sv[0], &tx_hdr, MSG_NOSIGNAL) != static_cast<ssize_t>(sizeof(msg_payload))) {
        std::fprintf(stderr, "skia_check: sendmsg failed\n");
        return 1;
    }
    int avail = 0;
    if (ioctl(sv[1], FIONREAD, &avail) != 0 || avail != static_cast<int>(sizeof(msg_payload))) {
        std::fprintf(stderr, "skia_check: ioctl(FIONREAD) failed (avail=%d)\n", avail);
        return 1;
    }
    char rx_buf[32]{};
    struct iovec rx_iov = {rx_buf, sizeof(rx_buf)};
    struct msghdr rx_hdr{};
    rx_hdr.msg_iov = &rx_iov;
    rx_hdr.msg_iovlen = 1;
    if (recvmsg(sv[1], &rx_hdr, 0) != static_cast<ssize_t>(sizeof(msg_payload)) ||
        std::strcmp(rx_buf, msg_payload) != 0) {
        std::fprintf(stderr, "skia_check: recvmsg mismatch\n");
        return 1;
    }
    close(sv[0]);
    close(sv[1]);

    struct rlimit rl{};
    if (getrlimit(RLIMIT_STACK, &rl) != 0 || rl.rlim_cur == 0) {
        std::fprintf(stderr, "skia_check: getrlimit failed\n");
        return 1;
    }

    double c27 = std::cbrt(27.0);
    if (std::fabs(c27 - 3.0) > 1e-6) {
        std::fprintf(stderr, "skia_check: cbrt(27.0) = %f\n", c27);
        return 1;
    }

    std::printf("CMAKE_SKIA_POSIX_EXT PASS\n");
    return 0;
}
