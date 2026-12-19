/*
 * SPDX-License-Identifier: BSD-2-Clause
 * HarfBuzz OpenType metrics/name/variation/outline declarations extending `ports/harfbuzz` for Ladybird `LibGfx` (`264-LBD-0002`).
 */
#pragma once

#include <harfbuzz/hb-ot.h>
#include <harfbuzz/hb.h>

HB_BEGIN_DECLS

#ifndef HB_GLYPH_FLAG_UNSAFE_TO_BREAK
#    define HB_GLYPH_FLAG_UNSAFE_TO_BREAK 0x00000001u
#endif

#ifndef HB_SCRIPT_SYRIAC
#    define HB_SCRIPT_SYRIAC          ((hb_script_t)HB_TAG('S', 'y', 'r', 'c'))
#    define HB_SCRIPT_MONGOLIAN       ((hb_script_t)HB_TAG('M', 'o', 'n', 'g'))
#    define HB_SCRIPT_NKO             ((hb_script_t)HB_TAG('N', 'k', 'o', 'o'))
#    define HB_SCRIPT_PHAGS_PA        ((hb_script_t)HB_TAG('P', 'h', 'a', 'g'))
#    define HB_SCRIPT_MANDAIC         ((hb_script_t)HB_TAG('M', 'a', 'n', 'd'))
#    define HB_SCRIPT_HANIFI_ROHINGYA ((hb_script_t)HB_TAG('R', 'o', 'h', 'g'))
#endif

#ifndef HB_OT_NAME_ID_FONT_FAMILY
typedef unsigned int hb_ot_name_id_t;
#    define HB_OT_NAME_ID_FONT_FAMILY        1u
#    define HB_OT_NAME_ID_FULL_NAME          4u
#    define HB_OT_NAME_ID_POSTSCRIPT_NAME    6u
#    define HB_OT_NAME_ID_TYPOGRAPHIC_FAMILY 16u
#    define HB_OT_NAME_ID_WWS_FAMILY         21u

typedef struct hb_ot_name_entry_t {
    hb_ot_name_id_t name_id;
    uint32_t var;
    hb_language_t language;
} hb_ot_name_entry_t;
#endif

#ifndef HB_OT_METRICS_TAG_HORIZONTAL_ASCENDER
typedef hb_tag_t hb_ot_metrics_tag_t;
#    define HB_OT_METRICS_TAG_HORIZONTAL_ASCENDER  HB_TAG('h', 'a', 's', 'c')
#    define HB_OT_METRICS_TAG_HORIZONTAL_DESCENDER HB_TAG('h', 'd', 's', 'c')
#    define HB_OT_METRICS_TAG_HORIZONTAL_LINE_GAP  HB_TAG('h', 'l', 'g', 'p')
#    define HB_OT_METRICS_TAG_CAP_HEIGHT           HB_TAG('c', 'p', 'h', 't')
#    define HB_OT_METRICS_TAG_X_HEIGHT             HB_TAG('x', 'h', 'g', 't')
#    define HB_OT_METRICS_TAG_UNDERLINE_SIZE       HB_TAG('u', 'n', 'd', 's')
#endif

#ifndef HB_OT_TAG_VAR_AXIS_WEIGHT
#    define HB_OT_TAG_VAR_AXIS_ITALIC HB_TAG('i', 't', 'a', 'l')
#    define HB_OT_TAG_VAR_AXIS_SLANT  HB_TAG('s', 'l', 'n', 't')
#    define HB_OT_TAG_VAR_AXIS_WEIGHT HB_TAG('w', 'g', 'h', 't')
#    define HB_OT_TAG_VAR_AXIS_WIDTH  HB_TAG('w', 'd', 't', 'h')

typedef struct hb_ot_var_axis_info_t {
    unsigned int axis_index;
    hb_tag_t tag;
    unsigned int name_id;
    unsigned int flags;
    float min_value;
    float default_value;
    float max_value;
    unsigned int reserved;
} hb_ot_var_axis_info_t;

typedef struct hb_variation_t {
    hb_tag_t tag;
    float value;
} hb_variation_t;
#endif

