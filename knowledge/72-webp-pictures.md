# WebP pictures

Learned while `mind::webp`, `mind::vp8` and `mind::vp8l` were written ([000-APP-0391](../issues-done/000-APP-0391-webp-pictures.done), 2026-12-31). The formats are those of RFC 9649 (the file and the lossless picture; SHA-256 `f4d7cd92…9d60e58` of its text) and RFC 6386 (VP8, whose key frame is the lossy picture; `c044997a…78be411c`). Compared on the host (x86-64) with Pillow 13.0.0, which reads WebP by libwebp.

## What agrees, and with what

- **458 pictures that stand, each of them dot by dot the same as libwebp's,** how clear a dot is included: 35 of Pillow's own tests and documents, 276 made by Pillow and ImageMagick (lossy, lossless, clear), 144 made by libwebp's own interface with 1 to 8 partitions, both kinds of loop filter, every sharpness and every filter of the alpha plane, and 3 large ones.
- **25 files that move, 165 pictures:** 133 are the same as what libwebp's reader of moving pictures gives, and in the others a colour is off by 1 of 255 at the most, where half-clear dots are laid over others.
- **Five tables** of VP8 stand in RFC 6386 twice, in its description and in its reference decoder's source. `scripts/vp8_tables.py` compares them: they are the same.

## What the two RFCs leave open

- **Colours.** RFC 6386 ends at a picture of brightness and two colour planes at half its size. To get libwebp's dots one has to enlarge those as it does (each dot from its four nearest, 9 : 3 : 3 : 1) and to round as it does (whole numbers, the factors in 1/16384, each product cut to 1/64 of a step before the sum).
- **A picture that is cut short.** The decoder reads zeros behind the end, and a cut picture ends in wrong dots, not in an error. libwebp takes it as cut as soon as a zero was put in the place of a missing byte. Our first try allowed two missing bytes: it then took files that were cut within the last picture for whole ones, with wrong dots. All 458 pictures are read without one missing byte.
- **How long a picture is shown.** RFC 9649 (2.7.1.1) leaves a pause of 10 ms and less to the program and names what programs do with GIF. `gallery` takes 100 ms, as for GIF.
- **How often.** The count in the file is of all times, 0 for ever. In a GIF it is of the times after the first one.
- **The ground.** The file names a background colour, which a viewer may leave aside. libwebp's reader of moving pictures leaves the ground clear, and so do we.
- **EXIF** lies in a chunk of its own, by the RFC's order behind the picture. Pillow writes it without the `Exif\0\0` that a JPEG has before it. A program that reads the head of a file alone does not see how the picture is to be turned, but the flags of `VP8X` say that there is something to see (bit 0x08): `write` reads the whole file then (000-APP-0398).

## Who turns one by its EXIF

A photo of 40 by 24 dots whose EXIF says 6 (a quarter clockwise), `tests/data/images/exif.jpg` and `exif.webp`, tried on 2026-12-31:

| Program | the JPEG | the WebP |
|---|---|---|
| Chromium 158, `<img>` | 24 by 40, turned | 40 by 24, not turned |
| LibreOffice 24.2.7.2, a picture inside an `.odt`, to PDF | not turned | not turned |
| `gallery`, `write` | turned | turned |

So a web page that leads to such a WebP shows it on its side in Chromium, and a file of an office program has to have it turned already.

## In a PDF file

A PDF has no kind of picture for WebP. A lossy one packed as rows is large: `flower.webp` of Pillow's tests, 480 by 360 dots, has 29 556 bytes, 229 614 as a PNG and 54 127 as a JPEG of quality 95 (both written by Pillow). So `write` makes such a JPEG of it; what is clear goes into a mask. A lossless one is packed as rows, dot by dot.

## In a Word file

- **LibreOffice 24.2.7.2 puts no WebP into a `.docx`:** it wrote the lossy `usual.webp` (203 by 90 dots, 442 bytes) as a PNG of 18 295 bytes, and `exact.webp` as one of 103. It does read a WebP that is in a `.docx` (seen here on 2026-12-31 with two of `tests/data/images` put into such a file by hand). What Word does with one was not tried.
- **`write` makes a JPEG of quality 95 of a photo, a PNG of the rest** (000-APP-0394): `usual.webp` becomes 4304 bytes, `exact.webp` 106. A photo of 4000 by 3000 dots grew from 1.5 to 4.3 MB.

## Time on the host

One core of a 2.1 GHz Xeon, optimized, while other work ran:

| Picture | File | Time |
|---|---|---|
| lossless, 4000 × 3000, with noise | 11 074 922 bytes | 248 ms |
| lossy, 4000 × 3000, the same picture, quality 80 | 1 238 658 bytes | 420 ms |
| lossless, 1920 × 1080 | 1 673 024 bytes | 65 ms |

A lossless picture refers to dots up to 1 048 456 before the one that is read, so that many have to be held beside the row; a lossy one needs two rows of blocks of 16 by 16.

## Making test files

- **The packer hides what a test is for.** A picture of 1500 by 1500 dots was made to test references to dots far back. A picture of few colours is packed with several dots in one, so the way back became shorter, and the test passed with half of the memory too. With 72 colours (dots are put together up to 16) it fails then, as it should.
- `tests/data/images/make.py` makes all the pictures of the tests, and `tests/webp_host.rs` compares them.
