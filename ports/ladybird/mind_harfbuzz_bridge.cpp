/*
 * SPDX-License-Identifier: BSD-2-Clause
 * HarfBuzz OpenType metrics, name table, variation, and TrueType outline draw bridge over `ports/harfbuzz` (`264-LBD-0002`).
 */

#include "mind_harfbuzz_compat.h"

#include <AK/String.h>
#include <AK/Utf16View.h>
#include <AK/Vector.h>
#include <cmath>
#include <cstring>

#define MIND_HB_API extern "C" __attribute__((weak, visibility("default")))

struct hb_draw_funcs_t {
    hb_draw_move_to_func_t move_to { nullptr };
    void* move_user { nullptr };
    hb_draw_line_to_func_t line_to { nullptr };
    void* line_user { nullptr };
    hb_draw_quadratic_to_func_t quad_to { nullptr };
    void* quad_user { nullptr };
    hb_draw_cubic_to_func_t cubic_to { nullptr };
    void* cubic_user { nullptr };
    hb_draw_close_path_func_t close_path { nullptr };
    void* close_user { nullptr };
};

namespace {

static inline u16 be_u16(u8 const* p)
{
    return static_cast<u16>((static_cast<u16>(p[0]) << 8) | p[1]);
}

static inline i16 be_i16(u8 const* p)
{
    return static_cast<i16>(be_u16(p));
}

static inline u32 be_u32(u8 const* p)
{
    return (static_cast<u32>(p[0]) << 24)
        | (static_cast<u32>(p[1]) << 16)
        | (static_cast<u32>(p[2]) << 8)
        | static_cast<u32>(p[3]);
}

struct TableBlob {
    hb_blob_t* blob { nullptr };
    u8 const* data { nullptr };
    unsigned int len { 0 };