typedef enum {
    HB_OT_MATH_CONSTANT_SCRIPT_PERCENT_SCALE_DOWN = 0,
    HB_OT_MATH_CONSTANT_SCRIPT_SCRIPT_PERCENT_SCALE_DOWN = 1,
    HB_OT_MATH_CONSTANT_RADICAL_DEGREE_BOTTOM_RAISE_PERCENT = 55
} hb_ot_math_constant_t;

#define HB_OT_MATH_GLYPH_PART_FLAG_EXTENDER 0x00000001u

typedef struct hb_ot_math_glyph_variant_t {
    hb_codepoint_t glyph;
    hb_position_t advance;
} hb_ot_math_glyph_variant_t;

typedef struct hb_ot_math_glyph_part_t {
    hb_codepoint_t glyph;
    hb_position_t start_connector_length;
    hb_position_t end_connector_length;
    hb_position_t full_advance;
    unsigned int flags;
} hb_ot_math_glyph_part_t;

typedef struct hb_draw_funcs_t hb_draw_funcs_t;

typedef struct hb_draw_state_t {
    hb_bool_t path_open;
    float path_start_x;
    float path_start_y;
    float current_x;
    float current_y;
    uint32_t reserved1;
    uint32_t reserved2;
    uint32_t reserved3;
    uint32_t reserved4;
    uint32_t reserved5;
    uint32_t reserved6;
    uint32_t reserved7;
} hb_draw_state_t;

typedef void (*hb_draw_move_to_func_t)(hb_draw_funcs_t* dfuncs, void* draw_data, hb_draw_state_t* st, float to_x, float to_y, void* user_data);
typedef void (*hb_draw_line_to_func_t)(hb_draw_funcs_t* dfuncs, void* draw_data, hb_draw_state_t* st, float to_x, float to_y, void* user_data);
typedef void (*hb_draw_quadratic_to_func_t)(hb_draw_funcs_t* dfuncs, void* draw_data, hb_draw_state_t* st, float control_x, float control_y, float to_x, float to_y, void* user_data);
typedef void (*hb_draw_cubic_to_func_t)(hb_draw_funcs_t* dfuncs, void* draw_data, hb_draw_state_t* st, float control1_x, float control1_y, float control2_x, float control2_y, float to_x, float to_y, void* user_data);
typedef void (*hb_draw_close_path_func_t)(hb_draw_funcs_t* dfuncs, void* draw_data, hb_draw_state_t* st, void* user_data);

typedef struct hb_unicode_funcs_t hb_unicode_funcs_t;

HB_EXTERN unsigned int hb_face_count(hb_blob_t* blob);
HB_EXTERN unsigned int hb_face_get_index(hb_face_t const* face);
HB_EXTERN void hb_face_make_immutable(hb_face_t* face);
HB_EXTERN hb_blob_t* hb_face_reference_blob(hb_face_t* face);
HB_EXTERN unsigned int hb_face_get_table_tags(hb_face_t const* face, unsigned int start_offset, unsigned int* table_count, hb_tag_t* table_tags);

HB_EXTERN void hb_font_make_immutable(hb_font_t* font);
HB_EXTERN void hb_font_set_synthetic_slant(hb_font_t* font, float slant);
HB_EXTERN void hb_font_set_var_coords_normalized(hb_font_t* font, int const* coords, unsigned int coords_length);
HB_EXTERN void hb_font_set_variations(hb_font_t* font, hb_variation_t const* variations, unsigned int variations_length);
HB_EXTERN hb_position_t hb_font_get_glyph_v_advance(hb_font_t* font, hb_codepoint_t glyph);
HB_EXTERN hb_bool_t hb_font_get_glyph_extents(hb_font_t* font, hb_codepoint_t glyph, hb_glyph_extents_t* extents);
HB_EXTERN void hb_font_draw_glyph(hb_font_t* font, hb_codepoint_t glyph, hb_draw_funcs_t* dfuncs, void* draw_data);

