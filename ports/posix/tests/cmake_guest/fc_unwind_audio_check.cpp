// C++23 static-library target built by CMake + Ninja (`650-DEV-0013`), discovering
// `Fontconfig::Fontconfig`, `libunwind::unwind`, `Ogg::ogg`, `Vorbis::vorbis`, and `Vorbis::vorbisfile`
// strictly from `${MIND_SYSROOT_DIR}` and verifying:
// 1. Fontconfig `<fontconfig>` XML `<dir>`/`<alias>`/`<match>` rules -> `FcFontMatch` -> HarfBuzz + FreeType render;
// 2. Itanium `_Unwind_Backtrace` & `<libunwind.h>` `unw_step` live stack-frame walking;
// 3. RFC 3533 Ogg page muxing + Vorbis I 440 Hz audio synthesis via `ov_open_callbacks`, `ov_pcm_seek`, and `ov_read`.
#include "guest_api.h"

#include <cmath>
#include <cstdint>
#include <cstdio>
#include <cstdlib>
#include <cstring>
#include <fontconfig/fcfreetype.h>
#include <fontconfig/fontconfig.h>
#include <ft2build.h>
#include FT_FREETYPE_H
#include <hb-ft.h>
#include <hb.h>
#include <iostream>
#include <libunwind.h>
#include <ogg/ogg.h>
#include <string>
#include <sys/stat.h>
#include <unistd.h>
#include <unwind.h>
#include <vector>
#include <vorbis/codec.h>
#include <vorbis/vorbisfile.h>