    TableBlob(hb_face_t const* face, hb_tag_t tag)
    {
        if (!face)
            return;
        blob = hb_face_reference_table(face, tag);
        if (blob) {
            char const* p = hb_blob_get_data(blob, &len);
            if (p && len > 0)
                data = reinterpret_cast<u8 const*>(p);
        }
    }
    ~TableBlob()
    {
        if (blob)
            hb_blob_destroy(blob);
    }
    bool has(size_t off, size_t n) const { return data && off <= len && n <= (len - off); }
};

static hb_position_t scale_y_metric(hb_font_t* font, int design_val)
{
    if (!font)
        return 0;
    hb_face_t* face = hb_font_get_face(font);
    unsigned int const upem = face ? hb_face_get_upem(face) : 1000U;
    int xs = 0;
    int ys = 0;
    hb_font_get_scale(font, &xs, &ys);
    if (upem == 0 || ys == 0)
        return design_val;
    return static_cast<hb_position_t>((static_cast<long long>(design_val) * ys) / static_cast<long long>(upem));
}

static hb_position_t scale_x_metric(hb_font_t* font, int design_val)
{
    if (!font)
        return 0;
    hb_face_t* face = hb_font_get_face(font);
    unsigned int const upem = face ? hb_face_get_upem(face) : 1000U;
    int xs = 0;
    int ys = 0;
    hb_font_get_scale(font, &xs, &ys);
    if (upem == 0 || xs == 0)
        return design_val;
    return static_cast<hb_position_t>((static_cast<long long>(design_val) * xs) / static_cast<long long>(upem));
}

static bool lookup_glyf_slice(hb_face_t const* face, u32 glyph_id, TableBlob const& head, TableBlob const& loca, TableBlob const& glyf, u8 const*& out_ptr, size_t& out_len)
{
    if (!head.has(50, 2) || !loca.data || !glyf.data)
        return false;
    i16 const index_to_loc_format = be_i16(head.data + 50);
    size_t start = 0;
    size_t end = 0;
    if (index_to_loc_format == 0) {
        size_t const off = static_cast<size_t>(glyph_id) * 2;
        if (!loca.has(off, 4))
            return false;
        start = static_cast<size_t>(be_u16(loca.data + off)) * 2;
        end = static_cast<size_t>(be_u16(loca.data + off + 2)) * 2;
    } else {
        size_t const off = static_cast<size_t>(glyph_id) * 4;
        if (!loca.has(off, 8))
            return false;
        start = be_u32(loca.data + off);
        end = be_u32(loca.data + off + 4);
    }
    if (end < start || end > glyf.len)
        return false;
    out_ptr = glyf.data + start;
    out_len = end - start;
    return true;
}

struct SimplePoint {
    float x { 0 };
    float y { 0 };
    bool on_curve { false };
};

static void emit_glyph_contours(
    hb_face_t const* face,
    u32 glyph_id,
    TableBlob const& head,
    TableBlob const& loca,
    TableBlob const& glyf,
    float sx,
    float sy,
    float tx,
    float ty,
    float xx,
    float xy,
    float yx,
    float yy,
    int depth,
    hb_draw_funcs_t* dfuncs,
    void* draw_data,
    hb_draw_state_t& st)
{
    if (depth > 8)
        return;
    u8 const* g = nullptr;
    size_t glen = 0;
    if (!lookup_glyf_slice(face, glyph_id, head, loca, glyf, g, glen) || glen < 10)
        return;

    auto map_pt = [&](float px, float py, float& ox, float& oy) {
        float const mx = xx * px + yx * py + tx;
        float const my = xy * px + yy * py + ty;
        ox = mx * sx;
        oy = my * sy;
    };

    auto do_move = [&](float x, float y) {
        if (st.path_open && dfuncs->close_path)
            dfuncs->close_path(dfuncs, draw_data, &st, dfuncs->close_user);
        st.path_open = 1;
        st.path_start_x = x;
        st.path_start_y = y;
        st.current_x = x;
        st.current_y = y;
        if (dfuncs->move_to)
            dfuncs->move_to(dfuncs, draw_data, &st, x, y, dfuncs->move_user);
    };
    auto do_line = [&](float x, float y) {
        if (dfuncs->line_to)
            dfuncs->line_to(dfuncs, draw_data, &st, x, y, dfuncs->line_user);
        st.current_x = x;
        st.current_y = y;
    };
    auto do_quad = [&](float cx, float cy, float x, float y) {
        if (dfuncs->quad_to) {
            dfuncs->quad_to(dfuncs, draw_data, &st, cx, cy, x, y, dfuncs->quad_user);
        } else if (dfuncs->cubic_to) {
            float const c1x = st.current_x + (2.0f / 3.0f) * (cx - st.current_x);
            float const c1y = st.current_y + (2.0f / 3.0f) * (cy - st.current_y);
            float const c2x = x + (2.0f / 3.0f) * (cx - x);
            float const c2y = y + (2.0f / 3.0f) * (cy - y);
            dfuncs->cubic_to(dfuncs, draw_data, &st, c1x, c1y, c2x, c2y, x, y, dfuncs->cubic_user);
        }
        st.current_x = x;
        st.current_y = y;
    };
    auto do_close = [&]() {
        if (st.path_open) {
            if (st.current_x != st.path_start_x || st.current_y != st.path_start_y)
                do_line(st.path_start_x, st.path_start_y);
            if (dfuncs->close_path)
                dfuncs->close_path(dfuncs, draw_data, &st, dfuncs->close_user);
            st.path_open = 0;
        }
    };

    i16 const num_contours = be_i16(g);
    if (num_contours >= 0) {
        if (num_contours == 0)
            return;
        size_t pos = 10;
        if (pos + static_cast<size_t>(num_contours) * 2 + 2 > glen)
            return;
        Vector<u16, 16> end_pts;
        for (i16 c = 0; c < num_contours; ++c) {
            end_pts.append(be_u16(g + pos));
            pos += 2;
        }
        u16 const num_pts = static_cast<u16>(end_pts.last() + 1);
        u16 const insn_len = be_u16(g + pos);
        pos += 2 + insn_len;
        if (pos > glen)
            return;

        Vector<u8, 64> flags;
        flags.ensure_capacity(num_pts);
        while (flags.size() < num_pts && pos < glen) {
            u8 const f = g[pos++];
            flags.append(f);
            if (f & 0x08) {
                if (pos >= glen)
                    return;
                u8 repeat = g[pos++];
                while (repeat-- > 0 && flags.size() < num_pts)
                    flags.append(f);
            }
        }
        if (flags.size() != num_pts)
            return;

        Vector<SimplePoint, 64> pts;
        pts.resize(num_pts);
        int cur_x = 0;
        for (u16 i = 0; i < num_pts; ++i) {
            u8 const f = flags[i];
            pts[i].on_curve = (f & 0x01) != 0;
            if (f & 0x02) {
                if (pos >= glen)
                    return;
                int const dx = g[pos++];
                cur_x += (f & 0x10) ? dx : -dx;
            } else if (!(f & 0x10)) {
                if (pos + 2 > glen)
                    return;
                cur_x += be_i16(g + pos);
                pos += 2;
            }
            pts[i].x = static_cast<float>(cur_x);
        }
        int cur_y = 0;
        for (u16 i = 0; i < num_pts; ++i) {
            u8 const f = flags[i];
            if (f & 0x04) {
                if (pos >= glen)
                    return;
                int const dy = g[pos++];
                cur_y += (f & 0x20) ? dy : -dy;
            } else if (!(f & 0x20)) {
                if (pos + 2 > glen)
                    return;
                cur_y += be_i16(g + pos);
                pos += 2;
            }
            pts[i].y = static_cast<float>(cur_y);
        }

        for (u16 i = 0; i < num_pts; ++i)
            map_pt(pts[i].x, pts[i].y, pts[i].x, pts[i].y);

        u16 start_idx = 0;
        for (i16 c = 0; c < num_contours; ++c) {
            u16 const end_idx = end_pts[c];
            if (end_idx >= start_idx && end_idx < num_pts) {
                size_t const cnt = end_idx - start_idx + 1;
                SimplePoint const* cp = pts.data() + start_idx;
                float start_x = 0;
                float start_y = 0;
                size_t idx = 0;
                if (cp[0].on_curve) {
                    start_x = cp[0].x;
                    start_y = cp[0].y;
                    idx = 1;
                } else if (cp[cnt - 1].on_curve) {
                    start_x = cp[cnt - 1].x;
                    start_y = cp[cnt - 1].y;
                    idx = 0;
                } else {
                    start_x = 0.5f * (cp[cnt - 1].x + cp[0].x);
                    start_y = 0.5f * (cp[cnt - 1].y + cp[0].y);
                    idx = 0;
                }
                do_move(start_x, start_y);
                while (idx < cnt) {
                    SimplePoint const p = cp[idx];
                    if (p.on_curve) {
                        do_line(p.x, p.y);
                        ++idx;
                    } else {
                        SimplePoint const next = (idx + 1 < cnt) ? cp[idx + 1] : SimplePoint { start_x, start_y, true };
                        if (next.on_curve) {
                            do_quad(p.x, p.y, next.x, next.y);
                            idx += 2;
                        } else {
                            do_quad(p.x, p.y, 0.5f * (p.x + next.x), 0.5f * (p.y + next.y));
                            ++idx;
                        }
                    }
                }
                do_close();
            }
            start_idx = static_cast<u16>(end_idx + 1);
        }
        return;
    }

    // Composite glyph
    size_t pos = 10;
    while (pos + 4 <= glen) {
        u16 const cflags = be_u16(g + pos);
        u16 const sub_glyph = be_u16(g + pos + 2);
        pos += 4;
        float dx = 0.0f;
        float dy = 0.0f;
        if (cflags & 0x0001) {
            if (pos + 4 > glen)
                break;
            if (cflags & 0x0002) {
                dx = static_cast<float>(be_i16(g + pos));
                dy = static_cast<float>(be_i16(g + pos + 2));
            }
            pos += 4;
        } else {
            if (pos + 2 > glen)
                break;
            if (cflags & 0x0002) {
                dx = static_cast<float>(static_cast<i8>(g[pos]));
                dy = static_cast<float>(static_cast<i8>(g[pos + 1]));
            }
            pos += 2;
        }
        float cxx = 1.0f, cxy = 0.0f, cyx = 0.0f, cyy = 1.0f;
        if (cflags & 0x0008) {
            if (pos + 2 > glen)
                break;
            cxx = cyy = static_cast<float>(be_i16(g + pos)) / 16384.0f;
            pos += 2;
        } else if (cflags & 0x0040) {
            if (pos + 4 > glen)
                break;
            cxx = static_cast<float>(be_i16(g + pos)) / 16384.0f;
            cyy = static_cast<float>(be_i16(g + pos + 2)) / 16384.0f;
            pos += 4;
        } else if (cflags & 0x0080) {
            if (pos + 8 > glen)
                break;
            cxx = static_cast<float>(be_i16(g + pos)) / 16384.0f;
            cxy = static_cast<float>(be_i16(g + pos + 2)) / 16384.0f;
            cyx = static_cast<float>(be_i16(g + pos + 4)) / 16384.0f;
            cyy = static_cast<float>(be_i16(g + pos + 6)) / 16384.0f;
            pos += 8;
        }
        float const nxx = xx * cxx + yx * cxy;
        float const nxy = xy * cxx + yy * cxy;
        float const nyx = xx * cyx + yx * cyy;
        float const nyy = xy * cyx + yy * cyy;
        float const ntx = xx * dx + yx * dy + tx;
        float const nty = xy * dx + yy * dy + ty;
        emit_glyph_contours(face, sub_glyph, head, loca, glyf, sx, sy, ntx, nty, nxx, nxy, nyx, nyy, depth + 1, dfuncs, draw_data, st);
        if (!(cflags & 0x0020))
            break;
    }
}

} // namespace

