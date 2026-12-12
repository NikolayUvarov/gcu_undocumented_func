#ifndef Expat_INCLUDED
#define Expat_INCLUDED 1

/* First-party Expat 2.6 C ABI header for MIND Core ports (`ports/expat/`, 650-DEV-0010). */

#include <stdlib.h>
#include "expat_external.h"

#define XML_MAJOR_VERSION 2
#define XML_MINOR_VERSION 6
#define XML_MICRO_VERSION 3

#ifdef __cplusplus
extern "C" {
#endif

struct XML_ParserStruct;
typedef struct XML_ParserStruct *XML_Parser;

typedef unsigned char XML_Bool;
#define XML_TRUE  ((XML_Bool)1)
#define XML_FALSE ((XML_Bool)0)

enum XML_Status {
    XML_STATUS_ERROR = 0,
    XML_STATUS_OK = 1,
    XML_STATUS_SUSPENDED = 2
};

enum XML_Error {
    XML_ERROR_NONE = 0,
    XML_ERROR_NO_MEMORY = 1,
    XML_ERROR_SYNTAX = 2,
    XML_ERROR_NO_ELEMENTS = 3,
    XML_ERROR_INVALID_TOKEN = 4,
    XML_ERROR_UNCLOSED_TOKEN = 5,
    XML_ERROR_PARTIAL_CHAR = 6,
    XML_ERROR_TAG_MISMATCH = 7,
    XML_ERROR_DUPLICATE_ATTRIBUTE = 8,
    XML_ERROR_JUNK_AFTER_DOC_ELEMENT = 9,
    XML_ERROR_PARAM_ENTITY_REF = 10,
    XML_ERROR_UNDEFINED_ENTITY = 11,
    XML_ERROR_RECURSIVE_ENTITY_REF = 12,
    XML_ERROR_ASYNC_ENTITY = 13,
    XML_ERROR_BAD_CHAR_REF = 14,
    XML_ERROR_BINARY_ENTITY_REF = 15,
    XML_ERROR_ATTRIBUTE_EXTERNAL_ENTITY_REF = 16,
    XML_ERROR_MISPLACED_XML_PI = 17,
    XML_ERROR_UNKNOWN_ENCODING = 18,
    XML_ERROR_INCORRECT_ENCODING = 19,
    XML_ERROR_UNCLOSED_CDATA_SECTION = 20,
    XML_ERROR_EXTERNAL_ENTITY_HANDLING = 21,
    XML_ERROR_NOT_STANDALONE = 22,
    XML_ERROR_UNEXPECTED_STATE = 23,
    XML_ERROR_ENTITY_DECLARED_IN_PE = 24,
    XML_ERROR_FEATURE_REQUIRES_XML_DTD = 25,
    XML_ERROR_CANT_CHANGE_FEATURE_ONCE_PARSING = 26,
    XML_ERROR_UNBOUND_PREFIX = 27,
    XML_ERROR_UNDECLARING_PREFIX = 28,
    XML_ERROR_INCOMPLETE_PE = 29,
    XML_ERROR_XML_DECL = 30,
    XML_ERROR_TEXT_DECL = 31,
    XML_ERROR_PUBLICID = 32,
    XML_ERROR_SUSPENDED = 33,
    XML_ERROR_NOT_SUSPENDED = 34,
    XML_ERROR_ABORTED = 35,
    XML_ERROR_FINISHED = 36,
    XML_ERROR_SUSPEND_PE = 37,
    XML_ERROR_RESERVED_PREFIX_XML = 38,
    XML_ERROR_RESERVED_PREFIX_XMLNS = 39,
    XML_ERROR_RESERVED_NAMESPACE_URI = 40,
    XML_ERROR_INVALID_ARGUMENT = 41,
    XML_ERROR_NO_BUFFER = 42,
    XML_ERROR_AMPLIFICATION_LIMIT_BREACH = 43
};

enum XML_Parsing {
    XML_INITIALIZED = 0,
    XML_PARSING = 1,
    XML_FINISHED = 2,
    XML_SUSPENDED = 3
};

typedef struct {
    enum XML_Parsing parsing;
    XML_Bool finalBuffer;
} XML_ParsingStatus;

typedef struct {
    int major;
    int minor;
    int micro;
} XML_Expat_Version;

typedef struct {
    void *(*malloc_fcn)(size_t size);
    void *(*realloc_fcn)(void *ptr, size_t size);
    void (*free_fcn)(void *ptr);
} XML_Memory_Handling_Suite;

typedef void (XMLCALL *XML_StartElementHandler)(void *userData, const XML_Char *name, const XML_Char **atts);
typedef void (XMLCALL *XML_EndElementHandler)(void *userData, const XML_Char *name);
typedef void (XMLCALL *XML_CharacterDataHandler)(void *userData, const XML_Char *s, int len);
typedef void (XMLCALL *XML_ProcessingInstructionHandler)(
    void *userData,
    const XML_Char *target,
    const XML_Char *data);
typedef void (XMLCALL *XML_CommentHandler)(void *userData, const XML_Char *data);
typedef void (XMLCALL *XML_StartCdataSectionHandler)(void *userData);
typedef void (XMLCALL *XML_EndCdataSectionHandler)(void *userData);
typedef void (XMLCALL *XML_DefaultHandler)(void *userData, const XML_Char *s, int len);
typedef void (XMLCALL *XML_StartNamespaceDeclHandler)(
    void *userData,
    const XML_Char *prefix,
    const XML_Char *uri);
typedef void (XMLCALL *XML_EndNamespaceDeclHandler)(void *userData, const XML_Char *prefix);
typedef void (XMLCALL *XML_XmlDeclHandler)(
    void *userData,
    const XML_Char *version,
    const XML_Char *encoding,
    int standalone);

XMLPARSEAPI(XML_Parser) XML_ParserCreate(const XML_Char *encoding);
XMLPARSEAPI(XML_Parser) XML_ParserCreateNS(const XML_Char *encoding, XML_Char namespaceSeparator);
XMLPARSEAPI(XML_Parser) XML_ParserCreate_MM(
    const XML_Char *encoding,
    const XML_Memory_Handling_Suite *memsuite,
    const XML_Char *namespaceSeparator);
XMLPARSEAPI(XML_Bool) XML_ParserReset(XML_Parser parser, const XML_Char *encoding);
XMLPARSEAPI(void) XML_ParserFree(XML_Parser parser);

XMLPARSEAPI(void) XML_SetUserData(XML_Parser parser, void *userData);
XMLPARSEAPI(void *) XML_GetUserData(XML_Parser parser);
#define XML_GetUserData(parser) (*(void **)(parser))

XMLPARSEAPI(void) XML_SetElementHandler(
    XML_Parser parser,
    XML_StartElementHandler start,
    XML_EndElementHandler end);
XMLPARSEAPI(void) XML_SetStartElementHandler(XML_Parser parser, XML_StartElementHandler handler);
XMLPARSEAPI(void) XML_SetEndElementHandler(XML_Parser parser, XML_EndElementHandler handler);
XMLPARSEAPI(void) XML_SetCharacterDataHandler(XML_Parser parser, XML_CharacterDataHandler handler);
XMLPARSEAPI(void) XML_SetProcessingInstructionHandler(
    XML_Parser parser,
    XML_ProcessingInstructionHandler handler);
XMLPARSEAPI(void) XML_SetCommentHandler(XML_Parser parser, XML_CommentHandler handler);
XMLPARSEAPI(void) XML_SetCdataSectionHandler(
    XML_Parser parser,
    XML_StartCdataSectionHandler start,
    XML_EndCdataSectionHandler end);
XMLPARSEAPI(void) XML_SetStartCdataSectionHandler(XML_Parser parser, XML_StartCdataSectionHandler start);
XMLPARSEAPI(void) XML_SetEndCdataSectionHandler(XML_Parser parser, XML_EndCdataSectionHandler end);
XMLPARSEAPI(void) XML_SetDefaultHandler(XML_Parser parser, XML_DefaultHandler handler);
XMLPARSEAPI(void) XML_SetDefaultHandlerExpand(XML_Parser parser, XML_DefaultHandler handler);
XMLPARSEAPI(void) XML_SetNamespaceDeclHandler(
    XML_Parser parser,
    XML_StartNamespaceDeclHandler start,
    XML_EndNamespaceDeclHandler end);
XMLPARSEAPI(void) XML_SetStartNamespaceDeclHandler(XML_Parser parser, XML_StartNamespaceDeclHandler start);
XMLPARSEAPI(void) XML_SetEndNamespaceDeclHandler(XML_Parser parser, XML_EndNamespaceDeclHandler end);
XMLPARSEAPI(void) XML_SetXmlDeclHandler(XML_Parser parser, XML_XmlDeclHandler handler);

XMLPARSEAPI(enum XML_Status) XML_Parse(XML_Parser parser, const char *s, int len, int isFinal);
XMLPARSEAPI(void *) XML_GetBuffer(XML_Parser parser, int len);
XMLPARSEAPI(enum XML_Status) XML_ParseBuffer(XML_Parser parser, int len, int isFinal);
XMLPARSEAPI(enum XML_Status) XML_StopParser(XML_Parser parser, XML_Bool resumable);
XMLPARSEAPI(enum XML_Status) XML_ResumeParser(XML_Parser parser);
XMLPARSEAPI(void) XML_GetParsingStatus(XML_Parser parser, XML_ParsingStatus *status);

XMLPARSEAPI(enum XML_Error) XML_GetErrorCode(XML_Parser parser);
XMLPARSEAPI(const XML_LChar *) XML_ErrorString(enum XML_Error code);
XMLPARSEAPI(XML_Size) XML_GetCurrentLineNumber(XML_Parser parser);
XMLPARSEAPI(XML_Size) XML_GetCurrentColumnNumber(XML_Parser parser);
XMLPARSEAPI(XML_Index) XML_GetCurrentByteIndex(XML_Parser parser);
XMLPARSEAPI(int) XML_GetCurrentByteCount(XML_Parser parser);

XMLPARSEAPI(const XML_LChar *) XML_ExpatVersion(void);
XMLPARSEAPI(XML_Expat_Version) XML_ExpatVersionInfo(void);

XMLPARSEAPI(XML_Bool) XML_SetBillionLaughsAttackProtectionMaximumAmplification(
    XML_Parser parser,
    float maximumAmplificationFactor);
XMLPARSEAPI(XML_Bool) XML_SetBillionLaughsAttackProtectionActivationThreshold(
    XML_Parser parser,
    unsigned long long activationThresholdBytes);

#ifdef __cplusplus
}
#endif

#endif /* Expat_INCLUDED */
