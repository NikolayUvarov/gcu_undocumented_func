#ifndef HB_H
#define HB_H

/* First-party HarfBuzz 9.0.0 core shaping C ABI header for MIND Core ports (`ports/harfbuzz/`, 650-DEV-0012). */

#include <stddef.h>
#include <stdint.h>
#include "hb-version.h"

HB_BEGIN_DECLS

typedef uint32_t hb_codepoint_t;
typedef int32_t  hb_position_t;
typedef uint32_t hb_mask_t;
typedef uint32_t hb_tag_t;

#define HB_TAG(c1, c2, c3, c4) \
    ((hb_tag_t)((((uint32_t)(c1) & 0xFFU) << 24) | \
                (((uint32_t)(c2) & 0xFFU) << 16) | \
                (((uint32_t)(c3) & 0xFFU) <<  8) | \
                (((uint32_t)(c4) & 0xFFU))))

#define HB_TAG_NONE HB_TAG(0, 0, 0, 0)
#define HB_TAG_MAX  HB_TAG(0xFF, 0xFF, 0xFF, 0xFF)

typedef enum {
    HB_DIRECTION_INVALID = 0,
    HB_DIRECTION_LTR = 4,
    HB_DIRECTION_RTL = 5,
    HB_DIRECTION_TTB = 6,
    HB_DIRECTION_BTT = 7
} hb_direction_t;

#define HB_DIRECTION_IS_VALID(dir)      ((((unsigned int)(dir)) & ~3U) == 4U)
#define HB_DIRECTION_IS_HORIZONTAL(dir) ((((unsigned int)(dir)) & ~1U) == 4U)
#define HB_DIRECTION_IS_VERTICAL(dir)   ((((unsigned int)(dir)) & ~1U) == 6U)
#define HB_DIRECTION_IS_FORWARD(dir)    ((((unsigned int)(dir)) & ~2U) == 4U)
#define HB_DIRECTION_IS_BACKWARD(dir)   ((((unsigned int)(dir)) & ~2U) == 5U)

HB_EXTERN hb_direction_t hb_direction_from_string(const char *str, int len);
HB_EXTERN const char *hb_direction_to_string(hb_direction_t direction);

typedef enum {
    HB_SCRIPT_COMMON      = HB_TAG('Z','y','y','y'),
    HB_SCRIPT_INHERITED   = HB_TAG('Z','i','n','h'),
    HB_SCRIPT_UNKNOWN     = HB_TAG('Z','z','z','z'),
    HB_SCRIPT_ARABIC      = HB_TAG('A','r','a','b'),
    HB_SCRIPT_ARMENIAN    = HB_TAG('A','r','m','n'),
    HB_SCRIPT_BENGALI     = HB_TAG('B','e','n','g'),
    HB_SCRIPT_CYRILLIC    = HB_TAG('C','y','r','l'),
    HB_SCRIPT_DEVANAGARI  = HB_TAG('D','e','v','a'),
    HB_SCRIPT_GEORGIAN    = HB_TAG('G','e','o','r'),
    HB_SCRIPT_GREEK       = HB_TAG('G','r','e','k'),
    HB_SCRIPT_HAN         = HB_TAG('H','a','n','i'),
    HB_SCRIPT_HANGUL      = HB_TAG('H','a','n','g'),
    HB_SCRIPT_HEBREW      = HB_TAG('H','e','b','r'),
    HB_SCRIPT_HIRAGANA    = HB_TAG('H','i','r','a'),
    HB_SCRIPT_KATAKANA    = HB_TAG('K','a','n','a'),
    HB_SCRIPT_LATIN       = HB_TAG('L','a','t','n'),
    HB_SCRIPT_THAI        = HB_TAG('T','h','a','i'),
    HB_SCRIPT_INVALID     = HB_TAG_NONE
} hb_script_t;

