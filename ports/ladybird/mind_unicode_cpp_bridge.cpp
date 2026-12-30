// SPDX-License-Identifier: BSD-2-Clause

#include <AK/ByteString.h>
#include <AK/CharacterTypes.h>
#include <AK/String.h>
#include <AK/StringBuilder.h>
#include <AK/Time.h>
#include <AK/Utf16String.h>
#include <AK/Utf16StringBuilder.h>
#include <AK/Utf16View.h>
#include <AK/Utf8View.h>
#include <LibUnicode/CharacterTypes.h>
#include <LibUnicode/Collator.h>
#include <LibUnicode/DateTimeFormat.h>
#include <LibUnicode/DateTimeFormatExports.h>
#include <LibUnicode/Locale.h>
#include <LibUnicode/Segmenter.h>
#include <LibUnicode/TimeZone.h>

#include <unicode/ubrk.h>
#include <unicode/uchar.h>
#include <unicode/ustring.h>

#include <string.h>

namespace {

static u32 to_fullwidth_cp(u32 cp)
{
    if (cp == 0x20)
        return 0x3000;
    if (cp >= 0x21 && cp <= 0x7E)
        return cp - 0x21 + 0xFF01;
    return cp;
}

static Vector<UChar> utf16_view_to_uchars(Utf16View const& view)
{
    Vector<UChar> out;
    out.ensure_capacity(view.length_in_code_units() + 1);
    for (size_t i = 0; i < view.length_in_code_units(); ++i)
        out.unchecked_append(static_cast<UChar>(view.code_unit_at(i)));
    return out;
}

}

namespace AK {

ErrorOr<String> String::to_lowercase(Optional<StringView> const&) const
{
    StringBuilder builder { bytes_as_string_view().length() };
    for (u32 cp : code_points())
        TRY(builder.try_append_code_point(static_cast<u32>(u_tolower(static_cast<UChar32>(cp)))));
    return builder.to_string_without_validation();
}

ErrorOr<String> String::to_uppercase(Optional<StringView> const&) const
{
    StringBuilder builder { bytes_as_string_view().length() };
    for (u32 cp : code_points())
        TRY(builder.try_append_code_point(static_cast<u32>(u_toupper(static_cast<UChar32>(cp)))));
    return builder.to_string_without_validation();
}

ErrorOr<String> String::to_titlecase(Optional<StringView> const&, TrailingCodePointTransformation trailing) const
{
    StringBuilder builder { bytes_as_string_view().length() };
    bool in_word = false;
    for (u32 cp : code_points()) {
        bool const is_word = u_isalnum(static_cast<UChar32>(cp)) != 0;
        if (is_word && !in_word) {
            TRY(builder.try_append_code_point(static_cast<u32>(u_totitle(static_cast<UChar32>(cp)))));
        } else if (is_word && trailing == TrailingCodePointTransformation::Lowercase) {
            TRY(builder.try_append_code_point(static_cast<u32>(u_tolower(static_cast<UChar32>(cp)))));
        } else {
            TRY(builder.try_append_code_point(cp));
        }
        in_word = is_word;
    }
    return builder.to_string_without_validation();
}

ErrorOr<String> String::to_fullwidth() const
{
    StringBuilder builder { bytes_as_string_view().length() };
    for (u32 cp : code_points())
        TRY(builder.try_append_code_point(to_fullwidth_cp(cp)));
    return builder.to_string_without_validation();
}

ErrorOr<String> String::to_casefold() const
{
    StringBuilder builder { bytes_as_string_view().length() };
    for (u32 cp : code_points())
        TRY(builder.try_append_code_point(static_cast<u32>(u_foldCase(static_cast<UChar32>(cp), U_CASE_FOLD_DEFAULT))));
    return builder.to_string_without_validation();
}

bool String::equals_ignoring_case(String const& other) const
{
    auto a = to_casefold();
    auto b = other.to_casefold();
    if (a.is_error() || b.is_error())
        return bytes_as_string_view().equals_ignoring_ascii_case(other.bytes_as_string_view());
    return a.value() == b.value();
}

Optional<size_t> String::find_byte_offset_ignoring_case(StringView needle, size_t from_byte_offset) const
{
    auto haystack = bytes_as_string_view().substring_view(from_byte_offset);
    if (haystack.is_empty())
        return {};
    StringBuilder lhs;
    for (u32 cp : Utf8View(haystack))
        lhs.append_code_point(static_cast<u32>(u_foldCase(static_cast<UChar32>(cp), U_CASE_FOLD_DEFAULT)));
    StringBuilder rhs;
    for (u32 cp : Utf8View(needle))
        rhs.append_code_point(static_cast<u32>(u_foldCase(static_cast<UChar32>(cp), U_CASE_FOLD_DEFAULT)));
    if (auto idx = lhs.string_view().find(rhs.string_view()); idx.has_value())
        return *idx + from_byte_offset;
    return {};
}

ErrorOr<String> String::trim_whitespace(TrimMode mode) const
{
    auto cps = code_points();
    Optional<size_t> start;
    size_t length = 0;
    for (auto it = cps.begin(); it != cps.end(); ++it) {
        if (Unicode::code_point_has_white_space_property(*it))
            continue;
        auto offset = cps.byte_offset_of(it);
        if (!start.has_value())
            start = offset;
        length = offset + it.underlying_code_point_length_in_bytes();
    }
    if (mode == TrimMode::Right)
        start = 0;
    if (mode == TrimMode::Left)
        length = bytes_as_string_view().length();
    if (!start.has_value() || start == length)
        return String {};
    if (*start == 0uz && length == bytes_as_string_view().length())
        return *this;
    return substring_from_byte_offset_with_shared_superstring(*start, length - *start);
}

Utf16String Utf16String::to_lowercase(Optional<Utf16View> const&) const
{
    if (has_ascii_storage())
        return to_ascii_lowercase();
    Utf16StringBuilder builder;
    for (u32 cp : utf16_view())
        builder.append_code_point(static_cast<u32>(u_tolower(static_cast<UChar32>(cp))));
    return builder.to_string();
}

Utf16String Utf16String::to_uppercase(Optional<Utf16View> const&) const
{
    if (has_ascii_storage())
        return to_ascii_uppercase();
    Utf16StringBuilder builder;
    for (u32 cp : utf16_view())
        builder.append_code_point(static_cast<u32>(u_toupper(static_cast<UChar32>(cp))));
    return builder.to_string();
}

Utf16String Utf16String::to_titlecase(Optional<Utf16View> const&, TrailingCodePointTransformation trailing) const
{
    Utf16StringBuilder builder;
    bool in_word = false;
    for (u32 cp : utf16_view()) {
        bool const is_word = u_isalnum(static_cast<UChar32>(cp)) != 0;
        if (is_word && !in_word)
            builder.append_code_point(static_cast<u32>(u_totitle(static_cast<UChar32>(cp))));
        else if (is_word && trailing == TrailingCodePointTransformation::Lowercase)
            builder.append_code_point(static_cast<u32>(u_tolower(static_cast<UChar32>(cp))));
        else
            builder.append_code_point(cp);
        in_word = is_word;
    }
    return builder.to_string();
}

Utf16String Utf16String::to_casefold() const
{
    Utf16StringBuilder builder;
    for (u32 cp : utf16_view())
        builder.append_code_point(static_cast<u32>(u_foldCase(static_cast<UChar32>(cp), U_CASE_FOLD_DEFAULT)));
    return builder.to_string();
}

Utf16String Utf16String::to_fullwidth() const
{
    Utf16StringBuilder builder;
    for (u32 cp : utf16_view())
        builder.append_code_point(to_fullwidth_cp(cp));
    return builder.to_string();
}

}

