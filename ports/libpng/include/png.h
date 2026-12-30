#ifndef _MIND_PORTS_PNG_H
#define _MIND_PORTS_PNG_H

/* First-party libpng 1.6 C ABI header for MIND Core ports (`ports/libpng/`, 650-DEV-0009). */

#define PNG_LIBPNG_VER_STRING "1.6.43"
#define PNG_HEADER_VERSION_STRING " libpng version 1.6.43 - MIND Core ports\n"
#define PNG_LIBPNG_VER_SONUM 16
#define PNG_LIBPNG_VER_DLLNUM 16
#define PNG_LIBPNG_VER_MAJOR 1
#define PNG_LIBPNG_VER_MINOR 6
#define PNG_LIBPNG_VER_RELEASE 43
#define PNG_LIBPNG_VER_BUILD 0
#define PNG_LIBPNG_VER 10643

#include "pngconf.h"
#include <zlib.h>

#ifdef __cplusplus
extern "C" {
#endif

typedef struct png_struct_def png_struct;
typedef png_struct *png_structp;
typedef const png_struct *png_const_structp;
typedef png_struct *__restrict png_structrp;
typedef const png_struct *__restrict png_const_structrp;
typedef png_struct **png_structpp;

typedef struct png_info_def png_info;
typedef png_info *png_infop;
typedef const png_info *png_const_infop;
typedef png_info *__restrict png_inforp;
typedef const png_info *__restrict png_const_inforp;
typedef png_info **png_infopp;

typedef struct png_color_struct {
    png_byte red;
    png_byte green;
    png_byte blue;
} png_color;
typedef png_color *png_colorp;
typedef const png_color *png_const_colorp;
typedef png_color **png_colorpp;

typedef struct png_color_16_struct {
    png_byte index;
    png_uint_16 red;
    png_uint_16 green;
    png_uint_16 blue;
    png_uint_16 gray;
} png_color_16;
typedef png_color_16 *png_color_16p;
typedef const png_color_16 *png_const_color_16p;
typedef png_color_16 **png_color_16pp;

typedef void (*png_error_ptr)(png_structp, png_const_charp);
typedef void (*png_rw_ptr)(png_structp, png_bytep, png_size_t);
typedef void (*png_flush_ptr)(png_structp);
typedef void (*png_longjmp_ptr)(jmp_buf, int);

/* Color types and masks. */
#define PNG_COLOR_MASK_PALETTE 1
#define PNG_COLOR_MASK_COLOR   2
#define PNG_COLOR_MASK_ALPHA   4

#define PNG_COLOR_TYPE_GRAY       0
#define PNG_COLOR_TYPE_PALETTE    (PNG_COLOR_MASK_COLOR | PNG_COLOR_MASK_PALETTE)
#define PNG_COLOR_TYPE_RGB        (PNG_COLOR_MASK_COLOR)
#define PNG_COLOR_TYPE_RGB_ALPHA  (PNG_COLOR_MASK_COLOR | PNG_COLOR_MASK_ALPHA)
#define PNG_COLOR_TYPE_GRAY_ALPHA (PNG_COLOR_MASK_ALPHA)
#define PNG_COLOR_TYPE_RGBA       PNG_COLOR_TYPE_RGB_ALPHA
#define PNG_COLOR_TYPE_GA         PNG_COLOR_TYPE_GRAY_ALPHA

/* Compression, filter, and interlace modes. */
#define PNG_COMPRESSION_TYPE_BASE    0
#define PNG_COMPRESSION_TYPE_DEFAULT PNG_COMPRESSION_TYPE_BASE

#define PNG_FILTER_TYPE_BASE        0
#define PNG_INTRAPIXEL_DIFFERENCING 64
#define PNG_FILTER_TYPE_DEFAULT     PNG_FILTER_TYPE_BASE

#define PNG_INTERLACE_NONE  0
#define PNG_INTERLACE_ADAM7 1
#define PNG_INTERLACE_LAST  2

/* Scanline filter values and selection masks. */
#define PNG_FILTER_VALUE_NONE  0
#define PNG_FILTER_VALUE_SUB   1
#define PNG_FILTER_VALUE_UP    2
#define PNG_FILTER_VALUE_AVG   3
#define PNG_FILTER_VALUE_PAETH 4
#define PNG_FILTER_VALUE_LAST  5

#define PNG_NO_FILTERS   0x00
#define PNG_FILTER_NONE  0x08
#define PNG_FILTER_SUB   0x10
#define PNG_FILTER_UP    0x20
#define PNG_FILTER_AVG   0x40
#define PNG_FILTER_PAETH 0x80
#define PNG_FAST_FILTERS (PNG_FILTER_NONE | PNG_FILTER_SUB | PNG_FILTER_UP)
#define PNG_ALL_FILTERS  (PNG_FAST_FILTERS | PNG_FILTER_AVG | PNG_FILTER_PAETH)

/* Filler positions. */
#define PNG_FILLER_BEFORE 0
#define PNG_FILLER_AFTER  1

/* Info validity flags (`png_get_valid`). */
#define PNG_INFO_gAMA 0x0001U
#define PNG_INFO_sBIT 0x0002U
#define PNG_INFO_cHRM 0x0004U
#define PNG_INFO_PLTE 0x0008U
#define PNG_INFO_tRNS 0x0010U
#define PNG_INFO_bKGD 0x0020U
#define PNG_INFO_IDAT 0x8000U

/* High-level `png_read_png` / `png_write_png` transform flags. */
#define PNG_TRANSFORM_IDENTITY       0x0000
#define PNG_TRANSFORM_STRIP_16       0x0001
#define PNG_TRANSFORM_STRIP_ALPHA    0x0002
#define PNG_TRANSFORM_PACKING        0x0004
#define PNG_TRANSFORM_PACKSWAP       0x0008
#define PNG_TRANSFORM_EXPAND         0x0010
#define PNG_TRANSFORM_INVERT_MONO    0x0020
#define PNG_TRANSFORM_SHIFT          0x0040
#define PNG_TRANSFORM_BGR            0x0080
#define PNG_TRANSFORM_SWAP_ALPHA     0x0100
#define PNG_TRANSFORM_SWAP_ENDIAN    0x0200
#define PNG_TRANSFORM_INVERT_ALPHA   0x0400
#define PNG_TRANSFORM_STRIP_FILLER   0x0800
#define PNG_TRANSFORM_EXPAND_16      0x1000
#define PNG_TRANSFORM_GRAY_TO_RGB    0x2000
#define PNG_TRANSFORM_SCALE_16       0x4000

png_uint_32 png_access_version_number(void);
png_const_charp png_get_libpng_ver(png_const_structrp png_ptr);
int png_sig_cmp(png_const_bytep sig, png_size_t start, png_size_t num_to_check);
#define png_check_sig(sig, n) (png_sig_cmp((sig), 0, (n)) == 0)

png_structp png_create_read_struct(
    png_const_charp user_png_ver,
    png_voidp error_ptr,
    png_error_ptr error_fn,
    png_error_ptr warn_fn);

png_structp png_create_write_struct(
    png_const_charp user_png_ver,
    png_voidp error_ptr,
    png_error_ptr error_fn,
    png_error_ptr warn_fn);

png_infop png_create_info_struct(png_const_structrp png_ptr);

void png_destroy_read_struct(
    png_structpp png_ptr_ptr,
    png_infopp info_ptr_ptr,
    png_infopp end_info_ptr_ptr);

void png_destroy_write_struct(
    png_structpp png_ptr_ptr,
    png_infopp info_ptr_ptr);

void png_destroy_info_struct(png_const_structrp png_ptr, png_infopp info_ptr_ptr);

jmp_buf *png_set_longjmp_fn(png_structrp png_ptr, png_longjmp_ptr longjmp_fn, size_t jmp_buf_size);
#define png_jmpbuf(png_ptr) (*png_set_longjmp_fn((png_ptr), (png_longjmp_ptr)longjmp, sizeof(jmp_buf)))

void png_error(png_const_structrp png_ptr, png_const_charp error_message) __attribute__((__noreturn__));
void png_warning(png_const_structrp png_ptr, png_const_charp warning_message);
void png_set_error_fn(
    png_structrp png_ptr,
    png_voidp error_ptr,
    png_error_ptr error_fn,
    png_error_ptr warning_fn);
png_voidp png_get_error_ptr(png_const_structrp png_ptr);

void png_init_io(png_structrp png_ptr, png_FILE_p fp);
void png_set_read_fn(png_structrp png_ptr, png_voidp io_ptr, png_rw_ptr read_data_fn);
void png_set_write_fn(
    png_structrp png_ptr,
    png_voidp io_ptr,
    png_rw_ptr write_data_fn,
    png_flush_ptr output_flush_fn);
png_voidp png_get_io_ptr(png_const_structrp png_ptr);

void png_set_sig_bytes(png_structrp png_ptr, int num_bytes);
void png_read_info(png_structrp png_ptr, png_inforp info_ptr);
void png_write_info(png_structrp png_ptr, png_const_inforp info_ptr);
void png_read_update_info(png_structrp png_ptr, png_inforp info_ptr);

png_uint_32 png_get_IHDR(
    png_const_structrp png_ptr,
    png_const_inforp info_ptr,
    png_uint_32 *width,
    png_uint_32 *height,
    int *bit_depth,
    int *color_type,
    int *interlace_method,
    int *compression_method,
    int *filter_method);

void png_set_IHDR(
    png_const_structrp png_ptr,
    png_inforp info_ptr,
    png_uint_32 width,
    png_uint_32 height,
    int bit_depth,
    int color_type,
    int interlace_method,
    int compression_method,
    int filter_method);

png_uint_32 png_get_PLTE(
    png_const_structrp png_ptr,
    png_inforp info_ptr,
    png_colorp *palette,
    int *num_palette);

void png_set_PLTE(
    png_structrp png_ptr,
    png_inforp info_ptr,
    png_const_colorp palette,
    int num_palette);

png_uint_32 png_get_tRNS(
    png_const_structrp png_ptr,
    png_inforp info_ptr,
    png_bytep *trans_alpha,
    int *num_trans,
    png_color_16p *trans_color);

void png_set_tRNS(
    png_structrp png_ptr,
    png_inforp info_ptr,
    png_const_bytep trans_alpha,
    int num_trans,
    png_const_color_16p trans_color);

png_uint_32 png_get_valid(png_const_structrp png_ptr, png_const_inforp info_ptr, png_uint_32 flag);

png_uint_32 png_get_image_width(png_const_structrp png_ptr, png_const_inforp info_ptr);
png_uint_32 png_get_image_height(png_const_structrp png_ptr, png_const_inforp info_ptr);
png_byte png_get_bit_depth(png_const_structrp png_ptr, png_const_inforp info_ptr);
png_byte png_get_color_type(png_const_structrp png_ptr, png_const_inforp info_ptr);
png_byte png_get_filter_type(png_const_structrp png_ptr, png_const_inforp info_ptr);
png_byte png_get_interlace_type(png_const_structrp png_ptr, png_const_inforp info_ptr);
png_byte png_get_compression_type(png_const_structrp png_ptr, png_const_inforp info_ptr);
png_size_t png_get_rowbytes(png_const_structrp png_ptr, png_const_inforp info_ptr);
png_byte png_get_channels(png_const_structrp png_ptr, png_const_inforp info_ptr);

void png_set_expand(png_structrp png_ptr);
void png_set_expand_gray_1_2_4_to_8(png_structrp png_ptr);
void png_set_packing(png_structrp png_ptr);
void png_set_palette_to_rgb(png_structrp png_ptr);
void png_set_tRNS_to_alpha(png_structrp png_ptr);
void png_set_gray_to_rgb(png_structrp png_ptr);
void png_set_strip_16(png_structrp png_ptr);
void png_set_scale_16(png_structrp png_ptr);
void png_set_strip_alpha(png_structrp png_ptr);
void png_set_bgr(png_structrp png_ptr);
void png_set_filler(png_structrp png_ptr, png_uint_32 filler, int flags);
void png_set_add_alpha(png_structrp png_ptr, png_uint_32 filler, int flags);
int png_set_interlace_handling(png_structrp png_ptr);
void png_set_filter(png_structrp png_ptr, int method, int filters);
void png_set_compression_level(png_structrp png_ptr, int level);

void png_read_row(png_structrp png_ptr, png_bytep row, png_bytep display_row);
void png_read_rows(png_structrp png_ptr, png_bytepp row, png_bytepp display_row, png_uint_32 num_rows);
void png_read_image(png_structrp png_ptr, png_bytepp image);
void png_read_end(png_structrp png_ptr, png_inforp info_ptr);

png_bytepp png_get_rows(png_const_structrp png_ptr, png_const_inforp info_ptr);
void png_set_rows(png_const_structrp png_ptr, png_inforp info_ptr, png_bytepp row_pointers);
void png_read_png(png_structrp png_ptr, png_inforp info_ptr, int transforms, png_voidp params);

void png_write_row(png_structrp png_ptr, png_const_bytep row);
void png_write_rows(png_structrp png_ptr, png_bytepp row, png_uint_32 num_rows);
void png_write_image(png_structrp png_ptr, png_bytepp image);
void png_write_flush(png_structrp png_ptr);
void png_write_end(png_structrp png_ptr, png_inforp info_ptr);
void png_write_png(png_structrp png_ptr, png_inforp info_ptr, int transforms, png_voidp params);

png_voidp png_malloc(png_const_structrp png_ptr, png_alloc_size_t size);
png_voidp png_calloc(png_const_structrp png_ptr, png_alloc_size_t size);
void png_free(png_const_structrp png_ptr, png_voidp ptr);

#ifdef __cplusplus
}
#endif

#endif /* _MIND_PORTS_PNG_H */
