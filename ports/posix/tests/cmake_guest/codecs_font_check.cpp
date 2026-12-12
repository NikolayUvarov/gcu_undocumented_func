// C++23 static-library target built by CMake + Ninja (`650-DEV-0010` & `650-DEV-0011`), discovering
// `EXPAT::EXPAT`, `JPEG::JPEG`, `WebP::webp`, and `Freetype::Freetype` strictly from `${MIND_SYSROOT_DIR}`
// and verifying streaming XML + entity-bomb refusal, baseline/progressive JPEG + `setjmp` error recovery,
// lossless VP8L & lossy VP8 WebP, and TrueType/WOFF1 FreeType anti-aliased text rendering saved to PNG.
#include "guest_api.h"

#include <cmath>
#include <cstdint>
#include <cstdio>
#include <cstdlib>
#include <cstring>
#include <expat.h>
#include <ft2build.h>
#include FT_FREETYPE_H
#include FT_OUTLINE_H
#include FT_GLYPH_H
#include <iostream>
#include <jerror.h>
#include <jpeglib.h>
#include <png.h>
#include <setjmp.h>
#include <string>
#include <unistd.h>
#include <vector>
#include <webp/decode.h>
#include <webp/encode.h>
#include <zlib.h>

namespace {

// ---------------------------------------------------------------------------
// 1. Expat 2.6 (`EXPAT::EXPAT`): 7-byte chunked namespaced SAX + suspend/resume + billion-laughs refusal
// ---------------------------------------------------------------------------

struct ExpatTrace {
    XML_Parser parser = nullptr;
    std::vector<std::string> starts;
    std::vector<std::string> ends;
    std::vector<std::string> ns_starts;
    int ns_ends = 0;
    std::string text_accum;
    std::string cdata_accum;
    std::string last_comment;
    std::string pi_target;
    std::string pi_data;
    std::string xlink_href;
    bool in_cdata = false;
    bool suspended_once = false;
};

extern "C" void XMLCALL on_xml_start(void* ud, const XML_Char* name, const XML_Char** atts) {
    auto* tr = static_cast<ExpatTrace*>(ud);
    std::string ename(name);
    tr->starts.push_back(ename);
    for (int i = 0; atts && atts[i] && atts[i + 1]; i += 2) {
        if ( std::strcmp(atts[i], "http://www.w3.org/1999/xlink|href") == 0) {
            tr->xlink_href = atts[i + 1];
        }
    }
    if (!tr->suspended_once && ename == "http://www.w3.org/2000/svg|text") {
        tr->suspended_once = true;
        XML_StopParser(tr->parser, XML_TRUE);
    }
}

extern "C" void XMLCALL on_xml_end(void* ud, const XML_Char* name) {
    auto* tr = static_cast<ExpatTrace*>(ud);
    tr->ends.emplace_back(name);
}

extern "C" void XMLCALL on_xml_chars(void* ud, const XML_Char* s, int len) {
    auto* tr = static_cast<ExpatTrace*>(ud);
    if (len > 0) {
        if (tr->in_cdata) {
            tr->cdata_accum.append(s, static_cast<std::size_t>(len));
        } else {
            tr->text_accum.append(s, static_cast<std::size_t>(len));
        }
    }
}

extern "C" void XMLCALL on_xml_cdata_start(void* ud) {
    static_cast<ExpatTrace*>(ud)->in_cdata = true;
}

extern "C" void XMLCALL on_xml_cdata_end(void* ud) {
    static_cast<ExpatTrace*>(ud)->in_cdata = false;
}

extern "C" void XMLCALL on_xml_comment(void* ud, const XML_Char* data) {
    static_cast<ExpatTrace*>(ud)->last_comment = data ? data : "";
}

extern "C" void XMLCALL on_xml_pi(void* ud, const XML_Char* target, const XML_Char* data) {
    auto* tr = static_cast<ExpatTrace*>(ud);
    tr->pi_target = target ? target : "";
    tr->pi_data = data ? data : "";
}

extern "C" void XMLCALL on_xml_ns_start(void* ud, const XML_Char* prefix, const XML_Char* uri) {
    auto* tr = static_cast<ExpatTrace*>(ud);
    std::string key = prefix ? prefix : "(default)";
    key.push_back('=');
    if (uri) {
        key.append(uri);
    }
    tr->ns_starts.push_back(key);
}

extern "C" void XMLCALL on_xml_ns_end(void* ud, const XML_Char*) {
    static_cast<ExpatTrace*>(ud)->ns_ends += 1;
}

int test_expat_streaming_and_entity_guard() {
    XML_Expat_Version ver = XML_ExpatVersionInfo();
    if (ver.major != 2 || ver.minor != 6 || ver.micro != 3) {
        std::cerr << "unexpected Expat version: " << ver.major << "." << ver.minor << "." << ver.micro << std::endl;
        return 1;
    }

    const char* doc =
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n"
        "<!DOCTYPE svg [\n"
        "  <!ENTITY brand \"MIND &amp; Core\">\n"
        "]>\n"
        "<?style theme=\"dark\"?>\n"
        "<!-- vector scene -->\n"
        "<svg xmlns=\"http://www.w3.org/2000/svg\" xmlns:xlink=\"http://www.w3.org/1999/xlink\" width=\"64\">\n"
        "  <g id=\"layer1\"><text xlink:href=\"#glyph\">&brand; &#x2605;</text>"
        "<script><![CDATA[if (a < b && c > d) { ok(); }]]></script></g>\n"
        "</svg>";
    const std::size_t doc_len = std::strlen(doc);

    XML_Parser parser = XML_ParserCreateNS("UTF-8", '|');
    if (!parser) {
        std::cerr << "XML_ParserCreateNS failed" << std::endl;
        return 1;
    }

    ExpatTrace trace;
    trace.parser = parser;
    XML_SetUserData(parser, &trace);
    if (XML_GetUserData(parser) != &trace) {
        std::cerr << "XML_GetUserData macro/function mismatch" << std::endl;
        XML_ParserFree(parser);
        return 1;
    }

    XML_SetElementHandler(parser, on_xml_start, on_xml_end);
    XML_SetCharacterDataHandler(parser, on_xml_chars);
    XML_SetCdataSectionHandler(parser, on_xml_cdata_start, on_xml_cdata_end);
    XML_SetCommentHandler(parser, on_xml_comment);
    XML_SetProcessingInstructionHandler(parser, on_xml_pi);
    XML_SetNamespaceDeclHandler(parser, on_xml_ns_start, on_xml_ns_end);

    bool saw_suspend = false;
    std::size_t off = 0;
    while (off < doc_len) {
        std::size_t chunk = (doc_len - off > 7) ? 7 : (doc_len - off);
        int is_final = (off + chunk == doc_len) ? 1 : 0;
        void* buf = XML_GetBuffer(parser, static_cast<int>(chunk));
        if (!buf) {
            std::cerr << "XML_GetBuffer returned null" << std::endl;
            XML_ParserFree(parser);
            return 1;
        }
        std::memcpy(buf, doc + off, chunk);
        off += chunk;

        XML_Status st = XML_ParseBuffer(parser, static_cast<int>(chunk), is_final);
        while (st == XML_STATUS_SUSPENDED) {
            saw_suspend = true;
            st = XML_ResumeParser(parser);
        }
        if (st != XML_STATUS_OK) {
            std::cerr << "XML_ParseBuffer failed at off=" << off << ": "
                      << XML_ErrorString(XML_GetErrorCode(parser))
                      << " line=" << XML_GetCurrentLineNumber(parser) << std::endl;
            XML_ParserFree(parser);
            return 1;
        }
    }
    XML_ParserFree(parser);

    if (!saw_suspend || trace.starts.size() != 4 || trace.ends.size() != 4 ||
        trace.starts[0] != "http://www.w3.org/2000/svg|svg" ||
        trace.starts[2] != "http://www.w3.org/2000/svg|text" ||
        trace.xlink_href != "#glyph" ||
        trace.ns_starts.size() != 2 || trace.ns_ends != 2 ||
        trace.pi_target != "style" || trace.pi_data != "theme=\"dark\"" ||
        trace.last_comment != " vector scene " ||
        trace.cdata_accum != "if (a < b && c > d) { ok(); }" ||
        trace.text_accum.find("MIND & Core \xE2\x98\x85") == std::string::npos) {
        std::cerr << "Expat 7-byte streaming trace mismatch (text='" << trace.text_accum
                  << "', href='" << trace.xlink_href << "')" << std::endl;
        return 1;
    }

    // Billion-laughs entity amplification bomb refusal (`XML_ERROR_AMPLIFICATION_LIMIT_BREACH`).
    const char* bomb =
        "<?xml version=\"1.0\"?>"
        "<!DOCTYPE lolz ["
        "  <!ENTITY l0 \"0123456789ABCDEF0123456789ABCDEF0123456789ABCDEF0123456789ABCDEF\">"
        "  <!ENTITY l1 \"&l0;&l0;&l0;&l0;&l0;&l0;&l0;&l0;&l0;&l0;\">"
        "  <!ENTITY l2 \"&l1;&l1;&l1;&l1;&l1;&l1;&l1;&l1;&l1;&l1;\">"
        "  <!ENTITY l3 \"&l2;&l2;&l2;&l2;&l2;&l2;&l2;&l2;&l2;&l2;\">"
        "  <!ENTITY l4 \"&l3;&l3;&l3;&l3;&l3;&l3;&l3;&l3;&l3;&l3;\">"
        "]>"
        "<root>&l4;</root>";
    XML_Parser bp = XML_ParserCreate("UTF-8");
    if (!bp) {
        return 1;
    }
    XML_SetBillionLaughsAttackProtectionActivationThreshold(bp, 4096);
    XML_SetBillionLaughsAttackProtectionMaximumAmplification(bp, 8.0f);
    XML_Status bst = XML_Parse(bp, bomb, static_cast<int>(std::strlen(bomb)), 1);
    XML_Error berr = XML_GetErrorCode(bp);
    XML_ParserFree(bp);
    if (bst != XML_STATUS_ERROR || berr != XML_ERROR_AMPLIFICATION_LIMIT_BREACH) {
        std::cerr << "expected XML_ERROR_AMPLIFICATION_LIMIT_BREACH on entity bomb, got st="
                  << bst << " err=" << berr << std::endl;
        return 1;
    }
    return 0;
}

// ---------------------------------------------------------------------------
// 2. libjpeg (`JPEG::JPEG`): baseline SOF0 + progressive SOF2 + `<setjmp.h>` error recovery
// ---------------------------------------------------------------------------

double compute_rgb_psnr(const uint8_t* a, const uint8_t* b, std::size_t num_samples) {
    double mse = 0.0;
    for (std::size_t i = 0; i < num_samples; ++i) {
        double d = static_cast<double>(a[i]) - static_cast<double>(b[i]);
        mse += d * d;
    }
    mse /= static_cast<double>(num_samples);
    if (mse <= 1e-9) {
        return 99.0;
    }
    return 10.0 * std::log10((255.0 * 255.0) / mse);
}

struct JpegJumpErr {
    jpeg_error_mgr pub;
    jmp_buf env;
};

extern "C" void on_jpeg_fatal(j_common_ptr cinfo) {
    auto* jerr = reinterpret_cast<JpegJumpErr*>(cinfo->err);
    longjmp(jerr->env, 1);
}

int test_jpeg_baseline_progressive_and_setjmp() {
    constexpr unsigned int W = 32;
    constexpr unsigned int H = 24;
    std::vector<uint8_t> src_rgb(W * H * 3);
    for (unsigned int y = 0; y < H; ++y) {
        for (unsigned int x = 0; x < W; ++x) {
            std::size_t off = (static_cast<std::size_t>(y) * W + x) * 3;
            src_rgb[off + 0] = static_cast<uint8_t>((x * 240U) / (W - 1));
            src_rgb[off + 1] = static_cast<uint8_t>((y * 230U) / (H - 1));
            src_rgb[off + 2] = static_cast<uint8_t>(128 + (((static_cast<int>(x) - static_cast<int>(y)) * 3) & 63));
        }
    }

    const char* jpg_path = "/ram/cmk_baseline.jpg";
    ::unlink(jpg_path);

    // A) Baseline (`SOF0`) file encode (`jpeg_stdio_dest`, 4:2:0) + file decode (`jpeg_stdio_src`).
    {
        FILE* wf = std::fopen(jpg_path, "wb");
        if (!wf) {
            std::cerr << "fopen failed for " << jpg_path << std::endl;
            return 1;
        }
        jpeg_compress_struct cinfo{};
        jpeg_error_mgr jerr{};
        cinfo.err = jpeg_std_error(&jerr);
        jpeg_create_compress(&cinfo);
        jpeg_stdio_dest(&cinfo, wf);
        cinfo.image_width = W;
        cinfo.image_height = H;
        cinfo.input_components = 3;
        cinfo.in_color_space = JCS_RGB;
        jpeg_set_defaults(&cinfo);
        jpeg_set_quality(&cinfo, 92, TRUE);
        cinfo.restart_interval = 2;
        jpeg_start_compress(&cinfo, TRUE);
        while (cinfo.next_scanline < cinfo.image_height) {
            JSAMPROW row = src_rgb.data() + static_cast<std::size_t>(cinfo.next_scanline) * W * 3;
            jpeg_write_scanlines(&cinfo, &row, 1);
        }
        jpeg_finish_compress(&cinfo);
        jpeg_destroy_compress(&cinfo);
        std::fclose(wf);

        FILE* rf = std::fopen(jpg_path, "rb");
        if (!rf) {
            return 1;
        }
        jpeg_decompress_struct dinfo{};
        dinfo.err = jpeg_std_error(&jerr);
        jpeg_create_decompress(&dinfo);
        jpeg_stdio_src(&dinfo, rf);
        if (jpeg_read_header(&dinfo, TRUE) != JPEG_HEADER_OK ||
            dinfo.image_width != W || dinfo.image_height != H) {
            std::cerr << "baseline JPEG header mismatch" << std::endl;
            jpeg_destroy_decompress(&dinfo);
            std::fclose(rf);
            return 1;
        }
        dinfo.out_color_space = JCS_RGB;
        jpeg_start_decompress(&dinfo);
        std::vector<uint8_t> dec_rgb(W * H * 3, 0);
        while (dinfo.output_scanline < dinfo.output_height) {
            JSAMPROW row = dec_rgb.data() + static_cast<std::size_t>(dinfo.output_scanline) * W * 3;
            jpeg_read_scanlines(&dinfo, &row, 1);
        }
        jpeg_finish_decompress(&dinfo);
        jpeg_destroy_decompress(&dinfo);
        std::fclose(rf);
        ::unlink(jpg_path);

        double psnr = compute_rgb_psnr(src_rgb.data(), dec_rgb.data(), src_rgb.size());
        if (psnr < 31.0) {
            std::cerr << "baseline JPEG PSNR too low: " << psnr << " dB" << std::endl;
            return 1;
        }
    }

    // B) Progressive (`SOF2`) memory encode (`jpeg_simple_progression` + `jpeg_mem_dest`) & `JCS_EXT_RGBA` decode.
    {
        unsigned char* mem_jpg = nullptr;
        unsigned long mem_len = 0;
        jpeg_compress_struct cinfo{};
        jpeg_error_mgr jerr{};
        cinfo.err = jpeg_std_error(&jerr);
        jpeg_create_compress(&cinfo);
        jpeg_mem_dest(&cinfo, &mem_jpg, &mem_len);
        cinfo.image_width = W;
        cinfo.image_height = H;
        cinfo.input_components = 3;
        cinfo.in_color_space = JCS_RGB;
        jpeg_set_defaults(&cinfo);
        jpeg_set_quality(&cinfo, 94, TRUE);
        jpeg_simple_progression(&cinfo);
        jpeg_start_compress(&cinfo, TRUE);
        while (cinfo.next_scanline < cinfo.image_height) {
            JSAMPROW row = src_rgb.data() + static_cast<std::size_t>(cinfo.next_scanline) * W * 3;
            jpeg_write_scanlines(&cinfo, &row, 1);
        }
        jpeg_finish_compress(&cinfo);
        jpeg_destroy_compress(&cinfo);

        if (!mem_jpg || mem_len < 64) {
            std::free(mem_jpg);
            std::cerr << "progressive jpeg_mem_dest failed" << std::endl;
            return 1;
        }
        bool saw_sof2 = false;
        for (unsigned long i = 0; i + 1 < mem_len; ++i) {
            if (mem_jpg[i] == 0xFF && mem_jpg[i + 1] == 0xC2) {
                saw_sof2 = true;
                break;
            }
        }
        if (!saw_sof2) {
            std::free(mem_jpg);
            std::cerr << "progressive JPEG missing SOF2 marker (0xFFC2)" << std::endl;
            return 1;
        }

        jpeg_decompress_struct dinfo{};
        dinfo.err = jpeg_std_error(&jerr);
        jpeg_create_decompress(&dinfo);
        jpeg_mem_src(&dinfo, mem_jpg, mem_len);
        jpeg_read_header(&dinfo, TRUE);
        dinfo.out_color_space = JCS_EXT_RGBA;
        jpeg_start_decompress(&dinfo);
        if (dinfo.output_components != 4) {
            jpeg_destroy_decompress(&dinfo);
            std::free(mem_jpg);
            return 1;
        }
        std::vector<uint8_t> dec_rgba(W * H * 4, 0);
        while (dinfo.output_scanline < dinfo.output_height) {
            JSAMPROW row = dec_rgba.data() + static_cast<std::size_t>(dinfo.output_scanline) * W * 4;
            jpeg_read_scanlines(&dinfo, &row, 1);
        }
        jpeg_finish_decompress(&dinfo);
        jpeg_destroy_decompress(&dinfo);
        std::free(mem_jpg);

        std::vector<uint8_t> dec_rgb(W * H * 3);
        for (std::size_t p = 0; p < W * H; ++p) {
            if (dec_rgba[p * 4 + 3] != 0xFF) {
                std::cerr << "JCS_EXT_RGBA alpha != 0xFF" << std::endl;
                return 1;
            }
            dec_rgb[p * 3 + 0] = dec_rgba[p * 4 + 0];
            dec_rgb[p * 3 + 1] = dec_rgba[p * 4 + 1];
            dec_rgb[p * 3 + 2] = dec_rgba[p * 4 + 2];
        }
        double psnr = compute_rgb_psnr(src_rgb.data(), dec_rgb.data(), src_rgb.size());
        if (psnr < 31.0) {
            std::cerr << "progressive SOF2 JPEG PSNR too low: " << psnr << " dB" << std::endl;
            return 1;
        }
    }

    // C) Corrupt JPEG `<setjmp.h>` error_exit recovery.
    {
        const unsigned char bad_jpeg[10] = { 0xFF, 0xD8, 0xFF, 0xC0, 0x00, 0x11, 0x08, 0x00, 0x00, 0xFF };
        jpeg_decompress_struct dinfo{};
        JpegJumpErr jerr{};
        dinfo.err = jpeg_std_error(&jerr.pub);
        jerr.pub.error_exit = on_jpeg_fatal;

        volatile int caught = 0;
        if (setjmp(jerr.env) != 0) {
            caught = 1;
        } else {
            jpeg_create_decompress(&dinfo);
            jpeg_mem_src(&dinfo, bad_jpeg, sizeof(bad_jpeg));
            jpeg_read_header(&dinfo, TRUE);
            jpeg_start_decompress(&dinfo);
        }
        jpeg_destroy_decompress(&dinfo);
        if (caught != 1) {
            std::cerr << "corrupt JPEG did not jump via custom error_exit" << std::endl;
            return 1;
        }
    }
    return 0;
}

// ---------------------------------------------------------------------------
// 3. libwebp (`WebP::webp`): lossless VP8L bit-exact RGBA/BGRA + lossy intra VP8 RGB
// ---------------------------------------------------------------------------

int test_webp_lossless_vp8l_and_lossy_vp8() {
    if (WebPGetDecoderVersion() != 0x010400 || WebPGetEncoderVersion() != 0x010400) {
        std::cerr << "unexpected libwebp version" << std::endl;
        return 1;
    }

    // A) Lossless VP8L RGBA round-trip + BGRAInto check.
    constexpr int LW = 28;
    constexpr int LH = 20;
    std::vector<uint8_t> rgba_in(LW * LH * 4);
    for (int y = 0; y < LH; ++y) {
        for (int x = 0; x < LW; ++x) {
            std::size_t off = (static_cast<std::size_t>(y) * LW + x) * 4;
            // Include repeated 4x4 tiles + alpha transparency to exercise LZ77 + prefix codes.
            rgba_in[off + 0] = static_cast<uint8_t>(((x / 2) * 23) & 0xFF);
            rgba_in[off + 1] = static_cast<uint8_t>(((y / 2) * 31 + 17) & 0xFF);
            rgba_in[off + 2] = static_cast<uint8_t>(((x ^ y) * 19) & 0xFF);
            rgba_in[off + 3] = static_cast<uint8_t>(255 - ((x + y) * 4));
        }
    }

    uint8_t* vp8l_data = nullptr;
    std::size_t vp8l_size = WebPEncodeLosslessRGBA(rgba_in.data(), LW, LH, LW * 4, &vp8l_data);
    if (!vp8l_data || vp8l_size < 20) {
        WebPFree(vp8l_data);
        std::cerr << "WebPEncodeLosslessRGBA failed" << std::endl;
        return 1;
    }

    int info_w = 0, info_h = 0;
    WebPBitstreamFeatures feat{};
    if (!WebPGetInfo(vp8l_data, vp8l_size, &info_w, &info_h) || info_w != LW || info_h != LH ||
        WebPGetFeatures(vp8l_data, vp8l_size, &feat) != VP8_STATUS_OK ||
        feat.width != LW || feat.height != LH || feat.has_alpha != 1 || feat.format != 2) {
        WebPFree(vp8l_data);
        std::cerr << "WebPGetFeatures mismatch on lossless VP8L" << std::endl;
        return 1;
    }

    int dec_w = 0, dec_h = 0;
    uint8_t* rgba_out = WebPDecodeRGBA(vp8l_data, vp8l_size, &dec_w, &dec_h);
    if (!rgba_out || dec_w != LW || dec_h != LH ||
        std::memcmp(rgba_out, rgba_in.data(), rgba_in.size()) != 0) {
        WebPFree(rgba_out);
        WebPFree(vp8l_data);
        std::cerr << "VP8L lossless RGBA round-trip was not bit-exact" << std::endl;
        return 1;
    }
    WebPFree(rgba_out);

    std::vector<uint8_t> bgra_buf(LW * LH * 4, 0);
    if (WebPDecodeBGRAInto(vp8l_data, vp8l_size, bgra_buf.data(), bgra_buf.size(), LW * 4) != bgra_buf.data()) {
        WebPFree(vp8l_data);
        std::cerr << "WebPDecodeBGRAInto failed" << std::endl;
        return 1;
    }
    WebPFree(vp8l_data);
    for (std::size_t p = 0; p < LW * LH; ++p) {
        if (bgra_buf[p * 4 + 0] != rgba_in[p * 4 + 2] ||
            bgra_buf[p * 4 + 1] != rgba_in[p * 4 + 1] ||
            bgra_buf[p * 4 + 2] != rgba_in[p * 4 + 0] ||
            bgra_buf[p * 4 + 3] != rgba_in[p * 4 + 3]) {
            std::cerr << "WebPDecodeBGRAInto channel swizzle mismatch" << std::endl;
            return 1;
        }
    }

    // B) Lossy intra VP8 RGB encode/decode round-trip.
    constexpr int VW = 32;
    constexpr int VH = 24;
    std::vector<uint8_t> rgb_in(VW * VH * 3);
    for (int y = 0; y < VH; ++y) {
        for (int x = 0; x < VW; ++x) {
            std::size_t off = (static_cast<std::size_t>(y) * VW + x) * 3;
            rgb_in[off + 0] = static_cast<uint8_t>(40 + (x * 180) / (VW - 1));
            rgb_in[off + 1] = static_cast<uint8_t>(30 + (y * 190) / (VH - 1));
            rgb_in[off + 2] = static_cast<uint8_t>(90 + ((x + y) * 2));
        }
    }

    uint8_t* vp8_data = nullptr;
    std::size_t vp8_size = WebPEncodeRGB(rgb_in.data(), VW, VH, VW * 3, 90.0f, &vp8_data);
    if (!vp8_data || vp8_size < 20) {
        WebPFree(vp8_data);
        std::cerr << "WebPEncodeRGB failed" << std::endl;
        return 1;
    }

    WebPBitstreamFeatures lfeat{};
    if (WebPGetFeatures(vp8_data, vp8_size, &lfeat) != VP8_STATUS_OK ||
        lfeat.width != VW || lfeat.height != VH || lfeat.has_alpha != 0 || lfeat.format != 1) {
        WebPFree(vp8_data);
        std::cerr << "WebPGetFeatures mismatch on lossy VP8" << std::endl;
        return 1;
    }

    int lw = 0, lh = 0;
    uint8_t* rgb_out = WebPDecodeRGB(vp8_data, vp8_size, &lw, &lh);
    WebPFree(vp8_data);
    if (!rgb_out || lw != VW || lh != VH) {
        WebPFree(rgb_out);
        std::cerr << "WebPDecodeRGB failed on intra VP8 stream" << std::endl;
        return 1;
    }
    double psnr = compute_rgb_psnr(rgb_in.data(), rgb_out, rgb_in.size());
    WebPFree(rgb_out);
    if (psnr < 28.0) {
        std::cerr << "lossy VP8 RGB PSNR too low: " << psnr << " dB" << std::endl;
        return 1;
    }
    return 0;
}

// ---------------------------------------------------------------------------
// 4. FreeType 2.13 (`Freetype::Freetype`): minimal `.ttf` + zlib WOFF1 + AA text -> PNG
// ---------------------------------------------------------------------------

void put_u16(std::vector<uint8_t>& b, uint16_t v) {
    b.push_back(static_cast<uint8_t>(v >> 8));
    b.push_back(static_cast<uint8_t>(v & 0xFF));
}

void put_i16(std::vector<uint8_t>& b, int16_t v) {
    put_u16(b, static_cast<uint16_t>(v));
}

void put_u32(std::vector<uint8_t>& b, uint32_t v) {
    b.push_back(static_cast<uint8_t>((v >> 24) & 0xFF));
    b.push_back(static_cast<uint8_t>((v >> 16) & 0xFF));
    b.push_back(static_cast<uint8_t>((v >> 8) & 0xFF));
    b.push_back(static_cast<uint8_t>(v & 0xFF));
}

struct TtfPt {
    int16_t x;
    int16_t y;
    bool on;
};

std::vector<uint8_t> encode_simple_glyf(
    int16_t x_min,
    int16_t y_min,
    int16_t x_max,
    int16_t y_max,
    const std::vector<std::vector<TtfPt>>& contours) {
    std::vector<uint8_t> g;
    put_i16(g, static_cast<int16_t>(contours.size()));
    put_i16(g, x_min);
    put_i16(g, y_min);
    put_i16(g, x_max);
    put_i16(g, y_max);

    std::vector<TtfPt> all;
    for (const auto& c : contours) {
        for (const auto& p : c) {
            all.push_back(p);
        }
        put_u16(g, static_cast<uint16_t>(all.size() - 1));
    }
    put_u16(g, 0); // instructionLength = 0

    for (const auto& p : all) {
        g.push_back(p.on ? 0x01U : 0x00U); // full 16-bit relative deltas for X and Y
    }
    int16_t prev_x = 0;
    for (const auto& p : all) {
        put_i16(g, static_cast<int16_t>(p.x - prev_x));
        prev_x = p.x;
    }
    int16_t prev_y = 0;
    for (const auto& p : all) {
        put_i16(g, static_cast<int16_t>(p.y - prev_y));
        prev_y = p.y;
    }
    while ((g.size() & 3U) != 0) {
        g.push_back(0);
    }
    return g;
}

struct NamedTable {
    uint32_t tag;
    std::vector<uint8_t> data;
};

std::vector<NamedTable> build_mindsans_tables() {
    // 5 glyphs: 0=.notdef, 1='A' (quadratic conic apex + counter hole), 2='V', 3=diaeresis, 4='Ä' (compound 1+3).
    std::vector<uint8_t> g0 = encode_simple_glyf(50, 0, 450, 700, {
        { {50, 0, true}, {50, 700, true}, {450, 700, true}, {450, 0, true} },
    });
    std::vector<uint8_t> gA = encode_simple_glyf(40, 0, 610, 760, {
        {
            {40, 0, true}, {255, 670, true}, {325, 760, false}, {395, 670, true},
            {610, 0, true}, {470, 0, true}, {405, 220, true}, {245, 220, true}, {180, 0, true},
        },
        // Opposite-winding inner counter hole:
        { {275, 340, true}, {375, 340, true}, {325, 530, true} },
    });
    std::vector<uint8_t> gV = encode_simple_glyf(30, 0, 590, 720, {
        {
            {30, 720, true}, {170, 720, true}, {310, 190, true},
            {450, 720, true}, {590, 720, true}, {375, 0, true}, {245, 0, true},
        },
    });
    std::vector<uint8_t> gDots = encode_simple_glyf(150, 640, 500, 760, {
        { {150, 640, true}, {150, 760, true}, {270, 760, true}, {270, 640, true} },
        { {380, 640, true}, {380, 760, true}, {500, 760, true}, {500, 640, true} },
    });
    std::vector<uint8_t> gAUml;
    put_i16(gAUml, -1); // compound glyph
    put_i16(gAUml, 40);
    put_i16(gAUml, 0);
    put_i16(gAUml, 610);
    put_i16(gAUml, 910);
    // Component 0: GID 1 ('A') at (0, 0), MORE_COMPONENTS (0x0020) | ARGS_ARE_XY (0x0002) | WORDS (0x0001)
    put_u16(gAUml, 0x0023);
    put_u16(gAUml, 1);
    put_i16(gAUml, 0);
    put_i16(gAUml, 0);
    // Component 1: GID 3 (diaeresis) at (0, +150), ARGS_ARE_XY (0x0002) | WORDS (0x0001)
    put_u16(gAUml, 0x0003);
    put_u16(gAUml, 3);
    put_i16(gAUml, 0);
    put_i16(gAUml, 150);
    while ((gAUml.size() & 3U) != 0) {
        gAUml.push_back(0);
    }

    std::vector<uint8_t> glyf;
    std::vector<uint8_t> loca;
    const std::vector<uint8_t>* glyphs[5] = { &g0, &gA, &gV, &gDots, &gAUml };
    for (int i = 0; i < 5; ++i) {
        put_u32(loca, static_cast<uint32_t>(glyf.size()));
        glyf.insert(glyf.end(), glyphs[i]->begin(), glyphs[i]->end());
    }
    put_u32(loca, static_cast<uint32_t>(glyf.size()));

    // `head` (54 bytes, long `loca` format = 1)
    std::vector<uint8_t> head;
    put_u32(head, 0x00010000U);
    put_u32(head, 0x00010000U);
    put_u32(head, 0);
    put_u32(head, 0x5F0F3CF5U);
    put_u16(head, 0x000BU);
    put_u16(head, 1000U);
    for (int i = 0; i < 4; ++i) {
        put_u32(head, 0);
    }
    put_i16(head, 30);
    put_i16(head, -200);
    put_i16(head, 610);
    put_i16(head, 910);
    put_u16(head, 0);
    put_u16(head, 8);
    put_i16(head, 2);
    put_i16(head, 1); // indexToLocFormat = 1 (32-bit loca)
    put_i16(head, 0);

    // `maxp` (32 bytes)
    std::vector<uint8_t> maxp;
    put_u32(maxp, 0x00010000U);
    put_u16(maxp, 5U);
    while (maxp.size() < 32) {
        put_u16(maxp, 0);
    }

    // `hhea` (36 bytes)
    std::vector<uint8_t> hhea;
    put_u32(hhea, 0x00010000U);
    put_i16(hhea, 800);
    put_i16(hhea, -200);
    put_i16(hhea, 100);
    put_u16(hhea, 650);
    while (hhea.size() < 34) {
        put_u16(hhea, 0);
    }
    put_u16(hhea, 5U);

    // `hmtx` (5 * 4 = 20 bytes)
    std::vector<uint8_t> hmtx;
    const uint16_t advs[5] = { 500, 650, 620, 0, 650 };
    const int16_t lsbs[5] = { 50, 40, 30, 150, 40 };
    for (int i = 0; i < 5; ++i) {
        put_u16(hmtx, advs[i]);
        put_i16(hmtx, lsbs[i]);
    }

    // `cmap` format 4 mapping U+0041 ('A')->1, U+0056 ('V')->2, U+00C4 ('Ä')->4
    std::vector<uint8_t> cmap;
    put_u16(cmap, 0);
    put_u16(cmap, 1);
    put_u16(cmap, 3); // Windows Unicode BMP
    put_u16(cmap, 1);
    put_u32(cmap, 12);
    // Format 4 subtable (48 bytes)
    put_u16(cmap, 4);
    put_u16(cmap, 48);
    put_u16(cmap, 0);
    put_u16(cmap, 8); // segCountX2 = 4 * 2
    put_u16(cmap, 8);
    put_u16(cmap, 2);
    put_u16(cmap, 0);
    // endCode[4]
    put_u16(cmap, 0x0041);
    put_u16(cmap, 0x0056);
    put_u16(cmap, 0x00C4);
    put_u16(cmap, 0xFFFF);
    put_u16(cmap, 0); // reservedPad
    // startCode[4]
    put_u16(cmap, 0x0041);
    put_u16(cmap, 0x0056);
    put_u16(cmap, 0x00C4);
    put_u16(cmap, 0xFFFF);
    // idDelta[4]
    put_i16(cmap, 1 - 0x0041);
    put_i16(cmap, 2 - 0x0056);
    put_i16(cmap, 4 - 0x00C4);
    put_i16(cmap, 1);
    // idRangeOffset[4]
    for (int i = 0; i < 4; ++i) {
        put_u16(cmap, 0);
    }

    // `kern` format 0 horizontal pair (1='A', 2='V') -> -80 font units
    std::vector<uint8_t> kern;
    put_u16(kern, 0);
    put_u16(kern, 1);
    put_u16(kern, 0);
    put_u16(kern, 20);
    put_u16(kern, 0x0001);
    put_u16(kern, 1);
    put_u16(kern, 6);
    put_u16(kern, 0);
    put_u16(kern, 0);
    put_u16(kern, 1);
    put_u16(kern, 2);
    put_i16(kern, -80);

    // `name` table (platform 1 ASCII records for family="MindSans", style="Regular")
    const char* fam = "MindSans";
    const char* sty = "Regular";
    std::vector<uint8_t> name_tbl;
    put_u16(name_tbl, 0);
    put_u16(name_tbl, 2);
    put_u16(name_tbl, 6 + 2 * 12);
    // Record 0: family (nameID=1)
    put_u16(name_tbl, 1);
    put_u16(name_tbl, 0);
    put_u16(name_tbl, 0);
    put_u16(name_tbl, 1);
    put_u16(name_tbl, 8);
    put_u16(name_tbl, 0);
    // Record 1: style (nameID=2)
    put_u16(name_tbl, 1);
    put_u16(name_tbl, 0);
    put_u16(name_tbl, 0);
    put_u16(name_tbl, 2);
    put_u16(name_tbl, 7);
    put_u16(name_tbl, 8);
    name_tbl.insert(name_tbl.end(), fam, fam + 8);
    name_tbl.insert(name_tbl.end(), sty, sty + 7);

    return {
        { FT_MAKE_TAG('c', 'm', 'a', 'p'), cmap },
        { FT_MAKE_TAG('g', 'l', 'y', 'f'), glyf },
        { FT_MAKE_TAG('h', 'e', 'a', 'd'), head },
        { FT_MAKE_TAG('h', 'h', 'e', 'a'), hhea },
        { FT_MAKE_TAG('h', 'm', 't', 'x'), hmtx },
        { FT_MAKE_TAG('k', 'e', 'r', 'n'), kern },
        { FT_MAKE_TAG('l', 'o', 'c', 'a'), loca },
        { FT_MAKE_TAG('m', 'a', 'x', 'p'), maxp },
        { FT_MAKE_TAG('n', 'a', 'm', 'e'), name_tbl },
    };
}

std::vector<uint8_t> pack_sfnt_ttf(const std::vector<NamedTable>& tables) {
    std::vector<uint8_t> out;
    const uint16_t n = static_cast<uint16_t>(tables.size());
    put_u32(out, 0x00010000U);
    put_u16(out, n);
    put_u16(out, 128);
    put_u16(out, 3);
    put_u16(out, n * 16 - 128);

    uint32_t data_off = 12U + static_cast<uint32_t>(n) * 16U;
    std::vector<uint8_t> body;
    for (const auto& t : tables) {
        uint32_t off = data_off + static_cast<uint32_t>(body.size());
        uint32_t len = static_cast<uint32_t>(t.data.size());
        put_u32(out, t.tag);
        put_u32(out, 0);
        put_u32(out, off);
        put_u32(out, len);
        body.insert(body.end(), t.data.begin(), t.data.end());
        while ((body.size() & 3U) != 0) {
            body.push_back(0);
        }
    }
    out.insert(out.end(), body.begin(), body.end());
    return out;
}

std::vector<uint8_t> pack_woff1_compressed(const std::vector<NamedTable>& tables) {
    const uint16_t n = static_cast<uint16_t>(tables.size());
    const uint32_t dir_end = 44U + static_cast<uint32_t>(n) * 20U;

    struct WoffEntry {
        uint32_t tag;
        uint32_t off;
        uint32_t comp_len;
        uint32_t orig_len;
    };
    std::vector<WoffEntry> entries;
    std::vector<uint8_t> body;
    uint32_t total_sfnt = 12U + static_cast<uint32_t>(n) * 16U;

    for (const auto& t : tables) {
        const uint32_t orig_len = static_cast<uint32_t>(t.data.size());
        total_sfnt += (orig_len + 3U) & ~3U;

        uLongf bound = compressBound(orig_len);
        std::vector<uint8_t> zbuf(bound);
        int zrc = compress2(zbuf.data(), &bound, t.data.data(), orig_len, 9);
        const uint8_t* chosen_ptr = t.data.data();
        uint32_t comp_len = orig_len;
        if (zrc == Z_OK && bound < orig_len) {
            chosen_ptr = zbuf.data();
            comp_len = static_cast<uint32_t>(bound);
        }

        uint32_t off = dir_end + static_cast<uint32_t>(body.size());
        entries.push_back({ t.tag, off, comp_len, orig_len });
        body.insert(body.end(), chosen_ptr, chosen_ptr + comp_len);
        while ((body.size() & 3U) != 0) {
            body.push_back(0);
        }
    }

    const uint32_t total_woff = dir_end + static_cast<uint32_t>(body.size());
    std::vector<uint8_t> out;
    put_u32(out, FT_MAKE_TAG('w', 'O', 'F', 'F'));
    put_u32(out, 0x00010000U);
    put_u32(out, total_woff);
    put_u16(out, n);
    put_u16(out, 0); // reserved = 0
    put_u32(out, total_sfnt);
    put_u16(out, 1);
    put_u16(out, 0);
    for (int i = 0; i < 5; ++i) {
        put_u32(out, 0); // metaOffset, metaLength, metaOrigLength, privOffset, privLength
    }
    for (const auto& e : entries) {
        put_u32(out, e.tag);
        put_u32(out, e.off);
        put_u32(out, e.comp_len);
        put_u32(out, e.orig_len);
        put_u32(out, 0);
    }
    out.insert(out.end(), body.begin(), body.end());
    return out;
}

struct OutlineCounts {
    int moves = 0;
    int lines = 0;
    int conics = 0;
    int cubics = 0;
};

extern "C" int cb_move(const FT_Vector*, void* u) {
    static_cast<OutlineCounts*>(u)->moves += 1;
    return 0;
}
extern "C" int cb_line(const FT_Vector*, void* u) {
    static_cast<OutlineCounts*>(u)->lines += 1;
    return 0;
}
extern "C" int cb_conic(const FT_Vector*, const FT_Vector*, void* u) {
    static_cast<OutlineCounts*>(u)->conics += 1;
    return 0;
}
extern "C" int cb_cubic(const FT_Vector*, const FT_Vector*, const FT_Vector*, void* u) {
    static_cast<OutlineCounts*>(u)->cubics += 1;
    return 0;
}

int test_freetype_ttf_woff1_and_png_canvas() {
    FT_Library lib = nullptr;
    if (FT_Init_FreeType(&lib) != FT_Err_Ok || !lib) {
        std::cerr << "FT_Init_FreeType failed" << std::endl;
        return 1;
    }

    FT_Int maj = 0, min = 0, pat = 0;
    FT_Library_Version(lib, &maj, &min, &pat);
    if (maj != 2 || min != 13 || pat != 3) {
        FT_Done_FreeType(lib);
        std::cerr << "unexpected FreeType version" << std::endl;
        return 1;
    }

    const auto tables = build_mindsans_tables();
    const auto ttf_bytes = pack_sfnt_ttf(tables);
    const auto woff_bytes = pack_woff1_compressed(tables);

    const char* ttf_path = "/ram/cmk_mindsans.ttf";
    ::unlink(ttf_path);
    FILE* tf = std::fopen(ttf_path, "wb");
    if (!tf || std::fwrite(ttf_bytes.data(), 1, ttf_bytes.size(), tf) != ttf_bytes.size()) {
        if (tf) {
            std::fclose(tf);
        }
        FT_Done_FreeType(lib);
        return 1;
    }
    std::fclose(tf);

    FT_Face ttf_face = nullptr;
    FT_Face woff_face = nullptr;
    if (FT_New_Face(lib, ttf_path, 0, &ttf_face) != FT_Err_Ok || !ttf_face ||
        FT_New_Memory_Face(lib, woff_bytes.data(), static_cast<FT_Long>(woff_bytes.size()), 0, &woff_face) != FT_Err_Ok ||
        !woff_face) {
        std::cerr << "FT_New_Face / FT_New_Memory_Face (WOFF1) failed" << std::endl;
        if (ttf_face) FT_Done_Face(ttf_face);
        if (woff_face) FT_Done_Face(woff_face);
        ::unlink(ttf_path);
        FT_Done_FreeType(lib);
        return 1;
    }

    if (std::strcmp(ttf_face->family_name, "MindSans") != 0 ||
        std::strcmp(woff_face->family_name, "MindSans") != 0 ||
        std::strcmp(woff_face->style_name, "Regular") != 0 ||
        !FT_HAS_KERNING(woff_face) || woff_face->num_glyphs != 5 ||
        FT_Get_Char_Index(woff_face, 'A') != 1 ||
        FT_Get_Char_Index(woff_face, 'V') != 2 ||
        FT_Get_Char_Index(woff_face, 0x00C4) != 4) {
        std::cerr << "FreeType metadata / cmap lookup mismatch" << std::endl;
        FT_Done_Face(woff_face);
        FT_Done_Face(ttf_face);
        ::unlink(ttf_path);
        FT_Done_FreeType(lib);
        return 1;
    }

    FT_Set_Pixel_Sizes(ttf_face, 0, 24);
    FT_Set_Pixel_Sizes(woff_face, 0, 24);

    FT_Vector kern_unscaled{};
    FT_Vector kern_unfitted{};
    FT_Get_Kerning(woff_face, 1, 2, FT_KERNING_UNSCALED, &kern_unscaled);
    FT_Get_Kerning(woff_face, 1, 2, FT_KERNING_UNFITTED, &kern_unfitted);
    if (kern_unscaled.x != -80 || kern_unfitted.x >= 0) {
        std::cerr << "FT_Get_Kerning mismatch: unscaled=" << kern_unscaled.x
                  << " unfitted=" << kern_unfitted.x << std::endl;
        FT_Done_Face(woff_face);
        FT_Done_Face(ttf_face);
        ::unlink(ttf_path);
        FT_Done_FreeType(lib);
        return 1;
    }

    // Verify `FT_Outline_Decompose` on `'A'` (2 contours + conic quadratic Bézier apex).
    if (FT_Load_Char(ttf_face, 'A', FT_LOAD_DEFAULT) != FT_Err_Ok) {
        FT_Done_Face(woff_face);
        FT_Done_Face(ttf_face);
        ::unlink(ttf_path);
        FT_Done_FreeType(lib);
        return 1;
    }
    OutlineCounts counts{};
    FT_Outline_Funcs funcs{ cb_move, cb_line, cb_conic, cb_cubic, 0, 0 };
    if (FT_Outline_Decompose(&ttf_face->glyph->outline, &funcs, &counts) != FT_Err_Ok ||
        counts.moves != 2 || counts.conics < 1 || counts.lines < 6) {
        std::cerr << "FT_Outline_Decompose counts mismatch: moves=" << counts.moves
                  << " conics=" << counts.conics << " lines=" << counts.lines << std::endl;
        FT_Done_Face(woff_face);
        FT_Done_Face(ttf_face);
        ::unlink(ttf_path);
        FT_Done_FreeType(lib);
        return 1;
    }

    // Verify standalone `FT_Get_Glyph` + `FT_Glyph_To_Bitmap` (`FT_RENDER_MODE_MONO`) + `FT_Done_Glyph`.
    FT_Glyph standalone = nullptr;
    if (FT_Get_Glyph(ttf_face->glyph, &standalone) != FT_Err_Ok || !standalone ||
        FT_Glyph_To_Bitmap(&standalone, FT_RENDER_MODE_MONO, nullptr, 1) != FT_Err_Ok) {
        if (standalone) FT_Done_Glyph(standalone);
        FT_Done_Face(woff_face);
        FT_Done_Face(ttf_face);
        ::unlink(ttf_path);
        FT_Done_FreeType(lib);
        return 1;
    }
    auto* mono_bmp = reinterpret_cast<FT_BitmapGlyph>(standalone);
    bool mono_ok = mono_bmp->bitmap.pixel_mode == FT_PIXEL_MODE_MONO &&
                   mono_bmp->bitmap.rows > 10 && mono_bmp->bitmap.width > 8;
    FT_Done_Glyph(standalone);
    if (!mono_ok) {
        std::cerr << "FT_Glyph_To_Bitmap MONO check failed" << std::endl;
        FT_Done_Face(woff_face);
        FT_Done_Face(ttf_face);
        ::unlink(ttf_path);
        FT_Done_FreeType(lib);
        return 1;
    }

    // Render kerned text run `"AVÄ"` (`U+0041`, `U+0056`, `U+00C4`) from the WOFF1 face onto an RGBA canvas!
    constexpr unsigned int CW = 64;
    constexpr unsigned int CH = 36;
    constexpr int BASELINE_Y = 28;
    std::vector<uint8_t> canvas(CW * CH * 4, 0);
    for (std::size_t p = 0; p < CW * CH; ++p) {
        canvas[p * 4 + 0] = 0x12;
        canvas[p * 4 + 1] = 0x16;
        canvas[p * 4 + 2] = 0x20;
        canvas[p * 4 + 3] = 0xFF;
    }

    const FT_ULong text_cps[3] = { 'A', 'V', 0x00C4 };
    int pen_x_26_6 = 4 * 64;
    FT_UInt prev_gid = 0;
    std::size_t aa_edge_pixels = 0;
    std::size_t solid_pixels = 0;
    std::size_t lit_count_A = 0;
    std::size_t lit_count_AUml = 0;

    for (int idx = 0; idx < 3; ++idx) {
        FT_UInt gid = FT_Get_Char_Index(woff_face, text_cps[idx]);
        if (prev_gid != 0 && gid != 0) {
            FT_Vector k{};
            FT_Get_Kerning(woff_face, prev_gid, gid, FT_KERNING_DEFAULT, &k);
            pen_x_26_6 += static_cast<int>(k.x);
        }
        if (FT_Load_Glyph(woff_face, gid, FT_LOAD_RENDER) != FT_Err_Ok) {
            FT_Done_Face(woff_face);
            FT_Done_Face(ttf_face);
            ::unlink(ttf_path);
            FT_Done_FreeType(lib);
            return 1;
        }
        const FT_GlyphSlot slot = woff_face->glyph;
        if (slot->bitmap.pixel_mode != FT_PIXEL_MODE_GRAY || slot->advance.x <= 0) {
            FT_Done_Face(woff_face);
            FT_Done_Face(ttf_face);
            ::unlink(ttf_path);
            FT_Done_FreeType(lib);
            return 1;
        }

        const int gx0 = (pen_x_26_6 >> 6) + slot->bitmap_left;
        const int gy0 = BASELINE_Y - slot->bitmap_top;
        std::size_t glyph_lit = 0;

        for (unsigned int r = 0; r < slot->bitmap.rows; ++r) {
            const uint8_t* srow = slot->bitmap.buffer + static_cast<int>(r) * slot->bitmap.pitch;
            for (unsigned int c = 0; c < slot->bitmap.width; ++c) {
                uint8_t cov = srow[c];
                if (cov > 0) {
                    glyph_lit += 1;
                    if (cov == 255) {
                        solid_pixels += 1;
                    } else {
                        aa_edge_pixels += 1;
                    }
                    int dx = gx0 + static_cast<int>(c);
                    int dy = gy0 + static_cast<int>(r);
                    if (dx >= 0 && dx < static_cast<int>(CW) && dy >= 0 && dy < static_cast<int>(CH)) {
                        uint8_t* dst = canvas.data() + (static_cast<std::size_t>(dy) * CW + static_cast<std::size_t>(dx)) * 4;
                        dst[0] = static_cast<uint8_t>((dst[0] * (255U - cov) + 0xF4U * cov) / 255U);
                        dst[1] = static_cast<uint8_t>((dst[1] * (255U - cov) + 0xF8U * cov) / 255U);
                        dst[2] = static_cast<uint8_t>((dst[2] * (255U - cov) + 0xFFU * cov) / 255U);
                        dst[3] = 0xFF;
                    }
                }
            }
        }
        if (idx == 0) {
            lit_count_A = glyph_lit;
        } else if (idx == 2) {
            lit_count_AUml = glyph_lit;
        }

        pen_x_26_6 += static_cast<int>(slot->advance.x);
        prev_gid = gid;
    }

    FT_Done_Face(woff_face);
    FT_Done_Face(ttf_face);
    ::unlink(ttf_path);
    FT_Done_FreeType(lib);

    if (aa_edge_pixels < 12 || solid_pixels < 20 || lit_count_AUml <= lit_count_A) {
        std::cerr << "FreeType AA coverage/compound check failed: aa=" << aa_edge_pixels
                  << " solid=" << solid_pixels << " A=" << lit_count_A << " AUml=" << lit_count_AUml << std::endl;
        return 1;
    }

    // Save the rendered text canvas as a PNG via `PNG::PNG` and read it back byte-for-byte!
    const char* png_path = "/ram/cmk_freetype_text.png";
    ::unlink(png_path);
    {
        FILE* wf = std::fopen(png_path, "wb");
        if (!wf) {
            return 1;
        }
        png_structp wpng = png_create_write_struct(PNG_LIBPNG_VER_STRING, nullptr, nullptr, nullptr);
        png_infop winfo = png_create_info_struct(wpng);
        if (!wpng || !winfo) {
            png_destroy_write_struct(&wpng, &winfo);
            std::fclose(wf);
            return 1;
        }
        if (setjmp(png_jmpbuf(wpng)) != 0) {
            png_destroy_write_struct(&wpng, &winfo);
            std::fclose(wf);
            return 1;
        }
        png_init_io(wpng, wf);
        png_set_IHDR(
            wpng, winfo, CW, CH, 8, PNG_COLOR_TYPE_RGBA,
            PNG_INTERLACE_NONE, PNG_COMPRESSION_TYPE_DEFAULT, PNG_FILTER_TYPE_DEFAULT);
        png_write_info(wpng, winfo);
        std::vector<png_bytep> rows(CH);
        for (unsigned int y = 0; y < CH; ++y) {
            rows[y] = canvas.data() + static_cast<std::size_t>(y) * CW * 4;
        }
        png_write_image(wpng, rows.data());
        png_write_end(wpng, winfo);
        png_destroy_write_struct(&wpng, &winfo);
        std::fclose(wf);
    }

    {
        FILE* rf = std::fopen(png_path, "rb");
        if (!rf) {
            return 1;
        }
        png_structp rpng = png_create_read_struct(PNG_LIBPNG_VER_STRING, nullptr, nullptr, nullptr);
        png_infop rinfo = png_create_info_struct(rpng);
        if (!rpng || !rinfo) {
            png_destroy_read_struct(&rpng, &rinfo, nullptr);
            std::fclose(rf);
            return 1;
        }
        if (setjmp(png_jmpbuf(rpng)) != 0) {
            png_destroy_read_struct(&rpng, &rinfo, nullptr);
            std::fclose(rf);
            return 1;
        }
        png_init_io(rpng, rf);
        png_read_info(rpng, rinfo);
        std::vector<uint8_t> roundtrip(CW * CH * 4, 0);
        std::vector<png_bytep> rows(CH);
        for (unsigned int y = 0; y < CH; ++y) {
            rows[y] = roundtrip.data() + static_cast<std::size_t>(y) * CW * 4;
        }
        png_read_image(rpng, rows.data());
        png_read_end(rpng, rinfo);
        png_destroy_read_struct(&rpng, &rinfo, nullptr);
        std::fclose(rf);
        ::unlink(png_path);

        if (roundtrip != canvas) {
            std::cerr << "FreeType -> PNG rendered text canvas round-trip mismatch" << std::endl;
            return 1;
        }
    }

    return 0;
}

} // namespace

extern "C" int run_codecs_and_freetype_sysroot_checks(void) {
    if (test_expat_streaming_and_entity_guard() != 0) {
        return 1;
    }
    if (test_jpeg_baseline_progressive_and_setjmp() != 0) {
        return 1;
    }
    if (test_webp_lossless_vp8l_and_lossy_vp8() != 0) {
        return 1;
    }
    if (test_freetype_ttf_woff1_and_png_canvas() != 0) {
        return 1;
    }
    std::cout << "CMAKE_CODECS_FONT PASS" << std::endl;
    return 0;
}