namespace Unicode {

Optional<GeneralCategory> general_category_from_string(StringView name)
{
    struct Entry {
        StringView alias;
        u32 mask;
    };
    static constexpr Entry table[] = {
        { "Lu"sv, U_GC_MASK(U_UPPERCASE_LETTER) },
        { "Ll"sv, U_GC_MASK(U_LOWERCASE_LETTER) },
        { "Lt"sv, U_GC_MASK(U_TITLECASE_LETTER) },
        { "Lm"sv, U_GC_MASK(U_MODIFIER_LETTER) },
        { "Lo"sv, U_GC_MASK(U_OTHER_LETTER) },
        { "LC"sv, U_GC_MASK(U_UPPERCASE_LETTER) | U_GC_MASK(U_LOWERCASE_LETTER) | U_GC_MASK(U_TITLECASE_LETTER) },
        { "L"sv, U_GC_MASK(U_UPPERCASE_LETTER) | U_GC_MASK(U_LOWERCASE_LETTER) | U_GC_MASK(U_TITLECASE_LETTER) | U_GC_MASK(U_MODIFIER_LETTER) | U_GC_MASK(U_OTHER_LETTER) },
        { "Mn"sv, U_GC_MASK(U_NON_SPACING_MARK) },
        { "Mc"sv, U_GC_MASK(U_COMBINING_SPACING_MARK) },
        { "Me"sv, U_GC_MASK(U_ENCLOSING_MARK) },
        { "M"sv, U_GC_MASK(U_NON_SPACING_MARK) | U_GC_MASK(U_COMBINING_SPACING_MARK) | U_GC_MASK(U_ENCLOSING_MARK) },
        { "Nd"sv, U_GC_MASK(U_DECIMAL_DIGIT_NUMBER) },
        { "Nl"sv, U_GC_MASK(U_LETTER_NUMBER) },
        { "No"sv, U_GC_MASK(U_OTHER_NUMBER) },
        { "N"sv, U_GC_MASK(U_DECIMAL_DIGIT_NUMBER) | U_GC_MASK(U_LETTER_NUMBER) | U_GC_MASK(U_OTHER_NUMBER) },
        { "Pc"sv, U_GC_MASK(U_CONNECTOR_PUNCTUATION) },
        { "Pd"sv, U_GC_MASK(U_DASH_PUNCTUATION) },
        { "Ps"sv, U_GC_MASK(U_START_PUNCTUATION) },
        { "Pe"sv, U_GC_MASK(U_END_PUNCTUATION) },
        { "Pi"sv, U_GC_MASK(U_INITIAL_PUNCTUATION) },
        { "Pf"sv, U_GC_MASK(U_FINAL_PUNCTUATION) },
        { "Po"sv, U_GC_MASK(U_OTHER_PUNCTUATION) },
        { "P"sv, U_GC_MASK(U_CONNECTOR_PUNCTUATION) | U_GC_MASK(U_DASH_PUNCTUATION) | U_GC_MASK(U_START_PUNCTUATION) | U_GC_MASK(U_END_PUNCTUATION) | U_GC_MASK(U_INITIAL_PUNCTUATION) | U_GC_MASK(U_FINAL_PUNCTUATION) | U_GC_MASK(U_OTHER_PUNCTUATION) },
        { "Sm"sv, U_GC_MASK(U_MATH_SYMBOL) },
        { "Sc"sv, U_GC_MASK(U_CURRENCY_SYMBOL) },
        { "Sk"sv, U_GC_MASK(U_MODIFIER_SYMBOL) },
        { "So"sv, U_GC_MASK(U_OTHER_SYMBOL) },
        { "S"sv, U_GC_MASK(U_MATH_SYMBOL) | U_GC_MASK(U_CURRENCY_SYMBOL) | U_GC_MASK(U_MODIFIER_SYMBOL) | U_GC_MASK(U_OTHER_SYMBOL) },
        { "Zs"sv, U_GC_MASK(U_SPACE_SEPARATOR) },
        { "Zl"sv, U_GC_MASK(U_LINE_SEPARATOR) },
        { "Zp"sv, U_GC_MASK(U_PARAGRAPH_SEPARATOR) },
        { "Z"sv, U_GC_MASK(U_SPACE_SEPARATOR) | U_GC_MASK(U_LINE_SEPARATOR) | U_GC_MASK(U_PARAGRAPH_SEPARATOR) },
        { "Cc"sv, U_GC_MASK(U_CONTROL_CHAR) },
        { "Cf"sv, U_GC_MASK(U_FORMAT_CHAR) },
        { "Cs"sv, U_GC_MASK(U_SURROGATE) },
        { "Co"sv, U_GC_MASK(U_PRIVATE_USE_CHAR) },
        { "Cn"sv, U_GC_MASK(U_UNASSIGNED) },
        { "C"sv, U_GC_MASK(U_CONTROL_CHAR) | U_GC_MASK(U_FORMAT_CHAR) | U_GC_MASK(U_SURROGATE) | U_GC_MASK(U_PRIVATE_USE_CHAR) | U_GC_MASK(U_UNASSIGNED) },
    };
    for (auto const& e : table) {
        if (name == e.alias)
            return GeneralCategory { e.mask };
    }
    return {};
}

bool code_point_has_general_category(u32 cp, GeneralCategory gc, CaseSensitivity cs)
{
    u32 const cat_mask = U_GC_MASK(u_charType(static_cast<UChar32>(cp)));
    if ((cat_mask & gc.value()) != 0)
        return true;
    if (cs == CaseSensitivity::CaseInsensitive) {
        u32 const lo = static_cast<u32>(u_tolower(static_cast<UChar32>(cp)));
        u32 const up = static_cast<u32>(u_toupper(static_cast<UChar32>(cp)));
        return ((U_GC_MASK(u_charType(static_cast<UChar32>(lo))) | U_GC_MASK(u_charType(static_cast<UChar32>(up)))) & gc.value()) != 0;
    }
    return false;
}

bool code_point_is_printable(u32 cp) { return u_isprint(static_cast<UChar32>(cp)) != 0; }
bool code_point_has_control_general_category(u32 cp) { return u_charType(static_cast<UChar32>(cp)) == U_CONTROL_CHAR; }

bool code_point_has_letter_general_category(u32 cp)
{
    int8_t const t = u_charType(static_cast<UChar32>(cp));
    return t >= U_UPPERCASE_LETTER && t <= U_OTHER_LETTER;
}

bool code_point_has_mark_general_category(u32 cp)
{
    int8_t const t = u_charType(static_cast<UChar32>(cp));
    return t >= U_NON_SPACING_MARK && t <= U_COMBINING_SPACING_MARK;
}

bool code_point_has_number_general_category(u32 cp)
{
    int8_t const t = u_charType(static_cast<UChar32>(cp));
    return t >= U_DECIMAL_DIGIT_NUMBER && t <= U_OTHER_NUMBER;
}

bool code_point_has_punctuation_general_category(u32 cp)
{
    int8_t const t = u_charType(static_cast<UChar32>(cp));
    return (t >= U_DASH_PUNCTUATION && t <= U_OTHER_PUNCTUATION) || t == U_INITIAL_PUNCTUATION || t == U_FINAL_PUNCTUATION;
}

bool code_point_has_separator_general_category(u32 cp)
{
    int8_t const t = u_charType(static_cast<UChar32>(cp));
    return t >= U_SPACE_SEPARATOR && t <= U_PARAGRAPH_SEPARATOR;
}

bool code_point_has_space_separator_general_category(u32 cp) { return u_charType(static_cast<UChar32>(cp)) == U_SPACE_SEPARATOR; }

bool code_point_has_symbol_general_category(u32 cp)
{
    int8_t const t = u_charType(static_cast<UChar32>(cp));
    return t >= U_MATH_SYMBOL && t <= U_OTHER_SYMBOL;
}

bool code_point_has_emoji_property(u32 cp) { return u_hasBinaryProperty(static_cast<UChar32>(cp), UCHAR_EMOJI) != 0; }
bool code_point_has_emoji_presentation_property(u32 cp) { return cp >= 0x1F000 || (cp >= 0x2600 && cp <= 0x27BF); }
bool code_point_has_emoji_modifier_base_property(u32 cp) { return cp >= 0x1F385 && cp <= 0x1FAF8; }
bool code_point_has_extended_pictographic_property(u32 cp) { return code_point_has_emoji_presentation_property(cp); }
bool code_point_has_default_ignorable_code_point_property(u32 cp) { return u_hasBinaryProperty(static_cast<UChar32>(cp), UCHAR_DEFAULT_IGNORABLE_CODE_POINT) != 0; }
bool code_point_has_identifier_start_property(u32 cp) { return code_point_has_letter_general_category(cp) || u_charType(static_cast<UChar32>(cp)) == U_LETTER_NUMBER; }
bool code_point_has_identifier_continue_property(u32 cp) { return code_point_has_identifier_start_property(cp) || code_point_has_mark_general_category(cp) || u_charType(static_cast<UChar32>(cp)) == U_DECIMAL_DIGIT_NUMBER || u_charType(static_cast<UChar32>(cp)) == U_CONNECTOR_PUNCTUATION; }
bool code_point_has_white_space_property(u32 cp) { return u_isUWhiteSpace(static_cast<UChar32>(cp)) != 0; }

Optional<Script> script_from_string(StringView name)
{
    struct ScriptEntry {
        StringView alias;
        UScriptCode code;
    };
    static constexpr ScriptEntry scripts[] = {
        { "Common"sv, USCRIPT_COMMON }, { "Zyyy"sv, USCRIPT_COMMON },
        { "Inherited"sv, USCRIPT_INHERITED }, { "Zinh"sv, USCRIPT_INHERITED },
        { "Latin"sv, USCRIPT_LATIN }, { "Latn"sv, USCRIPT_LATIN },
        { "Greek"sv, USCRIPT_GREEK }, { "Grek"sv, USCRIPT_GREEK },
        { "Cyrillic"sv, USCRIPT_CYRILLIC }, { "Cyrl"sv, USCRIPT_CYRILLIC },
        { "Arabic"sv, USCRIPT_ARABIC }, { "Arab"sv, USCRIPT_ARABIC },
        { "Hebrew"sv, USCRIPT_HEBREW }, { "Hebr"sv, USCRIPT_HEBREW },
        { "Han"sv, USCRIPT_HAN }, { "Hani"sv, USCRIPT_HAN },
        { "Hangul"sv, USCRIPT_HANGUL }, { "Hang"sv, USCRIPT_HANGUL },
        { "Hiragana"sv, USCRIPT_HIRAGANA }, { "Hira"sv, USCRIPT_HIRAGANA },
        { "Katakana"sv, USCRIPT_KATAKANA }, { "Kana"sv, USCRIPT_KATAKANA },
        { "Bopomofo"sv, USCRIPT_BOPOMOFO }, { "Bopo"sv, USCRIPT_BOPOMOFO },
        { "Devanagari"sv, USCRIPT_DEVANAGARI }, { "Deva"sv, USCRIPT_DEVANAGARI },
        { "Thai"sv, USCRIPT_THAI },
    };
    for (auto const& s : scripts) {
        if (name.equals_ignoring_ascii_case(s.alias))
            return Script { static_cast<u32>(s.code) };
    }
    return {};
}

bool code_point_has_script(u32 cp, Script script)
{
    UErrorCode err = U_ZERO_ERROR;
    return static_cast<u32>(uscript_getScript(static_cast<UChar32>(cp), &err)) == script.value();
}

bool code_point_has_script_extension(u32 cp, Script script)
{
    return code_point_has_script(cp, script);
}

Optional<String> likely_language_for_script_of(u32 cp)
{
    UErrorCode err = U_ZERO_ERROR;
    switch (uscript_getScript(static_cast<UChar32>(cp), &err)) {
    case USCRIPT_ARABIC:
        return "ar"_string;
    case USCRIPT_HEBREW:
        return "he"_string;
    case USCRIPT_GREEK:
        return "el"_string;
    case USCRIPT_THAI:
        return "th"_string;
    case USCRIPT_HANGUL:
        return "ko"_string;
    case USCRIPT_HIRAGANA:
    case USCRIPT_KATAKANA:
        return "ja"_string;
    default:
        return {};
    }
}

BidiClass bidirectional_class(u32 cp)
{
    switch (u_charDirection(static_cast<UChar32>(cp))) {
    case U_ARABIC_NUMBER:
        return BidiClass::ArabicNumber;
    case U_BLOCK_SEPARATOR:
        return BidiClass::BlockSeparator;
    case U_BOUNDARY_NEUTRAL:
        return BidiClass::BoundaryNeutral;
    case U_COMMON_NUMBER_SEPARATOR:
        return BidiClass::CommonNumberSeparator;
    case U_DIR_NON_SPACING_MARK:
        return BidiClass::DirNonSpacingMark;
    case U_EUROPEAN_NUMBER:
        return BidiClass::EuropeanNumber;
    case U_EUROPEAN_NUMBER_SEPARATOR:
        return BidiClass::EuropeanNumberSeparator;
    case U_EUROPEAN_NUMBER_TERMINATOR:
        return BidiClass::EuropeanNumberTerminator;
    case U_FIRST_STRONG_ISOLATE:
        return BidiClass::FirstStrongIsolate;
    case U_LEFT_TO_RIGHT_EMBEDDING:
        return BidiClass::LeftToRightEmbedding;
    case U_LEFT_TO_RIGHT_ISOLATE:
        return BidiClass::LeftToRightIsolate;
    case U_LEFT_TO_RIGHT_OVERRIDE:
        return BidiClass::LeftToRightOverride;
    case U_OTHER_NEUTRAL:
        return BidiClass::OtherNeutral;
    case U_POP_DIRECTIONAL_FORMAT:
        return BidiClass::PopDirectionalFormat;
    case U_POP_DIRECTIONAL_ISOLATE:
        return BidiClass::PopDirectionalIsolate;
    case U_RIGHT_TO_LEFT:
        return BidiClass::RightToLeft;
    case U_RIGHT_TO_LEFT_ARABIC:
        return BidiClass::RightToLeftArabic;
    case U_RIGHT_TO_LEFT_EMBEDDING:
        return BidiClass::RightToLeftEmbedding;
    case U_RIGHT_TO_LEFT_ISOLATE:
        return BidiClass::RightToLeftIsolate;
    case U_RIGHT_TO_LEFT_OVERRIDE:
        return BidiClass::RightToLeftOverride;
    case U_SEGMENT_SEPARATOR:
        return BidiClass::SegmentSeparator;
    case U_WHITE_SPACE_NEUTRAL:
        return BidiClass::WhiteSpaceNeutral;
    case U_LEFT_TO_RIGHT:
    default:
        return BidiClass::LeftToRight;
    }
}

u32 canonicalize(u32 cp, bool unicode_mode)
{
    if (unicode_mode)
        return static_cast<u32>(u_foldCase(static_cast<UChar32>(cp), U_CASE_FOLD_DEFAULT));
    return static_cast<u32>(u_toupper(static_cast<UChar32>(cp)));
}

// Segmenter over ports/icu ubrk_*
namespace {

static UBreakIteratorType to_ubrk_type(SegmenterGranularity g)
{
    switch (g) {
    case SegmenterGranularity::Grapheme:
        return UBRK_CHARACTER;
    case SegmenterGranularity::Word:
        return UBRK_WORD;
    case SegmenterGranularity::Line:
        return UBRK_LINE;
    case SegmenterGranularity::Sentence:
        return UBRK_SENTENCE;
    }
    return UBRK_CHARACTER;
}

class MindIcuSegmenter final : public Segmenter {
public:
    explicit MindIcuSegmenter(SegmenterGranularity g)
        : Segmenter(g)
    {
        UErrorCode status = U_ZERO_ERROR;
        static constexpr UChar empty_u = 0;
        m_bi = ubrk_open(to_ubrk_type(g), "en", &empty_u, 0, &status);
    }

