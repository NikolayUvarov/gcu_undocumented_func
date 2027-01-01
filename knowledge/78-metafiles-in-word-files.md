# EMF and WMF pictures in Word files

Learned while `write` came to show them ([000-APP-0414](../issues-done/000-APP-0414-emf-and-wmf-pictures-and-the-pictures-of-objects.done), 2027-01-01). The formats are those of Microsoft's open specifications [MS-WMF], [MS-EMF] and [MS-EMFPLUS]. The files are the pictures of 1986 `.docx` files, of which `write` reads 1971; they are test files and documents of the free office programs and libraries, so the counts say what such files have, not what people's documents have. Each picture was drawn by `libmind/src/metafile/` and compared with what LibreOffice 24.2.7 makes of it, by numbers and by eye. Windows itself was not at hand.

## What there is

- **519 different pictures in 153 files;** one file (0677) has 344 of them. 120 files have an EMF, 26 a WMF with a head of its own (placeable), 6 one without.
- **The name does not say what it is.** One `.emf` is a PNG (0415), and some `.wmf` are EMF: 121 names end in `.emf` and 398 in `.wmf`, and by their first bytes 124 are EMF, 394 WMF and one a PNG.
- **Of the EMF 26 have EMF+ records beside the older ones** ("dual"). None has EMF+ alone.

| Records | How many | In how many pictures |
|---|---|---|
| EMF words (`EXTTEXTOUTW`) | 4312 | 112 |
| EMF bitmaps (`BITBLT`) | 5472 | 39 |
| EMF places taken out of the clip (`EXCLUDECLIPRECT`) | 1524 | 5 |
| WMF words (`EXTTEXTOUT`) | 876 | 384 |
| WMF grounds (`PATBLT`) | 5276 | 365 |
| WMF lines (`LINETO`) | 19 777 | 9 |
| WMF `ESCAPE` | | 23 |

- **Ways of mixing colours:** of the sixteen of `SETROP2` only four occur: 13 (the pen's), 11 (nothing), 7 (XOR) and 9 (AND). Of those for bitmaps and grounds: copy (`0xCC0020`), the brush (`0xF00021`), AND (`0x8800C6`), OR (`0xEE0086`), XOR (`0x660046`, and `0x5A0049` with the brush), nothing (`0xAA0029`) and `0xA000C9`.

## How large one is

- **EMF:** the frame in its head, in hundredths of a millimetre.
- **WMF with a head of its own:** the box in that head by its units an inch.
- **WMF without one:** nothing says it. The window that it sets (`SETWINDOWEXT`) in dots of 96 an inch is near to what programs show. Two of the seven set none and are not drawn.
- In a document it matters little: the file says how large the picture is shown.

## What is easily read wrong

- **An EMF in a WMF.** Four WMF carry the whole EMF of the same picture in comments (`ESCAPE` 15, `WMFC`), cut into parts. What stands beside it can be less than the picture: one of them is a black ground without it.
- **Icons and pictures with holes are two bitmaps:** a mask by AND, then the colours by XOR or OR. Drawn one by one in a file that has no such operations (a PDF) they are a black box. Together they are one picture with clear dots, if the mask has only black and white.
- **Gradients by XOR.** Some programs draw a gradient in strips by XOR, then the shape in black by AND or the pen's way, then the same strips again: what is outside of the shape is as it was before. It only works if every dot belongs to exactly one strip and both times to the same one: with soft edges, or edges rounded another way each time, ghosts of the strips stay. A dot is turned when its middle is within the outline.
- **A gradient without holes.** Three pictures take 266 to 906 rectangles out of the clip, one after another. Kept as clips within one another they are too deep; as one list of rectangles they are no trouble.
- **Windows nobody set.** With a mode of lengths (`MM_ISOTROPIC`) and no window or view of its own, Windows' own hold: one EMF draws nothing without them.
- **Steps between letters** (`Dx`) are the widths in the font that the file was made with. With another font the letters are squeezed or stand apart; made narrower where they are wider than their place, they look right.
- **`lfWidth`** of a font is the mean width of its letters, and not that of an em.
- **Letters of the font Symbol** are told by its own codes (0x61 is α), or by those and 0xF000.
- **Words in a place that holds them** (`ETO_CLIPPED`) are cut at its edge; with another font that cuts a letter in half. If they stick out by less than a fiftieth of an em, they need not be cut.

## Signs that no font here has

Seven pictures, all in 1703, are one such sign each: ⊃ ⊇ ⊄ ⊂ ⊆ ∈ ∉ in the font Symbol, in formulas. No other real picture has one. Of the letters of Symbol these are missing too: ∀ ∃ ∋ ≅ ∴ ⊥ ∼ ∝ ⊗ ⊕ ∅ ∠ ∇ ∧ ∨ ⟨ ⟩, and the pieces of which tall brackets are made (⎛ ⎜ ⎝ ⎡ ⎢ ⎣ ⎧ ⎨ ⎩ ⎪ and their kin).

## Pictures of objects (`w:object`)

96 in 50 files; 94 of them have a picture (61 WMF, 30 EMF, 3 PNG).

- **What they are:** 45 show what is in them (a part of a workbook, a formula, a slide), 9 are an icon, and 42 are controls (ActiveX) in 11 files: buttons, boxes to tick, fields.
- **How large one is** the style of its `v:shape` says, and `w:dxaOrig` and `w:dyaOrig` in twentieths of a point say how large it was made.
- **How far down a formula stands** is in the run around it: `w:position`, in halves of a point, less than 0 for below the line. 14 objects in 6 files have it, from -4 to -44.
- **The program that made one is not needed to show it,** and nothing of the object itself has to be read.

## In old Word files

A `.doc` file keeps them packed, as [MS-ODRAW](https://learn.microsoft.com/en-us/openspecs/office_file_formats/ms-odraw/) says (`OfficeArtBlipEMF`, `OfficeArtBlipWMF`, `OfficeArtMetafileHeader`); `read` came to show them with 000-APP-0415.

- **The records** are 0xF01A (EMF, instances 0x3D4 and 0x3D5), 0xF01B (WMF, 0x216 and 0x217) and 0xF01C (PICT). One or two sums of 16 bytes come first, two with the odd instance, and then no tag byte, which the records of JPEG and PNG have.
- **A head of 34 bytes** follows: how long the picture is unpacked, its bounds (16 bytes), its size in 1/914400 inch (at byte 20), how long it is packed, 0 for zlib or 0xFE for not packed, and 0xFE.
- **A WMF is there without the head of its own** that says its size (the placeable one): the size is the one in the 34 bytes.
- **In the real files here:** 262 such pictures in 36 `.doc` files (18 documents, and the same ones as LibreOffice wrote them anew), all of them packed by zlib.

## What `write` draws of them

509 whole, and 10 not at all: the seven signs above, two WMF without a size, and the PNG with the name of an EMF. None took more than 5 ms to read and 39 ms to draw at 96 dots an inch on the build machine (873 by 624 points).

**Where LibreOffice differs from the file** (by eye, in the pages of about 70 documents): it does not show the lines between the cells of some pictures of workbooks, and none of the formulas of 0375, 0398, 0400 and 0830.

**What `read` draws** (000-APP-0415): all 273 of the old Word files above and of LibreOffice's tests (some files are in both), and of 151 in 55 `.docx` files all but the seven signs.

**What was not looked at:** PICT, EMF+ alone, `PLGBLT`, `MASKBLT`, words on paths, and what Windows draws.
