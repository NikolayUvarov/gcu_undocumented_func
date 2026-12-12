// C++23 static-library target built by CMake + Ninja (`650-DEV-0012`), discovering
// `ICU::uc`, `ICU::i18n`, `ICU::data`, and `harfbuzz::harfbuzz` strictly from `${MIND_SYSROOT_DIR}`
// and verifying Unicode properties, UTF-8/16/32 conversion, NFC/NFD/NFKC/NFKD normalization,
// UAX #9 bidi runs, UAX #29 grapheme break iteration, `ucnv_*` / `uloc_*`, and HarfBuzz OpenType
// `GDEF`/`GSUB`/`GPOS` shaping + FreeType rendering.
#include "guest_api.h"

#include <cstdint>
#include <cstdio>
#include <cstring>
#include <ft2build.h>
#include FT_FREETYPE_H
#include <hb-ft.h>
#include <hb-ot.h>
#include <hb.h>
#include <iostream>
#include <string>
#include <unicode/ubidi.h>
#include <unicode/ubrk.h>
#include <unicode/uchar.h>
#include <unicode/ucnv.h>
#include <unicode/uloc.h>
#include <unicode/unorm2.h>
#include <unicode/ustring.h>
#include <unicode/utf16.h>
#include <unicode/utf8.h>
#include <unicode/utypes.h>
#include <vector>

