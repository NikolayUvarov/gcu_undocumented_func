#ifndef Expat_External_INCLUDED
#define Expat_External_INCLUDED 1

/* First-party Expat 2.6 external ABI types for MIND Core ports (`ports/expat/`, 650-DEV-0010). */

#ifndef XMLCALL
#define XMLCALL
#endif

#ifndef XMLIMPORT
#define XMLIMPORT
#endif

#define XMLPARSEAPI(type) XMLIMPORT type XMLCALL

#ifdef __cplusplus
extern "C" {
#endif

typedef char XML_Char;
typedef char XML_LChar;
typedef long XML_Index;
typedef unsigned long XML_Size;

#ifdef __cplusplus
}
#endif

#endif /* Expat_External_INCLUDED */
