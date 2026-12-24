# Covers in sound files, and a progressive JPEG in small

What [268-APP-0264](../issues-done/268-APP-0264-the-cover-on-plays-screen.done) and [268-APP-0265](../issues-done/268-APP-0265-progressive-jpeg-covers.done) learned about the pictures in files' tags, about drawing them in character cells, and about the small picture a progressive JPEG begins with. The code is `libmind/src/picture.rs` (`play/src/cover.rs` until 266-APP-0276), `libmind/src/jpegdec.rs` (`preview`), and `flac.rs`, `mp3.rs` and `ogg.rs` of libmind.

## Sources

All were fetched on 2026-12-23.

- [RFC 9639](https://www.rfc-editor.org/rfc/rfc9639) section 8.8 (SHA-256 `890640493777…`): FLAC's picture block and the kinds of picture, 3 being the front cover.
- [VorbisComment](https://wiki.xiph.org/VorbisComment) in Xiph's wiki (`496f55378f1f…`): `METADATA_BLOCK_PICTURE`, a proposal there for Ogg's comments.
- [ITU-T T.81](https://www.w3.org/Graphics/JPEG/itu-t81.pdf) (`631031d4ba56…`): annex G for progressive JPEG, A.2.2 for a scan of one component.
- **Not read:** ID3v2's own text for this. id3.org answered 500 on that day. What is said of `APIC` was checked with files FFmpeg 6.1.1 wrote.

## Where the picture is

| Format | Where | How |
|---|---|---|
| FLAC | metadata block 6 | big-endian: kind, media type, description, width, height, depth, colours, length, picture |
| MP3 | ID3v2 frame `APIC`, `PIC` in 2.2 | text encoding, media type to a zero (three letters in 2.2), kind (one byte), description in that encoding to its terminator, picture |
| Ogg Vorbis, Ogg Opus | the comment `METADATA_BLOCK_PICTURE` | the FLAC block, its type and length left out, in Base64 |

- **A file may have several**, so the first one is not always the cover: `play` takes the first of kind 3, else the first of any kind.
- **An ID3v2 tag may be unsynchronised:** a zero byte follows each 0xFF, and a JPEG is full of 0xFF. In 2.2 and 2.3 the whole tag is treated so, in 2.4 each frame. Such a picture has to be copied, any other lies in the file as it is.
- **The width and height in FLAC's block cannot be trusted.** `play` takes them from the picture.
- **In Ogg the comment header grows by a third over the picture.** A decoder that bounds the length of a packet then refuses ordinary files, which was a fault of ours (268-APP-0263).
- **Checked against another writer:** MP3 covers FFmpeg 6.1.1 wrote as ID3v2.3 and 2.4 with a description in Cyrillic, and its FLAC covers in JPEG and PNG, are found and shown.

## A picture in character cells

- **Quarter blocks** (U+2580 to U+259F) give four dots a cell. The font of 8 by 16 pixels makes a dot 4 by 8, so a square picture takes twice as many cells across as down.
- **A cell has two colours for its four dots.** `play` tries the eight ways to part the dots in two, takes the mean of each part, and keeps the way with the least squared error. Eight are enough: the other eight only swap the two colours.
- **Every dot is the mean of all its pixels.** The rows go into sums as they are decoded, so a large picture is never held: 128 dots a side at the most are kept.
- **Time on the host** (x86-64, this track's container): a JPEG of 1200 by 1200 pixels takes 7 to 11 ms, a PNG of that size 39 to 47 ms, and the cells 0.1 to 0.2 ms.

## The small picture in a progressive JPEG

- **A progressive JPEG gives each component's DC coefficients before its other ones** (T.81 G.1.1.1.1). A block's DC coefficient is eight times its mean. The mean of each 8 by 8 block is the picture at an eighth of its size, and it needs neither an inverse DCT nor memory for the coefficients. A decoder that reads the scans one after another keeps every coefficient until the last: 12 MB for 4:4:4 at 1400 by 1400, in 16 bits each. [44](44-progressive-jpeg.md) says how to do without.
- **An eighth is enough for a cover** on a text screen: 1200 pixels give 150, more than the 128 dots kept.
- **The first scans leave bits out.** libjpeg-turbo 3.2.0 (through Pillow 13.0.0) writes all components' DC in one interleaved scan with the lowest bit left for later (Al = 1). Taking the missing bits as zero makes the picture darker by half their size on average, so `preview` takes them at their middle.
- **A scan for one component alone** holds only the blocks its own samples take, not those padded to a whole MCU (A.2.2). `tests/data/images/eighthsplit.jpg` has such scans for 4:2:0 at an odd size.
- **Compared with libjpeg's own decoding at 1/8** (Pillow's `draft`), over 60 crops of a drawn picture with sides of 8 to 300 pixels at qualities 30, 75 and 95, in values from 0 to 255:

  | Sampling | Largest difference | Worst file's mean |
  |---|---|---|
  | grey | 1 | 1.0 |
  | 4:4:4 | 6 | 3.67 |
  | 4:2:2 | 6 | 3.67 |
  | 4:2:0 | 43 | 2.99 |

  - What is left in the first three is the missing bit: libjpeg reads the later scans too.
  - In 4:2:0 libjpeg takes the colour at twice the detail, from more of its coefficients, so colours differ at edges. The lightness does not: within 2 on the test pictures.
- **libjpeg is no reference for a file with DC scans only.** It smooths the means into their neighbours: up to 24 off in lightness on `eighthsplit.jpg`, whose values are known. That this is its block smoothing for coefficients it has not seen is a guess.
- **What a preview needs is early in the file:** in the three test pictures of Pillow's it is whole before half of the bytes.