MIND_HB_API unsigned int hb_face_count(hb_blob_t* blob)
{
    if (!blob)
        return 0;
    unsigned int len = 0;
    char const* raw = hb_blob_get_data(blob, &len);
    if (!raw || len < 12)
        return 0;
    u8 const* p = reinterpret_cast<u8 const*>(raw);
    if (be_u32(p) == HB_TAG('t', 't', 'c', 'f'))
        return be_u32(p + 8);
    return 1;
}

MIND_HB_API unsigned int hb_face_get_index(hb_face_t const*) { return 0; }
MIND_HB_API void hb_face_make_immutable(hb_face_t*) { }
MIND_HB_API hb_blob_t* hb_face_reference_blob(hb_face_t*) { return hb_blob_get_empty(); }

MIND_HB_API unsigned int hb_face_get_table_tags(hb_face_t const* face, unsigned int start_offset, unsigned int* table_count, hb_tag_t* table_tags)
{
    static constexpr hb_tag_t kKnownTags[] = {
        HB_TAG('h', 'e', 'a', 'd'), HB_TAG('h', 'h', 'e', 'a'), HB_TAG('h', 'm', 't', 'x'),
        HB_TAG('m', 'a', 'x', 'p'), HB_TAG('c', 'm', 'a', 'p'), HB_TAG('l', 'o', 'c', 'a'),
        HB_TAG('g', 'l', 'y', 'f'), HB_TAG('n', 'a', 'm', 'e'), HB_TAG('O', 'S', '/', '2'),
        HB_TAG('p', 'o', 's', 't'), HB_TAG('k', 'e', 'r', 'n'), HB_TAG('G', 'D', 'E', 'F'),
        HB_TAG('G', 'S', 'U', 'B'), HB_TAG('G', 'P', 'O', 'S'), HB_TAG('C', 'F', 'F', ' '),
        HB_TAG('C', 'F', 'F', '2'), HB_TAG('f', 'v', 'a', 'r'), HB_TAG('g', 'v', 'a', 'r'),
        HB_TAG('H', 'V', 'A', 'R'), HB_TAG('M', 'V', 'A', 'R'), HB_TAG('S', 'T', 'A', 'T'),
        HB_TAG('M', 'A', 'T', 'H'), HB_TAG('C', 'O', 'L', 'R'), HB_TAG('C', 'P', 'A', 'L'),
        HB_TAG('S', 'V', 'G', ' '), HB_TAG('C', 'B', 'D', 'T'), HB_TAG('C', 'B', 'L', 'C'),
        HB_TAG('s', 'b', 'i', 'x'), HB_TAG('v', 'h', 'e', 'a'), HB_TAG('v', 'm', 't', 'x'),
    };
    Vector<hb_tag_t, 32> found;
    if (face) {
        for (hb_tag_t tag : kKnownTags) {
            TableBlob tb(face, tag);
            if (tb.len > 0)
                found.append(tag);
        }
    }
    if (table_count) {
        if (start_offset >= found.size()) {
            *table_count = 0;
        } else {
            unsigned int const avail = static_cast<unsigned int>(found.size() - start_offset);
            unsigned int const copy_n = (*table_count < avail && table_tags) ? *table_count : (table_tags ? avail : 0);
            for (unsigned int i = 0; i < copy_n; ++i)
                table_tags[i] = found[start_offset + i];
            *table_count = table_tags ? copy_n : avail;
        }
    }
    return static_cast<unsigned int>(found.size());
}