HB_EXTERN hb_draw_funcs_t* hb_draw_funcs_create(void);
HB_EXTERN void hb_draw_funcs_make_immutable(hb_draw_funcs_t* dfuncs);
HB_EXTERN void hb_draw_funcs_set_move_to_func(hb_draw_funcs_t* dfuncs, hb_draw_move_to_func_t func, void* user_data, hb_destroy_func_t destroy);
HB_EXTERN void hb_draw_funcs_set_line_to_func(hb_draw_funcs_t* dfuncs, hb_draw_line_to_func_t func, void* user_data, hb_destroy_func_t destroy);
HB_EXTERN void hb_draw_funcs_set_quadratic_to_func(hb_draw_funcs_t* dfuncs, hb_draw_quadratic_to_func_t func, void* user_data, hb_destroy_func_t destroy);
HB_EXTERN void hb_draw_funcs_set_cubic_to_func(hb_draw_funcs_t* dfuncs, hb_draw_cubic_to_func_t func, void* user_data, hb_destroy_func_t destroy);
HB_EXTERN void hb_draw_funcs_set_close_path_func(hb_draw_funcs_t* dfuncs, hb_draw_close_path_func_t func, void* user_data, hb_destroy_func_t destroy);

HB_EXTERN void hb_buffer_add_latin1(hb_buffer_t* buffer, uint8_t const* text, int text_length, unsigned int item_offset, int item_length);
HB_EXTERN unsigned int hb_glyph_info_get_glyph_flags(hb_glyph_info_t const* info);

HB_EXTERN hb_unicode_funcs_t* hb_unicode_funcs_get_default(void);
HB_EXTERN hb_script_t hb_unicode_script(hb_unicode_funcs_t* ufuncs, hb_codepoint_t unicode);

HB_EXTERN hb_ot_name_entry_t const* hb_ot_name_list_names(hb_face_t* face, unsigned int* num_entries);
HB_EXTERN unsigned int hb_ot_name_get_utf8(hb_face_t* face, hb_ot_name_id_t name_id, hb_language_t language, unsigned int* text_size, char* text);

HB_EXTERN hb_bool_t hb_ot_metrics_get_position(hb_font_t* font, hb_ot_metrics_tag_t metrics_tag, hb_position_t* position);
HB_EXTERN void hb_ot_metrics_get_position_with_fallback(hb_font_t* font, hb_ot_metrics_tag_t metrics_tag, hb_position_t* position);
HB_EXTERN float hb_ot_metrics_get_variation(hb_font_t* font, hb_ot_metrics_tag_t metrics_tag);

HB_EXTERN unsigned int hb_ot_var_get_axis_count(hb_face_t* face);
HB_EXTERN unsigned int hb_ot_var_get_axis_infos(hb_face_t* face, unsigned int start_offset, unsigned int* axes_count, hb_ot_var_axis_info_t* axes_array);
HB_EXTERN unsigned int hb_ot_var_get_named_instance_count(hb_face_t* face);
HB_EXTERN unsigned int hb_ot_var_named_instance_get_design_coords(hb_face_t* face, unsigned int instance_index, unsigned int* coords_length, float* coords);

HB_EXTERN hb_bool_t hb_ot_color_has_layers(hb_face_t* face);
HB_EXTERN hb_bool_t hb_ot_color_has_paint(hb_face_t* face);
HB_EXTERN hb_bool_t hb_ot_color_has_svg(hb_face_t* face);

HB_EXTERN hb_bool_t hb_ot_math_has_data(hb_face_t* face);
HB_EXTERN hb_position_t hb_ot_math_get_constant(hb_font_t* font, hb_ot_math_constant_t constant);
HB_EXTERN hb_position_t hb_ot_math_get_min_connector_overlap(hb_font_t* font, hb_direction_t direction);
HB_EXTERN unsigned int hb_ot_math_get_glyph_variants(hb_font_t* font, hb_codepoint_t glyph, hb_direction_t direction, unsigned int start_offset, unsigned int* variants_count, hb_ot_math_glyph_variant_t* variants);
HB_EXTERN unsigned int hb_ot_math_get_glyph_assembly(hb_font_t* font, hb_codepoint_t glyph, hb_direction_t direction, unsigned int start_offset, unsigned int* parts_count, hb_ot_math_glyph_part_t* parts, hb_position_t* italics_correction);

HB_END_DECLS
