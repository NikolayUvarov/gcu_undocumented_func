# GIF pictures and PNG pictures whose rows come in passes

Learned while `mind::gif` was written and `mind::png` got interlaced pictures ([000-APP-0387](../issues-done/000-APP-0387-gif-and-interlaced-png-pictures-and-links-from-elsewhere.done), 2026-12-31). The formats are those of the GIF89a specification (CompuServe, 1990) and of the PNG specification (W3C, sections 8 and 9). Measured on the host (x86-64) with Pillow and Python 3 beside our decoders.

## What real office files have

1971 `.docx` files and 362 `.odt` files that can be read, looked through by what a picture's first bytes say:

- **GIF:** 37 different files. All have one picture, and it is as large as the screen the file names. 3 are interlaced. 17 have a palette of the picture's own, the others one of the file. 20 have a clear colour. The largest has 2129 by 1865 dots, most are signs of 8 to 32 dots a side.
- **Interlaced PNG:** 10 different files, all of 8 bits a sample, of the colour types 2, 3 and 6; the largest has 2559 by 2413 dots.
- **Where they are:** of the 44 files that have one, 30 show it where `write` draws pictures. In 7 it fills a shape (`v:fill`), in 5 it is the sign of a list (`numbering.xml`), in one it stands in a head in a way that `write` keeps, in one nothing leads to it.

## GIF

- **Pillow makes a picture larger that goes beyond the file's screen.** `mind::gif` shows the part that is on the screen. No real file of those above has such a picture.
- **The first picture alone is shown** of a file that has several. When there is less in it than the screen has, the rest is clear.
- **Compared:** 400 random files made by Pillow (sizes, palettes, clear colours, interlaced or not) and the 47 real pictures above. Every dot is the same, but for a step of 1 of 255 where a half-clear one is laid over a ground.
- **A dot of a palette packs best as it is.** The PNG specification advises it, and so it is in a PDF file (`/Predictor 15`), where a GIF has to be packed anew. Bytes by zlib at level 6, for all pictures of 2000 dots or more:

| Dots | GIF | as it is | less the one at the left | less the one above | whichever has the least sum |
|---|---|---|---|---|---|
| 148 × 55 | 2 951 | 2 172 | 2 600 | 3 122 | 2 636 |
| 50 × 50 | 1 194 | 358 | 451 | 492 | 485 |
| 316 × 58 | 2 320 | 1 608 | 1 869 | 2 116 | 2 024 |
| 1024 × 1024 | 45 651 | 45 109 | 49 606 | 65 935 | 64 870 |
| 333 × 248 | 8 973 | 5 793 | 7 007 | 7 878 | 7 641 |
| 2129 × 1865 | 491 348 | 480 038 | 571 684 | 650 115 | 588 454 |
| 100 × 75 | 6 197 | 4 853 | 4 722 | 4 879 | 4 782 |
| 600 × 604 | 34 643 | 34 430 | 38 713 | 44 971 | 42 185 |

## Interlaced PNG

- **The seven passes are seven pictures** with filters of their own: the first row of each has nothing above it. A pass without a dot (the second one of a picture narrower than 5 dots, for example) has no bytes at all, not even that of the filter.
- **It has to be held whole** before the first row is known: 24.7 MB for 2559 by 2413 dots of four bytes. A picture with its rows in order needs two rows.
- **Time on the host,** while other work ran: 322 ms for that one, 68 ms for 1536 by 864, 26 ms for the GIF of 2129 by 1865.
- **LibreOffice 24.2.7.2 did not make one from the command line.** `--convert-to 'png:draw_png_Export:{…"Interlaced":…}'` gave a picture that was empty and not interlaced. The test pictures are made by `tests/data/images/make.py`, and Pillow reads them.