    virtual ~MindIcuSegmenter() override
    {
        if (m_bi)
            ubrk_close(m_bi);
    }

    virtual NonnullOwnPtr<Segmenter> clone() const override
    {
        return make<MindIcuSegmenter>(m_segmenter_granularity);
    }

    virtual void set_segmented_text(String text) override
    {
        m_utf16_owner = Utf16String::from_utf8_without_validation(text.bytes_as_string_view());
        bind_view(m_utf16_owner.utf16_view());
    }

    virtual void set_segmented_text(Utf16View const& view) override
    {
        m_utf16_owner = Utf16String::from_utf16(view);
        bind_view(m_utf16_owner.utf16_view());
    }

    virtual size_t current_boundary() override
    {
        if (!m_bi)
            return 0;
        int32_t const pos = ubrk_current(m_bi);
        return pos < 0 ? m_uchars.size() : static_cast<size_t>(pos);
    }

    virtual Optional<size_t> previous_boundary(size_t index, Inclusive inclusive) override
    {
        if (!m_bi)
            return {};
        int32_t const query = static_cast<int32_t>(min(index, m_uchars.size())) + (inclusive == Inclusive::Yes ? 1 : 0);
        int32_t const pos = ubrk_preceding(m_bi, query);
        if (pos == UBRK_DONE || pos < 0)
            return {};
        return static_cast<size_t>(pos);
    }

