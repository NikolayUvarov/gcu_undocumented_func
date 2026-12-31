# Shapes in Word files

Learned while `write` came to draw what `.docx` files have drawn ([000-APP-0406](../issues-done/000-APP-0406-shapes-of-word-files-on-the-pages.done), 2026-12-31). The formats are those of ISO/IEC 29500-1, 20.1 (DrawingML) and ISO/IEC 29500-4, 19.1 (VML, the older way). The files are 1986 `.docx` files, of which `write` reads 1971; they are test files and documents of the free office programs and libraries, so the counts say what such files have, not what people's documents have.

## What such files have

| What | Files | Things |
|---|---|---|
| shapes of the newer way (`wps:wsp`), in the text, in heads, feet and notes | 372 | 1520 |
| of them with words | 248 | 630 |
| of them with a look by a number of the theme (`wps:style`) | 223 | 558 |
| rectangles, by name | 272 | 700 |
| lines, `line` and `straightConnector1` | 38 | 293 |
| ellipses | 32 | 54 |
| an outline of its own (`a:custGeom`) | 18 | 319 |
| a dash of its own | 24 | 133 |
| an arrow's head or the like at an end | 17 | 50 |
| shadows | 23 | 76 |
| grounds that go from one colour to another | 9 | 18 |
| pictures as grounds; patterns | 7; 5 | 8; 16 |
| groups, of either way | 67 | |
| canvases | 22 | |
| charts | 115 | |
| SmartArt | 16 | 31 |
| WordArt (`v:textpath`) | 18 | 28 |

A shape of a name that is neither a rectangle nor a line nor an ellipse stands in few files: triangles in 22, five-pointed stars in 9, rounded rectangles in 8, and every other name in at most 5.

**What `write` draws of them** (000-APP-0406): 440 drawings whole and 168 but for a part, which is mostly words. 84 are not drawn: SmartArt, WordArt, those that hold nothing but words or a picture, and 10 that have nothing to draw.

## A turn and a mirror in the two ways

Word writes a shape twice, once in each way. **Mirrored once, a shape's turn has the opposite sign in the older way.** All five such shapes of the files that are both turned and mirrored say it so:

| File | `a:xfrm` | `v:shape` |
|---|---|---|
| 0920, 1462 | `rot` 180°, `flipV` | `rotation:180;flip:y` |
| 0921 | `rot` 270°, `flipV` | `rotation:90;flip:y` |
| 0922 | `rot` 90°, `flipH` | `rotation:-90;flip:x` |
| 0668 | `rot` 90°, `flipH`, `flipV` | `rotation:90;flip:x y` |

Mirrored at both sides it keeps its sign. `write` had this wrong for pictures as well (000-APP-0386); it is mended.

## What else is easily read wrong

- **Several arcs behind one letter** (`wr` or `ar` with 16, 24, … numbers in a VML path): only the first of them begins a new part of the outline, the others go on from where the one before ended. Taken as parts of their own, the curved arrow of `0082.docx` (`v:shapetype` 105, path `wr,0@3@23,0@22@4,0@15,0@1@23@7,…`) gets straight lines through its middle. So mended it looks as in LibreOffice 24.2.7.2.
- **A line across the text** (`o:hr`) is a `v:rect` whose `style` may give a width of its own. `o:hrpct`, in tenths of a percent of the text's width, goes before that: `1548.docx` has `width:226.8pt` and `o:hrpct="500"`. LibreOffice draws it as wide as the text.
- **Round ends of a dashed line** belong to the dash: it is drawn one thickness shorter and the gap one longer, so that a dot is round.
- **An arc of an ellipse without a width or a height** is a line. The angle where it begins has to stay as it is said: reckoned back from its point it is lost, and half of the ellipse lands beside its place.
- **A drawing from another program** (`lc:lockedCanvas`, in 8 files) has the names of the drawing language itself (`a:sp`, `a:grpSp`, `a:cxnSp`, `a:pic`) in place of `wps:` and `wpg:`, with the same parts in them.
- **A `v:shapetype` may be missing:** 19 files lead to one that they do not have, such as `#_x0000_t75` (a picture) or `#_x0000_t202` (a text box), and Word knows them by their numbers.
