# Shapes in Word files

Learned while `write` came to draw what `.docx` files have drawn ([000-APP-0406](../issues-done/000-APP-0406-shapes-of-word-files-on-the-pages.done), and with its words and pictures [000-APP-0407](../issues-done/000-APP-0407-words-and-pictures-in-shapes.done); 2026-12-31). The formats are those of ISO/IEC 29500-1, 20.1 (DrawingML) and ISO/IEC 29500-4, 19.1 (VML, the older way). The files are 1986 `.docx` files, of which `write` reads 1971; they are test files and documents of the free office programs and libraries, so the counts say what such files have, not what people's documents have.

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

**What `write` draws of them:** 658 drawings whole and 9 but for a part (440 and 168 before it drew their words and pictures, 000-APP-0407). What is not drawn at all is SmartArt, WordArt, groups with nothing but a picture of a kind it does not know (EMF and WMF until 000-APP-0414, [78](78-metafiles-in-word-files.md)), and shapes that have nothing to draw. The nine are in 0230, 0452, 0703, 1187, 1457, 1506, 1670 and 1715.

**What their words and pictures say of themselves:**

| What | Files | Things |
|---|---|---|
| words that take their colour from the shape, white by the theme (`a:fontRef` with `lt1`) | 184 | 977 |
| `upright="1"` | 66 | 355 |
| words turned by a quarter: `vert` of `a:bodyPr`; `layout-flow:vertical` of the older way | 13; 19 | 16; 23 |
| a line that does not break (`wrap="none"`) | 12 | 95 |
| words that go on in another box (`wps:linkedTxbx`) | 4 | 5 |
| words as slides have them (`a:txBody`), within `lc:lockedCanvas` | 6 | 39 |
| pictures in groups and canvases; `v:imagedata` in groups | 6; 5 | 6; 5 |
| a size in percent of the page or of the text (`wp14:pctWidth`, `wp14:pctHeight`) | 54 | 108 |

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

## Words in shapes

- **Their colour is that of `a:fontRef`** when neither they nor their style say one. Word's own shapes have `lt1` there, white on the blue ground of the theme: read without it, the words are black on dark blue. LibreOffice 24.2.7.2 leaves such words black in 0876, 1584, 1694, 1837 and 1892. It holds for text boxes at a place of their own as well (33 in 16 files, all of them `lt1`), and for a page number in one (0759).
- **`w14:textFill` goes before that colour:** the three words "Happy" of 0092 stand on no ground at all, in a shape with `lt1` for its words, and are filled with a gradient. Whoever reads only `a:fontRef` has them white on white. Of the 1986 files 3 have words filled with a gradient and no `w:color` beside it, and 7 more have
  styles that say so.
- **The older way does not turn words with their shape.** The footers of `0172.docx` are made by Word's own building block: `v:shape` with `rotation:180;flip:x`, and the number in them stands upright in LibreOffice, as it has to for a page number. That would also be why the newer way has `upright="1"` so often: what became a `wps:wsp` of an older shape says so. (This last is a guess from the counts.)
- **In the newer way words do turn with the shape,** and a shape that is mirrored from top to bottom turns them by a half: 0920 has `rot` 180° with `flipV`, and its words stand upright; 0921 has 270° with `flipV`, and they go down.
- **Upright words in a shape turned by 45° to 135°** have the room of the turned shape: what was its height is their width.
- **The insets of `a:bodyPr` turn with `vert`:** `lIns` and `rIns` are at the ends of the lines, not at the left and the right of the shape.
- **Words that need more than their shape:** a font of another width makes them so, and Word's own files have boxes that are full to the last line. What stands last is often an empty paragraph, tabs or the sign of an empty item (0687, 1842): such lines must not count, or the words are made much smaller than need be.
- **A drawing in `lc:lockedCanvas` has a scale of its own** between the lengths within it and its place on the page. The size of its words, their spacing and their insets go by that scale as well (0676, 0709).
- **`a:solidFill` within `a:rPr`** is also the colour of the letters' outline, in `a:ln`. Only the one directly in `a:rPr` is that of the letters (1742).
- **Contents bound to the properties of the file** (`w:sdt` with `w:dataBinding`), which the covers of Word's own templates have in their boxes, hold the words that are to be shown (0563).

## Where LibreOffice 24.2.7.2 differs from the file

Each was looked at in the XML of the file. The files were made into PDFs by both, and laid side by side.

| File | What the file says | What LibreOffice draws |
|---|---|---|
| 0088, 0602, 0782 | shapes in an older canvas stand at their `left` and `top` in its `coordorigin` and `coordsize` | they stand at its corner |
| 0563 | a group is as high as its `wp:extent` | the shape in it is as high as the whole group |
| 0676 | a drawing in `lc:lockedCanvas` with words | nothing |
| 0490 | words in a shape of a group | no words |
| 0921, 1622 | shapes turned by 270° and mirrored, and by 45°, with words that turn with them | the words stand upright |

The other way round, LibreOffice is right in `1376.docx`: `vert="mongolianVert"` sets lines from top to bottom, the first at the left. `write` sets such words level.