    virtual Optional<size_t> next_boundary(size_t index, Inclusive inclusive) override
    {
        if (!m_bi)
            return {};
        int32_t const clamped = static_cast<int32_t>(min(index, m_uchars.size()));
        if (inclusive == Inclusive::Yes && ubrk_isBoundary(m_bi, clamped))
            return static_cast<size_t>(clamped);
        int32_t const pos = ubrk_following(m_bi, clamped);
        if (pos == UBRK_DONE || pos < 0)
            return {};
        return static_cast<size_t>(pos);
    }

    virtual void for_each_boundary(String text, SegmentationCallback callback) override
    {
        set_segmented_text(move(text));
        iterate_boundaries(move(callback));
    }

    virtual void for_each_boundary(Utf16View const& view, SegmentationCallback callback) override
    {
        set_segmented_text(view);
        iterate_boundaries(move(callback));
    }

    virtual bool is_current_boundary_word_like() const override
    {
        if (!m_bi)
            return false;
        int32_t const status = ubrk_getRuleStatus(m_bi);
        return !(status >= UBRK_WORD_NONE && status < UBRK_WORD_NONE_LIMIT);
    }

private:
    void bind_view(Utf16View const& view)
    {
        m_uchars = utf16_view_to_uchars(view);
        if (!m_bi)
            return;
        UErrorCode status = U_ZERO_ERROR;
        static constexpr UChar empty_u = 0;
        UChar const* ptr = m_uchars.is_empty() ? &empty_u : m_uchars.data();
        ubrk_setText(m_bi, ptr, static_cast<int32_t>(m_uchars.size()), &status);
    }