MIND_HB_API void hb_font_make_immutable(hb_font_t*) { }
MIND_HB_API void hb_font_set_synthetic_slant(hb_font_t*, float) { }
MIND_HB_API void hb_font_set_var_coords_normalized(hb_font_t*, int const*, unsigned int) { }
MIND_HB_API void hb_font_set_variations(hb_font_t*, hb_variation_t const*, unsigned int) { }

MIND_HB_API hb_position_t hb_font_get_glyph_v_advance(hb_font_t* font, hb_codepoint_t)
{
    int xs = 0, ys = 0;
    if (font)
        hb_font_get_scale(font, &xs, &ys);
    return -ys;
}

MIND_HB_API hb_bool_t hb_font_get_glyph_extents(hb_font_t* font, hb_codepoint_t glyph, hb_glyph_extents_t* extents)
{
    if (!font || !extents)
        return 0;
    hb_face_t* face = hb_font_get_face(font);
    if (!face)
        return 0;
    TableBlob head(face, HB_TAG('h', 'e', 'a', 'd'));
    TableBlob loca(face, HB_TAG('l', 'o', 'c', 'a'));
    TableBlob glyf(face, HB_TAG('g', 'l', 'y', 'f'));
    u8 const* g = nullptr;
    size_t glen = 0;
    if (!lookup_glyf_slice(face, glyph, head, loca, glyf, g, glen))
        return 0;
    if (glen < 10) {
        *extents = { 0, 0, 0, 0 };
        return 1;
    }
    i16 const x_min = be_i16(g + 2);
    i16 const y_min = be_i16(g + 4);
    i16 const x_max = be_i16(g + 6);
    i16 const y_max = be_i16(g + 8);
    extents->x_bearing = scale_x_metric(font, x_min);
    extents->y_bearing = scale_y_metric(font, y_max);
    extents->width = scale_x_metric(font, static_cast<int>(x_max) - static_cast<int>(x_min));
    extents->height = scale_y_metric(font, static_cast<int>(y_min) - static_cast<int>(y_max));
    return 1;
}

