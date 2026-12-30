/*
 * MIND Core LibUnicode C-export bridge over ports/icu (650-DEV-0012) for Ladybird LibJS (264-LBD-0001).
 * SPDX-License-Identifier: BSD-2-Clause
 */

#include <LibUnicode/DateTimeFormatExports.h>
#include <LibUnicode/IntlExports.h>
#include <LibUnicode/NumberFormatExports.h>
#include <LibUnicode/RelativeTimeFormatExports.h>
#include <LibUnicode/TextMapping.h>

#include <unicode/ubrk.h>
#include <unicode/uchar.h>
#include <unicode/uloc.h>
#include <unicode/unorm2.h>

#include <ctype.h>
#include <math.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

namespace {

struct Utf16Buf {
    u16* data { nullptr };
    size_t len { 0 };
    size_t cap { 0 };

    ~Utf16Buf() { free(data); }

    void reserve(size_t n)
    {
        if (n <= cap)
            return;
        size_t next = cap == 0 ? 32 : cap * 2;
        if (next < n)
            next = n;
        data = static_cast<u16*>(realloc(data, next * sizeof(u16)));
        cap = next;
    }

    void push_u16(u16 ch)
    {
        reserve(len + 1);
        data[len++] = ch;
    }

    void push_cp(u32 cp)
    {
        if (cp <= 0xFFFF) {
            push_u16(static_cast<u16>(cp));
        } else if (cp <= 0x10FFFF) {
            cp -= 0x10000;
            push_u16(static_cast<u16>(0xD800 | (cp >> 10)));
            push_u16(static_cast<u16>(0xDC00 | (cp & 0x3FF)));
        } else {
            push_u16(0xFFFD);
        }
    }

    void append_ascii(char const* s)
    {
        if (!s)
            return;
        for (size_t i = 0; s[i] != '\0'; ++i)
            push_u16(static_cast<u8>(s[i]));
    }

    void append_u16(u16 const* s, size_t n)
    {
        if (!n)
            return;
        reserve(len + n);
        memcpy(data + len, s, n * sizeof(u16));
        len += n;
    }
};

static void write_output_u16(UnicodeTextMappingOutput out, u16 const* src, size_t len)
{
    u16* dst = out.allocate_text(out.context, len);
    if (dst && len > 0)
        memcpy(dst, src, len * sizeof(u16));
}

static void write_output_ascii(UnicodeTextMappingOutput out, char const* s)
{
    size_t n = s ? strlen(s) : 0;
    u16* dst = out.allocate_text(out.context, n);
    if (dst) {
        for (size_t i = 0; i < n; ++i)
            dst[i] = static_cast<u8>(s[i]);
    }
}

static void intl_to_u16(UnicodeIntlText text, Utf16Buf& out)
{
    out.len = 0;
    out.reserve(text.length);
    if (text.utf16) {
        out.append_u16(text.utf16, text.length);
    } else if (text.latin1) {
        for (size_t i = 0; i < text.length; ++i)
            out.push_u16(text.latin1[i]);
    }
}

static size_t intl_to_ascii(UnicodeIntlText text, char* dst, size_t cap)
{
    if (cap == 0)
        return 0;
    size_t n = text.length < (cap - 1) ? text.length : (cap - 1);
    for (size_t i = 0; i < n; ++i) {
        u16 c = text.utf16 ? text.utf16[i] : (text.latin1 ? text.latin1[i] : 0);
        dst[i] = c < 128 ? static_cast<char>(c) : '?';
    }
    dst[n] = '\0';
    return n;
}

static bool ascii_ieq_n(char const* a, size_t alen, char const* b)
{
    size_t blen = strlen(b);
    if (alen != blen)
        return false;
    for (size_t i = 0; i < alen; ++i) {
        char ca = a[i];
        char cb = b[i];
        if (ca >= 'A' && ca <= 'Z')
            ca = static_cast<char>(ca - 'A' + 'a');
        if (cb >= 'A' && cb <= 'Z')
            cb = static_cast<char>(cb - 'A' + 'a');
        if (ca != cb)
            return false;
    }
    return true;
}

// Normalizes Unicode property alias spelling by stripping ASCII spaces, '_', '-' and lowercasing.
static size_t normalize_prop_ident(u8 const* ptr, size_t len, char* out, size_t cap)
{
    size_t j = 0;
    for (size_t i = 0; i < len && j + 1 < cap; ++i) {
        u8 c = ptr[i];
        if (c == ' ' || c == '_' || c == '-')
            continue;
        if (c >= 'A' && c <= 'Z')
            c = static_cast<u8>(c - 'A' + 'a');
        out[j++] = static_cast<char>(c);
    }
    out[j] = '\0';
    return j;
}

static u32 decode_utf16_at(u16 const* s, size_t len, size_t& idx)
{
    u16 w1 = s[idx++];
    if (w1 >= 0xD800 && w1 <= 0xDBFF && idx < len) {
        u16 w2 = s[idx];
        if (w2 >= 0xDC00 && w2 <= 0xDFFF) {
            ++idx;
            return 0x10000u + ((static_cast<u32>(w1 - 0xD800) << 10) | static_cast<u32>(w2 - 0xDC00));
        }
    }
    return w1;
}

static void append_str_cb(void* ctx, UnicodeAppendString cb, char const* ascii)
{
    Utf16Buf buf;
    buf.append_ascii(ascii);
    cb(ctx, buf.data ? buf.data : reinterpret_cast<u16 const*>(u""), buf.len);
}

enum BinaryPropId : u32 {
    BPROP_ALPHA = 1,
    BPROP_LOWER = 2,
    BPROP_UPPER = 3,
    BPROP_WSPACE = 4,
    BPROP_ASCII = 5,
    BPROP_ANY = 6,
    BPROP_ASSIGNED = 7,
    BPROP_AHEX = 8,
    BPROP_HEX = 9,
    BPROP_ID_START = 10,
    BPROP_ID_CONTINUE = 11,
    BPROP_DASH = 12,
    BPROP_EMOJI = 13,
    BPROP_BIDI_C = 14,
    BPROP_BIDI_M = 15,
    BPROP_DI = 16,
    BPROP_MATH = 17,
    BPROP_CASED = 18,
};

static bool match_gc_mask_name(char const* key, u32& out_mask)
{
    struct Entry {
        char const* alias1;
        char const* alias2;
        u32 mask;
    };
    static constexpr u32 M_LC = U_GC_MASK(U_UPPERCASE_LETTER) | U_GC_MASK(U_LOWERCASE_LETTER) | U_GC_MASK(U_TITLECASE_LETTER);
    static constexpr u32 M_L = M_LC | U_GC_MASK(U_MODIFIER_LETTER) | U_GC_MASK(U_OTHER_LETTER);
    static constexpr u32 M_M = U_GC_MASK(U_NON_SPACING_MARK) | U_GC_MASK(U_ENCLOSING_MARK) | U_GC_MASK(U_COMBINING_SPACING_MARK);
    static constexpr u32 M_N = U_GC_MASK(U_DECIMAL_DIGIT_NUMBER) | U_GC_MASK(U_LETTER_NUMBER) | U_GC_MASK(U_OTHER_NUMBER);
    static constexpr u32 M_P = U_GC_MASK(U_DASH_PUNCTUATION) | U_GC_MASK(U_START_PUNCTUATION) | U_GC_MASK(U_END_PUNCTUATION)
        | U_GC_MASK(U_CONNECTOR_PUNCTUATION) | U_GC_MASK(U_OTHER_PUNCTUATION) | U_GC_MASK(U_INITIAL_PUNCTUATION) | U_GC_MASK(U_FINAL_PUNCTUATION);
    static constexpr u32 M_S = U_GC_MASK(U_MATH_SYMBOL) | U_GC_MASK(U_CURRENCY_SYMBOL) | U_GC_MASK(U_MODIFIER_SYMBOL) | U_GC_MASK(U_OTHER_SYMBOL);
    static constexpr u32 M_Z = U_GC_MASK(U_SPACE_SEPARATOR) | U_GC_MASK(U_LINE_SEPARATOR) | U_GC_MASK(U_PARAGRAPH_SEPARATOR);
    static constexpr u32 M_C = U_GC_MASK(U_UNASSIGNED) | U_GC_MASK(U_CONTROL_CHAR) | U_GC_MASK(U_FORMAT_CHAR) | U_GC_MASK(U_PRIVATE_USE_CHAR) | U_GC_MASK(U_SURROGATE);

    static constexpr Entry table[] = {
        { "l", "letter", M_L },
        { "lc", "casedletter", M_LC },
        { "lu", "uppercaseletter", U_GC_MASK(U_UPPERCASE_LETTER) },
        { "ll", "lowercaseletter", U_GC_MASK(U_LOWERCASE_LETTER) },
        { "lt", "titlecaseletter", U_GC_MASK(U_TITLECASE_LETTER) },
        { "lm", "modifierletter", U_GC_MASK(U_MODIFIER_LETTER) },
        { "lo", "otherletter", U_GC_MASK(U_OTHER_LETTER) },
        { "m", "mark", M_M },
        { "mn", "nonspacingmark", U_GC_MASK(U_NON_SPACING_MARK) },
        { "mc", "spacingmark", U_GC_MASK(U_COMBINING_SPACING_MARK) },
        { "me", "enclosingmark", U_GC_MASK(U_ENCLOSING_MARK) },
        { "n", "number", M_N },
        { "nd", "decimalnumber", U_GC_MASK(U_DECIMAL_DIGIT_NUMBER) },
        { "digit", "decimaldigitnumber", U_GC_MASK(U_DECIMAL_DIGIT_NUMBER) },
        { "nl", "letternumber", U_GC_MASK(U_LETTER_NUMBER) },
        { "no", "othernumber", U_GC_MASK(U_OTHER_NUMBER) },
        { "p", "punctuation", M_P },
        { "punct", "punctuation", M_P },
        { "pc", "connectorpunctuation", U_GC_MASK(U_CONNECTOR_PUNCTUATION) },
        { "pd", "dashpunctuation", U_GC_MASK(U_DASH_PUNCTUATION) },
        { "ps", "openpunctuation", U_GC_MASK(U_START_PUNCTUATION) },
        { "pe", "closepunctuation", U_GC_MASK(U_END_PUNCTUATION) },
        { "pi", "initialpunctuation", U_GC_MASK(U_INITIAL_PUNCTUATION) },
        { "pf", "finalpunctuation", U_GC_MASK(U_FINAL_PUNCTUATION) },
        { "po", "otherpunctuation", U_GC_MASK(U_OTHER_PUNCTUATION) },
        { "s", "symbol", M_S },
        { "sm", "mathsymbol", U_GC_MASK(U_MATH_SYMBOL) },
        { "sc", "currencysymbol", U_GC_MASK(U_CURRENCY_SYMBOL) },
        { "sk", "modifiersymbol", U_GC_MASK(U_MODIFIER_SYMBOL) },
        { "so", "othersymbol", U_GC_MASK(U_OTHER_SYMBOL) },
        { "z", "separator", M_Z },
        { "zs", "spaceseparator", U_GC_MASK(U_SPACE_SEPARATOR) },
        { "zl", "lineseparator", U_GC_MASK(U_LINE_SEPARATOR) },
        { "zp", "paragraphseparator", U_GC_MASK(U_PARAGRAPH_SEPARATOR) },
        { "c", "other", M_C },
        { "cc", "control", U_GC_MASK(U_CONTROL_CHAR) },
        { "cntrl", "control", U_GC_MASK(U_CONTROL_CHAR) },
        { "cf", "format", U_GC_MASK(U_FORMAT_CHAR) },
        { "cs", "surrogate", U_GC_MASK(U_SURROGATE) },
        { "co", "privateuse", U_GC_MASK(U_PRIVATE_USE_CHAR) },
        { "cn", "unassigned", U_GC_MASK(U_UNASSIGNED) },
    };
    for (auto const& e : table) {
        if (strcmp(key, e.alias1) == 0 || strcmp(key, e.alias2) == 0) {
            out_mask = e.mask;
            return true;
        }
    }
    return false;
}

static bool match_script_name(char const* key, u32& out_script)
{
    struct SEntry {
        char const* short_name;
        char const* long_name;
        u32 code;
    };
    static constexpr SEntry table[] = {
        { "zyyy", "common", USCRIPT_COMMON },
        { "zinh", "inherited", USCRIPT_INHERITED },
        { "qaai", "inherited", USCRIPT_INHERITED },
        { "latn", "latin", USCRIPT_LATIN },
        { "grek", "greek", USCRIPT_GREEK },
        { "cyrl", "cyrillic", USCRIPT_CYRILLIC },
        { "arab", "arabic", USCRIPT_ARABIC },
        { "hebr", "hebrew", USCRIPT_HEBREW },
        { "hani", "han", USCRIPT_HAN },
        { "hira", "hiragana", USCRIPT_HIRAGANA },
        { "kana", "katakana", USCRIPT_KATAKANA },
        { "hang", "hangul", USCRIPT_HANGUL },
        { "deva", "devanagari", USCRIPT_DEVANAGARI },
        { "armn", "armenian", USCRIPT_ARMENIAN },
        { "beng", "bengali", USCRIPT_BENGALI },
        { "geor", "georgian", USCRIPT_GEORGIAN },
        { "thai", "thai", USCRIPT_THAI },
        { "taml", "tamil", USCRIPT_TAMIL },
        { "telu", "telugu", USCRIPT_TELUGU },
    };
    for (auto const& e : table) {
        if (strcmp(key, e.short_name) == 0 || strcmp(key, e.long_name) == 0) {
            out_script = e.code;
            return true;
        }
    }
    return false;
}

static bool match_binary_prop_name(char const* key, u32& out_id)
{
    struct BEntry {
        char const* a;
        char const* b;
        u32 id;
    };
    static constexpr BEntry table[] = {
        { "alpha", "alphabetic", BPROP_ALPHA },
        { "lower", "lowercase", BPROP_LOWER },
        { "upper", "uppercase", BPROP_UPPER },
        { "wspace", "whitespace", BPROP_WSPACE },
        { "space", "whitespace", BPROP_WSPACE },
        { "ascii", "ascii", BPROP_ASCII },
        { "any", "any", BPROP_ANY },
        { "assigned", "assigned", BPROP_ASSIGNED },
        { "ahex", "asciihexdigit", BPROP_AHEX },
        { "hex", "hexdigit", BPROP_HEX },
        { "ids", "idstart", BPROP_ID_START },
        { "xids", "xidstart", BPROP_ID_START },
        { "idc", "idcontinue", BPROP_ID_CONTINUE },
        { "xidc", "xidcontinue", BPROP_ID_CONTINUE },
        { "dash", "dash", BPROP_DASH },
        { "emoji", "emoji", BPROP_EMOJI },
        { "emojipresentation", "epres", BPROP_EMOJI },
        { "extendedpictographic", "extpict", BPROP_EMOJI },
        { "bidic", "bidicontrol", BPROP_BIDI_C },
        { "bidim", "bidimirrored", BPROP_BIDI_M },
        { "di", "defaultignorablecodepoint", BPROP_DI },
        { "math", "math", BPROP_MATH },
        { "cased", "cased", BPROP_CASED },
    };
    for (auto const& e : table) {
        if (strcmp(key, e.a) == 0 || strcmp(key, e.b) == 0) {
            out_id = e.id;
            return true;
        }
    }
    return false;
}

static bool is_id_start_cp(u32 cp)
{
    if (cp > 0x10FFFF)
        return false;
    if (cp == '$' || cp == '_')
        return false; // Unicode ID_Start excludes '$' and '_' (JS adds them separately)
    if (cp < 128)
        return (cp >= 'A' && cp <= 'Z') || (cp >= 'a' && cp <= 'z');
    int8_t cat = u_charType(static_cast<UChar32>(cp));
    if (cat == U_UPPERCASE_LETTER || cat == U_LOWERCASE_LETTER || cat == U_TITLECASE_LETTER
        || cat == U_MODIFIER_LETTER || cat == U_OTHER_LETTER || cat == U_LETTER_NUMBER)
        return true;
    return u_hasBinaryProperty(static_cast<UChar32>(cp), UCHAR_ALPHABETIC) != 0;
}

static bool is_id_continue_cp(u32 cp)
{
    if (cp > 0x10FFFF)
        return false;
    if (cp < 128)
        return (cp >= 'A' && cp <= 'Z') || (cp >= 'a' && cp <= 'z') || (cp >= '0' && cp <= '9') || cp == '_';
    if (is_id_start_cp(cp) || cp == 0x200C || cp == 0x200D)
        return true;
    int8_t cat = u_charType(static_cast<UChar32>(cp));
    return cat == U_NON_SPACING_MARK || cat == U_COMBINING_SPACING_MARK
        || cat == U_DECIMAL_DIGIT_NUMBER || cat == U_CONNECTOR_PUNCTUATION;
}

static bool eval_binary_prop(u32 cp, u32 id)
{
    if (cp > 0x10FFFF)
        return false;
    UChar32 ucp = static_cast<UChar32>(cp);
    switch (id) {
    case BPROP_ALPHA:
        return u_hasBinaryProperty(ucp, UCHAR_ALPHABETIC) != 0;
    case BPROP_LOWER:
        return u_hasBinaryProperty(ucp, UCHAR_LOWERCASE) != 0;
    case BPROP_UPPER:
        return u_hasBinaryProperty(ucp, UCHAR_UPPERCASE) != 0;
    case BPROP_WSPACE:
        return u_hasBinaryProperty(ucp, UCHAR_WHITE_SPACE) != 0;
    case BPROP_ASCII:
        return cp <= 0x7F;
    case BPROP_ANY:
        return cp <= 0x10FFFF;
    case BPROP_ASSIGNED:
        return u_charType(ucp) != U_UNASSIGNED;
    case BPROP_AHEX:
        return (cp >= '0' && cp <= '9') || (cp >= 'A' && cp <= 'F') || (cp >= 'a' && cp <= 'f');
    case BPROP_HEX:
        return (cp >= '0' && cp <= '9') || (cp >= 'A' && cp <= 'F') || (cp >= 'a' && cp <= 'f')
            || (cp >= 0xFF10 && cp <= 0xFF19) || (cp >= 0xFF21 && cp <= 0xFF26) || (cp >= 0xFF41 && cp <= 0xFF46);
    case BPROP_ID_START:
        return is_id_start_cp(cp);
    case BPROP_ID_CONTINUE:
        return is_id_continue_cp(cp);
    case BPROP_DASH:
        return u_hasBinaryProperty(ucp, UCHAR_DASH) != 0;
    case BPROP_EMOJI:
        return u_hasBinaryProperty(ucp, UCHAR_EMOJI) != 0;
    case BPROP_BIDI_C:
        return u_hasBinaryProperty(ucp, UCHAR_BIDI_CONTROL) != 0;
    case BPROP_BIDI_M:
        return u_hasBinaryProperty(ucp, UCHAR_BIDI_MIRRORED) != 0;
    case BPROP_DI:
        return u_hasBinaryProperty(ucp, UCHAR_DEFAULT_IGNORABLE_CODE_POINT) != 0;
    case BPROP_MATH:
        return u_charType(ucp) == U_MATH_SYMBOL || cp == '+' || cp == '<' || cp == '=' || cp == '>' || cp == '^' || cp == '|' || cp == '~';
    case BPROP_CASED: {
        int8_t cat = u_charType(ucp);
        return cat == U_UPPERCASE_LETTER || cat == U_LOWERCASE_LETTER || cat == U_TITLECASE_LETTER;
    }
    default:
        return false;
    }
}

static char s_current_tz[64] = "UTC";

static bool parse_tz_offset_minutes(char const* tz, size_t len, i64& out_minutes)
{
    if (len == 0 || ascii_ieq_n(tz, len, "UTC") || ascii_ieq_n(tz, len, "GMT")
        || ascii_ieq_n(tz, len, "Etc/UTC") || ascii_ieq_n(tz, len, "Etc/GMT") || ascii_ieq_n(tz, len, "Z")) {
        out_minutes = 0;
        return true;
    }
    // Named common zones for deterministic testing.
    if (ascii_ieq_n(tz, len, "Europe/Moscow")) {
        out_minutes = 180;
        return true;
    }
    if (ascii_ieq_n(tz, len, "Asia/Tokyo")) {
        out_minutes = 540;
        return true;
    }
    if (ascii_ieq_n(tz, len, "Europe/London")) {
        out_minutes = 0;
        return true;
    }
    if (ascii_ieq_n(tz, len, "Europe/Berlin")) {
        out_minutes = 60;
        return true;
    }
    if (ascii_ieq_n(tz, len, "America/New_York")) {
        out_minutes = -300;
        return true;
    }
    if (ascii_ieq_n(tz, len, "America/Los_Angeles")) {
        out_minutes = -480;
        return true;
    }
    // Etc/GMT+N or Etc/GMT-N (POSIX inverted sign!)
    if (len >= 8 && strncasecmp(tz, "Etc/GMT", 7) == 0 && (tz[7] == '+' || tz[7] == '-')) {
        int sign = tz[7] == '+' ? -1 : 1;
        long hrs = strtol(tz + 8, nullptr, 10);
        if (hrs >= 0 && hrs <= 14) {
            out_minutes = sign * hrs * 60;
            return true;
        }
    }
    // +HH:MM / -HH:MM / +HHMM / +HH
    if ((tz[0] == '+' || tz[0] == '-') && len >= 3) {
        int sign = tz[0] == '-' ? -1 : 1;
        if (isdigit(static_cast<u8>(tz[1])) && isdigit(static_cast<u8>(tz[2]))) {
            int hh = (tz[1] - '0') * 10 + (tz[2] - '0');
            int mm = 0;
            if (len == 5 && isdigit(static_cast<u8>(tz[3])) && isdigit(static_cast<u8>(tz[4])))
                mm = (tz[3] - '0') * 10 + (tz[4] - '0');
            else if (len == 6 && tz[3] == ':' && isdigit(static_cast<u8>(tz[4])) && isdigit(static_cast<u8>(tz[5])))
                mm = (tz[4] - '0') * 10 + (tz[5] - '0');
            else if (len != 3)
                return false;
            if (hh <= 23 && mm <= 59) {
                out_minutes = static_cast<i64>(sign) * (hh * 60 + mm);
                return true;
            }
        }
    }
    return false;
}

// Howard Hinnant civil-from-days algorithm (public domain).
static void civil_from_days(i64 z, int& y, int& m, int& d)
{
    z += 719468;
    i64 era = (z >= 0 ? z : z - 146096) / 146097;
    u64 doe = static_cast<u64>(z - era * 146097);
    u64 yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    y = static_cast<int>(static_cast<i64>(yoe) + era * 400);
    u64 doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    u64 mp = (5 * doy + 2) / 153;
    d = static_cast<int>(doy - (153 * mp + 2) / 5 + 1);
    m = static_cast<int>(mp < 10 ? mp + 3 : mp - 9);
    y += (m <= 2) ? 1 : 0;
}

} // namespace

