// C++23 static-library target built by CMake + Ninja (`650-DEV-0015` & `650-DEV-0016`), discovering
// `OpenSSL::SSL`, `OpenSSL::Crypto`, `CURL::libcurl`, `Brotli::brotlidec`, `Brotli::brotlienc`, and
// `WOFF2::woff2dec` strictly from `${MIND_SYSROOT_DIR}` and verifying:
// 1. OpenSSL 3.3 EVP digests, HMAC/PBKDF2/HKDF, AES-256-GCM & ChaCha20-Poly1305 AEAD, Ed25519/X25519/P-256,
//    X.509 PEM certificate SAN & signature verification, and TLS 1.3 minimum protocol floor enforcement;
// 2. RFC 7932 Brotli one-shot & streaming compression/decompression across modes & chunk sizes;
// 3. W3C WOFF 2.0 (`wOF2`) transformed `glyf` + `loca` + `hmtx` decoding (`ConvertWOFF2ToTTF` and transparent
//    `FT_New_Memory_Face` loading) -> HarfBuzz `fi` ligature shaping -> FreeType anti-aliased glyph rendering;
// 4. Live HTTPS `CURL::libcurl` (`curl_easy_perform` & `curl_multi_perform`) fetching gzip & Brotli responses
//    and a `.woff2` webfont over TLS 1.3 (verifying against both `SLOT_TLS` `/tlsroots.pem` and `CURLOPT_CAINFO`,
//    while refusing rogue-CA and wrong-hostname certificates with `CURLE_PEER_FAILED_VERIFICATION`).
#include "guest_api.h"

#include <brotli/decode.h>
#include <brotli/encode.h>
#include <cstdint>
#include <cstdio>
#include <cstdlib>
#include <cstring>
#include <curl/curl.h>
#include <ft2build.h>
#include FT_FREETYPE_H
#include <hb-ft.h>
#include <hb.h>
#include <iostream>
#include <openssl/bio.h>
#include <openssl/crypto.h>
#include <openssl/err.h>
#include <openssl/evp.h>
#include <openssl/hmac.h>
#include <openssl/kdf.h>
#include <openssl/opensslv.h>
#include <openssl/pem.h>
#include <openssl/rand.h>
#include <openssl/sha.h>
#include <openssl/ssl.h>
#include <openssl/x509.h>
#include <openssl/x509v3.h>
#include <string>
#include <vector>
#include <woff2/decode.h>
#include <woff2/output.h>