MIND_HB_API hb_draw_funcs_t* hb_draw_funcs_create(void)
{
    return new (std::nothrow) hb_draw_funcs_t();
}
MIND_HB_API void hb_draw_funcs_make_immutable(hb_draw_funcs_t*) { }
MIND_HB_API void hb_draw_funcs_set_move_to_func(hb_draw_funcs_t* d, hb_draw_move_to_func_t f, void* u, hb_destroy_func_t)
{
    if (d) {
        d->move_to = f;
        d->move_user = u;
    }
}
MIND_HB_API void hb_draw_funcs_set_line_to_func(hb_draw_funcs_t* d, hb_draw_line_to_func_t f, void* u, hb_destroy_func_t)
{
    if (d) {
        d->line_to = f;
        d->line_user = u;
    }
}
MIND_HB_API void hb_draw_funcs_set_quadratic_to_func(hb_draw_funcs_t* d, hb_draw_quadratic_to_func_t f, void* u, hb_destroy_func_t)
{
    if (d) {
        d->quad_to = f;
        d->quad_user = u;
    }
}
MIND_HB_API void hb_draw_funcs_set_cubic_to_func(hb_draw_funcs_t* d, hb_draw_cubic_to_func_t f, void* u, hb_destroy_func_t)
{
    if (d) {
        d->cubic_to = f;
        d->cubic_user = u;
    }
}
MIND_HB_API void hb_draw_funcs_set_close_path_func(hb_draw_funcs_t* d, hb_draw_close_path_func_t f, void* u, hb_destroy_func_t)
{
    if (d) {
        d->close_path = f;
        d->close_user = u;
    }
}

MIND_HB_API void hb_font_draw_glyph(hb_font_t* font, hb_codepoint_t glyph, hb_draw_funcs_t* dfuncs, void* draw_data)
{
    if (!font || !dfuncs)
        return;
    hb_face_t* face = hb_font_get_face(font);
    if (!face)
        return;
    unsigned int const upem = hb_face_get_upem(face);
    if (upem == 0)
        return;
    int xs = 0, ys = 0;
    hb_font_get_scale(font, &xs, &ys);
    float const sx = static_cast<float>(xs) / static_cast<float>(upem);
    float const sy = static_cast<float>(ys) / static_cast<float>(upem);
    TableBlob head(face, HB_TAG('h', 'e', 'a', 'd'));
    TableBlob loca(face, HB_TAG('l', 'o', 'c', 'a'));
    TableBlob glyf(face, HB_TAG('g', 'l', 'y', 'f'));
    hb_draw_state_t st {};
    emit_glyph_contours(face, glyph, head, loca, glyf, sx, sy, 0.0f, 0.0f, 1.0f, 0.0f, 0.0f, 1.0f, 0, dfuncs, draw_data, st);
}

MIND_HB_API void hb_buffer_add_latin1(hb_buffer_t* buffer, uint8_t const* text, int text_length, unsigned int item_offset, int item_length)
{
    if (!buffer || !text)
        return;
    unsigned int const total = text_length < 0 ? static_cast<unsigned int>(std::strlen(reinterpret_cast<char const*>(text))) : static_cast<unsigned int>(text_length);
    if (item_offset > total)
        return;
    unsigned int const count = item_length < 0 ? (total - item_offset) : static_cast<unsigned int>(item_length);
    unsigned int const end = (item_offset + count <= total) ? (item_offset + count) : total;
    for (unsigned int i = item_offset; i < end; ++i)
        hb_buffer_add(buffer, static_cast<hb_codepoint_t>(text[i]), i);
}

MIND_HB_API unsigned int hb_glyph_info_get_glyph_flags(hb_glyph_info_t const*) { return 0; }

MIND_HB_API hb_unicode_funcs_t* hb_unicode_funcs_get_default(void)
{
    return reinterpret_cast<hb_unicode_funcs_t*>(1);
}

MIND_HB_API hb_script_t hb_unicode_script(hb_unicode_funcs_t*, hb_codepoint_t cp)
{
    if ((cp >= 0x0600 && cp <= 0x06FF) || (cp >= 0x0750 && cp <= 0x077F) || (cp >= 0x08A0 && cp <= 0x08FF))
        return HB_SCRIPT_ARABIC;
    if (cp >= 0x0700 && cp <= 0x074F)
        return HB_SCRIPT_SYRIAC;
    if (cp >= 0x07C0 && cp <= 0x07FF)
        return HB_SCRIPT_NKO;
    if (cp >= 0x0840 && cp <= 0x085F)
        return HB_SCRIPT_MANDAIC;
    if (cp >= 0x1800 && cp <= 0x18AF)
        return HB_SCRIPT_MONGOLIAN;
    if (cp >= 0xA840 && cp <= 0xA87F)
        return HB_SCRIPT_PHAGS_PA;
    if (cp >= 0x10D00 && cp <= 0x10D3F)
        return HB_SCRIPT_HANIFI_ROHINGYA;
    if (cp >= 0x0590 && cp <= 0x05FF)
        return HB_SCRIPT_HEBREW;
    if (cp >= 0x0400 && cp <= 0x04FF)
        return HB_SCRIPT_CYRILLIC;
    if (cp >= 0x0370 && cp <= 0x03FF)
        return HB_SCRIPT_GREEK;
    if ((cp >= 0x0041 && cp <= 0x005A) || (cp >= 0x0061 && cp <= 0x007A) || (cp >= 0x00C0 && cp <= 0x024F))
        return HB_SCRIPT_LATIN;
    return HB_SCRIPT_COMMON;
}