namespace {

int test_icu_unicode_norm_bidi_and_breaks() {
    // 1. Character properties, scripts, mirroring, and East Asian width
    if (u_charType(U'A') != U_UPPERCASE_LETTER || u_charType(0x0301) != U_NON_SPACING_MARK) {
        std::cerr << "ICU u_charType mismatch" << std::endl;
        return 1;
    }
    if (!u_isalpha(0x05E9) || !u_isdigit(0x0663) || u_charDigitValue(0x0663) != 3) {
        std::cerr << "ICU u_isalpha/u_isdigit/u_charDigitValue mismatch" << std::endl;
        return 1;
    }
    if (u_tolower(0x03A9) != 0x03C9 || u_toupper(0x0434) != 0x0414 || u_charMirror(U'(') != U')') {
        std::cerr << "ICU case/mirror mapping mismatch" << std::endl;
        return 1;
    }
    UErrorCode err = U_ZERO_ERROR;
    if (uscript_getScript(U'A', &err) != USCRIPT_LATIN ||
        uscript_getScript(0x05E9, &err) != USCRIPT_HEBREW ||
        uscript_getScript(0x0628, &err) != USCRIPT_ARABIC ||
        uscript_getScript(0x4E2D, &err) != USCRIPT_HAN ||
        U_FAILURE(err)) {
        std::cerr << "ICU uscript_getScript mismatch" << std::endl;
        return 1;
    }
    if (u_getIntPropertyValue(0x4E2D, UCHAR_EAST_ASIAN_WIDTH) != U_EA_WIDE) {
        std::cerr << "ICU East Asian width mismatch" << std::endl;
        return 1;
    }

    // 2. UTF-8 <-> UTF-16 <-> UTF-32 including astral codepoint U+1F680
    const char* utf8_in = "Hi-\xF0\x9F\x9A\x80!";
    int32_t u16_len = 0;
    err = U_ZERO_ERROR;
    u_strFromUTF8(nullptr, 0, &u16_len, utf8_in, -1, &err);
    if (err != U_BUFFER_OVERFLOW_ERROR || u16_len != 6) {
        std::cerr << "ICU u_strFromUTF8 preflight failed: len=" << u16_len << " err=" << err << std::endl;
        return 1;
    }
    UChar u16_buf[16] = {};
    err = U_ZERO_ERROR;
    u_strFromUTF8(u16_buf, 16, &u16_len, utf8_in, -1, &err);
    if (U_FAILURE(err) || u16_len != 6 || u16_buf[3] != 0xD83D || u16_buf[4] != 0xDE80) {
        std::cerr << "ICU u_strFromUTF8 astral surrogate mismatch" << std::endl;
        return 1;
    }
    UChar32 u32_buf[16] = {};
    int32_t u32_len = 0;
    u_strToUTF32(u32_buf, 16, &u32_len, u16_buf, u16_len, &err);
    if (U_FAILURE(err) || u32_len != 5 || u32_buf[3] != 0x1F680) {
        std::cerr << "ICU u_strToUTF32 astral round-trip failed" << std::endl;
        return 1;
    }
    char utf8_out[32] = {};
    int32_t utf8_out_len = 0;
    u_strToUTF8(utf8_out, 32, &utf8_out_len, u16_buf, u16_len, &err);
    if (U_FAILURE(err) || std::strcmp(utf8_out, utf8_in) != 0) {
        std::cerr << "ICU u_strToUTF8 round-trip failed" << std::endl;
        return 1;
    }

    // 3. NFC / NFD / NFKC normalization (multi-diacritic canonical ordering, Hangul Jamo, ligatures)
    const UNormalizer2* nfc = unorm2_getNFCInstance(&err);
    const UNormalizer2* nfd = unorm2_getNFDInstance(&err);
    const UNormalizer2* nfkc = unorm2_getNFKCInstance(&err);
    if (U_FAILURE(err) || !nfc || !nfd || !nfkc) {
        std::cerr << "ICU unorm2_get*Instance failed" << std::endl;
        return 1;
    }
    // "e\u0301" + "a\u0302\u0323" + Hangul L(1100)+V(1161)+T(11A8) -> "\u00E9\u1EAD\uAC01"
    const UChar nfd_sample[] = { u'e', 0x0301, u'a', 0x0302, 0x0323, 0x1100, 0x1161, 0x11A8 };
    UChar nfc_out[16] = {};
    int32_t nfc_len = unorm2_normalize(nfc, nfd_sample, 8, nfc_out, 16, &err);
    if (U_FAILURE(err) || nfc_len != 3 ||
        nfc_out[0] != 0x00E9 || nfc_out[1] != 0x1EAD || nfc_out[2] != 0xAC01 ||
        !unorm2_isNormalized(nfc, nfc_out, nfc_len, &err)) {
        std::cerr << "ICU NFC normalization mismatch: len=" << nfc_len << std::endl;
        return 1;
    }
    UChar nfd_back[16] = {};
    int32_t nfd_len = unorm2_normalize(nfd, nfc_out, nfc_len, nfd_back, 16, &err);
    // In canonical order, ccc(0x0323)=220 precedes ccc(0x0302)=230!
    if (U_FAILURE(err) || nfd_len != 8 || nfd_back[3] != 0x0323 || nfd_back[4] != 0x0302) {
        std::cerr << "ICU NFD canonical ordering mismatch" << std::endl;
        return 1;
    }
    const UChar compat_in[] = { 0xFB01, u'l', u'e', 0x00B2 }; // "ﬁle²"
    UChar nfkc_out[16] = {};
    int32_t nfkc_len = unorm2_normalize(nfkc, compat_in, 4, nfkc_out, 16, &err);
    if (U_FAILURE(err) || nfkc_len != 5 ||
        nfkc_out[0] != u'f' || nfkc_out[1] != u'i' || nfkc_out[4] != u'2') {
        std::cerr << "ICU NFKC compatibility decomposition mismatch" << std::endl;
        return 1;
    }

    // 4. UAX #9 Bidirectional Algorithm: mixed English + Hebrew ("Hi \u05E9\u05DC 7")
    const UChar bidi_text[] = { u'H', u'i', u' ', 0x05E9, 0x05DC, u' ', u'7' };
    UBiDi* bidi = ubidi_open();
    if (!bidi) {
        return 1;
    }
    ubidi_setPara(bidi, bidi_text, 7, UBIDI_DEFAULT_LTR, nullptr, &err);
    if (U_FAILURE(err) || ubidi_getDirection(bidi) != UBIDI_MIXED || ubidi_getParaLevel(bidi) != 0) {
        ubidi_close(bidi);
        std::cerr << "ICU ubidi_setPara mixed direction check failed" << std::endl;
        return 1;
    }
    int32_t run_limit = 0;
    UBiDiLevel run_lvl = 0xFF;
    ubidi_getLogicalRun(bidi, 0, &run_limit, &run_lvl);
    if (run_limit != 3 || run_lvl != 0 ||
        ubidi_getLevelAt(bidi, 3) != 1 || ubidi_getLevelAt(bidi, 4) != 1 ||
        ubidi_getLevelAt(bidi, 5) != 1 || ubidi_getLevelAt(bidi, 6) != 2) {
        ubidi_close(bidi);
        std::cerr << "ICU ubidi logical run level mismatch: limit=" << run_limit << " lvl=" << int(run_lvl) << std::endl;
        return 1;
    }
    UChar reordered[16] = {};
    int32_t reord_len = ubidi_writeReordered(bidi, reordered, 16, UBIDI_DO_MIRRORING, &err);
    ubidi_close(bidi);
    // Per UAX #9 W7/N1/I1/L2, "Hi \u05E9\u05DC 7" has levels [0,0,0,1,1,1,2] -> visual "Hi 7 \u05DC\u05E9".
    if (U_FAILURE(err) || reord_len != 7 ||
        reordered[3] != u'7' || reordered[4] != u' ' ||
        reordered[5] != 0x05DC || reordered[6] != 0x05E9) {
        std::cerr << "ICU ubidi_writeReordered visual reversal mismatch" << std::endl;
        return 1;
    }

    // 5. UAX #29 Grapheme Break Iteration ("e\u0301!") -> 2 grapheme clusters (offsets 0 -> 2 -> 3)
    const UChar brk_text[] = { u'e', 0x0301, u'!' };
    UBreakIterator* bi = ubrk_open(UBRK_CHARACTER, "en_US", brk_text, 3, &err);
    if (U_FAILURE(err) || !bi) {
        std::cerr << "ICU ubrk_open failed" << std::endl;
        return 1;
    }
    int32_t b0 = ubrk_first(bi);
    int32_t b1 = ubrk_next(bi);
    int32_t b2 = ubrk_next(bi);
    int32_t b3 = ubrk_next(bi);
    ubrk_close(bi);
    if (b0 != 0 || b1 != 2 || b2 != 3 || b3 != UBRK_DONE) {
        std::cerr << "ICU grapheme break boundaries mismatch: " << b0 << "," << b1 << "," << b2 << "," << b3 << std::endl;
        return 1;
    }

    // 6. `ucnv_*` ISO-8859-1 converter & `uloc_toLanguageTag`
    UConverter* cnv = ucnv_open("ISO-8859-1", &err);
    if (U_FAILURE(err) || !cnv) {
        std::cerr << "ICU ucnv_open(ISO-8859-1) failed" << std::endl;
        return 1;
    }
    const char latin1_cafe[] = { 'C', 'a', 'f', static_cast<char>(0xE9) };
    UChar cafe_u16[8] = {};
    int32_t c_u16_len = ucnv_toUChars(cnv, cafe_u16, 8, latin1_cafe, 4, &err);
    char latin1_back[8] = {};
    int32_t c_b_len = ucnv_fromUChars(cnv, latin1_back, 8, cafe_u16, c_u16_len, &err);
    ucnv_close(cnv);
    if (U_FAILURE(err) || c_u16_len != 4 || cafe_u16[3] != 0x00E9 ||
        c_b_len != 4 || static_cast<uint8_t>(latin1_back[3]) != 0xE9U) {
        std::cerr << "ICU ISO-8859-1 conversion round-trip failed" << std::endl;
        return 1;
    }
    char bcp47[32] = {};
    int32_t tag_len = uloc_toLanguageTag("zh_Hans_CN", bcp47, 32, TRUE, &err);
    if (U_FAILURE(err) || tag_len <= 0 || std::strcmp(bcp47, "zh-Hans-CN") != 0) {
        std::cerr << "ICU uloc_toLanguageTag mismatch: '" << bcp47 << "'" << std::endl;
        return 1;
    }
    return 0;
}

// ---------------------------------------------------------------------------
// Synthetic OpenType `.ttf` with `GDEF`, `GSUB` (`liga`), and `GPOS` (`kern` + `mark`)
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

std::vector<uint8_t> rect_glyf(int16_t x0, int16_t y0, int16_t x1, int16_t y1) {
    std::vector<uint8_t> g;
    put_i16(g, 1); // 1 contour
    put_i16(g, x0);
    put_i16(g, y0);
    put_i16(g, x1);
    put_i16(g, y1);
    put_u16(g, 3); // endPtsOfContours[0] = 3
    put_u16(g, 0); // instructionLength = 0
    for (int i = 0; i < 4; ++i) {
        g.push_back(0x01U); // on-curve, 16-bit deltas
    }
    // Clockwise rectangle: (x0,y0) -> (x0,y1) -> (x1,y1) -> (x1,y0)
    put_i16(g, x0);
    put_i16(g, 0);
    put_i16(g, static_cast<int16_t>(x1 - x0));
    put_i16(g, 0);

    put_i16(g, y0);
    put_i16(g, static_cast<int16_t>(y1 - y0));
    put_i16(g, 0);
    put_i16(g, static_cast<int16_t>(y0 - y1));
    while ((g.size() & 3U) != 0) {
        g.push_back(0);
    }
    return g;
}

std::vector<uint8_t> build_opentype_shaping_ttf() {
    // Glyphs:
    // 0 = .notdef, 1 = 'f', 2 = 'i', 3 = 'fi' (ligature), 4 = 'A', 5 = 'V',
    // 6 = U+0301 combining acute (GDEF Mark=3), 7 = U+05E9 ('ש'), 8 = U+05DC ('ל')
    const std::vector<uint8_t> glyphs[9] = {
        rect_glyf(40, 0, 400, 700),
        rect_glyf(50, 0, 310, 740),
        rect_glyf(80, 0, 200, 700),
        rect_glyf(50, 0, 530, 740),
        rect_glyf(30, 0, 610, 720),
        rect_glyf(30, 0, 590, 720),
        rect_glyf(-70, 560, 70, 720),
        rect_glyf(40, 0, 520, 680),
        rect_glyf(50, 0, 450, 760),
    };
    const uint16_t advances[9] = { 500, 360, 280, 580, 640, 620, 0, 560, 500 };

    std::vector<uint8_t> glyf;
    std::vector<uint8_t> loca;
    for (int i = 0; i < 9; ++i) {
        put_u32(loca, static_cast<uint32_t>(glyf.size()));
        glyf.insert(glyf.end(), glyphs[i].begin(), glyphs[i].end());
    }
    put_u32(loca, static_cast<uint32_t>(glyf.size()));

    std::vector<uint8_t> head;
    put_u32(head, 0x00010000U);
    put_u32(head, 0x00010000U);
    put_u32(head, 0);
    put_u32(head, 0x5F0F3CF5U);
    put_u16(head, 0x000BU);
    put_u16(head, 1000U); // unitsPerEm = 1000
    for (int i = 0; i < 4; ++i) {
        put_u32(head, 0);
    }
    put_i16(head, -70);
    put_i16(head, -200);
    put_i16(head, 610);
    put_i16(head, 760);
    put_u16(head, 0);
    put_u16(head, 8);
    put_i16(head, 2);
    put_i16(head, 1); // long loca
    put_i16(head, 0);

    std::vector<uint8_t> maxp;
    put_u32(maxp, 0x00010000U);
    put_u16(maxp, 9U);
    while (maxp.size() < 32) {
        put_u16(maxp, 0);
    }

    std::vector<uint8_t> hhea;
    put_u32(hhea, 0x00010000U);
    put_i16(hhea, 800);
    put_i16(hhea, -200);
    put_i16(hhea, 100);
    put_u16(hhea, 640);
    while (hhea.size() < 34) {
        put_u16(hhea, 0);
    }
    put_u16(hhea, 9U);

    std::vector<uint8_t> hmtx;
    for (int i = 0; i < 9; ++i) {
        put_u16(hmtx, advances[i]);
        put_i16(hmtx, 30);
    }

    // `cmap` Format 12 (Platform 3, Encoding 10) mapping our test Unicode codepoints
    struct CmapPair { uint32_t cp; uint32_t gid; };
    const CmapPair pairs[7] = {
        { 0x0041, 4 }, // 'A'
        { 0x0056, 5 }, // 'V'
        { 0x0066, 1 }, // 'f'
        { 0x0069, 2 }, // 'i'
        { 0x0301, 6 }, // combining acute
        { 0x05DC, 8 }, // 'ל'
        { 0x05E9, 7 }, // 'ש'
    };
    std::vector<uint8_t> cmap;
    put_u16(cmap, 0);
    put_u16(cmap, 1);
    put_u16(cmap, 3);
    put_u16(cmap, 10);
    put_u32(cmap, 12); // subtable offset
    put_u16(cmap, 12); // format 12
    put_u16(cmap, 0);
    put_u32(cmap, 16 + 7 * 12);
    put_u32(cmap, 0);
    put_u32(cmap, 7);
    for (int i = 0; i < 7; ++i) {
        put_u32(cmap, pairs[i].cp);
        put_u32(cmap, pairs[i].cp);
        put_u32(cmap, pairs[i].gid);
    }

    // `GDEF` v1.0 with ClassDef Format 1 covering GIDs 1..=8 (3=Ligature -> 2, 6=Mark -> 3, others=Base -> 1)
    std::vector<uint8_t> gdef;
    put_u16(gdef, 1);
    put_u16(gdef, 0);
    put_u16(gdef, 12); // glyphClassDefOffset
    put_u16(gdef, 0);  // attachListOffset
    put_u16(gdef, 0);  // ligCaretListOffset
    put_u16(gdef, 0);  // markAttachClassDefOffset
    // ClassDef Format 1 at offset 12:
    put_u16(gdef, 1);
    put_u16(gdef, 1); // startGlyphID = 1
    put_u16(gdef, 8); // glyphCount = 8 (GIDs 1..=8)
    const uint16_t gclasses[8] = { 1, 1, 2, 1, 1, 3, 1, 1 };
    for (int i = 0; i < 8; ++i) {
        put_u16(gdef, gclasses[i]);
    }

    // `GSUB` v1.0 with feature `'liga'` -> Lookup 0 (Type 4 Ligature Format 1: GID 1 + GID 2 -> GID 3)
    std::vector<uint8_t> gsub;
    put_u16(gsub, 1);
    put_u16(gsub, 0);
    put_u16(gsub, 10); // scriptListOffset (empty ScriptList at 10)
    put_u16(gsub, 12); // featureListOffset at 12
    put_u16(gsub, 26); // lookupListOffset at 26
    // ScriptList at 10 (2 bytes):
    put_u16(gsub, 0);
    // FeatureList at 12 (14 bytes: count=1, tag='liga', feat_off=8 -> FeatureTable at 20: params=0, lcount=1, lidx=0):
    put_u16(gsub, 1);
    put_u32(gsub, HB_TAG('l', 'i', 'g', 'a'));
    put_u16(gsub, 8);
    put_u16(gsub, 0);
    put_u16(gsub, 1);
    put_u16(gsub, 0);
    // LookupList at 26 (count=1, loff[0]=4 -> Lookup 0 at 30):
    put_u16(gsub, 1);
    put_u16(gsub, 4);
    // Lookup 0 at 30 (type=4, flag=0x0008 IGNORE_MARKS, subCount=1, subOff[0]=8 -> Subtable at 38):
    put_u16(gsub, 4);
    put_u16(gsub, 0x0008);
    put_u16(gsub, 1);
    put_u16(gsub, 8);
    // LigatureSubstFormat1 at 38:
    // fmt=1, covOff=18 (at 56), ligSetCount=1, ligSetOff[0]=8 (at 46)
    put_u16(gsub, 1);
    put_u16(gsub, 18);
    put_u16(gsub, 1);
    put_u16(gsub, 8);
    // LigatureSet at 46: ligCount=1, ligOff[0]=4 (at 50)
    put_u16(gsub, 1);
    put_u16(gsub, 4);
    // Ligature at 50 (6 bytes): ligGlyph=3, compCount=2, comp[1]=2
    put_u16(gsub, 3);
    put_u16(gsub, 2);
    put_u16(gsub, 2);
    // Coverage Format 1 at 56: fmt=1, count=1, glyph[0]=1
    put_u16(gsub, 1);
    put_u16(gsub, 1);
    put_u16(gsub, 1);

    // `GPOS` v1.0 with features `'kern'` -> Lookup 0 (PairPos Format 1: GID 4 + GID 5 -> x_advance -= 100)
    // and `'mark'` -> Lookup 1 (MarkBasePos Format 1: Mark GID 6 anchor(0,560) -> Base GID 4 anchor(320,760))
    std::vector<uint8_t> gpos;
    put_u16(gpos, 1);
    put_u16(gpos, 0);
    put_u16(gpos, 10); // scriptListOffset
    put_u16(gpos, 12); // featureListOffset
    put_u16(gpos, 38); // lookupListOffset
    // ScriptList at 10 (2 bytes):
    put_u16(gpos, 0);
    // FeatureList at 12 (26 bytes: 2 features: 'kern' -> feat at +14 (26), 'mark' -> feat at +20 (32)):
    put_u16(gpos, 2);
    put_u32(gpos, HB_TAG('k', 'e', 'r', 'n'));
    put_u16(gpos, 14);
    put_u32(gpos, HB_TAG('m', 'a', 'r', 'k'));
    put_u16(gpos, 20);
    // Feature 0 at 26 (6 bytes):
    put_u16(gpos, 0);
    put_u16(gpos, 1);
    put_u16(gpos, 0);
    // Feature 1 at 32 (6 bytes):
    put_u16(gpos, 0);
    put_u16(gpos, 1);
    put_u16(gpos, 1);
    // LookupList at 38 (6 bytes: count=2, loff[0]=6 -> 44, loff[1]=38 -> 76):
    put_u16(gpos, 2);
    put_u16(gpos, 6);
    put_u16(gpos, 38);
    // Lookup 0 at 44 (8 bytes: type=2 PairPos, flag=0x0008 IGNORE_MARKS, subCount=1, subOff=8 -> 52):
    put_u16(gpos, 2);
    put_u16(gpos, 0x0008);
    put_u16(gpos, 1);
    put_u16(gpos, 8);
    // PairPosFormat1 at 52 (24 bytes -> ends at 76):
    // fmt=1, covOff=18 (at 70), vf1=0x0004 (XAdvance), vf2=0, pairSetCount=1, pairSetOff[0]=12 (at 64)
    put_u16(gpos, 1);
    put_u16(gpos, 18);
    put_u16(gpos, 0x0004);
    put_u16(gpos, 0x0000);
    put_u16(gpos, 1);
    put_u16(gpos, 12);
    // PairSet at 64 (6 bytes): count=1, secondGlyph=5 ('V'), xAdvance1=-100
    put_u16(gpos, 1);
    put_u16(gpos, 5);
    put_i16(gpos, -100);
    // Coverage Format 1 at 70 (6 bytes): fmt=1, count=1, glyph=4 ('A')
    put_u16(gpos, 1);
    put_u16(gpos, 1);
    put_u16(gpos, 4);

    // Lookup 1 at 76 (8 bytes: type=4 MarkBasePos, flag=0, subCount=1, subOff=8 -> 84):
    put_u16(gpos, 4);
    put_u16(gpos, 0);
    put_u16(gpos, 1);
    put_u16(gpos, 8);
    // MarkBasePosFormat1 at 84:
    // header (12 bytes): fmt=1, markCovOff=12 (at 96), baseCovOff=18 (at 102), markClassCount=1,
    // markArrayOff=24 (at 108), baseArrayOff=36 (at 120)
    put_u16(gpos, 1);
    put_u16(gpos, 12);
    put_u16(gpos, 18);
    put_u16(gpos, 1);
    put_u16(gpos, 24);
    put_u16(gpos, 36);
    // MarkCoverage at 96 (6 bytes): fmt=1, count=1, glyph=6 (combining acute)
    put_u16(gpos, 1);
    put_u16(gpos, 1);
    put_u16(gpos, 6);
    // BaseCoverage at 102 (6 bytes): fmt=1, count=1, glyph=4 ('A')
    put_u16(gpos, 1);
    put_u16(gpos, 1);
    put_u16(gpos, 4);
    // MarkArray at 108 (12 bytes): count=1, class=0, markAnchorOff=6 -> Anchor1(fmt=1, x=0, y=560)
    put_u16(gpos, 1);
    put_u16(gpos, 0);
    put_u16(gpos, 6);
    put_u16(gpos, 1);
    put_i16(gpos, 0);
    put_i16(gpos, 560);
    // BaseArray at 120 (10 bytes): count=1, baseAnchorOff[0]=4 -> Anchor1(fmt=1, x=320, y=760)
    put_u16(gpos, 1);
    put_u16(gpos, 4);
    put_u16(gpos, 1);
    put_i16(gpos, 320);
    put_i16(gpos, 760);

    struct Rec { uint32_t tag; const std::vector<uint8_t>* buf; };
    const Rec recs[9] = {
        { HB_TAG('G', 'D', 'E', 'F'), &gdef },
        { HB_TAG('G', 'P', 'O', 'S'), &gpos },
        { HB_TAG('G', 'S', 'U', 'B'), &gsub },
        { HB_TAG('c', 'm', 'a', 'p'), &cmap },
        { HB_TAG('g', 'l', 'y', 'f'), &glyf },
        { HB_TAG('h', 'e', 'a', 'd'), &head },
        { HB_TAG('h', 'h', 'e', 'a'), &hhea },
        { HB_TAG('h', 'm', 't', 'x'), &hmtx },
        { HB_TAG('l', 'o', 'c', 'a'), &loca },
    };
    // Add `maxp` too (10 tables sorted by tag):
    const Rec all_recs[10] = {
        recs[0], recs[1], recs[2], recs[3], recs[4],
        recs[5], recs[6], recs[7], recs[8],
        { HB_TAG('m', 'a', 'x', 'p'), &maxp },
    };

    std::vector<uint8_t> ttf;
    put_u32(ttf, 0x00010000U);
    put_u16(ttf, 10U);
    put_u16(ttf, 128U);
    put_u16(ttf, 3U);
    put_u16(ttf, 32U);

    uint32_t cur_off = 12U + 10U * 16U;
    for (int i = 0; i < 10; ++i) {
        put_u32(ttf, all_recs[i].tag);
        put_u32(ttf, 0U);
        put_u32(ttf, cur_off);
        uint32_t sz = static_cast<uint32_t>(all_recs[i].buf->size());
        put_u32(ttf, sz);
        cur_off += (sz + 3U) & ~3U;
    }
    for (int i = 0; i < 10; ++i) {
        ttf.insert(ttf.end(), all_recs[i].buf->begin(), all_recs[i].buf->end());
        while ((ttf.size() & 3U) != 0) {
            ttf.push_back(0);
        }
    }
    return ttf;
}

int test_harfbuzz_shaping_and_freetype_render() {
    std::vector<uint8_t> ttf = build_opentype_shaping_ttf();

    FT_Library ft_lib = nullptr;
    if (FT_Init_FreeType(&ft_lib) != 0 || !ft_lib) {
        std::cerr << "FT_Init_FreeType failed in HarfBuzz test" << std::endl;
        return 1;
    }
    FT_Face ft_face = nullptr;
    if (FT_New_Memory_Face(ft_lib, ttf.data(), static_cast<FT_Long>(ttf.size()), 0, &ft_face) != 0 || !ft_face) {
        FT_Done_FreeType(ft_lib);
        std::cerr << "FT_New_Memory_Face failed on OpenType test font" << std::endl;
        return 1;
    }
    if (FT_Set_Pixel_Sizes(ft_face, 0, 32) != 0) {
        FT_Done_Face(ft_face);
        FT_Done_FreeType(ft_lib);
        return 1;
    }

    hb_font_t* hb_font = hb_ft_font_create_referenced(ft_face);
    hb_face_t* hb_face = hb_font_get_face(hb_font);
    if (!hb_font || !hb_face ||
        !hb_ot_layout_has_glyph_classes(hb_face) ||
        !hb_ot_layout_has_substitution(hb_face) ||
        !hb_ot_layout_has_positioning(hb_face)) {
        hb_font_destroy(hb_font);
        FT_Done_Face(ft_face);
        FT_Done_FreeType(ft_lib);
        std::cerr << "HarfBuzz OpenType table detection failed" << std::endl;
        return 1;
    }

    // 1. Shape "fiA\u0301V" (5 codepoints -> 4 glyphs with `liga` + `kern` across mark + `mark` attachment)
    const char* sample = "fiA\xCC\x81V";
    hb_buffer_t* buf = hb_buffer_create();
    hb_buffer_add_utf8(buf, sample, -1, 0, -1);
    hb_buffer_guess_segment_properties(buf);
    hb_shape(hb_font, buf, nullptr, 0);

    unsigned int glyph_count = 0;
    hb_glyph_info_t* infos = hb_buffer_get_glyph_infos(buf, &glyph_count);
    hb_glyph_position_t* pos = hb_buffer_get_glyph_positions(buf, &glyph_count);
    // At 32px / 1000 upem (`x_scale = 2048`), unkerned 'A' advance (640) is ~1311, kerned (640-100=540) is ~1106!
    if (glyph_count != 4 || !infos || !pos ||
        infos[0].codepoint != 3 ||
        infos[1].codepoint != 4 ||
        infos[2].codepoint != 6 ||
        infos[3].codepoint != 5 ||
        pos[1].x_advance >= 1200 || pos[1].x_advance <= 1000 ||
        pos[2].x_advance != 0 || pos[2].y_offset <= 200) {
        std::cerr << "HarfBuzz GSUB/GPOS shaping mismatch: count=" << glyph_count << std::endl;
        hb_buffer_destroy(buf);
        hb_font_destroy(hb_font);
        FT_Done_Face(ft_face);
        FT_Done_FreeType(ft_lib);
        return 1;
    }

    // Rasterize the shaped glyphs onto a 160x64 8-bit grayscale buffer via FreeType
    const int W = 160;
    const int H = 64;
    std::vector<uint8_t> canvas(static_cast<std::size_t>(W * H), 0);
    int pen_x_26_6 = 8 * 64;
    int baseline_y = 48;
    int lit_pixels = 0;
    for (unsigned int k = 0; k < glyph_count; ++k) {
        if (FT_Load_Glyph(ft_face, infos[k].codepoint, FT_LOAD_RENDER) != 0) {
            hb_buffer_destroy(buf);
            hb_font_destroy(hb_font);
            FT_Done_Face(ft_face);
            FT_Done_FreeType(ft_lib);
            return 1;
        }
        int gx = ((pen_x_26_6 + pos[k].x_offset + 32) >> 6) + ft_face->glyph->bitmap_left;
        int gy = baseline_y - ((pos[k].y_offset + 32) >> 6) - ft_face->glyph->bitmap_top;
        const FT_Bitmap& bm = ft_face->glyph->bitmap;
        for (unsigned int r = 0; r < bm.rows; ++r) {
            int dy = gy + static_cast<int>(r);
            if (dy < 0 || dy >= H) {
                continue;
            }
            for (unsigned int c = 0; c < bm.width; ++c) {
                int dx = gx + static_cast<int>(c);
                if (dx < 0 || dx >= W) {
                    continue;
                }
                uint8_t cov = bm.buffer[static_cast<int>(r) * bm.pitch + static_cast<int>(c)];
                if (cov > canvas[static_cast<std::size_t>(dy * W + dx)]) {
                    canvas[static_cast<std::size_t>(dy * W + dx)] = cov;
                }
            }
        }
        pen_x_26_6 += pos[k].x_advance;
    }
    for (uint8_t px : canvas) {
        if (px > 0) {
            lit_pixels += 1;
        }
    }
    if (lit_pixels < 100) {
        std::cerr << "HarfBuzz + FreeType rendered too few pixels: " << lit_pixels << std::endl;
        hb_buffer_destroy(buf);
        hb_font_destroy(hb_font);
        FT_Done_Face(ft_face);
        FT_Done_FreeType(ft_lib);
        return 1;
    }

    // 2. Disable `liga` via `hb_feature_from_string("-liga", -1, &no_liga)` -> 5 glyphs [1, 2, 4, 6, 5]
    hb_feature_t no_liga{};
    if (!hb_feature_from_string("-liga", -1, &no_liga)) {
        hb_buffer_destroy(buf);
        hb_font_destroy(hb_font);
        FT_Done_Face(ft_face);
        FT_Done_FreeType(ft_lib);
        return 1;
    }
    hb_buffer_clear_contents(buf);
    hb_buffer_add_utf8(buf, sample, -1, 0, -1);
    hb_buffer_guess_segment_properties(buf);
    hb_shape(hb_font, buf, &no_liga, 1);
    infos = hb_buffer_get_glyph_infos(buf, &glyph_count);
    if (glyph_count != 5 || !infos || infos[0].codepoint != 1 || infos[1].codepoint != 2) {
        std::cerr << "HarfBuzz -liga feature override failed: count=" << glyph_count << std::endl;
        hb_buffer_destroy(buf);
        hb_font_destroy(hb_font);
        FT_Done_Face(ft_face);
        FT_Done_FreeType(ft_lib);
        return 1;
    }

    // 3. RTL Hebrew segment "\u05E9\u05DC" -> auto-detected `HB_DIRECTION_RTL` + `HB_SCRIPT_HEBREW` + reversed visual glyphs [8, 7]
    hb_buffer_clear_contents(buf);
    hb_buffer_add_utf8(buf, "\xD7\xA9\xD7\x9C", -1, 0, -1);
    hb_buffer_guess_segment_properties(buf);
    if (hb_buffer_get_direction(buf) != HB_DIRECTION_RTL ||
        hb_buffer_get_script(buf) != HB_SCRIPT_HEBREW) {
        std::cerr << "HarfBuzz RTL Hebrew segment property guess failed" << std::endl;
        hb_buffer_destroy(buf);
        hb_font_destroy(hb_font);
        FT_Done_Face(ft_face);
        FT_Done_FreeType(ft_lib);
        return 1;
    }
    hb_shape(hb_font, buf, nullptr, 0);
    infos = hb_buffer_get_glyph_infos(buf, &glyph_count);
    bool rtl_ok = (glyph_count == 2 && infos && infos[0].codepoint == 8 && infos[1].codepoint == 7);

    hb_buffer_destroy(buf);
    hb_font_destroy(hb_font);
    FT_Done_Face(ft_face);
    FT_Done_FreeType(ft_lib);

    if (!rtl_ok) {
        std::cerr << "HarfBuzz RTL visual glyph reversal failed" << std::endl;
        return 1;
    }
    return 0;
}

} // namespace

extern "C" int run_icu_and_harfbuzz_sysroot_checks(void) {
    if (test_icu_unicode_norm_bidi_and_breaks() != 0) {
        return 1;
    }
    if (test_harfbuzz_shaping_and_freetype_render() != 0) {
        return 1;
    }
    std::cout << "CMAKE_ICU_HARFBUZZ PASS" << std::endl;
    return 0;
}