HB_EXTERN hb_script_t hb_script_from_iso15924_tag(hb_tag_t tag);
HB_EXTERN hb_script_t hb_script_from_string(const char *str, int len);
HB_EXTERN hb_tag_t hb_script_to_iso15924_tag(hb_script_t script);
HB_EXTERN hb_direction_t hb_script_get_horizontal_direction(hb_script_t script);

typedef const struct hb_language_impl_t *hb_language_t;
#define HB_LANGUAGE_INVALID ((hb_language_t)0)

HB_EXTERN hb_language_t hb_language_from_string(const char *str, int len);
HB_EXTERN const char *hb_language_to_string(hb_language_t language);
HB_EXTERN hb_language_t hb_language_get_default(void);

typedef void (*hb_destroy_func_t)(void *user_data);

typedef enum {
    HB_MEMORY_MODE_DUPLICATE = 0,
    HB_MEMORY_MODE_READONLY = 1,
    HB_MEMORY_MODE_WRITABLE = 2,
    HB_MEMORY_MODE_READONLY_MAY_MAKE_WRITABLE = 3
} hb_memory_mode_t;

typedef struct hb_blob_t hb_blob_t;
typedef struct hb_face_t hb_face_t;
typedef struct hb_font_t hb_font_t;
typedef struct hb_buffer_t hb_buffer_t;

HB_EXTERN hb_blob_t *hb_blob_create(
    const char *data,
    unsigned int length,
    hb_memory_mode_t mode,
    void *user_data,
    hb_destroy_func_t destroy);
HB_EXTERN hb_blob_t *hb_blob_create_from_file(const char *file_name);
HB_EXTERN hb_blob_t *hb_blob_create_from_file_or_fail(const char *file_name);
HB_EXTERN hb_blob_t *hb_blob_get_empty(void);
HB_EXTERN hb_blob_t *hb_blob_reference(hb_blob_t *blob);
HB_EXTERN void hb_blob_destroy(hb_blob_t *blob);
HB_EXTERN unsigned int hb_blob_get_length(hb_blob_t *blob);
HB_EXTERN const char *hb_blob_get_data(hb_blob_t *blob, unsigned int *length);

typedef hb_blob_t *(*hb_reference_table_func_t)(hb_face_t *face, hb_tag_t tag, void *user_data);

HB_EXTERN hb_face_t *hb_face_create(hb_blob_t *blob, unsigned int index);
HB_EXTERN hb_face_t *hb_face_create_for_tables(
    hb_reference_table_func_t reference_table_func,
    void *user_data,
    hb_destroy_func_t destroy);
HB_EXTERN hb_face_t *hb_face_get_empty(void);
HB_EXTERN hb_face_t *hb_face_reference(hb_face_t *face);
HB_EXTERN void hb_face_destroy(hb_face_t *face);
HB_EXTERN unsigned int hb_face_get_glyph_count(const hb_face_t *face);
HB_EXTERN void hb_face_set_glyph_count(hb_face_t *face, unsigned int glyph_count);
HB_EXTERN unsigned int hb_face_get_upem(const hb_face_t *face);
HB_EXTERN void hb_face_set_upem(hb_face_t *face, unsigned int upem);
HB_EXTERN hb_blob_t *hb_face_reference_table(const hb_face_t *face, hb_tag_t tag);

typedef struct hb_font_extents_t {
    hb_position_t ascender;
    hb_position_t descender;
    hb_position_t line_gap;
    hb_position_t reserved9;
    hb_position_t reserved8;
    hb_position_t reserved7;
    hb_position_t reserved6;
    hb_position_t reserved5;
    hb_position_t reserved4;
    hb_position_t reserved3;
    hb_position_t reserved2;
    hb_position_t reserved1;
} hb_font_extents_t;

typedef struct hb_glyph_extents_t {
    hb_position_t x_bearing;
    hb_position_t y_bearing;
    hb_position_t width;
    hb_position_t height;
} hb_glyph_extents_t;