MIND_HB_API hb_ot_name_entry_t const* hb_ot_name_list_names(hb_face_t* face, unsigned int* num_entries)
{
    static thread_local Vector<hb_ot_name_entry_t> s_entries;
    s_entries.clear();
    TableBlob name_tb(face, HB_TAG('n', 'a', 'm', 'e'));
    if (name_tb.has(0, 6)) {
        u16 const count = be_u16(name_tb.data + 2);
        hb_language_t const en_lang = hb_language_from_string("en", 2);
        for (u16 i = 0; i < count && name_tb.has(6 + 12 * static_cast<size_t>(i), 12); ++i) {
            size_t const rec = 6 + 12 * static_cast<size_t>(i);
            u16 const platform_id = be_u16(name_tb.data + rec);
            u16 const encoding_id = be_u16(name_tb.data + rec + 2);
            u16 const lang_id = be_u16(name_tb.data + rec + 4);
            u16 const name_id = be_u16(name_tb.data + rec + 6);
            if (!((platform_id == 3 && (encoding_id == 1 || encoding_id == 10)) || platform_id == 0 || (platform_id == 1 && encoding_id == 0)))
                continue;
            if (platform_id == 3 && lang_id != 0x0409 && lang_id != 0)
                continue;
            bool exists = false;
            for (auto const& e : s_entries) {
                if (e.name_id == name_id) {
                    exists = true;
                    break;
                }
            }
            if (!exists)
                s_entries.append(hb_ot_name_entry_t { name_id, rec, en_lang });
        }
    }
    if (num_entries)
        *num_entries = static_cast<unsigned int>(s_entries.size());
    return s_entries.data();
}

MIND_HB_API unsigned int hb_ot_name_get_utf8(hb_face_t* face, hb_ot_name_id_t name_id, hb_language_t, unsigned int* text_size, char* text)
{
    TableBlob name_tb(face, HB_TAG('n', 'a', 'm', 'e'));
    if (!name_tb.has(0, 6))
        return 0;
    u16 const count = be_u16(name_tb.data + 2);
    u16 const storage_off = be_u16(name_tb.data + 4);
    String decoded;
    for (u16 i = 0; i < count && name_tb.has(6 + 12 * static_cast<size_t>(i), 12); ++i) {
        size_t const rec = 6 + 12 * static_cast<size_t>(i);
        u16 const platform_id = be_u16(name_tb.data + rec);
        u16 const encoding_id = be_u16(name_tb.data + rec + 2);
        u16 const lang_id = be_u16(name_tb.data + rec + 4);
        u16 const nid = be_u16(name_tb.data + rec + 6);
        u16 const slen = be_u16(name_tb.data + rec + 8);
        u16 const soff = be_u16(name_tb.data + rec + 10);
        if (nid != name_id || slen == 0 || !name_tb.has(static_cast<size_t>(storage_off) + soff, slen))
            continue;
        u8 const* str_ptr = name_tb.data + storage_off + soff;
        if ((platform_id == 3 && (encoding_id == 1 || encoding_id == 10)) || platform_id == 0) {
            if (platform_id == 3 && lang_id != 0x0409 && !decoded.is_empty())
                continue;
            Vector<char16_t, 64> units;
            for (size_t u = 0; u + 1 < slen; u += 2) {
                char16_t const cu = static_cast<char16_t>(be_u16(str_ptr + u));
                if (cu == 0)
                    break;
                units.append(cu);
            }
            if (auto s = String::from_utf16_with_replacement_character(Utf16View { units.data(), units.size() }); !s.is_error()) {
                decoded = s.release_value();
                if (platform_id == 3 && lang_id == 0x0409)
                    break;
            }
        } else if (platform_id == 1 && encoding_id == 0 && decoded.is_empty()) {
            if (auto s = String::from_utf8(StringView { reinterpret_cast<char const*>(str_ptr), slen }); !s.is_error())
                decoded = s.release_value();
        }
    }
    auto bytes = decoded.bytes_as_string_view();
    unsigned int const full_len = static_cast<unsigned int>(bytes.length());
    if (text && text_size && *text_size > 0) {
        unsigned int const copy_len = (*text_size - 1 < full_len) ? (*text_size - 1) : full_len;
        if (copy_len > 0)
            std::memcpy(text, bytes.characters_without_null_termination(), copy_len);
        text[copy_len] = '\0';
        *text_size = copy_len;
    } else if (text_size) {
        *text_size = 0;
    }
    return full_len;
}

