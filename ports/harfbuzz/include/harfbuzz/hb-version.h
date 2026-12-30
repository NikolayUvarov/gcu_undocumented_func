#ifndef HB_VERSION_H
#define HB_VERSION_H

/* First-party HarfBuzz 9.0.0 version header for MIND Core ports (`ports/harfbuzz/`, 650-DEV-0012). */

#ifdef __cplusplus
#define HB_BEGIN_DECLS extern "C" {
#define HB_END_DECLS   }
#else
#define HB_BEGIN_DECLS
#define HB_END_DECLS
#endif

#ifndef HB_EXTERN
#define HB_EXTERN extern
#endif

#define HB_VERSION_MAJOR 9
#define HB_VERSION_MINOR 0
#define HB_VERSION_MICRO 0
#define HB_VERSION_STRING "9.0.0"

#define HB_VERSION_ATLEAST(major, minor, micro) \
    ((major) * 10000 + (minor) * 100 + (micro) <= \
     HB_VERSION_MAJOR * 10000 + HB_VERSION_MINOR * 100 + HB_VERSION_MICRO)

HB_BEGIN_DECLS

typedef int hb_bool_t;

HB_EXTERN void hb_version(unsigned int *major, unsigned int *minor, unsigned int *micro);
HB_EXTERN const char *hb_version_string(void);
HB_EXTERN hb_bool_t hb_version_atleast(unsigned int major, unsigned int minor, unsigned int micro);

HB_END_DECLS

#endif /* HB_VERSION_H */