    void iterate_boundaries(SegmentationCallback callback)
    {
        if (!m_bi)
            return;
        for (int32_t pos = ubrk_first(m_bi); pos != UBRK_DONE && pos >= 0; pos = ubrk_next(m_bi)) {
            if (callback(static_cast<size_t>(pos)) == IterationDecision::Break)
                break;
        }
    }

    UBreakIterator* m_bi { nullptr };
    Utf16String m_utf16_owner;
    Vector<UChar> m_uchars;
};

class MindAsciiGraphemeSegmenter final : public Segmenter {
public:
    explicit MindAsciiGraphemeSegmenter(size_t len)
        : Segmenter(SegmenterGranularity::Grapheme)
        , m_len(len)
    {
    }
    virtual NonnullOwnPtr<Segmenter> clone() const override { return make<MindAsciiGraphemeSegmenter>(m_len); }
    virtual void set_segmented_text(String s) override { m_len = s.bytes_as_string_view().length(); m_cur = 0; }
    virtual void set_segmented_text(Utf16View const& v) override { m_len = v.length_in_code_units(); m_cur = 0; }
    virtual size_t current_boundary() override { return m_cur; }
    virtual Optional<size_t> previous_boundary(size_t index, Inclusive inclusive) override
    {
        if (inclusive == Inclusive::Yes && index <= m_len) {
            m_cur = index;
            return index;
        }
        if (index == 0)
            return {};
        m_cur = min(index - 1, m_len);
        return m_cur;
    }
    virtual Optional<size_t> next_boundary(size_t index, Inclusive inclusive) override
    {
        if (inclusive == Inclusive::Yes && index <= m_len) {
            m_cur = index;
            return index;
        }
        if (index >= m_len)
            return {};
        m_cur = index + 1;
        return m_cur;
    }
    virtual void for_each_boundary(String s, SegmentationCallback cb) override
    {
        set_segmented_text(move(s));
        for (size_t i = 0; i <= m_len; ++i) {
            m_cur = i;
            if (cb(i) == IterationDecision::Break)
                break;
        }
    }
    virtual void for_each_boundary(Utf16View const& v, SegmentationCallback cb) override
    {
        set_segmented_text(v);
        for (size_t i = 0; i <= m_len; ++i) {
            m_cur = i;
            if (cb(i) == IterationDecision::Break)
                break;
        }
    }
    virtual bool is_current_boundary_word_like() const override { return false; }

private:
    size_t m_len { 0 };
    size_t m_cur { 0 };
};

}

NonnullOwnPtr<Segmenter> Segmenter::create(SegmenterGranularity granularity)
{
    return make<MindIcuSegmenter>(granularity);
}

NonnullOwnPtr<Segmenter> Segmenter::create(Utf16View, SegmenterGranularity granularity)
{
    return make<MindIcuSegmenter>(granularity);
}

NonnullOwnPtr<Segmenter> Segmenter::create_for_ascii_grapheme(size_t length)
{
    return make<MindAsciiGraphemeSegmenter>(length);
}

OwnPtr<Segmenter> Segmenter::try_create_for_ascii_line(Utf16View const&)
{
    return nullptr;
}

bool Segmenter::should_continue_beyond_word(Utf16View const& word)
{
    for (u32 cp : word) {
        if (u_isalnum(static_cast<UChar32>(cp)))
            return false;
    }
    return true;
}

// Collator
namespace {

class MindCollator final : public Collator {
public:
    MindCollator(Sensitivity sens, bool ignore_punct)
        : m_sensitivity(sens)
        , m_ignore_punctuation(ignore_punct)
    {
    }