MIND_HB_API hb_bool_t hb_ot_metrics_get_position(hb_font_t* font, hb_ot_metrics_tag_t tag, hb_position_t* position)
{
    if (!font || !position)
        return 0;
    hb_face_t* face = hb_font_get_face(font);
    if (!face)
        return 0;
    TableBlob os2(face, HB_TAG('O', 'S', '/', '2'));
    TableBlob hhea(face, HB_TAG('h', 'h', 'e', 'a'));
    TableBlob post(face, HB_TAG('p', 'o', 's', 't'));
    bool const use_typo = os2.has(62, 12) && ((be_u16(os2.data + 62) & (1U << 7)) != 0);

    if (tag == HB_OT_METRICS_TAG_HORIZONTAL_ASCENDER) {
        if (use_typo) {
            *position = scale_y_metric(font, be_i16(os2.data + 68));
            return 1;
        }
        if (hhea.has(4, 2)) {
            *position = scale_y_metric(font, be_i16(hhea.data + 4));
            return 1;
        }
        return 0;
    }
    if (tag == HB_OT_METRICS_TAG_HORIZONTAL_DESCENDER) {
        if (use_typo) {
            *position = scale_y_metric(font, be_i16(os2.data + 70));
            return 1;
        }
        if (hhea.has(6, 2)) {
            *position = scale_y_metric(font, be_i16(hhea.data + 6));
            return 1;
        }
        return 0;
    }
    if (tag == HB_OT_METRICS_TAG_HORIZONTAL_LINE_GAP) {
        if (use_typo) {
            *position = scale_y_metric(font, be_i16(os2.data + 72));
            return 1;
        }
        if (hhea.has(8, 2)) {
            *position = scale_y_metric(font, be_i16(hhea.data + 8));
            return 1;
        }
        return 0;
    }
    if (tag == HB_OT_METRICS_TAG_X_HEIGHT) {
        if (os2.has(0, 2) && be_u16(os2.data) >= 2 && os2.has(86, 2)) {
            *position = scale_y_metric(font, be_i16(os2.data + 86));
            return 1;
        }
        return 0;
    }
    if (tag == HB_OT_METRICS_TAG_CAP_HEIGHT) {
        if (os2.has(0, 2) && be_u16(os2.data) >= 2 && os2.has(88, 2)) {
            *position = scale_y_metric(font, be_i16(os2.data + 88));
            return 1;
        }
        return 0;
    }
    if (tag == HB_OT_METRICS_TAG_UNDERLINE_SIZE) {
        if (post.has(10, 2)) {
            *position = scale_y_metric(font, be_i16(post.data + 10));
            return 1;
        }
        return 0;
    }
    return 0;
}

MIND_HB_API void hb_ot_metrics_get_position_with_fallback(hb_font_t* font, hb_ot_metrics_tag_t tag, hb_position_t* position)
{
    if (!position)
        return;
    if (hb_ot_metrics_get_position(font, tag, position))
        return;
    hb_font_extents_t ext {};
    if (font && hb_font_get_h_extents(font, &ext)) {
        if (tag == HB_OT_METRICS_TAG_HORIZONTAL_ASCENDER) {
            *position = ext.ascender;
            return;
        }
        if (tag == HB_OT_METRICS_TAG_HORIZONTAL_DESCENDER) {
            *position = ext.descender;
            return;
        }
        if (tag == HB_OT_METRICS_TAG_HORIZONTAL_LINE_GAP) {
            *position = ext.line_gap;
            return;
        }
    }
    *position = 0;
}

MIND_HB_API float hb_ot_metrics_get_variation(hb_font_t*, hb_ot_metrics_tag_t) { return 0.0f; }

MIND_HB_API unsigned int hb_ot_var_get_axis_count(hb_face_t* face)
{
    TableBlob fvar(face, HB_TAG('f', 'v', 'a', 'r'));
    return fvar.has(8, 2) ? be_u16(fvar.data + 8) : 0;
}

