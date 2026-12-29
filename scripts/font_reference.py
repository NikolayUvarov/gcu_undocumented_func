#!/usr/bin/env python3
"""What FreeType draws and HarfBuzz sets with the fonts of third_party/fonts, for tests/opentype_host.rs (256-APP-0324).

Writes tests/data/fonts/reference.txt from the two libraries of the machine (libfreetype.so.6, libharfbuzz.so.0):
  mask FONT SIZE CHARACTER LEFT TOP WIDTH HEIGHT HEX      an unhinted glyph at SIZE/64 pixels an em, a byte a pixel
  line FONT TEXT -> GLYPH:X:Y …                           the glyphs of a line and where they lie, in the font's units
"""
import ctypes
import ctypes.util
from ctypes import POINTER, Structure, byref, c_char_p, c_int, c_int32, c_long, c_short, c_ubyte, c_uint, c_uint32, c_ulong, c_ushort, c_void_p
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
FONTS = ["PTSerif-Regular", "PTSerif-Italic", "PTSerif-Bold", "PTSerif-BoldItalic", "PTMono-Regular"]
SIZES = [16 * 64 + 21, 40 * 64]
LETTERS = {"PTSerif-Regular": "AgЖфй§", "PTSerif-Italic": "дQ", "PTSerif-Bold": "Щ8", "PTSerif-BoldItalic": "&ю", "PTMono-Regular": "@ы"}
LINES = ["AVATAR, Tokyo. Yes: To 'We'", "office first flute affinity", "ГУДОК, Татьяна; Уже т. д. «Год»", "Россия и СССР", "Αθήνα", "1/2 — 10 %", "Å é ñ ë й Ё"]


class Bitmap(Structure):
    _fields_ = [("rows", c_uint), ("width", c_uint), ("pitch", c_int), ("buffer", POINTER(c_ubyte)), ("num_grays", c_ushort), ("pixel_mode", c_ubyte), ("palette_mode", c_ubyte), ("palette", c_void_p)]


class Generic(Structure):
    _fields_ = [("data", c_void_p), ("finalizer", c_void_p)]


class Slot(Structure):
    _fields_ = [("library", c_void_p), ("face", c_void_p), ("next", c_void_p), ("glyph_index", c_uint), ("generic", Generic), ("metrics", c_long * 8), ("linearHoriAdvance", c_long), ("linearVertAdvance", c_long),
                ("advance", c_long * 2), ("format", c_uint), ("bitmap", Bitmap), ("bitmap_left", c_int), ("bitmap_top", c_int)]


class Face(Structure):
    _fields_ = [("num_faces", c_long), ("face_index", c_long), ("face_flags", c_long), ("style_flags", c_long), ("num_glyphs", c_long), ("family_name", c_char_p), ("style_name", c_char_p), ("num_fixed_sizes", c_int),
                ("available_sizes", c_void_p), ("num_charmaps", c_int), ("charmaps", c_void_p), ("generic", Generic), ("bbox", c_long * 4), ("units_per_EM", c_ushort), ("ascender", c_short), ("descender", c_short),
                ("height", c_short), ("max_advance_width", c_short), ("max_advance_height", c_short), ("underline_position", c_short), ("underline_thickness", c_short), ("glyph", POINTER(Slot))]


class Info(Structure):
    _fields_ = [("glyph", c_uint32), ("mask", c_uint32), ("cluster", c_uint32), ("var", c_uint32 * 2)]


class Position(Structure):
    _fields_ = [("advance", c_int32), ("advance_y", c_int32), ("x", c_int32), ("y", c_int32), ("var", c_uint32)]


def main():
    ft, hb = ctypes.CDLL("libfreetype.so.6"), ctypes.CDLL("libharfbuzz.so.0")
    for name in ("hb_blob_create_from_file", "hb_face_create", "hb_font_create", "hb_buffer_create", "hb_language_from_string"):
        getattr(hb, name).restype = c_void_p
    hb.hb_buffer_get_glyph_infos.restype, hb.hb_buffer_get_glyph_positions.restype = POINTER(Info), POINTER(Position)
    library, version = c_void_p(), (c_int(), c_int(), c_int())
    assert ft.FT_Init_FreeType(byref(library)) == 0
    ft.FT_Library_Version(library, *map(byref, version))
    hb.hb_version_string.restype = c_char_p
    out = [f"# FreeType {'.'.join(str(v.value) for v in version)}, HarfBuzz {hb.hb_version_string().decode()}; written by scripts/font_reference.py"]
    for name in FONTS:
        path = str(ROOT / "third_party/fonts" / f"{name}.ttf").encode()
        face = POINTER(Face)()
        assert ft.FT_New_Face(library, path, c_long(0), byref(face)) == 0
        for size in SIZES:
            assert ft.FT_Set_Char_Size(face, c_long(size), c_long(size), 72, 72) == 0
            for letter in LETTERS[name]:
                glyph = ft.FT_Get_Char_Index(face, c_ulong(ord(letter)))
                assert glyph and ft.FT_Load_Glyph(face, glyph, 2 | 8) == 0 and ft.FT_Render_Glyph(face.contents.glyph, 0) == 0  # no hinting, no bitmaps
                slot = face.contents.glyph.contents
                b = slot.bitmap
                cover = bytes(b.buffer[y * b.pitch + x] for y in range(b.rows) for x in range(b.width))
                out.append(f"mask {name} {size} {letter} {slot.bitmap_left} {-slot.bitmap_top} {b.width} {b.rows} {cover.hex()}")
        font = c_void_p(hb.hb_font_create(c_void_p(hb.hb_face_create(c_void_p(hb.hb_blob_create_from_file(path)), 0))))
        for text in LINES:
            # HarfBuzz sets one script at a time, and guesses which from the first letter that has one.
            buffer = c_void_p(hb.hb_buffer_create())
            codes = (c_uint32 * len(text))(*map(ord, text))
            hb.hb_buffer_add_utf32(buffer, codes, len(text), 0, len(text))
            hb.hb_buffer_guess_segment_properties(buffer)
            hb.hb_buffer_set_language(buffer, c_void_p(hb.hb_language_from_string(b"en", -1)))
            hb.hb_shape(font, buffer, None, 0)
            count = c_uint()
            infos, places = hb.hb_buffer_get_glyph_infos(buffer, byref(count)), hb.hb_buffer_get_glyph_positions(buffer, byref(count))
            pen, glyphs = 0, []
            for i in range(count.value):
                glyphs.append(f"{infos[i].glyph}:{pen + places[i].x}:{places[i].y}")
                pen += places[i].advance
            out.append(f"line {name} {text} -> {' '.join(glyphs)} ={pen}")
    target = ROOT / "tests/data/fonts/reference.txt"
    target.write_text("\n".join(out) + "\n")
    print(f"{target.relative_to(ROOT)}: {len(out)} lines, {target.stat().st_size} bytes")


if __name__ == "__main__":
    main()