namespace {

// ---------------------------------------------------------------------------
// 1. Fontconfig 2.15 XML Config + Font Matching + HarfBuzz/FreeType Render
// ---------------------------------------------------------------------------

void put_u16_be(std::vector<uint8_t>& b, uint16_t v) {
    b.push_back(static_cast<uint8_t>(v >> 8));
    b.push_back(static_cast<uint8_t>(v & 0xFF));
}

void put_i16_be(std::vector<uint8_t>& b, int16_t v) {
    put_u16_be(b, static_cast<uint16_t>(v));
}

void put_u32_be(std::vector<uint8_t>& b, uint32_t v) {
    b.push_back(static_cast<uint8_t>((v >> 24) & 0xFF));
    b.push_back(static_cast<uint8_t>((v >> 16) & 0xFF));
    b.push_back(static_cast<uint8_t>((v >> 8) & 0xFF));
    b.push_back(static_cast<uint8_t>(v & 0xFF));
}

std::vector<uint8_t> simple_box_glyf(int16_t x0, int16_t y0, int16_t x1, int16_t y1) {
    std::vector<uint8_t> g;
    put_i16_be(g, 1);
    put_i16_be(g, x0);
    put_i16_be(g, y0);
    put_i16_be(g, x1);
    put_i16_be(g, y1);
    put_u16_be(g, 3);
    put_u16_be(g, 0);
    for (int i = 0; i < 4; ++i) {
        g.push_back(0x01U);
    }
    put_i16_be(g, x0);
    put_i16_be(g, 0);
    put_i16_be(g, static_cast<int16_t>(x1 - x0));
    put_i16_be(g, 0);
    put_i16_be(g, y0);
    put_i16_be(g, static_cast<int16_t>(y1 - y0));
    put_i16_be(g, 0);
    put_i16_be(g, static_cast<int16_t>(y0 - y1));
    while ((g.size() & 3U) != 0) {
        g.push_back(0);
    }
    return g;
}

std::vector<uint8_t> build_named_ttf(const char* family_ascii, bool include_hebrew) {
    // 8 glyphs: 0=.notdef, 1='f', 2='i', 3='fi' ligature, 4='M', 5='n', 6='d', 7=U+05E9 ('ש')
    const std::vector<uint8_t> glyphs[8] = {
        simple_box_glyf(40, 0, 400, 700),
        simple_box_glyf(50, 0, 310, 740),
        simple_box_glyf(80, 0, 200, 700),
        simple_box_glyf(50, 0, 520, 740),
        simple_box_glyf(40, 0, 660, 720),
        simple_box_glyf(50, 0, 500, 540),
        simple_box_glyf(50, 0, 520, 740),
        simple_box_glyf(40, 0, 540, 680),
    };
    const uint16_t adv[8] = { 500, 340, 260, 560, 700, 550, 570, 580 };

    std::vector<uint8_t> glyf;
    std::vector<uint8_t> loca;
    for (int i = 0; i < 8; ++i) {
        put_u32_be(loca, static_cast<uint32_t>(glyf.size()));
        glyf.insert(glyf.end(), glyphs[i].begin(), glyphs[i].end());
    }
    put_u32_be(loca, static_cast<uint32_t>(glyf.size()));

    std::vector<uint8_t> head;
    put_u32_be(head, 0x00010000U);
    put_u32_be(head, 0x00010000U);
    put_u32_be(head, 0);
    put_u32_be(head, 0x5F0F3CF5U);
    put_u16_be(head, 0x000BU);
    put_u16_be(head, 1000U);
    for (int i = 0; i < 4; ++i) {
        put_u32_be(head, 0);
    }
    put_i16_be(head, 40);
    put_i16_be(head, -200);
    put_i16_be(head, 660);
    put_i16_be(head, 740);
    put_u16_be(head, 0);
    put_u16_be(head, 8);
    put_i16_be(head, 2);
    put_i16_be(head, 1);
    put_i16_be(head, 0);

    std::vector<uint8_t> maxp;
    put_u32_be(maxp, 0x00010000U);
    put_u16_be(maxp, 8U);
    while (maxp.size() < 32) {
        put_u16_be(maxp, 0);
    }

    std::vector<uint8_t> hhea;
    put_u32_be(hhea, 0x00010000U);
    put_i16_be(hhea, 800);
    put_i16_be(hhea, -200);
    put_i16_be(hhea, 100);
    put_u16_be(hhea, 700);
    while (hhea.size() < 34) {
        put_u16_be(hhea, 0);
    }
    put_u16_be(hhea, 8U);

    std::vector<uint8_t> hmtx;
    for (int i = 0; i < 8; ++i) {
        put_u16_be(hmtx, adv[i]);
        put_i16_be(hmtx, 40);
    }

    // `name` table (Platform 3 Windows Unicode UTF-16BE, nameID 1=Family, nameID 2="Regular")
    const char* style_ascii = "Regular";
    std::vector<uint8_t> fam_u16;
    for (std::size_t i = 0; family_ascii[i] != '\0'; ++i) {
        fam_u16.push_back(0);
        fam_u16.push_back(static_cast<uint8_t>(family_ascii[i]));
    }
    std::vector<uint8_t> sty_u16;
    for (std::size_t i = 0; style_ascii[i] != '\0'; ++i) {
        sty_u16.push_back(0);
        sty_u16.push_back(static_cast<uint8_t>(style_ascii[i]));
    }
    std::vector<uint8_t> name_tbl;
    put_u16_be(name_tbl, 0);
    put_u16_be(name_tbl, 2); // 2 name records
    put_u16_be(name_tbl, 6 + 2 * 12); // stringOffset = 30
    // Record 0: Family (nameID = 1)
    put_u16_be(name_tbl, 3);
    put_u16_be(name_tbl, 1);
    put_u16_be(name_tbl, 0x0409);
    put_u16_be(name_tbl, 1);
    put_u16_be(name_tbl, static_cast<uint16_t>(fam_u16.size()));
    put_u16_be(name_tbl, 0);
    // Record 1: Subfamily (nameID = 2)
    put_u16_be(name_tbl, 3);
    put_u16_be(name_tbl, 1);
    put_u16_be(name_tbl, 0x0409);
    put_u16_be(name_tbl, 2);
    put_u16_be(name_tbl, static_cast<uint16_t>(sty_u16.size()));
    put_u16_be(name_tbl, static_cast<uint16_t>(fam_u16.size()));
    name_tbl.insert(name_tbl.end(), fam_u16.begin(), fam_u16.end());
    name_tbl.insert(name_tbl.end(), sty_u16.begin(), sty_u16.end());

    // `cmap` Format 12
    struct Pair { uint32_t cp; uint32_t gid; };
    std::vector<Pair> cps = {
        { 0x004D, 4 }, // 'M'
        { 0x0064, 6 }, // 'd'
        { 0x0066, 1 }, // 'f'
        { 0x0069, 2 }, // 'i'
        { 0x006E, 5 }, // 'n'
    };
    if (include_hebrew) {
        cps.push_back({ 0x05E9, 7 }); // 'ש'
    }
    std::vector<uint8_t> cmap;
    put_u16_be(cmap, 0);
    put_u16_be(cmap, 1);
    put_u16_be(cmap, 3);
    put_u16_be(cmap, 10);
    put_u32_be(cmap, 12);
    put_u16_be(cmap, 12);
    put_u16_be(cmap, 0);
    put_u32_be(cmap, static_cast<uint32_t>(16 + cps.size() * 12));
    put_u32_be(cmap, 0);
    put_u32_be(cmap, static_cast<uint32_t>(cps.size()));
    for (const auto& p : cps) {
        put_u32_be(cmap, p.cp);
        put_u32_be(cmap, p.cp);
        put_u32_be(cmap, p.gid);
    }

    // `GSUB` (`liga`: GID 1 + GID 2 -> GID 3)
    std::vector<uint8_t> gsub;
    put_u16_be(gsub, 1);
    put_u16_be(gsub, 0);
    put_u16_be(gsub, 10);
    put_u16_be(gsub, 12);
    put_u16_be(gsub, 26);
    put_u16_be(gsub, 0);
    put_u16_be(gsub, 1);
    put_u32_be(gsub, HB_TAG('l', 'i', 'g', 'a'));
    const uint16_t gsub_words[] = { 8, 0, 1, 0, 1, 4, 4, 0, 1, 8, 1, 18, 1, 8, 1, 4, 3, 2, 2, 1, 1, 1 };
    for (uint16_t w : gsub_words) {
        put_u16_be(gsub, w);
    }

    struct Tbl { uint32_t tag; const std::vector<uint8_t>* data; };
    const Tbl tbls[8] = {
        { HB_TAG('G', 'S', 'U', 'B'), &gsub },
        { HB_TAG('c', 'm', 'a', 'p'), &cmap },
        { HB_TAG('g', 'l', 'y', 'f'), &glyf },
        { HB_TAG('h', 'e', 'a', 'd'), &head },
        { HB_TAG('h', 'h', 'e', 'a'), &hhea },
        { HB_TAG('h', 'm', 't', 'x'), &hmtx },
        { HB_TAG('l', 'o', 'c', 'a'), &loca },
        { HB_TAG('m', 'a', 'x', 'p'), &maxp },
    };
    const Tbl all_tbls[9] = {
        tbls[0], tbls[1], tbls[2], tbls[3], tbls[4], tbls[5], tbls[6], tbls[7],
        { HB_TAG('n', 'a', 'm', 'e'), &name_tbl },
    };

    std::vector<uint8_t> out;
    put_u32_be(out, 0x00010000U);
    put_u16_be(out, 9U);
    put_u16_be(out, 128U);
    put_u16_be(out, 3U);
    put_u16_be(out, 16U);
    uint32_t off = 12U + 9U * 16U;
    for (int i = 0; i < 9; ++i) {
        put_u32_be(out, all_tbls[i].tag);
        put_u32_be(out, 0U);
        put_u32_be(out, off);
        uint32_t sz = static_cast<uint32_t>(all_tbls[i].data->size());
        put_u32_be(out, sz);
        off += (sz + 3U) & ~3U;
    }
    for (int i = 0; i < 9; ++i) {
        out.insert(out.end(), all_tbls[i].data->begin(), all_tbls[i].data->end());
        while ((out.size() & 3U) != 0) {
            out.push_back(0);
        }
    }
    return out;
}

bool write_binary_file(const std::string& path, const std::vector<uint8_t>& bytes) {
    FILE* fp = std::fopen(path.c_str(), "wb");
    if (!fp) {
        return false;
    }
    std::size_t wrote = std::fwrite(bytes.data(), 1, bytes.size(), fp);
    std::fclose(fp);
    return wrote == bytes.size();
}

int test_fontconfig_xml_match_and_render() {
    if (FcGetVersion() != 21500) {
        std::cerr << "unexpected FcGetVersion: " << FcGetVersion() << std::endl;
        return 1;
    }

    std::string font_dir = "/ram/fc_fonts";
    if (::mkdir(font_dir.c_str(), 0755) != 0) {
        struct stat st{};
        if (::stat(font_dir.c_str(), &st) != 0) {
            font_dir = "fc_fonts";
            ::mkdir(font_dir.c_str(), 0755);
        }
    }
    std::string primary_ttf = font_dir + "/mindsans_ui.ttf";
    std::string fallback_ttf = font_dir + "/mindfallback.ttf";
    if (!write_binary_file(primary_ttf, build_named_ttf("MindSansUI", false)) ||
        !write_binary_file(fallback_ttf, build_named_ttf("MindHebrewFallback", true))) {
        std::cerr << "failed writing test fonts into " << font_dir << std::endl;
        return 1;
    }

    std::string xml_cfg =
        "<?xml version=\"1.0\"?>\n"
        "<fontconfig>\n"
        "  <dir>" + font_dir + "</dir>\n"
        "  <alias>\n"
        "    <family>sans-serif</family>\n"
        "    <prefer>\n"
        "      <family>MindSansUI</family>\n"
        "      <family>MindHebrewFallback</family>\n"
        "    </prefer>\n"
        "  </alias>\n"
        "  <match target=\"pattern\">\n"
        "    <test name=\"family\" compare=\"eq\"><string>system-ui</string></test>\n"
        "    <edit name=\"family\" mode=\"prepend\"><string>sans-serif</string></edit>\n"
        "  </match>\n"
        "</fontconfig>\n";

    FcConfig* cfg = FcConfigCreate();
    if (!cfg || !FcConfigParseAndLoadFromMemory(
            cfg, reinterpret_cast<const FcChar8*>(xml_cfg.c_str()), FcTrue)) {
        FcConfigDestroy(cfg);
        std::cerr << "FcConfigParseAndLoadFromMemory failed" << std::endl;
        return 1;
    }

    // 1. Match "system-ui-24:weight=regular" -> `<match>` prepends `sans-serif`, `<alias>` prefers `MindSansUI`!
    FcPattern* pat = FcNameParse(reinterpret_cast<const FcChar8*>("system-ui-24:weight=regular"));
    if (!pat) {
        std::cerr << "FcNameParse returned null" << std::endl;
        FcConfigDestroy(cfg);
        return 1;
    }
    FcConfigSubstitute(cfg, pat, FcMatchPattern);
    FcDefaultSubstitute(pat);

    FcResult res = FcResultNoMatch;
    FcPattern* matched = FcFontMatch(cfg, pat, &res);
    FcChar8* matched_fam = nullptr;
    FcChar8* matched_file = nullptr;
    FcCharSet* matched_cs = nullptr;
    double matched_sz = 0.0;
    if (res != FcResultMatch || !matched ||
        FcPatternGetString(matched, FC_FAMILY, 0, &matched_fam) != FcResultMatch ||
        FcPatternGetString(matched, FC_FILE, 0, &matched_file) != FcResultMatch ||
        FcPatternGetDouble(matched, FC_SIZE, 0, &matched_sz) != FcResultMatch ||
        FcPatternGetCharSet(matched, FC_CHARSET, 0, &matched_cs) != FcResultMatch ||
        std::strcmp(reinterpret_cast<const char*>(matched_fam), "MindSansUI") != 0 ||
        std::fabs(matched_sz - 24.0) > 0.01 ||
        !FcCharSetHasChar(matched_cs, 'M') ||
        FcCharSetHasChar(matched_cs, 0x05E9)) {
        std::cerr << "Fontconfig FcFontMatch primary match failed" << std::endl;
        FcPatternDestroy(matched);
        FcPatternDestroy(pat);
        FcConfigDestroy(cfg);
        return 1;
    }

    // Open matched `FC_FILE` directly through FreeType + HarfBuzz and render `"fiMind"` (6 chars -> 5 glyphs)
    std::string chosen_path(reinterpret_cast<const char*>(matched_file));
    FcChar8* unparsed = FcNameUnparse(matched);
    if (!unparsed || std::strstr(reinterpret_cast<const char*>(unparsed), "MindSansUI") == nullptr) {
        std::cerr << "FcNameUnparse missing MindSansUI" << std::endl;
        std::free(unparsed);
        FcPatternDestroy(matched);
        FcPatternDestroy(pat);
        FcConfigDestroy(cfg);
        return 1;
    }
    std::free(unparsed);
    FcPatternDestroy(matched);

    // 2. `FcFontSort` with `trim = FcTrue` must return `MindSansUI` first and `MindHebrewFallback` second
    FcCharSet* union_cs = nullptr;
    FcFontSet* sorted = FcFontSort(cfg, pat, FcTrue, &union_cs, &res);
    bool sort_ok = (res == FcResultMatch && sorted && sorted->nfont == 2 &&
                    union_cs && FcCharSetHasChar(union_cs, 'M') && FcCharSetHasChar(union_cs, 0x05E9));
    FcCharSetDestroy(union_cs);
    FcFontSetDestroy(sorted);
    FcPatternDestroy(pat);

    // 3. `FcFontList` with `FcObjectSetBuild`
    FcPattern* empty_filter = FcPatternCreate();
    FcObjectSet* os = FcObjectSetBuild(FC_FAMILY, FC_FILE, nullptr);
    FcFontSet* listed = FcFontList(cfg, empty_filter, os);
    bool list_ok = (listed && listed->nfont == 2);
    FcFontSetDestroy(listed);
    FcObjectSetDestroy(os);
    FcPatternDestroy(empty_filter);
    FcConfigDestroy(cfg);

    if (!sort_ok || !list_ok) {
        std::cerr << "Fontconfig FcFontSort/FcFontList check failed" << std::endl;
        return 1;
    }

    FT_Library ft = nullptr;
    FT_Face face = nullptr;
    if (FT_Init_FreeType(&ft) != 0 || FT_New_Face(ft, chosen_path.c_str(), 0, &face) != 0) {
        FT_Done_FreeType(ft);
        std::cerr << "FT_New_Face failed on Fontconfig-matched file: " << chosen_path << std::endl;
        return 1;
    }
    FT_Set_Pixel_Sizes(face, 0, 24);
    hb_font_t* hb_font = hb_ft_font_create_referenced(face);
    hb_buffer_t* hb_buf = hb_buffer_create();
    hb_buffer_add_utf8(hb_buf, "fiMind", -1, 0, -1);
    hb_buffer_guess_segment_properties(hb_buf);
    hb_shape(hb_font, hb_buf, nullptr, 0);

    unsigned int ng = 0;
    hb_glyph_info_t* infos = hb_buffer_get_glyph_infos(hb_buf, &ng);
    int lit = 0;
    if (ng == 5 && infos && infos[0].codepoint == 3) {
        for (unsigned int k = 0; k < ng; ++k) {
            if (FT_Load_Glyph(face, infos[k].codepoint, FT_LOAD_RENDER) == 0) {
                lit += static_cast<int>(face->glyph->bitmap.rows * face->glyph->bitmap.width);
            }
        }
    }
    hb_buffer_destroy(hb_buf);
    hb_font_destroy(hb_font);
    FT_Done_Face(face);
    FT_Done_FreeType(ft);

    ::unlink(primary_ttf.c_str());
    ::unlink(fallback_ttf.c_str());
    ::rmdir(font_dir.c_str());

    if (ng != 5 || lit < 50) {
        std::cerr << "Fontconfig -> HarfBuzz -> FreeType pipeline failed: ng=" << ng << " lit=" << lit << std::endl;
        return 1;
    }
    return 0;
}

// ---------------------------------------------------------------------------
// 2. Itanium `_Unwind_Backtrace` & `<libunwind.h>` `unw_step` Stack Walk
// ---------------------------------------------------------------------------

struct UnwindTrace {
    std::vector<uintptr_t> ips;
    std::vector<uintptr_t> cfas;
    int stop_after = 0;
};

extern "C" _Unwind_Reason_Code trace_cb(struct _Unwind_Context* ctx, void* arg) {
    auto* tr = static_cast<UnwindTrace*>(arg);
    int before = 1;
    uintptr_t ip = _Unwind_GetIPInfo(ctx, &before);
    uintptr_t cfa = _Unwind_GetCFA(ctx);
    tr->ips.push_back(ip);
    tr->cfas.push_back(cfa);
    if (tr->stop_after > 0 && static_cast<int>(tr->ips.size()) >= tr->stop_after) {
        return _URC_NORMAL_STOP;
    }
    return _URC_NO_REASON;
}

volatile int g_unwind_sink = 0;

[[gnu::noinline]] int unwind_leaf_capture(UnwindTrace* full_tr, UnwindTrace* stop_tr, int* cursor_frames) {
    g_unwind_sink += 1;
    _Unwind_Backtrace(trace_cb, full_tr);

    stop_tr->stop_after = 2;
    _Unwind_Reason_Code stop_rc = _Unwind_Backtrace(trace_cb, stop_tr);
    if (stop_rc != _URC_NORMAL_STOP || stop_tr->ips.size() != 2) {
        return -1;
    }

    unw_context_t uc{};
    unw_cursor_t cur{};
    if (unw_getcontext(&uc) != UNW_ESUCCESS || unw_init_local(&cur, &uc) != UNW_ESUCCESS) {
        return -2;
    }
    int count = 0;
    unw_word_t prev_sp = 0;
    do {
        unw_word_t ip = 0;
        unw_word_t sp = 0;
        if (unw_get_reg(&cur, UNW_REG_IP, &ip) != UNW_ESUCCESS ||
            unw_get_reg(&cur, UNW_REG_SP, &sp) != UNW_ESUCCESS ||
            ip < 0x1000 || (count > 0 && sp <= prev_sp)) {
            return -3;
        }
        prev_sp = sp;
        count += 1;
    } while (unw_step(&cur) > 0 && count < 64);

    *cursor_frames = count;
    return g_unwind_sink;
}

[[gnu::noinline]] int unwind_level_3(UnwindTrace* full_tr, UnwindTrace* stop_tr, int* cursor_frames) {
    g_unwind_sink += 10;
    int r = unwind_leaf_capture(full_tr, stop_tr, cursor_frames);
    g_unwind_sink += 1;
    return r;
}

[[gnu::noinline]] int unwind_level_2(UnwindTrace* full_tr, UnwindTrace* stop_tr, int* cursor_frames) {
    g_unwind_sink += 100;
    int r = unwind_level_3(full_tr, stop_tr, cursor_frames);
    g_unwind_sink += 1;
    return r;
}

[[gnu::noinline]] int unwind_level_1(UnwindTrace* full_tr, UnwindTrace* stop_tr, int* cursor_frames) {
    g_unwind_sink += 1000;
    int r = unwind_level_2(full_tr, stop_tr, cursor_frames);
    g_unwind_sink += 1;
    return r;
}

int test_libunwind_backtrace_and_cursor() {
    UnwindTrace full_tr{};
    UnwindTrace stop_tr{};
    int cursor_frames = 0;
    int rc = unwind_level_1(&full_tr, &stop_tr, &cursor_frames);
    if (rc < 0 || full_tr.ips.size() < 4 || cursor_frames < 4) {
        std::cerr << "libunwind frame walk too shallow: rc=" << rc
                  << " bt=" << full_tr.ips.size() << " cur=" << cursor_frames << std::endl;
        return 1;
    }
    for (std::size_t i = 0; i < full_tr.ips.size(); ++i) {
        if (full_tr.ips[i] < 0x1000) {
            std::cerr << "libunwind invalid IP at frame " << i << std::endl;
            return 1;
        }
        if (i > 0 && full_tr.cfas[i] <= full_tr.cfas[i - 1]) {
            std::cerr << "libunwind non-monotonic CFA at frame " << i << std::endl;
            return 1;
        }
    }
    return 0;
}

// ---------------------------------------------------------------------------
// 3. RFC 3533 Ogg Muxing (`Ogg::ogg`) + Vorbis I Decode (`Vorbis::vorbisfile`)
// ---------------------------------------------------------------------------

struct BitPackLsb {
    std::vector<uint8_t> buf;
    std::size_t bit_pos = 0;

