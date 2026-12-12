#ifndef HB_OT_H
#define HB_OT_H

/* First-party HarfBuzz 9.0.0 OpenType layout header (`ports/harfbuzz/`, 650-DEV-0012). */

#include "hb.h"

HB_BEGIN_DECLS

#define HB_OT_TAG_GDEF HB_TAG('G','D','E','F')
#define HB_OT_TAG_GSUB HB_TAG('G','S','U','B')
#define HB_OT_TAG_GPOS HB_TAG('G','P','O','S')

HB_EXTERN void hb_ot_font_set_funcs(hb_font_t *font);
HB_EXTERN hb_bool_t hb_ot_layout_has_glyph_classes(hb_face_t *face);
HB_EXTERN hb_bool_t hb_ot_layout_has_substitution(hb_face_t *face);
HB_EXTERN hb_bool_t hb_ot_layout_has_positioning(hb_face_t *face);

HB_END_DECLS

#endif /* HB_OT_H */