    virtual Order compare(Utf16View const& a, Utf16View const& b) const override
    {
        size_t const na = a.length_in_code_units();
        size_t const nb = b.length_in_code_units();
        size_t const n = min(na, nb);
        bool const fold = (m_sensitivity == Sensitivity::Base || m_sensitivity == Sensitivity::Accent);
        for (size_t i = 0; i < n; ++i) {
            u32 ca = a.code_unit_at(i);
            u32 cb = b.code_unit_at(i);
            if (fold) {
                ca = static_cast<u32>(u_foldCase(static_cast<UChar32>(ca), U_CASE_FOLD_DEFAULT));
                cb = static_cast<u32>(u_foldCase(static_cast<UChar32>(cb), U_CASE_FOLD_DEFAULT));
            }
            if (ca < cb)
                return Order::Before;
            if (ca > cb)
                return Order::After;
        }
        if (na < nb)
            return Order::Before;
        if (na > nb)
            return Order::After;
        return Order::Equal;
    }

    class Searcher final : public SubstringSearcher {
    public:
        AK_ALLOC_WITH_KMALLOC;

        Searcher(Utf16View const& haystack, Utf16View const& needle, Sensitivity sens)
            : m_haystack(Utf16String::from_utf16(haystack))
            , m_needle(Utf16String::from_utf16(needle))
            , m_sens(sens)
        {
        }

        virtual Optional<Match> find_from(size_t start_offset) override
        {
            auto hv = m_haystack.utf16_view();
            auto nv = m_needle.utf16_view();
            size_t const hlen = hv.length_in_code_units();
            size_t const nlen = nv.length_in_code_units();
            if (nlen == 0)
                return start_offset <= hlen ? Optional<Match>(Match { start_offset, start_offset }) : Optional<Match> {};
            if (start_offset + nlen > hlen)
                return {};
            bool const fold = (m_sens == Sensitivity::Base || m_sens == Sensitivity::Accent);
            for (size_t pos = start_offset; pos + nlen <= hlen; ++pos) {
                bool ok = true;
                for (size_t j = 0; j < nlen; ++j) {
                    u32 ca = hv.code_unit_at(pos + j);
                    u32 cb = nv.code_unit_at(j);
                    if (fold) {
                        ca = static_cast<u32>(u_foldCase(static_cast<UChar32>(ca), U_CASE_FOLD_DEFAULT));
                        cb = static_cast<u32>(u_foldCase(static_cast<UChar32>(cb), U_CASE_FOLD_DEFAULT));
                    }
                    if (ca != cb) {
                        ok = false;
                        break;
                    }
                }
                if (ok)
                    return Match { pos, pos + nlen };
            }
            return {};
        }

    private:
        Utf16String m_haystack;
        Utf16String m_needle;
        Sensitivity m_sens;
    };

    virtual NonnullOwnPtr<SubstringSearcher> create_substring_searcher(Utf16View const& haystack, Utf16View const& needle) const override
    {
        return make<Searcher>(haystack, needle, m_sensitivity);
    }

    virtual Sensitivity sensitivity() const override { return m_sensitivity; }
    virtual bool ignore_punctuation() const override { return m_ignore_punctuation; }

private:
    Sensitivity m_sensitivity;
    bool m_ignore_punctuation;
};

}

NonnullOwnPtr<Collator> Collator::create(
    Utf16View,
    Usage,
    Utf16View,
    Optional<Sensitivity> sens,
    CaseFirst,
    bool,
    Optional<bool> ignore_punct)
{
    return make<MindCollator>(sens.value_or(Sensitivity::Variant), ignore_punct.value_or(false));
}

// Locale, TimeZone & DateTimeFormat C++ wrappers
String LanguageID::to_string() const
{
    StringBuilder b;
    if (is_root || !language.has_value())
        b.append("und"sv);
    else
        b.append(language->to_utf8_but_should_be_ported_to_utf16());
    if (script.has_value()) {
        b.append('-');
        b.append(script->to_utf8_but_should_be_ported_to_utf16());
    }
    if (region.has_value()) {
        b.append('-');
        b.append(region->to_utf8_but_should_be_ported_to_utf16());
    }
    for (auto const& v : variants) {
        b.append('-');
        b.append(v.to_utf8_but_should_be_ported_to_utf16());
    }
    return b.to_string_without_validation();
}

Utf16String LanguageID::to_utf16_string() const
{
    auto s = to_string();
    return Utf16String::from_utf8_without_validation(s.bytes_as_string_view());
}

String LocaleID::to_string() const
{
    return language_id.to_string();
}

Utf16String LocaleID::to_utf16_string() const
{
    return language_id.to_utf16_string();
}

Utf16View default_locale()
{
    static Utf16String const s_loc = "en-US"_utf16;
    return s_loc.utf16_view();
}

Optional<LanguageID> parse_unicode_language_id(StringView locale)
{
    if (locale.is_empty())
        return {};
    auto parts = locale.split_view('-');
    if (parts.is_empty())
        return {};
    if (parts[0] == "root"sv || parts[0] == "und"sv) {
        LanguageID id;
        id.is_root = (parts[0] == "root"sv);
        id.language = Utf16String::from_utf8_without_validation(parts[0]);
        return id;
    }
    if (!is_unicode_language_subtag(parts[0]))
        return {};
    LanguageID id;
    id.language = Utf16String::from_utf8_without_validation(parts[0]);
    size_t idx = 1;
    if (idx < parts.size() && is_unicode_script_subtag(parts[idx]))
        id.script = Utf16String::from_utf8_without_validation(parts[idx++]);
    if (idx < parts.size() && is_unicode_region_subtag(parts[idx]))
        id.region = Utf16String::from_utf8_without_validation(parts[idx++]);
    while (idx < parts.size() && is_unicode_variant_subtag(parts[idx]))
        id.variants.append(Utf16String::from_utf8_without_validation(parts[idx++]));
    return id;
}

Optional<LocaleID> parse_unicode_locale_id(StringView locale)
{
    auto base = locale;
    if (auto ext = locale.find("-u-"sv); ext.has_value())
        base = locale.substring_view(0, *ext);
    else if (auto pext = locale.find("-x-"sv); pext.has_value())
        base = locale.substring_view(0, *pext);
    auto lang = parse_unicode_language_id(base);
    if (!lang.has_value())
        return {};
    LocaleID out;
    out.language_id = lang.release_value();
    return out;
}

Optional<LocaleID> parse_unicode_locale_id(Utf16View locale)
{
    auto utf8 = Utf16String::from_utf16(locale).to_utf8_but_should_be_ported_to_utf16();
    return parse_unicode_locale_id(utf8.bytes_as_string_view());
}

static Utf16String s_mind_tz = "UTC"_utf16;

Utf16String current_time_zone()
{
    return s_mind_tz;
}

ErrorOr<void> set_current_time_zone(Utf16View tz)
{
    if (tz.is_empty())
        return Error::from_string_literal("Empty time zone");
    s_mind_tz = Utf16String::from_utf16(tz);
    return {};
}

void clear_system_time_zone_cache() { }

namespace {

class MindDateTimeFormat final : public DateTimeFormat {
public:
    explicit MindDateTimeFormat(CalendarPattern pattern)
        : m_pattern(move(pattern))
    {
    }

