#ifndef JCONFIG_H
#define JCONFIG_H

/* First-party IJG libjpeg 8.0 configuration header for MIND Core ports (`ports/libjpeg/`, 650-DEV-0010). */

#define JPEG_LIB_VERSION 80
#define LIBJPEG_TURBO_VERSION_NUMBER 3000000
#define BITS_IN_JSAMPLE 8
#define C_PROGRESSIVE_SUPPORTED 1
#define D_PROGRESSIVE_SUPPORTED 1
#define JDCT_DEFAULT JDCT_ISLOW
#define JDCT_FASTEST JDCT_IFAST

#endif /* JCONFIG_H */