HB_EXTERN hb_font_t *hb_font_create(hb_face_t *face);
HB_EXTERN hb_font_t *hb_font_create_sub_font(hb_font_t *parent);
HB_EXTERN hb_font_t *hb_font_get_empty(void);
HB_EXTERN hb_font_t *hb_font_reference(hb_font_t *font);
HB_EXTERN void hb_font_destroy(hb_font_t *font);
HB_EXTERN hb_face_t *hb_font_get_face(hb_font_t *font);
HB_EXTERN void hb_font_set_scale(hb_font_t *font, int x_scale, int y_scale);
HB_EXTERN void hb_font_get_scale(hb_font_t *font, int *x_scale, int *y_scale);
HB_EXTERN void hb_font_set_ppem(hb_font_t *font, unsigned int x_ppem, unsigned int y_ppem);
HB_EXTERN void hb_font_get_ppem(hb_font_t *font, unsigned int *x_ppem, unsigned int *y_ppem);
HB_EXTERN void hb_font_set_ptem(hb_font_t *font, float ptem);
HB_EXTERN float hb_font_get_ptem(hb_font_t *font);
HB_EXTERN hb_bool_t hb_font_get_nominal_glyph(
    hb_font_t *font,
    hb_codepoint_t unicode,
    hb_codepoint_t *glyph);
HB_EXTERN hb_position_t hb_font_get_glyph_h_advance(hb_font_t *font, hb_codepoint_t glyph);
HB_EXTERN hb_bool_t hb_font_get_h_extents(hb_font_t *font, hb_font_extents_t *extents);

typedef struct hb_glyph_info_t {
    hb_codepoint_t codepoint;
    hb_mask_t      mask;
    uint32_t       cluster;
    uint32_t       var1;
    uint32_t       var2;
} hb_glyph_info_t;

typedef struct hb_glyph_position_t {
    hb_position_t x_advance;
    hb_position_t y_advance;
    hb_position_t x_offset;
    hb_position_t y_offset;
    uint32_t      var;
} hb_glyph_position_t;

typedef enum {
    HB_BUFFER_CONTENT_TYPE_INVALID = 0,
    HB_BUFFER_CONTENT_TYPE_UNICODE = 1,
    HB_BUFFER_CONTENT_TYPE_GLYPHS  = 2
} hb_buffer_content_type_t;

typedef enum {
    HB_BUFFER_FLAG_DEFAULT                      = 0x00000000u,
    HB_BUFFER_FLAG_BOT                          = 0x00000001u,
    HB_BUFFER_FLAG_EOT                          = 0x00000002u,
    HB_BUFFER_FLAG_PRESERVE_DEFAULT_IGNORABLES  = 0x00000004u,
    HB_BUFFER_FLAG_REMOVE_DEFAULT_IGNORABLES    = 0x00000008u,
    HB_BUFFER_FLAG_DO_NOT_INSERT_DOTTED_CIRCLE  = 0x00000010u
} hb_buffer_flags_t;

typedef enum {
    HB_BUFFER_CLUSTER_LEVEL_MONOTONE_GRAPHEMES  = 0,
    HB_BUFFER_CLUSTER_LEVEL_MONOTONE_CHARACTERS = 1,
    HB_BUFFER_CLUSTER_LEVEL_CHARACTERS          = 2,
    HB_BUFFER_CLUSTER_LEVEL_DEFAULT             = HB_BUFFER_CLUSTER_LEVEL_MONOTONE_GRAPHEMES
} hb_buffer_cluster_level_t;