    virtual CalendarPattern const& chosen_pattern() const override { return m_pattern; }

    virtual Utf16String format(double epoch_ms) const override
    {
        i64 const secs = static_cast<i64>(epoch_ms / 1000.0);
        i64 days = secs / 86400;
        i64 rem = secs % 86400;
        if (rem < 0) {
            rem += 86400;
            --days;
        }
        i64 const z = days + 719468;
        i64 const era = (z >= 0 ? z : z - 146096) / 146097;
        u64 const doe = static_cast<u64>(z - era * 146097);
        u64 const yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
        i64 y = static_cast<i64>(yoe) + era * 400;
        u64 const doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
        u64 const mp = (5 * doy + 2) / 153;
        unsigned const d = static_cast<unsigned>(doy - (153 * mp + 2) / 5 + 1);
        unsigned const m = static_cast<unsigned>(mp < 10 ? mp + 3 : mp - 9);
        y += (m <= 2);
        unsigned const hh = static_cast<unsigned>(rem / 3600);
        unsigned const mm = static_cast<unsigned>((rem % 3600) / 60);
        unsigned const ss = static_cast<unsigned>(rem % 60);
        if (m_pattern.year.has_value() && m_pattern.hour.has_value())
            return Utf16String::formatted("{:04}-{:02}-{:02} {:02}:{:02}:{:02}", y, m, d, hh, mm, ss);
        if (m_pattern.hour.has_value())
            return Utf16String::formatted("{:02}:{:02}:{:02}", hh, mm, ss);
        return Utf16String::formatted("{:04}-{:02}-{:02}", y, m, d);
    }

    virtual Vector<Partition> format_to_parts(double epoch_ms) const override
    {
        Vector<Partition> parts;
        parts.append(Partition { .type = "literal"_utf16, .value = format(epoch_ms), .source = "shared"_utf16 });
        return parts;
    }

    virtual Utf16String format_range(double start_ms, double end_ms) const override
    {
        return Utf16String::formatted("{} - {}", format(start_ms), format(end_ms));
    }