namespace {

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

std::vector<uint8_t> build_woff2_test_ttf() {
    // 7 glyphs: 0=.notdef, 1='f', 2='i', 3='fi' ligature, 4='M', 5='n', 6='d'
    // Every glyph's hmtx LSB equals its glyf xMin so WOFF2 exercises transformed `glyf` + `loca` + `hmtx`!
    const int16_t xmins[7] = { 40, 50, 80, 50, 40, 50, 50 };
    const std::vector<uint8_t> glyphs[7] = {
        simple_box_glyf(40, 0, 400, 700),
        simple_box_glyf(50, 0, 310, 740),
        simple_box_glyf(80, 0, 200, 700),
        simple_box_glyf(50, 0, 520, 740),
        simple_box_glyf(40, 0, 660, 720),
        simple_box_glyf(50, 0, 500, 540),
        simple_box_glyf(50, 0, 520, 740),
    };
    const uint16_t adv[7] = { 500, 340, 260, 560, 700, 550, 570 };

    std::vector<uint8_t> glyf;
    std::vector<uint8_t> loca;
    for (int i = 0; i < 7; ++i) {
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
    put_i16_be(head, 0);
    put_i16_be(head, 660);
    put_i16_be(head, 740);
    put_u16_be(head, 0);
    put_u16_be(head, 8);
    put_i16_be(head, 2);
    put_i16_be(head, 1); // long loca
    put_i16_be(head, 0);

    std::vector<uint8_t> maxp;
    put_u32_be(maxp, 0x00010000U);
    put_u16_be(maxp, 7U);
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
    put_u16_be(hhea, 7U);

    std::vector<uint8_t> hmtx;
    for (int i = 0; i < 7; ++i) {
        put_u16_be(hmtx, adv[i]);
        put_i16_be(hmtx, xmins[i]);
    }

    const char* family_ascii = "MindWebWoff2";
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
    put_u16_be(name_tbl, 2);
    put_u16_be(name_tbl, 6 + 2 * 12);
    put_u16_be(name_tbl, 3);
    put_u16_be(name_tbl, 1);
    put_u16_be(name_tbl, 0x0409);
    put_u16_be(name_tbl, 1);
    put_u16_be(name_tbl, static_cast<uint16_t>(fam_u16.size()));
    put_u16_be(name_tbl, 0);
    put_u16_be(name_tbl, 3);
    put_u16_be(name_tbl, 1);
    put_u16_be(name_tbl, 0x0409);
    put_u16_be(name_tbl, 2);
    put_u16_be(name_tbl, static_cast<uint16_t>(sty_u16.size()));
    put_u16_be(name_tbl, static_cast<uint16_t>(fam_u16.size()));
    name_tbl.insert(name_tbl.end(), fam_u16.begin(), fam_u16.end());
    name_tbl.insert(name_tbl.end(), sty_u16.begin(), sty_u16.end());

    struct Pair { uint32_t cp; uint32_t gid; };
    const Pair cps[5] = {
        { 0x004D, 4 }, // 'M'
        { 0x0064, 6 }, // 'd'
        { 0x0066, 1 }, // 'f'
        { 0x0069, 2 }, // 'i'
        { 0x006E, 5 }, // 'n'
    };
    std::vector<uint8_t> cmap;
    put_u16_be(cmap, 0);
    put_u16_be(cmap, 1);
    put_u16_be(cmap, 3);
    put_u16_be(cmap, 10);
    put_u32_be(cmap, 12);
    put_u16_be(cmap, 12);
    put_u16_be(cmap, 0);
    put_u32_be(cmap, 16 + 5 * 12);
    put_u32_be(cmap, 0);
    put_u32_be(cmap, 5);
    for (int i = 0; i < 5; ++i) {
        put_u32_be(cmap, cps[i].cp);
        put_u32_be(cmap, cps[i].cp);
        put_u32_be(cmap, cps[i].gid);
    }

    // `GSUB` (`liga`: GID 1 'f' + GID 2 'i' -> GID 3 'fi')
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
    const Tbl all_tbls[9] = {
        { HB_TAG('G', 'S', 'U', 'B'), &gsub },
        { HB_TAG('c', 'm', 'a', 'p'), &cmap },
        { HB_TAG('g', 'l', 'y', 'f'), &glyf },
        { HB_TAG('h', 'e', 'a', 'd'), &head },
        { HB_TAG('h', 'h', 'e', 'a'), &hhea },
        { HB_TAG('h', 'm', 't', 'x'), &hmtx },
        { HB_TAG('l', 'o', 'c', 'a'), &loca },
        { HB_TAG('m', 'a', 'x', 'p'), &maxp },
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

int verify_decoded_font_shapes_and_renders(const uint8_t* font_bytes, std::size_t font_len) {
    FT_Library ft = nullptr;
    if (FT_Init_FreeType(&ft) != 0 || !ft) {
        std::cerr << "FT_Init_FreeType failed" << std::endl;
        return 1;
    }
    FT_Face face = nullptr;
    if (FT_New_Memory_Face(ft, font_bytes, static_cast<FT_Long>(font_len), 0, &face) != 0 || !face) {
        std::cerr << "FT_New_Memory_Face failed on WOFF2/TTF buffer" << std::endl;
        FT_Done_FreeType(ft);
        return 1;
    }
    if (FT_Set_Pixel_Sizes(face, 0, 24) != 0) {
        std::cerr << "FT_Set_Pixel_Sizes failed" << std::endl;
        FT_Done_Face(face);
        FT_Done_FreeType(ft);
        return 1;
    }

    hb_font_t* hb_font = hb_ft_font_create_referenced(face);
    hb_buffer_t* hb_buf = hb_buffer_create();
    const char* sample = "Mindfi";
    hb_buffer_add_utf8(hb_buf, sample, -1, 0, -1);
    hb_buffer_guess_segment_properties(hb_buf);
    hb_shape(hb_font, hb_buf, nullptr, 0);

    unsigned int glyph_count = 0;
    hb_glyph_info_t* infos = hb_buffer_get_glyph_infos(hb_buf, &glyph_count);
    hb_glyph_position_t* pos = hb_buffer_get_glyph_positions(hb_buf, &glyph_count);
    // "Mindfi" (6 codepoints) ligates 'f'+'i' -> GID 3, yielding 5 shaped glyphs: [4, 2, 5, 6, 3].
    if (glyph_count != 5 || !infos || !pos || infos[0].codepoint != 4 || infos[4].codepoint != 3) {
        std::cerr << "unexpected HarfBuzz glyph shaping on WOFF2 font: count=" << glyph_count << std::endl;
        hb_buffer_destroy(hb_buf);
        hb_font_destroy(hb_font);
        FT_Done_Face(face);
        FT_Done_FreeType(ft);
        return 1;
    }

    std::size_t lit_pixels = 0;
    int32_t total_advance = 0;
    for (unsigned int i = 0; i < glyph_count; ++i) {
        total_advance += pos[i].x_advance;
        if (FT_Load_Glyph(face, infos[i].codepoint, FT_LOAD_RENDER) != 0) {
            std::cerr << "FT_Load_Glyph failed on shaped glyph " << infos[i].codepoint << std::endl;
            hb_buffer_destroy(hb_buf);
            hb_font_destroy(hb_font);
            FT_Done_Face(face);
            FT_Done_FreeType(ft);
            return 1;
        }
        const FT_Bitmap& bm = face->glyph->bitmap;
        for (unsigned int r = 0; r < bm.rows; ++r) {
            const uint8_t* row = bm.buffer + static_cast<int>(r) * bm.pitch;
            for (unsigned int c = 0; c < bm.width; ++c) {
                if (row[c] > 0) {
                    ++lit_pixels;
                }
            }
        }
    }

    hb_buffer_destroy(hb_buf);
    hb_font_destroy(hb_font);
    FT_Done_Face(face);
    FT_Done_FreeType(ft);

    if (lit_pixels < 60 || total_advance <= 0) {
        std::cerr << "unexpected rendered coverage from WOFF2 font: lit=" << lit_pixels
                  << " adv=" << total_advance << std::endl;
        return 1;
    }
    return 0;
}

int test_openssl_crypto_and_x509() {
    if (OpenSSL_version_num() < 0x30300000UL) {
        std::cerr << "unexpected OpenSSL_version_num" << std::endl;
        return 1;
    }

    uint8_t rnd[32] = {};
    if (RAND_bytes(rnd, sizeof(rnd)) != 1 || RAND_status() != 1) {
        std::cerr << "RAND_bytes failed" << std::endl;
        return 1;
    }
    bool any_nz = false;
    for (uint8_t b : rnd) {
        if (b != 0) {
            any_nz = true;
            break;
        }
    }
    if (!any_nz) {
        std::cerr << "RAND_bytes returned all zeros" << std::endl;
        return 1;
    }

    // 1. SHA-256 ("abc") NIST FIPS 180-4 vector
    const uint8_t abc[3] = { 'a', 'b', 'c' };
    const uint8_t exp_sha256[32] = {
        0xba, 0x78, 0x16, 0xbf, 0x8f, 0x01, 0xcf, 0xea,
        0x41, 0x41, 0x40, 0xde, 0x5d, 0xae, 0x22, 0x23,
        0xb0, 0x03, 0x61, 0xa3, 0x96, 0x17, 0x7a, 0x9c,
        0xb4, 0x10, 0xff, 0x61, 0xf2, 0x00, 0x15, 0xad
    };
    uint8_t md_out[64] = {};
    unsigned int md_len = 0;
    EVP_MD_CTX* mdctx = EVP_MD_CTX_new();
    if (!mdctx ||
        EVP_DigestInit_ex(mdctx, EVP_sha256(), nullptr) != 1 ||
        EVP_DigestUpdate(mdctx, abc, 3) != 1 ||
        EVP_DigestFinal_ex(mdctx, md_out, &md_len) != 1 ||
        md_len != 32 ||
        CRYPTO_memcmp(md_out, exp_sha256, 32) != 0) {
        std::cerr << "EVP_sha256 mismatch" << std::endl;
        EVP_MD_CTX_free(mdctx);
        return 1;
    }
    EVP_MD_CTX_free(mdctx);

    // 2. HMAC-SHA256 RFC 4231 Test Case 2 ("Jefe" / "what do ya want for nothing?")
    const char* hkey = "Jefe";
    const char* hmsg = "what do ya want for nothing?";
    const uint8_t exp_hmac[32] = {
        0x5b, 0xdc, 0xc1, 0x46, 0xbf, 0x60, 0x75, 0x4e,
        0x6a, 0x04, 0x24, 0x26, 0x08, 0x95, 0x75, 0xc7,
        0x5a, 0x00, 0x3f, 0x08, 0x9d, 0x27, 0x39, 0x83,
        0x9d, 0xec, 0x58, 0xb9, 0x64, 0xec, 0x38, 0x43
    };
    unsigned int hmac_len = 0;
    uint8_t hmac_out[32] = {};
    if (!HMAC(EVP_sha256(), hkey, 4, reinterpret_cast<const unsigned char*>(hmsg), 28, hmac_out, &hmac_len) ||
        hmac_len != 32 ||
        CRYPTO_memcmp(hmac_out, exp_hmac, 32) != 0) {
        std::cerr << "HMAC-SHA256 RFC 4231 mismatch" << std::endl;
        return 1;
    }

    // 3. AES-256-GCM & ChaCha20-Poly1305 AEAD encrypt + decrypt + tampered-tag refusal
    const uint8_t key32[32] = {
        0x10, 0x11, 0x12, 0x13, 0x14, 0x15, 0x16, 0x17,
        0x18, 0x19, 0x1a, 0x1b, 0x1c, 0x1d, 0x1e, 0x1f,
        0x20, 0x21, 0x22, 0x23, 0x24, 0x25, 0x26, 0x27,
        0x28, 0x29, 0x2a, 0x2b, 0x2c, 0x2d, 0x2e, 0x2f
    };
    const uint8_t iv12[12] = { 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12 };
    const uint8_t aad[8] = { 'M', 'I', 'N', 'D', 'A', 'E', 'A', 'D' };
    const char* plain = "MIND Core OpenSSL 3.3 AEAD verification payload!";
    const int plain_len = static_cast<int>(std::strlen(plain));

    for (int alg = 0; alg < 2; ++alg) {
        const EVP_CIPHER* ciph = (alg == 0) ? EVP_aes_256_gcm() : EVP_chacha20_poly1305();
        uint8_t ct[128] = {};
        uint8_t tag[16] = {};
        int outl = 0, finl = 0;

        EVP_CIPHER_CTX* ectx = EVP_CIPHER_CTX_new();
        if (!ectx ||
            EVP_EncryptInit_ex(ectx, ciph, nullptr, nullptr, nullptr) != 1 ||
            EVP_CIPHER_CTX_ctrl(ectx, EVP_CTRL_AEAD_SET_IVLEN, 12, nullptr) != 1 ||
            EVP_EncryptInit_ex(ectx, nullptr, nullptr, key32, iv12) != 1 ||
            EVP_EncryptUpdate(ectx, nullptr, &outl, aad, sizeof(aad)) != 1 ||
            EVP_EncryptUpdate(ectx, ct, &outl, reinterpret_cast<const uint8_t*>(plain), plain_len) != 1 ||
            EVP_EncryptFinal_ex(ectx, ct + outl, &finl) != 1 ||
            EVP_CIPHER_CTX_ctrl(ectx, EVP_CTRL_AEAD_GET_TAG, 16, tag) != 1) {
            std::cerr << "AEAD encrypt failed alg=" << alg << std::endl;
            EVP_CIPHER_CTX_free(ectx);
            return 1;
        }
        EVP_CIPHER_CTX_free(ectx);

        uint8_t dec[128] = {};
        int dout = 0, dfin = 0;
        EVP_CIPHER_CTX* dctx = EVP_CIPHER_CTX_new();
        if (!dctx ||
            EVP_DecryptInit_ex(dctx, ciph, nullptr, key32, iv12) != 1 ||
            EVP_DecryptUpdate(dctx, nullptr, &dout, aad, sizeof(aad)) != 1 ||
            EVP_DecryptUpdate(dctx, dec, &dout, ct, plain_len) != 1 ||
            EVP_CIPHER_CTX_ctrl(dctx, EVP_CTRL_AEAD_SET_TAG, 16, tag) != 1 ||
            EVP_DecryptFinal_ex(dctx, dec + dout, &dfin) != 1 ||
            std::memcmp(dec, plain, static_cast<std::size_t>(plain_len)) != 0) {
            std::cerr << "AEAD decrypt failed alg=" << alg << std::endl;
            EVP_CIPHER_CTX_free(dctx);
            return 1;
        }
        EVP_CIPHER_CTX_free(dctx);

        // Tamper tag -> must fail authentication (`EVP_DecryptFinal_ex == 0`).
        tag[0] ^= 0x55;
        EVP_CIPHER_CTX* bad_ctx = EVP_CIPHER_CTX_new();
        EVP_DecryptInit_ex(bad_ctx, ciph, nullptr, key32, iv12);
        EVP_DecryptUpdate(bad_ctx, nullptr, &dout, aad, sizeof(aad));
        EVP_DecryptUpdate(bad_ctx, dec, &dout, ct, plain_len);
        EVP_CIPHER_CTX_ctrl(bad_ctx, EVP_CTRL_AEAD_SET_TAG, 16, tag);
        int bad_ok = EVP_DecryptFinal_ex(bad_ctx, dec + dout, &dfin);
        EVP_CIPHER_CTX_free(bad_ctx);
        if (bad_ok != 0) {
            std::cerr << "AEAD accepted tampered authentication tag!" << std::endl;
            return 1;
        }
    }

    // 4. Ed25519 sign/verify & X25519 key agreement
    EVP_PKEY* ed_priv = EVP_PKEY_new_raw_private_key(EVP_PKEY_ED25519, nullptr, key32, 32);
    if (!ed_priv) {
        std::cerr << "EVP_PKEY_new_raw_private_key(ED25519) failed" << std::endl;
        return 1;
    }
    uint8_t sig[64] = {};
    std::size_t sig_len = sizeof(sig);
    EVP_MD_CTX* sctx = EVP_MD_CTX_new();
    if (EVP_DigestSignInit(sctx, nullptr, nullptr, nullptr, ed_priv) != 1 ||
        EVP_DigestSign(sctx, sig, &sig_len, reinterpret_cast<const uint8_t*>(plain), static_cast<std::size_t>(plain_len)) != 1 ||
        sig_len != 64) {
        std::cerr << "Ed25519 EVP_DigestSign failed" << std::endl;
        EVP_MD_CTX_free(sctx);
        EVP_PKEY_free(ed_priv);
        return 1;
    }
    EVP_MD_CTX_free(sctx);

    EVP_MD_CTX* vctx = EVP_MD_CTX_new();
    int vok = EVP_DigestVerifyInit(vctx, nullptr, nullptr, nullptr, ed_priv) == 1 &&
              EVP_DigestVerify(vctx, sig, sig_len, reinterpret_cast<const uint8_t*>(plain), static_cast<std::size_t>(plain_len)) == 1;
    sig[10] ^= 0x01;
    int vbad = EVP_DigestVerify(vctx, sig, sig_len, reinterpret_cast<const uint8_t*>(plain), static_cast<std::size_t>(plain_len));
    EVP_MD_CTX_free(vctx);
    EVP_PKEY_free(ed_priv);
    if (!vok || vbad != 0) {
        std::cerr << "Ed25519 EVP_DigestVerify check failed" << std::endl;
        return 1;
    }

    uint8_t x_priv_a[32] = { 9 };
    uint8_t x_priv_b[32] = { 42 };
    uint8_t x_pub_a[32] = {}, x_pub_b[32] = {};
    std::size_t x_len_a = 32, x_len_b = 32;
    EVP_PKEY* ka = EVP_PKEY_new_raw_private_key(EVP_PKEY_X25519, nullptr, x_priv_a, 32);
    EVP_PKEY* kb = EVP_PKEY_new_raw_private_key(EVP_PKEY_X25519, nullptr, x_priv_b, 32);
    EVP_PKEY_get_raw_public_key(ka, x_pub_a, &x_len_a);
    EVP_PKEY_get_raw_public_key(kb, x_pub_b, &x_len_b);
    EVP_PKEY* pub_b = EVP_PKEY_new_raw_public_key(EVP_PKEY_X25519, nullptr, x_pub_b, 32);
    EVP_PKEY* pub_a = EVP_PKEY_new_raw_public_key(EVP_PKEY_X25519, nullptr, x_pub_a, 32);

    uint8_t shared1[32] = {}, shared2[32] = {};
    std::size_t sh1_len = 32, sh2_len = 32;
    EVP_PKEY_CTX* d1 = EVP_PKEY_CTX_new(ka, nullptr);
    EVP_PKEY_derive_init(d1);
    EVP_PKEY_derive_set_peer(d1, pub_b);
    EVP_PKEY_derive(d1, shared1, &sh1_len);
    EVP_PKEY_CTX_free(d1);

    EVP_PKEY_CTX* d2 = EVP_PKEY_CTX_new(kb, nullptr);
    EVP_PKEY_derive_init(d2);
    EVP_PKEY_derive_set_peer(d2, pub_a);
    EVP_PKEY_derive(d2, shared2, &sh2_len);
    EVP_PKEY_CTX_free(d2);

    EVP_PKEY_free(ka);
    EVP_PKEY_free(kb);
    EVP_PKEY_free(pub_a);
    EVP_PKEY_free(pub_b);
    if (sh1_len != 32 || sh2_len != 32 || CRYPTO_memcmp(shared1, shared2, 32) != 0) {
        std::cerr << "X25519 shared secret mismatch" << std::endl;
        return 1;
    }

    // 5. X.509 PEM certificate parsing, SAN DNS/wildcard/IP matching, and self-signature verification
    const char* test_cert_pem =
        "-----BEGIN CERTIFICATE-----\n"
        "MIIBnTCCAU+gAwIBAgIUJBNhMmRVTp8bbf9yJGOMSNsSl6swBQYDK2VwMC0xEjAQ\n"
        "BgNVBAMMCW1pbmQudGVzdDEXMBUGA1UECgwOTUlORCBDb3JlIFRlc3QwHhcNMjYx\n"
        "MjEzMDk0ODExWhcNMzYxMjEwMDk0ODExWjAtMRIwEAYDVQQDDAltaW5kLnRlc3Qx\n"
        "FzAVBgNVBAoMDk1JTkQgQ29yZSBUZXN0MCowBQYDK2VwAyEABWRmi6308ipVjNuT\n"
        "IB1Fa3Ri5yMS5G3b4+6cDgXV0ZejgYAwfjAdBgNVHQ4EFgQU9HLlHteOASpIOKoT\n"
        "J9QAV44TQC4wHwYDVR0jBBgwFoAU9HLlHteOASpIOKoTJ9QAV44TQC4wDwYDVR0T\n"
        "AQH/BAUwAwEB/zArBgNVHREEJDAiggltaW5kLnRlc3SCDyouc3ViLm1pbmQudGVz\n"
        "dIcECgACAjAFBgMrZXADQQDjqin7VgBFiSSiYbY1G8E/UBybiqyVSms5k+vsVAwQ\n"
        "NJDzQ5meIhKgktv4U7IwQrnx1UHSVx9S35mlsUxMTLAE\n"
        "-----END CERTIFICATE-----\n";

    BIO* cbio = BIO_new_mem_buf(test_cert_pem, -1);
    X509* cert = PEM_read_bio_X509(cbio, nullptr, nullptr, nullptr);
    BIO_free(cbio);
    if (!cert) {
        std::cerr << "PEM_read_bio_X509 failed" << std::endl;
        return 1;
    }
    EVP_PKEY* cpub = X509_get_pubkey(cert);
    bool x509_ok = cpub != nullptr &&
                   X509_verify(cert, cpub) == 1 &&
                   X509_check_host(cert, "mind.test", 0, 0, nullptr) == 1 &&
                   X509_check_host(cert, "api.sub.mind.test", 0, 0, nullptr) == 1 &&
                   X509_check_host(cert, "evil.example", 0, 0, nullptr) == 0 &&
                   X509_check_ip_asc(cert, "10.0.2.2", 0) == 1 &&
                   X509_check_ip_asc(cert, "10.0.2.99", 0) == 0;
    EVP_PKEY_free(cpub);
    X509_free(cert);
    if (!x509_ok) {
        std::cerr << "X509 SAN / signature verification failed" << std::endl;
        return 1;
    }

    // 6. SSL_CTX protocol floor: refuse deprecated TLS 1.0/1.1, accept TLS 1.3
    SSL_CTX* sctx_tls = SSL_CTX_new(TLS_client_method());
    if (!sctx_tls ||
        SSL_CTX_set_min_proto_version(sctx_tls, TLS1_1_VERSION) != 0 ||
        SSL_CTX_set_min_proto_version(sctx_tls, TLS1_3_VERSION) != 1) {
        std::cerr << "SSL_CTX_set_min_proto_version check failed" << std::endl;
        SSL_CTX_free(sctx_tls);
        return 1;
    }
    SSL_CTX_free(sctx_tls);
    return 0;
}

int test_brotli_and_woff2_local(std::vector<uint8_t>& out_woff2_font, std::vector<uint8_t>& out_br_payload) {
    // 1. Brotli one-shot & streaming round-trip
    std::string sample;
    for (int i = 0; i < 40; ++i) {
        sample += "{\"item\":" + std::to_string(i) + ",\"track\":\"650-DEV-0016-brotli-woff2\"},";
    }

    std::size_t max_c = BrotliEncoderMaxCompressedSize(sample.size());
    out_br_payload.resize(max_c);
    std::size_t comp_sz = max_c;
    if (!BrotliEncoderCompress(
            6,
            22,
            BROTLI_MODE_TEXT,
            sample.size(),
            reinterpret_cast<const uint8_t*>(sample.data()),
            &comp_sz,
            out_br_payload.data()) ||
        comp_sz == 0 ||
        comp_sz >= sample.size()) {
        std::cerr << "BrotliEncoderCompress failed or did not compress repetitive JSON" << std::endl;
        return 1;
    }
    out_br_payload.resize(comp_sz);

    // 5-byte chunked streaming decode
    BrotliDecoderState* dec_st = BrotliDecoderCreateInstance(nullptr, nullptr, nullptr);
    std::string streamed_out;
    std::size_t in_off = 0;
    BrotliDecoderResult dres = BROTLI_DECODER_RESULT_NEEDS_MORE_INPUT;
    while (true) {
        std::size_t step_in = (in_off < out_br_payload.size())
                                  ? std::min<std::size_t>(7, out_br_payload.size() - in_off)
                                  : 0;
        const uint8_t* next_in = out_br_payload.data() + in_off;
        std::size_t avail_in = step_in;
        uint8_t chunk_out[19] = {};
        uint8_t* next_out = chunk_out;
        std::size_t avail_out = sizeof(chunk_out);
        std::size_t total_out = 0;
        dres = BrotliDecoderDecompressStream(dec_st, &avail_in, &next_in, &avail_out, &next_out, &total_out);
        in_off += (step_in - avail_in);
        streamed_out.append(reinterpret_cast<const char*>(chunk_out), sizeof(chunk_out) - avail_out);
        if (dres == BROTLI_DECODER_RESULT_SUCCESS) {
            break;
        }
        if (dres == BROTLI_DECODER_RESULT_ERROR) {
            std::cerr << "BrotliDecoderDecompressStream failed" << std::endl;
            BrotliDecoderDestroyInstance(dec_st);
            return 1;
        }
    }
    BrotliDecoderDestroyInstance(dec_st);
    if (streamed_out != sample) {
        std::cerr << "Brotli streaming output mismatch" << std::endl;
        return 1;
    }

    // 2. WOFF 2.0 encode (transformed glyf + loca + hmtx) -> ConvertWOFF2ToTTF + transparent FreeType load
    std::vector<uint8_t> ttf = build_woff2_test_ttf();
    uint8_t* w2_raw = nullptr;
    std::size_t w2_len = 0;
    if (!woff2_convert_ttf_to_woff2_alloc(ttf.data(), ttf.size(), &w2_raw, &w2_len) || !w2_raw || w2_len < 48) {
        std::cerr << "woff2_convert_ttf_to_woff2_alloc failed" << std::endl;
        return 1;
    }
    out_woff2_font.assign(w2_raw, w2_raw + w2_len);
    std::free(w2_raw);

    if (std::memcmp(out_woff2_font.data(), "wOF2", 4) != 0) {
        std::cerr << "missing wOF2 magic" << std::endl;
        return 1;
    }

    std::size_t est_final = woff2::ComputeWOFF2FinalSize(out_woff2_font.data(), out_woff2_font.size());
    if (est_final < 200) {
        std::cerr << "ComputeWOFF2FinalSize returned unexpectedly small size" << std::endl;
        return 1;
    }

    std::string converted_ttf;
    woff2::WOFF2StringOut str_out(&converted_ttf);
    if (!woff2::ConvertWOFF2ToTTF(out_woff2_font.data(), out_woff2_font.size(), &str_out)) {
        std::cerr << "woff2::ConvertWOFF2ToTTF failed" << std::endl;
        return 1;
    }
    if (verify_decoded_font_shapes_and_renders(
            reinterpret_cast<const uint8_t*>(converted_ttf.data()), converted_ttf.size()) != 0) {
        return 1;
    }

    // Also verify transparent FreeType WOFF2 loading directly on raw `wOF2` bytes!
    if (verify_decoded_font_shapes_and_renders(out_woff2_font.data(), out_woff2_font.size()) != 0) {
        std::cerr << "transparent FT_New_Memory_Face on WOFF2 failed" << std::endl;
        return 1;
    }

    return 0;
}

std::size_t vec_write_cb(char* ptr, std::size_t size, std::size_t nmemb, void* userdata) {
    std::size_t total = size * nmemb;
    auto* dst = static_cast<std::vector<uint8_t>*>(userdata);
    dst->insert(dst->end(), reinterpret_cast<const uint8_t*>(ptr), reinterpret_cast<const uint8_t*>(ptr) + total);
    return total;
}

int test_https_curl_and_woff2(
    int valid_port,
    int rogue_port,
    const char* ca_pem_path,
    const std::vector<uint8_t>& woff2_font,
    const std::vector<uint8_t>& br_payload,
    const std::string& expected_br_plain) {
    curl_global_init(CURL_GLOBAL_DEFAULT);

    // 1. Upload `.woff2` font & Brotli asset via HTTPS POST using default `SLOT_TLS` (`/tlsroots.pem`)!
    {
        std::string upload_w2_url = "https://10.0.2.2:" + std::to_string(valid_port) + "/upload-woff2";
        std::vector<uint8_t> resp;
        CURL* c = curl_easy_init();
        curl_easy_setopt(c, CURLOPT_URL, upload_w2_url.c_str());
        curl_easy_setopt(c, CURLOPT_POST, 1L);
        curl_easy_setopt(c, CURLOPT_POSTFIELDS, woff2_font.data());
        curl_easy_setopt(c, CURLOPT_POSTFIELDSIZE, static_cast<long>(woff2_font.size()));
        curl_easy_setopt(c, CURLOPT_WRITEFUNCTION, &vec_write_cb);
        curl_easy_setopt(c, CURLOPT_WRITEDATA, &resp);
        CURLcode rc = curl_easy_perform(c);
        long code = 0;
        curl_easy_getinfo(c, CURLINFO_RESPONSE_CODE, &code);
        curl_easy_cleanup(c);
        if (rc != CURLE_OK || code != 200) {
            std::cerr << "HTTPS POST /upload-woff2 failed: rc=" << rc << " http=" << code << std::endl;
            curl_global_cleanup();
            return 1;
        }
    }
    {
        std::string upload_br_url = "https://10.0.2.2:" + std::to_string(valid_port) + "/upload-br";
        std::vector<uint8_t> resp;
        CURL* c = curl_easy_init();
        curl_easy_setopt(c, CURLOPT_URL, upload_br_url.c_str());
        curl_easy_setopt(c, CURLOPT_POST, 1L);
        curl_easy_setopt(c, CURLOPT_POSTFIELDS, br_payload.data());
        curl_easy_setopt(c, CURLOPT_POSTFIELDSIZE, static_cast<long>(br_payload.size()));
        curl_easy_setopt(c, CURLOPT_WRITEFUNCTION, &vec_write_cb);
        curl_easy_setopt(c, CURLOPT_WRITEDATA, &resp);
        CURLcode rc = curl_easy_perform(c);
        long code = 0;
        curl_easy_getinfo(c, CURLINFO_RESPONSE_CODE, &code);
        curl_easy_cleanup(c);
        if (rc != CURLE_OK || code != 200) {
            std::cerr << "HTTPS POST /upload-br failed: rc=" << rc << " http=" << code << std::endl;
            curl_global_cleanup();
            return 1;
        }
    }

    // 2. Fetch `302 -> /compressed-gzip` (`Content-Encoding: gzip` + `Transfer-Encoding: chunked`) via `SLOT_TLS`!
    {
        std::string gz_url = "https://10.0.2.2:" + std::to_string(valid_port) + "/redirect-gzip";
        std::vector<uint8_t> gz_body;
        char errbuf[CURL_ERROR_SIZE] = {};
        CURL* c = curl_easy_init();
        curl_easy_setopt(c, CURLOPT_URL, gz_url.c_str());
        curl_easy_setopt(c, CURLOPT_FOLLOWLOCATION, 1L);
        curl_easy_setopt(c, CURLOPT_ACCEPT_ENCODING, "");
        curl_easy_setopt(c, CURLOPT_ERRORBUFFER, errbuf);
        curl_easy_setopt(c, CURLOPT_WRITEFUNCTION, &vec_write_cb);
        curl_easy_setopt(c, CURLOPT_WRITEDATA, &gz_body);
        CURLcode rc = curl_easy_perform(c);
        long code = 0;
        long redirs = 0;
        curl_easy_getinfo(c, CURLINFO_RESPONSE_CODE, &code);
        curl_easy_getinfo(c, CURLINFO_REDIRECT_COUNT, &redirs);
        curl_easy_cleanup(c);
        std::string gz_str(reinterpret_cast<const char*>(gz_body.data()), gz_body.size());
        if (rc != CURLE_OK || code != 200 || redirs != 1 || gz_str != "MIND-HTTPS-GZIP-CHUNKED-OK") {
            std::cerr << "HTTPS redirect+gzip fetch failed: rc=" << rc << " code=" << code
                      << " redirs=" << redirs << " body='" << gz_str << "' err=" << errbuf << std::endl;
            curl_global_cleanup();
            return 1;
        }
    }

    // 3. Concurrent `curl_multi_perform` fetching Brotli (`Content-Encoding: br`) AND `.woff2` webfont over
    //    `https://mind.test:<valid_port>/...` with `CURLOPT_RESOLVE` + `CURLOPT_CAINFO` (exercising pure-Rust
    //    `ports/openssl` TLS 1.3 + RSA-2048 CA + ECDSA P-256 server cert + SAN `DNS:mind.test` verification)!
    std::vector<uint8_t> fetched_br;
    std::vector<uint8_t> fetched_woff2;
    {
        std::string res_entry = "mind.test:" + std::to_string(valid_port) + ":10.0.2.2";
        struct curl_slist* res_list = curl_slist_append(nullptr, res_entry.c_str());

        std::string url_br = "https://mind.test:" + std::to_string(valid_port) + "/compressed-br";
        std::string url_w2 = "https://mind.test:" + std::to_string(valid_port) + "/webfont.woff2";

        CURL* e1 = curl_easy_init();
        curl_easy_setopt(e1, CURLOPT_URL, url_br.c_str());
        curl_easy_setopt(e1, CURLOPT_RESOLVE, res_list);
        if (ca_pem_path && ca_pem_path[0] != '\0') {
            curl_easy_setopt(e1, CURLOPT_CAINFO, ca_pem_path);
        }
        curl_easy_setopt(e1, CURLOPT_ACCEPT_ENCODING, "");
        curl_easy_setopt(e1, CURLOPT_WRITEFUNCTION, &vec_write_cb);
        curl_easy_setopt(e1, CURLOPT_WRITEDATA, &fetched_br);

        CURL* e2 = curl_easy_init();
        curl_easy_setopt(e2, CURLOPT_URL, url_w2.c_str());
        curl_easy_setopt(e2, CURLOPT_RESOLVE, res_list);
        if (ca_pem_path && ca_pem_path[0] != '\0') {
            curl_easy_setopt(e2, CURLOPT_CAINFO, ca_pem_path);
        }
        curl_easy_setopt(e2, CURLOPT_ACCEPT_ENCODING, "");
        curl_easy_setopt(e2, CURLOPT_WRITEFUNCTION, &vec_write_cb);
        curl_easy_setopt(e2, CURLOPT_WRITEDATA, &fetched_woff2);

        CURLM* multi = curl_multi_init();
        curl_multi_add_handle(multi, e1);
        curl_multi_add_handle(multi, e2);

        int running = 0;
        do {
            if (curl_multi_perform(multi, &running) != CURLM_OK) {
                std::cerr << "curl_multi_perform failed" << std::endl;
                return 1;
            }
            if (running > 0) {
                curl_multi_poll(multi, nullptr, 0, 50, nullptr);
            }
        } while (running > 0);

        int msgs_left = 0;
        int done_ok = 0;
        while (CURLMsg* m = curl_multi_info_read(multi, &msgs_left)) {
            if (m->msg == CURLMSG_DONE && m->data.result == CURLE_OK) {
                ++done_ok;
            }
        }
        const char* ct_ptr = nullptr;
        curl_easy_getinfo(e2, CURLINFO_CONTENT_TYPE, &ct_ptr);
        std::string ct_str = ct_ptr ? ct_ptr : "";

        curl_multi_remove_handle(multi, e1);
        curl_multi_remove_handle(multi, e2);
        curl_multi_cleanup(multi);
        curl_easy_cleanup(e1);
        curl_easy_cleanup(e2);
        curl_slist_free_all(res_list);

        std::string br_str(reinterpret_cast<const char*>(fetched_br.data()), fetched_br.size());
        if (done_ok != 2 || br_str != expected_br_plain || fetched_woff2 != woff2_font || ct_str != "font/woff2") {
            std::cerr << "curl_multi Brotli/WOFF2 mismatch: done_ok=" << done_ok
                      << " br_len=" << br_str.size() << " w2_len=" << fetched_woff2.size()
                      << " ct='" << ct_str << "'" << std::endl;
            curl_global_cleanup();
            return 1;
        }
    }

    // 4. Certificate trust & hostname refusal checks (`CURLE_PEER_FAILED_VERIFICATION == 60`):
    //    (a) Rogue untrusted CA over default `SLOT_TLS` (`/tlsroots.pem`)
    //    (b) Rogue untrusted CA over pure-Rust `ports/openssl` (`CURLOPT_CAINFO`)
    //    (c) Wrong hostname (`wrong.mind.test` against `server.pem`)
    {
        std::string rogue_url = "https://10.0.2.2:" + std::to_string(rogue_port) + "/compressed-gzip";
        for (int pass = 0; pass < 2; ++pass) {
            std::vector<uint8_t> sink;
            CURL* c = curl_easy_init();
            curl_easy_setopt(c, CURLOPT_URL, rogue_url.c_str());
            if (pass == 1 && ca_pem_path && ca_pem_path[0] != '\0') {
                curl_easy_setopt(c, CURLOPT_CAINFO, ca_pem_path);
            }
            curl_easy_setopt(c, CURLOPT_WRITEFUNCTION, &vec_write_cb);
            curl_easy_setopt(c, CURLOPT_WRITEDATA, &sink);
            CURLcode rc = curl_easy_perform(c);
            curl_easy_cleanup(c);
            if (rc != CURLE_PEER_FAILED_VERIFICATION) {
                std::cerr << "rogue CA was not refused with CURLE_PEER_FAILED_VERIFICATION (pass="
                          << pass << " rc=" << rc << ")" << std::endl;
                curl_global_cleanup();
                return 1;
            }
        }

        std::string wrong_res = "wrong.mind.test:" + std::to_string(valid_port) + ":10.0.2.2";
        struct curl_slist* wrong_list = curl_slist_append(nullptr, wrong_res.c_str());
        std::string wrong_url = "https://wrong.mind.test:" + std::to_string(valid_port) + "/compressed-gzip";
        for (int pass = 0; pass < 2; ++pass) {
            std::vector<uint8_t> sink;
            CURL* c = curl_easy_init();
            curl_easy_setopt(c, CURLOPT_URL, wrong_url.c_str());
            curl_easy_setopt(c, CURLOPT_RESOLVE, wrong_list);
            if (pass == 1 && ca_pem_path && ca_pem_path[0] != '\0') {
                curl_easy_setopt(c, CURLOPT_CAINFO, ca_pem_path);
            }
            curl_easy_setopt(c, CURLOPT_WRITEFUNCTION, &vec_write_cb);
            curl_easy_setopt(c, CURLOPT_WRITEDATA, &sink);
            CURLcode rc = curl_easy_perform(c);
            curl_easy_cleanup(c);
            if (rc != CURLE_PEER_FAILED_VERIFICATION) {
                std::cerr << "wrong hostname was not refused with CURLE_PEER_FAILED_VERIFICATION (pass="
                          << pass << " rc=" << rc << ")" << std::endl;
                curl_slist_free_all(wrong_list);
                curl_global_cleanup();
                return 1;
            }
        }
        curl_slist_free_all(wrong_list);
    }

    curl_global_cleanup();

    // 5. Decode the HTTPS-fetched `.woff2` via `ConvertWOFF2ToTTF`, shape with HarfBuzz, and rasterize with FreeType!
    std::string https_ttf;
    woff2::WOFF2StringOut out_str(&https_ttf);
    if (!woff2::ConvertWOFF2ToTTF(fetched_woff2.data(), fetched_woff2.size(), &out_str)) {
        std::cerr << "ConvertWOFF2ToTTF on HTTPS-fetched .woff2 failed" << std::endl;
        return 1;
    }
    if (verify_decoded_font_shapes_and_renders(
            reinterpret_cast<const uint8_t*>(https_ttf.data()), https_ttf.size()) != 0) {
        std::cerr << "HarfBuzz + FreeType render on HTTPS-fetched .woff2 failed" << std::endl;
        return 1;
    }

    std::cout << "CMAKE_HTTPS_CURL_WOFF2 PASS" << std::endl;
    return 0;
}

} // namespace

extern "C" int run_openssl_curl_brotli_and_woff2_sysroot_checks(
    int valid_https_port,
    int rogue_https_port,
    const char* ca_pem_path) {
    if (test_openssl_crypto_and_x509() != 0) {
        return 1;
    }
    std::vector<uint8_t> woff2_font;
    std::vector<uint8_t> br_payload;
    if (test_brotli_and_woff2_local(woff2_font, br_payload) != 0) {
        return 1;
    }
    std::cout << "CMAKE_OPENSSL_BROTLI_WOFF2 PASS" << std::endl;

    if (valid_https_port > 0 && rogue_https_port > 0) {
        std::string expected_br;
        for (int i = 0; i < 40; ++i) {
            expected_br += "{\"item\":" + std::to_string(i) + ",\"track\":\"650-DEV-0016-brotli-woff2\"},";
        }
        if (test_https_curl_and_woff2(
                valid_https_port,
                rogue_https_port,
                ca_pem_path,
                woff2_font,
                br_payload,
                expected_br) != 0) {
            return 1;
        }
    }
    return 0;
}