    void write(uint32_t val, int bits) {
        for (int k = 0; k < bits; ++k) {
            std::size_t byte_i = bit_pos >> 3;
            if (byte_i >= buf.size()) {
                buf.push_back(0);
            }
            if (((val >> k) & 1U) != 0) {
                buf[byte_i] |= static_cast<uint8_t>(1U << (bit_pos & 7U));
            }
            bit_pos += 1;
        }
    }

    void write_bytes(const void* data, std::size_t len) {
        const auto* p = static_cast<const uint8_t*>(data);
        for (std::size_t i = 0; i < len; ++i) {
            write(p[i], 8);
        }
    }
};

uint32_t vorbis_float32_pack(uint32_t mant, int exp_pow2, bool neg) {
    uint32_t sign = neg ? 0x80000000U : 0U;
    uint32_t biased = static_cast<uint32_t>(exp_pow2 + 788) & 0x3FFU;
    return sign | (biased << 21) | (mant & 0x001FFFFFU);
}

std::vector<uint8_t> build_valid_ogg_vorbis_440hz_stream() {
    constexpr uint32_t RATE = 16000;
    constexpr int N = 256;
    constexpr int HALF_N = N / 2;
    constexpr int NUM_BLOCKS = 8; // (8 - 1) * 128 = 896 synthesized PCM samples
    constexpr double PI_D = 3.14159265358979323846;

    ogg_stream_state os{};
    ogg_stream_init(&os, 0x4D494E44);

    std::vector<uint8_t> stream_bytes;
    auto flush_pages = [&]() {
        ogg_page og{};
        while (ogg_stream_flush(&os, &og) != 0) {
            stream_bytes.insert(stream_bytes.end(), og.header, og.header + og.header_len);
            stream_bytes.insert(stream_bytes.end(), og.body, og.body + og.body_len);
        }
    };

    // Packet 0: Identification header (`0x01vorbis`)
    std::vector<uint8_t> id_pkt(30, 0);
    id_pkt[0] = 1;
    std::memcpy(&id_pkt[1], "vorbis", 6);
    id_pkt[11] = 1; // 1 channel
    id_pkt[12] = static_cast<uint8_t>(RATE & 0xFF);
    id_pkt[13] = static_cast<uint8_t>((RATE >> 8) & 0xFF);
    id_pkt[21] = static_cast<uint8_t>((64000 >> 8) & 0xFF);
    id_pkt[22] = static_cast<uint8_t>((64000 >> 16) & 0xFF);
    id_pkt[28] = 0x88; // blocksize 256 / 256
    id_pkt[29] = 1;

    ogg_packet op{};
    op.packet = id_pkt.data();
    op.bytes = static_cast<long>(id_pkt.size());
    op.b_o_s = 1;
    op.e_o_s = 0;
    op.granulepos = 0;
    op.packetno = 0;
    ogg_stream_packetin(&os, &op);
    flush_pages();

    // Packet 1: Comment header (`0x03vorbis`)
    BitPackLsb cw;
    cw.write(3, 8);
    cw.write_bytes("vorbis", 6);
    const char* vendor = "MIND Core OggVorbis Guest";
    cw.write(static_cast<uint32_t>(std::strlen(vendor)), 32);
    cw.write_bytes(vendor, std::strlen(vendor));
    cw.write(1, 32);
    const char* title = "TITLE=MIND Core 440Hz Tone";
    cw.write(static_cast<uint32_t>(std::strlen(title)), 32);
    cw.write_bytes(title, std::strlen(title));
    cw.write(1, 1);

    op.packet = cw.buf.data();
    op.bytes = static_cast<long>(cw.buf.size());
    op.b_o_s = 0;
    op.packetno = 1;
    ogg_stream_packetin(&os, &op);

    // Packet 2: Setup header (`0x05vorbis`)
    BitPackLsb sw;
    sw.write(5, 8);
    sw.write_bytes("vorbis", 6);
    sw.write(1, 8); // 2 codebooks
    // Codebook 0: 1-entry classbook
    sw.write(0x564342U, 24);
    sw.write(1, 16);
    sw.write(1, 24);
    sw.write(0, 1);
    sw.write(0, 1);
    sw.write(0, 5);
    sw.write(0, 4);
    // Codebook 1: 16-entry 1D VQ codebook (`[-0.75 .. +1.125]`, step `0.125`)
    sw.write(0x564342U, 24);
    sw.write(1, 16);
    sw.write(16, 24);
    sw.write(0, 1);
    sw.write(0, 1);
    for (int i = 0; i < 16; ++i) {
        sw.write(3, 5);
    }
    sw.write(1, 4);
    sw.write(vorbis_float32_pack(3, -2, true), 32);
    sw.write(vorbis_float32_pack(1, -3, false), 32);
    sw.write(3, 4);
    sw.write(0, 1);
    for (uint32_t m = 0; m < 16; ++m) {
        sw.write(m, 4);
    }
    // Time-domain transform = 0
    sw.write(0, 6);
    sw.write(0, 16);
    // Floor 1 (flat unity gain)
    sw.write(0, 6);
    sw.write(1, 16);
    sw.write(0, 5);
    sw.write(0, 3);
    sw.write(0, 2);
    sw.write(0, 8);
    sw.write(0, 2);
    sw.write(7, 4);
    // Residue 1 (`0..16`, `partition_size=16`, `classbook=0`, `book=1`)
    sw.write(0, 6);
    sw.write(1, 16);
    sw.write(0, 24);
    sw.write(16, 24);
    sw.write(15, 24);
    sw.write(0, 6);
    sw.write(0, 8);
    sw.write(1, 3);
    sw.write(0, 1);
    sw.write(1, 8);
    // Mapping 0
    sw.write(0, 6);
    sw.write(0, 16);
    sw.write(0, 1);
    sw.write(0, 1);
    sw.write(0, 2);
    sw.write(0, 8);
    sw.write(0, 8);
    sw.write(0, 8);
    // Mode 0 + framing bit
    sw.write(0, 6);
    sw.write(0, 1);
    sw.write(0, 16);
    sw.write(0, 16);
    sw.write(0, 8);
    sw.write(1, 1);

    op.packet = sw.buf.data();
    op.bytes = static_cast<long>(sw.buf.size());
    op.packetno = 2;
    ogg_stream_packetin(&os, &op);
    flush_pages();

    // Audio packets: Vorbis slope window + forward MDCT of 440 Hz sine wave
    double win[N];
    for (int i = 0; i < HALF_N; ++i) {
        double s = std::sin(((i + 0.5) / HALF_N) * (PI_D * 0.5));
        double w = std::sin((PI_D * 0.5) * s * s);
        win[i] = w;
        win[N - 1 - i] = w;
    }

    ogg_int64_t granule = 0;
    for (int blk = 0; blk < NUM_BLOCKS; ++blk) {
        double x[N];
        for (int i = 0; i < N; ++i) {
            double t = static_cast<double>(blk * HALF_N + i) / static_cast<double>(RATE);
            x[i] = 0.55 * std::sin(2.0 * PI_D * 440.0 * t) * win[i];
        }
        BitPackLsb aw;
        aw.write(0, 1); // audio packet
        aw.write(1, 1); // nonzero floor
        aw.write(255, 8);
        aw.write(255, 8);
        aw.write(0, 1); // classbook 0 entry 0
        for (int k = 0; k < 16; ++k) {
            double sum = 0.0;
            for (int i = 0; i < N; ++i) {
                sum += x[i] * std::cos((PI_D / (2.0 * N)) * (2 * i + 1 + HALF_N) * (2 * k + 1));
            }
            double mdct_k = sum * (2.0 / N);
            int q = static_cast<int>(std::floor((mdct_k + 0.75) / 0.125 + 0.5));
            if (q < 0) q = 0;
            if (q > 15) q = 15;
            for (int sh = 3; sh >= 0; --sh) {
                aw.write((static_cast<uint32_t>(q) >> sh) & 1U, 1);
            }
        }
        if (blk > 0) {
            granule += HALF_N;
        }
        op.packet = aw.buf.data();
        op.bytes = static_cast<long>(aw.buf.size());
        op.b_o_s = 0;
        op.e_o_s = (blk + 1 == NUM_BLOCKS) ? 1 : 0;
        op.granulepos = granule;
        op.packetno = 3 + blk;
        ogg_stream_packetin(&os, &op);
    }
    flush_pages();
    ogg_stream_clear(&os);
    return stream_bytes;
}

struct MemOggSource {
    const uint8_t* data = nullptr;
    std::size_t size = 0;
    std::size_t pos = 0;
};

extern "C" std::size_t mem_ogg_read(void* ptr, std::size_t size, std::size_t nmemb, void* ds) {
    auto* src = static_cast<MemOggSource*>(ds);
    if (size == 0 || nmemb == 0 || src->pos >= src->size) {
        return 0;
    }
    std::size_t avail = (src->size - src->pos) / size;
    std::size_t count = nmemb < avail ? nmemb : avail;
    std::memcpy(ptr, src->data + src->pos, count * size);
    src->pos += count * size;
    return count;
}

extern "C" int mem_ogg_seek(void* ds, ogg_int64_t off, int whence) {
    auto* src = static_cast<MemOggSource*>(ds);
    ogg_int64_t base = 0;
    if (whence == SEEK_CUR) {
        base = static_cast<ogg_int64_t>(src->pos);
    } else if (whence == SEEK_END) {
        base = static_cast<ogg_int64_t>(src->size);
    } else if (whence != SEEK_SET) {
        return -1;
    }
    ogg_int64_t next = base + off;
    if (next < 0 || static_cast<std::size_t>(next) > src->size) {
        return -1;
    }
    src->pos = static_cast<std::size_t>(next);
    return 0;
}

extern "C" long mem_ogg_tell(void* ds) {
    return static_cast<long>(static_cast<MemOggSource*>(ds)->pos);
}

int test_ogg_and_vorbis_audio_decode() {
    std::vector<uint8_t> ogg_bytes = build_valid_ogg_vorbis_440hz_stream();
    if (ogg_bytes.size() < 128) {
        std::cerr << "Ogg Vorbis stream unexpectedly small" << std::endl;
        return 1;
    }

    // 1. Corrupt Ogg page CRC must be rejected by `ogg_sync_pageout`
    {
        std::vector<uint8_t> tampered = ogg_bytes;
        tampered[30] ^= 0x5AU;
        ogg_sync_state oy{};
        ogg_sync_init(&oy);
        char* dst = ogg_sync_buffer(&oy, static_cast<long>(tampered.size()));
        std::memcpy(dst, tampered.data(), tampered.size());
        ogg_sync_wrote(&oy, static_cast<long>(tampered.size()));
        ogg_page og{};
        int first_rc = ogg_sync_pageout(&oy, &og);
        ogg_sync_clear(&oy);
        if (first_rc != -1) {
            std::cerr << "expected ogg_sync_pageout to reject tampered page 0 CRC, got " << first_rc << std::endl;
            return 1;
        }
    }

    // 2. Full Vorbis I decode via `ov_open_callbacks` + `ov_read` + `ov_pcm_seek`
    MemOggSource src{ ogg_bytes.data(), ogg_bytes.size(), 0 };
    ov_callbacks cbs{ mem_ogg_read, mem_ogg_seek, nullptr, mem_ogg_tell };
    OggVorbis_File vf{};
    if (ov_open_callbacks(&src, &vf, nullptr, 0, cbs) != 0) {
        std::cerr << "ov_open_callbacks failed on valid Vorbis I stream" << std::endl;
        return 1;
    }

    vorbis_info* vi = ov_info(&vf, -1);
    vorbis_comment* vc = ov_comment(&vf, -1);
    const char* title = vc ? vorbis_comment_query(vc, "TITLE", 0) : nullptr;
    ogg_int64_t total_pcm = ov_pcm_total(&vf, -1);
    if (!vi || vi->channels != 1 || vi->rate != 16000 ||
        !title || std::strcmp(title, "MIND Core 440Hz Tone") != 0 ||
        total_pcm != 896) {
        std::cerr << "ov_info/ov_comment/ov_pcm_total mismatch: total=" << total_pcm << std::endl;
        ov_clear(&vf);
        return 1;
    }

    std::vector<int16_t> pcm(static_cast<std::size_t>(total_pcm), 0);
    std::size_t bytes_got = 0;
    while (bytes_got < pcm.size() * 2) {
        int bitstream = 0;
        long r = ov_read(
            &vf,
            reinterpret_cast<char*>(pcm.data()) + bytes_got,
            static_cast<int>(pcm.size() * 2 - bytes_got),
            0,
            2,
            1,
            &bitstream);
        if (r <= 0) {
            break;
        }
        bytes_got += static_cast<std::size_t>(r);
    }
    if (bytes_got != pcm.size() * 2) {
        std::cerr << "ov_read short read: got " << bytes_got << " bytes" << std::endl;
        ov_clear(&vf);
        return 1;
    }

    int max_abs = 0;
    int zero_crossings = 0;
    for (std::size_t i = 64; i < pcm.size(); ++i) {
        int a = std::abs(static_cast<int>(pcm[i]));
        if (a > max_abs) {
            max_abs = a;
        }
        if ((pcm[i - 1] < 0 && pcm[i] >= 0) || (pcm[i - 1] >= 0 && pcm[i] < 0)) {
            zero_crossings += 1;
        }
    }
    // 832 samples at 16 kHz (~52 ms) of 440 Hz (~22.9 cycles) -> ~45 zero crossings & amplitude ~0.55 * 32767 (~18000)!
    if (max_abs < 8000 || zero_crossings < 30 || zero_crossings > 65) {
        std::cerr << "decoded Vorbis 440 Hz waveform unexpected: peak=" << max_abs
                  << " zc=" << zero_crossings << std::endl;
        ov_clear(&vf);
        return 1;
    }

    // Verify sample-accurate `ov_pcm_seek(&vf, 256)`
    if (ov_pcm_seek(&vf, 256) != 0 || ov_pcm_tell(&vf) != 256) {
        ov_clear(&vf);
        std::cerr << "ov_pcm_seek(256) failed" << std::endl;
        return 1;
    }
    int16_t seek_check[32] = {};
    int bs = 0;
    long sr = ov_read(&vf, reinterpret_cast<char*>(seek_check), sizeof(seek_check), 0, 2, 1, &bs);
    ov_clear(&vf);
    if (sr != static_cast<long>(sizeof(seek_check)) ||
        std::memcmp(seek_check, &pcm[256], sizeof(seek_check)) != 0) {
        std::cerr << "ov_pcm_seek sample mismatch against initial decode" << std::endl;
        return 1;
    }
    return 0;
}

} // namespace

extern "C" int run_fontconfig_unwind_and_audio_sysroot_checks(void) {
    if (test_fontconfig_xml_match_and_render() != 0) {
        return 1;
    }
    if (test_libunwind_backtrace_and_cursor() != 0) {
        return 1;
    }
    if (test_ogg_and_vorbis_audio_decode() != 0) {
        return 1;
    }
    std::cout << "CMAKE_FC_UNWIND_AUDIO PASS" << std::endl;
    return 0;
}