MIND_HB_API unsigned int hb_ot_var_get_axis_infos(hb_face_t* face, unsigned int start_offset, unsigned int* axes_count, hb_ot_var_axis_info_t* axes_array)
{
    TableBlob fvar(face, HB_TAG('f', 'v', 'a', 'r'));
    if (!fvar.has(0, 16)) {
        if (axes_count)
            *axes_count = 0;
        return 0;
    }
    u16 const first_axis_off = be_u16(fvar.data + 4);
    u16 const total_axes = be_u16(fvar.data + 8);
    u16 const axis_size = be_u16(fvar.data + 10);
    if (axis_size < 20) {
        if (axes_count)
            *axes_count = 0;
        return 0;
    }
    if (axes_count) {
        if (start_offset >= total_axes) {
            *axes_count = 0;
        } else {
            unsigned int const avail = total_axes - start_offset;
            unsigned int const n = (*axes_count < avail && axes_array) ? *axes_count : (axes_array ? avail : 0);
            for (unsigned int i = 0; i < n; ++i) {
                unsigned int const idx = start_offset + i;
                size_t const off = static_cast<size_t>(first_axis_off) + static_cast<size_t>(idx) * axis_size;
                if (!fvar.has(off, 20))
                    break;
                axes_array[i] = hb_ot_var_axis_info_t {
                    .axis_index = idx,
                    .tag = be_u32(fvar.data + off),
                    .name_id = be_u16(fvar.data + off + 18),
                    .flags = be_u16(fvar.data + off + 16),
                    .min_value = static_cast<float>(static_cast<int32_t>(be_u32(fvar.data + off + 4))) / 65536.0f,
                    .default_value = static_cast<float>(static_cast<int32_t>(be_u32(fvar.data + off + 8))) / 65536.0f,
                    .max_value = static_cast<float>(static_cast<int32_t>(be_u32(fvar.data + off + 12))) / 65536.0f,
                    .reserved = 0,
                };
            }
            *axes_count = axes_array ? n : avail;
        }
    }
    return total_axes;
}

MIND_HB_API unsigned int hb_ot_var_get_named_instance_count(hb_face_t* face)
{
    TableBlob fvar(face, HB_TAG('f', 'v', 'a', 'r'));
    return fvar.has(12, 2) ? be_u16(fvar.data + 12) : 0;
}

MIND_HB_API unsigned int hb_ot_var_named_instance_get_design_coords(hb_face_t* face, unsigned int instance_index, unsigned int* coords_length, float* coords)
{
    TableBlob fvar(face, HB_TAG('f', 'v', 'a', 'r'));
    if (!fvar.has(0, 16)) {
        if (coords_length)
            *coords_length = 0;
        return 0;
    }
    u16 const first_axis_off = be_u16(fvar.data + 4);
    u16 const axis_count = be_u16(fvar.data + 8);
    u16 const axis_size = be_u16(fvar.data + 10);
    u16 const inst_count = be_u16(fvar.data + 12);
    u16 const inst_size = be_u16(fvar.data + 14);
    if (instance_index >= inst_count || inst_size < 4 + axis_count * 4) {
        if (coords_length)
            *coords_length = 0;
        return 0;
    }
    size_t const off = static_cast<size_t>(first_axis_off) + static_cast<size_t>(axis_count) * axis_size + static_cast<size_t>(instance_index) * inst_size + 4;
    if (!fvar.has(off, static_cast<size_t>(axis_count) * 4)) {
        if (coords_length)
            *coords_length = 0;
        return 0;
    }
    if (coords_length) {
        unsigned int const n = (*coords_length < axis_count && coords) ? *coords_length : (coords ? axis_count : 0);
        for (unsigned int i = 0; i < n; ++i)
            coords[i] = static_cast<float>(static_cast<int32_t>(be_u32(fvar.data + off + i * 4))) / 65536.0f;
        *coords_length = coords ? n : axis_count;
    }
    return axis_count;
}

MIND_HB_API hb_bool_t hb_ot_color_has_layers(hb_face_t*) { return 0; }
MIND_HB_API hb_bool_t hb_ot_color_has_paint(hb_face_t*) { return 0; }
MIND_HB_API hb_bool_t hb_ot_color_has_svg(hb_face_t*) { return 0; }

MIND_HB_API hb_bool_t hb_ot_math_has_data(hb_face_t*) { return 0; }
MIND_HB_API hb_position_t hb_ot_math_get_constant(hb_font_t*, hb_ot_math_constant_t) { return 0; }
MIND_HB_API hb_position_t hb_ot_math_get_min_connector_overlap(hb_font_t*, hb_direction_t) { return 0; }
MIND_HB_API unsigned int hb_ot_math_get_glyph_variants(hb_font_t*, hb_codepoint_t, hb_direction_t, unsigned int, unsigned int* variants_count, hb_ot_math_glyph_variant_t*)
{
    if (variants_count)
        *variants_count = 0;
    return 0;
}
MIND_HB_API unsigned int hb_ot_math_get_glyph_assembly(hb_font_t*, hb_codepoint_t, hb_direction_t, unsigned int, unsigned int* parts_count, hb_ot_math_glyph_part_t*, hb_position_t* italics_correction)
{
    if (parts_count)
        *parts_count = 0;
    if (italics_correction)
        *italics_correction = 0;
    return 0;
}