    virtual Vector<Partition> format_range_to_parts(double start_ms, double end_ms) const override
    {
        Vector<Partition> parts;
        parts.append(Partition { .type = "literal"_utf16, .value = format_range(start_ms, end_ms), .source = "shared"_utf16 });
        return parts;
    }

private:
    CalendarPattern m_pattern;
};

}

NonnullOwnPtr<DateTimeFormat> DateTimeFormat::create_for_pattern_options(Utf16View, Utf16View, CalendarPattern const& pattern)
{
    return make<MindDateTimeFormat>(pattern);
}

NonnullOwnPtr<DateTimeFormat> DateTimeFormat::create_for_date_and_time_style(
    Utf16View,
    Utf16View,
    Optional<HourCycle> const& hc,
    Optional<bool> const& h12,
    Optional<DateTimeStyle> const& ds,
    Optional<DateTimeStyle> const& ts)
{
    CalendarPattern p;
    p.hour_cycle = hc;
    p.hour12 = h12;
    if (ds.has_value()) {
        p.year = CalendarPatternStyle::Numeric;
        p.month = CalendarPatternStyle::TwoDigit;
        p.day = CalendarPatternStyle::TwoDigit;
    }
    if (ts.has_value()) {
        p.hour = CalendarPatternStyle::TwoDigit;
        p.minute = CalendarPatternStyle::TwoDigit;
        p.second = CalendarPatternStyle::TwoDigit;
    }
    return make<MindDateTimeFormat>(move(p));
}

LineBreakClass line_break_class(u32 cp)
{
    if (cp == 0x200D)
        return LineBreakClass::ZeroWidthJoiner;
    if (cp == 0x2060 || cp == 0xFEFF)
        return LineBreakClass::WordJoiner;
    if (cp == 0x00A0 || cp == 0x202F)
        return LineBreakClass::Glue;
    if (cp == '-')
        return LineBreakClass::Hyphen;
    if (cp == '/')
        return LineBreakClass::BreakSymbols;
    if (cp == '(' || cp == '[' || cp == '{')
        return LineBreakClass::OpenPunctuation;
    if (cp == ')' || cp == ']' || cp == '}')
        return LineBreakClass::ClosePunctuation;
    if (cp == '.' || cp == ',' || cp == ':' || cp == ';')
        return LineBreakClass::InfixNumericSeparator;
    if (cp == '$' || cp == 0x00A3 || cp == 0x20AC)
        return LineBreakClass::PrefixNumeric;
    if (cp == '%' || cp == 0x00A2)
        return LineBreakClass::PostfixNumeric;
    if (cp >= '0' && cp <= '9')
        return LineBreakClass::Numeric;
    if ((cp >= 0x4E00 && cp <= 0x9FFF) || (cp >= 0x3400 && cp <= 0x4DBF) || (cp >= 0x3040 && cp <= 0x30FF))
        return LineBreakClass::Ideographic;
    if ((cp >= 0x1100 && cp <= 0x11FF) || (cp >= 0xAC00 && cp <= 0xD7AF))
        return LineBreakClass::HangulJamo;
    if ((cp >= 0x0300 && cp <= 0x036F) || (cp >= 0x20D0 && cp <= 0x20FF))
        return LineBreakClass::CombiningMark;
    if (u_isalpha(static_cast<UChar32>(cp)) != 0)
        return LineBreakClass::Alphabetic;
    return LineBreakClass::Other;
}

JoiningType joining_type(u32 cp)
{
    if (cp == 0x0640 || cp == 0x200D)
        return JoiningType::JoinCausing;
    if ((cp >= 0x0300 && cp <= 0x036F) || (cp >= 0x064B && cp <= 0x065F))
        return JoiningType::Transparent;
    if (cp >= 0x0620 && cp <= 0x064A)
        return JoiningType::DualJoining;
    return JoiningType::NonJoining;
}

VerticalOrientation vertical_orientation(u32 cp)
{
    if ((cp >= 0x2E80 && cp <= 0x9FFF) || (cp >= 0xAC00 && cp <= 0xD7AF) || (cp >= 0x1F300 && cp <= 0x1FAFF))
        return VerticalOrientation::Upright;
    return VerticalOrientation::Rotated;
}

CJKScriptClass cjk_script_class(u32 cp)
{
    if ((cp >= 0x2E80 && cp <= 0x9FFF) || (cp >= 0xAC00 && cp <= 0xD7AF) || (cp >= 0xF900 && cp <= 0xFAFF)
        || (cp >= 0x20000 && cp <= 0x2FA1F))
        return CJKScriptClass::CJK;
    if (u_isalpha(static_cast<UChar32>(cp)) != 0)
        return CJKScriptClass::Other;
    return CJKScriptClass::Neutral;
}

i32 paired_bracket_key(u32 cp)
{
    switch (cp) {
    case '(':
    case '[':
    case '{':
    case 0x3008:
    case 0x300A:
    case 0x300C:
    case 0x300E:
    case 0x3010:
    case 0xFF08:
    case 0xFF3B:
    case 0xFF5B:
        return static_cast<i32>(cp);
    case ')':
        return -static_cast<i32>('(');
    case ']':
        return -static_cast<i32>('[');
    case '}':
        return -static_cast<i32>('{');
    case 0x3009:
        return -0x3008;
    case 0x300B:
        return -0x300A;
    case 0x300D:
        return -0x300C;
    case 0x300F:
        return -0x300E;
    case 0x3011:
        return -0x3010;
    case 0xFF09:
        return -0xFF08;
    case 0xFF3D:
        return -0xFF3B;
    case 0xFF5D:
        return -0xFF5B;
    default:
        return 0;
    }
}

}

extern "C" {

u8 unicode_layout_bidirectional_class(u32 code_point)
{
    return to_underlying(Unicode::bidirectional_class(code_point));
}

u8 unicode_layout_line_break_class(u32 code_point)
{
    return to_underlying(Unicode::line_break_class(code_point));
}

u8 unicode_layout_joining_type(u32 code_point)
{
    return to_underlying(Unicode::joining_type(code_point));
}

bool unicode_layout_code_point_has_emoji_property(u32 code_point)
{
    return Unicode::code_point_has_emoji_property(code_point);
}

u8 unicode_layout_vertical_orientation(u32 code_point)
{
    return to_underlying(Unicode::vertical_orientation(code_point));
}

u8 unicode_layout_cjk_script_class(u32 code_point)
{
    return to_underlying(Unicode::cjk_script_class(code_point));
}

i32 unicode_layout_paired_bracket_key(u32 code_point)
{
    return Unicode::paired_bracket_key(code_point);
}

void* unicode_layout_grapheme_segmenter_create(u16 const* text, size_t length_in_code_units)
{
    auto view = Utf16View { reinterpret_cast<char16_t const*>(text), length_in_code_units };
    if (view.is_ascii())
        return Unicode::Segmenter::create_for_ascii_grapheme(length_in_code_units).leak_ptr();
    auto seg = Unicode::Segmenter::create(Unicode::SegmenterGranularity::Grapheme);
    seg->set_segmented_text(view);
    return seg.leak_ptr();
}

void* unicode_layout_line_segmenter_create(u16 const* text, size_t length_in_code_units, u8)
{
    auto view = Utf16View { reinterpret_cast<char16_t const*>(text), length_in_code_units };
    auto seg = Unicode::Segmenter::create(Unicode::SegmenterGranularity::Line);
    seg->set_segmented_text(view);
    return seg.leak_ptr();
}

void unicode_layout_word_boundaries(u16 const* text, size_t length, size_t offset, size_t* start, size_t* end)
{
    auto seg = Unicode::Segmenter::create(Unicode::SegmenterGranularity::Word);
    seg->set_segmented_text(Utf16View { reinterpret_cast<char16_t const*>(text), length });
    if (start)
        *start = seg->previous_boundary(offset, Unicode::Segmenter::Inclusive::Yes).value_or(0);
    if (end)
        *end = seg->next_boundary(offset).value_or(length);
}

i64 unicode_layout_segmenter_next_boundary(void* handle, size_t index, bool inclusive)
{
    if (!handle)
        return -1;
    auto& seg = *static_cast<Unicode::Segmenter*>(handle);
    auto b = seg.next_boundary(index, inclusive ? Unicode::Segmenter::Inclusive::Yes : Unicode::Segmenter::Inclusive::No);
    return b.has_value() ? static_cast<i64>(*b) : -1;
}

void unicode_layout_segmenter_destroy(void* handle)
{
    delete static_cast<Unicode::Segmenter*>(handle);
}

}