HB_EXTERN hb_buffer_t *hb_buffer_create(void);
HB_EXTERN hb_buffer_t *hb_buffer_get_empty(void);
HB_EXTERN hb_buffer_t *hb_buffer_reference(hb_buffer_t *buffer);
HB_EXTERN void hb_buffer_destroy(hb_buffer_t *buffer);
HB_EXTERN void hb_buffer_reset(hb_buffer_t *buffer);
HB_EXTERN void hb_buffer_clear_contents(hb_buffer_t *buffer);
HB_EXTERN void hb_buffer_set_content_type(hb_buffer_t *buffer, hb_buffer_content_type_t content_type);
HB_EXTERN hb_buffer_content_type_t hb_buffer_get_content_type(const hb_buffer_t *buffer);
HB_EXTERN void hb_buffer_set_direction(hb_buffer_t *buffer, hb_direction_t direction);
HB_EXTERN hb_direction_t hb_buffer_get_direction(const hb_buffer_t *buffer);
HB_EXTERN void hb_buffer_set_script(hb_buffer_t *buffer, hb_script_t script);
HB_EXTERN hb_script_t hb_buffer_get_script(const hb_buffer_t *buffer);
HB_EXTERN void hb_buffer_set_language(hb_buffer_t *buffer, hb_language_t language);
HB_EXTERN hb_language_t hb_buffer_get_language(const hb_buffer_t *buffer);
HB_EXTERN void hb_buffer_set_flags(hb_buffer_t *buffer, hb_buffer_flags_t flags);
HB_EXTERN hb_buffer_flags_t hb_buffer_get_flags(const hb_buffer_t *buffer);
HB_EXTERN void hb_buffer_set_cluster_level(hb_buffer_t *buffer, hb_buffer_cluster_level_t cluster_level);
HB_EXTERN hb_buffer_cluster_level_t hb_buffer_get_cluster_level(const hb_buffer_t *buffer);
HB_EXTERN hb_bool_t hb_buffer_set_length(hb_buffer_t *buffer, unsigned int length);
HB_EXTERN unsigned int hb_buffer_get_length(const hb_buffer_t *buffer);

HB_EXTERN void hb_buffer_add(hb_buffer_t *buffer, hb_codepoint_t codepoint, unsigned int cluster);
HB_EXTERN void hb_buffer_add_utf8(
    hb_buffer_t *buffer,
    const char *text,
    int text_length,
    unsigned int item_offset,
    int item_length);
HB_EXTERN void hb_buffer_add_utf16(
    hb_buffer_t *buffer,
    const uint16_t *text,
    int text_length,
    unsigned int item_offset,
    int item_length);
HB_EXTERN void hb_buffer_add_utf32(
    hb_buffer_t *buffer,
    const uint32_t *text,
    int text_length,
    unsigned int item_offset,
    int item_length);
HB_EXTERN void hb_buffer_add_codepoints(
    hb_buffer_t *buffer,
    const hb_codepoint_t *text,
    int text_length,
    unsigned int item_offset,
    int item_length);

HB_EXTERN void hb_buffer_guess_segment_properties(hb_buffer_t *buffer);
HB_EXTERN hb_glyph_info_t *hb_buffer_get_glyph_infos(hb_buffer_t *buffer, unsigned int *length);
HB_EXTERN hb_glyph_position_t *hb_buffer_get_glyph_positions(hb_buffer_t *buffer, unsigned int *length);
HB_EXTERN void hb_buffer_reverse(hb_buffer_t *buffer);

#define HB_FEATURE_GLOBAL_START 0U
#define HB_FEATURE_GLOBAL_END   ((unsigned int)-1)

typedef struct hb_feature_t {
    hb_tag_t     tag;
    uint32_t     value;
    unsigned int start;
    unsigned int end;
} hb_feature_t;

HB_EXTERN hb_bool_t hb_feature_from_string(const char *str, int len, hb_feature_t *feature);
HB_EXTERN void hb_feature_to_string(hb_feature_t *feature, char *buf, unsigned int size);

HB_EXTERN void hb_shape(
    hb_font_t *font,
    hb_buffer_t *buffer,
    const hb_feature_t *features,
    unsigned int num_features);

HB_EXTERN hb_bool_t hb_shape_full(
    hb_font_t *font,
    hb_buffer_t *buffer,
    const hb_feature_t *features,
    unsigned int num_features,
    const char * const *shaper_list);

HB_END_DECLS

#endif /* HB_H */