// ============================================================================
// 1. Character properties & IDNA (Libraries/LibUnicode/Rust)
// ============================================================================

extern "C" {

struct MindToAsciiOptions {
    bool check_hyphens;
    bool check_bidi;
    bool check_joiners;
    bool use_std3_ascii_rules;
    bool transitional_processing;
    bool verify_dns_length;
    bool ignore_invalid_punycode;
};

using MindIdnaResultFn = void (*)(void*, u8 const*, size_t);

bool unicode_resolve_property(
    u8 const* name_ptr,
    size_t name_len,
    u8 const* value_ptr,
    size_t value_len,
    u8* out_kind,
    u32* out_id)
{
    char nbuf[96];
    char vbuf[96];
    normalize_prop_ident(name_ptr, name_len, nbuf, sizeof(nbuf));
    if (value_ptr && value_len > 0) {
        normalize_prop_ident(value_ptr, value_len, vbuf, sizeof(vbuf));
        if (strcmp(nbuf, "gc") == 0 || strcmp(nbuf, "generalcategory") == 0) {
            u32 mask = 0;
            if (!match_gc_mask_name(vbuf, mask))
                return false;
            *out_kind = 2; // GeneralCategory
            *out_id = mask;
            return true;
        }
        if (strcmp(nbuf, "sc") == 0 || strcmp(nbuf, "script") == 0) {
            u32 sc = 0;
            if (!match_script_name(vbuf, sc))
                return false;
            *out_kind = 0; // Script
            *out_id = sc;
            return true;
        }
        if (strcmp(nbuf, "scx") == 0 || strcmp(nbuf, "scriptextensions") == 0) {
            u32 sc = 0;
            if (!match_script_name(vbuf, sc))
                return false;
            *out_kind = 1; // ScriptExtension
            *out_id = sc;
            return true;
        }
        return false;
    }

    u32 bprop = 0;
    if (match_binary_prop_name(nbuf, bprop)) {
        *out_kind = 3; // BinaryProperty
        *out_id = bprop;
        return true;
    }
    u32 mask = 0;
    if (match_gc_mask_name(nbuf, mask)) {
        *out_kind = 2; // GeneralCategory
        *out_id = mask;
        return true;
    }
    return false;
}

bool unicode_resolved_property_matches(u32 code_point, u8 kind, u32 id)
{
    if (code_point > 0x10FFFF)
        return false;
    switch (kind) {
    case 0: // Script
    case 1: { // ScriptExtension
        UErrorCode err = U_ZERO_ERROR;
        UScriptCode sc = uscript_getScript(static_cast<UChar32>(code_point), &err);
        return static_cast<u32>(sc) == id;
    }
    case 2: { // GeneralCategory bitmask
        int8_t cat = u_charType(static_cast<UChar32>(code_point));
        if (cat < 0 || cat >= 31)
            return false;
        return (id & U_GC_MASK(cat)) != 0;
    }
    case 3: // BinaryProperty
        return eval_binary_prop(code_point, id);
    default:
        return false;
    }
}

bool unicode_property_matches(
    u32 code_point,
    u8 const* name_ptr,
    size_t name_len,
    u8 const* value_ptr,
    size_t value_len)
{
    u8 kind = 0;
    u32 id = 0;
    if (!unicode_resolve_property(name_ptr, name_len, value_ptr, value_len, &kind, &id))
        return false;
    return unicode_resolved_property_matches(code_point, kind, id);
}

u32 unicode_simple_case_fold(u32 code_point, bool unicode_mode)
{
    if (code_point > 0x10FFFF)
        return code_point;
    if (!unicode_mode) {
        u32 up = static_cast<u32>(u_toupper(static_cast<UChar32>(code_point)));
        if (code_point >= 128 && up < 128)
            return code_point;
        return up;
    }
    return static_cast<u32>(u_foldCase(static_cast<UChar32>(code_point), U_CASE_FOLD_DEFAULT));
}

bool unicode_property_matches_case_insensitive(
    u32 code_point,
    u8 const* name_ptr,
    size_t name_len,
    u8 const* value_ptr,
    size_t value_len)
{
    u8 kind = 0;
    u32 id = 0;
    if (!unicode_resolve_property(name_ptr, name_len, value_ptr, value_len, &kind, &id))
        return false;
    if (unicode_resolved_property_matches(code_point, kind, id))
        return true;
    u32 folded = unicode_simple_case_fold(code_point, true);
    if (unicode_resolved_property_matches(folded, kind, id))
        return true;
    u32 lower = static_cast<u32>(u_tolower(static_cast<UChar32>(code_point)));
    u32 upper = static_cast<u32>(u_toupper(static_cast<UChar32>(code_point)));
    return unicode_resolved_property_matches(lower, kind, id)
        || unicode_resolved_property_matches(upper, kind, id);
}

bool unicode_property_all_case_equivalents_match(
    u32 code_point,
    u8 const* name_ptr,
    size_t name_len,
    u8 const* value_ptr,
    size_t value_len)
{
    u8 kind = 0;
    u32 id = 0;
    if (!unicode_resolve_property(name_ptr, name_len, value_ptr, value_len, &kind, &id))
        return false;
    u32 lower = static_cast<u32>(u_tolower(static_cast<UChar32>(code_point)));
    u32 upper = static_cast<u32>(u_toupper(static_cast<UChar32>(code_point)));
    return unicode_resolved_property_matches(code_point, kind, id)
        && unicode_resolved_property_matches(lower, kind, id)
        && unicode_resolved_property_matches(upper, kind, id);
}

bool unicode_code_point_has_space_separator_general_category(u32 code_point)
{
    return code_point <= 0x10FFFF && u_charType(static_cast<UChar32>(code_point)) == U_SPACE_SEPARATOR;
}

bool unicode_code_point_has_identifier_start_property(u32 code_point)
{
    return is_id_start_cp(code_point);
}

bool unicode_code_point_has_identifier_continue_property(u32 code_point)
{
    return is_id_continue_cp(code_point);
}

bool unicode_is_string_property(u8 const* name_ptr, size_t name_len)
{
    char nbuf[64];
    normalize_prop_ident(name_ptr, name_len, nbuf, sizeof(nbuf));
    return strcmp(nbuf, "basicemoji") == 0
        || strcmp(nbuf, "emojikeycapsequence") == 0
        || strcmp(nbuf, "rgielementaryemoji") == 0
        || strcmp(nbuf, "rgiemoji") == 0
        || strcmp(nbuf, "rgiemojiflagsequence") == 0
        || strcmp(nbuf, "rgiemojimodifiersequence") == 0
        || strcmp(nbuf, "rgiemojitagsequence") == 0
        || strcmp(nbuf, "rgiemojizwjsequence") == 0;
}

bool unicode_is_valid_ecma262_property(
    u8 const* name_ptr,
    size_t name_len,
    u8 const* value_ptr,
    size_t value_len)
{
    if ((!value_ptr || value_len == 0) && unicode_is_string_property(name_ptr, name_len))
        return true;
    u8 kind = 0;
    u32 id = 0;
    return unicode_resolve_property(name_ptr, name_len, value_ptr, value_len, &kind, &id);
}

u32 unicode_get_string_property_data(u8 const*, size_t, u32*, u32)
{
    return 0;
}

bool unicode_code_point_matches_range_ignoring_case(u32 code_point, u32 from, u32 to, bool unicode_mode)
{
    if (code_point >= from && code_point <= to)
        return true;
    u32 cf = unicode_simple_case_fold(code_point, unicode_mode);
    for (u32 c = from; c <= to && c <= 0x10FFFF; ++c) {
        if (unicode_simple_case_fold(c, unicode_mode) == cf)
            return true;
        if (c == to)
            break;
    }
    return false;
}

u32 unicode_get_case_closure(u32 code_point, u32* out_buffer, u32 buffer_capacity)
{
    u32 candidates[4] = {
        code_point,
        static_cast<u32>(u_tolower(static_cast<UChar32>(code_point))),
        static_cast<u32>(u_toupper(static_cast<UChar32>(code_point))),
        static_cast<u32>(u_foldCase(static_cast<UChar32>(code_point), U_CASE_FOLD_DEFAULT)),
    };
    u32 count = 0;
    for (u32 c : candidates) {
        bool seen = false;
        for (u32 i = 0; i < count; ++i) {
            if (out_buffer && i < buffer_capacity && out_buffer[i] == c)
                seen = true;
        }
        if (!seen) {
            if (out_buffer && count < buffer_capacity)
                out_buffer[count] = c;
            ++count;
        }
    }
    return count;
}

// RFC 3492 Punycode label encoder for IDNA to_ascii.
static bool encode_punycode_label(u32 const* cps, size_t len, char* out, size_t cap, size_t& out_len)
{
    bool all_ascii = true;
    for (size_t i = 0; i < len; ++i) {
        if (cps[i] >= 0x80)
            all_ascii = false;
    }
    if (all_ascii) {
        if (out_len + len >= cap)
            return false;
        for (size_t i = 0; i < len; ++i) {
            u32 c = cps[i];
            if (c >= 'A' && c <= 'Z')
                c = c - 'A' + 'a';
            out[out_len++] = static_cast<char>(c);
        }
        return true;
    }

    if (out_len + 5 >= cap)
        return false;
    memcpy(out + out_len, "xn--", 4);
    out_len += 4;

    size_t basic_count = 0;
    for (size_t i = 0; i < len; ++i) {
        if (cps[i] < 0x80) {
            if (out_len + 1 >= cap)
                return false;
            u32 c = cps[i];
            if (c >= 'A' && c <= 'Z')
                c = c - 'A' + 'a';
            out[out_len++] = static_cast<char>(c);
            ++basic_count;
        }
    }
    if (basic_count > 0) {
        if (out_len + 1 >= cap)
            return false;
        out[out_len++] = '-';
    }

    u32 n = 128;
    u32 delta = 0;
    u32 bias = 72;
    size_t h = basic_count;

    auto adapt = [](u32 d, u32 numpoints, bool firsttime) -> u32 {
        d = firsttime ? (d / 700) : (d / 2);
        d += d / numpoints;
        u32 k = 0;
        while (d > ((36 - 1) * 26) / 2) {
            d /= 35;
            k += 36;
        }
        return k + (((36 - 1 + 1) * d) / (d + 38));
    };

    while (h < len) {
        u32 m = 0x110000;
        for (size_t i = 0; i < len; ++i) {
            if (cps[i] >= n && cps[i] < m)
                m = cps[i];
        }
        delta += (m - n) * static_cast<u32>(h + 1);
        n = m;
        for (size_t i = 0; i < len; ++i) {
            if (cps[i] < n)
                ++delta;
            if (cps[i] == n) {
                u32 q = delta;
                for (u32 k = 36;; k += 36) {
                    u32 t = k <= bias ? 1 : (k >= bias + 26 ? 26 : (k - bias));
                    if (q < t)
                        break;
                    u32 digit = t + ((q - t) % (36 - t));
                    if (out_len + 1 >= cap)
                        return false;
                    out[out_len++] = static_cast<char>(digit < 26 ? ('a' + digit) : ('0' + (digit - 26)));
                    q = (q - t) / (36 - t);
                }
                if (out_len + 1 >= cap)
                    return false;
                out[out_len++] = static_cast<char>(q < 26 ? ('a' + q) : ('0' + (q - 26)));
                bias = adapt(delta, static_cast<u32>(h + 1), h == basic_count);
                delta = 0;
                ++h;
            }
        }
        ++delta;
        ++n;
    }
    return true;
}

void unicode_rust_idna_to_ascii(
    u16 const* domain,
    size_t domain_length,
    void const*,
    void* ctx,
    MindIdnaResultFn on_success)
{
    UErrorCode err = U_ZERO_ERROR;
    UNormalizer2 const* nfc = unorm2_getNFCInstance(&err);
    u16 norm_buf[512];
    int32_t norm_len = unorm2_normalize(nfc, reinterpret_cast<UChar const*>(domain), static_cast<int32_t>(domain_length),
        reinterpret_cast<UChar*>(norm_buf), 512, &err);
    if (norm_len < 0 || norm_len > 512)
        return;

    u32 cps[512];
    size_t cp_len = 0;
    size_t idx = 0;
    while (idx < static_cast<size_t>(norm_len) && cp_len < 512) {
        u32 cp = decode_utf16_at(norm_buf, static_cast<size_t>(norm_len), idx);
        if (cp == 0x3002 || cp == 0xFF0E || cp == 0xFF61)
            cp = '.';
        else
            cp = static_cast<u32>(u_tolower(static_cast<UChar32>(cp)));
        cps[cp_len++] = cp;
    }

    char ascii_out[1024];
    size_t out_len = 0;
    size_t start = 0;
    for (size_t i = 0; i <= cp_len; ++i) {
        if (i == cp_len || cps[i] == '.') {
            if (start > 0) {
                if (out_len + 1 >= sizeof(ascii_out))
                    return;
                ascii_out[out_len++] = '.';
            }
            if (!encode_punycode_label(cps + start, i - start, ascii_out, sizeof(ascii_out), out_len))
                return;
            start = i + 1;
        }
    }
    on_success(ctx, reinterpret_cast<u8 const*>(ascii_out), out_len);
}

// ============================================================================
// 2. TextMapping & TimeZone exports
// ============================================================================

void unicode_apply_case_mapping(
    u16 const* text,
    size_t length,
    u8 mapping,
    u16 const*,
    size_t,
    bool,
    UnicodeTextMappingOutput output)
{
    Utf16Buf buf;
    buf.reserve(length + 8);
    size_t i = 0;
    bool prev_cased = false;
    while (i < length) {
        u32 cp = decode_utf16_at(text, length, i);
        if (mapping == 0) { // Lowercase
            if (cp == 0x0130) { // İ -> i + combining dot above
                buf.push_cp('i');
                buf.push_cp(0x0307);
            } else {
                buf.push_cp(static_cast<u32>(u_tolower(static_cast<UChar32>(cp))));
            }
        } else if (mapping == 1) { // Uppercase
            if (cp == 0x00DF) { // ß -> SS
                buf.push_cp('S');
                buf.push_cp('S');
            } else {
                buf.push_cp(static_cast<u32>(u_toupper(static_cast<UChar32>(cp))));
            }
        } else { // Titlecase
            int8_t cat = u_charType(static_cast<UChar32>(cp));
            bool is_cased = cat == U_UPPERCASE_LETTER || cat == U_LOWERCASE_LETTER || cat == U_TITLECASE_LETTER;
            if (!prev_cased && is_cased) {
                if (cp == 0x00DF) {
                    buf.push_cp('S');
                    buf.push_cp('s');
                } else {
                    buf.push_cp(static_cast<u32>(u_totitle(static_cast<UChar32>(cp))));
                }
            } else if (is_cased) {
                buf.push_cp(static_cast<u32>(u_tolower(static_cast<UChar32>(cp))));
            } else {
                buf.push_cp(cp);
            }
            prev_cased = is_cased;
        }
    }
    write_output_u16(output, buf.data, buf.len);
}

void unicode_apply_fullwidth_mapping(u16 const* text, size_t length, UnicodeTextMappingOutput output)
{
    Utf16Buf buf;
    buf.reserve(length);
    for (size_t i = 0; i < length; ++i) {
        u16 c = text[i];
        if (c == 0x20)
            buf.push_u16(0x3000);
        else if (c >= 0x21 && c <= 0x7E)
            buf.push_u16(static_cast<u16>(c + 0xFEE0));
        else
            buf.push_u16(c);
    }
    write_output_u16(output, buf.data, buf.len);
}

void unicode_normalize(u16 const* text, size_t length, u8 form, UnicodeTextMappingOutput output)
{
    UErrorCode err = U_ZERO_ERROR;
    UNormalizer2 const* norm = nullptr;
    switch (form) {
    case 0: // NFD
        norm = unorm2_getNFDInstance(&err);
        break;
    case 1: // NFC
        norm = unorm2_getNFCInstance(&err);
        break;
    case 2: // NFKD
        norm = unorm2_getNFKDInstance(&err);
        break;
    case 3: // NFKC
    default:
        norm = unorm2_getNFKCInstance(&err);
        break;
    }
    if (!norm) {
        write_output_u16(output, text, length);
        return;
    }
    int32_t cap = static_cast<int32_t>(length * 4 + 16);
    u16* tmp = static_cast<u16*>(malloc(static_cast<size_t>(cap) * sizeof(u16)));
    err = U_ZERO_ERROR;
    int32_t out_len = unorm2_normalize(norm, reinterpret_cast<UChar const*>(text), static_cast<int32_t>(length),
        reinterpret_cast<UChar*>(tmp), cap, &err);
    if (out_len > cap) {
        cap = out_len + 8;
        tmp = static_cast<u16*>(realloc(tmp, static_cast<size_t>(cap) * sizeof(u16)));
        err = U_ZERO_ERROR;
        out_len = unorm2_normalize(norm, reinterpret_cast<UChar const*>(text), static_cast<int32_t>(length),
            reinterpret_cast<UChar*>(tmp), cap, &err);
    }
    if (out_len < 0) {
        free(tmp);
        write_output_u16(output, text, length);
        return;
    }
    write_output_u16(output, tmp, static_cast<size_t>(out_len));
    free(tmp);
}

bool unicode_text_may_require_bidi_processing(u16 const* text, size_t length)
{
    for (size_t i = 0; i < length; ++i) {
        if (text[i] >= 0x0590)
            return true;
    }
    return false;
}

void unicode_current_time_zone(UnicodeTextMappingOutput output)
{
    char const* env_tz = getenv("TZ");
    if (env_tz && env_tz[0] != '\0') {
        i64 mins = 0;
        if (parse_tz_offset_minutes(env_tz, strlen(env_tz), mins)) {
            write_output_ascii(output, env_tz);
            return;
        }
    }
    write_output_ascii(output, s_current_tz);
}

bool unicode_set_current_time_zone(u16 const* time_zone, size_t length)
{
    if (length == 0 || length >= sizeof(s_current_tz))
        return false;
    char buf[64];
    for (size_t i = 0; i < length; ++i) {
        if (time_zone[i] >= 128)
            return false;
        buf[i] = static_cast<char>(time_zone[i]);
    }
    buf[length] = '\0';
    i64 mins = 0;
    if (!parse_tz_offset_minutes(buf, length, mins))
        return false;
    memcpy(s_current_tz, buf, length + 1);
    return true;
}

void unicode_available_time_zones(void* context, void (*append)(void*, u16 const*, size_t))
{
    static constexpr char const* zones[] = {
        "Africa/Cairo",
        "America/Los_Angeles",
        "America/New_York",
        "Asia/Tokyo",
        "Etc/GMT",
        "Etc/UTC",
        "Europe/Berlin",
        "Europe/London",
        "Europe/Moscow",
        "UTC",
    };
    for (char const* z : zones)
        append_str_cb(context, append, z);
}

bool unicode_resolve_primary_time_zone(u16 const* time_zone, size_t length, UnicodeTextMappingOutput output)
{
    if (length == 0 || length >= 64)
        return false;
    char buf[64];
    for (size_t i = 0; i < length; ++i) {
        if (time_zone[i] >= 128)
            return false;
        buf[i] = static_cast<char>(time_zone[i]);
    }
    buf[length] = '\0';
    if (ascii_ieq_n(buf, length, "UTC") || ascii_ieq_n(buf, length, "Etc/UTC")
        || ascii_ieq_n(buf, length, "GMT") || ascii_ieq_n(buf, length, "Etc/GMT")) {
        write_output_ascii(output, "UTC");
        return true;
    }
    i64 mins = 0;
    if (!parse_tz_offset_minutes(buf, length, mins))
        return false;
    write_output_ascii(output, buf);
    return true;
}

bool unicode_time_zone_offset(
    u16 const* time_zone,
    size_t length,
    i64,
    u32,
    bool,
    i64* offset_nanoseconds,
    bool* in_dst)
{
    if (length >= 64)
        return false;
    char buf[64];
    for (size_t i = 0; i < length; ++i) {
        if (time_zone[i] >= 128)
            return false;
        buf[i] = static_cast<char>(time_zone[i]);
    }
    buf[length] = '\0';
    i64 mins = 0;
    if (!parse_tz_offset_minutes(buf, length, mins))
        return false;
    if (offset_nanoseconds)
        *offset_nanoseconds = mins * 60ll * 1000000000ll;
    if (in_dst)
        *in_dst = false;
    return true;
}

size_t unicode_disambiguated_time_zone_offsets(
    u16 const* time_zone,
    size_t length,
    i64 seconds,
    u32 nanoseconds,
    i64* offset_nanoseconds,
    bool* in_dst,
    size_t capacity)
{
    if (capacity == 0)
        return 0;
    i64 off = 0;
    bool dst = false;
    if (!unicode_time_zone_offset(time_zone, length, seconds, nanoseconds, true, &off, &dst))
        return 0;
    offset_nanoseconds[0] = off;
    in_dst[0] = dst;
    return 1;
}

bool unicode_time_zone_transition(u16 const*, size_t, i64, u32, u8, bool, u8, i64*)
{
    return false;
}

bool unicode_time_zone_display_name(
    u8 const*,
    size_t,
    u8 const* time_zone,
    size_t time_zone_length,
    bool,
    double,
    UnicodeTextMappingOutput output)
{
    char buf[64];
    size_t n = time_zone_length < 63 ? time_zone_length : 63;
    memcpy(buf, time_zone, n);
    buf[n] = '\0';
    write_output_ascii(output, buf[0] ? buf : "UTC");
    return true;
}

void unicode_default_locale(UnicodeTextMappingOutput output)
{
    write_output_ascii(output, "en-US");
}

size_t unicode_quotation_mark(u16 const*, size_t, bool open, bool alternate, u16 const** result)
{
    static constexpr u16 q_open[] = { 0x201C };
    static constexpr u16 q_close[] = { 0x201D };
    static constexpr u16 q_alt_open[] = { 0x2018 };
    static constexpr u16 q_alt_close[] = { 0x2019 };
    *result = alternate ? (open ? q_alt_open : q_alt_close) : (open ? q_open : q_close);
    return 1;
}

// ============================================================================
// 3. IntlExports (LocaleID, Collator, ListFormat, DisplayNames, Segmenter)
// ============================================================================

static bool is_alpha_subtag(char const* s, size_t n, size_t min_len, size_t max_len)
{
    if (n < min_len || n > max_len)
        return false;
    for (size_t i = 0; i < n; ++i) {
        if (!isalpha(static_cast<u8>(s[i])))
            return false;
    }
    return true;
}

static bool is_alnum_subtag(char const* s, size_t n, size_t min_len, size_t max_len)
{
    if (n < min_len || n > max_len)
        return false;
    for (size_t i = 0; i < n; ++i) {
        if (!isalnum(static_cast<u8>(s[i])))
            return false;
    }
    return true;
}

static bool is_digit3_subtag(char const* s, size_t n)
{
    return n == 3 && isdigit(static_cast<u8>(s[0])) && isdigit(static_cast<u8>(s[1])) && isdigit(static_cast<u8>(s[2]));
}

static void emit_locale_part(void* ctx, UnicodeAppendLocaleIDPart cb, UnicodeLocaleIDPart part, char const* s, size_t n)
{
    if (!cb)
        return;
    u16 buf[64];
    size_t len = n < 64 ? n : 64;
    for (size_t i = 0; i < len; ++i) {
        char c = s[i];
        if (part == UnicodeLocaleIDPart::Region) {
            if (c >= 'a' && c <= 'z')
                c = static_cast<char>(c - 'a' + 'A');
        } else if (part == UnicodeLocaleIDPart::Script) {
            if (i == 0 && c >= 'a' && c <= 'z')
                c = static_cast<char>(c - 'a' + 'A');
            else if (i > 0 && c >= 'A' && c <= 'Z')
                c = static_cast<char>(c - 'A' + 'a');
        } else {
            if (c >= 'A' && c <= 'Z')
                c = static_cast<char>(c - 'A' + 'a');
        }
        buf[i] = static_cast<u8>(c);
    }
    cb(ctx, static_cast<u8>(part), buf, len);
}

bool unicode_parse_unicode_locale_id(UnicodeIntlText locale, void* context, UnicodeAppendLocaleIDPart append_part)
{
    if (locale.length == 0 || locale.length >= 128)
        return false;
    char raw[128];
    for (size_t i = 0; i < locale.length; ++i) {
        u16 c = locale.utf16 ? locale.utf16[i] : (locale.latin1 ? locale.latin1[i] : 0);
        if (c <= 0x20 || c >= 0x7F || c == '_')
            return false;
        raw[i] = static_cast<char>(c);
    }
    raw[locale.length] = '\0';

    // Split by '-'
    struct Span {
        char const* ptr;
        size_t len;
    };
    Span parts[32];
    size_t part_count = 0;
    size_t start = 0;
    for (size_t i = 0; i <= locale.length; ++i) {
        if (i == locale.length || raw[i] == '-') {
            if (i == start || part_count >= 32)
                return false;
            parts[part_count++] = { raw + start, i - start };
            start = i + 1;
        }
    }
    if (part_count == 0)
        return false;

    size_t idx = 0;
    if (ascii_ieq_n(parts[0].ptr, parts[0].len, "root")) {
        emit_locale_part(context, append_part, UnicodeLocaleIDPart::Language, "und", 3);
        idx = 1;
    } else {
        if (!((parts[0].len >= 2 && parts[0].len <= 3) || (parts[0].len >= 5 && parts[0].len <= 8))
            || !is_alpha_subtag(parts[0].ptr, parts[0].len, 2, 8))
            return false;
        emit_locale_part(context, append_part, UnicodeLocaleIDPart::Language, parts[0].ptr, parts[0].len);
        idx = 1;
    }

    if (idx < part_count && is_alpha_subtag(parts[idx].ptr, parts[idx].len, 4, 4)) {
        emit_locale_part(context, append_part, UnicodeLocaleIDPart::Script, parts[idx].ptr, parts[idx].len);
        ++idx;
    }
    if (idx < part_count && (is_alpha_subtag(parts[idx].ptr, parts[idx].len, 2, 2) || is_digit3_subtag(parts[idx].ptr, parts[idx].len))) {
        emit_locale_part(context, append_part, UnicodeLocaleIDPart::Region, parts[idx].ptr, parts[idx].len);
        ++idx;
    }
    while (idx < part_count) {
        auto s = parts[idx];
        bool valid_variant = (s.len >= 5 && s.len <= 8 && is_alnum_subtag(s.ptr, s.len, 5, 8))
            || (s.len == 4 && isdigit(static_cast<u8>(s.ptr[0])) && is_alnum_subtag(s.ptr, s.len, 4, 4));
        if (!valid_variant)
            break;
        emit_locale_part(context, append_part, UnicodeLocaleIDPart::Variant, s.ptr, s.len);
        ++idx;
    }

    while (idx < part_count) {
        auto s = parts[idx];
        if (s.len != 1 || !isalnum(static_cast<u8>(s.ptr[0])))
            return false;
        char singleton = static_cast<char>(tolower(static_cast<u8>(s.ptr[0])));
        ++idx;
        if (idx >= part_count)
            return false;
        if (singleton == 'u') {
            emit_locale_part(context, append_part, UnicodeLocaleIDPart::LocaleExtension, "", 0);
            bool any_u = false;
            while (idx < part_count && is_alnum_subtag(parts[idx].ptr, parts[idx].len, 3, 8)) {
                emit_locale_part(context, append_part, UnicodeLocaleIDPart::LocaleExtensionAttribute, parts[idx].ptr, parts[idx].len);
                ++idx;
                any_u = true;
            }
            while (idx < part_count && parts[idx].len == 2 && isalnum(static_cast<u8>(parts[idx].ptr[0])) && isalpha(static_cast<u8>(parts[idx].ptr[1]))) {
                emit_locale_part(context, append_part, UnicodeLocaleIDPart::LocaleExtensionKeywordKey, parts[idx].ptr, parts[idx].len);
                ++idx;
                any_u = true;
                while (idx < part_count && is_alnum_subtag(parts[idx].ptr, parts[idx].len, 3, 8)) {
                    emit_locale_part(context, append_part, UnicodeLocaleIDPart::LocaleExtensionKeywordValue, parts[idx].ptr, parts[idx].len);
                    ++idx;
                }
            }
            if (!any_u)
                return false;
        } else if (singleton == 'x') {
            if (idx >= part_count)
                return false;
            while (idx < part_count) {
                if (!is_alnum_subtag(parts[idx].ptr, parts[idx].len, 1, 8))
                    return false;
                emit_locale_part(context, append_part, UnicodeLocaleIDPart::PrivateUseExtension, parts[idx].ptr, parts[idx].len);
                ++idx;
            }
        } else {
            emit_locale_part(context, append_part, UnicodeLocaleIDPart::OtherExtensionKey, &singleton, 1);
            bool any_ext = false;
            while (idx < part_count && is_alnum_subtag(parts[idx].ptr, parts[idx].len, 2, 8)) {
                emit_locale_part(context, append_part, UnicodeLocaleIDPart::OtherExtensionValue, parts[idx].ptr, parts[idx].len);
                ++idx;
                any_ext = true;
            }
            if (!any_ext)
                return false;
        }
    }
    return true;
}

bool unicode_is_unicode_language_id(UnicodeIntlText language)
{
    struct CheckCtx {
        bool has_ext { false };
    } ctx;
    auto cb = [](void* c, u8 part, u16 const*, size_t) {
        if (part >= static_cast<u8>(UnicodeLocaleIDPart::LocaleExtension))
            static_cast<CheckCtx*>(c)->has_ext = true;
    };
    return unicode_parse_unicode_locale_id(language, &ctx, cb) && !ctx.has_ext;
}

bool unicode_is_type_identifier(UnicodeIntlText identifier)
{
    char buf[128];
    if (identifier.length == 0 || identifier.length >= sizeof(buf))
        return false;
    intl_to_ascii(identifier, buf, sizeof(buf));
    size_t start = 0;
    for (size_t i = 0; i <= identifier.length; ++i) {
        if (i == identifier.length || buf[i] == '-') {
            if (!is_alnum_subtag(buf + start, i - start, 3, 8))
                return false;
            start = i + 1;
        }
    }
    return true;
}

bool unicode_canonicalize_unicode_locale_id(UnicodeIntlText locale, UnicodeTextMappingOutput output)
{
    struct CanonCtx {
        Utf16Buf buf;
        bool first { true };
        bool in_u_val { false };
    } ctx;

    auto cb = [](void* raw_ctx, u8 part_u8, u16 const* text, size_t len) {
        auto* c = static_cast<CanonCtx*>(raw_ctx);
        auto part = static_cast<UnicodeLocaleIDPart>(part_u8);
        if (part == UnicodeLocaleIDPart::LocaleExtension) {
            c->buf.append_ascii("-u");
            c->first = false;
            c->in_u_val = false;
            return;
        }
        if (!c->first)
            c->buf.push_u16('-');
        c->first = false;
        if (part == UnicodeLocaleIDPart::PrivateUseExtension && (c->buf.len < 2 || c->buf.data[c->buf.len - 2] != 'x')) {
            // Ensure -x- prefix once
        }
        if (part == UnicodeLocaleIDPart::OtherExtensionKey) {
            c->buf.append_u16(text, len);
            return;
        }
        c->buf.append_u16(text, len);
    };

    // Fast canonicalization over validated subtags.
    if (!unicode_parse_unicode_locale_id(locale, nullptr, nullptr))
        return false;
    char in_ascii[128];
    intl_to_ascii(locale, in_ascii, sizeof(in_ascii));
    UErrorCode err = U_ZERO_ERROR;
    char tag_out[128] = {};
    int32_t tag_len = uloc_toLanguageTag(in_ascii, tag_out, sizeof(tag_out), 0, &err);
    if (err <= U_ZERO_ERROR && tag_len > 0 && tag_len < static_cast<int32_t>(sizeof(tag_out))) {
        write_output_ascii(output, tag_out);
        return true;
    }
    if (!unicode_parse_unicode_locale_id(locale, &ctx, cb))
        return false;
    write_output_u16(output, ctx.buf.data, ctx.buf.len);
    return true;
}

void unicode_canonicalize_unicode_extension_values(UnicodeIntlText, UnicodeIntlText value, UnicodeTextMappingOutput output)
{
    Utf16Buf buf;
    intl_to_u16(value, buf);
    for (size_t i = 0; i < buf.len; ++i) {
        if (buf.data[i] >= 'A' && buf.data[i] <= 'Z')
            buf.data[i] = static_cast<u16>(buf.data[i] - 'A' + 'a');
    }
    write_output_u16(output, buf.data, buf.len);
}

bool unicode_is_locale_available(UnicodeIntlText locale)
{
    char buf[32];
    intl_to_ascii(locale, buf, sizeof(buf));
    return strncasecmp(buf, "en", 2) == 0 || strncasecmp(buf, "ru", 2) == 0
        || strncasecmp(buf, "de", 2) == 0 || strncasecmp(buf, "fr", 2) == 0
        || strncasecmp(buf, "ja", 2) == 0 || strncasecmp(buf, "zh", 2) == 0;
}

bool unicode_add_likely_subtags(UnicodeIntlText locale, UnicodeTextMappingOutput output)
{
    char buf[64];
    intl_to_ascii(locale, buf, sizeof(buf));
    if (strcasecmp(buf, "en") == 0) {
        write_output_ascii(output, "en-Latn-US");
        return true;
    }
    if (strcasecmp(buf, "ru") == 0) {
        write_output_ascii(output, "ru-Cyrl-RU");
        return true;
    }
    if (strcasecmp(buf, "de") == 0) {
        write_output_ascii(output, "de-Latn-DE");
        return true;
    }
    if (strcasecmp(buf, "ja") == 0) {
        write_output_ascii(output, "ja-Jpan-JP");
        return true;
    }
    return unicode_canonicalize_unicode_locale_id(locale, output);
}

bool unicode_remove_likely_subtags(UnicodeIntlText locale, UnicodeTextMappingOutput output)
{
    char buf[64];
    intl_to_ascii(locale, buf, sizeof(buf));
    if (strncasecmp(buf, "en-", 3) == 0) {
        write_output_ascii(output, "en");
        return true;
    }
    if (strncasecmp(buf, "ru-", 3) == 0) {
        write_output_ascii(output, "ru");
        return true;
    }
    return unicode_canonicalize_unicode_locale_id(locale, output);
}

bool unicode_is_script_right_to_left(UnicodeIntlText script, bool* right_to_left)
{
    char buf[16];
    intl_to_ascii(script, buf, sizeof(buf));
    if (strlen(buf) != 4)
        return false;
    *right_to_left = strcasecmp(buf, "Arab") == 0 || strcasecmp(buf, "Hebr") == 0
        || strcasecmp(buf, "Syrc") == 0 || strcasecmp(buf, "Thaa") == 0;
    return true;
}

void unicode_available_calendars(void* context, UnicodeAppendString cb)
{
    append_str_cb(context, cb, "gregory");
    append_str_cb(context, cb, "iso8601");
}

void unicode_available_calendars_of_locale(UnicodeIntlText, void* context, UnicodeAppendString cb)
{
    unicode_available_calendars(context, cb);
}

void unicode_available_currencies(void* context, UnicodeAppendString cb)
{
    static constexpr char const* cur[] = { "CHF", "CNY", "EUR", "GBP", "JPY", "RUB", "USD" };
    for (char const* c : cur)
        append_str_cb(context, cb, c);
}

void unicode_available_collations(void* context, UnicodeAppendString cb)
{
    append_str_cb(context, cb, "default");
    append_str_cb(context, cb, "eor");
}

void unicode_available_collations_of_locale(UnicodeIntlText, void* context, UnicodeAppendString cb)
{
    unicode_available_collations(context, cb);
}

void unicode_available_hour_cycles_of_locale(UnicodeIntlText, void* context, UnicodeAppendString cb)
{
    append_str_cb(context, cb, "h23");
    append_str_cb(context, cb, "h12");
}

void unicode_available_number_systems(void* context, UnicodeAppendString cb)
{
    append_str_cb(context, cb, "latn");
}

void unicode_available_number_systems_of_locale(UnicodeIntlText, void* context, UnicodeAppendString cb)
{
    append_str_cb(context, cb, "latn");
}

void unicode_available_time_zones_in_region(UnicodeIntlText, void* context, UnicodeAppendString cb)
{
    append_str_cb(context, cb, "UTC");
}

void unicode_available_keyword_values(UnicodeIntlText, UnicodeIntlText key, void* context, UnicodeAppendString cb)
{
    char k[16];
    intl_to_ascii(key, k, sizeof(k));
    if (strcmp(k, "ca") == 0)
        unicode_available_calendars(context, cb);
    else if (strcmp(k, "co") == 0)
        unicode_available_collations(context, cb);
    else if (strcmp(k, "hc") == 0) {
        append_str_cb(context, cb, "h11");
        append_str_cb(context, cb, "h12");
        append_str_cb(context, cb, "h23");
        append_str_cb(context, cb, "h24");
    } else if (strcmp(k, "nu") == 0)
        unicode_available_number_systems(context, cb);
}

void unicode_week_info_of_locale(
    UnicodeIntlText locale,
    bool* has_first_day_of_week,
    u8* first_day_of_week,
    u8* weekend_days,
    size_t* weekend_day_count)
{
    char buf[32];
    intl_to_ascii(locale, buf, sizeof(buf));
    *has_first_day_of_week = true;
    // Weekday enum: Sunday=0, Monday=1, ..., Saturday=6
    *first_day_of_week = (strstr(buf, "US") || strstr(buf, "us")) ? 0 : 1;
    weekend_days[0] = 6;
    weekend_days[1] = 0;
    *weekend_day_count = 2;
}

struct MindCollator {
    u8 sensitivity;
    bool numeric;
    bool ignore_punctuation;
};

void* unicode_collator_create(
    UnicodeIntlText,
    u8,
    UnicodeIntlText,
    bool has_sensitivity,
    u8 sensitivity,
    u8,
    bool numeric,
    bool has_ignore_punctuation,
    bool ignore_punctuation)
{
    auto* c = static_cast<MindCollator*>(malloc(sizeof(MindCollator)));
    c->sensitivity = has_sensitivity ? sensitivity : 3; // Variant=3
    c->numeric = numeric;
    c->ignore_punctuation = has_ignore_punctuation ? ignore_punctuation : false;
    return c;
}

u8 unicode_collator_compare(void const* raw_collator, UnicodeIntlText lhs, UnicodeIntlText rhs)
{
    auto const* c = static_cast<MindCollator const*>(raw_collator);
    Utf16Buf lb;
    Utf16Buf rb;
    intl_to_u16(lhs, lb);
    intl_to_u16(rhs, rb);
    size_t i = 0;
    size_t j = 0;
    while (true) {
        if (c && c->ignore_punctuation) {
            while (i < lb.len && ispunct(lb.data[i] < 128 ? lb.data[i] : 0))
                ++i;
            while (j < rb.len && ispunct(rb.data[j] < 128 ? rb.data[j] : 0))
                ++j;
        }
        if (i >= lb.len && j >= rb.len)
            return 1; // Equal
        if (i >= lb.len)
            return 0; // Before
        if (j >= rb.len)
            return 2; // After

        if (c && c->numeric && lb.data[i] >= '0' && lb.data[i] <= '9' && rb.data[j] >= '0' && rb.data[j] <= '9') {
            u64 lv = 0;
            u64 rv = 0;
            while (i < lb.len && lb.data[i] >= '0' && lb.data[i] <= '9')
                lv = lv * 10 + (lb.data[i++] - '0');
            while (j < rb.len && rb.data[j] >= '0' && rb.data[j] <= '9')
                rv = rv * 10 + (rb.data[j++] - '0');
            if (lv != rv)
                return lv < rv ? 0 : 2;
            continue;
        }

        u32 lcp = decode_utf16_at(lb.data, lb.len, i);
        u32 rcp = decode_utf16_at(rb.data, rb.len, j);
        if (c && (c->sensitivity == 0 || c->sensitivity == 1)) {
            lcp = static_cast<u32>(u_foldCase(static_cast<UChar32>(lcp), U_CASE_FOLD_DEFAULT));
            rcp = static_cast<u32>(u_foldCase(static_cast<UChar32>(rcp), U_CASE_FOLD_DEFAULT));
        }
        if (lcp != rcp) {
            u32 lf = static_cast<u32>(u_foldCase(static_cast<UChar32>(lcp), U_CASE_FOLD_DEFAULT));
            u32 rf = static_cast<u32>(u_foldCase(static_cast<UChar32>(rcp), U_CASE_FOLD_DEFAULT));
            if (lf != rf)
                return lf < rf ? 0 : 2;
            return lcp < rcp ? 0 : 2;
        }
    }
}

u8 unicode_collator_sensitivity(void const* raw_collator)
{
    return raw_collator ? static_cast<MindCollator const*>(raw_collator)->sensitivity : 3;
}

bool unicode_collator_ignore_punctuation(void const* raw_collator)
{
    return raw_collator ? static_cast<MindCollator const*>(raw_collator)->ignore_punctuation : false;
}

void unicode_collator_destroy(void* collator)
{
    free(collator);
}

struct MindListFormat {
    u8 type;
    u8 style;
};

void* unicode_list_format_create(UnicodeIntlText, u8 type, u8 style)
{
    auto* lf = static_cast<MindListFormat*>(malloc(sizeof(MindListFormat)));
    lf->type = type;
    lf->style = style;
    return lf;
}

void unicode_list_format_format_to_parts(
    void const* raw_lf,
    UnicodeIntlText const* list,
    size_t list_size,
    void* context,
    UnicodeAppendListFormatPart append_part)
{
    auto const* lf = static_cast<MindListFormat const*>(raw_lf);
    static constexpr u16 k_elem[] = { 'e', 'l', 'e', 'm', 'e', 'n', 't' };
    static constexpr u16 k_lit[] = { 'l', 'i', 't', 'e', 'r', 'a', 'l' };

    char const* pair_sep = ", ";
    char const* end_sep = ", ";
    if (lf) {
        if (lf->type == 0) { // Conjunction
            pair_sep = lf->style == 2 ? ", " : " and ";
            end_sep = lf->style == 2 ? ", " : ", and ";
        } else if (lf->type == 1) { // Disjunction
            pair_sep = " or ";
            end_sep = ", or ";
        } else { // Unit
            pair_sep = lf->style == 2 ? " " : ", ";
            end_sep = lf->style == 2 ? " " : ", ";
        }
    }

    for (size_t i = 0; i < list_size; ++i) {
        if (i > 0) {
            char const* sep = (list_size == 2) ? pair_sep : ((i + 1 == list_size) ? end_sep : ", ");
            Utf16Buf sb;
            sb.append_ascii(sep);
            append_part(context, k_lit, 7, sb.data, sb.len);
        }
        Utf16Buf eb;
        intl_to_u16(list[i], eb);
        append_part(context, k_elem, 7, eb.data ? eb.data : reinterpret_cast<u16 const*>(u""), eb.len);
    }
}

void unicode_list_format_format(
    void const* list_format,
    UnicodeIntlText const* list,
    size_t list_size,
    UnicodeTextMappingOutput output)
{
    Utf16Buf acc;
    auto cb = [](void* ctx, u16 const*, size_t, u16 const* val, size_t vlen) {
        static_cast<Utf16Buf*>(ctx)->append_u16(val, vlen);
    };
    unicode_list_format_format_to_parts(list_format, list, list_size, &acc, cb);
    write_output_u16(output, acc.data, acc.len);
}

void unicode_list_format_destroy(void* list_format)
{
    free(list_format);
}

bool unicode_language_display_name(UnicodeIntlText, UnicodeIntlText language, u8, UnicodeTextMappingOutput output)
{
    char buf[32];
    intl_to_ascii(language, buf, sizeof(buf));
    if (strncasecmp(buf, "en", 2) == 0)
        write_output_ascii(output, "English");
    else if (strncasecmp(buf, "ru", 2) == 0)
        write_output_ascii(output, "Russian");
    else if (strncasecmp(buf, "de", 2) == 0)
        write_output_ascii(output, "German");
    else
        write_output_ascii(output, buf);
    return true;
}

bool unicode_region_display_name(UnicodeIntlText, UnicodeIntlText region, UnicodeTextMappingOutput output)
{
    char buf[16];
    intl_to_ascii(region, buf, sizeof(buf));
    if (strcasecmp(buf, "US") == 0)
        write_output_ascii(output, "United States");
    else if (strcasecmp(buf, "GB") == 0)
        write_output_ascii(output, "United Kingdom");
    else
        write_output_ascii(output, buf);
    return true;
}

bool unicode_script_display_name(UnicodeIntlText, UnicodeIntlText script, UnicodeTextMappingOutput output)
{
    char buf[16];
    intl_to_ascii(script, buf, sizeof(buf));
    if (strcasecmp(buf, "Latn") == 0)
        write_output_ascii(output, "Latin");
    else if (strcasecmp(buf, "Cyrl") == 0)
        write_output_ascii(output, "Cyrillic");
    else
        write_output_ascii(output, buf);
    return true;
}

bool unicode_currency_display_name(UnicodeIntlText, UnicodeIntlText currency, u8, UnicodeTextMappingOutput output)
{
    char buf[16];
    intl_to_ascii(currency, buf, sizeof(buf));
    if (strcasecmp(buf, "USD") == 0)
        write_output_ascii(output, "US Dollar");
    else if (strcasecmp(buf, "EUR") == 0)
        write_output_ascii(output, "Euro");
    else
        write_output_ascii(output, buf);
    return true;
}

bool unicode_calendar_display_name(UnicodeIntlText, UnicodeIntlText calendar, UnicodeTextMappingOutput output)
{
    char buf[32];
    intl_to_ascii(calendar, buf, sizeof(buf));
    if (strcasecmp(buf, "gregory") == 0)
        write_output_ascii(output, "Gregorian Calendar");
    else
        write_output_ascii(output, buf);
    return true;
}

bool unicode_date_time_field_display_name(UnicodeIntlText, UnicodeIntlText field, u8, UnicodeTextMappingOutput output)
{
    char buf[32];
    intl_to_ascii(field, buf, sizeof(buf));
    write_output_ascii(output, buf);
    return buf[0] != '\0';
}

struct MindSegmenter {
    u8 granularity;
    UBreakIterator* bi { nullptr };
    u16* text { nullptr };
    size_t len { 0 };

    static UBreakIteratorType map_granularity(u8 g)
    {
        // SegmenterGranularity: Grapheme=0, Line=1, Sentence=2, Word=3
        switch (g) {
        case 0:
            return UBRK_CHARACTER;
        case 1:
            return UBRK_LINE;
        case 2:
            return UBRK_SENTENCE;
        case 3:
        default:
            return UBRK_WORD;
        }
    }
};

void* unicode_segmenter_create(UnicodeIntlText, u8 granularity)
{
    auto* seg = static_cast<MindSegmenter*>(calloc(1, sizeof(MindSegmenter)));
    seg->granularity = granularity;
    UErrorCode err = U_ZERO_ERROR;
    seg->bi = ubrk_open(MindSegmenter::map_granularity(granularity), "en", reinterpret_cast<UChar const*>(u""), 0, &err);
    return seg;
}

void* unicode_segmenter_clone(void const* raw_seg)
{
    auto const* src = static_cast<MindSegmenter const*>(raw_seg);
    auto* dst = static_cast<MindSegmenter*>(calloc(1, sizeof(MindSegmenter)));
    dst->granularity = src->granularity;
    if (src->len > 0 && src->text) {
        dst->text = static_cast<u16*>(malloc(src->len * sizeof(u16)));
        memcpy(dst->text, src->text, src->len * sizeof(u16));
        dst->len = src->len;
    }
    UErrorCode err = U_ZERO_ERROR;
    dst->bi = ubrk_open(MindSegmenter::map_granularity(dst->granularity), "en",
        reinterpret_cast<UChar const*>(dst->text ? dst->text : reinterpret_cast<u16 const*>(u"")),
        static_cast<int32_t>(dst->len), &err);
    return dst;
}

void unicode_segmenter_set_segmented_text(void* raw_seg, UnicodeIntlText text)
{
    auto* seg = static_cast<MindSegmenter*>(raw_seg);
    free(seg->text);
    seg->text = nullptr;
    seg->len = text.length;
    if (seg->len > 0) {
        seg->text = static_cast<u16*>(malloc(seg->len * sizeof(u16)));
        if (text.utf16) {
            memcpy(seg->text, text.utf16, seg->len * sizeof(u16));
        } else if (text.latin1) {
            for (size_t i = 0; i < seg->len; ++i)
                seg->text[i] = text.latin1[i];
        }
    }
    UErrorCode err = U_ZERO_ERROR;
    if (seg->bi) {
        ubrk_setText(seg->bi,
            reinterpret_cast<UChar const*>(seg->text ? seg->text : reinterpret_cast<u16 const*>(u"")),
            static_cast<int32_t>(seg->len), &err);
    }
}

size_t unicode_segmenter_current_boundary(void* raw_seg)
{
    auto* seg = static_cast<MindSegmenter*>(raw_seg);
    int32_t cur = seg && seg->bi ? ubrk_current(seg->bi) : 0;
    return cur < 0 ? seg->len : static_cast<size_t>(cur);
}

bool unicode_segmenter_previous_boundary(void* raw_seg, size_t index, bool inclusive, size_t* boundary)
{
    auto* seg = static_cast<MindSegmenter*>(raw_seg);
    if (!seg || !seg->bi)
        return false;
    size_t probe = inclusive ? (index + 1) : index;
    if (probe == 0)
        return false;
    if (probe > seg->len)
        probe = seg->len + 1;
    int32_t b = ubrk_preceding(seg->bi, static_cast<int32_t>(probe));
    if (b == UBRK_DONE || b < 0)
        return false;
    *boundary = static_cast<size_t>(b);
    return true;
}

bool unicode_segmenter_next_boundary(void* raw_seg, size_t index, bool inclusive, size_t* boundary)
{
    auto* seg = static_cast<MindSegmenter*>(raw_seg);
    if (!seg || !seg->bi)
        return false;
    if (inclusive && index <= seg->len && ubrk_isBoundary(seg->bi, static_cast<int32_t>(index))) {
        *boundary = index;
        return true;
    }
    if (index >= seg->len)
        return false;
    int32_t b = ubrk_following(seg->bi, static_cast<int32_t>(index));
    if (b == UBRK_DONE || b < 0)
        return false;
    *boundary = static_cast<size_t>(b);
    return true;
}

bool unicode_segmenter_is_current_boundary_word_like(void const* raw_seg)
{
    auto const* seg = static_cast<MindSegmenter const*>(raw_seg);
    if (!seg || !seg->bi || seg->granularity != 3)
        return false;
    return ubrk_getRuleStatus(seg->bi) >= UBRK_WORD_NUMBER;
}

void unicode_segmenter_destroy(void* raw_seg)
{
    auto* seg = static_cast<MindSegmenter*>(raw_seg);
    if (!seg)
        return;
    if (seg->bi)
        ubrk_close(seg->bi);
    free(seg->text);
    free(seg);
}

// ============================================================================
// 4. NumberFormat, CurrencyCode, PluralRules & DigitalFormat
// ============================================================================

struct MindNumberFormat {
    u8 style { 0 };
    u8 sign_display { 0 };
    u8 grouping { 1 };
    char currency[8] { "USD" };
    u8 currency_display { 1 };
    char unit[32] { "" };
    i32 min_int { 1 };
    i32 min_frac { 0 };
    i32 max_frac { 3 };
    u8 plural_form { 0 };
};

static double nf_value_to_double(UnicodeNumberFormatValue val)
{
    if (!val.is_string)
        return val.number;
    char buf[128];
    intl_to_ascii(val.string, buf, sizeof(buf));
    return strtod(buf, nullptr);
}

bool unicode_get_currency_code(UnicodeIntlText currency, bool* has_minor_unit, i32* minor_unit)
{
    char code[16];
    intl_to_ascii(currency, code, sizeof(code));
    if (strlen(code) != 3)
        return false;
    for (int i = 0; i < 3; ++i) {
        if (!isalpha(static_cast<u8>(code[i])))
            return false;
        code[i] = static_cast<char>(toupper(static_cast<u8>(code[i])));
    }
    struct Cur {
        char const* c;
        i32 digits;
    };
    static constexpr Cur special[] = {
        { "BHD", 3 }, { "IQD", 3 }, { "JOD", 3 }, { "KWD", 3 }, { "OMR", 3 }, { "TND", 3 },
        { "BIF", 0 }, { "CLP", 0 }, { "DJF", 0 }, { "GNF", 0 }, { "ISK", 0 }, { "JPY", 0 },
        { "KMF", 0 }, { "KRW", 0 }, { "PYG", 0 }, { "RWF", 0 }, { "UGX", 0 }, { "VND", 0 },
        { "VUV", 0 }, { "XAF", 0 }, { "XOF", 0 }, { "XPF", 0 },
    };
    *has_minor_unit = true;
    *minor_unit = 2;
    for (auto const& s : special) {
        if (strcmp(code, s.c) == 0) {
            *minor_unit = s.digits;
            return true;
        }
    }
    return true;
}

void* unicode_number_format_create(
    UnicodeIntlText,
    UnicodeNumberFormatDisplayOptions const* disp,
    UnicodeNumberFormatRoundingOptions const* rnd)
{
    auto* nf = static_cast<MindNumberFormat*>(calloc(1, sizeof(MindNumberFormat)));
    nf->grouping = 1;
    nf->min_int = 1;
    nf->min_frac = 0;
    nf->max_frac = 3;
    memcpy(nf->currency, "USD", 4);
    if (disp) {
        nf->style = disp->style;
        nf->sign_display = disp->sign_display;
        nf->grouping = disp->grouping;
        if (disp->has_currency) {
            intl_to_ascii(disp->currency, nf->currency, sizeof(nf->currency));
            for (size_t i = 0; nf->currency[i]; ++i)
                nf->currency[i] = static_cast<char>(toupper(static_cast<u8>(nf->currency[i])));
        }
        if (disp->has_currency_display)
            nf->currency_display = disp->currency_display;
        if (disp->has_unit)
            intl_to_ascii(disp->unit, nf->unit, sizeof(nf->unit));
    }
    if (rnd) {
        if (rnd->min_integer_digits > 0)
            nf->min_int = rnd->min_integer_digits;
        if (rnd->has_min_fraction_digits)
            nf->min_frac = rnd->min_fraction_digits;
        if (rnd->has_max_fraction_digits)
            nf->max_frac = rnd->max_fraction_digits;
        if (nf->max_frac < nf->min_frac)
            nf->max_frac = nf->min_frac;
    }
    return nf;
}

static void emit_nf_part(
    void* ctx,
    UnicodeAppendNumberFormatPart cb,
    char const* type_ascii,
    char const* val_ascii,
    u16 const* src,
    size_t src_len)
{
    Utf16Buf tb;
    Utf16Buf vb;
    tb.append_ascii(type_ascii);
    vb.append_ascii(val_ascii);
    cb(ctx, tb.data, tb.len, vb.data, vb.len, src, src_len);
}

void unicode_number_format_format_to_parts(
    void const* raw_nf,
    UnicodeNumberFormatValue value,
    void* context,
    UnicodeAppendNumberFormatPart append_part)
{
    auto const* nf = static_cast<MindNumberFormat const*>(raw_nf);
    double x = nf_value_to_double(value);
    static constexpr u16 empty_src[] = { 0 };
    if (isnan(x)) {
        emit_nf_part(context, append_part, "nan", "NaN", empty_src, 0);
        return;
    }
    bool neg = signbit(x) != 0 && x != 0.0;
    if (neg)
        x = -x;
    if (nf && nf->style == 1) // Percent
        x *= 100.0;

    if (neg || (nf && nf->sign_display == 2 && x >= 0.0) || (nf && nf->sign_display == 3 && x > 0.0)) {
        emit_nf_part(context, append_part, neg ? "minusSign" : "plusSign", neg ? "-" : "+", empty_src, 0);
    }
    if (isinf(x)) {
        emit_nf_part(context, append_part, "infinity", "∞", empty_src, 0);
        return;
    }

    if (nf && nf->style == 2) { // Currency
        if (nf->currency_display == 1 || nf->currency_display == 2) {
            if (strcmp(nf->currency, "USD") == 0)
                emit_nf_part(context, append_part, "currency", "$", empty_src, 0);
            else if (strcmp(nf->currency, "EUR") == 0)
                emit_nf_part(context, append_part, "currency", "€", empty_src, 0);
            else if (strcmp(nf->currency, "GBP") == 0)
                emit_nf_part(context, append_part, "currency", "£", empty_src, 0);
            else {
                emit_nf_part(context, append_part, "currency", nf->currency, empty_src, 0);
                emit_nf_part(context, append_part, "literal", " ", empty_src, 0);
            }
        } else {
            emit_nf_part(context, append_part, "currency", nf->currency, empty_src, 0);
            emit_nf_part(context, append_part, "literal", " ", empty_src, 0);
        }
    }

    int max_f = nf ? nf->max_frac : 3;
    int min_f = nf ? nf->min_frac : 0;
    if (max_f < 0)
        max_f = 0;
    if (max_f > 20)
        max_f = 20;
    if (min_f < 0)
        min_f = 0;
    if (min_f > max_f)
        min_f = max_f;

    char num_buf[128];
    snprintf(num_buf, sizeof(num_buf), "%.*f", max_f, x);
    char* dot = strchr(num_buf, '.');
    size_t int_len = dot ? static_cast<size_t>(dot - num_buf) : strlen(num_buf);

    // Trim trailing fractional zeros down to min_f.
    size_t frac_len = dot ? strlen(dot + 1) : 0;
    while (frac_len > static_cast<size_t>(min_f) && dot[frac_len] == '0')
        --frac_len;

    // Pad min_integer_digits.
    char int_digits[128];
    if (int_len >= sizeof(int_digits))
        int_len = sizeof(int_digits) - 1;
    size_t pad = (nf && static_cast<size_t>(nf->min_int) > int_len) ? (static_cast<size_t>(nf->min_int) - int_len) : 0;
    if (pad + int_len >= sizeof(int_digits))
        pad = 0;
    memset(int_digits, '0', pad);
    memcpy(int_digits + pad, num_buf, int_len);
    size_t total_int = pad + int_len;
    int_digits[total_int] = '\0';

    bool use_group = !nf || (nf->grouping != 3 && total_int >= (nf->grouping == 2 ? 5u : 4u));
    if (!use_group) {
        emit_nf_part(context, append_part, "integer", int_digits, empty_src, 0);
    } else {
        size_t pos = 0;
        while (pos < total_int) {
            size_t rem = total_int - pos;
            size_t chunk = rem % 3;
            if (chunk == 0)
                chunk = 3;
            char seg[8];
            memcpy(seg, int_digits + pos, chunk);
            seg[chunk] = '\0';
            emit_nf_part(context, append_part, "integer", seg, empty_src, 0);
            pos += chunk;
            if (pos < total_int)
                emit_nf_part(context, append_part, "group", ",", empty_src, 0);
        }
    }

    if (frac_len > 0 && dot) {
        emit_nf_part(context, append_part, "decimal", ".", empty_src, 0);
        char fbuf[32];
        memcpy(fbuf, dot + 1, frac_len);
        fbuf[frac_len] = '\0';
        emit_nf_part(context, append_part, "fraction", fbuf, empty_src, 0);
    }

    if (nf && nf->style == 1)
        emit_nf_part(context, append_part, "percentSign", "%", empty_src, 0);
    else if (nf && nf->style == 3 && nf->unit[0]) {
        emit_nf_part(context, append_part, "literal", " ", empty_src, 0);
        emit_nf_part(context, append_part, "unit", nf->unit, empty_src, 0);
    }
}

void unicode_number_format_format(
    void const* number_format,
    UnicodeNumberFormatValue value,
    UnicodeTextMappingOutput output)
{
    Utf16Buf acc;
    auto cb = [](void* ctx, u16 const*, size_t, u16 const* val, size_t vlen, u16 const*, size_t) {
        static_cast<Utf16Buf*>(ctx)->append_u16(val, vlen);
    };
    unicode_number_format_format_to_parts(number_format, value, &acc, cb);
    write_output_u16(output, acc.data, acc.len);
}

void unicode_number_format_format_range_to_parts(
    void const* number_format,
    UnicodeNumberFormatValue start,
    UnicodeNumberFormatValue end,
    void* context,
    UnicodeAppendNumberFormatPart append_part)
{
    struct RangePartCtx {
        void* outer_ctx;
        UnicodeAppendNumberFormatPart outer_cb;
        u16 const* src;
        size_t src_len;
    };
    static constexpr u16 s_start[] = { 's', 't', 'a', 'r', 't', 'R', 'a', 'n', 'g', 'e' };
    static constexpr u16 s_shared[] = { 's', 'h', 'a', 'r', 'e', 'd' };
    static constexpr u16 s_end[] = { 'e', 'n', 'd', 'R', 'a', 'n', 'g', 'e' };

    auto forward = [](void* raw, u16 const* t, size_t tl, u16 const* v, size_t vl, u16 const*, size_t) {
        auto* r = static_cast<RangePartCtx*>(raw);
        r->outer_cb(r->outer_ctx, t, tl, v, vl, r->src, r->src_len);
    };

    RangePartCtx c1 { context, append_part, s_start, 10 };
    unicode_number_format_format_to_parts(number_format, start, &c1, forward);
    emit_nf_part(context, append_part, "literal", " – ", s_shared, 6);
    RangePartCtx c2 { context, append_part, s_end, 8 };
    unicode_number_format_format_to_parts(number_format, end, &c2, forward);
}

void unicode_number_format_format_range(
    void const* number_format,
    UnicodeNumberFormatValue start,
    UnicodeNumberFormatValue end,
    UnicodeTextMappingOutput output)
{
    Utf16Buf acc;
    auto cb = [](void* ctx, u16 const*, size_t, u16 const* val, size_t vlen, u16 const*, size_t) {
        static_cast<Utf16Buf*>(ctx)->append_u16(val, vlen);
    };
    unicode_number_format_format_range_to_parts(number_format, start, end, &acc, cb);
    write_output_u16(output, acc.data, acc.len);
}

void unicode_number_format_create_plural_rules(void* raw_nf, u8 plural_form)
{
    if (raw_nf)
        static_cast<MindNumberFormat*>(raw_nf)->plural_form = plural_form;
}

u8 unicode_number_format_select_plural(void const* raw_nf, UnicodeNumberFormatValue value)
{
    // PluralCategory: Zero=0, One=1, Two=2, Few=3, Many=4, Other=5
    auto const* nf = static_cast<MindNumberFormat const*>(raw_nf);
    double x = fabs(nf_value_to_double(value));
    if (nf && nf->plural_form == 1) { // Ordinal (English rules)
        i64 n = static_cast<i64>(x);
        if (static_cast<double>(n) == x) {
            i64 m10 = n % 10;
            i64 m100 = n % 100;
            if (m10 == 1 && m100 != 11)
                return 1; // One
            if (m10 == 2 && m100 != 12)
                return 2; // Two
            if (m10 == 3 && m100 != 13)
                return 3; // Few
        }
        return 5; // Other
    }
    return (x == 1.0 && (!nf || nf->min_frac == 0)) ? 1 : 5;
}

u8 unicode_number_format_select_plural_range(
    void const* number_format,
    UnicodeNumberFormatValue,
    UnicodeNumberFormatValue end)
{
    return unicode_number_format_select_plural(number_format, end);
}

void unicode_number_format_available_plural_categories(
    void const* raw_nf,
    void* context,
    UnicodeAppendPluralCategory append_category)
{
    auto const* nf = static_cast<MindNumberFormat const*>(raw_nf);
    if (nf && nf->plural_form == 1) {
        append_category(context, 1); // One
        append_category(context, 2); // Two
        append_category(context, 3); // Few
        append_category(context, 5); // Other
    } else {
        append_category(context, 1); // One
        append_category(context, 5); // Other
    }
}

void unicode_number_format_destroy(void* number_format)
{
    free(number_format);
}

void unicode_digital_format(
    UnicodeIntlText,
    UnicodeTextMappingOutput hours_minutes_separator,
    UnicodeTextMappingOutput minutes_seconds_separator,
    bool* uses_two_digit_hours)
{
    write_output_ascii(hours_minutes_separator, ":");
    write_output_ascii(minutes_seconds_separator, ":");
    if (uses_two_digit_hours)
        *uses_two_digit_hours = false;
}

// ============================================================================
// 5. DateTimeFormat & RelativeTimeFormat
// ============================================================================

struct MindDateTimeFormat {
    i64 tz_offset_minutes { 0 };
    UnicodeCalendarPatternFields fields;
};

bool unicode_default_hour_cycle(UnicodeIntlText locale, u8* hour_cycle)
{
    char buf[32];
    intl_to_ascii(locale, buf, sizeof(buf));
    // HourCycle: H11=0, H12=1, H23=2, H24=3
    *hour_cycle = (strstr(buf, "US") || strstr(buf, "us")) ? 1 : 2;
    return true;
}

static UnicodeCalendarPatternFields default_dtf_fields(u8 hour_cycle, u8 hour12, bool with_date, bool with_time)
{
    UnicodeCalendarPatternFields f;
    memset(&f, UNICODE_CALENDAR_PATTERN_FIELD_ABSENT, sizeof(f));
    if (with_date) {
        f.year = 0; // Numeric
        f.month = 1; // TwoDigit
        f.day = 1; // TwoDigit
    }
    if (with_time) {
        f.hour_cycle = hour_cycle != UNICODE_CALENDAR_PATTERN_FIELD_ABSENT ? hour_cycle : (hour12 == 1 ? 1 : 2);
        f.hour12 = (f.hour_cycle == 0 || f.hour_cycle == 1) ? 1 : 0;
        f.hour = 1; // TwoDigit
        f.minute = 1; // TwoDigit
        f.second = 1; // TwoDigit
    }
    return f;
}

void* unicode_date_time_format_create_for_date_and_time_style(
    UnicodeIntlText,
    UnicodeIntlText time_zone_identifier,
    u8 hour_cycle,
    u8 hour12,
    u8 date_style,
    u8 time_style)
{
    auto* dtf = static_cast<MindDateTimeFormat*>(calloc(1, sizeof(MindDateTimeFormat)));
    char tz[64];
    intl_to_ascii(time_zone_identifier, tz, sizeof(tz));
    parse_tz_offset_minutes(tz, strlen(tz), dtf->tz_offset_minutes);
    bool wd = date_style != UNICODE_CALENDAR_PATTERN_FIELD_ABSENT || time_style == UNICODE_CALENDAR_PATTERN_FIELD_ABSENT;
    bool wt = time_style != UNICODE_CALENDAR_PATTERN_FIELD_ABSENT;
    dtf->fields = default_dtf_fields(hour_cycle, hour12, wd, wt);
    return dtf;
}

void* unicode_date_time_format_create_for_pattern_options(
    UnicodeIntlText,
    UnicodeIntlText time_zone_identifier,
    UnicodeCalendarPatternFields options,
    bool,
    UnicodeIntlText)
{
    auto* dtf = static_cast<MindDateTimeFormat*>(calloc(1, sizeof(MindDateTimeFormat)));
    char tz[64];
    intl_to_ascii(time_zone_identifier, tz, sizeof(tz));
    parse_tz_offset_minutes(tz, strlen(tz), dtf->tz_offset_minutes);
    bool any_set = options.year != UNICODE_CALENDAR_PATTERN_FIELD_ABSENT
        || options.month != UNICODE_CALENDAR_PATTERN_FIELD_ABSENT
        || options.day != UNICODE_CALENDAR_PATTERN_FIELD_ABSENT
        || options.hour != UNICODE_CALENDAR_PATTERN_FIELD_ABSENT
        || options.minute != UNICODE_CALENDAR_PATTERN_FIELD_ABSENT
        || options.second != UNICODE_CALENDAR_PATTERN_FIELD_ABSENT;
    if (any_set) {
        dtf->fields = options;
        if (dtf->fields.hour != UNICODE_CALENDAR_PATTERN_FIELD_ABSENT && dtf->fields.hour_cycle == UNICODE_CALENDAR_PATTERN_FIELD_ABSENT) {
            dtf->fields.hour_cycle = options.hour12 == 1 ? 1 : 2;
            dtf->fields.hour12 = options.hour12 == 1 ? 1 : 0;
        }
    } else {
        dtf->fields = default_dtf_fields(options.hour_cycle, options.hour12, true, false);
    }
    return dtf;
}

void unicode_date_time_format_chosen_pattern(
    void const* raw_dtf,
    UnicodeCalendarPatternFields* fields,
    UnicodeTextMappingOutput pattern)
{
    auto const* dtf = static_cast<MindDateTimeFormat const*>(raw_dtf);
    if (fields && dtf)
        *fields = dtf->fields;
    write_output_ascii(pattern, "yyyy-MM-dd HH:mm:ss");
}

static void emit_dtf_part(
    void* ctx,
    UnicodeAppendDateTimeFormatPart cb,
    char const* type_ascii,
    char const* val_ascii,
    u16 const* src,
    size_t src_len)
{
    Utf16Buf tb;
    Utf16Buf vb;
    tb.append_ascii(type_ascii);
    vb.append_ascii(val_ascii);
    cb(ctx, tb.data, tb.len, vb.data, vb.len, src, src_len);
}

void unicode_date_time_format_format_to_parts(
    void const* raw_dtf,
    double time_ms,
    void* context,
    UnicodeAppendDateTimeFormatPart append_part)
{
    auto const* dtf = static_cast<MindDateTimeFormat const*>(raw_dtf);
    static constexpr u16 empty_src[] = { 0 };
    i64 adj_ms = static_cast<i64>(floor(time_ms)) + (dtf ? dtf->tz_offset_minutes * 60000ll : 0);
    i64 days = adj_ms >= 0 ? (adj_ms / 86400000ll) : ((adj_ms - 86399999ll) / 86400000ll);
    i64 rem_ms = adj_ms - days * 86400000ll;
    int yr = 1970, mo = 1, dy = 1;
    civil_from_days(days, yr, mo, dy);
    int hr = static_cast<int>((rem_ms / 3600000ll) % 24);
    int mi = static_cast<int>((rem_ms / 60000ll) % 60);
    int sc = static_cast<int>((rem_ms / 1000ll) % 60);

    bool wrote_date = false;
    char buf[32];
    if (!dtf || dtf->fields.year != UNICODE_CALENDAR_PATTERN_FIELD_ABSENT) {
        snprintf(buf, sizeof(buf), "%04d", yr);
        emit_dtf_part(context, append_part, "year", buf, empty_src, 0);
        wrote_date = true;
    }
    if (!dtf || dtf->fields.month != UNICODE_CALENDAR_PATTERN_FIELD_ABSENT) {
        if (wrote_date)
            emit_dtf_part(context, append_part, "literal", "-", empty_src, 0);
        snprintf(buf, sizeof(buf), "%02d", mo);
        emit_dtf_part(context, append_part, "month", buf, empty_src, 0);
        wrote_date = true;
    }
    if (!dtf || dtf->fields.day != UNICODE_CALENDAR_PATTERN_FIELD_ABSENT) {
        if (wrote_date)
            emit_dtf_part(context, append_part, "literal", "-", empty_src, 0);
        snprintf(buf, sizeof(buf), "%02d", dy);
        emit_dtf_part(context, append_part, "day", buf, empty_src, 0);
        wrote_date = true;
    }
    if (dtf && dtf->fields.hour != UNICODE_CALENDAR_PATTERN_FIELD_ABSENT) {
        if (wrote_date)
            emit_dtf_part(context, append_part, "literal", " ", empty_src, 0);
        int disp_hr = hr;
        bool h12 = dtf->fields.hour12 == 1;
        if (h12) {
            disp_hr = hr % 12;
            if (disp_hr == 0)
                disp_hr = 12;
        }
        snprintf(buf, sizeof(buf), "%02d", disp_hr);
        emit_dtf_part(context, append_part, "hour", buf, empty_src, 0);
        if (dtf->fields.minute != UNICODE_CALENDAR_PATTERN_FIELD_ABSENT) {
            emit_dtf_part(context, append_part, "literal", ":", empty_src, 0);
            snprintf(buf, sizeof(buf), "%02d", mi);
            emit_dtf_part(context, append_part, "minute", buf, empty_src, 0);
        }
        if (dtf->fields.second != UNICODE_CALENDAR_PATTERN_FIELD_ABSENT) {
            emit_dtf_part(context, append_part, "literal", ":", empty_src, 0);
            snprintf(buf, sizeof(buf), "%02d", sc);
            emit_dtf_part(context, append_part, "second", buf, empty_src, 0);
        }
        if (h12) {
            emit_dtf_part(context, append_part, "literal", " ", empty_src, 0);
            emit_dtf_part(context, append_part, "dayPeriod", hr >= 12 ? "PM" : "AM", empty_src, 0);
        }
    }
}

void unicode_date_time_format_format(
    void const* date_time_format,
    double time,
    UnicodeTextMappingOutput output)
{
    Utf16Buf acc;
    auto cb = [](void* ctx, u16 const*, size_t, u16 const* val, size_t vlen, u16 const*, size_t) {
        static_cast<Utf16Buf*>(ctx)->append_u16(val, vlen);
    };
    unicode_date_time_format_format_to_parts(date_time_format, time, &acc, cb);
    write_output_u16(output, acc.data, acc.len);
}

void unicode_date_time_format_format_range_to_parts(
    void const* date_time_format,
    double start,
    double end,
    void* context,
    UnicodeAppendDateTimeFormatPart append_part)
{
    static constexpr u16 s_shared[] = { 's', 'h', 'a', 'r', 'e', 'd' };
    unicode_date_time_format_format_to_parts(date_time_format, start, context, append_part);
    emit_dtf_part(context, append_part, "literal", " – ", s_shared, 6);
    unicode_date_time_format_format_to_parts(date_time_format, end, context, append_part);
}

void unicode_date_time_format_format_range(
    void const* date_time_format,
    double start,
    double end,
    UnicodeTextMappingOutput output)
{
    Utf16Buf acc;
    auto cb = [](void* ctx, u16 const*, size_t, u16 const* val, size_t vlen, u16 const*, size_t) {
        static_cast<Utf16Buf*>(ctx)->append_u16(val, vlen);
    };
    unicode_date_time_format_format_range_to_parts(date_time_format, start, end, &acc, cb);
    write_output_u16(output, acc.data, acc.len);
}

void unicode_date_time_format_destroy(void* date_time_format)
{
    free(date_time_format);
}

struct MindRelativeTimeFormat {
    u8 style;
};

void* unicode_relative_time_format_create(UnicodeIntlText, u8 style)
{
    auto* rtf = static_cast<MindRelativeTimeFormat*>(malloc(sizeof(MindRelativeTimeFormat)));
    rtf->style = style;
    return rtf;
}

void unicode_relative_time_format_format_to_parts(
    void const*,
    double value,
    u8 unit,
    u8 numeric_display,
    void* context,
    UnicodeAppendRelativeTimeFormatPart append_part)
{
    // TimeUnit: Second=0, Minute=1, Hour=2, Day=3, Week=4, Month=5, Quarter=6, Year=7
    static constexpr char const* singular[] = { "second", "minute", "hour", "day", "week", "month", "quarter", "year" };
    static constexpr char const* plural[] = { "seconds", "minutes", "hours", "days", "weeks", "months", "quarters", "years" };
    u8 u = unit < 8 ? unit : 0;

    auto emit = [&](char const* t, char const* v, char const* u_str) {
        Utf16Buf tb, vb, ub;
        tb.append_ascii(t);
        vb.append_ascii(v);
        if (u_str)
            ub.append_ascii(u_str);
        append_part(context, tb.data, tb.len, vb.data, vb.len,
            ub.data ? ub.data : reinterpret_cast<u16 const*>(u""), ub.len);
    };

    if (numeric_display == 1) { // Auto
        if (u == 3 && value == -1.0) {
            emit("literal", "yesterday", nullptr);
            return;
        }
        if (u == 3 && value == 0.0) {
            emit("literal", "today", nullptr);
            return;
        }
        if (u == 3 && value == 1.0) {
            emit("literal", "tomorrow", nullptr);
            return;
        }
        if (u == 0 && value == 0.0) {
            emit("literal", "now", nullptr);
            return;
        }
    }

    bool past = signbit(value) != 0;
    double av = fabs(value);
    char nbuf[64];
    if (floor(av) == av)
        snprintf(nbuf, sizeof(nbuf), "%lld", static_cast<long long>(av));
    else
        snprintf(nbuf, sizeof(nbuf), "%g", av);

    char const* uword = (av == 1.0) ? singular[u] : plural[u];
    if (!past)
        emit("literal", "in ", nullptr);
    emit("integer", nbuf, singular[u]);
    char tail[48];
    snprintf(tail, sizeof(tail), past ? " %s ago" : " %s", uword);
    emit("literal", tail, nullptr);
}

void unicode_relative_time_format_format(
    void const* rtf,
    double value,
    u8 unit,
    u8 numeric_display,
    UnicodeTextMappingOutput output)
{
    Utf16Buf acc;
    auto cb = [](void* ctx, u16 const*, size_t, u16 const* val, size_t vlen, u16 const*, size_t) {
        static_cast<Utf16Buf*>(ctx)->append_u16(val, vlen);
    };
    unicode_relative_time_format_format_to_parts(rtf, value, unit, numeric_display, &acc, cb);
    write_output_u16(output, acc.data, acc.len);
}

void unicode_relative_time_format_destroy(void* relative_time_format)
{
    free(relative_time_format);
}

} // extern "C"
